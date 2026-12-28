use crate::aes::Aesthetic;
use crate::coord::Coord;
use crate::data::DataFrame;
use crate::position::identity::PositionIdentity;
use crate::position::Position;
use crate::render::backend::{DrawBackend, LineStyle, Linetype, RectStyle};
use crate::render::RenderError;
use crate::scale::ScaleSet;
use crate::stat::identity::StatIdentity;
use crate::stat::Stat;
use crate::theme::Theme;

use super::{Geom, GeomParams};

/// Crossbar geometry — rectangle from ymin to ymax with horizontal line at y.
pub struct GeomCrossbar {
    pub fill: (u8, u8, u8),
    pub color: (u8, u8, u8),
    pub alpha: f64,
    pub bar_width: f64,
    pub line_width: f64,
}

impl Default for GeomCrossbar {
    fn default() -> Self {
        GeomCrossbar {
            fill: (255, 255, 255),
            color: (0, 0, 0),
            alpha: 1.0,
            bar_width: 0.5,
            line_width: 1.0,
        }
    }
}

impl Geom for GeomCrossbar {
    super::layer_constants!(Fill => fill, Colour => color, Alpha => alpha, Linewidth => line_width);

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
        let fill_col = data.column("fill");

        let plot_area = backend.plot_area();
        let x_scale = scales.get(&Aesthetic::X);
        let y_scale = scales.get(&Aesthetic::Y);

        let x_mapper = super::support::XMapper::new(data, scales);

        for i in 0..data.nrows() {
            // Honour a dodge: shift within the x slot and share its width.
            let nx = if x_scale.is_some() {
                x_mapper.map(&x_col[i], i)
            } else {
                0.0
            };
            let half_w = self.bar_width / 2.0 / x_mapper.slot_n(i);
            let ny = y_scale.map(|s| s.map(&y_col[i])).unwrap_or(0.0);
            let ny_min = y_scale.map(|s| s.map(&ymin_col[i])).unwrap_or(0.0);
            let ny_max = y_scale.map(|s| s.map(&ymax_col[i])).unwrap_or(0.0);

            let (left, top) = coord.transform((nx - half_w, ny_max), &plot_area);
            let (right, bottom) = coord.transform((nx + half_w, ny_min), &plot_area);

            let fill_color = fill_col
                .and_then(|fc| scales.map_color(&Aesthetic::Fill, &fc[i]))
                .unwrap_or(self.fill);

            // Rectangle
            backend.draw_rect(
                (left, top.min(bottom)),
                (right, top.max(bottom)),
                &RectStyle {
                    fill: Some(fill_color),
                    stroke: Some(self.color),
                    stroke_width: self.line_width,
                    alpha: self.alpha,
                    clip: true,
                    corner_radius: 0.0,
                },
            )?;

            // Horizontal line at y (median)
            let (l_px, mid_py) = coord.transform((nx - half_w, ny), &plot_area);
            let (r_px, _) = coord.transform((nx + half_w, ny), &plot_area);
            backend.draw_line(
                &[(l_px, mid_py), (r_px, mid_py)],
                &LineStyle {
                    color: self.color,
                    alpha: self.alpha,
                    width: self.line_width * 1.5,
                    linetype: Linetype::Solid,
                    ..Default::default()
                },
            )?;
        }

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
        "crossbar"
    }

    fn apply_element_geom(&mut self, el: &crate::theme::elements::ElementGeom) {
        if let (true, Some(ink)) = (self.color == (0, 0, 0), el.ink) {
            self.color = ink;
        }
        if let (true, Some(paper)) = (self.fill == (255, 255, 255), el.paper) {
            self.fill = paper;
        }
    }

    fn set_series_color(&mut self, color: (u8, u8, u8)) {
        self.fill = color;
    }
}
