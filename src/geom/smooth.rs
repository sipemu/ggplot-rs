use crate::aes::Aesthetic;
use crate::coord::Coord;
use crate::data::{DataFrame, Value};
use crate::position::identity::PositionIdentity;
use crate::position::Position;
use crate::render::backend::{DrawBackend, LineStyle, Linetype, PointShape, PointStyle, RectStyle};
use crate::render::RenderError;
use crate::scale::ScaleSet;
use crate::stat::smooth::{SmoothMethod, StatSmooth};
use crate::stat::Stat;
use crate::theme::Theme;

use super::{Geom, GeomParams};

/// Smooth line with optional confidence ribbon.
pub struct GeomSmooth {
    pub color: (u8, u8, u8),
    pub fill: (u8, u8, u8),
    pub line_width: f64,
    pub alpha: f64,
    pub se: bool,
    pub n_points: usize,
    pub method: SmoothMethod,
}

/// ggplot2's default smoother line colour (`accent`, #3366FF).
pub const SMOOTH_COLOR: (u8, u8, u8) = (51, 102, 255);
/// ggplot2's default band fill, `col_mix(ink, paper, 0.6)` (grey60).
pub const SMOOTH_FILL: (u8, u8, u8) = (153, 153, 153);

impl Default for GeomSmooth {
    fn default() -> Self {
        GeomSmooth {
            // ggplot2 4.0: accent #3366FF, linewidth 1 (2.13 pt); the band
            // col_mix(ink, paper, 0.6) = grey60 at alpha 0.4 (#564)
            color: SMOOTH_COLOR,
            fill: SMOOTH_FILL,
            line_width: 2.13,
            alpha: 0.4,
            se: true,
            n_points: 80,
            method: SmoothMethod::Auto,
        }
    }
}

impl GeomSmooth {
    /// Use LOESS smoothing with the given span.
    pub fn loess(mut self, span: f64) -> Self {
        self.method = SmoothMethod::Loess { span };
        self
    }

    /// Use penalized B-spline (P-spline) GAM smoothing — ggplot2's
    /// `method = "gam"`, with λ chosen by GCV. Backed by anofox-regression's
    /// `PSplineRegressor` when the `regression` feature is enabled; a small
    /// dependency-free (wasm-safe) P-spline fit otherwise — both track the
    /// same curve (#174).
    pub fn gam(mut self) -> Self {
        self.method = SmoothMethod::Gam;
        self
    }

    /// Use a generalized linear model — ggplot2's
    /// `geom_smooth(method = "glm", method.args = list(family = …))` — e.g.
    /// `GeomSmooth::default().glm(SmoothFamily::binomial())`. The band is the
    /// link-scale confidence interval mapped through the inverse link (see
    /// [`SmoothFamily`](crate::stat::smooth::SmoothFamily)).
    #[cfg(feature = "regression")]
    pub fn glm(mut self, family: crate::stat::smooth::SmoothFamily) -> Self {
        self.method = SmoothMethod::Glm { family };
        self
    }
}

impl Geom for GeomSmooth {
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
        let ymin_col = data.column("ymin");
        let ymax_col = data.column("ymax");
        let color_col = data.column("color");
        let fill_col = data.column("fill");

        let plot_area = backend.plot_area();
        let x_scale = scales.get(&Aesthetic::X);
        let y_scale = scales.get(&Aesthetic::Y);

