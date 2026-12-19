//! Prototype: Mac-style liquid glass, drawn by FLOAT itself.
//!
//! Windows' own blur (the host backdrop brush) is strong and fixed, and can't
//! bend the view at the edges, so it can't look like Apple's glass. This
//! draws the glass with a shader (mac_glass.hlsl) from a capture of the
//! screen behind the window: a light blur, lens bending at the rim, a slight
//! colour split and a lit edge.
//!
//! The window is excluded from screen capture (it would otherwise capture
//! itself and show a ghost of its own glass), so it doesn't appear in
//! screenshots either. It redraws only when the screen changes or it moves.
//!
//!   cargo run --release --example mac_glass
//!   cargo run --release --example mac_glass -- --snapshot out.png [--panel]
//!
//! Drag it anywhere. Keys: Up/Down blur, Left/Right lens strength, B bevel,
//! C colour split, T tint, S pill/panel, L turn the light, P print the
//! settings, Esc quit. `--snapshot` renders the glass over the current
//! screen into a PNG and exits (for checking the look without a screenshot).

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;
use windows::core::{s, w, ComInterface, PCSTR};
use windows::Graphics::Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Foundation::{HMODULE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::{ID3DBlob, D3D_DRIVER_TYPE_HARDWARE, D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::{DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual};
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::UI::HiDpi::{GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const SHADER: &str = include_str!("mac_glass.hlsl");
const WM_FRAME: u32 = WM_APP + 1;
/// Room around the glass for its shadow, logical px.
const MARGIN: f32 = 36.0;

/// Mirrors `cbuffer Glass` in mac_glass.hlsl (16-byte rows).
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Constants {
    origin: [f32; 2],
    screen_size: [f32; 2],
    center: [f32; 2],
    half_size: [f32; 2],
    radius: f32,
    corner_power: f32,
    bevel: f32,
    refraction: f32,
    blur_radius: f32,
    chroma: f32,
    saturation: f32,
    light_angle: f32,
    tint: [f32; 4],
    scale: f32,
    rim_strength: f32,
    shadow_strength: f32,
    brightness: f32,
}

/// The look, in logical px. Tuned against macOS 26's glass.
#[derive(Clone, Copy, Debug)]
struct Look {
    panel: bool,
    blur: f32,
    refraction: f32,
    bevel: f32,
    chroma: f32,
    saturation: f32,
    tint: usize,
    light_degrees: f32,
    rim: f32,
    shadow: f32,
    brightness: f32,
}

impl Default for Look {
    fn default() -> Self {
        Look {
            panel: false,
            blur: 3.0,
            refraction: 22.0,
            bevel: 16.0,
            chroma: 0.12,
            saturation: 1.35,
            tint: 0,
            light_degrees: 225.0,
            rim: 0.55,
            shadow: 0.22,
            brightness: 0.03,
        }
    }
}

/// Clear, light and dark tints (rgb, amount).
const TINTS: [([f32; 3], f32, &str); 3] = [([1.0, 1.0, 1.0], 0.04, "clear"), ([1.0, 1.0, 1.0], 0.22, "light"), ([0.06, 0.06, 0.08], 0.38, "dark")];

impl Look {
    /// Logical size of the glass.
    fn size(&self) -> (f32, f32) {
        if self.panel { (620.0, 230.0) } else { (360.0, 72.0) }
    }
    fn corner(&self) -> (f32, f32) {
        // A pill is a true capsule; the panel has continuous corners.
        if self.panel { (38.0, 4.0) } else { (36.0, 2.0) }
    }
}

struct Gpu {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    dxgi: IDXGIDevice,
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    sampler: ID3D11SamplerState,
    constants: ID3D11Buffer,
}

impl Gpu {
    fn new() -> windows::core::Result<Gpu> {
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
            // The capture's frame callback runs on another thread.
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
            Ok(Gpu {
                dxgi: device.cast()?,
                device,
                context,
                vs: vs.unwrap(),
                ps: ps.unwrap(),
                sampler: sampler.unwrap(),
                constants: constants.unwrap(),
            })
        }
    }

    /// Draw the glass into `target` (width x height px).
    fn draw(&self, target: &ID3D11Texture2D, screen: &ID3D11ShaderResourceView, width: u32, height: u32, c: &Constants) -> windows::core::Result<()> {
        unsafe {
            let mut rtv = None;
            self.device.CreateRenderTargetView(target, None, Some(&mut rtv))?;
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context.Map(&self.constants, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped))?;
            std::ptr::copy_nonoverlapping(c as *const Constants as *const u8, mapped.pData as *mut u8, std::mem::size_of::<Constants>());
            self.context.Unmap(&self.constants, 0);
            self.context.ClearRenderTargetView(rtv.as_ref().unwrap(), [0.0f32, 0.0, 0.0, 0.0].as_ptr());
            self.context.OMSetRenderTargets(Some(&[rtv]), None);
            self.context.RSSetViewports(Some(&[D3D11_VIEWPORT { Width: width as f32, Height: height as f32, MaxDepth: 1.0, ..Default::default() }]));
            self.context.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            self.context.VSSetShader(&self.vs, None);
            self.context.PSSetShader(&self.ps, None);
            self.context.PSSetShaderResources(0, Some(&[Some(screen.clone())]));
            self.context.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            self.context.PSSetConstantBuffers(0, Some(&[Some(self.constants.clone())]));
            self.context.Draw(3, 0);
            Ok(())
        }
    }
}

fn compile(entry: PCSTR, target: PCSTR) -> windows::core::Result<ID3DBlob> {
    unsafe {
        let mut code = None;
        let mut errors = None;
        let result = D3DCompile(SHADER.as_ptr() as *const _, SHADER.len(), s!("mac_glass.hlsl"), None, None, entry, target, 0, 0, &mut code, Some(&mut errors));
        if let Some(errors) = errors {
            eprintln!("{}", String::from_utf8_lossy(blob(&errors)));
        }
        result.map(|_| code.unwrap())
    }
}

fn blob(b: &ID3DBlob) -> &[u8] {
    unsafe { std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize()) }
}

