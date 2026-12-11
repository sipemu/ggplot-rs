use ggplot_rs::position::dodge2::PositionDodge2;
use ggplot_rs::prelude::*;

#[test]
fn dodge2_uses_overlapping_extents_and_preserves_relative_widths() {
    let vals = |values: [f64; 2]| values.into_iter().map(Value::Float).collect();
    let plot = GGPlot::new(vec![
        ("x".into(), vals([1., 1.5])),
        ("left".into(), vals([0., 1.])),
        ("right".into(), vals([2., 2.])),
        ("base".into(), vals([0., 0.])),
        ("top".into(), vals([1., 2.])),
    ])
    .aes(
        Aes::new()
            .x("x")
            .xmin("left")
            .xmax("right")
            .ymin("base")
            .ymax("top"),
    )
    .geom_rect()
    .position(PositionDodge2::new(0.).with_width(0.9))
    .build();

    // ggplot2 4.0.3 packs these widths in the ratio 2:1.
    let layer = &plot.layers[0].data;
    assert_eq!(
        layer.column("x").unwrap(),
        &[Value::Float(0.75), Value::Float(1.5)]
    );
    assert_eq!(
        layer.column("xmin").unwrap(),
        &[Value::Float(0.25), Value::Float(1.25)]
    );
    assert_eq!(
        layer.column("xmax").unwrap(),
        &[Value::Float(1.25), Value::Float(1.75)]
    );
}
