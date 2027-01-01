//! A discrete colour scale's `with_breaks` (#673): the legend lists only the
//! named levels; the others are still drawn in their own colour.

use ggplot_rs::prelude::*;
use ggplot_rs::scale::manual::ScaleManual;

fn plot() -> GGPlot {
    let n = 12;
    let (mut x, mut y, mut g) = (vec![], vec![], vec![]);
    for s in 0..n {
        for i in 0..3 {
            x.push(Value::Float(i as f64));
            y.push(Value::Float(s as f64 + i as f64));
            g.push(Value::Str(format!("s{s:02}")));
        }
    }
    GGPlot::new(vec![
        ("x".to_string(), x),
        ("y".to_string(), y),
        ("g".to_string(), g),
    ])
    .aes(Aes::new().x("x").y("y").color("g"))
    .geom_line()
}

fn listed(svg: &str) -> Vec<String> {
    let mut at: Vec<(usize, String)> = (0..12)
        .map(|s| format!("s{s:02}"))
        .filter_map(|l| Some((svg.find(&format!(">{l}</text>"))?, l)))
        .collect();
    at.sort();
    at.into_iter().map(|a| a.1).collect()
}

fn lines(svg: &str) -> usize {
    (0..12)
        .filter(|s| svg.contains(&format!("data-series=\"s{s:02}\"")))
        .count()
}

#[test]
fn the_legend_lists_only_the_breaks_in_their_order() {
    let all = plot().render_svg_native_with_size(640, 400).unwrap();
    assert_eq!(listed(&all).len(), 12);
    let names = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let scale = || {
        ScaleColorDiscrete::new(Aesthetic::Color).with_palette(vec![RGBAColor::new(196, 200, 208)])
    };
    let svg = plot()
        .scale_color(scale().with_breaks(names(&["s07", "s02", "gone"])))
        .render_svg_native_with_size(640, 400)
        .unwrap();
    assert_eq!(listed(&svg), ["s07", "s02"], "{svg}");
    assert_eq!(lines(&svg), 12, "{svg}");

    let red = RGBAColor::new(200, 0, 0);
    let manual = ScaleManual::new(
        Aesthetic::Color,
        vec![("s03", red), ("s00", RGBAColor::new(196, 200, 208))],
    );
    let svg = plot()
        .scale_color(manual.with_breaks(names(&["s03"])))
        .render_svg_native_with_size(640, 400)
        .unwrap();
    assert_eq!(listed(&svg), ["s03"], "{svg}");
    assert_eq!(lines(&svg), 12, "{svg}");
}

#[test]
fn no_listed_level_means_no_legend() {
    let x1 = |svg: &str| -> f64 {
        // the panel's right end: the largest x of a line's points
        svg.match_indices("points=\"")
            .flat_map(|(i, m)| {
                let s = &svg[i + m.len()..];
                s[..s.find('"').unwrap()]
                    .split_whitespace()
                    .filter_map(|p| p.split(',').next()?.parse().ok())
                    .collect::<Vec<f64>>()
            })
            .fold(0.0, f64::max)
    };
    let scale = ScaleColorDiscrete::new(Aesthetic::Color).with_breaks(Vec::new());
    let none = plot()
        .scale_color(scale)
        .render_svg_native_with_size(640, 400)
        .unwrap();
    let all = plot().render_svg_native_with_size(640, 400).unwrap();
    assert!(listed(&none).is_empty(), "{none}");
    // and its room goes to the panel
    assert!(x1(&none) > x1(&all) + 10.0, "{} {}", x1(&none), x1(&all));
}
