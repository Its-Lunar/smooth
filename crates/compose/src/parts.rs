//! Small things that move on top of painted content. The compositor runs all of them; once
//! started they cost the program nothing. Sizes are physical pixels.
use crate::gfx::{Gfx, Layer};
use crate::glass::{fade, go, put, single, span, ui_color};
use crate::painter::TextStyle;
use smooth_motion::Spring;
use smooth_shapes::color::Color;
use smooth_shapes::{rect, Rect};
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

fn v2(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}
fn v3(x: f32, y: f32) -> Vector3 {
    Vector3 { X: x, Y: y, Z: 0.0 }
}

/// Move a visual to a place, on a spring or at once.
pub fn glide(v: &impl Interface, x: f32, y: f32, on: Option<Spring>) -> Result<()> {
    let v: Visual = v.cast()?;
    match on {
        Some(s) => {
            go(&v, h!("Offset.X"), None, x, Some(s), Duration::ZERO)?;
            go(&v, h!("Offset.Y"), None, y, Some(s), Duration::ZERO)
        }
        None => {
            v.SetOffset(v3(x, y))?;
            put(&v, h!("Offset.X"), x)?;
            put(&v, h!("Offset.Y"), y)
        }
    }
}

/// Let a visual go on up or down as fast as it was pushed, in pixels per second.
pub fn push(v: &impl Interface, y: f32, speed: f32, s: Spring) -> Result<()> {
    let v: CompositionObject = v.cast()?;
    let a = v.Compositor()?.CreateSpringScalarAnimation()?;
    a.SetDampingRatio(s.zeta)?;
    a.SetPeriod(span(s.period()))?;
    a.SetInitialVelocity(speed)?;
    a.SetFinalValue(&single(y)?)?;
    v.StartAnimation(h!("Offset.Y"), &a)
}

/// A rounded outline or highlight that glides from place to place.
pub struct Frame {
    pub visual: ShapeVisual,
    geo: CompositionRoundedRectangleGeometry,
    shape: CompositionSpriteShape,
    line: f32,
    /// Where it stands, and until when it can be seen if it is on its way out.
    at: Cell<Option<(Rect, Option<Instant>)>>,
}

