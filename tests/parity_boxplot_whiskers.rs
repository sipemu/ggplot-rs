use ggplot_rs::prelude::*;

#[test]
fn short_boxplot_whiskers_reach_at_least_the_hinges() {
    let data = vec![
        ("group".to_owned(), vec![Value::Str("A".to_owned()); 4]),
        (
            "value".to_owned(),
            [0., 1., 2., 3.].map(Value::Float).to_vec(),
        ),
    ];
    let plot = GGPlot::new(data)
        .aes(Aes::new().x("group").y("value"))
        .geom_boxplot_with(GeomBoxplot::default().with_coef(0.))
        .build();
    let rows = &plot.layers[0].data;
    assert_eq!(rows.column("ymin").unwrap(), [Value::Float(0.75)]);
    assert_eq!(rows.column("ymax").unwrap(), [Value::Float(2.25)]);
    assert_eq!(
        rows.column("outliers").unwrap(),
        [Value::Str("0, 3".into())]
    );
}
