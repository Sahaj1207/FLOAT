//! Prototype: the island's shape animated by the Windows compositor.
//!
//! The pill (a true capsule) and the panel (iOS continuous corners) are each
//! built as a vector outline with the same construction as the app's
//! src/island/shape.ts, every segment a cubic so the two can be
//! interpolated. A spring in the compositor drives an AnimationController
//! that scrubs between them, and the glass, tint and lit rim are all clipped
//! by that one outline, so they move together at the display's refresh rate
//! with no per-frame work in this process.
//!
//!   cargo run --release --example liquid_proto -- [--solid] [--seconds 12]
//!
//! `--standin` shows only the stand-in desktop, placed just beneath FLOAT's
//! own island, so the real island can be recorded without the real screen.

use std::time::Duration;
use windows::core::{implement, w, ComInterface, GUID, HSTRING, PCWSTR};
use windows::Foundation::Numerics::{Vector2, Vector3};
use windows::Foundation::{IPropertyValue, IReference, PropertyValue, TimeSpan};
use windows::Graphics::Effects::{IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectSource_Impl, IGraphicsEffect_Impl};
use windows::Graphics::{IGeometrySource2D, IGeometrySource2D_Impl};
use windows::Win32::Foundation::{BOOL, E_INVALIDARG, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_BEZIER_SEGMENT, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED, D2D_POINT_2F};
use windows::Win32::Graphics::Direct2D::{D2D1CreateFactory, ID2D1Factory, ID2D1Factory1, ID2D1Geometry, D2D1_FACTORY_TYPE_SINGLE_THREADED};
use windows::Win32::Graphics::Dwm::{DwmGetCompositionTimingInfo, DwmSetWindowAttribute, DWMWA_USE_HOSTBACKDROPBRUSH, DWM_TIMING_INFO};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::Graphics::Direct2D::{
    IGeometrySource2DInterop, IGeometrySource2DInterop_Impl, IGraphicsEffectD2D1Interop, IGraphicsEffectD2D1Interop_Impl, GRAPHICS_EFFECT_PROPERTY_MAPPING,
};
use windows::Win32::System::WinRT::{CreateDispatcherQueueController, DispatcherQueueOptions, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT};
use windows::Win32::UI::HiDpi::{GetDpiForSystem, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Color;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;

// ---- Geometry: the same continuous-corner construction as src/island/shape.ts ----

#[derive(Clone, Copy)]
struct Corner {
    smoothing: f32,
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    p: f32,
    s: f32,
    r: f32,
}

fn corner(r: f32, smoothing: f32, budget: f32) -> Corner {
    let r = r.clamp(0.01, budget);
    let smoothing = smoothing.clamp(0.0, (budget / r - 1.0).max(0.0));
    let p = (1.0 + smoothing) * r;
    let arc = 90.0 * (1.0 - smoothing);
    let s = (arc / 2.0f32).to_radians().sin() * r * std::f32::consts::SQRT_2;
    let alpha = (90.0 - arc) / 2.0;
    let p3_to_p4 = r * (alpha / 2.0f32).to_radians().tan();
    let beta = 45.0 * smoothing;
    let c = p3_to_p4 * beta.to_radians().cos();
    let d = c * beta.to_radians().tan();
    let b = (p - s - c - d) / 3.0;
    Corner { smoothing, a: 2.0 * b, b, c, d, p, s, r }
}

fn pt(x: f32, y: f32) -> D2D_POINT_2F {
    D2D_POINT_2F { x, y }
}

/// Outline of a w x h shape with continuous corners, clockwise from the top
/// left. Lines and cubics only, the same segments for every size, so the
/// compositor can morph one outline into another.
fn shape_path(factory: &ID2D1Factory1, x0: f32, y0: f32, w: f32, h: f32, r: f32, smoothing: f32) -> windows::core::Result<ID2D1Geometry> {
    let k = corner(r, smoothing, w.min(h) / 2.0);
    let geometry = unsafe { factory.CreatePathGeometry()? };
    let sink = unsafe { geometry.Open()? };
    // Each corner: where it starts, the direction along the edge (u), and toward the next edge (v).
    let corners = [
        ((x0 + w - k.p, y0), (1.0f32, 0.0f32), (0.0f32, 1.0f32)),
        ((x0 + w, y0 + h - k.p), (0.0, 1.0), (-1.0, 0.0)),
        ((x0 + k.p, y0 + h), (-1.0, 0.0), (0.0, -1.0)),
        ((x0, y0 + k.p), (0.0, -1.0), (1.0, 0.0)),
    ];
    unsafe {
        sink.BeginFigure(pt(x0 + k.p, y0), D2D1_FIGURE_BEGIN_FILLED);
        for ((px, py), (ux, uy), (vx, vy)) in corners {
            sink.AddLine(pt(px, py));
            let at = |x: f32, y: f32, du: f32, dv: f32| pt(x + du * ux + dv * vx, y + du * uy + dv * vy);
            let e1 = at(px, py, k.a + k.b + k.c, k.d);
            sink.AddBezier(&D2D1_BEZIER_SEGMENT { point1: at(px, py, k.a, 0.0), point2: at(px, py, k.a + k.b, 0.0), point3: e1 });
            // The circular part as one cubic.
            let q = at(e1.x, e1.y, k.s, k.s);
            let center = at(px, py, k.p - k.r, k.r);
            let sweep = (90.0 * (1.0 - k.smoothing)).to_radians();
            let reach = 4.0 / 3.0 * (sweep / 4.0).tan() * k.r;
            let tangent = |e: D2D_POINT_2F| {
                let (dx, dy) = (e.x - center.x, e.y - center.y);
                let len = (dx * dx + dy * dy).sqrt().max(1e-6);
                (-dy / len, dx / len)
            };
            let (t1, t2) = (tangent(e1), tangent(q));
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: pt(e1.x + reach * t1.0, e1.y + reach * t1.1),
                point2: pt(q.x - reach * t2.0, q.y - reach * t2.1),
                point3: q,
            });
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: at(q.x, q.y, k.d, k.c),
                point2: at(q.x, q.y, k.d, k.b + k.c),
                point3: at(q.x, q.y, k.d, k.a + k.b + k.c),
            });
        }
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        sink.Close()?;
    }
    geometry.cast()
}

