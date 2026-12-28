use crate::aes::Aesthetic;
use crate::coord::Coord;
use crate::data::DataFrame;
use crate::position::stack::PositionStack;
use crate::position::Position;
use crate::render::backend::{DrawBackend, RectStyle};
use crate::render::RenderError;
use crate::scale::ScaleSet;
use crate::stat::identity::StatIdentity;
use crate::stat::Stat;
use crate::theme::Theme;

use super::{Geom, GeomParams};

/// Tessellate a bar — angle span `[t0, t1]`, radius span `[r0, r1]` in
/// normalized coords — into a radial-sector polygon of pixel points under a
/// polar `coord`. Both arcs are sampled so the fill follows the circle.
pub(crate) fn polar_sector(
    coord: &dyn Coord,
    area: &crate::render::Rect,
    t0: f64,
    t1: f64,
    r0: f64,
    r1: f64,
) -> Vec<(f64, f64)> {
    const N: usize = 48;
    let mut pts = Vec::with_capacity(2 * (N + 1));
    if coord.polar_theta_is_x() {
        // angle = x: sweep x along the outer radius (r1), back along the inner (r0)
        for k in 0..=N {
            let t = t0 + (t1 - t0) * k as f64 / N as f64;
            pts.push(coord.transform((t, r1), area));
        }
        for k in 0..=N {
            let t = t1 + (t0 - t1) * k as f64 / N as f64;
            pts.push(coord.transform((t, r0), area));
        }
    } else {
        // angle = y (pie): sweep y along the outer radius (t1), back along t0
        for k in 0..=N {
            let r = r0 + (r1 - r0) * k as f64 / N as f64;
            pts.push(coord.transform((t1, r), area));
        }
        for k in 0..=N {
            let r = r1 + (r0 - r1) * k as f64 / N as f64;
            pts.push(coord.transform((t0, r), area));
        }
    }
    pts
}

/// Column geometry — like GeomBar but with pre-computed heights (uses StatIdentity).
pub struct GeomCol {
    pub fill: (u8, u8, u8),
    pub color: (u8, u8, u8),
    pub alpha: f64,
    pub width: f64,
}

impl Default for GeomCol {
    fn default() -> Self {
        GeomCol {
            fill: crate::geom::BAR_FILL,
            color: crate::geom::NO_OUTLINE,
            alpha: 1.0,
            width: 0.9,
        }
    }
}

impl Geom for GeomCol {
    super::layer_constants!(Fill => fill, Colour => color, Alpha => alpha);

    fn key_fill(&self) -> Option<((u8, u8, u8), f64)> {
        Some((self.fill, self.alpha))
    }