/// The monitor's capture, kept as one texture the shader samples.
struct Capture {
    _session: GraphicsCaptureSession,
    pool: Direct3D11CaptureFramePool,
    texture: ID3D11Texture2D,
    view: ID3D11ShaderResourceView,
    size: (u32, u32),
    /// Monitor top-left on the desktop.
    origin: (i32, i32),
    /// The newest frame, kept open so a moved window can copy its new
    /// area from it (the pool has two buffers: this and the next).
    held: std::cell::RefCell<Option<windows::Graphics::Capture::Direct3D11CaptureFrame>>,
}

static FRAMES: AtomicU32 = AtomicU32::new(0);

impl Capture {
    fn start(gpu: &Gpu, monitor: windows::Win32::Graphics::Gdi::HMONITOR, notify: HWND) -> windows::core::Result<Capture> {
        unsafe {
            let interop = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
            let item: GraphicsCaptureItem = interop.CreateForMonitor(monitor)?;
            let size = item.Size()?;
            let device: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&gpu.dxgi)?.cast()?;
            let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&device, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, size)?;
            let target = notify.0;
            pool.FrameArrived(&windows::Foundation::TypedEventHandler::new(move |_, _| {
                FRAMES.fetch_add(1, Ordering::Relaxed);
                let _ = PostMessageW(HWND(target), WM_FRAME, WPARAM(0), LPARAM(0));
                Ok(())
            }))?;
            let session = pool.CreateCaptureSession(&item)?;
            let _ = session.SetIsCursorCaptureEnabled(false);
            // Windows 11: no yellow border around the captured screen.
            if let Err(e) = session.SetIsBorderRequired(false) {
                eprintln!("capture border stays on: {}", e.message());
            }
            session.StartCapture()?;

