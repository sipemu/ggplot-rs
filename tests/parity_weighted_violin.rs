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
