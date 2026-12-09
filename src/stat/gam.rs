//! Gaussian identity-link GAM, matching ggplot2's s(x, bs="cs") with REML.
use super::qq::quantile_type7;
use nalgebra::{DMatrix, DVector};

pub(crate) struct CubicFit {
    knots: Vec<f64>,
    curvature: DMatrix<f64>,
    coef: DVector<f64>,
    covariance: DMatrix<f64>,
}

impl CubicFit {
    pub(crate) fn domain(&self) -> (f64, f64) {
        (self.knots[0], self.knots[self.knots.len() - 1])
    }
    pub(crate) fn predict(&self, x: f64) -> f64 {
        basis(x, &self.knots, &self.curvature).dot(&self.coef)
    }
    pub(crate) fn se(&self, x: f64) -> f64 {
        let row = basis(x, &self.knots, &self.curvature);
        row.dot(&(&self.covariance * &row)).max(0.).sqrt()
    }
}

// Cardinal natural cubic spline: the coefficients are the values at the knots.
// The rows of curvature give the interior second derivatives; the ends are natural.
fn basis(x: f64, knots: &[f64], curvature: &DMatrix<f64>) -> DVector<f64> {
    let n = knots.len();
    let i = knots
        .partition_point(|&v| v <= x)
        .saturating_sub(1)
        .min(n - 2);
    let h = knots[i + 1] - knots[i];
    let b = (x - knots[i]) / h;
    let a = 1. - b;
    let mut row = DVector::zeros(n);
    row[i] = a;
    row[i + 1] = b;
    if i > 0 {
        row += curvature.row(i - 1).transpose() * ((a * a * a - a) * h * h / 6.);
    }
    if i + 2 < n {
        row += curvature.row(i).transpose() * ((b * b * b - b) * h * h / 6.);
    }
    row
}

pub(crate) fn fit(points: &[(f64, f64)]) -> Option<CubicFit> {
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
    let mut q = DMatrix::zeros(k, k - 2);
    let mut r = DMatrix::zeros(k - 2, k - 2);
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
    let curvature = r.cholesky()?.solve(&q.transpose());
    // mgcv's cs penalty shrinks the two null-space directions as well.
    let mut eig = (&q * &curvature).symmetric_eigen();
    let mut order: Vec<_> = (0..k).collect();
    order.sort_by(|&i, &j| eig.eigenvalues[i].total_cmp(&eig.eigenvalues[j]));
    eig.eigenvalues[order[1]] = eig.eigenvalues[order[2]] * 0.1;
    eig.eigenvalues[order[0]] = eig.eigenvalues[order[1]] * 0.1;
    let penalty = eig.recompose();

    let mut design = DMatrix::zeros(points.len(), k);
    for (i, &(x, _)) in points.iter().enumerate() {
        design
            .row_mut(i)
            .copy_from(&basis(x, &knots, &curvature).transpose());
    }
    // Separate the unpenalized intercept; the smooth sums to zero over the data.
    let means = design.row_mean();
    let pivot = means.transpose().iamax();
    let mut z = DMatrix::zeros(k, k - 1);
    for (j, i) in (0..k).filter(|&i| i != pivot).enumerate() {
        z[(i, j)] = 1.;
        z[(pivot, j)] = -means[i] / means[pivot];
    }
    let x = &design * &z;
    let inv_l = (x.transpose() * &x).cholesky()?.l().try_inverse()?;
    let eig = (&inv_l * z.transpose() * penalty * &z * inv_l.transpose()).symmetric_eigen();
    let d = eig.eigenvalues;
    if d.iter().any(|v| *v <= 0. || !v.is_finite()) {
        return None;
    }
    let transform = z * inv_l.transpose() * eig.eigenvectors;
    let u = design * &transform;
    let n = points.len() as f64;
    let mean = points.iter().map(|p| p.1).sum::<f64>() / n;
    let y = DVector::from_iterator(points.len(), points.iter().map(|p| p.1 - mean));
    let score = u.transpose() * &y;
    let residual = (&y - &u * &score).norm_squared();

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
    let center = -d.max().ln();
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
    let attenuation = d.map(|v| 1. / (1. + lambda * v));
    let fitted = score.component_mul(&attenuation);
    let coef = &transform * &fitted + DVector::from_element(k, mean);
    let rss = residual + (&score - &fitted).norm_squared();
    let phi = rss / (n - 1. - attenuation.sum()).max(1.);
    let covariance = (DMatrix::from_element(k, k, 1. / n)
        + &transform * DMatrix::from_diagonal(&attenuation) * transform.transpose())
        * phi;
    Some(CubicFit {
        knots,
        curvature,
        coef,
        covariance,
    })
}
