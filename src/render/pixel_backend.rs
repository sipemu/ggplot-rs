//! A self-contained RGBA raster [`DrawBackend`] (feature `canvas`).
//!
//! Unlike the plotters bitmap backend it compiles to wasm and is tuned for
//! large-N: it rasterises points/lines/polygons/text into an RGBA byte buffer in
//! pure Rust (text via `ab_glyph` + the bundled font), so there's no per-mark
//! DOM node and no wasm↔JS call per draw. Hand `into_rgba()` to a `<canvas>`
//! (`putImageData`) in the browser, or `into_png()` a file natively.

// The low-level rasterisers take (buf, w, h, coords…, colour, alpha) — plenty of
// scalar arguments by nature.
#![allow(clippy::too_many_arguments)]

use ab_glyph::{point, Font, FontRef, PxScale, ScaleFont};

use super::backend::{
    DrawBackend, FillPattern, FontFace, LineStyle, PointStyle, RectStyle, TextAnchor, TextStyle,
};
use super::{Rect, RenderError};
use std::borrow::Cow;

const FONT: &[u8] = include_bytes!("../../assets/fonts/DejaVuSans.ttf");

/// An in-memory RGBA canvas (row-major, 4 bytes/pixel, opaque white ground).
pub struct PixelBackend {
    width: usize,
    height: usize,
    buf: Vec<u8>,
    plot_area: Rect,
    total_area: Rect,
    font: FontRef<'static>,
    /// #273: panel-corner boxes claimed so far this render pass — see
    /// [`DrawBackend::corner_claims`]/[`DrawBackend::claim_corner_box`].
    corner_claims: Vec<Rect>,
    /// #527: pixels per layout unit. The renderer lays out and draws in
    /// layout units (`total_area`, `plot_area`, every coordinate and size);
    /// the canvas has `k` times as many pixels each way, so text and lines
    /// keep their size relative to the chart at any resolution.
    k: f64,
}

/// A point, a list of points or a style in canvas pixels: `k` × layout units
/// (borrowed unchanged when `k` is 1).
fn sc_pt(k: f64, (x, y): (f64, f64)) -> (f64, f64) {
    (x * k, y * k)
}
fn sc_pts(k: f64, pts: &[(f64, f64)]) -> Cow<'_, [(f64, f64)]> {
    if k == 1.0 {
        Cow::Borrowed(pts)
    } else {
        Cow::Owned(pts.iter().map(|&p| sc_pt(k, p)).collect())
    }
}
fn sc_rings(k: f64, rings: &[Vec<(f64, f64)>]) -> Cow<'_, [Vec<(f64, f64)>]> {
    if k == 1.0 {
        Cow::Borrowed(rings)
    } else {
        Cow::Owned(rings.iter().map(|r| sc_pts(k, r).into_owned()).collect())
    }
}
fn sc_line(k: f64, s: &LineStyle) -> Cow<'_, LineStyle> {
    if k == 1.0 {
        return Cow::Borrowed(s);
    }
    Cow::Owned(LineStyle {
        width: s.width * k,
        ..s.clone()
    })
}
fn sc_rect(k: f64, s: &RectStyle) -> Cow<'_, RectStyle> {
    if k == 1.0 {
        return Cow::Borrowed(s);
    }
    Cow::Owned(RectStyle {
        stroke_width: s.stroke_width * k,
        corner_radius: s.corner_radius * k,
        ..s.clone()
    })
}
fn sc_text(k: f64, s: &TextStyle) -> Cow<'_, TextStyle> {
    if k == 1.0 {
        return Cow::Borrowed(s);
    }
    Cow::Owned(TextStyle {
        size: s.size * k,
        bg_r: s.bg_r * k,
        ..s.clone()
    })
}
fn sc_pattern(k: f64, p: &FillPattern) -> FillPattern {
    match p {
        FillPattern::Stripe {
            fg,
            bg,
            size_px,
            angle_deg,
        } => FillPattern::Stripe {
            fg: *fg,
            bg: *bg,
            size_px: size_px * k,
            angle_deg: *angle_deg,
        },
    }
}
fn sc_area(k: f64, r: &Rect) -> Rect {
    Rect {
        x: r.x * k,
        y: r.y * k,
        width: r.width * k,
        height: r.height * k,
    }
}

impl PixelBackend {
    pub fn new(width: u32, height: u32, plot_area: Rect) -> Self {
        let (w, h) = (width as usize, height as usize);
        PixelBackend {
            width: w,
            height: h,
            buf: vec![255; w * h * 4], // white, opaque
            plot_area,
            total_area: Rect {
                x: 0.0,
                y: 0.0,
                width: width as f64,
                height: height as f64,
            },
            font: FontRef::try_from_slice(FONT).expect("bundled font parses"),
            corner_claims: Vec::new(),
            k: 1.0,
        }
    }

    /// #527: a canvas for a `width` × `height` layout (in layout units, e.g.
    /// points) drawn `k` pixels per unit — `k` = dpi / 72 for a layout in
    /// points. `plot_area` is in layout units too, as the renderer sees it.
    pub fn with_scale(width: f64, height: f64, plot_area: Rect, k: f64) -> Self {
        let k = if k.is_finite() && k > 0.0 { k } else { 1.0 };
        let (pw, ph) = ((width * k).round().max(1.0), (height * k).round().max(1.0));
        let mut b = PixelBackend::new(pw as u32, ph as u32, plot_area);
        b.total_area = Rect {
            x: 0.0,
            y: 0.0,
            width,
            height,
        };
        b.k = k;
        b
    }

    pub fn dimensions(&self) -> (u32, u32) {
        (self.width as u32, self.height as u32)
    }

    /// The raw RGBA buffer (`width*height*4` bytes) for `ctx.putImageData`.
    pub fn into_rgba(self) -> Vec<u8> {
        self.buf
    }