impl Frame {
    /// `line`: thickness of the outline; 0 for a filled highlight.
    pub fn new(gfx: &Gfx, area: (f32, f32), line: f32, col: Color) -> Result<Frame> {
        let c = &gfx.compositor;
        let visual = c.CreateShapeVisual()?;
        visual.SetSize(v2(area.0, area.1))?;
        visual.SetOpacity(0.0)?;
        let geo = c.CreateRoundedRectangleGeometry()?;
        let shape = c.CreateSpriteShapeWithGeometry(&geo)?;
        if line > 0.0 {
            shape.SetStrokeThickness(line)?;
        }
        visual.Shapes()?.Append(&shape)?;
        let f = Frame { visual, geo, shape, line, at: Cell::new(None) };
        f.color(gfx, col)?;
        Ok(f)
    }
    pub fn color(&self, gfx: &Gfx, col: Color) -> Result<()> {
        let b = gfx.compositor.CreateColorBrushWithColor(ui_color(col))?;
        if self.line > 0.0 {
            self.shape.SetStrokeBrush(&b)
        } else {
            self.shape.SetFillBrush(&b)
        }
    }
    pub fn at(&self) -> Option<Rect> {
        self.at.get().filter(|a| a.1.is_none()).map(|a| a.0)
    }
    /// The same, or where it is just fading.
    pub fn seen(&self) -> Option<Rect> {
        self.at.get().filter(|a| a.1.is_none_or(|end| Instant::now() < end)).map(|a| a.0)
    }
    /// Glides when it can be seen, otherwise appears in place.
    pub fn go(&self, r: Rect, radius: f32, on: Option<Spring>, time: Duration) -> Result<()> {
        let (was, shown) = (self.seen(), self.at().is_some());
        self.at.set(Some((r, None)));
        if !shown {
            fade(&self.visual, None, 1.0, time, Duration::ZERO)?;
        }
        if was == Some(r) {
            return Ok(());
        }
        let i = self.line / 2.0;
        let a = r.inset(i, i);
        let q = (radius - i).max(0.0).min(a.w / 2.0).min(a.h / 2.0);
        self.geo.SetCornerRadius(v2(q, q))?;
        match on.filter(|_| was.is_some()) {
            Some(k) => self.shape_to(a, k)?,
            None => {
                self.geo.SetOffset(v2(a.x, a.y))?;
                self.geo.SetSize(v2(a.w, a.h))?;
                Self::parts(a).into_iter().try_for_each(|(n, v)| put(&self.geo, n, v))?;
            }
        }
        Ok(())
    }
    fn shape_to(&self, a: Rect, on: Spring) -> Result<()> {
        Self::parts(a).into_iter().try_for_each(|(n, v)| go(&self.geo, n, None, v, Some(on), Duration::ZERO))
    }
    fn parts(a: Rect) -> [(&'static HSTRING, f32); 4] {
        [(h!("Offset.X"), a.x), (h!("Offset.Y"), a.y), (h!("Size.X"), a.w), (h!("Size.Y"), a.h)]
    }
    /// Draw in by `by` under a finger, and out again with 0.
    pub fn squeeze(&self, by: f32, on: Option<Spring>) -> Result<()> {
        let i = self.line / 2.0 + by;
        match (self.at(), on) {
            (Some(r), Some(s)) => self.shape_to(r.inset(i, i), s),
            _ => Ok(()),
        }
    }
    pub fn hide(&self, time: Duration) -> Result<()> {
        self.hide_after(time, Duration::ZERO)
    }
    /// Wait a little before it fades: on the way over the gap to the next place it should not blink.
    pub fn hide_after(&self, time: Duration, wait: Duration) -> Result<()> {
        let Some((r, end)) = self.at.get() else { return Ok(()) };
        let gone = Instant::now() + wait + time;
        if end.is_some_and(|t| t <= gone) {
            return Ok(());
        }
        self.at.set(Some((r, Some(gone))));
        fade(&self.visual, None, 0.0, time, wait)
    }
}

/// Bars that dance to the music.
pub struct Wave {
    pub visual: ShapeVisual,
    props: CompositionPropertySet,
    shapes: Vec<CompositionSpriteShape>,
}
const BAR: [&HSTRING; 5] = [h!("a"), h!("b"), h!("c"), h!("d"), h!("e")];

impl Wave {
    pub fn new(gfx: &Gfx, r: Rect, col: Color) -> Result<Wave> {
        let c = &gfx.compositor;
        let visual = c.CreateShapeVisual()?;
        visual.SetSize(v2(r.w, r.h))?;
        visual.SetOffset(v3(r.x, r.y))?;
        let props = c.CreatePropertySet()?;
        let step = r.w / BAR.len() as f32;
        let w = (step * 0.62).round().max(2.0);
        let mut shapes = vec![];
        for (i, n) in BAR.iter().enumerate() {
            props.InsertScalar(n, 0.0)?;
            let geo = c.CreateRoundedRectangleGeometry()?;
            geo.SetCornerRadius(v2(w / 2.0, w / 2.0))?;
            let x = (i as f32 * step + (step - w) / 2.0).round();
            let tall = format!("({w} + ({} - {w}) * p.{n})", r.h);
            for (name, e) in [(h!("Size"), format!("Vector2({w}, {tall})")), (h!("Offset"), format!("Vector2({x}, ({} - {tall}) / 2)", r.h))] {
                let e = c.CreateExpressionAnimationWithExpression(&HSTRING::from(e))?;
                e.SetReferenceParameter(h!("p"), &props)?;
                geo.StartAnimation(name, &e)?;
            }
            let s = c.CreateSpriteShapeWithGeometry(&geo)?;
            visual.Shapes()?.Append(&s)?;
            shapes.push(s);
        }
        let w = Wave { visual, props, shapes };
        w.color(gfx, col)?;
        Ok(w)
    }
    pub fn color(&self, gfx: &Gfx, col: Color) -> Result<()> {
        let b = gfx.compositor.CreateColorBrushWithColor(ui_color(col))?;
        self.shapes.iter().try_for_each(|s| s.SetFillBrush(&b))
    }
    /// Loudness of each bar, 0–1; it is reached in `time`.
    pub fn set(&self, levels: &[f32; 5], time: Duration) -> Result<()> {
        let c = self.props.Compositor()?;
        for (n, v) in BAR.iter().zip(levels) {
            let a = c.CreateScalarKeyFrameAnimation()?;
            a.InsertKeyFrameWithEasingFunction(1.0, v.clamp(0.0, 1.0), &c.CreateLinearEasingFunction()?)?;
            a.SetDuration(span(time))?;
            self.props.StartAnimation(n, &a)?;
        }
        Ok(())
    }
}

/// A line of text too long for its place, passing by with soft edges.
pub struct Marquee {
    pub visual: SpriteVisual,
    _text: Layer,
    _mask: Layer,
}
impl Marquee {
    /// `rtl`: the text is read from right to left, so it begins there and passes the other way.
    pub fn new(gfx: &Rc<Gfx>, r: Rect, scale: f32, text: &str, style: TextStyle, rtl: bool) -> Result<Marquee> {
        let c = &gfx.compositor;
        // The edge where it begins lies before the text, so its first letter is whole at rest.
        const SOFT: f32 = 8.0;
        let r = rect(if rtl { r.x } else { r.x - SOFT * scale }, r.y, r.w + SOFT * scale, r.h);
        let one = gfx.shared.measure(text, style.size, style.weight, None).0.ceil() + 36.0;
        let (w, h) = (r.w / scale, r.h / scale);
        let line = gfx.layer()?;
        line.paint(one + w, h, scale, |p| {
            p.mirror(rtl);
            p.text(text, rect(SOFT, 0.0, one, h), style);
            p.text(text, rect(SOFT + one, 0.0, one, h), style);
        })?;
        let mask = gfx.layer()?;
        mask.paint(w, h, scale, |p| {
            let white = Color::WHITE;
            p.mirror(rtl);
            p.fill_gradient(p.area(), 0.0, &[(0.0, white.alpha(0.0)), (SOFT / w, white), (0.9, white), (1.0, white.alpha(0.0))], true)
        })?;
        let b = c.CreateMaskBrush()?;
        b.SetSource(line.brush())?;
        b.SetMask(mask.brush())?;
        let visual = c.CreateSpriteVisual()?;
        visual.SetSize(v2(r.w, r.h))?;
        visual.SetOffset(v3(r.x, r.y))?;
        visual.SetBrush(&b)?;
        // Rest, pass by, rest again.
        let a = c.CreateScalarKeyFrameAnimation()?;
        let linear = c.CreateLinearEasingFunction()?;
        let (rest, go) = (3.0, one / 32.0);
        let away = -(one * scale).round();
        let (from, to) = if rtl { (away, 0.0) } else { (0.0, away) };
        a.InsertKeyFrame(0.0, from)?;
        a.InsertKeyFrame(rest / (rest + go), from)?;
        a.InsertKeyFrameWithEasingFunction(1.0, to, &linear)?;
        a.SetDuration(span(Duration::from_secs_f32(rest + go)))?;
        a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        line.brush().StartAnimation(h!("Offset.X"), &a)?;
        Ok(Marquee { visual, _text: line, _mask: mask })
    }
}

/// A classic spinning vinyl record: grooved dark disc with circular album art in the middle
/// and a stationary specular sheen above it. Runs on the compositor thread at zero CPU cost.
pub struct Vinyl {
    pub visual: ContainerVisual,
    disc: ContainerVisual,
    _record: Layer,
    _sheen: Layer,
    spinning: Cell<bool>,
}

impl Vinyl {
    /// Validate `scale.is_finite() && scale > 0.0` so we never divide by zero or NaN.
    pub fn new(gfx: &Rc<Gfx>, r: Rect, scale: f32, cover: Option<&crate::painter::Bitmap>) -> Result<Vinyl> {
        let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
        let c = &gfx.compositor;
        let visual = c.CreateContainerVisual()?;
        visual.SetOffset(v3(r.x, r.y))?;
        visual.SetSize(v2(r.w, r.h))?;

        let disc = c.CreateContainerVisual()?;
        disc.SetSize(v2(r.w, r.h))?;
        disc.SetCenterPoint(v3(r.w / 2.0, r.h / 2.0))?;

        let record = gfx.layer()?;
        let (lw, lh) = (r.w / scale, r.h / scale);
        record.paint(lw, lh, scale, |p| {
            let area = p.area();
            let (cx, cy, rad) = (area.cx(), area.cy(), area.w.min(area.h) / 2.0);
            // Dark vinyl body with subtle outer rim.
            p.circle(cx, cy, rad, smooth_shapes::color::rgb(0x141418));
            p.stroke(rect(cx - rad + 0.5, cy - rad + 0.5, rad * 2.0 - 1.0, rad * 2.0 - 1.0), rad, 1.0, Color::WHITE.alpha(0.14));
            // Concentric vinyl grooves.
            for k in [0.90, 0.84, 0.78, 0.72, 0.67] {
                let gr = rad * k;
                p.stroke(rect(cx - gr, cy - gr, gr * 2.0, gr * 2.0), gr, 0.65, Color::WHITE.alpha(0.055));
            }
            // Circular album art label in the center.
            let art_r = rad * 0.60;
            let art = rect(cx - art_r, cy - art_r, art_r * 2.0, art_r * 2.0);
            if let Some(bmp) = cover {
                p.image(bmp, art, art_r, 1.0);
            } else {
                p.circle(cx, cy, art_r, smooth_shapes::color::rgb(0x282830));
            }
            // Subtle inner label lip + spindle hole.
            p.stroke(art, art_r, 0.9, Color::BLACK.alpha(0.35));
            p.circle(cx, cy, 4.2, smooth_shapes::color::rgb(0x0c0c10));
            p.stroke(rect(cx - 4.2, cy - 4.2, 8.4, 8.4), 4.2, 0.8, Color::WHITE.alpha(0.28));
        })?;
        disc.Children()?.InsertAtTop(&record.visual)?;

        // Stationary diagonal vinyl sheen above the spinning grooves.
        let sheen = gfx.layer()?;
        sheen.paint(lw, lh, scale, |p| {
            let area = p.area();
            let (cx, cy, rad) = (area.cx(), area.cy(), area.w.min(area.h) / 2.0);
            p.fill_gradient(
                rect(cx - rad, cy - rad, rad * 2.0, rad * 2.0),
                rad,
                &[
                    (0.00, Color::WHITE.alpha(0.11)),
                    (0.28, Color::WHITE.alpha(0.02)),
                    (0.50, Color::WHITE.alpha(0.0)),
                    (0.72, Color::WHITE.alpha(0.02)),
                    (1.00, Color::WHITE.alpha(0.09)),
                ],
                false,
            );
        })?;

        let kids = visual.Children()?;
        kids.InsertAtTop(&disc)?;
        kids.InsertAtTop(&sheen.visual)?;
        Ok(Vinyl { visual, disc, _record: record, _sheen: sheen, spinning: Cell::new(false) })
    }

