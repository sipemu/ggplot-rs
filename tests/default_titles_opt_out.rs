//! `GGPlot::default_titles(false)`: unnamed scales stay untitled instead of
//! taking the mapped column's name (ggplot2's default, since 0.72) — for
//! callers whose column names are generated aliases.

use ggplot_rs::data::Value;
use ggplot_rs::prelude::*;

fn data() -> Vec<(String, Vec<Value>)> {
    vec![
        ("c0".into(), vec![Value::Float(1.0), Value::Float(2.0)]),
        ("c1".into(), vec![Value::Float(3.0), Value::Float(4.0)]),
        (
            "cat".into(),
            vec![Value::Str("A".into()), Value::Str("B".into())],
        ),
    ]
}

fn texts(svg: &str) -> Vec<String> {
    svg.split("<text")
        .skip(1)
        .filter_map(|t| Some(t.split_once('>')?.1.split_once("</text>")?.0.to_string()))
        .collect()
}

fn plot() -> GGPlot {
    GGPlot::new(data())
        .aes(Aes::new().x("c0").y("c1").color("cat"))
        .geom_point()
}

#[test]
fn default_titles_name_the_columns() {
    let t = texts(&plot().render_svg_native_with_size(400, 300).unwrap());
    for want in ["c0", "c1", "cat"] {
        assert!(t.iter().any(|s| s == want), "{want} missing in {t:?}");
    }
}

#[test]
fn opt_out_leaves_unnamed_scales_untitled() {
    let t = texts(
        &plot()
            .default_titles(false)
            .render_svg_native_with_size(400, 300)
            .unwrap(),
    );
    for gone in ["c0", "c1", "cat"] {
        assert!(!t.iter().any(|s| s == gone), "{gone} in {t:?}");
    }
    // explicit titles still apply
    let t = texts(
        &plot()
            .default_titles(false)
            .xlab("Price")
            .render_svg_native_with_size(400, 300)
            .unwrap(),
    );
    assert!(
        t.iter().any(|s| s == "Price") && !t.iter().any(|s| s == "c1"),
        "{t:?}"
    );
}
