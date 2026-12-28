use crate::aes::Aesthetic;
use crate::coord::Coord;
use crate::data::DataFrame;
use crate::position::identity::PositionIdentity;
use crate::position::Position;
use crate::render::backend::{DrawBackend, LineStyle, Linetype, PointShape, PointStyle};
use crate::render::RenderError;
use crate::scale::ScaleSet;
use crate::stat::identity::StatIdentity;
use crate::stat::Stat;
use crate::theme::Theme;

use super::{Geom, GeomParams};

/// Pointrange geometry — linerange with a point at (x, y).
pub struct GeomPointrange {
    pub color: (u8, u8, u8),
    pub width: f64,
    pub size: f64,
    pub alpha: f64,
}

impl Default for GeomPointrange {
    fn default() -> Self {
        GeomPointrange {
            color: (0, 0, 0),
            width: 1.0,
            size: 2.0, // ggplot2: size 0.5 × fatten 4 (#571)
            alpha: 1.0,
        }
    }
}

impl Geom for GeomPointrange {
    super::layer_constants!(Colour => color, Linewidth => width, Size => size, Alpha => alpha);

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
        let ymin_col = data
            .column("ymin")
            .ok_or(RenderError::MissingAesthetic("ymin".into()))?;
        let ymax_col = data
            .column("ymax")
            .ok_or(RenderError::MissingAesthetic("ymax".into()))?;
        let color_col = data.column("color");

        let plot_area = backend.plot_area();
        let y_scale = scales.get(&Aesthetic::Y);

        let xm = super::support::XMapper::new(data, scales);
        for i in 0..data.nrows() {
            let nx = xm.map(&x_col[i], i);
            let ny = y_scale.map(|s| s.map(&y_col[i])).unwrap_or(0.0);
            let ny_min = y_scale.map(|s| s.map(&ymin_col[i])).unwrap_or(0.0);
            let ny_max = y_scale.map(|s| s.map(&ymax_col[i])).unwrap_or(0.0);

            // Transform both ends (under coord_flip the range is horizontal).
            let top = coord.transform((nx, ny_max), &plot_area);
            let bottom = coord.transform((nx, ny_min), &plot_area);
            let (px, py) = coord.transform((nx, ny), &plot_area);

            let pt_color = color_col
                .and_then(|cc| scales.map_color(&Aesthetic::Color, &cc[i]))
                .unwrap_or(self.color);

            super::support::mark_interval(
                backend,
                scales,
                data,
                i,
                &x_col[i],
                &ymin_col[i],
                &ymax_col[i],
            );
            super::set_row_extras(backend, data, i);
            // Vertical line
            backend.draw_line(
                &[top, bottom],
                &LineStyle {
                    color: pt_color,
                    alpha: self.alpha,
                    width: self.width,
                    linetype: Linetype::Solid,
                    ..Default::default()
                },
            )?;

            // Point at y
            backend.draw_shape(
                (px, py),
                super::point_radius(self.size),
                &PointStyle {
                    color: pt_color,
                    alpha: self.alpha,
                    filled: true,
                    shape: PointShape::Circle,
                },
            )?;
        }
        super::clear_mark(backend);
        super::clear_row_extras(backend);

        Ok(())
    }

    fn required_aes(&self) -> Vec<Aesthetic> {
        vec![Aesthetic::X, Aesthetic::Y, Aesthetic::Ymin, Aesthetic::Ymax]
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
        "pointrange"
    }

    /// A mapped `Aes::tooltip` / `tooltip()` template replaces the default
    /// `x: [lo, hi]` text (#485).
    fn consumes_tooltips(&self) -> bool {
        true
    }

    fn apply_element_geom(&mut self, el: &crate::theme::elements::ElementGeom) {
        if let (true, Some(ink)) = (self.color == (0, 0, 0), el.ink) {
            self.color = ink;
        }
    }

    fn set_series_color(&mut self, color: (u8, u8, u8)) {
        self.color = color;
    }
}
