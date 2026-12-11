use ggplot_rs::prelude::*;

fn data(group: &str) -> Vec<(String, Vec<Value>)> {
    vec![
        ("x".into(), vec![Value::Float(1.), Value::Float(2.)]),
        ("y".into(), vec![Value::Float(1.), Value::Float(2.)]),
        ("group".into(), vec![Value::Str(group.into()); 2]),
    ]
}

fn legend(show_points: Option<bool>, show_lines: Option<bool>) -> (usize, usize) {
    let mut plot = GGPlot::new(data("A"))
        .aes(Aes::new().x("x").y("y").color("group"))
        .geom_point();
    if let Some(show) = show_points {
        plot = plot.show_legend(show);
    }
    plot = plot.geom_line().layer_data(data("B"));
    if let Some(show) = show_lines {
        plot = plot.show_legend_for(Aesthetic::Color, show);
    }
    let svg = plot
        .svg_semantic_classes(true)
        .render_svg_native_with_size(576, 384)
        .unwrap();
    let keys: Vec<_> = svg
        .split('<')
        .filter_map(|tag| tag.split('>').next())
        .filter(|tag| tag.contains("gg-legend-key"))
        .collect();
    (
        keys.iter().filter(|tag| tag.starts_with("circle ")).count(),
        keys.iter()
            .filter(|tag| tag.starts_with("polyline "))
            .count(),
    )
}

#[test]
fn automatic_keys_only_draw_layers_with_the_matching_level() {
    assert_eq!(legend(None, None), (1, 1));
    assert_eq!(legend(Some(true), Some(true)), (2, 2));
    assert_eq!(legend(Some(false), Some(true)), (0, 2));
}
