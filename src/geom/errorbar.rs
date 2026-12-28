use crate::aes::Aesthetic;
use crate::coord::Coord;
use crate::data::DataFrame;
use crate::position::identity::PositionIdentity;
use crate::position::Position;
use crate::render::backend::{DrawBackend, LineStyle, Linetype};
use crate::render::RenderError;
use crate::scale::ScaleSet;
use crate::stat::identity::StatIdentity;
use crate::stat::Stat;
use crate::theme::Theme;

use super::{Geom, GeomParams};

/// Error bar geometry — vertical bars with whisker caps.
pub struct GeomErrorbar {
    pub color: (u8, u8, u8),
    pub width: f64,
    pub cap_width: f64,
    pub alpha: f64,
}

impl Default for GeomErrorbar {
    fn default() -> Self {
        GeomErrorbar {
            color: (0, 0, 0),
            width: 1.0,
            cap_width: 0.03,
            alpha: 1.0,
        }
    }
}

impl Geom for GeomErrorbar {
    super::layer_constants!(Colour => color, Linewidth => width, Alpha => alpha);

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
        let ymin_col = data
            .column("ymin")
            .ok_or(RenderError::MissingAesthetic("ymin".into()))?;
        let ymax_col = data
            .column("ymax")
            .ok_or(RenderError::MissingAesthetic("ymax".into()))?;

        let plot_area = backend.plot_area();
        let y_scale = scales.get(&Aesthetic::Y);

        let style = LineStyle {
            color: self.color,
            alpha: self.alpha,
            width: self.width,
            linetype: Linetype::Solid,
            ..Default::default()
        };

        let xm = super::support::XMapper::new(data, scales);
        let color_col = data.column("color");
        let dodge_n_col = data.column(crate::position::DODGE_N_COL);
        for i in 0..data.nrows() {
            let nx = xm.map(&x_col[i], i);
            let ny_min = y_scale.map(|s| s.map(&ymin_col[i])).unwrap_or(0.0);
            let ny_max = y_scale.map(|s| s.map(&ymax_col[i])).unwrap_or(0.0);
            let color = color_col
                .and_then(|cc| scales.map_color(&Aesthetic::Color, &cc[i]))
                .unwrap_or(self.color);
            let style = LineStyle {
                color,
                ..style.clone()
            };

            // One connected polyline per bar — cap, bar, cap — transformed
            // point by point so it is correct under coord_flip too.
            // B3-7 (allowed #8): a discrete `position_dodge` shrinks the
            // cap by the dodge group count, so caps from adjacent groups
            // don't visually overlap — same idea as the bar/point offset
            // `XMapper` already applies.
            let dodge_n = dodge_n_col
                .and_then(|c| c.get(i))
                .and_then(|v| v.as_f64())
                .filter(|v| v.is_finite() && *v > 0.0)
                .unwrap_or(1.0);
            let c = self.cap_width / dodge_n;
            let t = |p: (f64, f64)| coord.transform(p, &plot_area);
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
            if ymin_col[i].is_na() || ymax_col[i].is_na() {
                if !ymin_col[i].is_na() {
                    backend.draw_line(&[t((nx - c, ny_min)), t((nx + c, ny_min))], &style)?;
                }
                if !ymax_col[i].is_na() {
                    backend.draw_line(&[t((nx - c, ny_max)), t((nx + c, ny_max))], &style)?;
                }
                continue;
            }
            backend.draw_line(
                &[
                    t((nx - c, ny_max)),
                    t((nx + c, ny_max)),
                    t((nx, ny_max)),
                    t((nx, ny_min)),
                    t((nx - c, ny_min)),
                    t((nx + c, ny_min)),
                ],
                &style,
            )?;
        }
        super::clear_mark(backend);
        super::clear_row_extras(backend);

        Ok(())
    }

    fn required_aes(&self) -> Vec<Aesthetic> {
        vec![Aesthetic::X, Aesthetic::Ymin, Aesthetic::Ymax]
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
        "errorbar"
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
