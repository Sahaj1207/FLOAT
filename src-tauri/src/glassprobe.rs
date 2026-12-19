//! How bright is what's behind the glass?
//!
//! Apple's glass adapts to what is under it: over a bright page it gets
//! denser so its content stays readable. The blur itself is done by DWM and
//! can't be read back, so this looks at a thin band of the screen just
//! around the floating island (above and beside it, not below, where its
//! shadow falls) and reports the average brightness to the web view as
//! `glass-light` (0 = black, 1 = white).
//!
//! It only runs while the island is glass and visible, twice a second, on a
//! tiny downscaled copy; nothing is kept, saved or sent.

use crate::backdrop::Shape;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC, SelectObject,
    SetStretchBltMode, StretchBlt, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HALFTONE, SRCCOPY,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, GetWindowRect, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};

const INTERVAL: Duration = Duration::from_millis(500);
/// How far around the island to look, in logical px.
const BAND: f64 = 44.0;
/// Left clear around the island, for its rim and soft shadow.
const GAP: f64 = 6.0;
/// The downscaled copy of the band's bounding box.
const COLS: i32 = 32;
const ROWS: i32 = 12;
/// Smaller changes aren't reported.
const STEP: f32 = 0.03;

static SHAPE: Mutex<Option<Shape>> = Mutex::new(None);
static RUNNING: AtomicBool = AtomicBool::new(false);
static APP: OnceLock<AppHandle> = OnceLock::new();

/// Start or stop watching. `shape` is the island in logical px relative to
/// the island window, as for the backdrop; None while it isn't glass.
#[tauri::command]
pub fn glass_probe(shape: Option<Shape>) {
    *SHAPE.lock().unwrap() = shape;
    if shape.is_some() && !RUNNING.swap(true, Ordering::SeqCst) {
        std::thread::Builder::new()
            .name("glass-probe".into())
            .spawn(run)
            .ok();
    }
}

pub fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
}

fn run() {
    let mut last: Option<f32> = None;
    loop {
        let shape = *SHAPE.lock().unwrap();
        let Some(shape) = shape else { break };
        if crate::backdrop::island_visible() {
            if let Some(light) = unsafe { sample(crate::backdrop::main_hwnd(), &shape) } {
                if last.map_or(true, |l| (l - light).abs() >= STEP) {
                    last = Some(light);
                    if let Some(app) = APP.get() {
                        let _ = app.emit("glass-light", (light * 100.0).round() / 100.0);
                    }
                }
            }
        }
        std::thread::sleep(INTERVAL);
    }
    RUNNING.store(false, Ordering::SeqCst);
    // Settled again by the next glass_probe if glass came back meanwhile.
    if SHAPE.lock().unwrap().is_some() && !RUNNING.swap(true, Ordering::SeqCst) {
        run();
    }
}

/// Average brightness of the band around the island, 0..1.
unsafe fn sample(main: HWND, shape: &Shape) -> Option<f32> {
    if main.0 == 0 {
        return None;
    }
    let mut win = RECT::default();
    if !GetWindowRect(main, &mut win).as_bool() {
        return None;
    }
    let scale = GetDpiForWindow(main) as f64 / 96.0;
    let px = |v: f64| (v * scale).round() as i32;
    // The island on screen, and the box around it to look at.
    let island = RECT {
        left: win.left + px(shape.x - GAP),
        top: win.top + px(shape.y - GAP),
        right: win.left + px(shape.x + shape.width + GAP),
        bottom: win.top + px(shape.y + shape.height),
    };
    brightness_around(island, px(BAND))
}

/// Average brightness of a band `band` px wide above and beside `island`
/// (screen px), 0..1.
unsafe fn brightness_around(island: RECT, band: i32) -> Option<f32> {
    let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
    let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
    let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN);
    let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN);
    let area = RECT {
        left: (island.left - band).max(vx),
        top: (island.top - band).max(vy),
        right: (island.right + band).min(vx + vw),
        bottom: island.bottom.min(vy + vh),
    };
    let (w, h) = (area.right - area.left, area.bottom - area.top);
    if w < COLS || h < ROWS {
        return None;
    }

    let screen = GetDC(HWND(0));
    let mem = CreateCompatibleDC(screen);
    let bitmap = CreateCompatibleBitmap(screen, COLS, ROWS);
    let old = SelectObject(mem, bitmap);
    SetStretchBltMode(mem, HALFTONE);
    let copied = StretchBlt(mem, 0, 0, COLS, ROWS, screen, area.left, area.top, w, h, SRCCOPY).as_bool();
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: COLS,
            biHeight: -ROWS, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0 as u32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = vec![0u8; (COLS * ROWS * 4) as usize];
    let rows = GetDIBits(mem, bitmap, 0, ROWS as u32, Some(pixels.as_mut_ptr() as *mut _), &mut info, DIB_RGB_COLORS);
    SelectObject(mem, old);
    DeleteObject(bitmap);
    DeleteDC(mem);
    ReleaseDC(HWND(0), screen);
    if !copied || rows == 0 {
        return None;
    }

    // Average the cells that fall outside the island itself.
    let (mut sum, mut count) = (0f32, 0u32);
    for row in 0..ROWS {
        for col in 0..COLS {
            let cx = area.left + ((col as f64 + 0.5) * w as f64 / COLS as f64) as i32;
            let cy = area.top + ((row as f64 + 0.5) * h as f64 / ROWS as f64) as i32;
            if cx >= island.left && cx < island.right && cy >= island.top {
                continue;
            }
            let i = ((row * COLS + col) * 4) as usize;
            let (b, g, r) = (pixels[i] as f32, pixels[i + 1] as f32, pixels[i + 2] as f32);
            sum += (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255.0;
            count += 1;
        }
    }
    (count > 0).then(|| sum / count as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads the screen around a box. Run with FLOAT_PROBE_EXPECT=white or
    /// =dark while something of that colour covers the top middle of the
    /// primary screen; otherwise it only checks a value comes back.
    #[test]
    fn measures_the_screen() {
        let width = unsafe { GetSystemMetrics(windows::Win32::UI::WindowsAndMessaging::SM_CXSCREEN) };
        let island = RECT { left: width / 2 - 150, top: 80, right: width / 2 + 150, bottom: 140 };
        let light = unsafe { brightness_around(island, 44) }.expect("no sample");
        println!("brightness around the box: {light:.2}");
        assert!((0.0..=1.0).contains(&light));
        match std::env::var("FLOAT_PROBE_EXPECT").as_deref() {
            Ok("white") => assert!(light > 0.95, "expected white, got {light}"),
            Ok("dark") => assert!(light < 0.5, "expected dark, got {light}"),
            _ => {}
        }
    }
}
