use ggplot_rs::prelude::*;

#[test]
fn automatic_loess_ignores_a_zero_weight_outlier() {
    let data = vec![
        (
            "time".to_owned(),
            (0..60).map(|x| Value::Float(f64::from(x))).collect(),
        ),
        (
            "response".to_owned(),
            (0..60)
                .map(|i| Value::Float(if i == 30 { 100. } else { 0. }))
                .collect(),
        ),
        (
            "mass".to_owned(),
            (0..60)
                .map(|i| Value::Float(if i == 30 { 0. } else { 1. }))
                .collect(),
        ),
    ];
    let plot = GGPlot::new(data)
        .aes(Aes::new().x("time").y("response").weight("mass"))
        .geom_smooth()
        .build();
    let rows = &plot.layers[0].data;
    assert_eq!(rows.nrows(), 80);
    for column in ["y", "ymin", "ymax"] {
        assert!(rows
            .column(column)
            .unwrap()
            .iter()
            .all(|value| value.as_f64().unwrap().abs() < 1e-12));
    }
}

#[test]
fn loess_drops_missing_weights_and_rejects_invalid_fits() {
    let plot = |weights| {
        GGPlot::new(vec![
            ("time".into(), (0..60).map(Value::Integer).collect()),
            ("response".into(), vec![Value::Float(4.); 60]),
            ("mass".into(), weights),
        ])
        .aes(Aes::new().x("time").y("response").weight("mass"))
        .geom_smooth()
        .build()
    };

    // Sparse positive weights leave some local neighborhoods with no mass.
    // A constant response must stay constant throughout the fitted domain.
    let mut weights = vec![Value::Float(0.); 60];
    weights[0] = Value::Na;
    weights[59] = Value::Float(f64::NAN);
    weights[1..4].clone_from_slice(&[1., 2., 4.].map(Value::Float));
    let built = plot(weights);
    let rows = &built.layers[0].data;
    let x = rows.column("x").unwrap();
    assert_eq!(x[0], Value::Float(1.));
    assert_eq!(x[79], Value::Float(58.));
    for column in ["y", "ymin", "ymax"] {
        assert!(rows
            .column(column)
            .unwrap()
            .iter()
            .all(|value| (value.as_f64().unwrap() - 4.).abs() < 1e-8));
    }

    assert_eq!(plot(vec![Value::Float(0.); 60]).layers[0].data.nrows(), 0);
    for invalid in [-1., f64::INFINITY] {
        let mut weights = vec![Value::Float(1.); 60];
        weights[30] = Value::Float(invalid);
        assert_eq!(plot(weights).layers[0].data.nrows(), 0);
    }
}
