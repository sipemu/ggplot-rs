//! `StatDag`: layered layout of a directed acyclic graph.
//!
//! Input: an edge list (`from` → `to`; repeated pairs kept once, self-loops
//! dropped). Nodes are boxes sized to their label and laid out in layers by
//! [`graph_layout::layered`](crate::graph_layout::layered) (longest-path
//! ranks, barycenter crossing reduction, edges through dummy points), top to
//! bottom or left to right.
//!
//! With a nodes table (`GeomDag::nodes`, keyed by `id`), a node's box also
//! holds one row per state (`state`, `value`, optional `ref`: Netica / GeNIe
//! belief bars); `shape`, `fill` and `rank` set its mark, its fill and a
//! pinned layer ([`node_attrs`]); a node only the table names is drawn on
//! its own.
//!
//! Mapped `color`, `linetype`, `linewidth` and `alpha` style an edge (from
//! its first row), e.g. a learned graph's edges by their status against a
//! reference (`match`, `extra`, `missing`, `reversed`).
//!
//! A mapped `label` names an edge (from its first row; the layout leaves
//! room for it between layers).
//!
//! A mapped `highlight` marks an edge as on a highlighted path (any of its
//! rows truthy, see [`truthy`]).
//!
//! Output, in the layout's units (px at size 1, y up): one row per node
//! (`part = "node"`, centre `x`/`y`, box `width`/`height`, `node`, `layer`),
//! then one row per edge point (`part = "edge"`, `x`/`y`, `edge` = the
//! edge's number, `from`, `to`, `highlight` true/false), plus constant `xmin`/`xmax`/`ymin`/`ymax`
//! framing the layout and `cycle`: empty, or one cycle of the input
//! (`a → b → a`), which the geom reports as an error.

use std::collections::HashMap;

use crate::aes::Aesthetic;
use crate::data::{DataFrame, Value};
use crate::graph_layout::{layered, Direction, GraphEdge, GraphNode, LayeredParams};
use crate::scale::ScaleSet;

use super::Stat;

/// A node label's text size (px) at size 1, and the box padding around it.
pub(crate) const DAG_LABEL_PX: f64 = 13.0;
const PAD_X: f64 = 10.0;
const BOX_H: f64 = 30.0;
const MIN_W: f64 = 36.0;

/// A state row's text size, height, bar length, the room for its
/// probability ("100%"), the gap around the bar and the widest state name
/// (px), and the header (the node's name) above the rows.
pub(crate) const STATE_PX: f64 = 11.0;
pub(crate) const STATE_H: f64 = 15.0;
pub(crate) const STATE_BAR_W: f64 = 64.0;
pub(crate) const STATE_TEXT_W: f64 = 30.0;
pub(crate) const STATE_GAP: f64 = 6.0;
pub(crate) const STATE_NAME_MAX: f64 = 84.0;
pub(crate) const HEADER_H: f64 = 26.0;
const ROWS_PAD: f64 = 6.0;
pub(crate) const DAG_PAD_X: f64 = PAD_X;

/// A node's mark: a rounded box (the default), a box with square corners
/// (`rect`, a decision), a diamond (`diamond`, a utility) or a box with a
/// second outline inside (`double`, a deterministic node).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DagShape {
    #[default]
    Box,
    Rect,
    Diamond,
    Double,
}

impl DagShape {
    /// The shape a nodes table names (any case), `None` for an unknown name.
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s.trim().to_ascii_lowercase().as_str() {
            "box" | "" => DagShape::Box,
            "rect" | "rectangle" | "decision" => DagShape::Rect,
            "diamond" | "utility" => DagShape::Diamond,
            "double" | "deterministic" => DagShape::Double,
            _ => return None,
        })
    }
}

/// A node's attributes from a nodes table: its mark, its fill (a `#RRGGBB`
/// or `#RGB` colour) and a pinned layer (0 is the first).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NodeAttr {
    pub shape: DagShape,
    pub fill: Option<(u8, u8, u8)>,
    pub rank: Option<f64>,
}

