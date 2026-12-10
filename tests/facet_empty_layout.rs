use ggplot_rs::prelude::*;

fn data(facet: &str, x: &[f64]) -> Vec<(String, Vec<Value>)> {
    vec![
        ("x".into(), x.iter().copied().map(Value::Float).collect()),
        ("y".into(), x.iter().map(|_| Value::Float(1.)).collect()),
        (
            "facet".into(),
            x.iter().map(|_| Value::Str(facet.into())).collect(),
        ),
    ]
}

#[test]
fn scale_limits_keep_layout_levels_from_plot_and_layer_data() {
    let plot = || {
        GGPlot::new(data("A", &[0., 1.]))
            .aes(Aes::new().x("x").y("y"))
            .geom_point()
            .geom_point()
            .layer_data(data("B", &[10., 11.]))
    };
    for faceted in [
        plot().facet_wrap("facet", Some(2)),
        plot().facet_grid(None, Some("facet")),
    ] {
        let built = faceted.xlim(0., 2.).build();
        let labels: Vec<_> = built
            .panels
            .iter()
            .map(|panel| panel.label.as_str())
            .collect();
        assert_eq!(labels, ["A", "B"]);
        assert_eq!(built.panels_data[0][0].nrows(), 2);
        assert!(built.panels_data[1].iter().all(|layer| layer.nrows() == 0));
    }
}
