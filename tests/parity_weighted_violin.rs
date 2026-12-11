use ggplot_rs::prelude::*;

#[test]
fn violin_density_uses_observation_weights() {
    let data = vec![
        ("group".to_owned(), vec![Value::Str("A".to_owned()); 4]),
        (
            "value".to_owned(),
            [0., 0., 4., 4.].map(Value::Float).to_vec(),
        ),
        (
            "mass".to_owned(),
            [1., 1., 9., 9.].map(Value::Float).to_vec(),
        ),
    ];
    let plot = GGPlot::new(data)
        .aes(Aes::new().x("group").y("value").weight("mass"))
        .geom_violin_with(GeomViolin::default().with_bw(1.))
        .build();
    let rows = &plot.layers[0].data;
    let density = rows.column("density").unwrap();
    // R ggplot2 4.0.3 uses an FFT approximation, so allow its discretization error.
    assert!((density.first().unwrap().as_f64().unwrap() - 0.040010010).abs() < 5e-5);
    assert!((density.last().unwrap().as_f64().unwrap() - 0.359017465).abs() < 5e-5);
    assert_eq!(rows.column("n").unwrap()[0], Value::Float(4.));
}

#[test]
fn violin_density_drops_missing_weights_and_requires_positive_mass() {
    let plot = |weights| {
        GGPlot::new(vec![
            ("group".into(), vec![Value::Str("A".into()); 5]),
            (
                "value".into(),
                [-100., 0., 4., 4., 100.].map(Value::Float).to_vec(),
            ),
            ("mass".into(), weights),
        ])
        .aes(Aes::new().x("group").y("value").weight("mass"))
        .geom_violin_with(GeomViolin::default().with_bw(1.))
        .build()
    };
    let fit = |factor| {
        plot(vec![
            Value::Na,
            Value::Float(factor),
            Value::Float(4. * factor),
            Value::Float(5. * factor),
            Value::Float(f64::NAN),
        ])
    };
    let weighted = fit(1.);
    let rescaled = fit(2.);
    let rows = &weighted.layers[0].data;
    let y = rows.column("y").unwrap();
    assert_eq!(y.first(), Some(&Value::Float(0.)));
    assert_eq!(y.last(), Some(&Value::Float(4.)));
    assert_eq!(rows.column("n").unwrap()[0], Value::Float(3.));
    assert_eq!(
        rows.column("density"),
        rescaled.layers[0].data.column("density")
    );

    assert_eq!(plot(vec![Value::Float(0.); 5]).layers[0].data.nrows(), 0);
    for invalid in [-1., f64::INFINITY] {
        let mut weights = vec![Value::Float(1.); 5];
        weights[2] = Value::Float(invalid);
        assert_eq!(plot(weights).layers[0].data.nrows(), 0);
    }
}
