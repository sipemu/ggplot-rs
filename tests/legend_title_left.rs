//! A horizontal (`Top` / `Bottom`) legend's title sits left of its keys,
//! centred on their row — ggplot2's `legend.title.position = "left"`, its
//! default for a horizontal guide — so the title takes no band height.

use ggplot_rs::data::Value;
use ggplot_rs::prelude::*;

fn plot(title: &str) -> GGPlot {
    let data: Vec<(String, Vec<Value>)> = vec![
        ("x".into(), vec![Value::Float(1.0), Value::Float(2.0)]),
        ("y".into(), vec![Value::Float(1.0), Value::Float(2.0)]),
        (
            "g".into(),
            vec![Value::Str("carton A".into()), Value::Str("carton B".into())],
        ),
    ];
    GGPlot::new(data)
        .aes(Aes::new().x("x").y("y").color("g"))
        .geom_point()
        .default_titles(false)
        .guide_title(Aesthetic::Color, title)
        .legend_position(LegendPosition::Top)
}

/// `(x, y, text)` of every `<text>`.
fn texts(svg: &str) -> Vec<(f64, f64, String)> {
    let num = |tag: &str, a: &str| -> f64 {
        let k = tag.find(&format!(" {a}=\"")).unwrap() + a.len() + 3;
        tag[k..k + tag[k..].find('"').unwrap()].parse().unwrap()
    };
    svg.split("<text")
        .skip(1)
        .map(|t| {
            let (tag, rest) = t.split_once('>').unwrap();
            let text = rest.split_once("</text>").unwrap().0.to_string();
            (num(tag, "x"), num(tag, "y"), text)
        })
        .collect()
}

fn panel_top(svg: &str) -> f64 {
    let k = svg.find("data-plot=\"").unwrap() + 11;
    svg[k..].split(' ').nth(1).unwrap().parse().unwrap()
}

#[test]
fn title_sits_left_of_the_keys() {
    let svg = plot("Carton")
        .render_svg_native_with_size(480, 320)
        .unwrap();
    let t = texts(&svg);
    let title = t.iter().find(|e| e.2 == "Carton").expect("the title");
    let first = t.iter().find(|e| e.2 == "carton A").expect("a key label");
    assert!(title.0 < first.0, "title {title:?} left of {first:?}");
    assert!(
        (title.1 - first.1).abs() < 0.5,
        "same row: {title:?} {first:?}"
    );
    // no band height for the title
    let untitled = plot("").render_svg_native_with_size(480, 320).unwrap();
    assert_eq!(panel_top(&svg), panel_top(&untitled));
}