/// Hands Direct2D geometry to the compositor.
#[implement(IGeometrySource2D, IGeometrySource2DInterop)]
struct Geometry(ID2D1Geometry);

impl IGeometrySource2D_Impl for Geometry {}
impl IGeometrySource2DInterop_Impl for Geometry {
    fn GetGeometry(&self) -> windows::core::Result<ID2D1Geometry> {
        Ok(self.0.clone())
    }
    fn TryGetGeometryUsingFactory(&self, _: Option<&ID2D1Factory>) -> windows::core::Result<ID2D1Geometry> {
        Ok(self.0.clone())
    }
}

// ---- The glass's colour boost (as in backdrop.rs) ----

const CLSID_COLOR_MATRIX: GUID = GUID::from_u128(0x921f03d6_641c_47df_852d_b4bb6153ae11);

#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct Saturate {
    source: IGraphicsEffectSource,
    matrix: [f32; 20],
}

impl IGraphicsEffect_Impl for Saturate {
    fn Name(&self) -> windows::core::Result<HSTRING> {
        Ok(HSTRING::from("saturate"))
    }
    fn SetName(&self, _: &HSTRING) -> windows::core::Result<()> {
        Ok(())
    }
}
impl IGraphicsEffectSource_Impl for Saturate {}
impl IGraphicsEffectD2D1Interop_Impl for Saturate {
    fn GetEffectId(&self) -> windows::core::Result<GUID> {
        Ok(CLSID_COLOR_MATRIX)
    }
    fn GetNamedPropertyMapping(&self, _: &PCWSTR, _: *mut u32, _: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING) -> windows::core::Result<()> {
        Err(E_INVALIDARG.into())
    }
    fn GetPropertyCount(&self) -> windows::core::Result<u32> {
        Ok(3)
    }
    fn GetProperty(&self, index: u32) -> windows::core::Result<IPropertyValue> {
        match index {
            0 => PropertyValue::CreateSingleArray(&self.matrix)?.cast(),
            1 => PropertyValue::CreateUInt32(1)?.cast(),
            2 => PropertyValue::CreateBoolean(true)?.cast(),
            _ => Err(E_INVALIDARG.into()),
        }
    }
    fn GetSource(&self, index: u32) -> windows::core::Result<IGraphicsEffectSource> {
        if index == 0 {
            Ok(self.source.clone())
        } else {
            Err(E_INVALIDARG.into())
        }
    }
    fn GetSourceCount(&self) -> windows::core::Result<u32> {
        Ok(1)
    }
}

