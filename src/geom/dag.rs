//! Directed acyclic graph: `geom_dag`. Nodes from an edge list laid out in
//! layers by [`StatDag`] (top to bottom by default); nodes as rounded boxes
//! with their name, edges as lines (through bends for edges that skip a
//! layer) with an arrowhead at the child. A cycle is an error naming it.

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
use crate::stat::dag::{StatDag, DAG_LABEL_PX};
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
        }
    }
}

impl GeomDag {
    /// Layers left to right.
    pub fn left_right(mut self) -> Self {
        self.direction = Direction::LeftRight;
        self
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
        let width = self.edge_width * k;
        let head = arrow().kind(ArrowType::Closed).length(7.0 * k);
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
            if pts.len() < 2 {
                continue;
            }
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
                    color: self.edge_color,
                    alpha: 1.0,
                    width,
                    linetype: Linetype::Solid,
                    ..Default::default()
                },
            )?;
            let hs = heads(&pts, &head, width);
            draw_heads(backend, &hs, &head, self.edge_color, 1.0, width)?;
            backend.set_mark_part(None);
        }

        let family = super::resolve_font_family("", theme);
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
            super::set_mark(
                backend,
                Some(name.clone()),
                Some(name.clone()),
                Some(name.clone()),
                None,
            );
            backend.draw_rect(
                (a.0.min(b.0), a.1.min(b.1)),
                (a.0.max(b.0), a.1.max(b.1)),
                &RectStyle {
                    fill: Some(self.fill),
                    stroke: Some(self.stroke),
                    stroke_width: 1.2 * k,
                    alpha: 1.0,
                    corner_radius: 6.0 * k,
                    ..Default::default()
                },
            )?;
            let c = px(x, y);
            backend.draw_text(
                &name,
                (c.0, c.1 + 0.36 * DAG_LABEL_PX * k),
                &TextStyle {
                    color: self.label_color,
                    size: DAG_LABEL_PX * k,
                    anchor: TextAnchor::Middle,
                    angle: 0.0,
                    family: family.clone(),
                    face: FontFace::Bold,
                    bg_colour: None,
                    bg_r: 0.0,
                },
            )?;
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
