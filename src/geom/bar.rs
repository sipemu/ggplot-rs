use crate::aes::Aesthetic;
use crate::coord::Coord;
use crate::data::DataFrame;
use crate::position::stack::PositionStack;
use crate::position::Position;
use crate::render::backend::{DrawBackend, RectStyle};
use crate::render::RenderError;
use crate::scale::ScaleSet;
use crate::stat::count::StatCount;
use crate::stat::Stat;
use crate::theme::Theme;

use super::{Geom, GeomParams};

/// Bar geometry for bar charts.
pub struct GeomBar {
    pub fill: (u8, u8, u8),
    pub color: (u8, u8, u8),
    pub alpha: f64,
    pub width: f64,
}

impl Default for GeomBar {
    fn default() -> Self {
        GeomBar {
            fill: crate::geom::BAR_FILL,
            color: crate::geom::NO_OUTLINE,
            alpha: 1.0,
            width: 0.9,
        }
    }
}

impl Geom for GeomBar {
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
        let ymin_col = data.column("ymin");

        let plot_area = backend.plot_area();
        let x_scale = scales.get(&Aesthetic::X);
        let y_scale = scales.get(&Aesthetic::Y);

        let x_is_discrete = x_scale.map(|s| s.is_discrete()).unwrap_or(false);

        // Bar width in normalized coords — computed once, not per row (breaks()
        // allocates every level label, which made many-category charts O(n²)).
        let half_width = if x_is_discrete {
            // Band-based: each category occupies 1/n of the axis
            let n_breaks = x_scale.map(|s| s.breaks().len()).unwrap_or(1);
            self.width / n_breaks.max(1) as f64 / 2.0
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
                stroke: (self.color != crate::geom::NO_OUTLINE).then_some(self.color),
                stroke_width: 0.5,
                alpha: self.alpha,
                clip: !coord.is_polar(),
                corner_radius: 0.0,
            };

            // Hover: "<series>: <count>" with data-x / data-series / data-value.
            let raw = super::measured_value(data, i);
            let series = super::series_key(data, i);
            let tip = raw.as_ref().map(|v| match &series {
                Some(s) => format!("{s}: {v}"),
                None => v.clone(),
            });
            super::set_mark(backend, tip, Some(super::tip_value(&x_col[i])), series, raw);
            super::set_mark_formatted(
                backend,
                scales,
                Some(&x_col[i]),
                &Aesthetic::Y,
                super::measured_raw(data, i),
            );
            super::set_row_extras(backend, data, i);

            if coord.is_polar() {
                let points = super::col::polar_sector(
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
        vec![Aesthetic::X]
    }

    fn default_stat(&self) -> Box<dyn Stat> {
        Box::new(StatCount)
    }

    fn default_position(&self) -> Box<dyn Position> {
        Box::new(PositionStack)
    }

    fn default_params(&self) -> GeomParams {
        GeomParams::default()
    }

    fn name(&self) -> &str {
        "bar"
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