fn glass_brush(compositor: &Compositor) -> windows::core::Result<CompositionBrush> {
    let amount = 1.7f32;
    let luma = [0.2126f32, 0.7152, 0.0722];
    let mut matrix = [0.0f32; 20];
    for (i, w) in luma.iter().enumerate() {
        for j in 0..3 {
            matrix[i * 4 + j] = w * (1.0 - amount) + if i == j { amount } else { 0.0 };
        }
    }
    matrix[15] = 1.0;
    let source: IGraphicsEffectSource = CompositionEffectSourceParameter::Create(&HSTRING::from("backdrop"))?.cast()?;
    let effect: IGraphicsEffect = Saturate { source, matrix }.into();
    let brush = compositor.CreateEffectFactory(&effect)?.CreateBrush()?;
    brush.SetSourceParameter(&HSTRING::from("backdrop"), &compositor.CreateHostBackdropBrush()?)?;
    brush.cast()
}

// ---- A stand-in desktop, so recordings never show the real screen ----

fn build_backdrop(compositor: &Compositor, hwnd: HWND, w: f32, h: f32, scale: f32) -> windows::core::Result<DesktopWindowTarget> {
    let target = unsafe { compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd, false)? };
    let root = compositor.CreateSpriteVisual()?;
    root.SetSize(Vector2 { X: w, Y: h })?;
    let wall = compositor.CreateLinearGradientBrush()?;
    wall.SetStartPoint(Vector2 { X: 0.0, Y: 0.0 })?;
    wall.SetEndPoint(Vector2 { X: 1.0, Y: 1.0 })?;
    for (offset, (r, g, b)) in [(0.0, (0x5b, 0x3f, 0xd6)), (0.55, (0xd9, 0x46, 0xa8)), (1.0, (0xff, 0x7a, 0x59))] {
        wall.ColorStops()?.Append(&compositor.CreateColorGradientStopWithOffsetAndColor(offset, Color { A: 255, R: r, G: g, B: b })?)?;
    }
    root.SetBrush(&wall)?;
    // A "window" with a colourful photo and lines of text, for the glass to blur.
    let card = |x: f32, y: f32, cw: f32, ch: f32, c: Color| -> windows::core::Result<()> {
        let v = compositor.CreateSpriteVisual()?;
        v.SetBrush(&compositor.CreateColorBrushWithColor(c)?)?;
        v.SetOffset(Vector3 { X: x * scale, Y: y * scale, Z: 0.0 })?;
        v.SetSize(Vector2 { X: cw * scale, Y: ch * scale })?;
        root.Children()?.InsertAtTop(&v)?;
        Ok(())
    };
    card(150.0, 40.0, 440.0, 260.0, Color { A: 255, R: 24, G: 24, B: 30 })?;
    card(150.0, 40.0, 220.0, 110.0, Color { A: 255, R: 255, G: 179, B: 71 })?;
    card(370.0, 40.0, 220.0, 110.0, Color { A: 255, R: 62, G: 199, B: 255 })?;
    for (i, width) in [380.0, 300.0, 340.0, 220.0, 360.0].iter().enumerate() {
        card(176.0, 172.0 + i as f32 * 24.0, *width, 10.0, Color { A: 200, R: 255, G: 255, B: 255 })?;
    }
    target.SetRoot(&root)?;
    Ok(target)
}

// ---- The island ----

struct Island {
    _target: DesktopWindowTarget,
    _controller: AnimationController,
    compositor: Compositor,
    props: CompositionPropertySet,
    open: bool,
}

thread_local! {
    static ISLAND: std::cell::RefCell<Option<Island>> = const { std::cell::RefCell::new(None) };
}