            let mut texture = None;
            gpu.device.CreateTexture2D(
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
            gpu.device.CreateShaderResourceView(&texture, None, Some(&mut view))?;
            let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            GetMonitorInfoW(monitor, &mut info);
            Ok(Capture {
                _session: session,
                pool,
                texture,
                view: view.unwrap(),
                size: (size.Width as u32, size.Height as u32),
                origin: (info.rcMonitor.left, info.rcMonitor.top),
                held: Default::default(),
            })
        }
    }

    /// Take the newest frame, if any arrived, and copy the part under
    /// `area` (capture px; None = all of it). True when a frame arrived.
    fn update(&self, gpu: &Gpu, area: Option<RECT>) -> bool {
        let mut latest = None;
        while let Ok(frame) = self.pool.TryGetNextFrame() {
            if let Some(old) = latest.replace(frame) {
                let _ = old.Close();
            }
        }
        let Some(frame) = latest else { return false };
        if let Some(old) = self.held.borrow_mut().replace(frame) {
            let _ = old.Close();
        }
        self.copy(gpu, area);
        true
    }

    /// Copy `area` of the held frame into the texture the shader reads.
    fn copy(&self, gpu: &Gpu, area: Option<RECT>) {
        let held = self.held.borrow();
        let Some(frame) = held.as_ref() else { return };
        let _ = (|| -> windows::core::Result<()> {
            let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
            let source: ID3D11Texture2D = unsafe { access.GetInterface()? };
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            unsafe { source.GetDesc(&mut desc) };
            if (desc.Width, desc.Height) != self.size {
                return Ok(());
            }
            let area = area.or(Some(RECT { left: 0, top: 0, right: self.size.0 as i32, bottom: self.size.1 as i32 }));
            match area {
                None => {}
                Some(r) => {
                    let (w, h) = (self.size.0 as i32, self.size.1 as i32);
                    let region = D3D11_BOX {
                        left: r.left.clamp(0, w) as u32,
                        top: r.top.clamp(0, h) as u32,
                        right: r.right.clamp(0, w) as u32,
                        bottom: r.bottom.clamp(0, h) as u32,
                        front: 0,
                        back: 1,
                    };
                    if region.right > region.left && region.bottom > region.top {
                        unsafe {
                            gpu.context.CopySubresourceRegion(&self.texture, 0, region.left, region.top, 0, &source, 0, Some(&region));
                            gpu.context.GenerateMips(&self.view);
                        }
                    }
                }
            }
            Ok(())
        })();
    }
}

/// The window's swap chain, shown through DirectComposition so it can be
/// transparent around the glass.
struct Surface {
    _target: IDCompositionTarget,
    _visual: IDCompositionVisual,
    dcomp: IDCompositionDevice,
    swapchain: IDXGISwapChain1,
    size: (u32, u32),
}

impl Surface {
    fn new(gpu: &Gpu, hwnd: HWND, width: u32, height: u32) -> windows::core::Result<Surface> {
        unsafe {
            let factory: IDXGIFactory2 = CreateDXGIFactory2(0)?;
            let swapchain = factory.CreateSwapChainForComposition(
                &gpu.device,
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
            )?;
            let dcomp: IDCompositionDevice = DCompositionCreateDevice(&gpu.dxgi)?;
            let target = dcomp.CreateTargetForHwnd(hwnd, true)?;
            let visual = dcomp.CreateVisual()?;
            visual.SetContent(&swapchain)?;
            target.SetRoot(&visual)?;
            dcomp.Commit()?;
            Ok(Surface { _target: target, _visual: visual, dcomp, swapchain, size: (width, height) })
        }
    }

    fn resize(&mut self, width: u32, height: u32) -> windows::core::Result<()> {
        if self.size == (width, height) {
            return Ok(());
        }
        unsafe { self.swapchain.ResizeBuffers(0, width, height, DXGI_FORMAT_UNKNOWN, 0)? };
        self.size = (width, height);
        unsafe { self.dcomp.Commit() }
    }
}

struct App {
    gpu: Gpu,
    capture: Capture,
    surface: Surface,
    look: Look,
    hwnd: HWND,
    draws: u32,
    draw_time: std::time::Duration,
}

impl App {
    fn scale(&self) -> f32 {
        unsafe { GetDpiForWindow(self.hwnd) as f32 / 96.0 }
    }

    /// Window size in px for the current look.
    fn window_size(look: &Look, scale: f32) -> (u32, u32) {
        let (w, h) = look.size();
        (((w + MARGIN * 2.0) * scale).round() as u32, ((h + MARGIN * 2.0) * scale).round() as u32)
    }

    /// The capture area the glass can show: the window plus the lens's reach.
    fn area(&self) -> RECT {
        let mut w = RECT::default();
        unsafe { GetWindowRect(self.hwnd, &mut w) };
        let reach = ((self.look.refraction.abs() * 1.4 + self.look.blur) * self.scale()).ceil() as i32 + 4;
        let (x, y) = self.capture.origin;
        RECT { left: w.left - x - reach, top: w.top - y - reach, right: w.right - x + reach, bottom: w.bottom - y + reach }
    }

