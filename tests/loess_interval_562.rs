//! #562: geom_smooth(method = "loess")'s interval is pointwise, as R's
//! predict.loess(se = TRUE) — wide where data are sparse (the ends), not a
//! constant band.

use ggplot_rs::prelude::*;

#[test]
fn loess_interval_matches_r() {
    // R: x <- (0:59) / 6; y <- sin(x) + ((0:59 * 13) %% 17 - 8) / 20
    //    layer_data(ggplot(...) + geom_smooth(method = "loess"))
    let x: Vec<f64> = (0..60).map(|i| i as f64 / 6.0).collect();
    let y: Vec<f64> = (0..60)
        .map(|i| (i as f64 / 6.0).sin() + (((i * 13) % 17) as f64 - 8.0) / 20.0)
        .collect();
    let built = GGPlot::new(vec![
        ("x".to_string(), x.into_iter().map(Value::Float).collect()),
        ("y".to_string(), y.into_iter().map(Value::Float).collect()),
    ])
    .aes(Aes::new().x("x").y("y"))
    .geom_smooth()
    .build();
    let d = &built.layers[0].data;
    let col = |c: &str| -> Vec<f64> {
        d.column(c)
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect()
    };
    let (ys, lo, hi) = (col("y"), col("ymin"), col("ymax"));
    // R's rows 1, 20, 40, 80: (y, ymin, ymax)
    let r = [
        (0, 0.4912275092, 0.1185257447, 0.8639292738),
        (19, 0.3353702363, 0.1526815704, 0.5180589021),
        (39, -0.8406779804, -1.0415210227, -0.6398349381),
        (79, -0.1625643530, -0.5352661175, 0.2101374115),
    ];
    for (i, fy, fmin, fmax) in r {
        // R approximates δ₁/δ₂ (statistics = "approximate"); the fit is exact.
        let half_r = (fmax - fmin) / 2.0;
        let half = (hi[i] - lo[i]) / 2.0;
        assert!(
            (ys[i] - fy).abs() < 2e-3,
            "row {}: fit {} vs R {fy}",
            i + 1,
            ys[i]
        );
        assert!(
            (half - half_r).abs() / half_r < 0.005,
            "row {}: half-width {half} vs R {half_r}",
            i + 1
        );
    }
}

#[test]
fn auto_smooth_uses_the_largest_group_across_panels() {
    fn fits(n: usize, method: SmoothMethod) -> Vec<Value> {
        let mut x = Vec::new();
        let mut y = Vec::new();
        let mut panel = Vec::new();
        for (label, size) in [("big", n), ("small", 20)] {
            for i in 0..size {
                let t = i as f64 / size as f64;
                x.push(Value::Float(t));
                y.push(Value::Float((9.0 * t).sin()));
                panel.push(Value::Str(label.into()));
            }
        }
        let plot = GGPlot::new(vec![
            ("x".into(), x),
            ("y".into(), y),
            ("panel".into(), panel),
        ])
        .aes(Aes::new().x("x").y("y"))
        .geom_smooth_with(GeomSmooth {
            method,
            se: false,
            ..Default::default()
        })
        .facet_wrap("panel", None)
        .build();
        plot.layers[0].data.column("y").unwrap().to_vec()
    }
    for (n, method) in [
        (999, SmoothMethod::Loess { span: 0.75 }),
        (1000, SmoothMethod::Gam),
    ] {
        let auto = fits(n, SmoothMethod::Auto);
        assert_eq!(auto.len(), 160);
        assert_eq!(auto, fits(n, method));
    }
}
