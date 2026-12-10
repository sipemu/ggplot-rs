use ggplot_rs::prelude::*;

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