/// Each node's attributes in a nodes table (`id` plus any of `shape`,
/// `fill`, `rank`), in the order the ids first appear; per column, a node's
/// first value that is set (empty text is unset; an unknown shape, a colour that isn't hex or a
/// negative rank is ignored).
pub fn node_attrs(nodes: &DataFrame) -> indexmap::IndexMap<String, NodeAttr> {
    let mut out: indexmap::IndexMap<String, NodeAttr> = indexmap::IndexMap::new();
    let Some(id) = nodes.column("id") else {
        return out;
    };
    let (shape, fill, rank) = (
        nodes.column("shape"),
        nodes.column("fill"),
        nodes.column("rank"),
    );
    // per node: which columns are set already
    let mut set: HashMap<String, [bool; 3]> = HashMap::new();
    for i in 0..nodes.nrows() {
        if id[i].is_na() {
            continue;
        }
        let key = id[i].key_str().into_owned();
        let a = out.entry(key.clone()).or_default();
        let done = set.entry(key).or_default();
        let set_text = |v: &&Value| !v.is_na() && !v.key_str().trim().is_empty();
        if let Some(v) = shape.map(|c| &c[i]).filter(|v| set_text(v) && !done[0]) {
            if let Some(sh) = DagShape::parse(&v.key_str()) {
                a.shape = sh;
                done[0] = true;
            }
        }
        if let Some(v) = fill.map(|c| &c[i]).filter(|v| set_text(v) && !done[1]) {
            if let Some(rgb) = crate::scale::identity::parse_hex(v.key_str().trim()) {
                a.fill = Some(rgb);
                done[1] = true;
            }
        }
        if let Some(r) = rank
            .and_then(|c| c[i].as_f64())
            .filter(|r| r.is_finite() && *r >= 0.0 && !done[2])
        {
            a.rank = Some(r.round());
            done[2] = true;
        }
    }
    out
}

/// One state of a node: its share of the node's values, and of its
/// reference values (e.g. a prior) when the table has a `ref` column.
#[derive(Clone, Debug, PartialEq)]
pub struct Belief {
    pub state: String,
    pub p: f64,
    pub reference: Option<f64>,
}

/// The states per node id of a nodes table (`id`, `state`, `value`,
/// optional `ref`), in the order they first appear; each node's values (and
/// references) normalised to sum to 1. Rows without an id or state, or with
/// a value that is missing, negative or not finite, are skipped.
pub fn beliefs(nodes: &DataFrame) -> indexmap::IndexMap<String, Vec<Belief>> {
    let mut out: indexmap::IndexMap<String, Vec<Belief>> = indexmap::IndexMap::new();
    let (Some(id), Some(state), Some(value)) = (
        nodes.column("id"),
        nodes.column("state"),
        nodes.column("value"),
    ) else {
        return out;
    };
    let refs = nodes.column("ref");
    let ok = |v: &Value| v.as_f64().filter(|x| x.is_finite() && *x >= 0.0);
    for i in 0..nodes.nrows() {
        if id[i].is_na() || state[i].is_na() {
            continue;
        }
        let Some(p) = ok(&value[i]) else {
            continue;
        };
        out.entry(id[i].key_str().into_owned())
            .or_default()
            .push(Belief {
                state: state[i].key_str().into_owned(),
                p,
                reference: refs.and_then(|r| ok(&r[i])),
            });
    }
    for rows in out.values_mut() {
        let sum: f64 = rows.iter().map(|r| r.p).sum();
        let rsum: f64 = rows.iter().filter_map(|r| r.reference).sum();
        for r in rows.iter_mut() {
            r.p = if sum > 0.0 { r.p / sum } else { 0.0 };
            r.reference = r.reference.map(|q| if rsum > 0.0 { q / rsum } else { 0.0 });
        }
    }
    out
}

/// The width (px) of a node's state-name column.
pub(crate) fn state_names_w(rows: &[Belief]) -> f64 {
    rows.iter()
        .map(|r| crate::graph::text_w(&r.state, STATE_PX, false))
        .fold(0.0, f64::max)
        .min(STATE_NAME_MAX)
}

