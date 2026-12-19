//! The island's body drawn and animated by the Windows compositor.
//!
//! The outline (glass or solid fill, tint and lit rim) lives in the backdrop
//! window's visual tree. Each change of shape is one message: the outline is
//! built for where the island is now and where it's going, and a spring in
//! the compositor morphs between them at the display's refresh rate, with no
//! per-frame work here and no lag between the glass and its edge. The web
//! view above draws only the island's content.
//!
//! Outlines use the same continuous-corner construction as
//! src/island/shape.ts, written with lines and cubics only and the same
//! segments for every shape (docked "ears" included), so any two can morph.

use serde::Deserialize;
use std::time::Instant;
use windows::core::{implement, ComInterface, GUID, HSTRING, PCWSTR};
use windows::Foundation::Numerics::{Vector2, Vector3};
use windows::Foundation::{IPropertyValue, PropertyValue, TimeSpan};
use windows::Graphics::Effects::{IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectSource_Impl, IGraphicsEffect_Impl};
use windows::Win32::Foundation::E_INVALIDARG;
use windows::Graphics::{IGeometrySource2D, IGeometrySource2D_Impl};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_BEZIER_SEGMENT, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED, D2D_POINT_2F};
use windows::Win32::Graphics::Direct2D::{D2D1CreateFactory, ID2D1Factory, ID2D1Factory1, ID2D1Geometry, D2D1_FACTORY_TYPE_SINGLE_THREADED};
use windows::Win32::System::WinRT::Graphics::Direct2D::{
    IGeometrySource2DInterop, IGeometrySource2DInterop_Impl, IGraphicsEffectD2D1Interop, IGraphicsEffectD2D1Interop_Impl, GRAPHICS_EFFECT_PROPERTY_MAPPING,
};
use windows::UI::Color;
use windows::UI::Composition::*;

/// Where the island should be, in logical px relative to the island window.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BodyTarget {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub top_radius: f64,
    pub bottom_radius: f64,
    /// Concave ears joining a docked notch to the screen edge (0 = none).
    pub ear: f64,
    /// 0 = circular corners (capsules), 0.6 = iOS continuous corners.
    pub smoothing: f64,
    /// Press squish, from the top centre.
    pub scale: f64,
    /// Liquid glass (true) or solid black (false).
    pub glass: bool,
    /// How opaque the glass tint is, 0..1.
    pub tint: f64,
    /// 0 = dark glass, 1 = light glass (over bright backgrounds).
    #[serde(default)]
    pub light: f64,
    /// Spring: period of oscillation (seconds) and damping ratio.
    pub period: f64,
    pub damping: f64,
    /// Drop shadow: RGBA colour (alpha 0 = none), blur and downward offset in logical px.
    pub shadow: [u8; 4],
    pub shadow_blur: f64,
    pub shadow_y: f64,
    /// A second activity in a bubble beside the island.
    #[serde(default)]
    pub bubble: Option<BubbleTarget>,
}

/// The morphable numbers of a shape, in physical px: centre x, top, width,
/// height, top and bottom radius, ear, smoothing.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Vals([f32; 8]);

impl Vals {
    fn of(t: &BodyTarget, dpi: f32) -> Self {
        let s = t.scale as f32;
        let (w, h) = (t.width as f32 * s, t.height as f32 * s);
        let cx = (t.x + t.width / 2.0) as f32;
        Vals([
            cx * dpi,
            t.y as f32 * dpi,
            w * dpi,
            h * dpi,
            t.top_radius as f32 * s * dpi,
            t.bottom_radius as f32 * s * dpi,
            t.ear as f32 * s * dpi,
            t.smoothing as f32,
        ])
    }
    fn lerp(a: &Vals, b: &Vals, p: f32) -> Vals {
        let mut v = a.0;
        for i in 0..8 {
            v[i] = a.0[i] + (b.0[i] - a.0[i]) * p;
        }
        Vals(v)
    }
    /// Size of a change, for carrying velocity from one morph to the next.
    fn size(a: &Vals, b: &Vals) -> (f32, f32) {
        (b.0[2] - a.0[2], b.0[3] - a.0[3])
    }
}

// ---- Outline --------------------------------------------------------------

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
    let r = r.clamp(0.01, budget.max(0.01));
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

fn bezier(p1: D2D_POINT_2F, p2: D2D_POINT_2F, p3: D2D_POINT_2F) -> D2D1_BEZIER_SEGMENT {
    D2D1_BEZIER_SEGMENT { point1: p1, point2: p2, point3: p3 }
}

