//! Clear glass: the island's glass drawn by FLOAT itself.
//!
//! Windows' own blur (the host backdrop brush in backdrop.rs) is strong and
//! fixed, and can't bend the view at the island's edge, so it can't look like
//! Apple's glass. Here the screen behind the island is captured
//! (Windows.Graphics.Capture), and a shader (lens.hlsl) draws it lightly
//! blurred, more colourful, and bent like a lens at the rim, into a swap
//! chain the compositor shows through a surface brush. That brush replaces
//! the blur in backdrop.rs and liquid.rs; the tint, rim, sheen and shadow
//! still sit on top.
//!
//! The cost of capturing: the island's windows have to be left out of every
//! capture (otherwise the glass would show a ghost of the island itself), so
//! while clear glass is on FLOAT doesn't appear in screenshots or screen
//! sharing. It needs Windows to capture without the yellow border; where it
//! won't, the island keeps the system blur.
//!
//! Capture runs only while the glass is showing. A frame arrives whenever the
//! screen changes; only the area around the island is copied and redrawn.

use std::sync::atomic::{AtomicU8, Ordering};
use windows::core::{s, ComInterface, PCSTR};
use windows::Foundation::Numerics::Vector2;
use windows::Graphics::Capture::{
    Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureAccess, GraphicsCaptureAccessKind, GraphicsCaptureItem,
    GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Security::Authorization::AppCapabilityAccess::AppCapabilityAccessStatus;
use windows::Win32::Foundation::{HMODULE, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::{ID3DBlob, D3D_DRIVER_TYPE_HARDWARE, D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, HMONITOR, MONITORINFO};
use windows::Win32::System::WinRT::Composition::ICompositorInterop;
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE};
use windows::UI::Composition::{CompositionBrush, CompositionStretch, CompositionSurfaceBrush, Compositor};

const SHADER: &str = include_str!("lens.hlsl");

/// The look, in logical px (tuned in examples/mac_glass.rs).
///
/// How far what's behind blurs follows the Glass setting, from clear to
/// frosted, as Apple's Liquid Glass slider does: 3 px at the clear end
/// (Apple's clear glass: shapes and even large text show through), 12 px at
/// the default (Apple's regular glass: text becomes soft smudges), 22 px at
/// the frosted end (only colour and light get through).
fn blur_for(tint: f32) -> f32 {
    let t = tint.clamp(0.1, 0.9);
    if t <= 0.45 {
        3.0 + (t - 0.1) / 0.35 * 9.0
    } else {
        12.0 + (t - 0.45) / 0.45 * 10.0
    }
}
const BEVEL: f32 = 16.0;
/// How far the edge bends the view, per px of bevel.
const REFRACTION_PER_BEVEL: f32 = 1.4;
const CHROMA: f32 = 0.12;
/// The lit edge: a crisp hairline just inside the rim, bright where it faces
/// the light, a fainter glint opposite, as on Apple's glass. 0 = none.
const EDGE_LIGHT: f32 = 0.95;
/// Colour lift before the brightness is squeezed (Apple's web glass uses 180%).
const SATURATION: f32 = 1.8;
/// The light's resting direction: up and to the left, as the lit rim's.
const LIGHT_REST_DEGREES: f32 = 225.0;

/// Whether Windows lets FLOAT capture without the yellow border:
/// 0 = not asked yet, 1 = asking, 2 = yes, 3 = no.
static ACCESS: AtomicU8 = AtomicU8::new(0);

/// One glass shape, in physical px of the island window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LensShape {
    pub cx: f32,
    pub cy: f32,
    pub half_width: f32,
    pub half_height: f32,
    pub top_radius: f32,
    pub bottom_radius: f32,
    /// Corner p-norm: 2 = circular, higher = continuous (squircle).
    pub power: f32,
}

/// Mirrors `cbuffer Lens` in lens.hlsl.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Constants {
    origin: [f32; 2],
    screen_size: [f32; 2],
    rects: [[f32; 4]; 2],
    corners: [[f32; 4]; 2],
    bevel: f32,
    refraction: f32,
    blur_radius: f32,
    chroma: f32,
    saturation: f32,
    glass_light: f32,
    light_angle: f32,
    scale: f32,
    tint: f32,
    edge_light: f32,
    _pad: [f32; 2],
}

