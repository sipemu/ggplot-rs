//! Directed acyclic graph: `geom_dag`. Nodes from an edge list laid out in
//! layers by [`StatDag`] (top to bottom by default); nodes as rounded boxes
//! with their name, edges as lines (through bends for edges that skip a
//! layer) with an arrowhead at the child. A cycle is an error naming it.
//!
//! Mapped `color`, `linetype`, `linewidth` and `alpha` style each edge
//! through their scales (with a legend), e.g. a learned graph against a
//! reference: `color` and `linetype` by a status column.
//!
//! A mapped `label` names an edge, set halfway along it on a halo.
//!
//! A mapped `highlight` draws the edges it flags (e.g. a back-door path) bold
//! in `highlight_color`, the others faded; [`GeomDag::marked`] nodes (e.g.
//! an adjustment set) get a second outline in that colour.
//!
//! With a nodes table ([`GeomDag::nodes`]), a node's box lists its states
//! under its name (Netica / GeNIe belief bars): each state's name, a bar for
//! its share and the share as a percentage, and a reference value (e.g. a
//! prior next to an updated belief) as a faint bar behind with a tick where
//! it ends.

use crate::aes::Aesthetic;
use crate::coord::Coord;
use crate::data::{DataFrame, Value};
use crate::graph_layout::Direction;
use crate::position::identity::PositionIdentity;
use crate::position::Position;
use crate::render::backend::{
    DrawBackend, FontFace, LineStyle, Linetype, RectStyle, TextAnchor, TextStyle,
};
use crate::render::RenderError;
use crate::scale::ScaleSet;
use crate::stat::dag::{
    beliefs, node_attrs, state_names_w, Belief, DagShape, NodeAttr, StatDag, DAG_LABEL_PX,
    DAG_PAD_X, HEADER_H, STATE_BAR_W, STATE_GAP, STATE_H, STATE_PX, STATE_TEXT_W,
};
use crate::stat::Stat;
use crate::theme::Theme;

use super::arrow::{arrow, draw_heads, heads, ArrowType};
use super::{Geom, GeomParams};

/// DAG. Map `from` (parent) and `to` (child).
pub struct GeomDag {
    /// Which way the layers run: top to bottom (the default) or left to right.
    pub direction: Direction,
    /// Box fill and outline.
    pub fill: (u8, u8, u8),
    pub stroke: (u8, u8, u8),
    pub edge_color: (u8, u8, u8),
    /// Edge width (px).
    pub edge_width: f64,
    pub label_color: (u8, u8, u8),
    /// The nodes table, keyed by `id` (a node's name): `state`, `value` and
    /// optionally `ref`, one row per state, for belief bars (each node's
    /// values shown as shares, normalised to sum to 1, as are its
    /// references); `shape` (`box`, `rect`, `diamond`, `double`), `fill` (a
    /// `#RRGGBB` colour) and `rank` (a pinned layer, 0 first), see
    /// [`node_attrs`].
    pub nodes: Option<DataFrame>,
    /// A belief bar's colour; the reference bar and the percentages are
    /// drawn in `stroke`.
    pub bar_color: (u8, u8, u8),
    /// Nodes singled out (e.g. an adjustment set): a second outline around
    /// the box, in `highlight_color`.
    pub marked: Vec<String>,
    /// Highlighted edges and marked nodes.
    pub highlight_color: (u8, u8, u8),
}

impl Default for GeomDag {
    fn default() -> Self {
        GeomDag {
            direction: Direction::TopBottom,
            fill: (255, 255, 255),
            stroke: (107, 114, 128),
            edge_color: (75, 85, 99),
            edge_width: 1.3,
            label_color: (17, 24, 39),
            nodes: None,
            bar_color: (37, 99, 235),
            marked: Vec::new(),
            highlight_color: (217, 119, 6),
        }
    }
}

