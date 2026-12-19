//! Live glass backdrop.
//!
//! A web view in a transparent window cannot blur what is behind the window,
//! so real glass needs the compositor. This module owns a bare native window
//! that sits directly beneath the island and hosts a Windows.UI.Composition
//! visual painted with the host backdrop brush (the system's blurred view of
//! whatever is behind the window), clipped by an antialiased rounded
//! rectangle that follows the island's shape. Like Apple's glass, the blur is
//! more colourful than what's behind it: a colour matrix boosts saturation.
//! The web view draws the tint, highlights and content on top.
//!
//! With clear glass on (lens.rs, Windows 11), the blur is replaced by FLOAT's
//! own Mac-style glass, drawn from a capture of the screen; FLOAT is then left
//! out of screenshots and screen sharing. Otherwise nothing is captured: DWM
//! does the blur on the GPU, so it costs no CPU and FLOAT appears normally.
//!
//! With liquid motion on (liquid.rs), this window instead covers the whole
//! island window and draws the island's body itself, animated by the
//! compositor; the web view then draws only the content.

use serde::Deserialize;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::Mutex;
use windows::core::{implement, w, ComInterface, GUID, HSTRING, PCWSTR};
use windows::Foundation::Numerics::{Vector2, Vector3};
use windows::Foundation::{IPropertyValue, PropertyValue};
use windows::Graphics::Effects::{IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffect_Impl, IGraphicsEffectSource_Impl};
use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::System::WinRT::Graphics::Direct2D::{
    IGraphicsEffectD2D1Interop, IGraphicsEffectD2D1Interop_Impl, GRAPHICS_EFFECT_PROPERTY_MAPPING,
};
use windows::Win32::Foundation::{BOOL, COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_HOSTBACKDROPBRUSH};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::{
    CreateDispatcherQueueController, DispatcherQueueOptions, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT,
};
use windows::Win32::Graphics::Gdi::{MonitorFromWindow, MONITOR_DEFAULTTONEAREST};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, GetWindowRect, PostMessageW, RegisterClassW,
    SetWindowPos, ShowWindow, TranslateMessage, MSG, SWP_NOACTIVATE, SW_HIDE, SW_SHOWNOACTIVATE, WM_APP, WNDCLASSW, KillTimer, SetTimer, WM_TIMER,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP, SetLayeredWindowAttributes, LWA_ALPHA,
};
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{
    CompositionBrush, CompositionEffectSourceParameter, CompositionRoundedRectangleGeometry, Compositor, SpriteVisual,
};

/// The island's shape in logical px, relative to the main window's top-left.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Shape {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub top_radius: f64,
    pub bottom_radius: f64,
}

static BACKDROP: AtomicIsize = AtomicIsize::new(0);
static MAIN: AtomicIsize = AtomicIsize::new(0);
static SHAPE: Mutex<Option<Shape>> = Mutex::new(None);
/// False while the island itself is hidden (fullscreen app, tray toggle).
static ISLAND_VISIBLE: AtomicBool = AtomicBool::new(true);
/// Liquid motion: the body is drawn here (see liquid.rs).
static BODY_MODE: AtomicBool = AtomicBool::new(false);
/// The next body shape to morph to, and whether to jump there.
static BODY: Mutex<Option<(crate::liquid::BodyTarget, bool)>> = Mutex::new(None);

/// Posted to the backdrop window to re-apply SHAPE on its own thread, where
/// the composition objects live.
const WM_APPLY: u32 = WM_APP + 1;
/// Posted to turn liquid motion's lit rim to LIGHT.
const WM_LIGHT: u32 = WM_APP + 2;

/// Where the light falls on the island, in degrees from its resting angle.
static LIGHT: Mutex<f32> = Mutex::new(0.0);
/// A capture frame arrived for the clear glass.
const WM_LENS_FRAME: u32 = WM_APP + 3;
/// Redraws the clear glass while liquid motion morphs the island.
const LENS_TIMER: usize = 0x4c45;
/// The Clear glass setting.
static CLEAR_GLASS: AtomicBool = AtomicBool::new(true);
/// Mac glass's material: how light the glass is and the Glass tint setting.
static TONE: Mutex<(f32, f32)> = Mutex::new((0.0, 0.45));
/// To tell the island when Mac glass starts or stops drawing.
static APP: std::sync::OnceLock<tauri::AppHandle> = std::sync::OnceLock::new();