    /// Encode the canvas to PNG bytes.
    pub fn into_png(self) -> Result<Vec<u8>, RenderError> {
        let img = image::RgbaImage::from_raw(self.width as u32, self.height as u32, self.buf)
            .ok_or_else(|| RenderError::BackendError("buffer size mismatch".into()))?;
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageOutputFormat::Png)
            .map_err(|e| RenderError::BackendError(format!("{e:?}")))?;
        Ok(out.into_inner())
    }
}

/// Alpha-blend one pixel (source-over onto the opaque ground).
fn blend(buf: &mut [u8], w: usize, h: usize, x: i32, y: i32, (r, g, b): (u8, u8, u8), a: f64) {
    if x < 0 || y < 0 || x as usize >= w || y as usize >= h {
        return;
    }
    let a = a.clamp(0.0, 1.0);
    if a <= 0.0 {
        return;
    }
    let i = (y as usize * w + x as usize) * 4;
    let inv = 1.0 - a;
    buf[i] = (r as f64 * a + buf[i] as f64 * inv).round() as u8;
    buf[i + 1] = (g as f64 * a + buf[i + 1] as f64 * inv).round() as u8;
    buf[i + 2] = (b as f64 * a + buf[i + 2] as f64 * inv).round() as u8;
    buf[i + 3] = 255;
}

/// An anti-aliased filled disc — the hot path for scatter points.
fn fill_circle(
    buf: &mut [u8],
    w: usize,
    h: usize,
    cx: f64,
    cy: f64,
    r: f64,
    c: (u8, u8, u8),
    a: f64,
) {
    let r = r.max(0.5);
    let (x0, x1) = ((cx - r - 1.0).floor() as i32, (cx + r + 1.0).ceil() as i32);
    let (y0, y1) = ((cy - r - 1.0).floor() as i32, (cy + r + 1.0).ceil() as i32);
    for y in y0..=y1 {
        for x in x0..=x1 {
            let d = ((x as f64 + 0.5 - cx).powi(2) + (y as f64 + 0.5 - cy).powi(2)).sqrt();
            let cov = (r - d + 0.5).clamp(0.0, 1.0); // 1px AA edge
            if cov > 0.0 {
                blend(buf, w, h, x, y, c, cov * a);
            }
        }
    }
}

/// A thick segment, drawn by stamping small discs along it.
#[allow(clippy::too_many_arguments)]
fn segment(
    buf: &mut [u8],
    w: usize,
    h: usize,
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    c: (u8, u8, u8),
    width: f64,
    a: f64,
) {
    let r = (width / 2.0).max(0.5);
    let (dx, dy) = (x1 - x0, y1 - y0);
    let len = (dx * dx + dy * dy).sqrt().max(1.0);
    let steps = len.ceil() as i32;
    for s in 0..=steps {
        let t = s as f64 / steps as f64;
        fill_circle(buf, w, h, x0 + dx * t, y0 + dy * t, r, c, a);
    }
}

/// Even-odd scanline polygon fill, one ring.
fn fill_polygon(buf: &mut [u8], w: usize, h: usize, pts: &[(f64, f64)], c: (u8, u8, u8), a: f64) {
    fill_polygon_rings(buf, w, h, &[pts], c, a);
}

/// Even-odd scanline fill across every ring at once (`geom_sf`'s polygon
/// holes, #178): every ring's edges are collected before sorting each
/// scanline's crossings, so a hole ring's pair of crossings on a given row
/// cancels the exterior's fill between them — the standard even-odd
/// definition generalises directly from one ring to several.
fn fill_polygon_rings(
    buf: &mut [u8],
    w: usize,
    h: usize,
    rings: &[&[(f64, f64)]],
    c: (u8, u8, u8),
    a: f64,
) {
    fill_polygon_rings_with(buf, w, h, rings, a, |_, _| c);
}

/// [`fill_polygon_rings`], but filled per pixel through `color_at(x, y)`
/// instead of one flat colour — a scale's `na_pattern` (#206: "raster
/// stripes"), via [`FillPattern::color_at`].
fn fill_polygon_rings_pattern(
    buf: &mut [u8],
    w: usize,
    h: usize,
    rings: &[&[(f64, f64)]],
    pattern: &FillPattern,
    a: f64,
) {
    fill_polygon_rings_with(buf, w, h, rings, a, |x, y| pattern.color_at(x, y));
}

/// The even-odd scanline fill both [`fill_polygon_rings`] and
/// [`fill_polygon_rings_pattern`] run, parameterised over how a pixel's
/// colour is chosen.
fn fill_polygon_rings_with(
    buf: &mut [u8],
    w: usize,
    h: usize,
    rings: &[&[(f64, f64)]],
    a: f64,
    color_at: impl Fn(f64, f64) -> (u8, u8, u8),
) {
    let (mut y0, mut y1) = (f64::INFINITY, f64::NEG_INFINITY);
    for ring in rings {
        if ring.len() < 3 {
            continue;
        }
        for p in ring.iter() {
            y0 = y0.min(p.1);
            y1 = y1.max(p.1);
        }
    }
    if !(y0.is_finite() && y1.is_finite()) {
        return;
    }
    let (y0, y1) = (y0.floor() as i32, y1.ceil() as i32);
    for y in y0..=y1 {
        let yc = y as f64 + 0.5;
        let mut xs: Vec<f64> = Vec::new();
        for ring in rings {
            let n = ring.len();
            if n < 3 {
                continue;
            }
            for i in 0..n {
                let (ax, ay) = ring[i];
                let (bx, by) = ring[(i + 1) % n];
                if (ay <= yc && by > yc) || (by <= yc && ay > yc) {
                    xs.push(ax + (yc - ay) / (by - ay) * (bx - ax));
                }
            }
        }
        xs.sort_by(|p, q| p.total_cmp(q));
        for span in xs.chunks(2) {
            if let [xa, xb] = span {
                for x in xa.round() as i32..=xb.round() as i32 {
                    blend(buf, w, h, x, y, color_at(x as f64, yc), a);
                }
            }
        }
    }
}