fn build(compositor: Compositor, hwnd: HWND, scale: f32, window_w: f32, solid: bool) -> windows::core::Result<Island> {
    let target = unsafe { compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd, true)? };
    let root = compositor.CreateContainerVisual()?;
    target.SetRoot(&root)?;
    let factory: ID2D1Factory1 = unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };

    // Pill: a true capsule (no smoothing fits). Panel: iOS continuous corners.
    let (pill_w, pill_h) = (262.0 * scale, 37.0 * scale);
    let (panel_w, panel_h, panel_r) = (580.0 * scale, 244.0 * scale, 30.0 * scale);
    let top = 12.0 * scale;
    let outline = |w: f32, h: f32, r: f32, smoothing: f32| -> windows::core::Result<CompositionPath> {
        let source: IGeometrySource2D = Geometry(shape_path(&factory, (window_w - w) / 2.0, top, w, h, r, smoothing)?).into();
        CompositionPath::Create(&source)
    };
    // A little smaller than the pill and a little bigger than the panel at the
    // ends, so the spring's overshoot reads as a real bounce.
    let linear = compositor.CreateLinearEasingFunction()?;
    let path = compositor.CreatePathKeyFrameAnimation()?;
    path.SetDuration(TimeSpan { Duration: 10_000_000 })?;
    path.InsertKeyFrameWithEasingFunction(0.0, &outline(pill_w * 0.94, pill_h * 0.94, pill_h * 0.47, 0.0)?, &linear)?;
    path.InsertKeyFrameWithEasingFunction(0.1, &outline(pill_w, pill_h, pill_h / 2.0, 0.0)?, &linear)?;
    path.InsertKeyFrameWithEasingFunction(0.9, &outline(panel_w, panel_h, panel_r, 0.6)?, &linear)?;
    path.InsertKeyFrameWithEasingFunction(1.0, &outline(panel_w * 1.03, panel_h * 1.03, panel_r * 1.03, 0.6)?, &linear)?;

    // The spring lives in P (0 = pill, 1 = panel); the controller scrubs the outline by it.
    let props = compositor.CreatePropertySet()?;
    props.InsertScalar(&HSTRING::from("P"), 0.0)?;
    let controller = compositor.CreateAnimationController()?;
    controller.Pause()?;
    let scrub = compositor.CreateExpressionAnimationWithExpression(&HSTRING::from("Clamp(0.1 + 0.8 * island.P, 0, 1)"))?;
    scrub.SetReferenceParameter(&HSTRING::from("island"), &props)?;
    controller.StartAnimation(&HSTRING::from("Progress"), &scrub)?;
    let geometry = compositor.CreatePathGeometry()?;
    geometry.StartAnimationWithController(&HSTRING::from("Path"), &path, &controller)?;

    let size = Vector2 { X: window_w, Y: panel_h * 1.2 + top };
    let layer = |brush: &CompositionBrush| -> windows::core::Result<()> {
        let v = compositor.CreateSpriteVisual()?;
        v.SetBrush(brush)?;
        v.SetSize(size)?;
        v.SetClip(&compositor.CreateGeometricClipWithGeometry(&geometry)?)?;
        root.Children()?.InsertAtTop(&v)?;
        Ok(())
    };
    if solid {
        layer(&compositor.CreateColorBrushWithColor(Color { A: 255, R: 0, G: 0, B: 0 })?.cast()?)?;
    } else {
        layer(&glass_brush(&compositor)?)?;
        layer(&compositor.CreateColorBrushWithColor(Color { A: 56, R: 22, G: 22, B: 28 })?.cast()?)?;
    }
    // Lit rim: bright on the top-left and bottom-right corners.
    let rim = compositor.CreateLinearGradientBrush()?;
    rim.SetStartPoint(Vector2 { X: 0.0, Y: 0.0 })?;
    rim.SetEndPoint(Vector2 { X: 1.0, Y: 1.0 })?;
    for (offset, alpha) in [(0.0, 230u8), (0.18, 77), (0.45, 26), (0.6, 26), (0.85, 115), (1.0, 180)] {
        rim.ColorStops()?.Append(&compositor.CreateColorGradientStopWithOffsetAndColor(offset, Color { A: alpha, R: 255, G: 255, B: 255 })?)?;
    }
    let shapes = compositor.CreateShapeVisual()?;
    shapes.SetSize(size)?;
    let stroke = compositor.CreateSpriteShapeWithGeometry(&geometry)?;
    stroke.SetStrokeBrush(&rim)?;
    stroke.SetStrokeThickness(1.2 * scale)?;
    shapes.Shapes()?.Append(&stroke)?;
    root.Children()?.InsertAtTop(&shapes)?;

    Ok(Island { _target: target, _controller: controller, compositor, props, open: false })
}