/// Tell the island whether Mac glass is what it sits on (its web layer then
/// drops its own veil, as the native body does).
fn announce_lens(on: bool) {
    use tauri::Emitter;
    if let Some(app) = APP.get() {
        let _ = app.emit("mac-glass", on);
    }
}
/// The island's windows are left out of capture right now.
static EXCLUDED: AtomicBool = AtomicBool::new(false);

/// Composition objects, owned by the backdrop thread.
struct Glass {
    _target: DesktopWindowTarget,
    visual: SpriteVisual,
    geometry: CompositionRoundedRectangleGeometry,
    body: Option<crate::liquid::Body>,
    /// The system blur, for the plain visual and the body's island and bubble.
    blur: [CompositionBrush; 3],
    lens: Option<crate::lens::Lens>,
    /// The visuals are painted with the clear glass (not the blur).
    using_lens: bool,
}

thread_local! {
    static GLASS: RefCell<Option<Glass>> = const { RefCell::new(None) };
}

/// How much more colourful the glass is than what's behind it (1 = unchanged).
const SATURATION: f32 = 1.7;
/// Direct2D's colour matrix effect.
const CLSID_D2D1_COLOR_MATRIX: GUID = GUID::from_u128(0x921f03d6_641c_47df_852d_b4bb6153ae11);

/// A Direct2D colour matrix that scales saturation, described through the
/// interfaces composition's effect brush reads.
#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct Saturate {
    source: IGraphicsEffectSource,
    matrix: [f32; 20],
}

impl Saturate {
    fn new(source: IGraphicsEffectSource, amount: f32) -> Self {
        // Rows are input R, G, B, A, offset; columns output R, G, B, A.
        let luma = [0.2126, 0.7152, 0.0722];
        let mut matrix = [0.0; 20];
        for (i, w) in luma.iter().enumerate() {
            for j in 0..3 {
                matrix[i * 4 + j] = w * (1.0 - amount) + if i == j { amount } else { 0.0 };
            }
        }
        matrix[15] = 1.0;
        Saturate { source, matrix }
    }
}

impl IGraphicsEffect_Impl for Saturate {
    fn Name(&self) -> windows::core::Result<HSTRING> {
        Ok(HSTRING::from("saturate"))
    }
    fn SetName(&self, _name: &HSTRING) -> windows::core::Result<()> {
        Ok(())
    }
}

impl IGraphicsEffectSource_Impl for Saturate {}

impl IGraphicsEffectD2D1Interop_Impl for Saturate {
    fn GetEffectId(&self) -> windows::core::Result<GUID> {
        Ok(CLSID_D2D1_COLOR_MATRIX)
    }
    fn GetNamedPropertyMapping(&self, _name: &PCWSTR, _index: *mut u32, _mapping: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING) -> windows::core::Result<()> {
        Err(E_INVALIDARG.into())
    }
    // Composition wants every property of the effect: the matrix, the alpha
    // mode (premultiplied) and whether to clamp the output.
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
        if index != 0 {
            return Err(E_INVALIDARG.into());
        }
        Ok(self.source.clone())
    }
    fn GetSourceCount(&self) -> windows::core::Result<u32> {
        Ok(1)
    }
}

/// The system's blur of what's behind the window, made more colourful.
/// Falls back to the plain blur if the effect can't be built.
fn glass_brush(compositor: &Compositor) -> windows::core::Result<CompositionBrush> {
    let backdrop = compositor.CreateHostBackdropBrush()?;
    let step = |what: &'static str| move |e: windows::core::Error| (what, e);
    let saturated = (|| {
        let source: IGraphicsEffectSource = CompositionEffectSourceParameter::Create(&HSTRING::from("backdrop"))
            .and_then(|p| p.cast())
            .map_err(step("source"))?;
        let effect: IGraphicsEffect = Saturate::new(source, SATURATION).into();
        let factory = compositor.CreateEffectFactory(&effect).map_err(step("factory"))?;
        let brush = factory.CreateBrush().map_err(step("brush"))?;
        brush.SetSourceParameter(&HSTRING::from("backdrop"), &backdrop).map_err(step("backdrop"))?;
        brush.cast::<CompositionBrush>().map_err(step("cast"))
    })();
    match saturated {
        Ok(brush) => {
            crate::diag::write("INFO", "[BACKDROP] colour boost on");
            Ok(brush)
        }
        Err((what, e)) => {
            crate::elog!("[BACKDROP] colour boost unavailable ({what}), using plain blur: {}", e.message());
            backdrop.cast()
        }
    }
}