/// A convex continuous corner as three cubics, from `start` along `u`
/// turning toward `v`.
fn convex(k: &Corner, start: D2D_POINT_2F, u: (f32, f32), v: (f32, f32)) -> [D2D1_BEZIER_SEGMENT; 3] {
    let at = |o: D2D_POINT_2F, du: f32, dv: f32| pt(o.x + du * u.0 + dv * v.0, o.y + du * u.1 + dv * v.1);
    let e1 = at(start, k.a + k.b + k.c, k.d);
    let q = at(e1, k.s, k.s);
    let center = at(start, k.p - k.r, k.r);
    let sweep = (90.0 * (1.0 - k.smoothing)).to_radians();
    let reach = 4.0 / 3.0 * (sweep / 4.0).tan() * k.r;
    // Clockwise tangent of the circle at a point.
    let tangent = |e: D2D_POINT_2F| {
        let (dx, dy) = (e.x - center.x, e.y - center.y);
        let len = (dx * dx + dy * dy).sqrt().max(1e-6);
        (-dy / len, dx / len)
    };
    let (t1, t2) = (tangent(e1), tangent(q));
    [
        bezier(at(start, k.a, 0.0), at(start, k.a + k.b, 0.0), e1),
        bezier(pt(e1.x + reach * t1.0, e1.y + reach * t1.1), pt(q.x - reach * t2.0, q.y - reach * t2.1), q),
        bezier(at(q, k.d, k.c), at(q, k.d, k.b + k.c), at(q, k.d, k.a + k.b + k.c)),
    ]
}

/// An ear (concave quarter joining the notch to the screen edge) padded to
/// three cubics, so docked and floating outlines have the same segments.
fn ear(c1: D2D_POINT_2F, c2: D2D_POINT_2F, to: D2D_POINT_2F) -> [D2D1_BEZIER_SEGMENT; 3] {
    [bezier(c1, c2, to), bezier(to, to, to), bezier(to, to, to)]
}

const EAR_K: f32 = 0.42;

