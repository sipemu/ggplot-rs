use crate::aes::Aesthetic;
use crate::data::{DataFrame, Value};
use crate::scale::ScaleSet;

use super::Stat;

/// Gaussian kernel density estimation with Silverman bandwidth.
pub struct StatDensity {
    pub n_points: usize,
}

impl Default for StatDensity {
    fn default() -> Self {
        StatDensity { n_points: 512 }
    }
}

impl StatDensity {
    /// One group's density on `n_points` points over `[lo, hi]`.
    fn estimate(
        &self,
        values: &[f64],
        weights: Option<&[f64]>,
        lo: f64,
        hi: f64,
    ) -> (Vec<f64>, Vec<f64>) {
        // R's bw.nrd0 (positive even for zero-spread data).
        let bandwidth = super::bw_nrd0(values);
        let step = (hi - lo) / (self.n_points - 1) as f64;
        // Exact O(n × n_points) evaluation for small inputs; linear binning +
        // a truncated kernel table for large ones (O(n + n_points × window)),
        // within ~2e-5 of the peak.
        let dens = if values.len() >= BINNED_MIN_N {
            binned_kde(values, weights, bandwidth, lo, step, self.n_points)
        } else {
            None
        }
        .unwrap_or_else(|| exact_kde(values, weights, bandwidth, lo, step, self.n_points));
        let xs = (0..self.n_points).map(|i| lo + i as f64 * step).collect();
        (xs, dens)
    }
}

impl Stat for StatDensity {
    /// Panelwise (#563): as ggplot2, every group's density is evaluated
    /// over the same range — the panel's x range, the scale's dimension —
    /// so the curves of `aes(colour = g)` share their ends; each group
    /// keeps its own bandwidth.
    fn panelwise(&self) -> bool {
        true
    }