fn create_glass(hwnd: HWND) -> windows::core::Result<Glass> {
    let compositor = Compositor::new()?;
    let target = unsafe { compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd, false)? };
    let root = compositor.CreateContainerVisual()?;
    root.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
    target.SetRoot(&root)?;
    let blur = [glass_brush(&compositor)?, glass_brush(&compositor)?, glass_brush(&compositor)?];
    let visual = compositor.CreateSpriteVisual()?;
    visual.SetBrush(&blur[0])?;
    let geometry = compositor.CreateRoundedRectangleGeometry()?;
    visual.SetClip(&compositor.CreateGeometricClipWithGeometry(&geometry)?)?;
    root.Children()?.InsertAtTop(&visual)?;
    let body = match crate::liquid::Body::new(&compositor, &root, &blur[1], &blur[2]) {
        Ok(body) => {
            body.set_visible(false);
            Some(body)
        }
        Err(e) => {
            crate::elog!("[BACKDROP] liquid body unavailable: {}", e.message());
            None
        }
    };
    let lens = match crate::lens::Lens::new(&compositor, hwnd, WM_LENS_FRAME) {
        Ok(lens) => Some(lens),
        Err(e) => {
            crate::elog!("[BACKDROP] clear glass unavailable: {}", e.message());
            None
        }
    };
    Ok(Glass { _target: target, visual, geometry, body, blur, lens, using_lens: false })
}

/// Where the plain glass sits: desktop px x, y, width, height, and its
/// corner radius, for `shape` in the island window at `rect`.
fn plain_rect(rect: &RECT, shape: &Shape, scale: f64) -> (i32, i32, f64, f64, f64) {
    // Slightly inside the island so the glass never peeks past its edge.
    const INSET: f64 = 0.5;
    let x = rect.left + ((shape.x + INSET) * scale).round() as i32;
    let y = rect.top + ((shape.y + INSET) * scale).round() as i32;
    let w = ((shape.width - INSET * 2.0) * scale).round();
    let h = ((shape.height - INSET * 2.0) * scale).round();
    let radius = (shape.bottom_radius * scale).min(w / 2.0).max(0.0);
    (x, y, w, h, radius)
}

/// Clear glass: run it while glass is showing (and allowed), keep it drawn
/// for the island's current shape, and paint the glass with it once it has a
/// picture; otherwise put the system blur back and stop capturing.
unsafe fn refresh_lens(backdrop: HWND) {
    let main = HWND(MAIN.load(Ordering::Relaxed));
    GLASS.with(|glass| {
        let mut glass = glass.borrow_mut();
        let Some(glass) = glass.as_mut() else { return };
        let body_mode = BODY_MODE.load(Ordering::Relaxed) && glass.body.is_some();
        let mut rect = RECT::default();
        let showing = ISLAND_VISIBLE.load(Ordering::Relaxed)
            && main.0 != 0
            && GetWindowRect(main, &mut rect).as_bool()
            && if body_mode { glass.body.as_ref().is_some_and(|b| b.is_glass()) } else { SHAPE.lock().unwrap().is_some() };
        let want = showing && CLEAR_GLASS.load(Ordering::Relaxed) && crate::lens::available();
        let Some(lens) = glass.lens.as_mut() else { return };

        if want && !EXCLUDED.load(Ordering::Relaxed) {
            // Before the first frame, so the glass never shows the island itself.
            if crate::lens::exclude_from_capture(&[main, backdrop], true) {
                EXCLUDED.store(true, Ordering::Relaxed);
            } else {
                crate::lens::exclude_from_capture(&[main, backdrop], false);
                crate::lens::give_up("Windows wouldn't leave the island out of capture");
            }
        }
        let running = want && EXCLUDED.load(Ordering::Relaxed) && lens.start(MonitorFromWindow(main, MONITOR_DEFAULTTONEAREST));
        if !running {
            if glass.using_lens {
                let _ = glass.visual.SetBrush(&glass.blur[0]);
                if let Some(body) = &glass.body {
                    let _ = body.set_glass_brushes(&glass.blur[1], &glass.blur[2]);
                    let _ = body.set_lens_material(false);
                }
                glass.using_lens = false;
                announce_lens(false);
            }
            lens.stop();
            let _ = KillTimer(backdrop, LENS_TIMER);
            if EXCLUDED.swap(false, Ordering::Relaxed) {
                crate::lens::exclude_from_capture(&[main, backdrop], false);
            }
            return;
        }

        let scale = GetDpiForWindow(main) as f32 / 96.0;
        let light = *LIGHT.lock().unwrap();
        let (shapes, moving) = if body_mode {
            lens.place(0.0, 0.0);
            glass.body.as_ref().map(|b| b.lens_shapes()).unwrap_or_default()
        } else {
            let Some(shape) = *SHAPE.lock().unwrap() else { return };
            let (x, y, w, h, radius) = plain_rect(&rect, &shape, scale as f64);
            let (left, top) = ((x - rect.left) as f32, (y - rect.top) as f32);
            lens.place(left, top);
            let lens_shape = crate::lens::LensShape {
                cx: left + w as f32 / 2.0,
                cy: top + h as f32 / 2.0,
                half_width: w as f32 / 2.0,
                half_height: h as f32 / 2.0,
                top_radius: if shape.top_radius < 0.5 { 0.0 } else { radius as f32 },
                bottom_radius: radius as f32,
                power: 2.0,
            };
            (vec![lens_shape], false)
        };
        let (tone_light, tint) = *TONE.lock().unwrap();
        lens.render(rect, &shapes, light, scale, crate::lens::Tone { light: tone_light, tint });
        if moving {
            SetTimer(backdrop, LENS_TIMER, 8, None);
        } else {
            let _ = KillTimer(backdrop, LENS_TIMER);
        }
        if lens.ready() && !glass.using_lens {
            if let Ok(brush) = lens.brush() {
                let _ = glass.visual.SetBrush(&brush);
                if let Some(body) = &glass.body {
                    let _ = body.set_glass_brushes(&brush, &brush);
                    let _ = body.set_lens_material(true);
                }
                glass.using_lens = true;
                announce_lens(true);
            }
        }
    });
}

