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
