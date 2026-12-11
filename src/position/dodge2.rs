use crate::data::{DataFrame, Value};

use super::dodge::{dedup_order, dodge_rows, group_keys};
use super::{Position, PositionParams};

/// Like position_dodge but preserves total width and adds padding between
/// groups (ggplot2's `position_dodge2(width, padding, reverse)`).
/// Explicit numeric intervals are dodged together when they overlap, keeping
/// the relative widths of their input intervals.
#[derive(Clone, Debug, PartialEq)]
pub struct PositionDodge2 {
    pub padding: f64,
    /// Total dodge width; `None` = the layer default (0.9).
    pub width: Option<f64>,
    /// Reverse the group order.
    pub reverse: bool,
    /// `preserve = "single"` (see
    /// [`PositionDodge::preserve_single`](super::dodge::PositionDodge::preserve_single)).
    pub preserve_single: bool,
}

impl PositionDodge2 {
    pub fn new(padding: f64) -> Self {
        PositionDodge2 {
            padding,
            ..Default::default()
        }
    }

    /// Set the total dodge width.
    pub fn with_width(mut self, width: f64) -> Self {
        self.width = Some(width);
        self
    }

    /// Reverse the order of the dodged groups (`reverse = TRUE`).
    pub fn with_reverse(mut self, reverse: bool) -> Self {
        self.reverse = reverse;
        self
    }

    /// `preserve = "single"`: elements keep one group's width in a slot with
    /// fewer groups.
    pub fn with_preserve_single(mut self) -> Self {
        self.preserve_single = true;
        self
    }
}

impl Default for PositionDodge2 {
    fn default() -> Self {
        PositionDodge2 {
            padding: 0.1,
            width: None,
            reverse: false,
            preserve_single: false,
        }
    }
}

impl Position for PositionDodge2 {
    fn compute(&self, data: &mut DataFrame, params: &PositionParams) {
        if self.dodge_intervals(data, params.group_order.as_deref()) {
            return;
        }
        dodge_rows(
            data,
            self.width.unwrap_or(params.width),
            Some(self.padding),
            self.reverse,
            self.preserve_single,
            params.group_order.as_deref(),
        );
    }

    fn name(&self) -> &str {
        "dodge2"
    }

    /// Find overlap groups within each panel.
    fn per_panel(&self) -> bool {
        true
    }

    /// Same whole-layer group ranking as `PositionDodge` (review #167
    /// finding 2): `dodge_rows` is shared between the two.
    fn group_order(&self, data: &DataFrame) -> Option<Vec<String>> {
        group_keys(data).map(|keys| dedup_order(&keys))
    }
}

impl PositionDodge2 {
    fn dodge_intervals(&self, data: &mut DataFrame, group_order: Option<&[String]>) -> bool {
        if data
            .column("x")
            .is_some_and(crate::geom::support::is_discrete)
        {
            return false;
        }
        let (Some(xmin), Some(xmax)) = (data.column("xmin"), data.column("xmax")) else {
            return false;
        };
        let intervals: Option<Vec<_>> = xmin
            .iter()
            .zip(xmax)
            .enumerate()
            .map(|(row, (lo, hi))| {
                let (lo, hi) = (lo.as_f64()?, hi.as_f64()?);
                (lo.is_finite() && hi.is_finite() && lo <= hi).then_some((row, lo, hi))
            })
            .collect();
        let Some(mut intervals) = intervals.filter(|v| !v.is_empty()) else {
            return false;
        };

        let keys = group_keys(data);
        let order: indexmap::IndexSet<&str> = match (group_order, keys.as_ref()) {
            (Some(order), _) => order.iter().map(String::as_str).collect(),
            (None, Some(keys)) => keys.iter().map(String::as_str).collect(),
            (None, None) => indexmap::IndexSet::new(),
        };
        let rank = |row: usize| {
            keys.as_ref()
                .and_then(|keys| order.get_index_of(keys[row].as_str()))
                .unwrap_or(0)
        };
        intervals.sort_by(|&(a, left_a, _), &(b, left_b, _)| {
            left_a.total_cmp(&left_b).then_with(|| {
                if self.reverse {
                    rank(b).cmp(&rank(a))
                } else {
                    rank(a).cmp(&rank(b))
                }
            })
        });
        let mut starts = vec![0];
        let mut end = intervals[0].2;
        for (index, &(_, lo, hi)) in intervals.iter().enumerate().skip(1) {
            if lo > end || (lo == end && lo < hi) {
                starts.push(index);
            }
            end = end.max(hi);
        }
        starts.push(intervals.len());
        let clusters = starts.iter().zip(starts.iter().skip(1));
        let max_n = clusters
            .clone()
            .map(|(start, end)| end - start)
            .max()
            .unwrap_or(1);
        let pad = if max_n > 1 { 1.0 - self.padding } else { 1.0 };
        let mut result = vec![[Value::Na, Value::Na, Value::Na]; intervals.len()];
        for (&start, &end) in clusters {
            let cluster = &intervals[start..end];
            let n = if self.preserve_single {
                max_n
            } else {
                cluster.len()
            } as f64;
            let left = cluster[0].1;
            let right = cluster.iter().map(|&(_, _, hi)| hi).fold(left, f64::max);
            let total_width = cluster
                .iter()
                .map(|&(_, lo, hi)| (hi - lo) / n)
                .sum::<f64>();
            let mut start = (left + right - total_width) / 2.0;
            for &(row, lo, hi) in cluster {
                let width = (hi - lo) / n;
                let center = start + width / 2.0;
                let half = width * pad / 2.0;
                result[row] = [
                    Value::Float(center),
                    Value::Float(center - half),
                    Value::Float(center + half),
                ];
                start += width;
            }
        }
        for (index, name) in ["x", "xmin", "xmax"].into_iter().enumerate() {
            data.add_column(
                name.into(),
                result.iter().map(|row| row[index].clone()).collect(),
            );
        }
        true
    }
}
