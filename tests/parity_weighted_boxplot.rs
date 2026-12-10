use ggplot_rs::prelude::*;

#[test]
fn boxplot_uses_weights_in_its_hinges_and_effective_count() {
    let data = vec![
        ("group".to_owned(), vec![Value::Str("A".to_owned()); 5]),
        (
            "value".to_owned(),
            [0., 1., 2., 3., 10.].map(Value::Float).to_vec(),
        ),
        (
            "mass".to_owned(),
            [1., 1., 1., 1., 20.].map(Value::Float).to_vec(),
        ),
    ];
    let plot = GGPlot::new(data)
        .aes(Aes::new().x("group").y("value").weight("mass"))
        .geom_boxplot()
        .build();
    let rows = &plot.layers[0].data;
    for name in ["ymin", "lower", "middle", "upper", "ymax", "notchupper"] {
        assert_eq!(rows.column(name).unwrap(), [Value::Float(10.)], "{name}");
    }
    assert_eq!(rows.column("n").unwrap(), [Value::Float(24.)]);
}
