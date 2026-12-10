use ggplot_rs::prelude::*;

fn errorbars() -> GGPlot {
    let vals = |values: [f64; 2]| values.into_iter().map(Value::Float).collect();
    GGPlot::new(vec![
        ("x".into(), vals([1., 2.])),
        ("lo".into(), vals([1., 2.])),
        ("hi".into(), vals([4., 9.])),
    ])
    .aes(Aes::new().x("x").ymin("lo").ymax("hi"))
    .geom_errorbar()
}

fn stems(svg: &str) -> usize {
    svg.split("<polyline")
        .skip(1)
        .filter_map(|node| node.split('>').next())
        .filter(|tag| tag.contains("data-geom=\"errorbar\""))
        .filter_map(|tag| tag.split_once("points=\"")?.1.split('"').next())
        .map(|points| {
            let points: Vec<_> = points
                .split_whitespace()
                .map(|point| point.split_once(',').unwrap())
                .collect();
            points
                .iter()
                .zip(points.iter().skip(1))
                .filter(|(a, b)| a.0 == b.0 && a.1 != b.1)
                .count()
        })
        .sum()
}

#[test]
fn scale_limits_censor_endpoints_and_coordinate_zoom_keeps_them() {
    let limited = errorbars().ylim(0., 5.).build();
    let zoomed = errorbars()
        .coord_cartesian_zoom(None, Some((0., 5.)))
        .build();
    assert_eq!(
        limited.layers[0].data.column("ymax").unwrap(),
        &[Value::Float(4.), Value::Na]
    );
    assert_eq!(
        zoomed.layers[0].data.column("ymax").unwrap(),
        &[Value::Float(4.), Value::Float(9.)]
    );

    // ggplot2 4.0.3 also preserves the second interval's in-range cap.
    let limited = errorbars()
        .ylim(0., 5.)
        .render_svg_native_with_size(576, 384)
        .unwrap();
    let zoomed = errorbars()
        .coord_cartesian_zoom(None, Some((0., 5.)))
        .render_svg_native_with_size(576, 384)
        .unwrap();
    assert_eq!(stems(&limited), 1);
    assert_eq!(limited.matches("data-geom=\"errorbar\"").count(), 2);
    assert_eq!(stems(&zoomed), 2);
}
