//! Aligned labels — `geom_label_aligned` (animint2's `geom_label_aligned`,
//! the directlabels `qp.labels` idea).
//!
//! Every label stays on its own line through its data point (the x of a
//! vertical alignment, the y of a horizontal one) and moves only along the
//! other axis, as little as possible, until neighbouring boxes are at least
//! `min_distance` apart and every box is inside the panel. This is the
//! quadratic programme
//!
//! ```text
//! minimise   Σ (pᵢ − tᵢ)²
//! subject to pᵢ₊₁ − pᵢ ≥ hᵢ + hᵢ₊₁ + min_distance   (sorted by target tᵢ)
//!            p₀ ≥ lo + h₀,  pₙ₋₁ ≤ hi − hₙ₋₁
//! ```
//!
//! (`h` = half box extents along the moving axis). Substituting
//! `zᵢ = pᵢ − cᵢ`, with `cᵢ` the cumulative minimum gaps, turns the gap
//! constraints into `z` non-decreasing, so the optimum is the isotonic
//! regression of `tᵢ − cᵢ` (pool adjacent violators, O(n)) clipped to the
//! panel bounds — exact, deterministic, no iterations.
//!
//! Only labels that could collide are coupled: labels are split into
//! clusters whose boxes overlap on the fixed axis (for a vertical alignment,
//! labels at x positions far apart never push each other), and each cluster
//! is solved on its own. The layout runs per panel, in pixels, at draw time.
//!
//! Labels are not moved along their fixed axis, so labels justified to the
//! right of line ends (`hjust = 0`) can reach past the panel: make room with
//! the x scale's expansion, as with ggplot2 / directlabels.

use crate::aes::Aesthetic;
use crate::coord::Coord;
use crate::data::DataFrame;
use crate::position::identity::PositionIdentity;
use crate::position::Position;
use crate::render::backend::{DrawBackend, FontFace, RectStyle, TextAnchor, TextStyle};
use crate::render::text::text_width;
use crate::render::RenderError;
use crate::scale::ScaleSet;
use crate::stat::identity::StatIdentity;
use crate::stat::Stat;
use crate::theme::Theme;

use super::{Geom, GeomParams};

/// The axis labels are stacked along.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LabelAlignment {
    /// Labels keep their x and move up/down (default; e.g. labels at the
    /// ends of lines).
    #[default]
    Vertical,
    /// Labels keep their y and move left/right (e.g. labels above bars).
    Horizontal,
}

impl LabelAlignment {
    /// `"vertical"` / `"horizontal"` (also `"y"` / `"x"`).
    pub fn parse(s: &str) -> Option<LabelAlignment> {
        match s.trim().to_ascii_lowercase().as_str() {
            "vertical" | "v" | "y" => Some(LabelAlignment::Vertical),
            "horizontal" | "h" | "x" => Some(LabelAlignment::Horizontal),
            _ => None,
        }
    }
}

/// Boxed labels stacked along one axis without overlapping
/// (animint2's `geom_label_aligned`). Requires `x`, `y`, `label`; `colour`
/// and `fill` may be mapped. Rows with a missing position or an empty label
/// are skipped.
#[derive(Clone, Debug)]
pub struct GeomLabelAligned {
    pub size: f64,
    pub color: (u8, u8, u8),
    pub fill: (u8, u8, u8),
    pub alpha: f64,
    /// Inner padding (px) between the text and the box border.
    pub padding: f64,
    /// Corner radius (px) of the box (animint2's `label_r`).
    pub radius: f64,
    /// Axis the labels are stacked along.
    pub alignment: LabelAlignment,
    /// Minimum gap (px) between neighbouring boxes.
    pub min_distance: f64,
    /// Where the box sits on its fixed axis relative to the point, as
    /// `geom_text`'s `hjust`: 0 = its left edge at the point (labels right
    /// of line ends), 0.5 = centred (default), 1 = its right edge. Used by
    /// the vertical alignment; for a horizontal one the box is centred on
    /// its (moved) x.
    pub hjust: f64,
    /// As [`Self::hjust`] for the horizontal alignment: 0 = the box's bottom
    /// at the point (labels above), 1 = its top.
    pub vjust: f64,
    /// Draw the box (animint2's `background_rect`); `false` draws the text
    /// only.
    pub background: bool,
    pub fontface: FontFace,
}