/// Retarget the spring, iOS-like. Starting a new spring mid-flight keeps the
/// current position and velocity, so an interruption never jumps.
fn toggle() {
    ISLAND.with(|cell| {
        if let Some(island) = cell.borrow_mut().as_mut() {
            island.open = !island.open;
            let spring = island.compositor.CreateSpringScalarAnimation().unwrap();
            let target: IReference<f32> = PropertyValue::CreateSingle(if island.open { 1.0 } else { 0.0 }).unwrap().cast().unwrap();
            spring.SetFinalValue(&target).unwrap();
            // `--spring <period s> <damping>` for calibration runs.
            let args: Vec<String> = std::env::args().collect();
            let (period, damping) = args.iter().position(|a| a == "--spring").map_or((0.42, 0.72), |i| {
                (args[i + 1].parse().unwrap_or(0.42), args[i + 2].parse().unwrap_or(0.72))
            });
            spring.SetDampingRatio(damping).unwrap();
            spring.SetPeriod(TimeSpan { Duration: (period * 10_000_000.0) as i64 }).unwrap();
            island.props.StartAnimation(&HSTRING::from("P"), &spring).unwrap();
        }
    });
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_TIMER => {
            toggle();
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn main() -> windows::core::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let solid = args.iter().any(|a| a == "--solid");
    let seconds: u64 = args.iter().position(|a| a == "--seconds").and_then(|i| args.get(i + 1)).and_then(|s| s.parse().ok()).unwrap_or(12);
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let options = DispatcherQueueOptions { dwSize: std::mem::size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_NONE };
        let _queue = CreateDispatcherQueueController(options)?;
        let scale = GetDpiForSystem() as f32 / 96.0;
        let instance = GetModuleHandleW(None)?;
        let class = w!("FloatLiquidProto");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wnd_proc), hInstance: instance.into(), lpszClassName: class, ..Default::default() });
        let (w, h) = ((720.0 * scale) as i32, (300.0 * scale) as i32);
        let x = (GetSystemMetrics(SM_CXSCREEN) - w) / 2;
        let y = (40.0 * scale) as i32;
        let window = |title: PCWSTR, extra: WINDOW_EX_STYLE| CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | extra, class, title, WS_POPUP, x, y, w, h, None, None, instance, None);
        let compositor = Compositor::new()?;
        if args.iter().any(|a| a == "--standin") {
            // Cover the island window's area at the top of the screen, just
            // beneath FLOAT's windows in the topmost band.
            let (sw, sh) = ((720.0 * scale) as i32, (400.0 * scale) as i32);
            let sx = (GetSystemMetrics(SM_CXSCREEN) - sw) / 2;
            let back = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT, class, w!("FLOAT stand-in desktop"), WS_POPUP, sx, 0, sw, sh, None, None, instance, None);
            let _ = SetLayeredWindowAttributes(back, windows::Win32::Foundation::COLORREF(0), 255, LWA_ALPHA);
            let _scene = build_backdrop(&compositor, back, sw as f32, sh as f32, scale)?;
            let below = FindWindowW(w!("FloatBackdrop"), None);
            SetWindowPos(back, if below.0 != 0 { below } else { HWND_TOPMOST }, sx, 0, sw, sh, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            let deadline = std::time::Instant::now() + Duration::from_secs(seconds);
            let mut msg = MSG::default();
            while std::time::Instant::now() < deadline {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            return Ok(());
        }
        // The stand-in desktop first, so the island's window sits on top of it.
        let back = window(w!("FLOAT liquid prototype backdrop"), WINDOW_EX_STYLE(0));
        let _scene = build_backdrop(&compositor, back, w as f32, h as f32, scale)?;
        ShowWindow(back, SW_SHOWNOACTIVATE);
        let layered = std::env::args().any(|a| a == "--layered");
        let hwnd = window(w!("FLOAT liquid prototype"), if layered { WS_EX_LAYERED | WS_EX_TRANSPARENT } else { WINDOW_EX_STYLE(0) });
        if layered {
            let _ = SetLayeredWindowAttributes(hwnd, windows::Win32::Foundation::COLORREF(0), 255, LWA_ALPHA);
        }
        let on = BOOL(1);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as _, std::mem::size_of::<BOOL>() as u32);
        let island = build(compositor, hwnd, scale, w as f32, solid)?;
        ISLAND.with(|c| *c.borrow_mut() = Some(island));
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        SetTimer(hwnd, 1, 1600, None);
        // Windows' own count of frames it composed, dropped and missed.
        let timing = || {
            let mut t = DWM_TIMING_INFO { cbSize: std::mem::size_of::<DWM_TIMING_INFO>() as u32, ..Default::default() };
            let _ = DwmGetCompositionTimingInfo(HWND(0), &mut t);
            t
        };
        let before = timing();
        let deadline = std::time::Instant::now() + Duration::from_secs(seconds);
        let mut msg = MSG::default();
        while std::time::Instant::now() < deadline {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let after = timing();
        eprintln!(
            "DWM over {seconds} s: {} frames composed, {} dropped, {} missed, {} refreshes",
            after.cFrame - before.cFrame,
            after.cFramesDropped - before.cFramesDropped,
            after.cFramesMissed - before.cFramesMissed,
            after.cRefresh - before.cRefresh
        );
    }
    Ok(())
}