    fn constants(&self, window: RECT) -> Constants {
        constants_for(&self.look, self.scale(), window, &self.capture)
    }

    fn render(&mut self) {
        let started = Instant::now();
        let mut window = RECT::default();
        unsafe { GetWindowRect(self.hwnd, &mut window) };
        let (width, height) = ((window.right - window.left) as u32, (window.bottom - window.top) as u32);
        if self.surface.resize(width, height).is_err() {
            return;
        }
        let constants = self.constants(window);
        let result = (|| -> windows::core::Result<()> {
            let back: ID3D11Texture2D = unsafe { self.surface.swapchain.GetBuffer(0)? };
            self.gpu.draw(&back, &self.capture.view, width, height, &constants)?;
            unsafe { self.surface.swapchain.Present(1, 0).ok() }
        })();
        if let Err(e) = result {
            eprintln!("draw failed: {}", e.message());
        }
        self.draws += 1;
        self.draw_time += started.elapsed();
    }

    fn apply_size(&mut self) {
        let scale = self.scale();
        let (width, height) = App::window_size(&self.look, scale);
        let mut window = RECT::default();
        unsafe {
            GetWindowRect(self.hwnd, &mut window);
            // Keep it centred where it was.
            let cx = (window.left + window.right) / 2;
            let cy = (window.top + window.bottom) / 2;
            SetWindowPos(self.hwnd, HWND_TOPMOST, cx - width as i32 / 2, cy - height as i32 / 2, width as i32, height as i32, SWP_NOACTIVATE);
        }
        self.render();
    }

    fn key(&mut self, key: VIRTUAL_KEY) {
        let l = &mut self.look;
        match key {
            VK_UP => l.blur = (l.blur + 0.5).min(30.0),
            VK_DOWN => l.blur = (l.blur - 0.5).max(0.0),
            VK_RIGHT => l.refraction = (l.refraction + 2.0).min(80.0),
            VK_LEFT => l.refraction = (l.refraction - 2.0).max(-80.0),
            VK_B => l.bevel = if l.bevel >= 36.0 { 8.0 } else { l.bevel + 4.0 },
            VK_C => l.chroma = if l.chroma >= 0.3 { 0.0 } else { l.chroma + 0.06 },
            VK_T => l.tint = (l.tint + 1) % TINTS.len(),
            VK_L => l.light_degrees = (l.light_degrees + 15.0) % 360.0,
            VK_S => {
                l.panel = !l.panel;
                self.apply_size();
                self.print();
                return;
            }
            VK_P => {
                self.print();
                return;
            }
            VK_ESCAPE => unsafe {
                PostQuitMessage(0);
                return;
            },
            _ => return,
        }
        self.render();
        self.print();
    }

    fn print(&self) {
        let l = &self.look;
        let average = if self.draws > 0 { self.draw_time / self.draws } else { Default::default() };
        println!(
            "{} | blur {:.1}px  lens {:.0}px  bevel {:.0}px  colour split {:.2}  tint {}  light {:.0}°  | {} draws, {:?} each, {} capture frames",
            if l.panel { "panel" } else { "pill" },
            l.blur,
            l.refraction,
            l.bevel,
            l.chroma,
            TINTS[l.tint].2,
            l.light_degrees,
            self.draws,
            average,
            FRAMES.load(Ordering::Relaxed)
        );
    }
}

thread_local! {
    static APP: std::cell::RefCell<Option<App>> = const { std::cell::RefCell::new(None) };
}