/// What the glass is made of right now: how light (0 dark, 1 light) and the
/// Glass tint setting (0.1 clear to 0.9 dense).
#[derive(Clone, Copy)]
pub struct Tone {
    pub light: f32,
    pub tint: f32,
}

/// Ask Windows, once, off the calling thread (it can take a moment), whether
/// capture may run without the yellow border. `then` runs when it's known.
pub fn request_access(then: impl FnOnce() + Send + 'static) {
    if ACCESS.compare_exchange(0, 1, Ordering::SeqCst, Ordering::SeqCst).is_err() {
        return;
    }
    let _ = std::thread::Builder::new().name("lens-access".into()).spawn(move || {
        let allowed = (|| -> windows::core::Result<bool> {
            if !GraphicsCaptureSession::IsSupported()? {
                return Ok(false);
            }
            let status = GraphicsCaptureAccess::RequestAccessAsync(GraphicsCaptureAccessKind::Borderless)?.get()?;
            Ok(status == AppCapabilityAccessStatus::Allowed)
        })();
        let allowed = match allowed {
            Ok(allowed) => allowed,
            Err(e) => {
                crate::elog!("[LENS] capture access unknown: {}", e.message());
                false
            }
        };
        crate::diag::write("INFO", if allowed { "[LENS] clear glass available" } else { "[LENS] clear glass unavailable: capture needs a border" });
        ACCESS.store(if allowed { 2 } else { 3 }, Ordering::SeqCst);
        then();
    });
}

/// Clear glass can be used (borderless capture allowed).
pub fn available() -> bool {
    ACCESS.load(Ordering::SeqCst) == 2
}

/// Never again this run (something failed that would show a border or a ghost).
pub fn give_up(why: &str) {
    crate::elog!("[LENS] clear glass off: {why}");
    ACCESS.store(3, Ordering::SeqCst);
}