impl DrawBackend for PixelBackend {
    /// #325: nearest-neighbour blit, blended at `alpha` × the image's own.
    fn draw_image(
        &mut self,
        bytes: &[u8],
        rect: &Rect,
        clip: &Rect,
        alpha: f64,
    ) -> Result<(), RenderError> {
        let (rect, clip) = (&sc_area(self.k, rect), &sc_area(self.k, clip));
        let Some(((x0, y0), img)) = crate::render::raster::decode_visible(
            bytes,
            rect,
            clip,
            self.width as u32,
            self.height as u32,
        ) else {
            return Ok(());
        };
        for (dx, dy, p) in img.enumerate_pixels() {
            let [r, g, b, a] = p.0;
            blend(
                &mut self.buf,
                self.width,
                self.height,
                x0 + dx as i32,
                y0 + dy as i32,
                (r, g, b),
                alpha * a as f64 / 255.0,
            );
        }
        Ok(())
    }

    fn plot_area(&self) -> Rect {
        self.plot_area.clone()
    }
    fn total_area(&self) -> Rect {
        self.total_area.clone()
    }

    fn corner_claims(&self) -> Vec<Rect> {
        self.corner_claims.clone()
    }
    fn claim_corner_box(&mut self, rect: Rect) {
        self.corner_claims.push(rect);
    }
    fn clear_corner_claims(&mut self) {
        self.corner_claims.clear();
    }

    fn draw_shape(
        &mut self,
        (x, y): (f64, f64),
        r: f64,
        style: &PointStyle,
    ) -> Result<(), RenderError> {
        use super::backend::PointShape::*;
        let rect = RectStyle {
            fill: style.filled.then_some(style.color),
            stroke: (!style.filled).then_some(style.color),
            alpha: style.alpha,
            ..Default::default()
        };
        match style.shape {
            Circle => self.draw_circle((x, y), r, style),
            Blank => Ok(()),
            Square => self.draw_rect((x - r, y - r), (x + r, y + r), &rect),
            Triangle => self.draw_polygon(&[(x, y - r), (x + r, y + r), (x - r, y + r)], &rect),
            Diamond => self.draw_polygon(&[(x, y - r), (x + r, y), (x, y + r), (x - r, y)], &rect),
            Plus | Cross | SquareCross | Asterisk => {
                super::backend::draw_point_strokes(self, (x, y), r, style)
            }
        }
    }

    fn draw_circle(
        &mut self,
        (cx, cy): (f64, f64),
        radius: f64,
        style: &PointStyle,
    ) -> Result<(), RenderError> {
        let (cx, cy, radius) = (cx * self.k, cy * self.k, radius * self.k);
        fill_circle(
            &mut self.buf,
            self.width,
            self.height,
            cx,
            cy,
            radius,
            style.color,
            style.alpha,
        );
        Ok(())
    }

    fn draw_line(&mut self, pts: &[(f64, f64)], style: &LineStyle) -> Result<(), RenderError> {
        let (pts, style) = (sc_pts(self.k, pts), sc_line(self.k, style));
        for w in pts.windows(2) {
            segment(
                &mut self.buf,
                self.width,
                self.height,
                w[0].0,
                w[0].1,
                w[1].0,
                w[1].1,
                style.color,
                style.width,
                style.alpha,
            );
        }
        Ok(())
    }

    fn draw_rect(
        &mut self,
        (x0, y0): (f64, f64),
        (x1, y1): (f64, f64),
        style: &RectStyle,
    ) -> Result<(), RenderError> {
        let ((x0, y0), (x1, y1)) = (sc_pt(self.k, (x0, y0)), sc_pt(self.k, (x1, y1)));
        let style = sc_rect(self.k, style);
        let style: &RectStyle = &style;
        // No native rounded-rect primitive here: approximate as a polygon
        // (a plain rectangle when corner_radius is 0, same as before).
        let r = if style.corner_radius > 0.0 {
            super::backend::rounded_rect_points(x0, y0, x1, y1, style.corner_radius)
        } else {
            vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
        };
        if let Some(fill) = style.fill {
            fill_polygon(
                &mut self.buf,
                self.width,
                self.height,
                &r,
                fill,
                style.alpha,
            );
        }
        if let Some(stroke) = style.stroke {
            let n = r.len();
            for i in 0..n {
                let (a, b) = (r[i], r[(i + 1) % n]);
                segment(
                    &mut self.buf,
                    self.width,
                    self.height,
                    a.0,
                    a.1,
                    b.0,
                    b.1,
                    stroke,
                    style.stroke_width,
                    style.alpha,
                );
            }
        }
        Ok(())
    }

    fn draw_polygon(&mut self, pts: &[(f64, f64)], style: &RectStyle) -> Result<(), RenderError> {
        let pts = sc_pts(self.k, pts);
        let pts: &[(f64, f64)] = &pts;
        let style = sc_rect(self.k, style);
        let style: &RectStyle = &style;
        if let Some(fill) = style.fill {
            fill_polygon(
                &mut self.buf,
                self.width,
                self.height,
                pts,
                fill,
                style.alpha,
            );
        }
        if let Some(stroke) = style.stroke {
            for w in pts.windows(2) {
                segment(
                    &mut self.buf,
                    self.width,
                    self.height,
                    w[0].0,
                    w[0].1,
                    w[1].0,
                    w[1].1,
                    stroke,
                    style.stroke_width,
                    style.alpha,
                );
            }
            if let (Some(first), Some(last)) = (pts.first(), pts.last()) {
                segment(
                    &mut self.buf,
                    self.width,
                    self.height,
                    last.0,
                    last.1,
                    first.0,
                    first.1,
                    stroke,
                    style.stroke_width,
                    style.alpha,
                );
            }
        }
        Ok(())
    }