fn with_app(f: impl FnOnce(&mut App)) {
    APP.with(|app| {
        if let Ok(mut app) = app.try_borrow_mut() {
            if let Some(app) = app.as_mut() {
                f(app);
            }
        }
    });
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        // Drag from anywhere.
        WM_NCHITTEST => LRESULT(HTCAPTION as isize),
        WM_FRAME => {
            with_app(|app| {
                let area = app.area();
                if app.capture.update(&app.gpu, Some(area)) {
                    app.render();
                }
            });
            LRESULT(0)
        }
        // The capture leaves this window out, so moving it brings no new
        // frame: redraw from the last one.
        WM_MOVING | WM_WINDOWPOSCHANGED => {
            with_app(|app| {
                let area = app.area();
                app.capture.copy(&app.gpu, Some(area));
                app.render();
            });
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_KEYDOWN => {
            with_app(|app| app.key(VIRTUAL_KEY(wparam.0 as u16)));
            LRESULT(0)
        }
        WM_TIMER => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// A plain texture to draw into or read back from.
fn texture(gpu: &Gpu, width: u32, height: u32, bind: D3D11_BIND_FLAG, usage: D3D11_USAGE, cpu: D3D11_CPU_ACCESS_FLAG) -> windows::core::Result<ID3D11Texture2D> {
    let mut texture = None;
    unsafe {
        gpu.device.CreateTexture2D(
            &D3D11_TEXTURE2D_DESC {
                Width: width,
                Height: height,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: usage,
                BindFlags: bind,
                CPUAccessFlags: cpu,
                ..Default::default()
            },
            None,
            Some(&mut texture),
        )?;
    }
    Ok(texture.unwrap())
}

/// BGRA pixels of a region of `source`, tightly packed.
fn read(gpu: &Gpu, source: &ID3D11Texture2D, left: u32, top: u32, width: u32, height: u32) -> windows::core::Result<Vec<u8>> {
    let staging = texture(gpu, width, height, D3D11_BIND_FLAG(0), D3D11_USAGE_STAGING, D3D11_CPU_ACCESS_READ)?;
    unsafe {
        let region = D3D11_BOX { left, top, front: 0, right: left + width, bottom: top + height, back: 1 };
        gpu.context.CopySubresourceRegion(&staging, 0, 0, 0, 0, source, 0, Some(&region));
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        gpu.context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
        let mut out = Vec::with_capacity((width * height * 4) as usize);
        for row in 0..height {
            let start = (mapped.pData as *const u8).add((row * mapped.RowPitch) as usize);
            out.extend_from_slice(std::slice::from_raw_parts(start, (width * 4) as usize));
        }
        gpu.context.Unmap(&staging, 0);
        Ok(out)
    }
}

/// Render once over the current screen (top middle, where the island lives)
/// and save it as a PNG composited over what's behind: the live window can't
/// be screenshotted, since it's excluded from capture.
fn snapshot(gpu: &Gpu, look: Look, path: &str) -> windows::core::Result<()> {
    unsafe {
        let monitor = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let instance = GetModuleHandleW(None)?;
        let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), w!("MacGlass"), w!(""), WS_POPUP, 0, 0, 1, 1, None, None, instance, None);
        let capture = Capture::start(gpu, monitor, hwnd)?;
        let started = Instant::now();
        while !capture.update(gpu, None) {
            if started.elapsed().as_secs() > 3 {
                eprintln!("no frame arrived");
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        let scale = GetDpiForWindow(hwnd) as f32 / 96.0;
        let (width, height) = App::window_size(&look, scale);
        let left = (capture.size.0 - width) / 2;
        let top = (12.0 * scale) as u32;
        let window = RECT {
            left: capture.origin.0 + left as i32,
            top: capture.origin.1 + top as i32,
            right: capture.origin.0 + (left + width) as i32,
            bottom: capture.origin.1 + (top + height) as i32,
        };
        let constants = constants_for(&look, scale, window, &capture);
        let target = texture(gpu, width, height, D3D11_BIND_RENDER_TARGET, D3D11_USAGE_DEFAULT, D3D11_CPU_ACCESS_FLAG(0))?;
        gpu.draw(&target, &capture.view, width, height, &constants)?;
        let glass = read(gpu, &target, 0, 0, width, height)?;
        let behind = read(gpu, &capture.texture, left, top, width, height)?;
        // Premultiplied glass over the screen; BGRA to RGBA.
        let mut rgba = Vec::with_capacity(glass.len());
        for (g, b) in glass.chunks_exact(4).zip(behind.chunks_exact(4)) {
            let a = g[3] as f32 / 255.0;
            for channel in [2, 1, 0] {
                rgba.push((g[channel] as f32 + b[channel] as f32 * (1.0 - a)).min(255.0) as u8);
            }
            rgba.push(255);
        }
        let file = std::fs::File::create(path).map_err(|_| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?;
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|_| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?;
        writer.write_image_data(&rgba).map_err(|_| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?;
        println!("saved {path} ({width}x{height})");
        Ok(())
    }
}

/// The shader's inputs for `look` in a window at `window` (desktop px).
fn constants_for(look: &Look, scale: f32, window: RECT, capture: &Capture) -> Constants {
    let (w, h) = look.size();
    let (radius, power) = look.corner();
    let (tint, amount, _) = TINTS[look.tint];
    let width = (window.right - window.left) as f32;
    let height = (window.bottom - window.top) as f32;
    Constants {
        origin: [(window.left - capture.origin.0) as f32, (window.top - capture.origin.1) as f32],
        screen_size: [capture.size.0 as f32, capture.size.1 as f32],
        center: [width / 2.0, height / 2.0],
        half_size: [w * scale / 2.0, h * scale / 2.0],
        radius: radius * scale,
        corner_power: power,
        bevel: look.bevel * scale,
        refraction: look.refraction * scale,
        blur_radius: look.blur * scale,
        chroma: look.chroma,
        saturation: look.saturation,
        light_angle: look.light_degrees.to_radians(),
        tint: [tint[0], tint[1], tint[2], amount],
        scale,
        rim_strength: look.rim,
        shadow_strength: look.shadow,
        brightness: look.brightness,
    }
}

fn main() -> windows::core::Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let args: Vec<String> = std::env::args().collect();
        let mut look = Look::default();
        look.panel = args.iter().any(|a| a == "--panel");
        // --blur 3 --lens 22 --bevel 16 --chroma 0.1 --tint 1 --light 225 --rim 0.5 --sat 1.3 --bright 0
        let value = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).and_then(|v| v.parse::<f32>().ok());
        if let Some(v) = value("--blur") { look.blur = v; }
        if let Some(v) = value("--lens") { look.refraction = v; }
        if let Some(v) = value("--bevel") { look.bevel = v; }
        if let Some(v) = value("--chroma") { look.chroma = v; }
        if let Some(v) = value("--tint") { look.tint = (v as usize).min(TINTS.len() - 1); }
        if let Some(v) = value("--light") { look.light_degrees = v; }
        if let Some(v) = value("--rim") { look.rim = v; }
        if let Some(v) = value("--sat") { look.saturation = v; }
        if let Some(v) = value("--bright") { look.brightness = v; }

        let instance = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: instance.into(),
            lpszClassName: w!("MacGlass"),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        });
        let gpu = Gpu::new()?;

        if let Some(i) = args.iter().position(|a| a == "--snapshot") {
            let path = args.get(i + 1).cloned().unwrap_or_else(|| "mac_glass.png".into());
            return snapshot(&gpu, look, &path);
        }

        // Top middle of the primary screen, like the island.
        let monitor = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        GetMonitorInfoW(monitor, &mut info);
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP,
            w!("MacGlass"),
            w!("Mac glass"),
            WS_POPUP,
            0,
            0,
            10,
            10,
            None,
            None,
            instance,
            None,
        );
        // Leave this window out of every capture, ours included.
        if !SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE).as_bool() {
            eprintln!("couldn't exclude the window from capture; the glass will see itself");
        }
        let scale = GetDpiForWindow(hwnd) as f32 / 96.0;
        let (width, height) = App::window_size(&look, scale);
        let left = (info.rcMonitor.left + info.rcMonitor.right - width as i32) / 2;
        let top = info.rcMonitor.top + (120.0 * scale) as i32;
        SetWindowPos(hwnd, HWND_TOPMOST, left, top, width as i32, height as i32, SWP_NOACTIVATE);

        let capture = Capture::start(&gpu, MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), hwnd)?;
        let surface = Surface::new(&gpu, hwnd, width, height)?;
        APP.with(|app| *app.borrow_mut() = Some(App { gpu, capture, surface, look, hwnd, draws: 0, draw_time: Default::default() }));
        ShowWindow(hwnd, SW_SHOW);
        // --seconds N: quit by itself (for measuring).
        if let Some(seconds) = value("--seconds") {
            SetTimer(hwnd, 1, (seconds * 1000.0) as u32, None);
        }
        with_app(|app| {
            app.render();
            app.print();
        });
        println!("Drag the glass around. Up/Down blur, Left/Right lens, B bevel, C colour split, T tint, S pill/panel, L light, P print, Esc quit.");

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        with_app(|app| app.print());
        Ok(())
    }
}