/// Runs on the backdrop thread: place the window under the island and shape
/// the blurred visual, or hide it.
unsafe fn apply_on_thread(backdrop: HWND) {
    if BODY_MODE.load(Ordering::Relaxed) {
        apply_body(backdrop);
        return;
    }
    GLASS.with(|glass| {
        if let Some(glass) = glass.borrow().as_ref() {
            let _ = glass.visual.SetIsVisible(true);
            if let Some(body) = &glass.body {
                body.set_visible(false);
            }
        }
    });
    let main = HWND(MAIN.load(Ordering::Relaxed));
    let shape = *SHAPE.lock().unwrap();
    let Some(shape) = shape.filter(|_| ISLAND_VISIBLE.load(Ordering::Relaxed)) else {
        ShowWindow(backdrop, SW_HIDE);
        refresh_lens(backdrop);
        return;
    };
    let mut rect = RECT::default();
    if main.0 == 0 || !GetWindowRect(main, &mut rect).as_bool() {
        return;
    }
    let scale = GetDpiForWindow(main) as f64 / 96.0;
    let (x, y, w, h, radius) = plain_rect(&rect, &shape, scale);
    if w < 2.0 || h < 2.0 {
        ShowWindow(backdrop, SW_HIDE);
        return;
    }

    GLASS.with(|glass| {
        if let Some(glass) = glass.borrow().as_ref() {
            // One rounded rectangle with the bottom radius. A square top
            // (the docked notch) is made by extending the rectangle above the
            // window, so its top corners are cut off by the window edge.
            let radius = radius as f32;
            let lift = if shape.top_radius < 0.5 { radius } else { 0.0 };
            let _ = glass.visual.SetSize(Vector2 { X: w as f32, Y: h as f32 });
            let _ = glass.geometry.SetOffset(Vector2 { X: 0.0, Y: -lift });
            let _ = glass.geometry.SetSize(Vector2 { X: w as f32, Y: h as f32 + lift });
            let _ = glass.geometry.SetCornerRadius(Vector2 { X: radius, Y: radius });
            let _ = glass.visual.SetOffset(Vector3 { X: 0.0, Y: 0.0, Z: 0.0 });
        }
    });
    // Directly beneath the island window in z-order.
    SetWindowPos(backdrop, main, x, y, w as i32, h as i32, SWP_NOACTIVATE);
    ShowWindow(backdrop, SW_SHOWNOACTIVATE);
    refresh_lens(backdrop);
}