    fn draw_polygon_rings(
        &mut self,
        rings: &[Vec<(f64, f64)>],
        style: &RectStyle,
    ) -> Result<(), RenderError> {
        let rings = sc_rings(self.k, rings);
        let rings: &[Vec<(f64, f64)>] = &rings;
        let style = sc_rect(self.k, style);
        let style: &RectStyle = &style;
        if let Some(fill) = style.fill {
            let ring_refs: Vec<&[(f64, f64)]> = rings.iter().map(Vec::as_slice).collect();
            fill_polygon_rings(
                &mut self.buf,
                self.width,
                self.height,
                &ring_refs,
                fill,
                style.alpha,
            );
        }
        if let Some(stroke) = style.stroke {
            for ring in rings {
                if ring.len() < 2 {
                    continue;
                }
                for w in ring.windows(2) {
                    segment(
                        &mut self.buf,
                        self.width,
                        self.height,
                        w[0].0,
                        w[0].1,
                        w[1].0,
                        w[1].1,
                        stroke,
                        style.stroke_width,
                        style.alpha,
                    );
                }
                if let (Some(first), Some(last)) = (ring.first(), ring.last()) {
                    segment(
                        &mut self.buf,
                        self.width,
                        self.height,
                        last.0,
                        last.1,
                        first.0,
                        first.1,
                        stroke,
                        style.stroke_width,
                        style.alpha,
                    );
                }
            }
        }
        Ok(())
    }

    /// #206: like [`draw_rect`](Self::draw_rect), but rasterises
    /// `pattern`'s actual stripes per pixel ("raster stripes") instead of
    /// a flat `style.fill`.
    fn draw_rect_pattern(
        &mut self,
        (x0, y0): (f64, f64),
        (x1, y1): (f64, f64),
        pattern: &FillPattern,
        style: &RectStyle,
    ) -> Result<(), RenderError> {
        let ((x0, y0), (x1, y1)) = (sc_pt(self.k, (x0, y0)), sc_pt(self.k, (x1, y1)));
        let style = sc_rect(self.k, style);
        let style: &RectStyle = &style;
        let pattern = &sc_pattern(self.k, pattern);
        let r = if style.corner_radius > 0.0 {
            super::backend::rounded_rect_points(x0, y0, x1, y1, style.corner_radius)
        } else {
            vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
        };
        fill_polygon_rings_pattern(
            &mut self.buf,
            self.width,
            self.height,
            &[&r],
            pattern,
            style.alpha,
        );
        if let Some(stroke) = style.stroke {
            let n = r.len();
            for i in 0..n {
                let (a, b) = (r[i], r[(i + 1) % n]);
                segment(
                    &mut self.buf,
                    self.width,
                    self.height,
                    a.0,
                    a.1,
                    b.0,
                    b.1,
                    stroke,
                    style.stroke_width,
                    style.alpha,
                );
            }
        }
        Ok(())
    }

    /// #206: like [`draw_polygon`](Self::draw_polygon), rasterised
    /// per-pixel — see [`draw_rect_pattern`](Self::draw_rect_pattern).
    fn draw_polygon_pattern(
        &mut self,
        pts: &[(f64, f64)],
        pattern: &FillPattern,
        style: &RectStyle,
    ) -> Result<(), RenderError> {
        let pts = sc_pts(self.k, pts);
        let pts: &[(f64, f64)] = &pts;
        let style = sc_rect(self.k, style);
        let style: &RectStyle = &style;
        let pattern = &sc_pattern(self.k, pattern);
        fill_polygon_rings_pattern(
            &mut self.buf,
            self.width,
            self.height,
            &[pts],
            pattern,
            style.alpha,
        );
        if let Some(stroke) = style.stroke {
            for w in pts.windows(2) {
                segment(
                    &mut self.buf,
                    self.width,
                    self.height,
                    w[0].0,
                    w[0].1,
                    w[1].0,
                    w[1].1,
                    stroke,
                    style.stroke_width,
                    style.alpha,
                );
            }
            if let (Some(first), Some(last)) = (pts.first(), pts.last()) {
                segment(
                    &mut self.buf,
                    self.width,
                    self.height,
                    last.0,
                    last.1,
                    first.0,
                    first.1,
                    stroke,
                    style.stroke_width,
                    style.alpha,
                );
            }
        }
        Ok(())
    }

    /// #206: like [`draw_polygon_rings`](Self::draw_polygon_rings) —
    /// holes still cut out under the same even-odd rule — rasterised
    /// per-pixel instead of flat-filled; see
    /// [`draw_rect_pattern`](Self::draw_rect_pattern).
    fn draw_polygon_rings_pattern(
        &mut self,
        rings: &[Vec<(f64, f64)>],
        pattern: &FillPattern,
        style: &RectStyle,
    ) -> Result<(), RenderError> {
        let rings = sc_rings(self.k, rings);
        let rings: &[Vec<(f64, f64)>] = &rings;
        let style = sc_rect(self.k, style);
        let style: &RectStyle = &style;
        let pattern = &sc_pattern(self.k, pattern);
        let ring_refs: Vec<&[(f64, f64)]> = rings.iter().map(Vec::as_slice).collect();
        fill_polygon_rings_pattern(
            &mut self.buf,
            self.width,
            self.height,
            &ring_refs,
            pattern,
            style.alpha,
        );
        if let Some(stroke) = style.stroke {
            for ring in rings {
                if ring.len() < 2 {
                    continue;
                }
                for w in ring.windows(2) {
                    segment(
                        &mut self.buf,
                        self.width,
                        self.height,
                        w[0].0,
                        w[0].1,
                        w[1].0,
                        w[1].1,
                        stroke,
                        style.stroke_width,
                        style.alpha,
                    );
                }
                if let (Some(first), Some(last)) = (ring.first(), ring.last()) {
                    segment(
                        &mut self.buf,
                        self.width,
                        self.height,
                        last.0,
                        last.1,
                        first.0,
                        first.1,
                        stroke,
                        style.stroke_width,
                        style.alpha,
                    );
                }
            }
        }
        Ok(())
    }

