use crate::aes::Aesthetic;
use crate::data::{DataFrame, Value};
use crate::scale::ScaleSet;

use super::Stat;

/// LOESS (locally estimated scatterplot smoothing) via local weighted polynomial regression.
pub struct StatLoess {
    /// Span parameter controlling smoothness (0, 1]. Smaller = more flexible.
    pub span: f64,
    /// Number of points to generate for the fitted curve.
    pub n_points: usize,
    /// Whether to compute confidence interval.
    pub se: bool,
}

impl Default for StatLoess {
    fn default() -> Self {
        StatLoess {
            span: 0.75,
            n_points: 80,
            se: true,
        }
    }
}

impl Stat for StatLoess {
    fn compute_group(&self, data: &DataFrame, _scales: &ScaleSet) -> DataFrame {
        let x_col = match data.column("x") {
            Some(c) => c,
            None => return DataFrame::new(),
        };
        let y_col = match data.column("y") {
            Some(c) => c,
            None => return DataFrame::new(),
        };

        let weights = data.column("weight");
        let mut pairs = Vec::new();
        let mut sqrt_weights = Vec::new();
        for (i, (x, y)) in x_col.iter().zip(y_col).enumerate() {
            let (Some(x), Some(y)) = (x.as_f64(), y.as_f64()) else {
                continue;
            };
            let weight = match weights {
                Some(weights) => match weights[i].as_f64() {
                    Some(weight) if weight.is_finite() && weight >= 0. => weight,
                    Some(weight) if weight.is_nan() => continue,
                    None => continue,
                    _ => return DataFrame::new(),
                },
                None => 1.,
            };
            pairs.push((x, y));
            sqrt_weights.push(weight.sqrt());
        }

        if pairs.len() < 3 {
            return DataFrame::new();
        }

        let max_sqrt_weight = sqrt_weights.iter().copied().fold(0., f64::max);
        if max_sqrt_weight == 0. {
            return DataFrame::new();
        }
        // Uniformly rescaling the prior weights does not change the fit.
        sqrt_weights.iter_mut().for_each(|w| *w /= max_sqrt_weight);

        let n = pairs.len();
        let x_min = pairs.iter().map(|(x, _)| *x).fold(f64::INFINITY, f64::min);
        let x_max = pairs
            .iter()
            .map(|(x, _)| *x)
            .fold(f64::NEG_INFINITY, f64::max);
        let step = (x_max - x_min) / (self.n_points - 1).max(1) as f64;

        // Neighbourhood size: R's loess takes floor(n · span) points.
        let k = ((self.span * n as f64).floor() as usize).max(3).min(n);
        let ys: Vec<f64> = pairs
            .iter()
            .zip(&sqrt_weights)
            .map(|(&(_, y), w)| y * w)
            .collect();
        let fit = |w: &[f64]| w.iter().zip(&ys).map(|(l, y)| l * y).sum::<f64>();
        // R's default surface: fits at k-d tree vertices, cubic Hermite in
        // between (loess.control(surface = "interpolate")).
        let surface = Surface::new(&pairs, k, self.span, &sqrt_weights);

        // Interval (#562), as R's predict.loess(se = TRUE): each fit is a
        // linear smoother ŷ(x₀) = l(x₀)·y, so se(x₀) = s‖l(x₀)‖ with
        // s² = RSS / δ₁, δ₁ = tr((I−L)ᵀ(I−L)), and the t quantile on the
        // look-up degrees of freedom δ₁² / δ₂, δ₂ = tr(((I−L)ᵀ(I−L))²).
        let interval = self.se.then(|| {
            let (rss, delta1, df) = if n <= LOESS_EXACT_DF_MAX_N {
                surface.exact_stats(&pairs, &ys)
            } else {
                surface.large_n_stats(&pairs, &ys)
            };
            let s = (rss / delta1.max(f64::EPSILON)).sqrt();
            (s, crate::stat::dist::qt(0.975, df.max(1.0)))
        });

        let mut x_vals = Vec::with_capacity(self.n_points);
        let mut y_vals = Vec::with_capacity(self.n_points);
        let mut ymin_vals = Vec::with_capacity(self.n_points);
        let mut ymax_vals = Vec::with_capacity(self.n_points);
        for i in 0..self.n_points {
            let x = x_min + i as f64 * step;
            let l = surface.weights(x);
            let y = fit(&l);
            x_vals.push(Value::Float(x));
            y_vals.push(Value::Float(y));
            if let Some((s, t_val)) = interval {
                let se = s * l.iter().map(|v| v * v).sum::<f64>().sqrt();
                ymin_vals.push(Value::Float(y - t_val * se));
                ymax_vals.push(Value::Float(y + t_val * se));
            }
        }

        let mut result = DataFrame::new();
        result.add_column("x".to_string(), x_vals);
        result.add_column("y".to_string(), y_vals);
        if !ymin_vals.is_empty() {
            result.add_column("ymin".to_string(), ymin_vals);
            result.add_column("ymax".to_string(), ymax_vals);
        }
        result
    }

