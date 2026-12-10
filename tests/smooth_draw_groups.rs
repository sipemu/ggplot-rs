use ggplot_rs::prelude::*;
use ggplot_rs::stat::smooth::SmoothMethod;

#[test]
fn same_colour_does_not_join_distinct_fitted_groups() {
    let nums = |values: [f64; 6]| values.into_iter().map(Value::Float).collect();
    let cats = |values: [&str; 6]| values.into_iter().map(|s| Value::Str(s.into())).collect();
    let svg = GGPlot::new(vec![
        ("x".into(), nums([0., 1., 2., 0., 1., 2.])),
        ("y".into(), nums([10., 10., 10., 20., 20., 20.])),
        ("series".into(), cats(["a", "a", "a", "b", "b", "b"])),
        ("tone".into(), cats(["same"; 6])),
    ])
    .aes(Aes::new().x("x").y("y").group("series").color("tone"))
    .geom_smooth_with(GeomSmooth {
        method: SmoothMethod::Lm,
        se: false,
        ..GeomSmooth::default()
    })
    .render_svg_native_with_size(576, 384)
    .unwrap();

    // ggplot2 draws each of the two horizontal fits without a connector.
    let mut levels = std::collections::BTreeSet::new();
    for node in svg.split("<polyline").skip(1) {
        let attributes = node.split('>').next().unwrap();
        if !attributes.contains("data-geom=\"smooth\"") {
            continue;
        }
        let points = attributes
            .split_once("points=\"")
            .unwrap()
            .1
            .split('"')
            .next()
            .unwrap();
        let mut ys = points
            .split_whitespace()
            .map(|point| point.split_once(',').unwrap().1);
        let first = ys.next().unwrap();
        assert!(ys.all(|y| y == first), "connected distinct fitted groups");
        levels.insert(first);
    }
    assert_eq!(levels.len(), 2);
}