/// A node box's size (px) for its label, its state rows and its shape (a
/// diamond holds its label alone, in a box half as large again; a double
/// box is a little larger for its inner outline).
pub(crate) fn belief_box(label: &str, rows: &[Belief], shape: DagShape) -> (f64, f64) {
    let (w, h) = dag_box(label);
    if shape == DagShape::Diamond {
        return (w * 1.5, h * 1.5);
    }
    // room for the inner outline
    let (w, h) = match shape {
        DagShape::Double => (w + 8.0, h + 6.0),
        _ => (w, h),
    };
    if rows.is_empty() {
        return (w, h);
    }
    let row_w = 2.0 * PAD_X + state_names_w(rows) + 2.0 * STATE_GAP + STATE_BAR_W + STATE_TEXT_W;
    (
        w.max(row_w),
        HEADER_H + STATE_H * rows.len() as f64 + ROWS_PAD,
    )
}

/// Layered DAG layout stat behind [`GeomDag`](crate::geom::dag::GeomDag).
#[derive(Clone, Debug)]
pub struct StatDag {
    pub direction: Direction,
    /// Each node's states ([`beliefs`]): its box grows a row per state.
    pub beliefs: indexmap::IndexMap<String, Vec<Belief>>,
    /// Each node's mark and pinned layer ([`node_attrs`]).
    pub attrs: indexmap::IndexMap<String, NodeAttr>,
}

impl Default for StatDag {
    /// Top to bottom: parents above their children.
    fn default() -> Self {
        StatDag {
            direction: Direction::TopBottom,
            beliefs: Default::default(),
            attrs: Default::default(),
        }
    }
}

/// One cycle of the graph, as node indices from a node back to itself, or
/// `None` when it is acyclic. Depth-first in input order (deterministic).
pub(crate) fn find_cycle(n: usize, edges: &[(usize, usize)]) -> Option<Vec<usize>> {
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); n];
    for &(a, b) in edges {
        out[a].push(b);
    }
    // 0 unvisited, 1 on the stack, 2 done
    let mut state = vec![0u8; n];
    for start in 0..n {
        if state[start] != 0 {
            continue;
        }
        // (node, next child index)
        let mut stack: Vec<(usize, usize)> = vec![(start, 0)];
        state[start] = 1;
        while let Some(&mut (v, ref mut k)) = stack.last_mut() {
            if let Some(&w) = out[v].get(*k) {
                *k += 1;
                match state[w] {
                    0 => {
                        state[w] = 1;
                        stack.push((w, 0));
                    }
                    1 => {
                        let from = stack.iter().position(|&(u, _)| u == w).unwrap_or(0);
                        let mut cycle: Vec<usize> = stack[from..].iter().map(|&(u, _)| u).collect();
                        cycle.push(w);
                        return Some(cycle);
                    }
                    _ => {}
                }
            } else {
                state[v] = 2;
                stack.pop();
            }
        }
    }
    None
}

/// The edge aesthetics carried to the geom, an edge's from its first row.
const STYLE: [&str; 4] = ["color", "linetype", "linewidth", "alpha"];

/// A highlight flag: true, a non-zero number, or any text but `""`, `false`,
/// `no`, `0` (in any case); missing is false.
pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Bool(b) => *b,
        Value::Na => false,
        Value::Float(f) => *f != 0.0 && !f.is_nan(),
        Value::Integer(i) => *i != 0,
        other => {
            let s = other.key_str();
            let s = s.trim();
            !(s.is_empty()
                || s.eq_ignore_ascii_case("false")
                || s.eq_ignore_ascii_case("no")
                || s == "0")
        }
    }
}

/// A node box's size (px) for its label.
pub(crate) fn dag_box(label: &str) -> (f64, f64) {
    let w = crate::graph::text_w(label, DAG_LABEL_PX, true) + 2.0 * PAD_X;
    (w.max(MIN_W), BOX_H)
}