    fn draw_text(
        &mut self,
        text: &str,
        (x, y): (f64, f64),
        style: &TextStyle,
    ) -> Result<(), RenderError> {
        let (x, y) = sc_pt(self.k, (x, y));
        let style = sc_text(self.k, style);
        let style: &TextStyle = &style;
        let scale = PxScale::from(style.size as f32);
        let font = &self.font;
        let scaled = font.as_scaled(scale);
        let width: f32 = text
            .chars()
            .map(|c| scaled.h_advance(font.glyph_id(c)))
            .sum();
        let start_x = match style.anchor {
            TextAnchor::Start => x,
            TextAnchor::Middle => x - width as f64 / 2.0,
            TextAnchor::End => x - width as f64,
        };
        // Approximate the SVG "middle" baseline; bold faked by a bump in coverage.
        let baseline = (y + style.size * 0.35) as f32;
        let bold = style.face == FontFace::Bold;
        let (bw, bh) = (self.width, self.height);
        // Rotated about the anchor, as SVG's `rotate(angle x y)`.
        let rot = (style.angle.rem_euclid(360.0) != 0.0)
            .then(|| (x as f32, y as f32, style.angle.to_radians() as f32));

        // #229: a text halo — no native stroke-text in this backend, so
        // approximate the SVG `stroke`/`paint-order="stroke"` outline by
        // drawing the same glyphs in `bg_colour` at 8 offsets around the
        // radius before the normal pass, which then paints over the
        // middle. `bg_colour: None` (the default) skips this entirely, so
        // existing output is unchanged.
        if let Some(bg) = style.bg_colour {
            let r = if style.bg_r.is_finite() {
                style.bg_r
            } else {
                0.0
            } as f32;
            if r > 0.0 {
                for i in 0..8 {
                    let theta = i as f32 * std::f32::consts::FRAC_PI_4;
                    let (dx, dy) = (r * theta.cos(), r * theta.sin());
                    draw_glyph_pass(
                        &mut self.buf,
                        bw,
                        bh,
                        font,
                        scale,
                        start_x as f32 + dx,
                        baseline + dy,
                        bg,
                        bold,
                        text,
                        rot,
                    );
                }
            }
        }

        draw_glyph_pass(
            &mut self.buf,
            bw,
            bh,
            font,
            scale,
            start_x as f32,
            baseline,
            style.color,
            bold,
            text,
            rot,
        );
        Ok(())
    }
}