/// Leave the island's windows out of every capture (or put them back).
pub fn exclude_from_capture(windows: &[HWND], exclude: bool) -> bool {
    let affinity = if exclude { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
    windows.iter().filter(|h| h.0 != 0).all(|&h| unsafe { SetWindowDisplayAffinity(h, affinity).as_bool() })
}

struct Capture {
    _session: GraphicsCaptureSession,
    pool: Direct3D11CaptureFramePool,
    texture: ID3D11Texture2D,
    view: ID3D11ShaderResourceView,
    size: (u32, u32),
    /// Monitor top-left on the desktop.
    origin: (i32, i32),
    monitor: HMONITOR,
    /// The newest frame, kept open so a moved island can copy its new area
    /// (the pool has two buffers: this one and the next).
    held: Option<Direct3D11CaptureFrame>,
}

impl Drop for Capture {
    fn drop(&mut self) {
        if let Some(frame) = self.held.take() {
            let _ = frame.Close();
        }
        let _ = self.pool.Close();
        let _ = self._session.Close();
    }
}

/// The renderer. Lives on the backdrop thread, with the composition objects.
pub struct Lens {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    dxgi: IDXGIDevice,
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    sampler: ID3D11SamplerState,
    constants: ID3D11Buffer,
    swapchain: IDXGISwapChain1,
    size: (u32, u32),
    brush: CompositionSurfaceBrush,
    capture: Option<Capture>,
    /// Told (with `message`) when a new frame arrives.
    notify: HWND,
    message: u32,
    /// Whether the texture holds anything yet.
    primed: bool,
}

impl Lens {
    pub fn new(compositor: &Compositor, notify: HWND, message: u32) -> windows::core::Result<Lens> {
        unsafe {
            let mut device = None;
            let mut context = None;
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE(0),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
            let device: ID3D11Device = device.unwrap();
            let context = context.unwrap();
            if let Ok(mt) = device.cast::<ID3D11Multithread>() {
                mt.SetMultithreadProtected(true);
            }
            let vs_code = compile(s!("vs"), s!("vs_5_0"))?;
            let ps_code = compile(s!("ps"), s!("ps_5_0"))?;
            let mut vs = None;
            device.CreateVertexShader(blob(&vs_code), None, Some(&mut vs))?;
            let mut ps = None;
            device.CreatePixelShader(blob(&ps_code), None, Some(&mut ps))?;
            let mut sampler = None;
            device.CreateSamplerState(
                &D3D11_SAMPLER_DESC {
                    Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                    AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                    MaxLOD: f32::MAX,
                    ..Default::default()
                },
                Some(&mut sampler),
            )?;
            let mut constants = None;
            device.CreateBuffer(
                &D3D11_BUFFER_DESC {
                    ByteWidth: (std::mem::size_of::<Constants>() as u32 + 15) & !15,
                    Usage: D3D11_USAGE_DYNAMIC,
                    BindFlags: D3D11_BIND_CONSTANT_BUFFER,
                    CPUAccessFlags: D3D11_CPU_ACCESS_WRITE,
                    ..Default::default()
                },
                None,
                Some(&mut constants),
            )?;
            let dxgi: IDXGIDevice = device.cast()?;
            let swapchain = swapchain(&device, 8, 8)?;
            let surface = compositor.cast::<ICompositorInterop>()?.CreateCompositionSurfaceForSwapChain(&swapchain)?;
            let brush = compositor.CreateSurfaceBrushWithSurface(&surface)?;
            brush.SetStretch(CompositionStretch::None)?;
            brush.SetHorizontalAlignmentRatio(0.0)?;
            brush.SetVerticalAlignmentRatio(0.0)?;
            Ok(Lens {
                device,
                context,
                dxgi,
                vs: vs.unwrap(),
                ps: ps.unwrap(),
                sampler: sampler.unwrap(),
                constants: constants.unwrap(),
                swapchain,
                size: (8, 8),
                brush,
                capture: None,
                notify,
                message,
                primed: false,
            })
        }
    }

    /// The glass, to paint visuals with. Its top-left is the island window's.
    pub fn brush(&self) -> windows::core::Result<CompositionBrush> {
        self.brush.cast()
    }

    /// Shift the brush for a visual whose top-left sits at (x, y) px in the
    /// island window (0, 0 for one that covers it).
    pub fn place(&self, x: f32, y: f32) {
        let _ = self.brush.SetOffset(Vector2 { X: -x, Y: -y });
    }

    /// Running and drawn at least once, so the brush shows the glass.
    pub fn ready(&self) -> bool {
        self.capture.is_some() && self.primed
    }

    /// Capture `monitor`, if not already. False if it can't.
    pub fn start(&mut self, monitor: HMONITOR) -> bool {
        if self.capture.as_ref().is_some_and(|c| c.monitor == monitor) {
            return true;
        }
        self.stop();
        match self.start_capture(monitor) {
            Ok(capture) => {
                self.capture = Some(capture);
                self.primed = false;
                true
            }
            Err(e) => {
                give_up(&format!("capture failed to start: {}", e.message()));
                false
            }
        }
    }

    pub fn stop(&mut self) {
        self.capture = None;
        self.primed = false;
    }

    fn start_capture(&self, monitor: HMONITOR) -> windows::core::Result<Capture> {
        unsafe {
            let interop = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
            let item: GraphicsCaptureItem = interop.CreateForMonitor(monitor)?;
            let size = item.Size()?;
            let device: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&self.dxgi)?.cast()?;
            let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&device, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, size)?;
            let (notify, message) = (self.notify.0, self.message);
            pool.FrameArrived(&windows::Foundation::TypedEventHandler::new(move |_, _| {
                let _ = PostMessageW(HWND(notify), message, WPARAM(0), LPARAM(0));
                Ok(())
            }))?;
            let session = pool.CreateCaptureSession(&item)?;
            let _ = session.SetIsCursorCaptureEnabled(false);
            // Never a yellow border around the screen: if Windows insists,
            // the island keeps the system blur.
            session.SetIsBorderRequired(false)?;
            session.StartCapture()?;

            let mut texture = None;
            self.device.CreateTexture2D(
                &D3D11_TEXTURE2D_DESC {
                    Width: size.Width as u32,
                    Height: size.Height as u32,
                    // A full mip chain, for the wide blur.
                    MipLevels: 0,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Usage: D3D11_USAGE_DEFAULT,
                    BindFlags: D3D11_BIND_FLAG(D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0),
                    MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS,
                    ..Default::default()
                },
                None,
                Some(&mut texture),
            )?;
            let texture = texture.unwrap();
            let mut view = None;
            self.device.CreateShaderResourceView(&texture, None, Some(&mut view))?;
            let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            GetMonitorInfoW(monitor, &mut info);
            Ok(Capture {
                _session: session,
                pool,
                texture,
                view: view.unwrap(),
                size: (size.Width as u32, size.Height as u32),
                origin: (info.rcMonitor.left, info.rcMonitor.top),
                monitor,
                held: None,
            })
        }
    }

    /// A frame arrived: keep the newest. True if there was one.
    pub fn take_frame(&mut self) -> bool {
        let Some(capture) = self.capture.as_mut() else { return false };
        let mut latest = None;
        while let Ok(frame) = capture.pool.TryGetNextFrame() {
            if let Some(old) = latest.replace(frame) {
                let _ = old.Close();
            }
        }
        let Some(frame) = latest else { return false };
        if let Some(old) = capture.held.replace(frame) {
            let _ = old.Close();
        }
        true
    }

    /// Copy the part of the held frame under `window` (desktop px, plus the
    /// lens's reach) into the texture the shader reads.
    fn copy(&mut self, window: RECT, reach: i32) {
        let Some(capture) = self.capture.as_ref() else { return };
        let Some(frame) = capture.held.as_ref() else { return };
        let _ = (|| -> windows::core::Result<()> {
            let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
            let source: ID3D11Texture2D = unsafe { access.GetInterface()? };
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            unsafe { source.GetDesc(&mut desc) };
            if (desc.Width, desc.Height) != capture.size {
                // The display changed size: start over on the next apply.
                return Err(windows::core::Error::from(windows::Win32::Foundation::E_FAIL));
            }
            let (w, h) = (capture.size.0 as i32, capture.size.1 as i32);
            let (x, y) = capture.origin;
            let region = D3D11_BOX {
                left: (window.left - x - reach).clamp(0, w) as u32,
                top: (window.top - y - reach).clamp(0, h) as u32,
                right: (window.right - x + reach).clamp(0, w) as u32,
                bottom: (window.bottom - y + reach).clamp(0, h) as u32,
                front: 0,
                back: 1,
            };
            if region.right > region.left && region.bottom > region.top {
                unsafe {
                    self.context.CopySubresourceRegion(&capture.texture, 0, region.left, region.top, 0, &source, 0, Some(&region));
                    self.context.GenerateMips(&capture.view);
                }
            }
            Ok(())
        })()
        .map(|_| self.primed = true)
        .map_err(|_| self.capture = None);
    }

    /// Draw the glass for `shapes` in the island window at `window` (desktop
    /// px), light turned `light` degrees from rest, at `scale` px per logical px.
    pub fn render(&mut self, window: RECT, shapes: &[LensShape], light: f32, scale: f32, tone: Tone) {
        if self.capture.is_none() || shapes.is_empty() {
            return;
        }
        // The bevel fits the smallest shape, so a slim pill isn't all edge.
        let smallest = shapes.iter().map(|s| s.half_height.min(s.half_width)).fold(f32::MAX, f32::min);
        let bevel = (BEVEL * scale).min(smallest * 0.8).max(2.0 * scale);
        let refraction = bevel * REFRACTION_PER_BEVEL;
        let blur = blur_for(tone.tint) * scale;
        let reach = (refraction * (1.0 + CHROMA) + blur).ceil() as i32 + 2;
        self.copy(window, reach);
        let Some(capture) = self.capture.as_ref() else { return };
        if !self.primed {
            return;
        }
        let (width, height) = ((window.right - window.left).max(1) as u32, (window.bottom - window.top).max(1) as u32);
        let mut c = Constants {
            origin: [(window.left - capture.origin.0) as f32, (window.top - capture.origin.1) as f32],
            screen_size: [capture.size.0 as f32, capture.size.1 as f32],
            bevel,
            refraction,
            blur_radius: blur,
            chroma: CHROMA,
            saturation: SATURATION,
            glass_light: tone.light.clamp(0.0, 1.0),
            light_angle: (LIGHT_REST_DEGREES + light).to_radians(),
            scale,
            tint: tone.tint.clamp(0.1, 0.9),
            edge_light: EDGE_LIGHT,
            ..Default::default()
        };
        for (i, s) in shapes.iter().take(2).enumerate() {
            c.rects[i] = [s.cx, s.cy, s.half_width, s.half_height];
            c.corners[i] = [s.top_radius, s.bottom_radius, s.power, 1.0];
        }
        let view = capture.view.clone();
        if let Err(e) = self.draw(width, height, &c, &view) {
            crate::elog!("[LENS] draw failed: {}", e.message());
        }
    }

    fn draw(&mut self, width: u32, height: u32, c: &Constants, screen: &ID3D11ShaderResourceView) -> windows::core::Result<()> {
        unsafe {
            if self.size != (width, height) {
                self.swapchain.ResizeBuffers(0, width, height, DXGI_FORMAT_UNKNOWN, 0)?;
                self.size = (width, height);
            }
            let target: ID3D11Texture2D = self.swapchain.GetBuffer(0)?;
            let mut rtv = None;
            self.device.CreateRenderTargetView(&target, None, Some(&mut rtv))?;
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context.Map(&self.constants, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped))?;
            std::ptr::copy_nonoverlapping(c as *const Constants as *const u8, mapped.pData as *mut u8, std::mem::size_of::<Constants>());
            self.context.Unmap(&self.constants, 0);
            self.context.OMSetRenderTargets(Some(&[rtv]), None);
            self.context.RSSetViewports(Some(&[D3D11_VIEWPORT { Width: width as f32, Height: height as f32, MaxDepth: 1.0, ..Default::default() }]));
            self.context.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            self.context.VSSetShader(&self.vs, None);
            self.context.PSSetShader(&self.ps, None);
            self.context.PSSetShaderResources(0, Some(&[Some(screen.clone())]));
            self.context.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            self.context.PSSetConstantBuffers(0, Some(&[Some(self.constants.clone())]));
            self.context.Draw(3, 0);
            self.context.OMSetRenderTargets(None, None);
            // No vsync wait: the compositor picks the frame up on its own beat.
            self.swapchain.Present(0, 0).ok()
        }
    }
}

