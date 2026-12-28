use crate::aes::Aesthetic;
use crate::coord::Coord;
use crate::data::DataFrame;
use crate::position::identity::PositionIdentity;
use crate::position::Position;
use crate::render::backend::{DrawBackend, RectStyle};
use crate::render::RenderError;
use crate::scale::ScaleSet;
use crate::stat::identity::StatIdentity;
use crate::stat::Stat;
use crate::theme::Theme;

use super::{Geom, GeomParams};

/// Rect geometry — rectangles from (xmin, ymin) to (xmax, ymax).
pub struct GeomRect {
    pub fill: (u8, u8, u8),
    pub color: (u8, u8, u8),
    pub alpha: f64,
    pub line_width: f64,
    /// Corner radius in px (ggplot2 `geom_label(label.r)`, ggchicklet
    /// `radius`, #176). `0.0` (the default) is a plain rectangle, unchanged
    /// from pre-#176 behaviour. Not supported under polar coords, where a
    /// rect is drawn as an annulus sector.
    pub radius: f64,
}

impl Default for GeomRect {
    fn default() -> Self {
        GeomRect {
            fill: (97, 156, 255),
            color: (50, 50, 50),
            alpha: 0.5,
            line_width: 0.5,
            radius: 0.0,
        }
    }
}

impl GeomRect {
    /// Corner radius in px (#176). See the [`radius`](Self::radius) field doc.
    pub fn with_radius(mut self, radius_px: f64) -> Self {
        self.radius = radius_px;
        self
    }
}

impl Geom for GeomRect {
    super::layer_constants!(Fill => fill, Colour => color, Alpha => alpha, Linewidth => line_width);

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
        let xmin_col = data
            .column("xmin")
            .ok_or(RenderError::MissingAesthetic("xmin".into()))?;
        let xmax_col = data
            .column("xmax")
            .ok_or(RenderError::MissingAesthetic("xmax".into()))?;
        let ymin_col = data
            .column("ymin")
            .ok_or(RenderError::MissingAesthetic("ymin".into()))?;
        let ymax_col = data
            .column("ymax")
            .ok_or(RenderError::MissingAesthetic("ymax".into()))?;
        let fill_col = data.column("fill");

        let plot_area = backend.plot_area();
        let x_scale = scales.get(&Aesthetic::X);
        let y_scale = scales.get(&Aesthetic::Y);

        for i in 0..data.nrows() {
            let nxmin = x_scale.map(|s| s.map(&xmin_col[i])).unwrap_or(0.0);
            let nxmax = x_scale.map(|s| s.map(&xmax_col[i])).unwrap_or(0.0);
            let nymin = y_scale.map(|s| s.map(&ymin_col[i])).unwrap_or(0.0);
            let nymax = y_scale.map(|s| s.map(&ymax_col[i])).unwrap_or(0.0);

            let fill_color = fill_col
                .and_then(|fc| scales.map_color(&Aesthetic::Fill, &fc[i]))
                .unwrap_or(self.fill);
            // #206: a no-data row draws its scale's na_pattern instead of
            // a flat na colour, when set.
            let pattern = fill_col
                .filter(|fc| matches!(fc[i], crate::data::Value::Na))
                .and_then(|_| scales.na_fill_pattern(&Aesthetic::Fill));
            let style = RectStyle {
                fill: Some(fill_color),
                stroke: (self.line_width > 0.0).then_some(self.color),
                stroke_width: self.line_width,
                alpha: self.alpha,
                clip: !coord.is_polar(),
                // Polar coords draw a rect as an annulus sector (a polygon,
                // not a rect) — a radius has no meaning there.
                corner_radius: if coord.is_polar() { 0.0 } else { self.radius },
            };
            super::set_row_extras(backend, data, i);

            if coord.is_polar() {
                // Under polar coords a rect is an annulus sector (gauge bands).
                let pts = super::col::polar_sector(coord, &plot_area, nxmin, nxmax, nymin, nymax);
                match &pattern {
                    Some(p) => backend.draw_polygon_pattern(&pts, p, &style)?,
                    None => backend.draw_polygon(&pts, &style)?,
                }
                continue;
            }

            let (left, top) = coord.transform((nxmin, nymax), &plot_area);
            let (right, bottom) = coord.transform((nxmax, nymin), &plot_area);
            match &pattern {
                Some(p) => backend.draw_rect_pattern(
                    (left, top.min(bottom)),
                    (right, top.max(bottom)),
                    p,
                    &style,
                )?,
                None => {
                    backend.draw_rect((left, top.min(bottom)), (right, top.max(bottom)), &style)?
                }
            }
        }
        super::clear_mark(backend);
        super::clear_row_extras(backend);

        Ok(())
    }

    fn required_aes(&self) -> Vec<Aesthetic> {
        vec![
            Aesthetic::Xmin,
            Aesthetic::Xmax,
            Aesthetic::Ymin,
            Aesthetic::Ymax,
        ]
    }

    fn default_stat(&self) -> Box<dyn Stat> {
        Box::new(StatIdentity)
    }

    fn default_position(&self) -> Box<dyn Position> {
        Box::new(PositionIdentity)
    }

    fn default_params(&self) -> GeomParams {
        GeomParams::default()
    }

    fn name(&self) -> &str {
        "rect"
    }

    fn apply_element_geom(&mut self, el: &crate::theme::elements::ElementGeom) {
        if let (true, Some(ink)) = (self.color == (50, 50, 50), el.ink) {
            self.color = ink;
        }
    }

    fn consumes_tooltips(&self) -> bool {
        true
    }

    fn set_series_color(&mut self, color: (u8, u8, u8)) {
        self.fill = color;
    }

    /// `-Inf`/`Inf` bounds extend the rect to the panel edge (ggplot2), e.g.
    /// a full-height shaded x-region: `ymin = -Inf, ymax = Inf`.
    fn allows_infinite(&self) -> bool {
        true
    }
}