impl Default for GeomLabelAligned {
    fn default() -> Self {
        GeomLabelAligned {
            size: 10.0,
            color: (0, 0, 0),
            fill: (255, 255, 255),
            alpha: 0.9,
            padding: 3.0,
            radius: 2.0,
            alignment: LabelAlignment::Vertical,
            min_distance: 1.0,
            hjust: 0.5,
            vjust: 0.5,
            background: true,
            fontface: FontFace::Plain,
        }
    }
}

impl GeomLabelAligned {
    /// Stack along `alignment`.
    pub fn alignment(mut self, alignment: LabelAlignment) -> Self {
        self.alignment = alignment;
        self
    }
    /// Minimum gap (px) between neighbouring boxes.
    pub fn min_distance(mut self, px: f64) -> Self {
        self.min_distance = px;
        self
    }
    /// Box position relative to the point (see [`Self::hjust`] /
    /// [`Self::vjust`] fields).
    pub fn justify(mut self, hjust: f64, vjust: f64) -> Self {
        self.hjust = hjust;
        self.vjust = vjust;
        self
    }
    /// Corner radius (px).
    pub fn radius(mut self, px: f64) -> Self {
        self.radius = px;
        self
    }
    /// Inner padding (px).
    pub fn padding(mut self, px: f64) -> Self {
        self.padding = px;
        self
    }
    /// Draw (`true`, default) or omit the box behind the text.
    pub fn background(mut self, on: bool) -> Self {
        self.background = on;
        self
    }
    /// Font face.
    pub fn fontface(mut self, face: FontFace) -> Self {
        self.fontface = face;
        self
    }
}

/// Isotonic (non-decreasing) least-squares fit of `a` (pool adjacent
/// violators, equal weights).
fn isotonic(a: &[f64]) -> Vec<f64> {
    // Blocks of (mean, count).
    let mut blocks: Vec<(f64, usize)> = Vec::with_capacity(a.len());
    for &v in a {
        blocks.push((v, 1));
        while blocks.len() > 1 {
            let (m2, n2) = blocks[blocks.len() - 1];
            let (m1, n1) = blocks[blocks.len() - 2];
            if m1 <= m2 {
                break;
            }
            blocks.pop();
            let n = n1 + n2;
            *blocks.last_mut().unwrap() = ((m1 * n1 as f64 + m2 * n2 as f64) / n as f64, n);
        }
    }
    blocks
        .into_iter()
        .flat_map(|(m, n)| std::iter::repeat_n(m, n))
        .collect()
}

/// Solve the 1-D alignment: `targets` are box centres along the moving
/// axis, `half` their half extents, `[lo, hi]` the panel span. Returns the
/// optimal centres in input order and whether the stack had to overflow the
/// panel (it is then centred on it).
pub(crate) fn align_1d(
    targets: &[f64],
    half: &[f64],
    min_distance: f64,
    lo: f64,
    hi: f64,
) -> (Vec<f64>, bool) {
    let n = targets.len();
    if n == 0 {
        return (Vec::new(), false);
    }
    let gap = if min_distance.is_finite() {
        min_distance.max(0.0)
    } else {
        0.0
    };
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| targets[a].total_cmp(&targets[b]).then(a.cmp(&b)));
    // Cumulative minimum offsets c_k along the sorted order.
    let mut c = vec![0.0f64; n];
    for k in 1..n {
        c[k] = c[k - 1] + half[order[k - 1]] + half[order[k]] + gap;
    }
    let a: Vec<f64> = (0..n).map(|k| targets[order[k]] - c[k]).collect();
    let mut z = isotonic(&a);
    let low = lo + half[order[0]];
    let high = hi - half[order[n - 1]] - c[n - 1];
    let overflow = low > high;
    for v in z.iter_mut() {
        *v = if overflow {
            (low + high) / 2.0
        } else {
            v.clamp(low, high)
        };
    }
    let mut out = vec![0.0f64; n];
    for k in 0..n {
        out[order[k]] = z[k] + c[k];
    }
    (out, overflow)
}