/// Liquid motion: cover the island window and morph the body to its target.
unsafe fn apply_body(backdrop: HWND) {
    let main = HWND(MAIN.load(Ordering::Relaxed));
    let mut rect = RECT::default();
    if !ISLAND_VISIBLE.load(Ordering::Relaxed) || main.0 == 0 || !GetWindowRect(main, &mut rect).as_bool() {
        ShowWindow(backdrop, SW_HIDE);
        refresh_lens(backdrop);
        return;
    }
    let dpi = GetDpiForWindow(main) as f32 / 96.0;
    let next = BODY.lock().unwrap().take();
    GLASS.with(|glass| {
        if let Some(glass) = glass.borrow_mut().as_mut() {
            let _ = glass.visual.SetIsVisible(false);
            if let Some(body) = glass.body.as_mut() {
                body.set_visible(true);
                if let Some((target, instant)) = next {
                    if let Err(e) = body.set(&target, dpi, instant) {
                        crate::elog!("[BACKDROP] liquid morph failed: {}", e.message());
                    }
                }
            }
        }
    });
    SetWindowPos(backdrop, main, rect.left, rect.top, rect.right - rect.left, rect.bottom - rect.top, SWP_NOACTIVATE);
    ShowWindow(backdrop, SW_SHOWNOACTIVATE);
    refresh_lens(backdrop);
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_APPLY {
        apply_on_thread(hwnd);
        return LRESULT(0);
    }
    if msg == WM_LIGHT {
        let degrees = *LIGHT.lock().unwrap();
        GLASS.with(|glass| {
            if let Some(body) = glass.borrow().as_ref().and_then(|g| g.body.as_ref()) {
                let _ = body.set_light(degrees);
            }
        });
        refresh_lens(hwnd);
        return LRESULT(0);
    }
    if msg == WM_LENS_FRAME {
        let fresh = GLASS.with(|glass| glass.borrow_mut().as_mut().and_then(|g| g.lens.as_mut()).is_some_and(|l| l.take_frame()));
        if fresh {
            refresh_lens(hwnd);
        }
        return LRESULT(0);
    }
    if msg == WM_TIMER && wparam.0 == LENS_TIMER {
        refresh_lens(hwnd);
        return LRESULT(0);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// Ask the backdrop thread to re-apply the current shape.
fn apply() {
    let backdrop = HWND(BACKDROP.load(Ordering::Relaxed));
    if backdrop.0 != 0 {
        unsafe {
            PostMessageW(backdrop, WM_APPLY, WPARAM(0), LPARAM(0));
        }
    }
}

/// Follow the island window when it moves.
pub fn on_island_moved() {
    apply();
}

/// Whether the island is showing (not hidden for a fullscreen app).
pub fn island_visible() -> bool {
    ISLAND_VISIBLE.load(Ordering::Relaxed)
}

/// The island's own window.
pub fn main_hwnd() -> HWND {
    HWND(MAIN.load(Ordering::Relaxed))
}

pub fn set_island_visible(visible: bool) {
    ISLAND_VISIBLE.store(visible, Ordering::Relaxed);
    apply();
}

/// Set the glass shape (None = no glass, e.g. the solid notch).
#[tauri::command]
pub fn set_backdrop(shape: Option<Shape>) {
    // Windows 10 can't blur behind a desktop window this way; the island
    // uses its solid style there instead (see glass_supported).
    if !glass_supported() {
        return;
    }
    *SHAPE.lock().unwrap() = shape;
    apply();
}

/// Liquid motion: draw the island's body here and morph it to `target`
/// (None = back to the web view drawing it). `instant` jumps without a spring.
#[tauri::command]
pub fn island_body(target: Option<crate::liquid::BodyTarget>, instant: bool) {
    if !glass_supported() {
        return;
    }
    BODY_MODE.store(target.is_some(), Ordering::Relaxed);
    *BODY.lock().unwrap() = target.map(|t| (t, instant));
    apply();
}

/// The Clear glass setting: FLOAT's own Mac-style glass in place of the
/// system blur (leaves FLOAT out of screenshots while it's showing).
#[tauri::command]
pub fn set_clear_glass(enabled: bool) {
    CLEAR_GLASS.store(enabled, Ordering::Relaxed);
    if enabled && glass_supported() {
        crate::lens::request_access(apply);
    }
    apply();
}

/// Mac glass's material: `light` 0 (dark glass) to 1 (light glass, over
/// bright things) and the Glass tint setting.
#[tauri::command]
pub fn glass_tone(light: f32, tint: f32) {
    *TONE.lock().unwrap() = (light, tint);
    let backdrop = BACKDROP.load(Ordering::Relaxed);
    if backdrop != 0 {
        unsafe {
            let _ = PostMessageW(HWND(backdrop), WM_LIGHT, WPARAM(0), LPARAM(0));
        }
    }
}

/// Liquid motion: turn the lit rim toward the light, `degrees` from rest.
/// Cheap: no morph, just the gradient's direction.
#[tauri::command]
pub fn island_light(degrees: f32) {
    *LIGHT.lock().unwrap() = degrees;
    let backdrop = BACKDROP.load(Ordering::Relaxed);
    if backdrop != 0 {
        unsafe {
            let _ = PostMessageW(HWND(backdrop), WM_LIGHT, WPARAM(0), LPARAM(0));
        }
    }
}

/// Whether Windows is drawing blur right now. Battery Saver and the
/// Transparency effects switch turn it off (separately - Battery Saver
/// doesn't change the effects setting), and then the blur comes out black;
/// the island uses its solid style instead, as macOS and iOS do.
#[tauri::command]
pub fn glass_effects_enabled() -> bool {
    use windows::System::Power::{EnergySaverStatus, PowerManager};
    let effects = windows::UI::ViewManagement::UISettings::new().and_then(|s| s.AdvancedEffectsEnabled()).unwrap_or(true);
    let saver = PowerManager::EnergySaverStatus().map_or(false, |s| s == EnergySaverStatus::On);
    effects && !saver
}

/// Tell the island when Windows turns its effects on or off.
pub fn watch_effects(app: tauri::AppHandle) {
    use tauri::Emitter;
    let _ = APP.set(app.clone());
    static SETTINGS: std::sync::OnceLock<Option<windows::UI::ViewManagement::UISettings>> = std::sync::OnceLock::new();
    let changed = move || {
        let _ = app.emit("glass-effects", glass_effects_enabled());
    };
    let on_saver = changed.clone();
    let _ = windows::System::Power::PowerManager::EnergySaverStatusChanged(&windows::Foundation::EventHandler::new(move |_, _| {
        on_saver();
        Ok(())
    }));
    SETTINGS.get_or_init(|| {
        let settings = windows::UI::ViewManagement::UISettings::new().ok()?;
        let handler = windows::Foundation::TypedEventHandler::new(move |_: &Option<windows::UI::ViewManagement::UISettings>, _| {
            changed();
            Ok(())
        });
        settings.AdvancedEffectsEnabledChanged(&handler).ok()?;
        Some(settings)
    });
}

/// Real glass needs Windows 11.
#[tauri::command]
pub fn glass_supported() -> bool {
    static SUPPORTED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *SUPPORTED.get_or_init(|| crate::settingswin::windows_build() >= 22000)
}

pub fn init(main_hwnd: isize) {
    MAIN.store(main_hwnd, Ordering::Relaxed);
    let _ = std::thread::Builder::new().name("backdrop".into()).spawn(|| unsafe {
        // Composition needs a DispatcherQueue on its thread.
        let options = DispatcherQueueOptions {
            dwSize: std::mem::size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_NONE,
        };
        let Ok(_queue) = CreateDispatcherQueueController(options) else { return };
        let Ok(instance) = GetModuleHandleW(None) else { return };
        let class = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: instance.into(),
            lpszClassName: w!("FloatBackdrop"),
            ..Default::default()
        };
        RegisterClassW(&class);
        let hwnd = CreateWindowExW(
            // Layered + transparent: clicks always pass through to whatever
            // is underneath (the island window above handles its own).
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_NOREDIRECTIONBITMAP | WS_EX_LAYERED | WS_EX_TRANSPARENT,
            w!("FloatBackdrop"),
            w!(""),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            instance,
            None,
        );
        if hwnd.0 == 0 {
            return;
        }
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
        // Lets the host backdrop brush sample what is behind this window.
        let enable = BOOL::from(true);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_HOSTBACKDROPBRUSH,
            &enable as *const _ as *const _,
            std::mem::size_of::<BOOL>() as u32,
        );
        match create_glass(hwnd) {
            Ok(glass) => GLASS.with(|g| *g.borrow_mut() = Some(glass)),
            Err(e) => {
                dlog!("[BACKDROP] composition unavailable: {:?}", e);
                return;
            }
        }
        BACKDROP.store(hwnd.0, Ordering::Relaxed);
        apply_on_thread(hwnd);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    });
}