impl Stat for StatDag {
    fn compute_group(&self, data: &DataFrame, _scales: &ScaleSet) -> DataFrame {
        let (Some(from), Some(to)) = (data.column("from"), data.column("to")) else {
            return DataFrame::new();
        };
        let mut index: HashMap<String, usize> = HashMap::new();
        let mut names: Vec<String> = Vec::new();
        let mut id = |v: &Value| -> Option<usize> {
            if v.is_na() {
                return None;
            }
            let key = v.key_str().into_owned();
            Some(*index.entry(key.clone()).or_insert_with(|| {
                names.push(key);
                names.len() - 1
            }))
        };
        let flag = data.column("highlight");
        // edge → (on a highlighted path, its first row)
        let mut pairs: indexmap::IndexMap<(usize, usize), (bool, usize)> =
            indexmap::IndexMap::new();
        for i in 0..data.nrows() {
            // both ends get a node, even on a self-loop
            let (a, b) = (id(&from[i]), id(&to[i]));
            if let (Some(a), Some(b)) = (a, b) {
                if a != b {
                    let on = flag.is_some_and(|f| truthy(&f[i]));
                    pairs.entry((a, b)).or_insert((false, i)).0 |= on;
                }
            }
        }
        // nodes only the nodes table names stand on their own
        for name in self.beliefs.keys().chain(self.attrs.keys()) {
            id(&Value::Str(name.clone()));
        }
        let n = names.len();
        if n == 0 {
            return DataFrame::new();
        }
        let lit: Vec<bool> = pairs.values().map(|v| v.0).collect();
        let first: Vec<usize> = pairs.values().map(|v| v.1).collect();
        let edges: Vec<(usize, usize)> = pairs.into_keys().collect();
        let cycle = find_cycle(n, &edges)
            .map(|c| {
                c.iter()
                    .map(|&i| names[i].as_str())
                    .collect::<Vec<_>>()
                    .join(" → ")
            })
            .unwrap_or_default();

        let gnodes: Vec<GraphNode> = names
            .iter()
            .map(|name| {
                let rows = self.beliefs.get(name).map(Vec::as_slice).unwrap_or(&[]);
                let attr = self.attrs.get(name).cloned().unwrap_or_default();
                let (w, h) = belief_box(name, rows, attr.shape);
                GraphNode {
                    w,
                    h,
                    pin: (attr.rank, None),
                    ..Default::default()
                }
            })
            .collect();
        // an edge's label (from its first row): room for it between layers
        let label_col = data.column("label");
        let labels: Vec<Option<String>> = first
            .iter()
            .map(|&r| {
                label_col
                    .map(|c| &c[r])
                    .filter(|v| !v.is_na())
                    .map(|v| v.key_str().trim().to_string())
                    .filter(|t| !t.is_empty())
            })
            .collect();
        let gedges: Vec<GraphEdge> = edges
            .iter()
            .zip(&labels)
            .map(|(&(from, to), label)| GraphEdge {
                from,
                to,
                label_w: label.as_deref().map(crate::graph::edge_label_width),
            })
            .collect();
        let layout = layered(
            &gnodes,
            &gedges,
            &LayeredParams {
                direction: self.direction,
                ..Default::default()
            },
        );
        // layout y runs down; the plot's runs up
        let flip = |y: f64| layout.h - y;

        let s = |x: &str| Value::Str(x.to_string());
        let f = Value::Float;
        let mut cols: Vec<(&str, Vec<Value>)> = [
            "part",
            "x",
            "y",
            "width",
            "height",
            "node",
            "layer",
            "edge",
            "from",
            "to",
            "highlight",
        ]
        .into_iter()
        .map(|c| (c, Vec::new()))
        .collect();
        let mut push = |row: [Value; 11]| {
            for (c, v) in cols.iter_mut().zip(row) {
                c.1.push(v);
            }
        };
        for (i, p) in layout.nodes.iter().enumerate() {
            push([
                s("node"),
                f(p.cx),
                f(flip(p.cy)),
                f(p.w),
                f(p.h),
                s(&names[i]),
                Value::Integer(p.layer as i64),
                Value::Na,
                s(&names[i]),
                s(&names[i]),
                Value::Na,
            ]);
        }
        for (e, (&(a, b), pts)) in edges.iter().zip(&layout.edges).enumerate() {
            for &(x, y) in pts {
                push([
                    s("edge"),
                    f(x),
                    f(flip(y)),
                    Value::Na,
                    Value::Na,
                    s(&names[a]),
                    Value::Na,
                    Value::Integer(e as i64),
                    s(&names[a]),
                    s(&names[b]),
                    Value::Bool(lit[e]),
                ]);
            }
        }
        let rows = cols[0].1.len();
        let mut out = DataFrame::new();
        for (c, v) in cols {
            out.add_column(c.into(), v);
        }
        // an edge's style aesthetics, from its first row; node rows repeat
        // the first edge's value, so they add no level (no `NA` in a legend)
        for c in STYLE {
            let (Some(col), Some(&f0)) = (data.column(c), first.first()) else {
                continue;
            };
            let mut v = vec![col[f0].clone(); layout.nodes.len()];
            for (e, pts) in layout.edges.iter().enumerate() {
                v.extend(std::iter::repeat_n(col[first[e]].clone(), pts.len()));
            }
            out.add_column(c.into(), v);
        }
        if label_col.is_some() {
            let mut v = vec![Value::Na; layout.nodes.len()];
            for (label, pts) in labels.iter().zip(&layout.edges) {
                let l = label.clone().map(Value::Str).unwrap_or(Value::Na);
                v.extend(std::iter::repeat_n(l, pts.len()));
            }
            out.add_column("label".into(), v);
        }
        for (c, v) in [
            ("xmin", 0.0),
            ("xmax", layout.w),
            ("ymin", 0.0),
            ("ymax", layout.h),
        ] {
            out.add_column(c.into(), vec![Value::Float(v); rows]);
        }
        out.add_column("cycle".into(), vec![Value::Str(cycle); rows]);
        out
    }

