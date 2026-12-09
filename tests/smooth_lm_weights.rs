use ggplot_rs::prelude::*;
#[test]
fn zero_weight_outlier_does_not_tilt_the_line_or_its_band() {
    let p = GGPlot::new(vec![
        ("x".into(), [0., 1., 2., 3., 4.].map(Value::Float).to_vec()),
        ("y".into(), [0., 0., 0., 0., 10.].map(Value::Float).to_vec()),
        ("w".into(), [1., 2., 1., 3., 0.].map(Value::Float).to_vec()),
    ])
    .aes(Aes::new().x("x").y("y").weight("w"))
    .geom_smooth_with(GeomSmooth {
        method: SmoothMethod::Lm,
        ..Default::default()
    })
    .build();
    let d = &p.layers[0].data;
    assert_eq!(d.column("x").unwrap().last(), Some(&Value::Float(4.)));
    for col in ["y", "ymin", "ymax"] {
        assert_eq!(d.column(col).unwrap(), vec![Value::Float(0.); 80]);
    }
}

#[test]
fn weighted_estimates_and_confidence_limits_match_predict_lm() {
    let d = GGPlot::new(vec![
        ("x".into(), [0., 1., 2., 3., 4.].map(Value::Float).to_vec()),
        ("y".into(), [1., 3., 1., 6., 10.].map(Value::Float).to_vec()),
        ("w".into(), [1., 2., 4., 1., 0.].map(Value::Float).to_vec()),
    ])
    .aes(Aes::new().x("x").y("y").weight("w"))
    .geom_smooth_with(GeomSmooth {
        method: SmoothMethod::Lm,
        n_points: 3,
        ..Default::default()
    })
    .build();
    for (col, reference) in [
        ("y", [0.914893617, 2.404255319, 3.893617021]),
        ("ymin", [-9.298516755, -2.796158696, -10.143372900]),
        ("ymax", [11.128303989, 7.604669334, 17.930606942]),
    ] {
        for (v, r) in d.layers[0].data.column(col).unwrap().iter().zip(reference) {
            assert!((v.as_f64().unwrap() - r).abs() < 1e-6);
        }
    }
}
