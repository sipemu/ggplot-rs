//! Gaussian identity-link GAM, matching ggplot2's s(x, bs="cs") with REML.
use super::qq::quantile_type7;

/// Dense row-major matrix: just the operations the fit needs (at most k = 10
/// basis columns, so no linear-algebra crate in the default dependency tree).
#[derive(Clone)]
struct Mat {
    rows: usize,
    cols: usize,
    data: Vec<f64>,
}

impl std::ops::Index<(usize, usize)> for Mat {
    type Output = f64;
    fn index(&self, (i, j): (usize, usize)) -> &f64 {
        &self.data[i * self.cols + j]
    }
}

impl std::ops::IndexMut<(usize, usize)> for Mat {
    fn index_mut(&mut self, (i, j): (usize, usize)) -> &mut f64 {
        &mut self.data[i * self.cols + j]
    }
}

impl Mat {
    fn zeros(rows: usize, cols: usize) -> Self {
        Mat {
            rows,
            cols,
            data: vec![0.; rows * cols],
        }
    }
    fn row(&self, i: usize) -> &[f64] {
        &self.data[i * self.cols..(i + 1) * self.cols]
    }
    fn t(&self) -> Mat {
        let mut out = Mat::zeros(self.cols, self.rows);
        for i in 0..self.rows {
            for j in 0..self.cols {
                out[(j, i)] = self[(i, j)];
            }
        }
        out
    }
    fn mul(&self, other: &Mat) -> Mat {
        let mut out = Mat::zeros(self.rows, other.cols);
        for i in 0..self.rows {
            for l in 0..self.cols {
                let a = self[(i, l)];
                if a != 0. {
                    for j in 0..other.cols {
                        out[(i, j)] += a * other[(l, j)];
                    }
                }
            }
        }
        out
    }
    fn mul_vec(&self, v: &[f64]) -> Vec<f64> {
        (0..self.rows).map(|i| dot(self.row(i), v)).collect()
    }
    /// Lower Cholesky factor of a symmetric positive-definite matrix.
    fn cholesky(&self) -> Option<Mat> {
        let n = self.rows;
        let mut l = Mat::zeros(n, n);
        for j in 0..n {
            let d = self[(j, j)] - (0..j).map(|p| l[(j, p)] * l[(j, p)]).sum::<f64>();
            if d.is_nan() || d <= 0. {
                return None;
            }
            l[(j, j)] = d.sqrt();
            for i in j + 1..n {
                let s = self[(i, j)] - (0..j).map(|p| l[(i, p)] * l[(j, p)]).sum::<f64>();
                l[(i, j)] = s / l[(j, j)];
            }
        }
        Some(l)
    }
    /// Inverse of a lower-triangular matrix (forward substitution per column).
    fn lower_inverse(&self) -> Mat {
        let n = self.rows;
        let mut inv = Mat::zeros(n, n);
        for c in 0..n {
            for i in c..n {
                let rhs = if i == c { 1. } else { 0. };
                let s = (c..i).map(|p| self[(i, p)] * inv[(p, c)]).sum::<f64>();
                inv[(i, c)] = (rhs - s) / self[(i, i)];
            }
        }
        inv
    }
    /// Eigen-decomposition of a symmetric matrix by cyclic Jacobi rotations:
    /// eigenvalues and the matching eigenvectors as columns.
    fn symmetric_eigen(&self) -> (Vec<f64>, Mat) {
        let n = self.rows;
        let mut a = self.clone();
        let mut v = Mat::zeros(n, n);
        for i in 0..n {
            v[(i, i)] = 1.;
        }
        for _ in 0..100 {
            let off: f64 = (0..n)
                .flat_map(|i| (0..n).filter(move |&j| j != i).map(move |j| (i, j)))
                .map(|(i, j)| a[(i, j)] * a[(i, j)])
                .sum();
            let scale: f64 = a.data.iter().map(|x| x * x).sum();
            if off <= 1e-30 * scale {
                break;
            }
            for p in 0..n {
                for q in p + 1..n {
                    let apq = a[(p, q)];
                    if apq == 0. {
                        continue;
                    }
                    let theta = (a[(q, q)] - a[(p, p)]) / (2. * apq);
                    let t = theta.signum() / (theta.abs() + (theta * theta + 1.).sqrt());
                    let t = if theta == 0. { 1. } else { t };
                    let c = 1. / (t * t + 1.).sqrt();
                    let s = t * c;
                    for k in 0..n {
                        let (akp, akq) = (a[(k, p)], a[(k, q)]);
                        a[(k, p)] = c * akp - s * akq;
                        a[(k, q)] = s * akp + c * akq;
                    }
                    for k in 0..n {
                        let (apk, aqk) = (a[(p, k)], a[(q, k)]);
                        a[(p, k)] = c * apk - s * aqk;
                        a[(q, k)] = s * apk + c * aqk;
                    }
                    for k in 0..n {
                        let (vkp, vkq) = (v[(k, p)], v[(k, q)]);
                        v[(k, p)] = c * vkp - s * vkq;
                        v[(k, q)] = s * vkp + c * vkq;
                    }
                }
            }
        }
        ((0..n).map(|i| a[(i, i)]).collect(), v)
    }
    /// `V · diag(values) · Vᵀ`.
    fn recompose(values: &[f64], vectors: &Mat) -> Mat {
        let mut scaled = vectors.clone();
        for i in 0..scaled.rows {
            for (j, &d) in values.iter().enumerate() {
                scaled[(i, j)] *= d;
            }
        }
        scaled.mul(&vectors.t())
    }
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

pub(crate) struct CubicFit {
    knots: Vec<f64>,
    curvature: Mat,
    coef: Vec<f64>,
    covariance: Mat,
}

impl CubicFit {
    pub(crate) fn domain(&self) -> (f64, f64) {
        (self.knots[0], self.knots[self.knots.len() - 1])
    }
    pub(crate) fn predict(&self, x: f64) -> f64 {
        dot(&basis(x, &self.knots, &self.curvature), &self.coef)
    }
    pub(crate) fn se(&self, x: f64) -> f64 {
        let row = basis(x, &self.knots, &self.curvature);
        dot(&row, &self.covariance.mul_vec(&row)).max(0.).sqrt()
    }
}

// Cardinal natural cubic spline: the coefficients are the values at the knots.
// The rows of curvature give the interior second derivatives; the ends are natural.
fn basis(x: f64, knots: &[f64], curvature: &Mat) -> Vec<f64> {
    let n = knots.len();
    let i = knots
        .partition_point(|&v| v <= x)
        .saturating_sub(1)
        .min(n - 2);
    let h = knots[i + 1] - knots[i];
    let b = (x - knots[i]) / h;
    let a = 1. - b;
    let mut row = vec![0.; n];
    row[i] = a;
    row[i + 1] = b;
    let mut add = |c: &[f64], w: f64| row.iter_mut().zip(c).for_each(|(r, c)| *r += c * w);
    if i > 0 {
        add(curvature.row(i - 1), (a * a * a - a) * h * h / 6.);
    }
    if i + 2 < n {
        add(curvature.row(i), (b * b * b - b) * h * h / 6.);
    }
    row
}

pub(crate) fn fit(points: &[(f64, f64)], weights: Option<&[f64]>) -> Option<CubicFit> {
    if points.len() < 6 || points.iter().any(|(x, y)| !x.is_finite() || !y.is_finite()) {
        return None;
    }
    let mut unique: Vec<_> = points.iter().map(|p| p.0).collect();
    unique.sort_by(f64::total_cmp);
    unique.dedup();
    let k = unique.len().min(10);
    if k < 4 {
        return None;
    }
    let knots: Vec<_> = (0..k)
        .map(|i| quantile_type7(&unique, i as f64 / (k - 1) as f64))
        .collect();
    let mut q = Mat::zeros(k, k - 2);
    let mut r = Mat::zeros(k - 2, k - 2);
    for j in 0..k - 2 {
        let left = knots[j + 1] - knots[j];
        let right = knots[j + 2] - knots[j + 1];
        q[(j, j)] = 1. / left;
        q[(j + 1, j)] = -1. / left - 1. / right;
        q[(j + 2, j)] = 1. / right;
        r[(j, j)] = (left + right) / 3.;
        if j + 1 < k - 2 {
            r[(j + 1, j)] = right / 6.;
            r[(j, j + 1)] = right / 6.;
        }
    }
    // curvature = r⁻¹ qᵀ = (L Lᵀ)⁻¹ qᵀ.
    let inv_r = r.cholesky()?.lower_inverse();
    let curvature = inv_r.t().mul(&inv_r).mul(&q.t());
    // mgcv's cs penalty shrinks the two null-space directions as well.
    let (mut values, vectors) = q.mul(&curvature).symmetric_eigen();
    let mut order: Vec<_> = (0..k).collect();
    order.sort_by(|&i, &j| values[i].total_cmp(&values[j]));
    values[order[1]] = values[order[2]] * 0.1;
    values[order[0]] = values[order[1]] * 0.1;
    let penalty = Mat::recompose(&values, &vectors);

    let mut design = Mat::zeros(points.len(), k);
    for (i, &(x, _)) in points.iter().enumerate() {
        design.data[i * k..(i + 1) * k].copy_from_slice(&basis(x, &knots, &curvature));
    }
    // Separate the unpenalized intercept; the smooth sums to zero over the data.
    let means: Vec<f64> = (0..k)
        .map(|j| (0..design.rows).map(|i| design[(i, j)]).sum::<f64>() / design.rows as f64)
        .collect();
    let pivot = (0..k)
        .max_by(|&a, &b| means[a].abs().total_cmp(&means[b].abs()))
        .unwrap_or(0);
    let mut z = Mat::zeros(k, k - 1);
    for (j, i) in (0..k).filter(|&i| i != pivot).enumerate() {
        z[(i, j)] = 1.;
        z[(pivot, j)] = -means[i] / means[pivot];
    }
    let weight = |i| weights.map_or(1., |values| values[i]);
    let n = weights.map_or(points.len(), |values| {
        values.iter().filter(|&&w| w > 0.).count()
    }) as f64;
    let mass = weights.map_or(n, |values| values.iter().sum::<f64>());
    if n < 2. || !mass.is_finite() {
        return None;
    }
    let mut x = design.mul(&z);
    // Keep the spline's sum-to-zero constraint in z. Separately remove the
    // intercept from the weighted normal equations before diagonalizing.
    let weighted_means: Option<Vec<f64>> = weights.map(|_| {
        (0..k)
            .map(|j| {
                (0..design.rows)
                    .map(|i| weight(i) * design[(i, j)])
                    .sum::<f64>()
                    / mass
            })
            .collect()
    });
    if let Some(means) = &weighted_means {
        for j in 0..x.cols {
            let center = (0..k).map(|i| means[i] * z[(i, j)]).sum::<f64>();
            for i in 0..x.rows {
                x[(i, j)] = weight(i).sqrt() * (x[(i, j)] - center);
            }
        }
    }
    let inv_l = x.t().mul(&x).cholesky()?.lower_inverse();
    let (d, eigenvectors) = inv_l
        .mul(&z.t())
        .mul(&penalty)
        .mul(&z)
        .mul(&inv_l.t())
        .symmetric_eigen();
    if d.iter().any(|v| *v <= 0. || !v.is_finite()) {
        return None;
    }
    let mut transform = z.mul(&inv_l.t()).mul(&eigenvectors);
    if let Some(means) = &weighted_means {
        // The cardinal spline basis sums to one. Subtracting the same
        // constant at each knot centers each fitted basis on the intercept.
        for j in 0..transform.cols {
            let center = (0..k).map(|i| means[i] * transform[(i, j)]).sum::<f64>();
            for i in 0..k {
                transform[(i, j)] -= center;
            }
        }
    }
    let mut u = design.mul(&transform);
    if weights.is_some() {
        for i in 0..u.rows {
            for j in 0..u.cols {
                u[(i, j)] *= weight(i).sqrt();
            }
        }
    }
    let mean = points
        .iter()
        .enumerate()
        .map(|(i, p)| weight(i) * p.1)
        .sum::<f64>()
        / mass;
    let y: Vec<f64> = points
        .iter()
        .enumerate()
        .map(|(i, p)| weight(i).sqrt() * (p.1 - mean))
        .collect();
    let score = u.t().mul_vec(&y);
    let residual: f64 = y
        .iter()
        .zip(u.mul_vec(&score))
        .map(|(y, f)| (y - f) * (y - f))
        .sum();

    // In this orthonormal basis the restricted likelihood is a scalar function
    // of log(lambda), with residual variance profiled out.
    let objective = |log_lambda: f64| {
        let lambda = log_lambda.exp();
        let mut dev = residual;
        let mut log_det = 0.;
        for (&v, &s) in d.iter().zip(score.iter()) {
            let t = lambda * v;
            dev += s * s * t / (1. + t);
            log_det += (1. / t).ln_1p();
        }
        (n - 1.) * dev.max(f64::MIN_POSITIVE).ln() + log_det
    };
    let center = -d.iter().copied().fold(f64::NEG_INFINITY, f64::max).ln();
    let best = (-40..=40)
        .map(|i| center + f64::from(i))
        .min_by(|a, b| objective(*a).total_cmp(&objective(*b)))?;
    let (mut lo, mut hi) = (best - 1., best + 1.);
    for _ in 0..45 {
        let a = (2. * lo + hi) / 3.;
        let b = (lo + 2. * hi) / 3.;
        if objective(a) < objective(b) {
            hi = b;
        } else {
            lo = a;
        }
    }
    let lambda = ((lo + hi) / 2.).exp();
    let attenuation: Vec<f64> = d.iter().map(|v| 1. / (1. + lambda * v)).collect();
    let fitted: Vec<f64> = score.iter().zip(&attenuation).map(|(s, a)| s * a).collect();
    let coef: Vec<f64> = transform
        .mul_vec(&fitted)
        .iter()
        .map(|c| c + mean)
        .collect();
    let rss = residual
        + score
            .iter()
            .zip(&fitted)
            .map(|(s, f)| (s - f) * (s - f))
            .sum::<f64>();
    let phi = rss / (n - 1. - attenuation.iter().sum::<f64>()).max(1.);
    let mut covariance = Mat::recompose(&attenuation, &transform);
    for c in &mut covariance.data {
        *c = (*c + 1. / mass) * phi;
    }
    Some(CubicFit {
        knots,
        curvature,
        coef,
        covariance,
    })
}