    fn required_aes(&self) -> Vec<Aesthetic> {
        vec![Aesthetic::X, Aesthetic::Y]
    }

    fn name(&self) -> &str {
        "loess"
    }
}

/// Above this many points the loess degrees of freedom use δ₁ instead of
/// the exact (O(n³)) δ₁² / δ₂ — they are large there either way.
const LOESS_EXACT_DF_MAX_N: usize = 800;

/// The interpolated loess surface in one dimension, as R's `lowesb` /
/// `lowese` with `surface = "interpolate"`: a k-d tree over x (cells split
/// at the median until they hold at most `floor(n · span · 0.2)` points),
/// the local fit's value and slope at each vertex, and a cubic Hermite
/// between neighbouring vertices. Each is linear in y, kept as weights.
struct Surface<'a> {
    /// Sorted vertices with their (value, slope) weight vectors.
    vertices: Vec<(f64, Vec<f64>, Vec<f64>)>,
    sqrt_weights: &'a [f64],
}

impl<'a> Surface<'a> {
    fn new(pairs: &[(f64, f64)], k: usize, span: f64, sqrt_weights: &'a [f64]) -> Self {
        let n = pairs.len();
        let xs: Vec<f64> = pairs.iter().map(|&(x, _)| x).collect();
        let lo = xs.iter().cloned().fold(f64::INFINITY, f64::min);
        let hi = xs.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        // ehg126: the bounding box, widened by 0.5 % of the range.
        let mu = 0.005 * (hi - lo).max(1e-10 * lo.abs().max(hi.abs()) + 1e-30);
        let (lo, hi) = (lo - mu, hi + mu);
        let fc = ((n as f64) * span * 0.2).floor() as usize;
        let mut pi: Vec<usize> = (0..n).collect();
        let mut cuts = Vec::new();
        // ehg124: split cells (ranges of `pi`, with their bounds) breadth first.
        let mut cells = vec![(0usize, n - 1, lo, hi)];
        let mut p = 0;
        while p < cells.len() {
            let (l, u, vl, vu) = cells[p];
            p += 1;
            // (an empty cell, l = u + 1, is a leaf)
            if u + 1 - l <= fc || vu - vl <= 0.0 || cells.len() + 2 > CELL_MAX {
                continue;
            }
            let mut m = (l + u) / 2;
            select(l, u, m, &xs, &mut pi);
            // all ties go with the upper son
            while m > l && xs[pi[m - 1]] == xs[pi[m]] {
                m -= 1;
            }
            let t = xs[pi[m]];
            if t == vl || t == vu {
                continue;
            }
            cuts.push(t);
            cells.push((l, m, vl, t));
            cells.push((m + 1, u, t, vu));
        }
        cuts.push(lo);
        cuts.push(hi);
        cuts.sort_by(f64::total_cmp);
        cuts.dedup();
        let vertices = cuts
            .into_iter()
            .map(|v| {
                let (val, slope) = local_weights(pairs, v, k, sqrt_weights);
                (v, val, slope)
            })
            .collect();
        Surface {
            vertices,
            sqrt_weights,
        }
    }

    /// The cell holding `x` (its upper vertex `j`) and the cubic Hermite
    /// coefficients (ehg128) of the cell's four vectors: the values at
    /// vertices `j − 1`, `j` and the slopes there.
    fn basis(&self, x: f64) -> (usize, [f64; 4]) {
        let v = &self.vertices;
        let j = v
            .partition_point(|(vx, _, _)| *vx < x)
            .clamp(1, v.len() - 1);
        let (x0, x1) = (v[j - 1].0, v[j].0);
        let h = x1 - x0;
        let u = (x - x0) / h;
        let phi0 = (1.0 - u) * (1.0 - u) * (1.0 + 2.0 * u);
        let phi1 = u * u * (3.0 - 2.0 * u);
        let psi0 = u * (1.0 - u) * (1.0 - u);
        let psi1 = -u * u * (1.0 - u);
        (j, [phi0, phi1, psi0 * h, psi1 * h])
    }

    /// The four vectors of the cell ending at vertex `j`.
    fn cell(&self, j: usize) -> [&[f64]; 4] {
        let (a, b) = (&self.vertices[j - 1], &self.vertices[j]);
        [&a.1, &b.1, &a.2, &b.2]
    }