    fn draw(
        &self,
        data: &DataFrame,
        coord: &dyn Coord,
        scales: &ScaleSet,
        _theme: &Theme,
        backend: &mut dyn DrawBackend,
    ) -> Result<(), RenderError> {
        let x_col = data
            .column("x")
            .ok_or(RenderError::MissingAesthetic("x".into()))?;
        let y_col = data
            .column("y")
            .ok_or(RenderError::MissingAesthetic("y".into()))?;
        let fill_col = data.column("fill");
        let color_col = data.column("color");

        let plot_area = backend.plot_area();
        let x_scale = scales.get(&Aesthetic::X);
        let y_scale = scales.get(&Aesthetic::Y);
        let x_is_discrete = x_scale.map(|s| s.is_discrete()).unwrap_or(false);

        let ymin_col = data.column("ymin");
        // A `label` mapping (and the value) becomes a hover tooltip on each bar.
        let label_col = data.column("label");

        // Bar width in normalized coords — computed once, not per row (breaks()
        // allocates every level label, which made many-category charts O(n²)).
        let half_width = if x_is_discrete {
            let n_breaks = x_scale.map(|s| s.breaks().len()).unwrap_or(1);
            let pad = if coord.discrete_expand() { 1.1 } else { 1.0 };
            self.width / (n_breaks.max(1) as f64 * pad) / 2.0
        } else {
            super::continuous_bar_half_width(
                x_col.iter().filter_map(|v| x_scale.map(|s| s.map(v))),
                self.width,
                0.02,
            )
        };

        // A discrete-axis dodge stores per-row offsets (in category units) and
        // the number of groups sharing the slot; bars shift and narrow by them.
        let x_mapper = super::support::XMapper::new(data, scales);
        let dodge_n = data.column(crate::position::DODGE_N_COL);

        for i in 0..data.nrows() {
            let nx = x_mapper.map(&x_col[i], i);
            let half_width = match dodge_n.and_then(|c| c[i].as_f64()) {
                Some(n) if n > 1.0 && x_is_discrete => half_width / n,
                _ => half_width,
            };
            let ny = y_scale.map(|s| s.map(&y_col[i])).unwrap_or(0.0);
            // Honor a stacked/filled base (ymin) so stacked columns draw as
            // distinct segments rather than all from zero.
            let ny_base = ymin_col
                .and_then(|c| c[i].as_f64())
                .and_then(|v| y_scale.map(|s| s.map(&crate::data::Value::Float(v))))
                .unwrap_or_else(|| {
                    y_scale
                        .map(|s| s.map(&crate::data::Value::Float(0.0)))
                        .unwrap_or(0.0)
                });

            let (fr, fg, fb) = if let Some(fc) = fill_col {
                scales
                    .map_color(&Aesthetic::Fill, &fc[i])
                    .unwrap_or(self.fill)
            } else {
                self.fill
            };
            let style = RectStyle {
                fill: Some((fr, fg, fb)),
                stroke: color_col
                    .and_then(|colors| scales.map_color(&Aesthetic::Color, &colors[i]))
                    .or_else(|| (self.color != crate::geom::NO_OUTLINE).then_some(self.color)),
                stroke_width: 0.5,
                alpha: self.alpha,
                clip: !coord.is_polar(),
                corner_radius: 0.0,
            };

            let label = label_col.and_then(|c| match &c[i] {
                crate::data::Value::Str(s) if !s.is_empty() => Some(s.clone()),
                v => v
                    .as_f64()
                    .map(|f| format!("{}", (f * 1000.0).round() / 1000.0)),
            });
            // The tooltip reports the measured value — for stacked/filled bars
            // the segment's own value, not the cumulative stack top.
            let raw = super::measured_value(data, i);
            let yval = raw
                .as_deref()
                .and_then(|r| r.parse::<f64>().ok())
                .map(|f| format!("{}", (f * 1000.0).round() / 1000.0));
            let tip = match (label, yval) {
                (Some(l), Some(y)) => Some(format!("{l}: {y}")),
                (Some(l), None) => Some(l),
                (None, Some(y)) => Some(y),
                (None, None) => None,
            };
            super::set_mark(
                backend,
                tip,
                Some(super::tip_value(&x_col[i])),
                super::series_key(data, i),
                raw,
            );
            super::set_mark_formatted(
                backend,
                scales,
                Some(&x_col[i]),
                &Aesthetic::Y,
                super::measured_raw(data, i),
            );
            super::set_row_extras(backend, data, i);

            if coord.is_polar() {
                // A bar becomes a radial sector: tessellate the outer arc
                // (radius = value) and the inner arc (radius = base) so the
                // filled polygon follows the circle instead of a warped quad.
                let points = polar_sector(
                    coord,
                    &plot_area,
                    nx - half_width,
                    nx + half_width,
                    ny_base,
                    ny,
                );
                backend.draw_polygon(&points, &style)?;
            } else {
                let (left_px, top_px) = coord.transform((nx - half_width, ny), &plot_area);
                let (right_px, bottom_px) = coord.transform((nx + half_width, ny_base), &plot_area);
                backend.draw_rect(
                    (left_px, top_px.min(bottom_px)),
                    (right_px, top_px.max(bottom_px)),
                    &style,
                )?;
            }
        }
        super::clear_mark(backend);
        super::clear_row_extras(backend);

        Ok(())
    }

    fn required_aes(&self) -> Vec<Aesthetic> {
        vec![Aesthetic::X, Aesthetic::Y]
    }

    fn default_stat(&self) -> Box<dyn Stat> {
        Box::new(StatIdentity)
    }

    fn default_position(&self) -> Box<dyn Position> {
        // ggplot2 parity (sipemu/ggplot-rs#169): `geom_col()` defaults to
        // `position_stack()`, same as `geom_bar()` (GeomBar::default_position,
        // just above). 0.23 left this as `PositionIdentity`, a gap from
        // `default_output_023.rs`'s `mixed_sign_data` comment, which needed
        // an explicit `.position(PositionStack)` to exercise #154 at all.
        Box::new(PositionStack)
    }

    fn default_params(&self) -> GeomParams {
        GeomParams::default()
    }

    fn name(&self) -> &str {
        "col"
    }

    fn apply_element_geom(&mut self, el: &crate::theme::elements::ElementGeom) {
        // ggplot2 4.0: fill = col_mix(ink, paper, 0.35), no outline
        if self.fill == crate::geom::BAR_FILL && (el.ink.is_some() || el.paper.is_some()) {
            self.fill = el.col_mix(0.35);
        }
    }

    fn consumes_tooltips(&self) -> bool {
        true
    }

    fn include_zero_baseline(&self) -> bool {
        true
    }

    fn set_series_color(&mut self, color: (u8, u8, u8)) {
        self.fill = color;
    }
}
