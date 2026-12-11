use crate::aes::Aesthetic;
use crate::data::{DataFrame, Value};
use crate::scale::ScaleSet;

use super::Stat;

/// Computes boxplot statistics: quartiles, whiskers, outliers, and `n` (the
/// group's observation count or sum of weights, for `varwidth`).
#[derive(Clone, Debug, PartialEq)]
pub struct StatBoxplot {
    /// Whisker reach in IQRs (ggplot2's `coef`, default 1.5): points beyond
    /// `[Q1 − coef·IQR, Q3 + coef·IQR]` are outliers.
    pub coef: f64,
}

/// The default stat (`coef = 1.5`): keeps `.stat(StatBoxplot)` compiling now
/// that the type has a field.
#[allow(non_upper_case_globals)]
pub const StatBoxplot: StatBoxplot = StatBoxplot { coef: 1.5 };

impl Default for StatBoxplot {
    fn default() -> Self {
        StatBoxplot
    }
}

impl StatBoxplot {
    /// `stat_boxplot(coef = …)`.
    pub fn with_coef(coef: f64) -> Self {
        StatBoxplot { coef }
    }
}

impl Stat for StatBoxplot {
    fn compute_group(&self, data: &DataFrame, _scales: &ScaleSet) -> DataFrame {
        let y_col = match data.column("y") {
            Some(c) => c,
            None => return DataFrame::new(),
        };

        let input_weights = data.column("weight");
        let mut rows: Vec<(f64, f64)> = y_col
            .iter()
            .enumerate()
            .filter_map(|(i, value)| {
                let y = value.as_f64().filter(|y| y.is_finite())?;
                let weight = match input_weights {
                    Some(weights) => weights[i].as_f64().filter(|w| !w.is_nan())?,
                    None => 1.,
                };
                Some((y, weight))
            })
            .collect();
        let n: f64 = rows.iter().map(|&(_, weight)| weight).sum();
        if n <= 0. || !n.is_finite() || rows.iter().any(|&(_, weight)| weight < 0.) {
            return DataFrame::new();
        }

        rows.sort_by(|a, b| a.0.total_cmp(&b.0));
        let values: Vec<f64> = rows.iter().map(|&(y, _)| y).collect();
        let hinge = |p| {
            if input_weights.is_some() {
                // The intercept-only quantile regression minimizes weighted
                // quantile loss at the empirical weighted quantile.
                let target = p * n / 100.;
                let mut mass = 0.;
                for &(y, weight) in &rows {
                    mass += weight;
                    if mass >= target {
                        return y;
                    }
                }
                values[values.len() - 1]
            } else {
                percentile(&values, p)
            }
        };
        let q1 = hinge(25.);
        let median = hinge(50.);
        let q3 = hinge(75.);
        let iqr = q3 - q1;

        let coef = if self.coef.is_finite() && self.coef >= 0.0 {
            self.coef
        } else {
            1.5
        };
        let lower_fence = q1 - coef * iqr;
        let upper_fence = q3 + coef * iqr;

        // Whiskers extend to the most extreme non-outlier, but never end
        // inside the box: ggplot2 takes the range of the hinges and the
        // non-outliers together (#625).
        let ymin = values
            .iter()
            .find(|&&v| v >= lower_fence)
            .map_or(q1, |&v| v.min(q1));
        let ymax = values
            .iter()
            .rev()
            .find(|&&v| v <= upper_fence)
            .map_or(q3, |&v| v.max(q3));

        // Outliers
        let outliers: Vec<f64> = values
            .iter()
            .filter(|&&v| v < lower_fence || v > upper_fence)
            .copied()
            .collect();

        // Get x value (group identifier)
        let x_val = data
            .column("x")
            .and_then(|c| c.first())
            .cloned()
            .unwrap_or(Value::Float(0.0));

        let mut result = DataFrame::new();
        result.add_column("x".to_string(), vec![x_val.clone()]);
        result.add_column("ymin".to_string(), vec![Value::Float(ymin)]);
        result.add_column("lower".to_string(), vec![Value::Float(q1)]);
        result.add_column("middle".to_string(), vec![Value::Float(median)]);
        result.add_column("upper".to_string(), vec![Value::Float(q3)]);
        result.add_column("ymax".to_string(), vec![Value::Float(ymax)]);
        result.add_column(
            "notchupper".to_string(),
            vec![Value::Float(median + 1.58 * iqr / n.sqrt())],
        );
        result.add_column(
            "notchlower".to_string(),
            vec![Value::Float(median - 1.58 * iqr / n.sqrt())],
        );
        result.add_column("n".to_string(), vec![Value::Float(n)]);

        // Store outliers as separate rows in a companion column
        if !outliers.is_empty() {
            // We'll encode outlier count; actual outlier drawing handled by geom
            let outlier_str = outliers
                .iter()
                .map(|v| v.to_string())
                .collect::<Vec<_>>()
                .join(",");
            result.add_column("outliers".to_string(), vec![Value::Str(outlier_str)]);
        }

        // Carry over fill/color
        for col_name in &["fill", "color"] {
            if let Some(col) = data.column(col_name) {
                if let Some(first) = col.first() {
                    result.add_column(col_name.to_string(), vec![first.clone()]);
                }
            }
        }

        result
    }

    fn required_aes(&self) -> Vec<Aesthetic> {
        vec![Aesthetic::X, Aesthetic::Y]
    }

    fn name(&self) -> &str {
        "boxplot"
    }
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    if sorted.len() == 1 {
        return sorted[0];
    }

    let k = (p / 100.0) * (sorted.len() - 1) as f64;
    let f = k.floor() as usize;
    let c = k.ceil() as usize;

    if f == c {
        sorted[f]
    } else {
        let d = k - f as f64;
        sorted[f] * (1.0 - d) + sorted[c] * d
    }
}
