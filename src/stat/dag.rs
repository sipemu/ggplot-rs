//! `StatDag`: layered layout of a directed acyclic graph.
//!
//! Input: an edge list (`from` → `to`; repeated pairs kept once, self-loops
//! dropped). Nodes are boxes sized to their label and laid out in layers by
//! [`graph_layout::layered`](crate::graph_layout::layered) (longest-path
//! ranks, barycenter crossing reduction, edges through dummy points), top to
//! bottom or left to right.
//!
//! Output, in the layout's units (px at size 1, y up): one row per node
//! (`part = "node"`, centre `x`/`y`, box `width`/`height`, `node`, `layer`),
//! then one row per edge point (`part = "edge"`, `x`/`y`, `edge` = the
//! edge's number, `from`, `to`), plus constant `xmin`/`xmax`/`ymin`/`ymax`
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

/// Layered DAG layout stat behind [`GeomDag`](crate::geom::dag::GeomDag).
#[derive(Clone, Debug)]
pub struct StatDag {
    pub direction: Direction,
}

impl Default for StatDag {
    /// Top to bottom: parents above their children.
    fn default() -> Self {
        StatDag {
            direction: Direction::TopBottom,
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
        let mut pairs: indexmap::IndexSet<(usize, usize)> = indexmap::IndexSet::new();
        for i in 0..data.nrows() {
            // both ends get a node, even on a self-loop
            let (a, b) = (id(&from[i]), id(&to[i]));
            if let (Some(a), Some(b)) = (a, b) {
                if a != b {
                    pairs.insert((a, b));
                }
            }
        }
        let n = names.len();
        if n == 0 {
            return DataFrame::new();
        }
        let edges: Vec<(usize, usize)> = pairs.into_iter().collect();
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
                let (w, h) = dag_box(name);
                GraphNode {
                    w,
                    h,
                    ..Default::default()
                }
            })
            .collect();
        let gedges: Vec<GraphEdge> = edges
            .iter()
            .map(|&(from, to)| GraphEdge {
                from,
                to,
                label_w: None,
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
            "part", "x", "y", "width", "height", "node", "layer", "edge", "from", "to",
        ]
        .into_iter()
        .map(|c| (c, Vec::new()))
        .collect();
        let mut push = |row: [Value; 10]| {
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
                ]);
            }
        }
        let rows = cols[0].1.len();
        let mut out = DataFrame::new();
        for (c, v) in cols {
            out.add_column(c.into(), v);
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
        }
        .compute_group(&d, &ScaleSet::new());
        let nodes = node_rows(&out);
        assert!(nodes["a"].0 < nodes["b"].0 && nodes["b"].0 < nodes["c"].0);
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
