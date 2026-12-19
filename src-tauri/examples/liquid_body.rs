//! Test bench for the app's liquid body (src/liquid.rs) outside the app:
//! the same window setup as backdrop.rs, over a stand-in desktop, opening
//! and closing every 1.6 s.
//!
//!   cargo run --release --example liquid_body -- [--solid] [--seconds 8] [--hide shadow,sheen,edge,rim]

#[macro_export]
macro_rules! elog {
    ($($arg:tt)*) => {
        eprintln!($($arg)*)
    };
}

#[path = "../src/liquid.rs"]
#[allow(dead_code)]
mod liquid;

/// liquid.rs describes the island's shape for the Mac glass shader
/// (src/lens.rs). The bench draws no Mac glass, so it only needs the type.
#[allow(dead_code)]
mod lens {
    pub struct LensShape {
        pub cx: f32,
        pub cy: f32,
        pub half_width: f32,
        pub half_height: f32,
        pub top_radius: f32,
        pub bottom_radius: f32,
        pub power: f32,
    }
}

use std::time::Duration;
use windows::core::{w, ComInterface, HSTRING};
use windows::Foundation::Numerics::{Vector2, Vector3};
use windows::Win32::Foundation::{BOOL, COLORREF, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_HOSTBACKDROPBRUSH};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::{CreateDispatcherQueueController, DispatcherQueueOptions, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT};
use windows::Win32::UI::HiDpi::{GetDpiForSystem, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Color;
use windows::UI::Composition::*;

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn stand_in(compositor: &Compositor, hwnd: HWND, w: f32, h: f32, scale: f32) -> windows::core::Result<windows::UI::Composition::Desktop::DesktopWindowTarget> {
    let target = unsafe { compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd, false)? };
    let root = compositor.CreateSpriteVisual()?;
    root.SetSize(Vector2 { X: w, Y: h })?;
    let wall = compositor.CreateLinearGradientBrush()?;
    wall.SetEndPoint(Vector2 { X: 1.0, Y: 1.0 })?;
    for (offset, (r, g, b)) in [(0.0, (0x5b, 0x3f, 0xd6)), (0.55, (0xd9, 0x46, 0xa8)), (1.0, (0xff, 0x7a, 0x59))] {
        wall.ColorStops()?.Append(&compositor.CreateColorGradientStopWithOffsetAndColor(offset, Color { A: 255, R: r, G: g, B: b })?)?;
    }
    root.SetBrush(&wall)?;
    for (x, cw, c) in [(150.0, 220.0, Color { A: 255, R: 255, G: 179, B: 71 }), (370.0, 220.0, Color { A: 255, R: 62, G: 199, B: 255 })] {
        let v = compositor.CreateSpriteVisual()?;
        v.SetBrush(&compositor.CreateColorBrushWithColor(c)?)?;
        v.SetOffset(Vector3 { X: x * scale, Y: 30.0 * scale, Z: 0.0 })?;
        v.SetSize(Vector2 { X: cw * scale, Y: 120.0 * scale })?;
        root.Children()?.InsertAtTop(&v)?;
    }
    target.SetRoot(&root)?;
    Ok(target)
}

fn main() -> windows::core::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let solid = args.iter().any(|a| a == "--solid");
    let seconds: u64 = args.iter().position(|a| a == "--seconds").and_then(|i| args.get(i + 1)).and_then(|s| s.parse().ok()).unwrap_or(8);
    let hide: Vec<String> = args.iter().position(|a| a == "--hide").and_then(|i| args.get(i + 1)).map(|s| s.split(',').map(String::from).collect()).unwrap_or_default();
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let options = DispatcherQueueOptions { dwSize: std::mem::size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_NONE };
        let _queue = CreateDispatcherQueueController(options)?;
        let dpi = GetDpiForSystem() as f32 / 96.0;
        let instance = GetModuleHandleW(None)?;
        let class = w!("FloatLiquidBench");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wnd_proc), hInstance: instance.into(), lpszClassName: class, ..Default::default() });
        let (w, h) = ((720.0 * dpi) as i32, (300.0 * dpi) as i32);
        let x = (GetSystemMetrics(SM_CXSCREEN) - w) / 2;
        let y = (40.0 * dpi) as i32;
        let compositor = Compositor::new()?;
        let back = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, class, w!("bench backdrop"), WS_POPUP, x, y, w, h, None, None, instance, None);
        let _scene = stand_in(&compositor, back, w as f32, h as f32, dpi)?;
        ShowWindow(back, SW_SHOWNOACTIVATE);

        // As backdrop.rs: layered + transparent, host backdrop on.
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_NOREDIRECTIONBITMAP | WS_EX_LAYERED | WS_EX_TRANSPARENT,
            class,
            w!("bench body"),
            WS_POPUP,
            x,
            y,
            w,
            h,
            None,
            None,
            instance,
            None,
        );
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
        let on = BOOL(1);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as _, std::mem::size_of::<BOOL>() as u32);
        let target = compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd, false)?;
        let root = compositor.CreateContainerVisual()?;
        root.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
        target.SetRoot(&root)?;
        let glass: CompositionBrush = compositor.CreateHostBackdropBrush()?.cast()?;
        let bubble_glass: CompositionBrush = compositor.CreateHostBackdropBrush()?.cast()?;
        let mut body = liquid::Body::new(&compositor, &root, &glass, &bubble_glass)?;
        body.set_visible(true);
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);

        // --bubble: the island stays a pill and a bubble splits off and returns.
        let bubbles = args.iter().any(|a| a == "--bubble");
        let shape = |step: bool| {
            let open = step && !bubbles;
            let bubble = (step && bubbles).then_some(liquid::BubbleTarget { size: 38.0, gap: 8.0, docked: false });
            liquid::BodyTarget {
            x: if open { 70.0 } else { 229.0 },
            y: 10.0,
            width: if open { 580.0 } else { 262.0 },
            height: if open { 244.0 } else { 37.0 },
            top_radius: if open { 30.0 } else { 18.5 },
            bottom_radius: if open { 30.0 } else { 18.5 },
            ear: 0.0,
            smoothing: if open { 0.6 } else { 0.0 },
            scale: 1.0,
            glass: !solid,
            tint: 0.225,
            light: 0.0,
            period: 0.297,
            damping: 0.78,
            shadow: [0, 0, 0, if solid { 128 } else { 36 }],
            shadow_blur: if solid { 28.0 } else { 32.0 },
            shadow_y: 16.0,
            bubble,
        }};
        body.set(&shape(false), dpi, true)?;
        body.debug_hide(&hide);
        let started = std::time::Instant::now();
        let mut open = false;
        let mut next = Duration::from_millis(1600);
        let mut msg = MSG::default();
        while started.elapsed() < Duration::from_secs(seconds) {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if started.elapsed() >= next {
                open = !open;
                body.set(&shape(open), dpi, false)?;
                next += Duration::from_millis(1600);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let _ = HSTRING::new();
    }
    Ok(())
}