/// One pass of `text`'s glyphs in `color`, starting at `(start_x,
/// baseline)` — factored out of [`PixelBackend::draw_text`] so #229's halo
/// can run it several times (once per offset, in `bg_colour`) before the
/// normal pass.
#[allow(clippy::too_many_arguments)]
fn draw_glyph_pass(
    buf: &mut [u8],
    bw: usize,
    bh: usize,
    font: &FontRef<'static>,
    scale: PxScale,
    start_x: f32,
    baseline: f32,
    color: (u8, u8, u8),
    bold: bool,
    text: &str,
    rot: Option<(f32, f32, f32)>,
) {
    let scaled = font.as_scaled(scale);
    let alpha = |cov: f32| {
        if bold {
            (cov as f64 * 1.4).min(1.0)
        } else {
            cov as f64
        }
    };
    // Unrotated, each glyph pixel blends straight into the canvas.
    let mut pixels: Vec<(i32, i32, f32)> = Vec::new();
    let mut pen = start_x;
    for ch in text.chars() {
        let gid = font.glyph_id(ch);
        let glyph = gid.with_scale_and_position(scale, point(pen, baseline));
        if let Some(outlined) = font.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            outlined.draw(|gx, gy, cov| {
                let (px, py) = (
                    bounds.min.x as i32 + gx as i32,
                    bounds.min.y as i32 + gy as i32,
                );
                match rot {
                    None => blend(buf, bw, bh, px, py, color, alpha(cov)),
                    Some(_) => pixels.push((px, py, cov)),
                }
            });
        }
        pen += scaled.h_advance(gid);
    }
    let Some((cx, cy, theta)) = rot else {
        return;
    };
    if pixels.is_empty() {
        return;
    }
    // Rotated: the unrotated coverage on a grid, sampled (bilinear) at
    // each destination pixel mapped back through the inverse rotation.
    let (x0, y0) = pixels
        .iter()
        .fold((i32::MAX, i32::MAX), |(a, b), &(x, y, _)| {
            (a.min(x), b.min(y))
        });
    let (x1, y1) = pixels
        .iter()
        .fold((i32::MIN, i32::MIN), |(a, b), &(x, y, _)| {
            (a.max(x), b.max(y))
        });
    let (gw, gh) = ((x1 - x0 + 1) as usize, (y1 - y0 + 1) as usize);
    let mut grid = vec![0f32; gw * gh];
    for &(x, y, c) in &pixels {
        let i = (y - y0) as usize * gw + (x - x0) as usize;
        grid[i] = (grid[i] + c).min(1.0);
    }
    let at = |x: i32, y: i32| -> f32 {
        if x < 0 || y < 0 || x >= gw as i32 || y >= gh as i32 {
            0.0
        } else {
            grid[y as usize * gw + x as usize]
        }
    };
    let (sin, cos) = theta.sin_cos();
    let fwd = |x: f32, y: f32| {
        (
            cx + (x - cx) * cos - (y - cy) * sin,
            cy + (x - cx) * sin + (y - cy) * cos,
        )
    };
    let corners = [
        fwd(x0 as f32, y0 as f32),
        fwd(x1 as f32 + 1.0, y0 as f32),
        fwd(x0 as f32, y1 as f32 + 1.0),
        fwd(x1 as f32 + 1.0, y1 as f32 + 1.0),
    ];
    let lo = |f: fn(&(f32, f32)) -> f32| corners.iter().map(f).fold(f32::MAX, f32::min);
    let hi = |f: fn(&(f32, f32)) -> f32| corners.iter().map(f).fold(f32::MIN, f32::max);
    let (dx0, dx1) = (
        lo(|c| c.0).floor() as i32 - 1,
        hi(|c| c.0).ceil() as i32 + 1,
    );
    let (dy0, dy1) = (
        lo(|c| c.1).floor() as i32 - 1,
        hi(|c| c.1).ceil() as i32 + 1,
    );
    for dy in dy0.max(0)..=dy1.min(bh as i32 - 1) {
        for dx in dx0.max(0)..=dx1.min(bw as i32 - 1) {
            // destination pixel centre → source position, in grid cells
            let (px, py) = (dx as f32 + 0.5 - cx, dy as f32 + 0.5 - cy);
            let sx = cx + px * cos + py * sin - 0.5 - x0 as f32;
            let sy = cy - px * sin + py * cos - 0.5 - y0 as f32;
            let (ix, iy) = (sx.floor() as i32, sy.floor() as i32);
            let (fx, fy) = (sx - ix as f32, sy - iy as f32);
            let cov = at(ix, iy) * (1.0 - fx) * (1.0 - fy)
                + at(ix + 1, iy) * fx * (1.0 - fy)
                + at(ix, iy + 1) * (1.0 - fx) * fy
                + at(ix + 1, iy + 1) * fx * fy;
            if cov > 0.0 {
                blend(buf, bw, bh, dx, dy, color, alpha(cov));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(buf: &[u8], w: usize, x: i32, y: i32) -> (u8, u8, u8) {
        let i = (y as usize * w + x as usize) * 4;
        (buf[i], buf[i + 1], buf[i + 2])
    }

    /// A ring after the other is a hole cut out of the fill under the
    /// even-odd rule (`geom_sf`'s `Polygon`, #178) — a 20×20 square with a
    /// 6×6 hole in the middle leaves the hole's centre at the white ground,
    /// while a point between the hole and the exterior edge is filled.
    /// Rotated text (a y axis title at 270°) draws rotated about its
    /// anchor, as the SVG backend's `rotate(angle x y)` — not flat.
    #[test]
    fn rotated_text_draws_rotated() {
        let extent = |angle: f64| {
            let area = Rect {
                x: 0.0,
                y: 0.0,
                width: 120.0,
                height: 120.0,
            };
            let mut b = PixelBackend::new(120, 120, area);
            b.draw_text(
                "Width",
                (60.0, 60.0),
                &TextStyle {
                    size: 14.0,
                    angle,
                    ..TextStyle::default()
                },
            )
            .unwrap();
            let buf = b.into_rgba();
            let inked: Vec<(i32, i32)> = (0..120)
                .flat_map(|y| (0..120).map(move |x| (x, y)))
                .filter(|&(x, y)| pixel(&buf, 120, x, y) != (255, 255, 255))
                .collect();
            let span = |f: fn(&(i32, i32)) -> i32| {
                inked.iter().map(f).max().unwrap() - inked.iter().map(f).min().unwrap()
            };
            (span(|p| p.0), span(|p| p.1))
        };
        let (flat_w, flat_h) = extent(0.0);
        let (rot_w, rot_h) = extent(270.0);
        assert!(flat_w > 2 * flat_h, "flat text is wide: {flat_w}×{flat_h}");
        assert!(rot_h > 2 * rot_w, "rotated text is tall: {rot_w}×{rot_h}");
        assert!((rot_h - flat_w).abs() <= 2, "same length either way");
    }

    #[test]
    fn fill_polygon_rings_cuts_out_a_hole() {
        let (w, h) = (20usize, 20usize);
        let mut buf = vec![255u8; w * h * 4];
        let exterior: Vec<(f64, f64)> = vec![(1.0, 1.0), (19.0, 1.0), (19.0, 19.0), (1.0, 19.0)];
        let hole: Vec<(f64, f64)> = vec![(7.0, 7.0), (13.0, 7.0), (13.0, 13.0), (7.0, 13.0)];
        fill_polygon_rings(&mut buf, w, h, &[&exterior, &hole], (200, 50, 50), 1.0);
        assert_eq!(pixel(&buf, w, 10, 10), (255, 255, 255), "hole stays blank");
        assert_eq!(
            pixel(&buf, w, 3, 3),
            (200, 50, 50),
            "ring between is filled"
        );
        // Without the hole ring, the same point would be filled — proving
        // it's the second ring that cuts it, not some other effect.
        let mut filled = vec![255u8; w * h * 4];
        fill_polygon_rings(&mut filled, w, h, &[&exterior], (200, 50, 50), 1.0);
        assert_eq!(pixel(&filled, w, 10, 10), (200, 50, 50));
    }

    /// Two disjoint rings (a multipolygon's two parts, drawn in one call)
    /// each fill independently.
    #[test]
    fn fill_polygon_rings_handles_disjoint_rings() {
        let (w, h) = (20usize, 20usize);
        let mut buf = vec![255u8; w * h * 4];
        let a: Vec<(f64, f64)> = vec![(1.0, 1.0), (5.0, 1.0), (5.0, 5.0), (1.0, 5.0)];
        let b: Vec<(f64, f64)> = vec![(14.0, 14.0), (18.0, 14.0), (18.0, 18.0), (14.0, 18.0)];
        fill_polygon_rings(&mut buf, w, h, &[&a, &b], (10, 20, 30), 1.0);
        assert_eq!(pixel(&buf, w, 3, 3), (10, 20, 30));
        assert_eq!(pixel(&buf, w, 16, 16), (10, 20, 30));
        assert_eq!(
            pixel(&buf, w, 10, 10),
            (255, 255, 255),
            "gap between stays blank"
        );
    }

    /// The `DrawBackend::draw_polygon_rings` trait method itself (not just
    /// the free `fill_polygon_rings` the unit tests above call directly):
    /// fills with a real hole cut-out *and* strokes every ring, through
    /// dynamic dispatch (`&mut dyn DrawBackend`), the way `geom_sf` calls
    /// it.
    #[test]
    fn draw_polygon_rings_trait_method_fills_and_strokes_every_ring() {
        let pa = Rect {
            x: 0.0,
            y: 0.0,
            width: 20.0,
            height: 20.0,
        };
        let mut backend = PixelBackend::new(20, 20, pa);
        let dyn_backend: &mut dyn DrawBackend = &mut backend;
        let exterior = vec![(1.0, 1.0), (19.0, 1.0), (19.0, 19.0), (1.0, 19.0)];
        let hole = vec![(7.0, 7.0), (13.0, 7.0), (13.0, 13.0), (7.0, 13.0)];
        dyn_backend
            .draw_polygon_rings(
                &[exterior, hole],
                &RectStyle {
                    fill: Some((200, 50, 50)),
                    stroke: Some((0, 0, 0)),
                    stroke_width: 1.0,
                    alpha: 1.0,
                    clip: true,
                    corner_radius: 0.0,
                },
            )
            .unwrap();
        let buf = backend.into_rgba();
        assert_eq!(pixel(&buf, 20, 10, 10), (255, 255, 255), "hole stays blank");
        assert_eq!(
            pixel(&buf, 20, 3, 3),
            (200, 50, 50),
            "ring between is filled"
        );
        // The hole's own outline should be stroked (near-black somewhere
        // along it), distinguishing this from a plain single-ring fill.
        let near_hole_edge = pixel(&buf, 20, 7, 10);
        assert_ne!(near_hole_edge, (255, 255, 255), "hole outline is stroked");
    }

    /// A ring with fewer than 2 points is skipped by the stroke loop
    /// (rather than panicking on `windows(2)`/`first()`/`last()`), while a
    /// valid sibling ring still strokes normally.
    #[test]
    fn draw_polygon_rings_skips_a_degenerate_ring_when_stroking() {
        let pa = Rect {
            x: 0.0,
            y: 0.0,
            width: 20.0,
            height: 20.0,
        };
        let mut backend = PixelBackend::new(20, 20, pa);
        let dyn_backend: &mut dyn DrawBackend = &mut backend;
        let degenerate: Vec<(f64, f64)> = vec![(5.0, 5.0)];
        let real = vec![(1.0, 1.0), (10.0, 1.0), (10.0, 10.0), (1.0, 10.0)];
        dyn_backend
            .draw_polygon_rings(
                &[degenerate, real],
                &RectStyle {
                    fill: None,
                    stroke: Some((0, 0, 0)),
                    stroke_width: 1.0,
                    alpha: 1.0,
                    clip: true,
                    corner_radius: 0.0,
                },
            )
            .unwrap();
        // No panic is the main assertion; the real ring's top edge should
        // still be stroked.
        let buf = backend.into_rgba();
        assert_ne!(pixel(&buf, 20, 5, 1), (255, 255, 255));
    }

    // #206: pattern fills ("raster stripes" on this backend).

    /// #527: at scale 2 every primitive lands at twice its coordinates, its
    /// sizes doubled; the areas stay in layout units.
    #[test]
    fn a_scaled_canvas_draws_every_primitive_at_k_times() {
        let area = Rect {
            x: 0.0,
            y: 0.0,
            width: 50.0,
            height: 50.0,
        };
        let mut b = PixelBackend::with_scale(50.0, 50.0, area.clone(), 2.0);
        assert_eq!(b.dimensions(), (100, 100));
        assert_eq!((b.total_area().width, b.plot_area().width), (50.0, 50.0));
        let fill = |c| RectStyle {
            fill: Some(c),
            stroke: None,
            ..RectStyle::default()
        };
        let red = (200, 0, 0);
        // a rect at layout (5,5)-(10,10): pixels 10..20
        b.draw_rect((5.0, 5.0), (10.0, 10.0), &fill(red)).unwrap();
        // a polygon and rings at layout x 20..25
        b.draw_polygon(
            &[(20.0, 5.0), (25.0, 5.0), (25.0, 10.0), (20.0, 10.0)],
            &fill(red),
        )
        .unwrap();
        b.draw_polygon_rings(
            &[vec![(30.0, 5.0), (35.0, 5.0), (35.0, 10.0), (30.0, 10.0)]],
            &fill(red),
        )
        .unwrap();
        // patterns
        b.draw_rect_pattern((5.0, 20.0), (10.0, 25.0), &stripe(), &fill(red))
            .unwrap();
        b.draw_polygon_pattern(
            &[(20.0, 20.0), (25.0, 20.0), (25.0, 25.0), (20.0, 25.0)],
            &stripe(),
            &fill(red),
        )
        .unwrap();
        b.draw_polygon_rings_pattern(
            &[vec![(30.0, 20.0), (35.0, 20.0), (35.0, 25.0), (30.0, 25.0)]],
            &stripe(),
            &fill(red),
        )
        .unwrap();
        // a circle of radius 2 at (45, 7): 4 px from the centre at (90, 14)
        b.draw_circle(
            (45.0, 7.0),
            2.0,
            &PointStyle {
                color: red,
                ..PointStyle::default()
            },
        )
        .unwrap();
        // a 1-unit line: 2 px wide
        b.draw_line(
            &[(5.0, 40.0), (45.0, 40.0)],
            &LineStyle {
                color: red,
                width: 1.0,
                ..LineStyle::default()
            },
        )
        .unwrap();
        // text: drawn, at twice the size
        b.draw_text(
            "W",
            (40.0, 30.0),
            &TextStyle {
                color: red,
                size: 8.0,
                ..TextStyle::default()
            },
        )
        .unwrap();
        let w = b.width;
        let buf = b.into_rgba();
        let at = |x, y| pixel(&buf, w, x, y);
        for (x, y) in [(15, 15), (45, 15), (65, 15), (90, 14), (50, 79), (50, 80)] {
            assert_ne!(at(x, y), (255, 255, 255), "({x}, {y}) should be drawn");
        }
        for (x, y) in [(7, 7), (22, 15), (95, 14), (50, 84)] {
            assert_eq!(at(x, y), (255, 255, 255), "({x}, {y}) should stay blank");
        }
        // the patterns filled their doubled areas (both colours inside)
        for x0 in [10, 40, 60] {
            let row: Vec<_> = (x0..x0 + 10).map(|x| at(x, 45)).collect();
            assert!(row.iter().all(|p| *p != (255, 255, 255)), "pattern at {x0}");
        }
        // the stripes are twice as wide too: a 4-unit pattern repeats every 8 px
        let row: Vec<_> = (10..20).map(|x| at(x, 45)).collect();
        let changes = row.windows(2).filter(|w| w[0] != w[1]).count();
        assert!(
            (1..=3).contains(&changes),
            "{changes} stripe edges in 10 px: {row:?}"
        );
        let ink = (70..100)
            .flat_map(|x| (50..75).map(move |y| (x, y)))
            .filter(|&(x, y)| at(x, y) != (255, 255, 255))
            .count();
        assert!(ink > 20, "the text drew ({ink} px)");
    }

    fn stripe() -> FillPattern {
        FillPattern::Stripe {
            fg: (10, 20, 30),
            bg: (200, 210, 220),
            size_px: 4.0,
            angle_deg: 0.0, // horizontal rotation -> vertical stripes along x
        }
    }

    #[test]
    fn a_pattern_fill_rasterises_both_colours_not_a_flat_one() {
        let pa = Rect {
            x: 0.0,
            y: 0.0,
            width: 20.0,
            height: 20.0,
        };
        let mut backend = PixelBackend::new(20, 20, pa);
        let dyn_backend: &mut dyn DrawBackend = &mut backend;
        let square = vec![(0.0, 0.0), (20.0, 0.0), (20.0, 20.0), (0.0, 20.0)];
        dyn_backend
            .draw_polygon_pattern(&square, &stripe(), &RectStyle::default())
            .unwrap();
        let buf = backend.into_rgba();
        let pixels: std::collections::HashSet<(u8, u8, u8)> =
            (0..20).map(|x| pixel(&buf, 20, x, 10)).collect();
        assert!(pixels.contains(&(10, 20, 30)), "{pixels:?}");
        assert!(pixels.contains(&(200, 210, 220)), "{pixels:?}");
    }

    #[test]
    fn pattern_fill_still_cuts_out_a_hole() {
        let (w, h) = (20usize, 20usize);
        let mut buf = vec![255u8; w * h * 4];
        let exterior: Vec<(f64, f64)> = vec![(1.0, 1.0), (19.0, 1.0), (19.0, 19.0), (1.0, 19.0)];
        let hole: Vec<(f64, f64)> = vec![(7.0, 7.0), (13.0, 7.0), (13.0, 13.0), (7.0, 13.0)];
        fill_polygon_rings_pattern(&mut buf, w, h, &[&exterior, &hole], &stripe(), 1.0);
        assert_eq!(pixel(&buf, w, 10, 10), (255, 255, 255), "hole stays blank");
    }

    #[test]
    fn draw_rect_pattern_also_strokes_normally() {
        let pa = Rect {
            x: 0.0,
            y: 0.0,
            width: 20.0,
            height: 20.0,
        };
        let mut backend = PixelBackend::new(20, 20, pa);
        let dyn_backend: &mut dyn DrawBackend = &mut backend;
        dyn_backend
            .draw_rect_pattern(
                (2.0, 2.0),
                (18.0, 18.0),
                &stripe(),
                &RectStyle {
                    fill: None,
                    stroke: Some((0, 0, 0)),
                    stroke_width: 1.0,
                    alpha: 1.0,
                    clip: true,
                    corner_radius: 0.0,
                },
            )
            .unwrap();
        let buf = backend.into_rgba();
        assert_ne!(pixel(&buf, 20, 2, 10), (255, 255, 255), "left edge stroked");
    }

    #[test]
    fn draw_rect_pattern_still_rounds_its_corners() {
        let pa = Rect {
            x: 0.0,
            y: 0.0,
            width: 20.0,
            height: 20.0,
        };
        let mut backend = PixelBackend::new(20, 20, pa);
        let dyn_backend: &mut dyn DrawBackend = &mut backend;
        dyn_backend
            .draw_rect_pattern(
                (0.0, 0.0),
                (20.0, 20.0),
                &stripe(),
                &RectStyle {
                    fill: None,
                    stroke: None,
                    stroke_width: 0.0,
                    alpha: 1.0,
                    clip: true,
                    corner_radius: 8.0,
                },
            )
            .unwrap();
        let buf = backend.into_rgba();
        // A true corner is cut off by the rounding; the centre is well
        // inside and always filled regardless of the radius.
        assert_eq!(
            pixel(&buf, 20, 0, 0),
            (255, 255, 255),
            "corner rounded away"
        );
        assert_ne!(
            pixel(&buf, 20, 10, 10),
            (255, 255, 255),
            "centre still filled"
        );
    }
}