    pub fn set_spinning(&self, on: bool) -> Result<()> {
        if self.spinning.get() == on {
            return Ok(());
        }
        if on {
            let c = self.disc.Compositor()?;
            let a = c.CreateScalarKeyFrameAnimation()?;
            let linear = c.CreateLinearEasingFunction()?;
            a.InsertKeyFrame(0.0, 0.0)?;
            a.InsertKeyFrameWithEasingFunction(1.0, 360.0, &linear)?;
            a.SetDuration(span(Duration::from_secs(9)))?;
            a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
            self.disc.StartAnimation(h!("RotationAngleInDegrees"), &a)?;
        } else {
            self.disc.StopAnimation(h!("RotationAngleInDegrees"))?;
        }
        self.spinning.set(on);
        Ok(())
    }
}

impl Drop for Vinyl {
    fn drop(&mut self) {
        if self.spinning.get() {
            let _ = self.disc.StopAnimation(h!("RotationAngleInDegrees"));
        }
    }
}

/// One line of text that gives way to the next: the old one rises and fades while the new one comes up into its place.
pub struct Verse {
    pub visual: ContainerVisual,
    line: Option<Layer>,
    /// The one on its way out, kept until the next takes its turn.
    gone: Option<Layer>,
}
impl Verse {
    pub fn new(gfx: &Gfx, r: Rect) -> Result<Verse> {
        let c = &gfx.compositor;
        let visual = c.CreateContainerVisual()?;
        visual.SetSize(v2(r.w, r.h))?;
        visual.SetOffset(v3(r.x, r.y))?;
        visual.SetClip(&c.CreateInsetClip()?)?;
        Ok(Verse { visual, line: None, gone: None })
    }
    /// `on` and `time` are the way it moves and fades; without a spring the text is simply replaced. `rtl`: as `Painter::mirror`.
    #[allow(clippy::too_many_arguments)]
    pub fn show(&mut self, gfx: &Rc<Gfx>, scale: f32, text: &str, style: TextStyle, rtl: bool, on: Option<Spring>, time: Duration) -> Result<()> {
        let size = self.visual.Size()?;
        let kids = self.visual.Children()?;
        let new = gfx.layer()?;
        new.paint(size.X / scale, size.Y / scale, scale, |p| {
            p.mirror(rtl);
            p.text(text, p.area(), style)
        })?;
        if let Some(old) = self.gone.take() {
            kids.Remove(&old.visual)?;
        }
        let far = (size.Y * 0.7).round();
        let moves = on.filter(|_| self.line.is_some());
        if let Some(old) = self.line.take() {
            if moves.is_some() {
                go(&old.visual, h!("Offset.Y"), None, -far, moves, Duration::ZERO)?;
                fade(&old.visual, None, 0.0, time, Duration::ZERO)?;
                self.gone = Some(old);
            } else {
                kids.Remove(&old.visual)?;
            }
        }
        kids.InsertAtTop(&new.visual)?;
        if moves.is_some() {
            go(&new.visual, h!("Offset.Y"), Some(far), 0.0, moves, Duration::ZERO)?;
            fade(&new.visual, Some(0.0), 1.0, time, Duration::ZERO)?;
        }
        self.line = Some(new);
        Ok(())
    }
}

/// A true two-half split-flap digital clock card.
/// On change, the old top half folds down to the center hinge (0–110 ms), then the new bottom half unfolds (110–250 ms).
pub struct Flip {
    pub visual: ContainerVisual,
    back_top: Option<Layer>,
    back_bottom: Option<Layer>,
    front_top: Option<Layer>,
    front_bottom: Option<Layer>,
    current: Option<String>,
    hinge: SpriteVisual,
}
impl Flip {
    pub fn new(gfx: &Gfx, r: Rect, dark: bool) -> Result<Flip> {
        let c = &gfx.compositor;
        let visual = c.CreateContainerVisual()?;
        visual.SetSize(v2(r.w, r.h))?;
        visual.SetOffset(v3(r.x, r.y))?;
        visual.SetClip(&c.CreateInsetClip()?)?;

        let hinge = c.CreateSpriteVisual()?;
        let col = if dark { Color::BLACK.alpha(0.45) } else { Color::BLACK.alpha(0.18) };
        hinge.SetBrush(&c.CreateColorBrushWithColor(ui_color(col))?)?;
        hinge.SetSize(v2((r.w - 4.0).max(1.0), 0.6))?;
        hinge.SetOffset(v3(2.0, (r.h / 2.0).round() - 0.3))?;
        visual.Children()?.InsertAtTop(&hinge)?;

        Ok(Flip {
            visual,
            back_top: None,
            back_bottom: None,
            front_top: None,
            front_bottom: None,
            current: None,
            hinge,
        })
    }
    fn paint_half(gfx: &Rc<Gfx>, size: Vector2, scale_k: f32, text: &str, style: TextStyle, rtl: bool, top: bool) -> Result<Layer> {
        let layer = gfx.layer()?;
        layer.paint(size.X / scale_k, size.Y / scale_k, scale_k, |p| {
            p.mirror(rtl);
            // Lift digits slightly to compensate for font descender padding so they sit dead-center on the card seam.
            let a = p.area();
            p.text(text, Rect { y: a.y - 0.8, ..a }, style)
        })?;
        let mid = (size.Y / 2.0).round();
        let clip = gfx.compositor.CreateInsetClip()?;
        if top {
            clip.SetBottomInset(size.Y - mid)?;
        } else {
            clip.SetTopInset(mid)?;
        }
        layer.visual.SetClip(&clip)?;
        layer.visual.SetCenterPoint(v3(size.X / 2.0, mid))?;
        Ok(layer)
    }
    fn clear_layers(&mut self) -> Result<()> {
        let kids = self.visual.Children()?;
        for slot in [&mut self.back_top, &mut self.back_bottom, &mut self.front_top, &mut self.front_bottom] {
            if let Some(l) = slot.take() {
                kids.Remove(&l.visual)?;
            }
        }
        Ok(())
    }
    pub fn show(&mut self, gfx: &Rc<Gfx>, scale_k: f32, text: &str, style: TextStyle, rtl: bool, reduced: bool) -> Result<()> {
        let size = self.visual.Size()?;
        let kids = self.visual.Children()?;
        let prev = self.current.replace(text.to_string());
        self.clear_layers()?;

        let animate = !reduced && prev.is_some();
        let new_top = Self::paint_half(gfx, size, scale_k, text, style, rtl, true)?;
        let new_bot = Self::paint_half(gfx, size, scale_k, text, style, rtl, false)?;

        if !animate {
            kids.InsertBelow(&new_top.visual, &self.hinge)?;
            kids.InsertBelow(&new_bot.visual, &self.hinge)?;
            self.back_top = Some(new_top);
            self.back_bottom = Some(new_bot);
            return Ok(());
        }

        let old_text = prev.unwrap_or_default();
        let old_top = Self::paint_half(gfx, size, scale_k, &old_text, style, rtl, true)?;
        let old_bot = Self::paint_half(gfx, size, scale_k, &old_text, style, rtl, false)?;

        // Back layers sit stationary behind the hinge: new top half + old bottom half.
        kids.InsertBelow(&new_top.visual, &self.hinge)?;
        kids.InsertBelow(&old_bot.visual, &self.hinge)?;
        // Front layers fold cleanly over the center hinge without overlapping.
        kids.InsertBelow(&old_top.visual, &self.hinge)?;
        kids.InsertBelow(&new_bot.visual, &self.hinge)?;

        let c = &gfx.compositor;
        let ease_in = c.CreateCubicBezierEasingFunction(Vector2 { X: 0.42, Y: 0.0 }, Vector2 { X: 1.0, Y: 1.0 })?;
        let ease_out = c.CreateCubicBezierEasingFunction(Vector2 { X: 0.16, Y: 1.0 }, Vector2 { X: 0.30, Y: 1.0 })?;

        // Phase 1 (0 -> 110ms): old top half folds down flat onto the hinge.
        let fold = c.CreateScalarKeyFrameAnimation()?;
        fold.InsertKeyFrame(0.0, 1.0)?;
        fold.InsertKeyFrameWithEasingFunction(1.0, 0.0, &ease_in)?;
        fold.SetDuration(span(Duration::from_millis(110)))?;
        old_top.visual.StartAnimation(h!("Scale.Y"), &fold)?;
        fade(&old_top.visual, Some(1.0), 0.35, Duration::from_millis(110), Duration::ZERO)?;

        // Phase 2 (110 -> 250ms): new bottom half unfolds down from the hinge.
        new_bot.visual.SetScale(v3(1.0, 0.0))?;
        let unfold = c.CreateScalarKeyFrameAnimation()?;
        unfold.InsertKeyFrame(0.0, 0.0)?;
        unfold.InsertKeyFrameWithEasingFunction(1.0, 1.0, &ease_out)?;
        unfold.SetDelayTime(span(Duration::from_millis(110)))?;
        unfold.SetDuration(span(Duration::from_millis(140)))?;
        new_bot.visual.StartAnimation(h!("Scale.Y"), &unfold)?;

        // Hide old bottom half once the new bottom flap completely covers it.
        fade(&old_bot.visual, Some(1.0), 0.0, Duration::from_millis(20), Duration::from_millis(230))?;

        self.back_top = Some(new_top);
        self.back_bottom = Some(old_bot);
        self.front_top = Some(old_top);
        self.front_bottom = Some(new_bot);
        Ok(())
    }
}

/// Let a strip of scrolled content fade out at the edges of its view instead of being cut off.
/// `scroller` moves the strips, `y` is the strip's place on it, `view` and `total` are heights.
pub fn soft_edges(gfx: &Gfx, strip: &Layer, scroller: &Visual, y: f32, view: f32, total: f32, soft: f32) -> Result<()> {
    let c = &gfx.compositor;
    let g = c.CreateLinearGradientBrush()?;
    g.SetMappingMode(CompositionMappingMode::Absolute)?;
    g.SetStartPoint(v2(0.0, 0.0))?;
    g.SetEndPoint(v2(0.0, view))?;
    let expr = |e: String| -> Result<ExpressionAnimation> {
        let e = c.CreateExpressionAnimationWithExpression(&HSTRING::from(e))?;
        e.SetReferenceParameter(h!("s"), scroller)?;
        Ok(e)
    };
    // Nothing fades at an end that has been reached.
    let top = format!("Clamp(-s.Offset.Y, 0, {soft}) / {view}");
    let bottom = format!("1 - Clamp({total} - {view} + s.Offset.Y, 0, {soft}) / {view}");
    for (a, at) in [(0.0, None), (1.0, Some(top)), (1.0, Some(bottom)), (0.0, None)] {
        let last = g.ColorStops()?.Size()? == 3;
        let s = c.CreateColorGradientStopWithOffsetAndColor(last as u8 as f32, ui_color(Color::WHITE.alpha(a)))?;
        if let Some(e) = at {
            s.StartAnimation(h!("Offset"), &expr(e)?)?;
        }
        g.ColorStops()?.Append(&s)?;
    }
    g.StartAnimation(h!("Offset"), &expr(format!("Vector2(0, -s.Offset.Y - {y})"))?)?;
    let b = c.CreateMaskBrush()?;
    b.SetSource(strip.brush())?;
    b.SetMask(&g)?;
    strip.visual.SetBrush(&b)
}

/// The blinking line in a text field.
pub struct Caret {
    pub visual: SpriteVisual,
}
impl Caret {
    pub fn new(gfx: &Gfx, col: Color) -> Result<Caret> {
        let visual = gfx.compositor.CreateSpriteVisual()?;
        visual.SetBrush(&gfx.compositor.CreateColorBrushWithColor(ui_color(col))?)?;
        Ok(Caret { visual })
    }
    /// Every move starts the blink over, so it is always visible while typing.
    pub fn place(&self, r: Rect) -> Result<()> {
        self.visual.SetOffset(v3(r.x.round(), r.y.round()))?;
        self.visual.SetSize(v2(r.w.max(1.0).round(), r.h.round()))?;
        let c = self.visual.Compositor()?;
        let a = c.CreateScalarKeyFrameAnimation()?;
        let step = c.CreateStepEasingFunctionWithStepCount(1)?;
        a.InsertKeyFrame(0.0, 1.0)?;
        a.InsertKeyFrameWithEasingFunction(0.5, 0.0, &step)?;
        a.InsertKeyFrameWithEasingFunction(1.0, 1.0, &step)?;
        a.SetDuration(span(Duration::from_millis(1060)))?;
        a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        self.visual.StartAnimation(h!("Opacity"), &a)
    }
}

/// How far the pointer reaches: icons near it grow. One per bar.
pub struct Lens {
    pub props: CompositionPropertySet,
}
impl Lens {
    pub fn new(gfx: &Gfx) -> Result<Lens> {
        let props = gfx.compositor.CreatePropertySet()?;
        props.InsertScalar(h!("x"), 0.0)?;
        props.InsertScalar(h!("k"), 0.0)?;
        Ok(Lens { props })
    }
    /// Let a visual centred at `x` (in the lens' coordinates) grow up to `max` times. `down`: the icons stand below each
    /// other, and `x` is a height.
    pub fn attach(&self, v: &Visual, reach: f32, max: f32, down: bool) -> Result<()> {
        let c = v.Compositor()?;
        let d = if down { 'Y' } else { 'X' };
        let near = format!("Max(0, 1 - Abs(this.Target.Offset.{d} + this.Target.Size.{d} / 2 - l.x) / r)");
        let e = c.CreateExpressionAnimationWithExpression(&HSTRING::from(format!("Vector3(1 + l.k * m * {near} * {near} * (3 - 2 * {near}), 1 + l.k * m * {near} * {near} * (3 - 2 * {near}), 1)")))?;
        e.SetReferenceParameter(h!("l"), &self.props)?;
        e.SetScalarParameter(h!("r"), reach)?;
        e.SetScalarParameter(h!("m"), max - 1.0)?;
        v.StartAnimation(h!("Scale"), &e)
    }
    pub fn follow(&self, x: f32) -> Result<()> {
        self.props.InsertScalar(h!("x"), x)
    }
    /// 1 while the pointer is over the bar, 0 otherwise.
    pub fn strength(&self, k: f32, time: Duration) -> Result<()> {
        let c = self.props.Compositor()?;
        let ease = c.CreateCubicBezierEasingFunction(Vector2 { X: 0.22, Y: 1.0 }, Vector2 { X: 0.36, Y: 1.0 })?;
        let a = c.CreateScalarKeyFrameAnimation()?;
        a.InsertKeyFrameWithEasingFunction(1.0, k, &ease)?;
        a.SetDuration(span(time.max(Duration::from_millis(1))))?;
        self.props.StartAnimation(h!("k"), &a)
    }
}
