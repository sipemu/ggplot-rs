use ggplot_rs::prelude::*;

#[test]
fn derived_outlines_use_the_layer_fill_without_changing_other_layers() {
    let plot = || {
        GGPlot::new(vec![
            (
                "g".into(),
                vec![Value::Str("A".into()), Value::Str("B".into())],
            ),
            ("y".into(), vec![Value::Float(1.), Value::Float(2.)]),
        ])
        .aes(Aes::new().x("g").y("y").fill("g"))
        .geom_col()
        .layer_aes(Aes::new().after_scale_color_from_fill(0.))
        .geom_col()
        .layer_aes(Aes::new().color("g"))
        .scale_fill_manual(vec![
            ("A", RGBAColor::new(255, 0, 0)),
            ("B", RGBAColor::new(0, 0, 255)),
        ])
        .scale_color_manual(vec![
            ("A", RGBAColor::new(0, 255, 0)),
            ("B", RGBAColor::new(0, 255, 0)),
        ])
    };
    let built = plot().build();
    assert!(built.layers[0].data.has_column("color"));
    assert_eq!(
        built
            .scales
            .map_color(&Aesthetic::Color, &Value::Str("A".into())),
        Some((0, 255, 0))
    );
    let svg = plot().render_svg_native_with_size(576, 384).unwrap();
    let columns: Vec<_> = svg
        .split('<')
        .filter_map(|tag| tag.split('>').next())
        .filter(|tag| tag.starts_with("rect ") && tag.contains("data-geom=\"col\""))
        .collect();
    assert_eq!(columns.len(), 4);
    assert!(columns[0].contains("fill=\"#FF0000\"") && columns[0].contains("stroke=\"#FF0000\""));
    assert!(columns[1].contains("fill=\"#0000FF\"") && columns[1].contains("stroke=\"#0000FF\""));
    assert!(columns[2..]
        .iter()
        .all(|tag| tag.contains("stroke=\"#00FF00\"")));
}
