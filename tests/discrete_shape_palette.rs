use ggplot_rs::prelude::*;

#[test]
fn seventh_shape_has_a_label_but_no_point() {
    let x: Vec<_> = (1..=7).map(Value::Integer).collect();
    let g: Vec<_> = ('A'..='G').map(|c| Value::Str(c.to_string())).collect();
    let plot = || {
        GGPlot::new(vec![("x".into(), x.clone()), ("g".into(), g.clone())])
            .aes(Aes::new().x("x").y("x").shape("g"))
            .geom_point()
    };
    let built = plot().build();
    let shapes: Vec<_> = ('A'..='G')
        .map(|c| built.scales.map_shape(&Value::Str(c.to_string())).unwrap())
        .collect();
    use PointShape::*;
    assert_eq!(
        shapes,
        [Circle, Triangle, Square, Plus, SquareCross, Asterisk, Blank]
    );
    let (svg, warnings) = plot().render_svg_native_with_warnings(600, 400).unwrap();
    assert_eq!(svg.matches("data-geom=\"point\"").count(), 6);
    assert!(svg.contains(">G</text>"));
    assert!(warnings.iter().any(|w| w.contains("6 levels")));
}
