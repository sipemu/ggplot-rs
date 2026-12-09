use crate::aes::Aesthetic;
use crate::data::{DataFrame, Value};
use crate::scale::ScaleSet;

use super::Stat;

/// Sums the weights at each x, counting each row as one when weight is unmapped.
pub struct StatCount;

impl Stat for StatCount {
    fn compute_group(&self, data: &DataFrame, _scales: &ScaleSet) -> DataFrame {
        let x_col = match data.column("x") {
            Some(c) => c,
            None => return DataFrame::new(),
        };

        let weights = data.column("weight");
        let mut counts: indexmap::IndexMap<std::borrow::Cow<'_, str>, f64> =
            indexmap::IndexMap::new();
        for (i, x) in x_col.iter().enumerate() {
            // ggplot2 uses rowsum(..., na.rm = TRUE), including a zero for
            // an x whose mapped weights are all missing.
            let weight = weights.map_or(1.0, |col| {
                col[i].as_f64().filter(|w| !w.is_nan()).unwrap_or(0.0)
            });
            *counts.entry(x.key_str()).or_default() += weight;
        }

        let mut result = DataFrame::new();
        let x_values: Vec<Value> = counts
            .iter()
            .map(|(k, _)| Value::Str(k.to_string()))
            .collect();

        // Try to preserve original value types
        let first_x = x_col.first();
        let x_values: Vec<Value> = if matches!(first_x, Some(Value::Float(_) | Value::Integer(_))) {
            counts
                .iter()
                .map(|(k, _)| {
                    k.parse::<f64>()
                        .map(Value::Float)
                        .unwrap_or_else(|_| Value::Str(k.to_string()))
                })
                .collect()
        } else {
            x_values
        };

        let y_values: Vec<Value> = counts.values().copied().map(Value::Float).collect();

        result.add_column("x".to_string(), x_values);
        result.add_column("y".to_string(), y_values.clone());
        // Expose the count under its ggplot stat name for after_stat expressions.
        let total: f64 = y_values
            .iter()
            .filter_map(Value::as_f64)
            .map(f64::abs)
            .sum();
        let prop = y_values
            .iter()
            .filter_map(Value::as_f64)
            .map(|count| Value::Float(count / total))
            .collect();
        result.add_column("count".to_string(), y_values);
        result.add_column("prop".into(), prop);

        // Carry over group columns
        if data.has_column("fill") {
            if let Some(fill_col) = data.column("fill") {
                if let Some(first) = fill_col.first() {
                    result.add_column("fill".to_string(), vec![first.clone(); counts.len()]);
                }
            }
        }
        if data.has_column("color") {
            if let Some(color_col) = data.column("color") {
                if let Some(first) = color_col.first() {
                    result.add_column("color".to_string(), vec![first.clone(); counts.len()]);
                }
            }
        }

        result
    }

    fn required_aes(&self) -> Vec<Aesthetic> {
        vec![Aesthetic::X]
    }

    fn computed_y(&self) -> bool {
        true
    }

    fn name(&self) -> &str {
        "count"
    }
}