    fn compute_group(&self, data: &DataFrame, _scales: &ScaleSet) -> DataFrame {
        let x_col = match data.column("x") {
            Some(c) => c,
            None => return DataFrame::new(),
        };
        let all: Vec<f64> = x_col.iter().filter_map(|v| v.as_f64()).collect();
        let mut lo = all.iter().cloned().fold(f64::INFINITY, f64::min);
        let mut hi = all.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        if lo.is_nan() || hi.is_nan() || lo > hi {
            return DataFrame::new();
        }
        if lo == hi {
            // No spread: R would stack every point on one x; show the
            // kernel's bump instead (± 3 bandwidths).
            let bw = super::bw_nrd0(&all);
            (lo, hi) = (lo - 3.0 * bw, hi + 3.0 * bw);
        }

        // The aesthetic groups (colour / fill / group), in first-appearance
        // order, as the build would have split them.
        let group_cols: Vec<String> = crate::build::detect_group_columns(data)
            .into_iter()
            .filter(|c| c != "x")
            .collect();
        let mut order: Vec<String> = Vec::new();
        let mut rows: std::collections::HashMap<String, Vec<usize>> = Default::default();
        for i in 0..data.nrows() {
            let key = group_cols
                .iter()
                .map(|c| data.column(c).unwrap()[i].to_group_key())
                .collect::<Vec<_>>()
                .join("\u{1f}");
            rows.entry(key.clone())
                .or_insert_with(|| {
                    order.push(key);
                    Vec::new()
                })
                .push(i);
        }

        let mut result = DataFrame::new();
        for key in &order {
            let idx = &rows[key];
            let mut values = Vec::with_capacity(idx.len());
            let input_weights = data.column("weight");
            let mut weights = Vec::new();
            for &i in idx {
                let Some(x) = x_col[i].as_f64() else { continue };
                if let Some(input) = input_weights {
                    let Some(w) = input[i].as_f64().filter(|w| !w.is_nan()) else {
                        continue;
                    };
                    weights.push(w);
                }
                values.push(x);
            }
            if values.len() < 2
                || weights.iter().any(|&w| w < 0. || !w.is_finite())
                || (input_weights.is_some() && weights.iter().sum::<f64>() == 0.)
            {
                continue;
            }
            let (xs, dens) =
                self.estimate(&values, input_weights.map(|_| weights.as_slice()), lo, hi);
            let mut part = DataFrame::new();
            part.add_column("x".to_string(), xs.into_iter().map(Value::Float).collect());
            part.add_column(
                "y".to_string(),
                dens.into_iter().map(Value::Float).collect(),
            );
            // Carry the group's colour / fill / group (and facet) values.
            for col_name in data.column_names() {
                if col_name == "x" || col_name == "y" {
                    continue;
                }
                if ["color", "fill", "group"].contains(&col_name)
                    || group_cols.iter().any(|g| g == col_name)
                {
                    let first = data.column(col_name).unwrap()[idx[0]].clone();
                    part.add_column(col_name.to_string(), vec![first; self.n_points]);
                }
            }
            result.vstack(&part);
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
        "density"
    }
}

/// Inputs with at least this many finite values use the binned estimator.
const BINNED_MIN_N: usize = 2048;

/// Exact Gaussian KDE evaluated on the grid `x_min + i·step`.
fn exact_kde(
    values: &[f64],
    weights: Option<&[f64]>,
    bw: f64,
    x_min: f64,
    step: f64,
    n_points: usize,
) -> Vec<f64> {
    let mass = weights.map_or(values.len() as f64, |w| w.iter().sum());
    (0..n_points)
        .map(|i| {
            let x = x_min + i as f64 * step;
            values
                .iter()
                .enumerate()
                .map(|(j, xi)| weights.map_or(1., |w| w[j]) * gaussian_kernel((x - xi) / bw))
                .sum::<f64>()
                / (mass * bw)
        })
        .collect()
}

/// Binned Gaussian KDE (Wand 1994): linearly bin the data onto a fine grid
/// whose spacing is at most `bw / 50` (and divides the output step), then
/// convolve with a kernel table truncated at ±8 bandwidths. Returns `None` when
/// the inputs aren't suitable (non-finite data/bandwidth, or a fine grid that
/// would be unreasonably large) so the caller falls back to the exact sum.
fn binned_kde(
    values: &[f64],
    weights: Option<&[f64]>,
    bw: f64,
    x_min: f64,
    step: f64,
    n_points: usize,
) -> Option<Vec<f64>> {
    const MAX_FINE: usize = 1 << 20;
    if !(bw.is_finite() && bw > 0.0 && step.is_finite() && step > 0.0 && n_points >= 2) {
        return None;
    }
    if values.iter().any(|v| !v.is_finite()) {
        return None;
    }
    // Refinement: r fine cells per output step, fine spacing delta <= bw/50.
    let r = (step * 50.0 / bw).ceil().max(1.0);
    let m = (n_points - 1) as f64 * r + 1.0;
    if !m.is_finite() || m > MAX_FINE as f64 {
        return None;
    }
    let (r, m) = (r as usize, m as usize);
    let delta = step / r as f64;

    // Linear binning: split each point's mass between its two neighbours.
    let mut w = vec![0.0f64; m];
    for (i, &x) in values.iter().enumerate() {
        let mass = weights.map_or(1., |w| w[i]);
        let pos = ((x - x_min) / delta).clamp(0.0, (m - 1) as f64);
        let j = (pos.floor() as usize).min(m - 1);
        let f = pos - j as f64;
        w[j] += mass * (1.0 - f);
        if f > 0.0 && j + 1 < m {
            w[j + 1] += mass * f;
        }
    }

    // Kernel weights by fine-grid offset, truncated at 8 bandwidths (< 1e-14).
    let half = ((8.0 * bw / delta).ceil() as usize).min(m);
    let table: Vec<f64> = (0..=half)
        .map(|o| gaussian_kernel(o as f64 * delta / bw))
        .collect();

    let norm = weights.map_or(values.len() as f64, |w| w.iter().sum()) * bw;
    Some(
        (0..n_points)
            .map(|i| {
                let c = i * r;
                let lo = c.saturating_sub(half);
                let hi = (c + half).min(m - 1);
                let mut acc = 0.0;
                for (j, wj) in w.iter().enumerate().take(hi + 1).skip(lo) {
                    if *wj != 0.0 {
                        acc += wj * table[j.abs_diff(c)];
                    }
                }
                acc / norm
            })
            .collect(),
    )
}

fn gaussian_kernel(x: f64) -> f64 {
    (-(x * x) / 2.0).exp() / (2.0 * std::f64::consts::PI).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(values: &[f64]) -> DataFrame {
        let mut df = DataFrame::new();
        df.add_column(
            "x".into(),
            values.iter().map(|v| Value::Float(*v)).collect(),
        );
        df
    }

    /// Deterministic, bimodal, heavy-ish tailed sample.
    fn sample(n: usize) -> Vec<f64> {
        let mut rng = crate::rng::SplitMix64::new(99);
        (0..n)
            .map(|i| {
                // Box–Muller normal draws, two modes.
                let u1 = rng.next_f64().max(1e-12);
                let u2 = rng.next_f64();
                let z = (-2.0 * u1.ln()).sqrt() * (std::f64::consts::TAU * u2).cos();
                if i % 3 == 0 {
                    10.0 + 0.5 * z
                } else {
                    z * 2.0
                }
            })
            .collect()
    }

    fn setup(values: &[f64]) -> (f64, f64, f64) {
        // a grid wide enough to hold the whole mass (± 3 bandwidths)
        let bw = crate::stat::bw_nrd0(values);
        let lo = values.iter().cloned().fold(f64::INFINITY, f64::min) - 3.0 * bw;
        let hi = values.iter().cloned().fold(f64::NEG_INFINITY, f64::max) + 3.0 * bw;
        (bw, lo, (hi - lo) / 511.0)
    }

    #[test]
    fn binned_matches_exact_within_tight_tolerance() {
        for n in [2048, 5000, 20_000] {
            let v = sample(n);
            let (bw, lo, step) = setup(&v);
            let exact = exact_kde(&v, None, bw, lo, step, 512);
            let binned = binned_kde(&v, None, bw, lo, step, 512).expect("binned path");
            let peak = exact.iter().cloned().fold(0.0, f64::max);
            let max_err = exact
                .iter()
                .zip(&binned)
                .map(|(a, b)| (a - b).abs())
                .fold(0.0, f64::max);
            assert!(
                max_err / peak < 5e-5,
                "n={n}: relative error {}",
                max_err / peak
            );
            // Both integrate to ~1 over the grid.
            let area: f64 = binned.iter().sum::<f64>() * step;
            assert!((area - 1.0).abs() < 1e-3, "area {area}");
        }
    }

    #[test]
    fn large_input_uses_binned_path_and_stays_close() {
        let v = sample(10_000);
        let out = StatDensity::default().compute_group(&frame(&v), &ScaleSet::new());
        let ys: Vec<f64> = out
            .column("y")
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect();
        // compute_group's grid: the data's range (#563)
        let bw = crate::stat::bw_nrd0(&v);
        let lo = v.iter().cloned().fold(f64::INFINITY, f64::min);
        let hi = v.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        let exact = exact_kde(&v, None, bw, lo, (hi - lo) / 511.0, 512);
        let peak = exact.iter().cloned().fold(0.0, f64::max);
        for (a, b) in exact.iter().zip(&ys) {
            assert!((a - b).abs() / peak < 1e-4);
        }
    }

    #[test]
    fn binned_declines_unsuitable_inputs() {
        assert!(binned_kde(&[1.0, f64::NAN], None, 0.5, 0.0, 0.01, 512).is_none());
        assert!(binned_kde(&[1.0, 2.0], None, 0.0, 0.0, 0.01, 512).is_none());
        // A tiny bandwidth over a huge range would need > 2^20 fine cells.
        assert!(binned_kde(&[0.0, 1e9], None, 1e-6, 0.0, 1e9 / 511.0, 512).is_none());
    }
}