        // If there's a color/fill aesthetic, draw separate smooths per group
        // (or a mapped `group` alone, #507)
        if let Some(cc) = color_col.or(fill_col).or_else(|| data.column("group")) {
            let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
            for (i, v) in cc.iter().enumerate() {
                let key = v.to_group_key();
                if let Some(entry) = groups.iter_mut().find(|(k, _)| k == &key) {
                    entry.1.push(i);
                } else {
                    groups.push((key, vec![i]));
                }
            }

            for (_, indices) in &groups {
                let first_idx = indices[0];

                // Determine colors from mapped aesthetics
                let line_color = color_col
                    .and_then(|c| scales.map_color(&Aesthetic::Color, &c[first_idx]))
                    .unwrap_or(self.color);
                let ribbon_fill = fill_col
                    .and_then(|f| scales.map_color(&Aesthetic::Fill, &f[first_idx]))
                    .or_else(|| {
                        color_col.and_then(|c| scales.map_color(&Aesthetic::Color, &c[first_idx]))
                    })
                    .unwrap_or(self.fill);

                // Draw confidence ribbon
                if self.se {
                    if let (Some(ymin), Some(ymax)) = (ymin_col, ymax_col) {
                        let mut upper_points: Vec<(f64, f64)> = Vec::new();
                        let mut lower_points: Vec<(f64, f64)> = Vec::new();

                        for &i in indices {
                            let nx = x_scale.map(|s| s.map(&x_col[i])).unwrap_or(0.0);
                            let ny_max = y_scale.map(|s| s.map(&ymax[i])).unwrap_or(0.0);
                            let ny_min = y_scale.map(|s| s.map(&ymin[i])).unwrap_or(0.0);

                            upper_points.push(coord.transform((nx, ny_max), &plot_area));
                            lower_points.push(coord.transform((nx, ny_min), &plot_area));
                        }

                        let mut polygon = upper_points;
                        lower_points.reverse();
                        polygon.extend(lower_points);

                        if polygon.len() >= 3 {
                            backend.draw_polygon(
                                &polygon,
                                &RectStyle {
                                    fill: Some(ribbon_fill),
                                    stroke: None,
                                    stroke_width: 0.0,
                                    alpha: self.alpha,
                                    clip: true,
                                    corner_radius: 0.0,
                                },
                            )?;
                        }
                    }
                }

                // Draw fitted line
                let points: Vec<(f64, f64)> = indices
                    .iter()
                    .map(|&i| {
                        let nx = x_scale.map(|s| s.map(&x_col[i])).unwrap_or(0.0);
                        let ny = y_scale.map(|s| s.map(&y_col[i])).unwrap_or(0.0);
                        coord.transform((nx, ny), &plot_area)
                    })
                    .collect();

                if points.len() >= 2 {
                    backend.draw_line(
                        &points,
                        &LineStyle {
                            color: line_color,
                            alpha: 1.0,
                            width: self.line_width,
                            linetype: Linetype::Solid,
                            ..Default::default()
                        },
                    )?;
                    draw_hover_marks(
                        backend, scales, &points, indices, x_col, y_col, ymin_col, ymax_col,
                        line_color,
                    )?;
                }
            }
        } else {
            // No grouping — original behavior with fixed colors

            // Draw confidence ribbon first (behind line)
            if self.se {
                if let (Some(ymin), Some(ymax)) = (ymin_col, ymax_col) {
                    let mut upper_points: Vec<(f64, f64)> = Vec::new();
                    let mut lower_points: Vec<(f64, f64)> = Vec::new();

                    for i in 0..data.nrows() {
                        let nx = x_scale.map(|s| s.map(&x_col[i])).unwrap_or(0.0);
                        let ny_max = y_scale.map(|s| s.map(&ymax[i])).unwrap_or(0.0);
                        let ny_min = y_scale.map(|s| s.map(&ymin[i])).unwrap_or(0.0);

                        upper_points.push(coord.transform((nx, ny_max), &plot_area));
                        lower_points.push(coord.transform((nx, ny_min), &plot_area));
                    }

                    // Build polygon: upper left-to-right, then lower right-to-left
                    let mut polygon = upper_points;
                    lower_points.reverse();
                    polygon.extend(lower_points);

                    if polygon.len() >= 3 {
                        backend.draw_polygon(
                            &polygon,
                            &RectStyle {
                                fill: Some(self.fill),
                                stroke: None,
                                stroke_width: 0.0,
                                alpha: self.alpha,
                                clip: true,
                                corner_radius: 0.0,
                            },
                        )?;
                    }
                }
            }

            // Draw fitted line
            let points: Vec<(f64, f64)> = (0..data.nrows())
                .map(|i| {
                    let nx = x_scale.map(|s| s.map(&x_col[i])).unwrap_or(0.0);
                    let ny = y_scale.map(|s| s.map(&y_col[i])).unwrap_or(0.0);
                    coord.transform((nx, ny), &plot_area)
                })
                .collect();

            if points.len() >= 2 {
                backend.draw_line(
                    &points,
                    &LineStyle {
                        color: self.color,
                        alpha: 1.0,
                        width: self.line_width,
                        linetype: Linetype::Solid,
                        ..Default::default()
                    },
                )?;
                let rows: Vec<usize> = (0..data.nrows()).collect();
                draw_hover_marks(
                    backend, scales, &points, &rows, x_col, y_col, ymin_col, ymax_col, self.color,
                )?;
            }
        }

