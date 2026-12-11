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

#[test]
fn errorbar_caps_are_independently_censored_in_both_orientations() {
    let vals = |values: [f64; 4]| values.into_iter().map(Value::Float).collect();
    let plot = || {
        GGPlot::new(vec![
            ("slot".into(), vals([1., 2., 3., 4.])),
            ("lo".into(), vals([1., -1., 2., -1.])),
            ("hi".into(), vals([4., 4., 9., 9.])),
        ])
    };
    let vertical = || {
        plot()
            .aes(Aes::new().x("slot").ymin("lo").ymax("hi"))
            .geom_errorbar()
            .ylim(0., 5.)
    };
    let horizontal = || {
        plot()
            .aes(Aes::new().y("slot").xmin("lo").xmax("hi"))
            .geom_errorbarh()
            .xlim(0., 5.)
    };
    let expected_low = [Value::Float(1.), Value::Na, Value::Float(2.), Value::Na];
    let expected_high = [Value::Float(4.), Value::Float(4.), Value::Na, Value::Na];
    let built = horizontal().build();
    let layer = &built.layers[0].data;
    assert_eq!(layer.column("xmin").unwrap(), &expected_low);
    assert_eq!(layer.column("xmax").unwrap(), &expected_high);

    // One full interval and two cap-only marks survive. Neither cap survives row four.
    for (plot, glyph) in [(vertical(), "errorbar"), (horizontal(), "errorbarh")] {
        let svg = plot.render_svg_native_with_size(576, 384).unwrap();
        assert_eq!(svg.matches(&format!("data-geom=\"{glyph}\"")).count(), 3);
    }
}