    /// The weights `l(x)` applied to the precision-scaled responses.
    fn weights(&self, x: f64) -> Vec<f64> {
        let (j, c) = self.basis(x);
        let vs = self.cell(j);
        (0..vs[0].len())
            .map(|i| (0..4).map(|q| c[q] * vs[q][i]).sum())
            .collect()
    }

    /// RSS, δ₁ and the look-up degrees of freedom δ₁² / δ₂ from the full
    /// operator L (n × n; O(n³) for δ₂).
    fn exact_stats(&self, pairs: &[(f64, f64)], ys: &[f64]) -> (f64, f64, f64) {
        let n = pairs.len();
        let rows: Vec<Vec<f64>> = pairs.iter().map(|&(x, _)| self.weights(x)).collect();
        let rss: f64 = rows
            .iter()
            .zip(ys)
            .zip(self.sqrt_weights)
            .map(|((l, y), w)| (y - w * l.iter().zip(ys).map(|(a, b)| a * b).sum::<f64>()).powi(2))
            .sum();
        // R = I − L (row i: e_i − l(x_i))
        let r = |i: usize, j: usize| (i == j) as u8 as f64 - self.sqrt_weights[i] * rows[i][j];
        let delta1: f64 = (0..n)
            .map(|i| (0..n).map(|j| r(i, j).powi(2)).sum::<f64>())
            .sum();
        // δ₂ = ‖RᵀR‖_F²
        let mut b = vec![0.0; n * n];
        for row in 0..n {
            for i in 0..n {
                let ri = r(row, i);
                if ri == 0.0 {
                    continue;
                }
                for j in 0..n {
                    b[i * n + j] += ri * r(row, j);
                }
            }
        }
        let delta2: f64 = b.iter().map(|v| v * v).sum();
        (rss, delta1, delta1 * delta1 / delta2)
    }

    /// RSS and δ₁ = Σ_i (1 − 2 L_ii + ‖l(x_i)‖²) in O(vertices · n) — each
    /// row is a 4-term mix of its cell's vectors, so its norm is a 4 × 4
    /// quadratic form on the cell's Gram matrix — with δ₁ as the degrees of
    /// freedom (large here; δ₂ would cost O(n³)).
    fn large_n_stats(&self, pairs: &[(f64, f64)], ys: &[f64]) -> (f64, f64, f64) {
        let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f64>();
        let cells = self.vertices.len();
        let mut gram: Vec<Option<[[f64; 4]; 4]>> = vec![None; cells];
        let fits: Vec<(f64, f64)> = self
            .vertices
            .iter()
            .map(|(_, g, s)| (dot(g, ys), dot(s, ys)))
            .collect();
        let (mut rss, mut delta1) = (0.0, 0.0);
        for (i, &(x, y)) in pairs.iter().enumerate() {
            let (j, c) = self.basis(x);
            let vs = self.cell(j);
            let g = gram[j].get_or_insert_with(|| {
                let mut m = [[0.0; 4]; 4];
                for p in 0..4 {
                    for q in p..4 {
                        m[p][q] = dot(vs[p], vs[q]);
                        m[q][p] = m[p][q];
                    }
                }
                m
            });
            let f = [fits[j - 1].0, fits[j].0, fits[j - 1].1, fits[j].1];
            let yhat: f64 = (0..4).map(|q| c[q] * f[q]).sum();
            let lii: f64 = (0..4).map(|q| c[q] * vs[q][i]).sum();
            let norm2: f64 = (0..4)
                .map(|p| (0..4).map(|q| c[p] * g[p][q] * c[q]).sum::<f64>())
                .sum();
            let w = self.sqrt_weights[i];
            rss += ((y - yhat) * w).powi(2);
            delta1 += 1.0 - 2.0 * w * lii + w * w * norm2;
        }
        (rss, delta1, delta1)
    }
}

/// Cap on k-d tree cells (R's `ncmax`, generous here).
const CELL_MAX: usize = 100_000;

/// R's `ehg106`: partial sort of `pi[l..=r]` by `xs` so `pi[k]` holds the
/// k-th smallest (Floyd–Rivest without the sampling step) — kept verbatim
/// because which tied point lands where decides the tree's splits.
fn select(il: usize, ir: usize, k: usize, xs: &[f64], pi: &mut [usize]) {
    let (mut l, mut r) = (il as isize, ir as isize);
    let k = k as isize;
    let x = |pi: &[usize], i: isize| xs[pi[i as usize]];
    while l < r {
        let t = x(pi, k);
        let (mut i, mut j) = (l, r);
        pi.swap(l as usize, k as usize);
        if t < x(pi, r) {
            pi.swap(l as usize, r as usize);
        }
        while i < j {
            pi.swap(i as usize, j as usize);
            i += 1;
            j -= 1;
            while x(pi, i) < t {
                i += 1;
            }
            while t < x(pi, j) {
                j -= 1;
            }
        }
        if x(pi, l) == t {
            pi.swap(l as usize, j as usize);
        } else {
            j += 1;
            pi.swap(r as usize, j as usize);
        }
        if j <= k {
            l = j + 1;
        }
        if k <= j {
            r = j - 1;
        }
    }
}