        Ok(())
    }

    fn required_aes(&self) -> Vec<Aesthetic> {
        vec![Aesthetic::X, Aesthetic::Y]
    }

    fn default_stat(&self) -> Box<dyn Stat> {
        Box::new(StatSmooth {
            n_points: self.n_points,
            se: self.se,
            method: self.method.clone(),
        })
    }

    fn default_position(&self) -> Box<dyn Position> {
        Box::new(PositionIdentity)
    }

    fn default_params(&self) -> GeomParams {
        GeomParams::default()
    }

    fn name(&self) -> &str {
        "smooth"
    }

    fn apply_element_geom(&mut self, el: &crate::theme::elements::ElementGeom) {
        if let (true, Some(accent)) = (self.color == SMOOTH_COLOR, el.accent) {
            self.color = accent;
        }
        if self.fill == SMOOTH_FILL && (el.ink.is_some() || el.paper.is_some()) {
            self.fill = el.col_mix(0.6);
        }
    }

    fn set_series_color(&mut self, color: (u8, u8, u8)) {
        self.color = color;
        self.fill = color;
    }
}

/// The fitted curve is drawn as a single path and so carries no per-point
/// marks. Emit a sparse set of transparent hover points along it — each tagged
/// with the fitted `ŷ` (and the CI when present) — so the axis pointer can read
/// the smoother on hover, mirroring `geom_density`.
#[allow(clippy::too_many_arguments)]
fn draw_hover_marks(
    backend: &mut dyn DrawBackend,
    scales: &ScaleSet,
    points: &[(f64, f64)],
    rows: &[usize],
    x_col: &[Value],
    y_col: &[Value],
    ymin_col: Option<&[Value]>,
    ymax_col: Option<&[Value]>,
    color: (u8, u8, u8),
) -> Result<(), RenderError> {
    let step = (rows.len() / 40).max(1);
    for (k, &i) in rows.iter().enumerate() {
        if k % step != 0 {
            continue;
        }
        super::set_mark(
            backend,
            Some(smooth_tip(y_col, ymin_col, ymax_col, i)),
            Some(super::tip_value(&x_col[i])),
            None,
            super::raw_value(&y_col[i]),
        );
        super::set_mark_formatted(
            backend,
            scales,
            Some(&x_col[i]),
            &Aesthetic::Y,
            Some(&y_col[i]),
        );
        backend.draw_shape(
            points[k],
            0.6,
            &PointStyle {
                color,
                alpha: 0.0,
                filled: true,
                shape: PointShape::Circle,
            },
        )?;
    }
    super::clear_mark(backend);
    Ok(())
}

/// `ŷ = <fitted>` plus ` [lo, hi]` when a confidence band is present.
fn smooth_tip(
    y_col: &[Value],
    ymin_col: Option<&[Value]>,
    ymax_col: Option<&[Value]>,
    i: usize,
) -> String {
    let yv = y_col[i]
        .as_f64()
        .map(|f| format!("{f:.3}"))
        .unwrap_or_default();
    let ci = match (ymin_col, ymax_col) {
        (Some(lo), Some(hi)) => match (lo[i].as_f64(), hi[i].as_f64()) {
            (Some(a), Some(b)) => format!(" [{a:.3}, {b:.3}]"),
            _ => String::new(),
        },
        _ => String::new(),
    };
    format!("ŷ = {yv}{ci}")
}