fn swapchain(device: &ID3D11Device, width: u32, height: u32) -> windows::core::Result<IDXGISwapChain1> {
    unsafe {
        let factory: IDXGIFactory2 = CreateDXGIFactory2(0)?;
        factory.CreateSwapChainForComposition(
            device,
            &DXGI_SWAP_CHAIN_DESC1 {
                Width: width,
                Height: height,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                ..Default::default()
            },
            None,
        )
    }
}

fn compile(entry: PCSTR, target: PCSTR) -> windows::core::Result<ID3DBlob> {
    unsafe {
        let mut code = None;
        let mut errors = None;
        let result = D3DCompile(SHADER.as_ptr() as *const _, SHADER.len(), s!("lens.hlsl"), None, None, entry, target, 0, 0, &mut code, Some(&mut errors));
        if result.is_err() {
            if let Some(errors) = errors {
                crate::elog!("[LENS] shader: {}", String::from_utf8_lossy(blob(&errors)));
            }
        }
        result.map(|_| code.unwrap())
    }
}

fn blob(b: &ID3DBlob) -> &[u8] {
    unsafe { std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize()) }
}

#[cfg(test)]
mod tests {
    use super::blur_for;

    #[test]
    fn glass_runs_from_clear_to_frosted() {
        assert!((blur_for(0.1) - 3.0).abs() < 1e-4);
        assert!((blur_for(0.45) - 12.0).abs() < 1e-4);
        assert!((blur_for(0.9) - 22.0).abs() < 1e-4);
        assert!(blur_for(0.3) < blur_for(0.6));
    }
}