/// The smoother weights of a tricube-weighted local quadratic (degree 2,
/// like R's loess) over the `k` nearest neighbours of `x0`: the fit at
/// `x0` is `Σ l_i y_i` and its slope `Σ l'_i y_i` (returned as `(l, l')`).
fn local_weights(
    pairs: &[(f64, f64)],
    x0: f64,
    k: usize,
    sqrt_weights: &[f64],
) -> (Vec<f64>, Vec<f64>) {
    let n = pairs.len();
    let mut dists: Vec<(usize, f64)> = pairs
        .iter()
        .enumerate()
        .map(|(i, (x, _))| (i, (x - x0).abs()))
        .collect();
    dists.sort_by(|a, b| a.1.total_cmp(&b.1));

    let max_dist = dists[k - 1].1;
    let max_dist = if max_dist < f64::EPSILON {
        1.0
    } else {
        max_dist
    };

    // Tricube weights of the k nearest, centred at x0 (t = x − x0).
    let near: Vec<(usize, f64, f64, f64)> = dists[..k]
        .iter()
        .map(|&(i, d)| {
            let u = (d / max_dist).min(1.0);
            let kernel = (1.0 - u * u * u).powi(3);
            let scaled = kernel * sqrt_weights[i];
            (i, pairs[i].0 - x0, scaled * sqrt_weights[i], scaled)
        })
        .collect();
    let (mut l, mut dl) = (vec![0.0; n], vec![0.0; n]);
    let sum_w: f64 = near.iter().map(|&(_, _, w, _)| w).sum();
    if sum_w < f64::EPSILON {
        let total: f64 = sqrt_weights.iter().map(|w| w * w).sum();
        return (sqrt_weights.iter().map(|w| w / total).collect(), dl);
    }
    let (mut s1, mut s2, mut s3, mut s4) = (0.0, 0.0, 0.0, 0.0);
    for &(_, t, w, _) in &near {
        s1 += w * t;
        s2 += w * t * t;
        s3 += w * t * t * t;
        s4 += w * t * t * t * t;
    }
    let s0 = sum_w;
    // The fit at t = 0 is the intercept, its slope the linear coefficient:
    // rows 0 and 1 of M⁻¹ (M the symmetric 3×3 weighted moment matrix,
    // inverse = cofactors / det) applied to Σ w (1, t, t²) y.
    let (c00, c01, c02) = (s2 * s4 - s3 * s3, s3 * s2 - s1 * s4, s1 * s3 - s2 * s2);
    let (c11, c12) = (s0 * s4 - s2 * s2, s1 * s2 - s0 * s3);
    let det = s0 * c00 + s1 * c01 + s2 * c02;
    if det.abs() > 1e-12 {
        for &(i, t, _, w) in &near {
            l[i] = w * (c00 + c01 * t + c02 * t * t) / det;
            dl[i] = w * (c01 + c11 * t + c12 * t * t) / det;
        }
        return (l, dl);
    }
    // Singular (too few distinct x): weighted linear, else weighted mean.
    let denom = s0 * s2 - s1 * s1;
    for &(i, t, _, w) in &near {
        if denom.abs() > 1e-12 {
            l[i] = w * (s2 - s1 * t) / denom;
            dl[i] = w * (s0 * t - s1) / denom;
        } else {
            l[i] = w / s0;
        }
    }
    (l, dl)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The O(vertices · n) statistics used for large n equal the exact
    /// ones' RSS and δ₁.
    #[test]
    fn large_n_stats_match_the_exact_operator() {
        let pairs: Vec<(f64, f64)> = (0..120)
            .map(|i| {
                let x = (i % 37) as f64 * 0.3 + i as f64 * 0.01;
                (x, x.sin() + ((i * 13) % 17) as f64 / 20.0)
            })
            .collect();
        let ys: Vec<f64> = pairs.iter().map(|p| p.1).collect();
        let k = (0.75 * pairs.len() as f64).floor() as usize;
        let sqrt_weights = vec![1.; pairs.len()];
        let surface = Surface::new(&pairs, k, 0.75, &sqrt_weights);
        let (rss, d1, _) = surface.exact_stats(&pairs, &ys);
        let (rss2, d12, _) = surface.large_n_stats(&pairs, &ys);
        assert!((rss - rss2).abs() < 1e-9 * rss, "{rss} vs {rss2}");
        assert!((d1 - d12).abs() < 1e-9 * d1, "{d1} vs {d12}");
    }
}