impl GeomDag {
    /// Layers left to right.
    pub fn left_right(mut self) -> Self {
        self.direction = Direction::LeftRight;
        self
    }

    /// Single these nodes out with a second outline (see [`GeomDag::marked`]).
    pub fn marked<S: Into<String>>(mut self, nodes: impl IntoIterator<Item = S>) -> Self {
        self.marked = nodes.into_iter().map(Into::into).collect();
        self
    }

    /// Belief bars from a nodes table (see [`GeomDag::nodes`]).
    pub fn nodes(mut self, nodes: impl crate::data::GGData) -> Self {
        self.nodes = Some(nodes.into_dataframe());
        self
    }

    fn beliefs(&self) -> indexmap::IndexMap<String, Vec<Belief>> {
        self.nodes.as_ref().map(beliefs).unwrap_or_default()
    }

    fn attrs(&self) -> indexmap::IndexMap<String, NodeAttr> {
        self.nodes.as_ref().map(node_attrs).unwrap_or_default()
    }
}

/// The point halfway along a polyline (by length).
fn midpoint(pts: &[(f64, f64)]) -> (f64, f64) {
    let seg = |w: &[(f64, f64)]| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1);
    let total: f64 = pts.windows(2).map(seg).sum();
    let mut left = total / 2.0;
    for w in pts.windows(2) {
        let d = seg(w);
        if d > 0.0 && left <= d {
            let t = left / d;
            return (
                w[0].0 + (w[1].0 - w[0].0) * t,
                w[0].1 + (w[1].1 - w[0].1) * t,
            );
        }
        left -= d;
    }
    pts.first().copied().unwrap_or((0.0, 0.0))
}

/// A share as the row's text: `36%`, `<1%` for a small non-zero share.
fn percent(p: f64) -> String {
    if p > 0.0 && p < 0.005 {
        "<1%".to_string()
    } else {
        format!("{:.0}%", p * 100.0)
    }
}