    fn required_aes(&self) -> Vec<Aesthetic> {
        vec![Aesthetic::From, Aesthetic::To]
    }

    /// The layout needs every edge of the panel at once.
    fn panelwise(&self) -> bool {
        true
    }

    fn name(&self) -> &str {
        "dag"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edges(pairs: &[(&str, &str)]) -> DataFrame {
        let mut d = DataFrame::new();
        let s = |v: Vec<&str>| v.into_iter().map(|x| Value::Str(x.to_string())).collect();
        d.add_column("from".into(), s(pairs.iter().map(|p| p.0).collect()));
        d.add_column("to".into(), s(pairs.iter().map(|p| p.1).collect()));
        d
    }

    fn node_rows(out: &DataFrame) -> HashMap<String, (f64, f64, i64)> {
        let part = out.column("part").unwrap();
        (0..out.nrows())
            .filter(|&i| part[i].key_str() == "node")
            .map(|i| {
                let g = |c: &str| out.column(c).unwrap()[i].clone();
                (
                    g("node").key_str().into_owned(),
                    (
                        g("x").as_f64().unwrap(),
                        g("y").as_f64().unwrap(),
                        g("layer").as_f64().unwrap() as i64,
                    ),
                )
            })
            .collect()
    }

    #[test]
    fn parents_sit_above_children_top_to_bottom() {
        let d = edges(&[
            ("a", "b"),
            ("a", "c"),
            ("b", "d"),
            ("c", "d"),
            ("a", "d"),
            ("a", "b"),
        ]);
        let out = StatDag {
            direction: Direction::TopBottom,
            ..Default::default()
        }
        .compute_group(&d, &ScaleSet::new());
        let nodes = node_rows(&out);
        assert_eq!(nodes.len(), 4);
        assert!(nodes["a"].1 > nodes["b"].1 && nodes["b"].1 > nodes["d"].1);
        assert_eq!(
            (nodes["a"].2, nodes["b"].2, nodes["d"].2),
            (0, 1, 2),
            "longest-path layers"
        );
        // five distinct edges (the repeat is dropped)
        let edge = out.column("edge").unwrap();
        let ids: std::collections::BTreeSet<i64> = edge
            .iter()
            .filter_map(|v| v.as_f64())
            .map(|v| v as i64)
            .collect();
        assert_eq!(ids.len(), 5);
        assert!(out.column("cycle").unwrap()[0].key_str().is_empty());
    }

    #[test]
    fn left_to_right_runs_along_x() {
        let d = edges(&[("a", "b"), ("b", "c")]);
        let out = StatDag {
            direction: Direction::LeftRight,
            ..Default::default()
        }
        .compute_group(&d, &ScaleSet::new());
        let nodes = node_rows(&out);
        assert!(nodes["a"].0 < nodes["b"].0 && nodes["b"].0 < nodes["c"].0);
    }

    #[test]
    fn beliefs_are_normalised_and_size_the_box() {
        let mut t = DataFrame::new();
        let s = |v: &[&str]| v.iter().map(|x| Value::Str(x.to_string())).collect();
        t.add_column("id".into(), s(&["rain", "rain", "sun", "sun", "sun"]));
        t.add_column("state".into(), s(&["yes", "no", "a", "b", "c"]));
        t.add_column(
            "value".into(),
            [30.0, 70.0, 1.0, 1.0, f64::NAN]
                .into_iter()
                .map(Value::Float)
                .collect(),
        );
        t.add_column(
            "ref".into(),
            vec![
                Value::Float(1.0),
                Value::Float(3.0),
                Value::Na,
                Value::Na,
                Value::Na,
            ],
        );
        let b = beliefs(&t);
        assert_eq!(b.keys().collect::<Vec<_>>(), ["rain", "sun"]);
        assert_eq!(b["rain"][0].p, 0.3);
        assert_eq!(b["rain"][1].reference, Some(0.75));
        assert_eq!(b["sun"].len(), 2, "the NaN row is skipped");
        assert_eq!(b["sun"][0].p, 0.5);

        let out = StatDag {
            beliefs: b,
            ..Default::default()
        }
        .compute_group(&edges(&[("rain", "wet")]), &ScaleSet::new());
        let nodes = node_rows(&out);
        assert_eq!(nodes.len(), 3, "sun, only in the nodes table, is drawn too");
        let height = |name: &str| {
            let i = (0..out.nrows())
                .find(|&i| out.column("node").unwrap()[i].key_str() == name)
                .unwrap();
            out.column("height").unwrap()[i].as_f64().unwrap()
        };
        assert_eq!(height("rain"), HEADER_H + 2.0 * STATE_H + ROWS_PAD);
        assert_eq!(height("wet"), BOX_H);
    }

    #[test]
    fn highlight_flags_edges() {
        assert!(truthy(&Value::Bool(true)) && truthy(&Value::Float(2.0)));
        assert!(truthy(&Value::Str("back-door".into())));
        for v in ["", "No", "FALSE", "0"] {
            assert!(!truthy(&Value::Str(v.into())), "{v}");
        }
        assert!(!truthy(&Value::Na) && !truthy(&Value::Integer(0)));
        let mut d = edges(&[("z", "x"), ("z", "y"), ("x", "y"), ("z", "x")]);
        d.add_column(
            "highlight".into(),
            vec![
                Value::Bool(false),
                Value::Bool(true),
                Value::Na,
                Value::Bool(true),
            ],
        );
        let out = StatDag::default().compute_group(&d, &ScaleSet::new());
        let (from, to, hl) = (
            out.column("from").unwrap(),
            out.column("to").unwrap(),
            out.column("highlight").unwrap(),
        );
        let lit: std::collections::BTreeSet<(String, String)> = (0..out.nrows())
            .filter(|&i| matches!(hl[i], Value::Bool(true)))
            .map(|i| (from[i].key_str().into_owned(), to[i].key_str().into_owned()))
            .collect();
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        // z → x: one of its two rows is highlighted
        assert_eq!(lit, [pair("z", "x"), pair("z", "y")].into_iter().collect());
    }

    #[test]
    fn edge_style_comes_from_its_first_row() {
        let mut d = edges(&[("a", "b"), ("b", "c"), ("a", "b")]);
        let s = |v: &[&str]| v.iter().map(|x| Value::Str(x.to_string())).collect();
        d.add_column("color".into(), s(&["match", "extra", "missing"]));
        let out = StatDag::default().compute_group(&d, &ScaleSet::new());
        let (part, to, color) = (
            out.column("part").unwrap(),
            out.column("to").unwrap(),
            out.column("color").unwrap(),
        );
        for i in 0..out.nrows() {
            let want = match (part[i].key_str().as_ref(), to[i].key_str().as_ref()) {
                ("node", _) | (_, "b") => "match",
                _ => "extra",
            };
            assert_eq!(want, color[i].key_str());
        }
        assert!(out.column("linetype").is_none(), "unmapped: not added");
    }

    #[test]
    fn node_attributes_shape_fill_and_rank() {
        let mut t = DataFrame::new();
        let s = |v: &[&str]| v.iter().map(|x| Value::Str(x.to_string())).collect();
        t.add_column("id".into(), s(&["d", "d", "u", "x"]));
        t.add_column("shape".into(), s(&["", "Decision", "diamond", "blob"]));
        t.add_column("fill".into(), s(&["red", "#fee", "#2563eb", ""]));
        t.add_column(
            "rank".into(),
            vec![Value::Na, Value::Float(2.0), Value::Float(-1.0), Value::Na],
        );
        let a = node_attrs(&t);
        assert_eq!(a["d"].shape, DagShape::Rect, "\"\" is unset");
        assert_eq!(
            a["d"].fill,
            Some((255, 238, 238)),
            "named colours are skipped"
        );
        assert_eq!(a["d"].rank, Some(2.0));
        assert_eq!((a["u"].shape, a["u"].rank), (DagShape::Diamond, None));
        assert_eq!(a["x"], NodeAttr::default(), "unknown shape ignored");

        let out = StatDag {
            attrs: a,
            ..Default::default()
        }
        .compute_group(&edges(&[("a", "b")]), &ScaleSet::new());
        let nodes = node_rows(&out);
        assert_eq!(nodes.len(), 5, "d, u, x only in the table are drawn too");
        assert_eq!(nodes["d"].2, 2, "pinned layer");
    }

    #[test]
    fn edge_labels_come_from_the_first_row_and_widen_the_gap() {
        let mut d = edges(&[("a", "b"), ("a", "b"), ("b", "c")]);
        d.add_column(
            "label".into(),
            vec![
                Value::Str("causes".into()),
                Value::Str("x".into()),
                Value::Na,
            ],
        );
        let lr = |d: &DataFrame| {
            StatDag {
                direction: Direction::LeftRight,
                ..Default::default()
            }
            .compute_group(d, &ScaleSet::new())
        };
        let out = lr(&d);
        let (part, to, label) = (
            out.column("part").unwrap(),
            out.column("to").unwrap(),
            out.column("label").unwrap(),
        );
        for i in 0..out.nrows() {
            let want = (part[i].key_str() == "edge" && to[i].key_str() == "b").then_some("causes");
            assert_eq!(
                want,
                (!label[i].is_na()).then(|| label[i].key_str()).as_deref()
            );
        }
        let width = |o: &DataFrame| o.column("xmax").unwrap()[0].as_f64().unwrap();
        let long = {
            let mut d = edges(&[("a", "b"), ("b", "c")]);
            d.add_column(
                "label".into(),
                vec![Value::Str("a rather long edge label".into()), Value::Na],
            );
            d
        };
        assert!(width(&lr(&long)) > width(&lr(&edges(&[("a", "b"), ("b", "c")]))));
    }

    #[test]
    fn a_cycle_is_named() {
        assert_eq!(find_cycle(3, &[(0, 1), (1, 2)]), None);
        assert_eq!(
            find_cycle(4, &[(0, 1), (1, 2), (2, 3), (3, 1)]),
            Some(vec![1, 2, 3, 1])
        );
        let out = StatDag::default().compute_group(
            &edges(&[("rain", "wet"), ("wet", "slip"), ("slip", "rain")]),
            &ScaleSet::new(),
        );
        assert_eq!(
            out.column("cycle").unwrap()[0].key_str(),
            "rain → wet → slip → rain"
        );
    }
}
