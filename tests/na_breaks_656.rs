//! #656 — a missing y breaks a line / path / ribbon (ggplot2) instead of
//! drawing the row at the panel's bottom edge.

use ggplot_rs::prelude::*;

fn data() -> Vec<(String, Vec<Value>)> {
    let f = |v: f64| Value::Float(v);
    vec![
        ("x".into(), (1..=5).map(|i| f(i as f64)).collect()),
        ("y".into(), vec![f(2.0), f(2.5), Value::Na, f(3.0), f(2.5)]),
        ("lo".into(), vec![f(1.0), f(1.5), Value::Na, f(2.0), f(1.5)]),
        ("hi".into(), vec![f(3.0), f(3.5), f(4.0), f(4.0), f(3.5)]),
    ]
}

fn line_marks(svg: &str) -> usize {
    svg.matches("<polyline").count()
}

#[test]
fn na_y_breaks_geom_line() {
    let split = GGPlot::new(data())
        .aes(Aes::new().x("x").y("y"))
        .geom_line()
        .render_svg_native_with_size(400, 300)
        .unwrap();
    let full = GGPlot::new(vec![
        (
            "x".into(),
            (1..=5).map(|i| Value::Float(i as f64)).collect(),
        ),
        (
            "y".into(),
            (1..=5).map(|i| Value::Float(i as f64)).collect(),
        ),
    ])
    .aes(Aes::new().x("x").y("y"))
    .geom_line()
    .render_svg_native_with_size(400, 300)
    .unwrap();
    assert_eq!(line_marks(&split), line_marks(&full) + 1, "{split}");
}

#[test]
fn na_y_breaks_geom_path() {
    let svg = GGPlot::new(data())
        .aes(Aes::new().x("x").y("y"))
        .geom_path()
        .render_svg_native_with_size(400, 300)
        .unwrap();
    let base = GGPlot::new(data())
        .aes(Aes::new().x("x").y("hi"))
        .geom_path()
        .render_svg_native_with_size(400, 300)
        .unwrap();
    assert_eq!(line_marks(&svg), line_marks(&base) + 1, "{svg}");
}

#[test]
fn na_ymin_splits_geom_ribbon() {
    let polys = |svg: &str| svg.matches("<polygon").count();
    let split = GGPlot::new(data())
        .aes(Aes::new().x("x").ymin("lo").ymax("hi"))
        .geom_ribbon()
        .render_svg_native_with_size(400, 300)
        .unwrap();
    let whole = GGPlot::new(data())
        .aes(Aes::new().x("x").ymin("hi").ymax("hi"))
        .geom_ribbon()
        .render_svg_native_with_size(400, 300)
        .unwrap();
    assert_eq!(polys(&split), polys(&whole) + 1, "{split}");
}

#[test]
fn na_ymin_splits_geom_stepribbon() {
    let polys = |svg: &str| svg.matches("<polygon").count();
    let split = GGPlot::new(data())
        .aes(Aes::new().x("x").ymin("lo").ymax("hi"))
        .geom_stepribbon()
        .render_svg_native_with_size(400, 300)
        .unwrap();
    let whole = GGPlot::new(data())
        .aes(Aes::new().x("x").ymin("hi").ymax("hi"))
        .geom_stepribbon()
        .render_svg_native_with_size(400, 300)
        .unwrap();
    assert_eq!(polys(&split), polys(&whole) + 1, "{split}");
}

#[test]
fn a_discrete_x_keeps_its_na_while_a_missing_y_breaks_the_line() {
    // Discrete position columns keep `Na` (it can be a level); only the
    // numeric y turns into a break.
    let s = |v: &str| Value::Str(v.into());
    let f = |v: f64| Value::Float(v);
    let data = vec![
        (
            "x".to_string(),
            vec![s("a"), s("b"), s("c"), s("d"), s("e")],
        ),
        (
            "y".to_string(),
            vec![f(1.0), f(2.0), Value::Na, f(3.0), f(2.0)],
        ),
    ];
    let svg = GGPlot::new(data)
        .aes(Aes::new().x("x").y("y"))
        .geom_line()
        .render_svg_native_with_size(400, 300)
        .unwrap();
    assert_eq!(svg.matches("gg-mark gg-line").count(), 2, "{svg}");
}
