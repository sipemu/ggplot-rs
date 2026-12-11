use ggplot_rs::prelude::*;
use ggplot_rs::stat::smooth::SmoothMethod;

#[test]
fn automatic_gam_does_not_fit_zero_weight_responses() {
    let mut x = Vec::new();
    let mut y = Vec::new();
    let mut weights = Vec::new();
    for i in 0..1000 {
        let value = f64::from(i) / 100.;
        let omit = (400..600).contains(&i);
        x.push(Value::Float(value));
        y.push(Value::Float(value.sin() + if omit { 10. } else { 0. }));
        weights.push(Value::Float(if omit { 0. } else { 1. }));
    }
    let plot = GGPlot::new(vec![
        ("time".to_owned(), x),
        ("response".to_owned(), y),
        ("mass".to_owned(), weights),
    ])
    .aes(Aes::new().x("time").y("response").weight("mass"))
    .geom_smooth()
    .build();
    let rows = &plot.layers[0].data;
    assert_eq!(rows.nrows(), 80);
    // The corresponding ggplot2 4.0.3 REML fit predicts -0.933260995.
    let actual = rows.column("y").unwrap()[40].as_f64().unwrap();
    assert!((actual - (-0.933260995)).abs() < 1e-4, "{actual}");
}

#[test]
fn gam_uses_positive_weights_and_drops_missing_weights() {
    let plot = |weights| {
        GGPlot::new(vec![
            ("time".into(), (0..20).map(Value::Integer).collect()),
            (
                "response".into(),
                (0..20)
                    .map(|i| Value::Float((f64::from(i) / 4.).sin()))
                    .collect(),
            ),
            ("mass".into(), weights),
        ])
        .aes(Aes::new().x("time").y("response").weight("mass"))
        .geom_smooth_with(GeomSmooth {
            method: SmoothMethod::Gam,
            ..GeomSmooth::default()
        })
        .build()
    };
    let fit = |factor| {
        let mut weights: Vec<Value> = (0..20)
            .map(|i| Value::Float(if i < 10 { 2. } else { 3. } * factor))
            .collect();
        weights[0] = Value::Na;
        weights[19] = Value::Float(f64::NAN);
        plot(weights)
    };
    let weighted = fit(1.);
    let rescaled = fit(5.);
    let first = &weighted.layers[0].data;
    let second = &rescaled.layers[0].data;
    let x = first.column("x").unwrap();
    assert_eq!(x[0], Value::Float(1.));
    assert_eq!(x[79], Value::Float(18.));
    for column in ["y", "ymin", "ymax"] {
        for (a, b) in first
            .column(column)
            .unwrap()
            .iter()
            .zip(second.column(column).unwrap())
        {
            assert!((a.as_f64().unwrap() - b.as_f64().unwrap()).abs() < 1e-7);
        }
    }

    // A single positive prior weight gives neither spline nor linear support.
    let mut weights = vec![Value::Float(0.); 20];
    weights[10] = Value::Float(1.);
    assert_eq!(plot(weights).layers[0].data.nrows(), 0);
    for invalid in [-1., f64::INFINITY] {
        let mut weights = vec![Value::Float(1.); 20];
        weights[10] = Value::Float(invalid);
        assert_eq!(plot(weights).layers[0].data.nrows(), 0);
    }
}