/// Group intervals `(centre, half)` on the fixed axis into clusters of
/// transitively overlapping ones (touching counts as overlapping when
/// `gap` > 0). Returns the cluster index of each interval.
fn clusters(fixed: &[(f64, f64)], gap: f64) -> Vec<usize> {
    let n = fixed.len();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| {
        (fixed[a].0 - fixed[a].1)
            .total_cmp(&(fixed[b].0 - fixed[b].1))
            .then(a.cmp(&b))
    });
    let mut id = vec![0usize; n];
    let mut cur = 0usize;
    let mut reach = f64::NEG_INFINITY;
    for (k, &i) in order.iter().enumerate() {
        let (c, h) = fixed[i];
        if k > 0 && c - h >= reach + gap {
            cur += 1;
            reach = c + h;
        } else {
            reach = reach.max(c + h);
        }
        id[i] = cur;
    }
    id
}

/// One label to place, in pixels.
struct Item {
    row: usize,
    text: String,
    /// Box centre before alignment.
    cx: f64,
    cy: f64,
    hw: f64,
    hh: f64,
}

impl Geom for GeomLabelAligned {
    super::layer_constants!(Colour => color, Fill => fill, Alpha => alpha, Size => size);

    fn draw(
        &self,
        data: &DataFrame,
        coord: &dyn Coord,
        scales: &ScaleSet,
        theme: &Theme,
        backend: &mut dyn DrawBackend,
    ) -> Result<(), RenderError> {
        let x_col = data
            .column("x")
            .ok_or(RenderError::MissingAesthetic("x".into()))?;
        let y_col = data
            .column("y")
            .ok_or(RenderError::MissingAesthetic("y".into()))?;
        let label_col = data
            .column("label")
            .ok_or(RenderError::MissingAesthetic("label".into()))?;
        let color_col = data.column("color");
        let fill_col = data.column("fill");

        let panel = backend.plot_area();
        let xm = super::support::XMapper::new(data, scales);
        let y_scale = scales.get(&Aesthetic::Y);
        let size = if self.size.is_finite() && self.size > 0.0 {
            self.size
        } else {
            10.0
        };
        let pad = if self.padding.is_finite() {
            self.padding.max(0.0)
        } else {
            0.0
        };
        let just = |j: f64| if j.is_finite() { 0.5 - j } else { 0.0 };

        let mut items: Vec<Item> = Vec::new();
        for i in 0..data.nrows() {
            if x_col[i].is_na() || y_col[i].is_na() || label_col[i].is_na() {
                continue;
            }
            let text = label_col[i].to_group_key();
            if text.trim().is_empty() {
                continue;
            }
            let nx = xm.map(&x_col[i], i);
            let ny = y_scale.map(|s| s.map(&y_col[i])).unwrap_or(0.5);
            let (px, py) = coord.transform((nx, ny), &panel);
            if !(px.is_finite() && py.is_finite()) {
                continue;
            }
            let hw = text_width(&text, size) / 2.0 + pad;
            let hh = size / 2.0 + pad;
            // The fixed axis is justified; the moving axis starts centred
            // on the point (pixel y grows downwards).
            let (cx, cy) = match self.alignment {
                LabelAlignment::Vertical => (px + 2.0 * hw * just(self.hjust), py),
                LabelAlignment::Horizontal => (px, py - 2.0 * hh * just(self.vjust)),
            };
            items.push(Item {
                row: i,
                text,
                cx,
                cy,
                hw,
                hh,
            });
        }
        if items.is_empty() {
            return Ok(());
        }

        let vertical = self.alignment == LabelAlignment::Vertical;
        let fixed: Vec<(f64, f64)> = items
            .iter()
            .map(|it| {
                if vertical {
                    (it.cx, it.hw)
                } else {
                    (it.cy, it.hh)
                }
            })
            .collect();
        let gap = if self.min_distance.is_finite() {
            self.min_distance.max(0.0)
        } else {
            0.0
        };
        let cluster = clusters(&fixed, gap);
        let (lo, hi) = if vertical {
            (panel.y, panel.y + panel.height)
        } else {
            (panel.x, panel.x + panel.width)
        };
        let mut pos: Vec<f64> = items
            .iter()
            .map(|it| if vertical { it.cy } else { it.cx })
            .collect();
        let mut overflowed = false;
        let n_clusters = cluster.iter().copied().max().map_or(0, |m| m + 1);
        for c in 0..n_clusters {
            let members: Vec<usize> = (0..items.len()).filter(|&i| cluster[i] == c).collect();
            let t: Vec<f64> = members.iter().map(|&i| pos[i]).collect();
            let h: Vec<f64> = members
                .iter()
                .map(|&i| if vertical { items[i].hh } else { items[i].hw })
                .collect();
            let (p, over) = align_1d(&t, &h, gap, lo, hi);
            overflowed |= over;
            for (k, &i) in members.iter().enumerate() {
                pos[i] = p[k];
            }
        }
        if overflowed {
            backend.warn(
                "geom_label_aligned: the labels do not fit in the panel; some overlap \
                 its edges (use a smaller size or a taller plot)"
                    .to_string(),
            );
        }

        let alpha = if self.alpha.is_finite() {
            self.alpha.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let family = super::resolve_font_family("", theme);
        for (k, it) in items.iter().enumerate() {
            let (cx, cy) = if vertical {
                (it.cx, pos[k])
            } else {
                (pos[k], it.cy)
            };
            super::set_row_extras(backend, data, it.row);
            backend.set_tooltip(None);
            let c = color_col
                .and_then(|cc| scales.map_color(&Aesthetic::Color, &cc[it.row]))
                .unwrap_or(self.color);
            if self.background {
                let f = fill_col
                    .and_then(|fc| scales.map_color(&Aesthetic::Fill, &fc[it.row]))
                    .unwrap_or(self.fill);
                backend.draw_rect(
                    (cx - it.hw, cy - it.hh),
                    (cx + it.hw, cy + it.hh),
                    &RectStyle {
                        fill: Some(f),
                        stroke: Some(c),
                        stroke_width: 0.5,
                        alpha,
                        clip: true,
                        corner_radius: if self.radius.is_finite() {
                            self.radius.max(0.0)
                        } else {
                            0.0
                        },
                    },
                )?;
            }
            backend.draw_text(
                &it.text,
                (cx, cy),
                &TextStyle {
                    color: c,
                    size,
                    anchor: TextAnchor::Middle,
                    angle: 0.0,
                    family: family.clone(),
                    face: self.fontface,
                    bg_colour: None,
                    bg_r: 0.0,
                },
            )?;
        }
        super::clear_row_extras(backend);
        Ok(())
    }

    fn required_aes(&self) -> Vec<Aesthetic> {
        vec![Aesthetic::X, Aesthetic::Y, Aesthetic::Label]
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
        "label_aligned"
    }
    fn apply_element_geom(&mut self, el: &crate::theme::elements::ElementGeom) {
        if let (true, Some(ink)) = (self.color == (0, 0, 0), el.ink) {
            self.color = ink;
        }
        if let (true, Some(paper)) = (self.fill == (255, 255, 255), el.paper) {
            self.fill = paper;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gaps_ok(p: &[f64], h: &[f64], gap: f64) -> bool {
        let mut o: Vec<usize> = (0..p.len()).collect();
        o.sort_by(|&a, &b| p[a].total_cmp(&p[b]));
        o.windows(2)
            .all(|w| p[w[1]] - p[w[0]] >= h[w[0]] + h[w[1]] + gap - 1e-9)
    }

    #[test]
    fn separated_labels_stay_put() {
        let (p, over) = align_1d(&[10.0, 50.0, 90.0], &[5.0; 3], 1.0, 0.0, 100.0);
        assert!(!over);
        assert_eq!(p, vec![10.0, 50.0, 90.0]);
    }

    #[test]
    fn two_coincident_labels_split_symmetrically() {
        let (p, _) = align_1d(&[50.0, 50.0], &[5.0, 5.0], 2.0, 0.0, 100.0);
        // gap 12 centred on 50: 44 and 56 (the sum of squared moves is minimal).
        assert!(
            (p[0] - 44.0).abs() < 1e-9 && (p[1] - 56.0).abs() < 1e-9,
            "{p:?}"
        );
    }

    #[test]
    fn crowded_labels_keep_order_and_gaps_with_minimal_moves() {
        let t = [40.0, 42.0, 41.0, 80.0, 43.0];
        let h = [4.0, 6.0, 5.0, 4.0, 3.0];
        let (p, over) = align_1d(&t, &h, 1.0, 0.0, 200.0);
        assert!(!over);
        assert!(gaps_ok(&p, &h, 1.0), "{p:?}");
        // order by target is kept (ties resolved by index)
        let mut by_t: Vec<usize> = (0..5).collect();
        by_t.sort_by(|&a, &b| t[a].total_cmp(&t[b]));
        assert!(by_t.windows(2).all(|w| p[w[0]] < p[w[1]]));
        // the far label is untouched
        assert_eq!(p[3], 80.0);
        // optimality: the mean of a pooled block equals the mean of its targets
        let block = [0usize, 1, 2, 4];
        let mean_t: f64 = block.iter().map(|&i| t[i]).sum::<f64>() / 4.0;
        let mean_p: f64 = block.iter().map(|&i| p[i]).sum::<f64>() / 4.0;
        assert!((mean_t - mean_p).abs() < 1e-9);
    }

    #[test]
    fn labels_are_pushed_inside_the_panel() {
        let (p, over) = align_1d(&[1.0, 2.0], &[5.0, 5.0], 0.0, 0.0, 100.0);
        assert!(!over);
        assert_eq!(p, vec![5.0, 15.0]);
        let (p, _) = align_1d(&[99.0, 98.0], &[5.0, 5.0], 0.0, 0.0, 100.0);
        assert_eq!(p, vec![95.0, 85.0]);
    }

    #[test]
    fn a_stack_taller_than_the_panel_is_centred() {
        let (p, over) = align_1d(&[10.0, 10.0, 10.0], &[10.0; 3], 0.0, 0.0, 40.0);
        assert!(over);
        // the 60 px stack is centred on the 40 px panel
        assert!((p.iter().sum::<f64>() / 3.0 - 20.0).abs() < 1e-9, "{p:?}");
        assert!(gaps_ok(&p, &[10.0; 3], 0.0));
    }

    #[test]
    fn isotonic_pools_violators() {
        assert_eq!(isotonic(&[1.0, 3.0, 2.0, 4.0]), vec![1.0, 2.5, 2.5, 4.0]);
        assert_eq!(isotonic(&[3.0, 2.0, 1.0]), vec![2.0, 2.0, 2.0]);
    }

    #[test]
    fn clusters_split_at_gaps_on_the_fixed_axis() {
        // [0,10], [5,15] overlap; [30,40] apart; [38,50] overlaps the third.
        let id = clusters(&[(5.0, 5.0), (10.0, 5.0), (35.0, 5.0), (44.0, 6.0)], 1.0);
        assert_eq!(id[0], id[1]);
        assert_eq!(id[2], id[3]);
        assert_ne!(id[0], id[2]);
    }

    #[test]
    fn parse_alignment() {
        assert_eq!(
            LabelAlignment::parse("Vertical"),
            Some(LabelAlignment::Vertical)
        );
        assert_eq!(LabelAlignment::parse("x"), Some(LabelAlignment::Horizontal));
        assert_eq!(LabelAlignment::parse("diagonal"), None);
    }
}