impl Geom for GeomDag {
    fn draw(
        &self,
        data: &DataFrame,
        coord: &dyn Coord,
        scales: &ScaleSet,
        theme: &Theme,
        backend: &mut dyn DrawBackend,
    ) -> Result<(), RenderError> {
        if data.nrows() == 0 {
            return Ok(());
        }
        let col = |n: &str| {
            data.column(n)
                .ok_or_else(|| RenderError::MissingAesthetic(n.into()))
        };
        if let Some(c) = data.column("cycle").and_then(|c| c.first()) {
            let c = c.key_str();
            if !c.is_empty() {
                return Err(RenderError::BackendError(format!(
                    "geom_dag needs an acyclic graph, but it has the cycle {c}"
                )));
            }
        }
        let (part, xc, yc, wc, hc) = (
            col("part")?,
            col("x")?,
            col("y")?,
            col("width")?,
            col("height")?,
        );
        let (node, edge, from, to) = (col("node")?, col("edge")?, col("from")?, col("to")?);
        let area = backend.plot_area();
        let to_px = |x: f64, y: f64| {
            let sx = scales.get(&Aesthetic::X).map(|s| s.map(&Value::Float(x)));
            let sy = scales.get(&Aesthetic::Y).map(|s| s.map(&Value::Float(y)));
            coord.transform((sx.unwrap_or(0.5), sy.unwrap_or(0.5)), &area)
        };
        // One px-per-unit factor for both axes, so boxes keep their shape in
        // any panel: the layout is centred in its frame, shrunk to fit and
        // never enlarged (text and arrowheads scale with it).
        let frame = |c: &str| {
            data.column(c)
                .and_then(|v| v.first())
                .and_then(Value::as_f64)
        };
        let (x0, x1, y0, y1) = (
            frame("xmin").unwrap_or(0.0),
            frame("xmax").unwrap_or(1.0),
            frame("ymin").unwrap_or(0.0),
            frame("ymax").unwrap_or(1.0),
        );
        let (a, b) = (to_px(x0, y0), to_px(x1, y1));
        let (sx, sy) = (
            (b.0 - a.0) / (x1 - x0).max(1e-9),
            (b.1 - a.1) / (y1 - y0).max(1e-9),
        );
        let k = sx.abs().min(sy.abs()).clamp(0.2, 1.0);
        let (mx, my) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        let mid = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
        let px = |x: f64, y: f64| {
            (
                mid.0 + sx.signum() * k * (x - mx),
                mid.1 + sy.signum() * k * (y - my),
            )
        };
        let is = |i: usize, p: &str| part[i].key_str() == p;

        // edges: rows of one edge are consecutive, source → target
        let lit_col = data.column("highlight");
        // (points in px, first row, highlighted)
        type Drawn = (Vec<(f64, f64)>, usize, bool);
        let mut drawn: Vec<Drawn> = Vec::new();
        let mut i = 0;
        while i < data.nrows() {
            if !is(i, "edge") {
                i += 1;
                continue;
            }
            let id = edge[i].as_f64();
            let start = i;
            let mut pts = Vec::new();
            while i < data.nrows() && is(i, "edge") && edge[i].as_f64() == id {
                if let (Some(x), Some(y)) = (xc[i].as_f64(), yc[i].as_f64()) {
                    pts.push(px(x, y));
                }
                i += 1;
            }
            let lit = lit_col.is_some_and(|c| matches!(c[start], Value::Bool(true)));
            if pts.len() >= 2 {
                drawn.push((pts, start, lit));
            }
        }
        // with a highlight, the other edges fade and the path goes on top
        let any_lit = drawn.iter().any(|d| d.2);
        drawn.sort_by_key(|d| d.2);
        let (color_col, linetype_col, linewidth_col, alpha_col) = (
            data.column("color"),
            data.column("linetype"),
            data.column("linewidth"),
            data.column("alpha"),
        );
        let label_col = data.column("label");
        let mut edge_labels: Vec<(String, (f64, f64))> = Vec::new();
        for (pts, start, lit) in drawn {
            if let Some(l) = label_col.map(|c| &c[start]).filter(|v| !v.is_na()) {
                edge_labels.push((l.key_str().into_owned(), midpoint(&pts)));
            }
            // the edge's own style (mapped aesthetics), then the highlight
            let base = color_col
                .and_then(|c| scales.map_color(&Aesthetic::Color, &c[start]))
                .unwrap_or(self.edge_color);
            let linetype = linetype_col
                .and_then(|c| scales.map_linetype(&c[start]))
                .unwrap_or(Linetype::Solid);
            let w = linewidth_col
                .and_then(|c| scales.map_linewidth(&c[start]))
                .unwrap_or(self.edge_width)
                * k;
            let a = alpha_col
                .and_then(|c| scales.map_alpha(&c[start]).or_else(|| c[start].as_f64()))
                .filter(|a| a.is_finite())
                .unwrap_or(1.0);
            let (color, alpha, width) = match (lit, any_lit) {
                (true, _) => (self.highlight_color, a, 2.0 * w),
                (false, true) => (base, 0.3 * a, w),
                (false, false) => (base, a, w),
            };
            let head = arrow()
                .kind(ArrowType::Closed)
                .length(if lit { 8.5 } else { 7.0 } * k);
            let (f, t) = (super::tip_value(&from[start]), super::tip_value(&to[start]));
            super::set_mark(
                backend,
                Some(format!("{f} → {t}")),
                Some(f.clone()),
                Some(f),
                None,
            );
            backend.draw_line(
                &pts,
                &LineStyle {
                    color,
                    alpha,
                    width,
                    linetype,
                    ..Default::default()
                },
            )?;
            let hs = heads(&pts, &head, width);
            draw_heads(backend, &hs, &head, color, alpha, width)?;
            backend.set_mark_part(None);
        }

        let family = super::resolve_font_family("", theme);
        let text = |size: f64, color, anchor, face| TextStyle {
            color,
            size,
            anchor,
            angle: 0.0,
            family: family.clone(),
            face,
            bg_colour: None,
            bg_r: 0.0,
        };
        // edge labels over the edges, on a halo, under the boxes
        for (label, (lx, ly)) in edge_labels {
            backend.draw_text(
                &label,
                (lx, ly + 0.36 * STATE_PX * k),
                &TextStyle {
                    bg_colour: Some(self.fill),
                    bg_r: 2.0 * k,
                    ..text(
                        STATE_PX * k,
                        self.stroke,
                        TextAnchor::Middle,
                        FontFace::Plain,
                    )
                },
            )?;
        }
        let states = self.beliefs();
        let attrs = self.attrs();
        for i in (0..data.nrows()).filter(|&i| is(i, "node")) {
            let (Some(x), Some(y), Some(w), Some(h)) = (
                xc[i].as_f64(),
                yc[i].as_f64(),
                wc[i].as_f64(),
                hc[i].as_f64(),
            ) else {
                continue;
            };
            let (a, b) = (px(x - w / 2.0, y + h / 2.0), px(x + w / 2.0, y - h / 2.0));
            let name = super::tip_value(&node[i]);
            let attr = attrs.get(&name).cloned().unwrap_or_default();
            // a diamond holds its label alone
            let rows = match attr.shape {
                DagShape::Diamond => &[][..],
                _ => states.get(&name).map(Vec::as_slice).unwrap_or(&[]),
            };
            let tip = if rows.is_empty() {
                name.clone()
            } else {
                let parts: Vec<String> = rows
                    .iter()
                    .map(|r| format!("{} {}", r.state, percent(r.p)))
                    .collect();
                format!("{name}: {}", parts.join(", "))
            };
            super::set_mark(
                backend,
                Some(tip),
                Some(name.clone()),
                Some(name.clone()),
                None,
            );
            let (l, t, r, btm) = (a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1));
            let diamond = |grow: f64| {
                let (cx, cy) = ((l + r) / 2.0, (t + btm) / 2.0);
                [
                    (cx, t - grow),
                    (r + grow, cy),
                    (cx, btm + grow),
                    (l - grow, cy),
                ]
            };
            let corner = match attr.shape {
                DagShape::Rect => 0.0,
                _ => 6.0 * k,
            };
            if self.marked.contains(&name) {
                let ring = RectStyle {
                    fill: None,
                    stroke: Some(self.highlight_color),
                    stroke_width: 2.0 * k,
                    alpha: 1.0,
                    corner_radius: corner + 4.0 * k,
                    ..Default::default()
                };
                match attr.shape {
                    DagShape::Diamond => backend.draw_polygon(&diamond(6.0 * k), &ring)?,
                    _ => {
                        let g = 4.0 * k;
                        backend.draw_rect((l - g, t - g), (r + g, btm + g), &ring)?
                    }
                }
            }
            let body = RectStyle {
                fill: Some(attr.fill.unwrap_or(self.fill)),
                stroke: Some(self.stroke),
                stroke_width: 1.2 * k,
                alpha: 1.0,
                corner_radius: corner,
                ..Default::default()
            };
            match attr.shape {
                DagShape::Diamond => backend.draw_polygon(&diamond(0.0), &body)?,
                _ => backend.draw_rect((l, t), (r, btm), &body)?,
            }
            if attr.shape == DagShape::Double {
                let g = 3.0 * k;
                backend.draw_rect(
                    (l + g, t + g),
                    (r - g, btm - g),
                    &RectStyle {
                        fill: None,
                        corner_radius: (corner - g).max(0.0),
                        ..body
                    },
                )?;
            }
            let c = px(x, y);
            let (left, top) = (a.0.min(b.0), a.1.min(b.1));
            // the name: centred in a plain box, in the header above states
            let name_y = if rows.is_empty() {
                c.1
            } else {
                top + HEADER_H / 2.0 * k
            };
            backend.draw_text(
                &name,
                (c.0, name_y + 0.36 * DAG_LABEL_PX * k),
                &text(
                    DAG_LABEL_PX * k,
                    self.label_color,
                    TextAnchor::Middle,
                    FontFace::Bold,
                ),
            )?;
            if rows.is_empty() {
                continue;
            }
            let rule = top + (HEADER_H - 2.0) * k;
            backend.draw_line(
                &[(left + 1.0, rule), (a.0.max(b.0) - 1.0, rule)],
                &LineStyle {
                    color: self.stroke,
                    alpha: 0.35,
                    width: 0.8 * k,
                    linetype: Linetype::Solid,
                    ..Default::default()
                },
            )?;
            // a row: name, the reference's faint bar and tick, the bar, the share
            let names = state_names_w(rows);
            let bx = left + (DAG_PAD_X + names + STATE_GAP) * k;
            let bw = ((w - 2.0 * DAG_PAD_X - names - 2.0 * STATE_GAP - STATE_TEXT_W)
                .clamp(16.0, STATE_BAR_W))
                * k;
            for (j, r) in rows.iter().enumerate() {
                let cy = top + (HEADER_H + STATE_H * (j as f64 + 0.5)) * k;
                let base = cy + 0.36 * STATE_PX * k;
                backend.draw_text(
                    &r.state,
                    (left + DAG_PAD_X * k, base),
                    &text(
                        STATE_PX * k,
                        self.label_color,
                        TextAnchor::Start,
                        FontFace::Plain,
                    ),
                )?;
                if let Some(q) = r.reference {
                    let end = bx + bw * q.clamp(0.0, 1.0);
                    let faint = RectStyle {
                        fill: Some(self.stroke),
                        stroke: None,
                        stroke_width: 0.0,
                        alpha: 0.25,
                        ..Default::default()
                    };
                    backend.draw_rect((bx, cy - 5.0 * k), (end, cy + 5.0 * k), &faint)?;
                    backend.draw_rect(
                        (end - 0.75 * k, cy - 6.0 * k),
                        (end + 0.75 * k, cy + 6.0 * k),
                        &RectStyle {
                            alpha: 0.9,
                            ..faint
                        },
                    )?;
                }
                backend.draw_rect(
                    (bx, cy - 3.5 * k),
                    (bx + bw * r.p.clamp(0.0, 1.0), cy + 3.5 * k),
                    &RectStyle {
                        fill: Some(self.bar_color),
                        stroke: None,
                        stroke_width: 0.0,
                        alpha: 1.0,
                        ..Default::default()
                    },
                )?;
                backend.draw_text(
                    &percent(r.p),
                    (bx + bw + STATE_GAP * k, base),
                    &text(
                        STATE_PX * k,
                        self.stroke,
                        TextAnchor::Start,
                        FontFace::Plain,
                    ),
                )?;
            }
        }
        super::clear_mark(backend);
        Ok(())
    }

    fn required_aes(&self) -> Vec<Aesthetic> {
        vec![Aesthetic::From, Aesthetic::To]
    }

    fn default_stat(&self) -> Box<dyn Stat> {
        Box::new(StatDag {
            direction: self.direction,
            beliefs: self.beliefs(),
            attrs: self.attrs(),
        })
    }

    fn default_position(&self) -> Box<dyn Position> {
        Box::new(PositionIdentity)
    }

    fn default_params(&self) -> GeomParams {
        GeomParams::default()
    }

    fn name(&self) -> &str {
        "dag"
    }

    fn apply_element_geom(&mut self, el: &crate::theme::elements::ElementGeom) {
        if let Some(ink) = el.ink {
            self.label_color = ink;
        }
    }

    fn set_series_color(&mut self, color: (u8, u8, u8)) {
        self.stroke = color;
    }
}