fn outline(factory: &ID2D1Factory1, v: &Vals) -> windows::core::Result<ID2D1Geometry> {
    let [cx, y0, w, h, top_r, bottom_r, ear_size, smoothing] = v.0;
    let (w, h) = (w.max(1.0), h.max(1.0));
    let x0 = cx - w / 2.0;
    let half = w.min(h) / 2.0;
    let br = corner(bottom_r, smoothing, half);
    let docked = ear_size > 0.05 && top_r < ear_size;
    let p = |x: f32, y: f32| pt(x0 + x, y0 + y);

    // Start point, then: top edge end + top-right corner, right edge end +
    // bottom-right, bottom edge end + bottom-left, left edge end + top-left.
    let (start, top_right, top_left, tr_start, tl_start) = if docked {
        let e = ear_size.min(h / 2.0);
        let k = e * EAR_K;
        (
            p(-e, 0.0),
            ear(p(w + k, 0.0), p(w, k), p(w, e)),
            ear(p(0.0, k), p(-k, 0.0), p(-e, 0.0)),
            p(w + e, 0.0),
            p(0.0, e),
        )
    } else {
        let tr = corner(top_r, smoothing, half);
        (
            p(tr.p, 0.0),
            convex(&tr, p(w - tr.p, 0.0), (1.0, 0.0), (0.0, 1.0)),
            convex(&tr, p(0.0, tr.p), (0.0, -1.0), (1.0, 0.0)),
            p(w - tr.p, 0.0),
            p(0.0, tr.p),
        )
    };
    let geometry = unsafe { factory.CreatePathGeometry()? };
    let sink = unsafe { geometry.Open()? };
    unsafe {
        sink.BeginFigure(start, D2D1_FIGURE_BEGIN_FILLED);
        let side = |line_to: D2D_POINT_2F, curves: [D2D1_BEZIER_SEGMENT; 3]| {
            sink.AddLine(line_to);
            for c in curves {
                sink.AddBezier(&c);
            }
        };
        side(tr_start, top_right);
        side(p(w, h - br.p), convex(&br, p(w, h - br.p), (0.0, 1.0), (-1.0, 0.0)));
        side(p(br.p, h), convex(&br, p(br.p, h), (-1.0, 0.0), (0.0, -1.0)));
        side(tl_start, top_left);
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

// ---- Blur, for the soft glow inside the rim -------------------------------------

const CLSID_GAUSSIAN_BLUR: GUID = GUID::from_u128(0x1feb6d69_2fe6_4ac9_8c58_1d7f93e7a6a5);

#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct Blur {
    source: IGraphicsEffectSource,
    deviation: f32,
}

impl IGraphicsEffect_Impl for Blur {
    fn Name(&self) -> windows::core::Result<windows::core::HSTRING> {
        Ok(HSTRING::from("blur"))
    }
    fn SetName(&self, _: &HSTRING) -> windows::core::Result<()> {
        Ok(())
    }
}
impl IGraphicsEffectSource_Impl for Blur {}
impl IGraphicsEffectD2D1Interop_Impl for Blur {
    fn GetEffectId(&self) -> windows::core::Result<GUID> {
        Ok(CLSID_GAUSSIAN_BLUR)
    }
    fn GetNamedPropertyMapping(&self, _: &PCWSTR, _: *mut u32, _: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING) -> windows::core::Result<()> {
        Err(E_INVALIDARG.into())
    }
    // Standard deviation, optimization (balanced) and border mode (soft).
    fn GetPropertyCount(&self) -> windows::core::Result<u32> {
        Ok(3)
    }
    fn GetProperty(&self, index: u32) -> windows::core::Result<IPropertyValue> {
        match index {
            0 => PropertyValue::CreateSingle(self.deviation)?.cast(),
            1 => PropertyValue::CreateUInt32(1)?.cast(),
            2 => PropertyValue::CreateUInt32(0)?.cast(),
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

// ---- Spring -----------------------------------------------------------------

/// A damped spring from 0 to 1, the same model the compositor runs, so we
/// know where an interrupted morph is and how fast it's moving.
#[derive(Clone, Copy)]
struct Spring {
    omega: f32,
    zeta: f32,
    v0: f32,
}

impl Spring {
    /// When it's within a hair of rest (capped, so a soft spring still ends).
    fn settle(&self) -> f32 {
        let mut t = 0.0;
        while t < 1.5 {
            t += 1.0 / 120.0;
            let (p, dp) = self.at(t);
            if (p - 1.0).abs() < 0.002 && dp.abs() < 0.02 {
                break;
            }
        }
        t
    }

    /// Progress and its rate at `t` seconds.
    fn at(&self, t: f32) -> (f32, f32) {
        let (w, z) = (self.omega, self.zeta);
        // y = progress - 1, starting at -1 with velocity v0.
        if z < 1.0 {
            let wd = w * (1.0 - z * z).sqrt();
            let (a, b) = (-1.0, (self.v0 - z * w) / wd);
            let e = (-z * w * t).exp();
            let (cos, sin) = ((wd * t).cos(), (wd * t).sin());
            let y = e * (a * cos + b * sin);
            let dy = e * ((-z * w * a + wd * b) * cos + (-z * w * b - wd * a) * sin);
            (1.0 + y, dy)
        } else {
            let (a, b) = (-1.0, self.v0 - w);
            let e = (-w * t).exp();
            (1.0 + (a + b * t) * e, (b - w * (a + b * t)) * e)
        }
    }
}

// Keyframes sit at progress -1/3, 0, 1 and 4/3 (extrapolated), so the
// spring's overshoot and undershoot show as a real bounce.
const KEY_LOW: f32 = -1.0 / 3.0;
const KEY_HIGH: f32 = 4.0 / 3.0;

struct Morph {
    from: Vals,
    to: Vals,
    started: Instant,
    spring: Spring,
}

impl Morph {
    fn now(&self) -> (Vals, (f32, f32)) {
        let (p, dp) = self.spring.at(self.started.elapsed().as_secs_f32());
        let (dw, dh) = Vals::size(&self.from, &self.to);
        (Vals::lerp(&self.from, &self.to, p), (dw * dp, dh * dp))
    }
}

// ---- Threshold, for the liquid neck between the island and its bubble ----------

const CLSID_COLOR_MATRIX: GUID = GUID::from_u128(0x921f03d6_641c_47df_852d_b4bb6153ae11);

/// Alpha above one half becomes solid, below becomes clear: applied after a
/// blur, two nearby shapes merge through a smooth neck (metaballs).
#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct Threshold {
    source: IGraphicsEffectSource,
}

impl IGraphicsEffect_Impl for Threshold {
    fn Name(&self) -> windows::core::Result<windows::core::HSTRING> {
        Ok(HSTRING::from("threshold"))
    }
    fn SetName(&self, _: &HSTRING) -> windows::core::Result<()> {
        Ok(())
    }
}
impl IGraphicsEffectSource_Impl for Threshold {}
impl IGraphicsEffectD2D1Interop_Impl for Threshold {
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
            // Black, with alpha' = 12 * alpha - 5.5 (rows: R, G, B, A, offset).
            0 => {
                let mut m = [0.0f32; 20];
                m[15] = 12.0;
                m[19] = -5.5;
                PropertyValue::CreateSingleArray(&m)?.cast()
            }
            1 => PropertyValue::CreateUInt32(2)?.cast(), // straight alpha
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

// ---- A shape and its spring --------------------------------------------------------

/// One outline the compositor morphs: its geometry, the controller that
/// scrubs it, the spring's progress P, and where the current morph runs.
struct Shape {
    geometry: CompositionPathGeometry,
    controller: AnimationController,
    props: CompositionPropertySet,
    morph: Option<Morph>,
}

impl Shape {
    fn new(compositor: &Compositor) -> windows::core::Result<Self> {
        let props = compositor.CreatePropertySet()?;
        props.InsertScalar(&HSTRING::from("P"), 1.0)?;
        let controller = compositor.CreateAnimationController()?;
        controller.Pause()?;
        let scrub = compositor.CreateExpressionAnimationWithExpression(&HSTRING::from(format!(
            "Clamp((body.P - ({KEY_LOW})) / ({KEY_HIGH} - ({KEY_LOW})), 0, 1)"
        )))?;
        scrub.SetReferenceParameter(&HSTRING::from("body"), &props)?;
        controller.StartAnimation(&HSTRING::from("Progress"), &scrub)?;
        Ok(Shape { geometry: compositor.CreatePathGeometry()?, controller, props, morph: None })
    }

    fn target(&self) -> Option<Vals> {
        self.morph.as_ref().map(|m| m.to)
    }

    /// Spring to `to` from wherever the shape is now, keeping its speed.
    /// Returns where the morph starts, and how long it takes to settle.
    fn morph_to(
        &mut self,
        compositor: &Compositor,
        factory: &ID2D1Factory1,
        to: Vals,
        omega: f32,
        zeta: f32,
        instant: bool,
    ) -> windows::core::Result<(Vals, f32)> {
        let (from, velocity) = match &self.morph {
            Some(m) if !instant => m.now(),
            _ => (to, (0.0, 0.0)),
        };
        let (dw, dh) = Vals::size(&from, &to);
        let reach = dw * dw + dh * dh;
        let v0 = if reach > 1.0 { (velocity.0 * dw + velocity.1 * dh) / reach } else { 0.0 };

        let linear = compositor.CreateLinearEasingFunction()?;
        let keys = compositor.CreatePathKeyFrameAnimation()?;
        keys.SetDuration(TimeSpan { Duration: 10_000_000 })?;
        let span = KEY_HIGH - KEY_LOW;
        for p in [KEY_LOW, 0.0, 1.0, KEY_HIGH] {
            let source: IGeometrySource2D = Geometry(outline(factory, &Vals::lerp(&from, &to, p))?).into();
            keys.InsertKeyFrameWithEasingFunction((p - KEY_LOW) / span, &CompositionPath::Create(&source)?, &linear)?;
        }
        self.geometry.StartAnimationWithController(&HSTRING::from("Path"), &keys, &self.controller)?;

        if instant || from == to {
            self.props.InsertScalar(&HSTRING::from("P"), 1.0)?;
            self.morph = Some(Morph { from: to, to, started: Instant::now(), spring: Spring { omega, zeta, v0: 0.0 } });
            return Ok((to, 0.0));
        }
        self.props.InsertScalar(&HSTRING::from("P"), 0.0)?;
        // Windows' own spring follows a different model (and doesn't line up
        // with the content's), so the exact curve is sampled here, one key per
        // frame, and the compositor plays it back on its own.
        let spring = Spring { omega, zeta, v0 };
        let settle = spring.settle();
        let progress = compositor.CreateScalarKeyFrameAnimation()?;
        progress.SetDuration(TimeSpan { Duration: (settle * 10_000_000.0) as i64 })?;
        let steps = (settle * 120.0).ceil().max(2.0) as usize;
        for i in 1..=steps {
            let t = settle * i as f32 / steps as f32;
            let value = if i == steps { 1.0 } else { spring.at(t).0 };
            progress.InsertKeyFrameWithEasingFunction(i as f32 / steps as f32, value, &linear)?;
        }
        self.props.StartAnimation(&HSTRING::from("P"), &progress)?;
        self.morph = Some(Morph { from, to, started: Instant::now(), spring });
        Ok((from, settle))
    }
}

/// The split bubble beside the island (a second live activity).
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BubbleTarget {
    pub size: f64,
    pub gap: f64,
    /// Docked: flat top, like a small notch.
    pub docked: bool,
}

/// Where the bubble sits beside the island, or, hidden, tucked small inside
/// its right edge (where it grows out of, and goes back into).
fn bubble_vals(island: &BodyTarget, bubble: &BubbleTarget, shown: bool, dpi: f32) -> Vals {
    let size = bubble.size;
    let right = island.x + island.width;
    let (cx, s) = if shown { (right + bubble.gap + size / 2.0, size) } else { (right - size * 0.55, size * 0.45) };
    Vals::of(
        &BodyTarget {
            x: cx - s / 2.0,
            width: s,
            height: s,
            top_radius: if bubble.docked { 0.0 } else { s / 2.0 },
            bottom_radius: s / 2.0,
            ear: 0.0,
            smoothing: 0.0,
            scale: 1.0,
            bubble: None,
            ..*island
        },
        dpi,
    )
}

// ---- The body -----------------------------------------------------------------

pub struct Body {
    compositor: Compositor,
    factory: ID2D1Factory1,
    root: ContainerVisual,
    island: Shape,
    bubble: Shape,
    bubble_layers: ContainerVisual,
    glass: SpriteVisual,
    bubble_glass: SpriteVisual,
    fill: CompositionColorBrush,
    goo: LayerVisual,
    rim: ShapeVisual,
    /// The lit rim's gradient, turned toward the light (set_light).
    rim_gradient: CompositionLinearGradientBrush,
    strokes: [CompositionSpriteShape; 2],
    shadow: DropShadow,
    sheen: SpriteVisual,
    sheen_brush: CompositionRadialGradientBrush,
    edge: LayerVisual,
    edge_stroke: CompositionSpriteShape,
    last: Option<BodyTarget>,
    /// Mac glass is drawing: it makes its own material, so the grey veil
    /// (the fill over the plain blur) is left out.
    lens_material: std::cell::Cell<bool>,
    /// The rim's width at this screen's scale, for putting it back.
    rim_width: std::cell::Cell<f32>,
}

impl Body {
    /// Builds the visuals under `parent`; `glass_brush` is the blurred backdrop
    /// (used twice: the island and its bubble).
    pub fn new(compositor: &Compositor, parent: &ContainerVisual, glass_brush: &CompositionBrush, bubble_glass_brush: &CompositionBrush) -> windows::core::Result<Self> {
        let factory: ID2D1Factory1 = unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
        let root = compositor.CreateContainerVisual()?;
        root.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
        parent.Children()?.InsertAtTop(&root)?;
        let island = Shape::new(compositor)?;
        let bubble = Shape::new(compositor)?;
        let black = compositor.CreateColorBrushWithColor(Color { A: 255, R: 0, G: 0, B: 0 })?;

        // Drop shadow, shaped by a live picture of the outline (a visual
        // surface), so it follows every morph and never darkens the glass more
        // than the web version did.
        const AREA: Vector2 = Vector2 { X: 2400.0, Y: 1200.0 };
        let silhouette = compositor.CreateShapeVisual()?;
        silhouette.SetSize(AREA)?;
        for g in [&island.geometry, &bubble.geometry] {
            let solid = compositor.CreateSpriteShapeWithGeometry(g)?;
            solid.SetFillBrush(&black)?;
            silhouette.Shapes()?.Append(&solid)?;
        }
        let surface = compositor.CreateVisualSurface()?;
        surface.SetSourceVisual(&silhouette)?;
        surface.SetSourceSize(AREA)?;
        let mask = compositor.CreateSurfaceBrushWithSurface(&surface)?;
        mask.SetStretch(CompositionStretch::None)?;
        mask.SetHorizontalAlignmentRatio(0.0)?;
        mask.SetVerticalAlignmentRatio(0.0)?;
        let shadow = compositor.CreateDropShadow()?;
        shadow.SetMask(&mask)?;
        shadow.SetOpacity(0.0)?;
        let caster = compositor.CreateSpriteVisual()?;
        caster.SetSize(AREA)?;
        caster.SetShadow(&shadow)?;
        root.Children()?.InsertAtTop(&caster)?;

        // The liquid neck: island and bubble, blurred and thresholded, so where
        // they're close they flow into each other. The crisp shapes sit on
        // top, so only the neck between them shows.
        let goo = compositor.CreateLayerVisual()?;
        goo.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
        let blobs = compositor.CreateShapeVisual()?;
        blobs.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
        for g in [&island.geometry, &bubble.geometry] {
            let blob = compositor.CreateSpriteShapeWithGeometry(g)?;
            blob.SetFillBrush(&black)?;
            blobs.Shapes()?.Append(&blob)?;
        }
        goo.Children()?.InsertAtTop(&blobs)?;
        let source: IGraphicsEffectSource = CompositionEffectSourceParameter::Create(&HSTRING::from("source"))?.cast()?;
        let blurred: IGraphicsEffect = Blur { source, deviation: 7.0 }.into();
        let threshold: IGraphicsEffect = Threshold { source: blurred.cast()? }.into();
        match compositor.CreateEffectFactory(&threshold).and_then(|f| f.CreateBrush()) {
            Ok(brush) => {
                goo.SetEffect(&brush)?;
                root.Children()?.InsertAtTop(&goo)?;
            }
            Err(e) => crate::elog!("[LIQUID] no liquid neck: {}", e.message()),
        }

        let layer = |parent: &ContainerVisual, brush: &CompositionBrush, geometry: &CompositionPathGeometry| -> windows::core::Result<SpriteVisual> {
            let v = compositor.CreateSpriteVisual()?;
            v.SetBrush(brush)?;
            v.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
            v.SetClip(&compositor.CreateGeometricClipWithGeometry(geometry)?)?;
            parent.Children()?.InsertAtTop(&v)?;
            Ok(v)
        };
        let fill = compositor.CreateColorBrushWithColor(Color { A: 255, R: 0, G: 0, B: 0 })?;
        let bubble_layers = compositor.CreateContainerVisual()?;
        bubble_layers.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
        bubble_layers.SetOpacity(0.0)?;
        root.Children()?.InsertAtTop(&bubble_layers)?;
        let bubble_glass = layer(&bubble_layers, bubble_glass_brush, &bubble.geometry)?;
        layer(&bubble_layers, &fill.cast()?, &bubble.geometry)?;
        let glass = layer(&root, glass_brush, &island.geometry)?;
        layer(&root, &fill.cast()?, &island.geometry)?;

        // Glass: a sheen across the top, placed over the island as it moves.
        let sheen_brush = compositor.CreateRadialGradientBrush()?;
        sheen_brush.SetMappingMode(CompositionMappingMode::Absolute)?;
        sheen_brush.ColorStops()?.Append(&compositor.CreateColorGradientStopWithOffsetAndColor(0.0, Color { A: 46, R: 255, G: 255, B: 255 })?)?;
        sheen_brush.ColorStops()?.Append(&compositor.CreateColorGradientStopWithOffsetAndColor(0.55, Color { A: 0, R: 255, G: 255, B: 255 })?)?;
        let sheen = layer(&root, &sheen_brush.cast()?, &island.geometry)?;

        // Glass: the rim gathers light like the edge of a lens, and the bottom
        // sinks into shade - a wide stroke inside the outline, blurred.
        let edge = compositor.CreateLayerVisual()?;
        edge.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
        edge.SetClip(&compositor.CreateGeometricClipWithGeometry(&island.geometry)?)?;
        let glow = compositor.CreateLinearGradientBrush()?;
        glow.SetStartPoint(Vector2 { X: 0.0, Y: 0.0 })?;
        glow.SetEndPoint(Vector2 { X: 0.0, Y: 1.0 })?;
        for (offset, c) in [(0.0, Color { A: 51, R: 255, G: 255, B: 255 }), (0.6, Color { A: 20, R: 255, G: 255, B: 255 }), (1.0, Color { A: 77, R: 0, G: 0, B: 0 })] {
            glow.ColorStops()?.Append(&compositor.CreateColorGradientStopWithOffsetAndColor(offset, c)?)?;
        }
        let edge_shapes = compositor.CreateShapeVisual()?;
        edge_shapes.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
        let edge_stroke = compositor.CreateSpriteShapeWithGeometry(&island.geometry)?;
        edge_stroke.SetStrokeBrush(&glow)?;
        edge_stroke.SetStrokeThickness(18.0)?;
        edge_shapes.Shapes()?.Append(&edge_stroke)?;
        edge.Children()?.InsertAtTop(&edge_shapes)?;
        let source: IGraphicsEffectSource = CompositionEffectSourceParameter::Create(&HSTRING::from("source"))?.cast()?;
        let blur: IGraphicsEffect = Blur { source, deviation: 7.5 }.into();
        match compositor.CreateEffectFactory(&blur).and_then(|f| f.CreateBrush()) {
            Ok(brush) => edge.SetEffect(&brush)?,
            Err(e) => crate::elog!("[LIQUID] edge glow without blur: {}", e.message()),
        }
        root.Children()?.InsertAtTop(&edge)?;

        // Lit rim: light catches the top-left and bottom-right corners.
        let gradient = compositor.CreateLinearGradientBrush()?;
        gradient.SetStartPoint(Vector2 { X: 0.0, Y: 0.0 })?;
        gradient.SetEndPoint(Vector2 { X: 1.0, Y: 1.0 })?;
        for (offset, alpha) in [(0.0, 230u8), (0.18, 77), (0.45, 26), (0.6, 26), (0.85, 115), (1.0, 180)] {
            gradient.ColorStops()?.Append(&compositor.CreateColorGradientStopWithOffsetAndColor(offset, Color { A: alpha, R: 255, G: 255, B: 255 })?)?;
        }
        let rim = compositor.CreateShapeVisual()?;
        rim.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
        let stroke = compositor.CreateSpriteShapeWithGeometry(&island.geometry)?;
        stroke.SetStrokeBrush(&gradient)?;
        rim.Shapes()?.Append(&stroke)?;
        root.Children()?.InsertAtTop(&rim)?;
        // The bubble's rim lives with the bubble, so it fades with it.
        let bubble_rim = compositor.CreateShapeVisual()?;
        bubble_rim.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
        let bubble_stroke = compositor.CreateSpriteShapeWithGeometry(&bubble.geometry)?;
        bubble_stroke.SetStrokeBrush(&gradient)?;
        bubble_rim.Shapes()?.Append(&bubble_stroke)?;
        bubble_layers.Children()?.InsertAtTop(&bubble_rim)?;

        Ok(Body {
            compositor: compositor.clone(),
            factory,
            root,
            island,
            bubble,
            bubble_layers,
            glass,
            bubble_glass,
            fill,
            goo,
            rim,
            rim_gradient: gradient,
            strokes: [stroke, bubble_stroke],
            shadow,
            sheen,
            sheen_brush,
            edge,
            edge_stroke,
            last: None,
            lens_material: std::cell::Cell::new(false),
            rim_width: std::cell::Cell::new(1.2),
        })
    }

    /// Turn the lit rim by `degrees` from its resting diagonal (top-left to
    /// bottom-right), about the island's centre, toward where the light is.
    pub fn set_light(&self, degrees: f32) -> windows::core::Result<()> {
        let (sin, cos) = degrees.to_radians().sin_cos();
        // The resting line runs from (0,0) to (1,1); rotate its half (0.5,0.5).
        let (hx, hy) = (0.5 * cos - 0.5 * sin, 0.5 * sin + 0.5 * cos);
        self.rim_gradient.SetStartPoint(Vector2 { X: 0.5 - hx, Y: 0.5 - hy })?;
        self.rim_gradient.SetEndPoint(Vector2 { X: 0.5 + hx, Y: 0.5 + hy })
    }

    /// Whether the body is glass (not the solid style).
    pub fn is_glass(&self) -> bool {
        self.last.is_some_and(|l| l.glass)
    }

    /// Paint the island and its bubble with these (the system blur, or the
    /// clear glass from lens.rs).
    /// Mac glass on or off: with it, the glass is its material, and the veil goes.
    pub fn set_lens_material(&self, on: bool) -> windows::core::Result<()> {
        if self.lens_material.replace(on) != on {
            if let Some(last) = &self.last {
                self.fill.SetColor(self.fill_color(last))?;
            }
            // Mac glass draws its own lit edge (lens.hlsl): the rim stroke
            // would double it.
            self.apply_rim_width()?;
        }
        Ok(())
    }

    fn apply_rim_width(&self) -> windows::core::Result<()> {
        let width = if self.lens_material.get() { 0.0 } else { self.rim_width.get() };
        for stroke in &self.strokes {
            stroke.SetStrokeThickness(width)?;
        }
        Ok(())
    }

    /// The fill over the glass: solid black, or the tinted veil over the blur
    /// (none over Mac glass, which makes its own material).
    fn fill_color(&self, target: &BodyTarget) -> Color {
        if !target.glass {
            return Color { A: 255, R: 0, G: 0, B: 0 };
        }
        if self.lens_material.get() {
            return Color { A: 0, R: 0, G: 0, B: 0 };
        }
        let light = target.light.clamp(0.0, 1.0);
        let mix = |dark: f64, bright: f64| (dark + (bright - dark) * light).round() as u8;
        Color { A: (target.tint.clamp(0.0, 1.0) * 255.0) as u8, R: mix(22.0, 250.0), G: mix(22.0, 250.0), B: mix(28.0, 252.0) }
    }

    pub fn set_glass_brushes(&self, island: &CompositionBrush, bubble: &CompositionBrush) -> windows::core::Result<()> {
        self.glass.SetBrush(island)?;
        self.bubble_glass.SetBrush(bubble)
    }

    /// The glass shapes as they are right now, mid-morph included, for the
    /// clear glass's lens; and whether a morph is still moving them.
    pub fn lens_shapes(&self) -> (Vec<crate::lens::LensShape>, bool) {
        let mut shapes = Vec::new();
        let mut moving = false;
        let bubble_on = self.last.is_some_and(|l| l.bubble.is_some());
        for (shape, wanted) in [(&self.island, true), (&self.bubble, bubble_on)] {
            let Some(morph) = &shape.morph else { continue };
            let busy = morph.started.elapsed().as_secs_f32() < morph.spring.settle();
            moving |= busy;
            if !wanted && !busy {
                continue;
            }
            let (v, _) = if busy { morph.now() } else { (morph.to, (0.0, 0.0)) };
            let [cx, top, w, h, tr, br, _, smoothing] = v.0;
            let half = w.min(h) / 2.0;
            let (bottom_radius, power) = lens_corner(br, smoothing, half);
            let (top_radius, _) = lens_corner(tr, smoothing, half);
            shapes.push(crate::lens::LensShape {
                cx,
                cy: top + h / 2.0,
                half_width: w / 2.0,
                half_height: h / 2.0,
                top_radius,
                bottom_radius,
                power,
            });
        }
        (shapes, moving)
    }

    /// Test bench only (examples/liquid_body.rs): hide named layers.
    #[allow(dead_code)]
    pub fn debug_hide(&self, names: &[String]) {
        for name in names {
            let _ = match name.as_str() {
                "shadow" => self.shadow.SetOpacity(0.0),
                "sheen" => self.sheen.SetIsVisible(false),
                "edge" => self.edge.SetIsVisible(false),
                "rim" => self.rim.SetIsVisible(false),
                "glass" => self.glass.SetIsVisible(false),
                "goo" => self.goo.SetIsVisible(false),
                _ => Ok(()),
            };
        }
    }

    pub fn set_visible(&self, visible: bool) {
        let _ = self.root.SetIsVisible(visible);
    }

    /// Morph to `target` (or jump, when `instant`). `dpi` is the scale factor.
    pub fn set(&mut self, target: &BodyTarget, dpi: f32, instant: bool) -> windows::core::Result<()> {
        let to = Vals::of(target, dpi);
        let shadow_changed = self.last.map_or(true, |l| l.shadow != target.shadow || l.shadow_blur != target.shadow_blur || l.shadow_y != target.shadow_y);
        if shadow_changed {
            let [r, g, b, a] = target.shadow;
            self.shadow.SetColor(Color { A: 255, R: r, G: g, B: b })?;
            self.shadow.SetOpacity(a as f32 / 255.0)?;
            self.shadow.SetBlurRadius(target.shadow_blur as f32 * dpi)?;
            self.shadow.SetOffset(Vector3 { X: 0.0, Y: target.shadow_y as f32 * dpi, Z: 0.0 })?;
        }
        let style_changed = self.last.map_or(true, |l| l.glass != target.glass || l.tint != target.tint || l.light != target.light);
        if style_changed {
            self.fill.SetColor(self.fill_color(target))?;
            self.glass.SetIsVisible(target.glass)?;
            self.bubble_glass.SetIsVisible(target.glass)?;
            self.rim.SetIsVisible(target.glass)?;
            self.sheen.SetIsVisible(target.glass)?;
            self.edge.SetIsVisible(target.glass)?;
            // The neck is solid black: only for the solid style.
            self.goo.SetIsVisible(!target.glass)?;
            self.rim_width.set(1.2 * dpi);
            self.apply_rim_width()?;
            self.edge_stroke.SetStrokeThickness(18.0 * dpi)?;
        }
        let bubble_was = self.last.and_then(|l| l.bubble);
        self.last = Some(*target);
        let omega = std::f32::consts::TAU / target.period.max(0.05) as f32;
        let zeta = target.damping.clamp(0.05, 1.5) as f32;

        if self.island.target() != Some(to) || instant {
            let (from, _) = self.island.morph_to(&self.compositor, &self.factory, to, omega, zeta, instant)?;
            self.follow_sheen(&from, &to)?;
        }

        // The bubble grows out of the island's edge and goes back into it.
        let shown = target.bubble.is_some();
        let Some(spec) = target.bubble.or(bubble_was) else { return Ok(()) };
        let bubble_to = bubble_vals(target, &spec, shown, dpi);
        // A touch softer than the island, so the drop visibly stretches away.
        let (b_omega, b_zeta) = (omega / 1.35, zeta * 0.9);
        if self.bubble.target() != Some(bubble_to) || instant {
            if shown && bubble_was.is_none() && !instant {
                // Start tucked inside the island, wherever that is now.
                let tucked = bubble_vals(target, &spec, false, dpi);
                self.bubble.morph_to(&self.compositor, &self.factory, tucked, b_omega, b_zeta, true)?;
            }
            let (_, settle) = self.bubble.morph_to(&self.compositor, &self.factory, bubble_to, b_omega, b_zeta, instant)?;
            if shown {
                self.bubble_layers.SetOpacity(1.0)?;
            } else {
                // Fade only at the very end, once it's back inside the island.
                let fade = self.compositor.CreateScalarKeyFrameAnimation()?;
                fade.SetDuration(TimeSpan { Duration: ((settle.max(0.05)) * 10_000_000.0) as i64 })?;
                fade.InsertKeyFrame(0.7, 1.0)?;
                fade.InsertKeyFrame(1.0, 0.0)?;
                self.bubble_layers.StartAnimation(&HSTRING::from("Opacity"), &fade)?;
            }
        }
        Ok(())
    }

    /// Keep the sheen's ellipse over the island through a morph: centred 30%
    /// across and above the top, reaching 1.1x its size, linear like the outline.
    fn follow_sheen(&self, from: &Vals, to: &Vals) -> windows::core::Result<()> {
        let ellipse = |v: &Vals| {
            let [cx, y0, w, h, ..] = v.0;
            ((cx - w / 2.0 + 0.3 * w, y0 - 0.2 * h), (1.1 * w, 1.1 * h))
        };
        let ((fc, fr), (tc, tr)) = (ellipse(from), ellipse(to));
        for (property, a, b) in [("EllipseCenter", fc, tc), ("EllipseRadius", fr, tr)] {
            let follow = self.compositor.CreateExpressionAnimationWithExpression(&HSTRING::from(format!(
                "Vector2({} + ({}) * body.P, {} + ({}) * body.P)",
                a.0,
                b.0 - a.0,
                a.1,
                b.1 - a.1
            )))?;
            follow.SetReferenceParameter(&HSTRING::from("body"), &self.island.props)?;
            self.sheen_brush.StartAnimation(&HSTRING::from(property), &follow)?;
        }
        Ok(())
    }
}

/// The lens draws corners as a p-norm (superellipse); this is the one that
/// traces the continuous corner `corner()` builds for radius `r`, so light
/// bends along exactly the edge the body shows. Fitted numerically: at
/// Apple's 60% smoothing the curve is a superellipse 1.18 r wide with
/// exponent 2.45 (within 0.5% of r); with no smoothing, a circle. Smoothing
/// shrinks where there is no room, as in `corner()`, so capsules stay round.
fn lens_corner(r: f32, smoothing: f32, half: f32) -> (f32, f32) {
    if r <= 0.0 {
        return (0.0, 2.0);
    }
    let r = r.min(half);
    let s = smoothing.clamp(0.0, (half / r - 1.0).max(0.0));
    ((r * (1.0 + 0.3 * s)).min(half), 2.0 + 0.75 * s)
}

#[cfg(test)]
mod lens_corner_tests {
    use super::lens_corner;

    #[test]
    fn matches_the_drawn_corner() {
        // The open island: 30 px corners with Apple's smoothing.
        let (r, p) = lens_corner(30.0, 0.6, 122.0);
        assert!((r - 35.4).abs() < 0.01 && (p - 2.45).abs() < 0.001);
        // A capsule has no room to smooth: a plain circle.
        assert_eq!(lens_corner(18.0, 0.6, 18.0), (18.0, 2.0));
        assert_eq!(lens_corner(0.0, 0.6, 18.0), (0.0, 2.0));
    }
}
