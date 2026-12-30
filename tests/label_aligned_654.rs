//! #654: geom_label_aligned stacks labels along one axis without overlap.

use ggplot_rs::data::Value;
use ggplot_rs::geom::label_aligned::{GeomLabelAligned, LabelAlignment};
use ggplot_rs::prelude::*;

/// `(x, y)` of every `<text>` whose content starts with `prefix`.
fn text_pos(svg: &str, prefix: &str) -> Vec<(String, f64, f64)> {
    let mut out = Vec::new();
    for part in svg.split("<text ").skip(1) {
        let tag = format!(" {}", part.split('>').next().unwrap());
        let attr = |name: &str| -> f64 {
            tag.split(&format!(" {name}=\""))
                .nth(1)
                .and_then(|r| r.split('"').next())
                .and_then(|v| v.parse().ok())
                .unwrap()
        };
        let text = part.split('>').nth(1).unwrap().split('<').next().unwrap();
        if text.starts_with(prefix) {
            out.push((text.to_string(), attr("x"), attr("y")));
        }
    }
    out
}

/// Five series ending at nearly the same value, labelled at their last x.
type Frame = Vec<(String, Vec<Value>)>;

fn line_ends() -> (Frame, Frame) {
    let ends = [50.0, 50.4, 49.8, 50.1, 80.0];
    let (mut x, mut y, mut g) = (vec![], vec![], vec![]);
    let (mut lx, mut ly, mut lg) = (vec![], vec![], vec![]);
    for (k, e) in ends.iter().enumerate() {
        for t in 0..5 {
            x.push(Value::Float(t as f64));
            y.push(Value::Float(10.0 + (e - 10.0) * t as f64 / 4.0));
            g.push(Value::Str(format!("s{k}")));
        }
        lx.push(Value::Float(4.0));
        ly.push(Value::Float(*e));
        lg.push(Value::Str(format!("lab{k}")));
    }
    (
        vec![("x".into(), x), ("y".into(), y), ("g".into(), g)],
        vec![("x".into(), lx), ("y".into(), ly), ("g".into(), lg)],
    )
}

#[test]
fn line_end_labels_keep_their_x_and_are_stacked_apart() {
    let (lines, labels) = line_ends();
    let svg = GGPlot::new(lines)
        .aes(Aes::new().x("x").y("y").group("g"))
        .geom_line()
        .geom_label_aligned_with(GeomLabelAligned::default().justify(0.0, 0.5))
        .layer_data(labels)
        .layer_aes(Aes::new().x("x").y("y").label("g"))
        .render_svg_native()
        .unwrap();
    let pos = text_pos(&svg, "lab");
    assert_eq!(pos.len(), 5, "{svg}");
    // one column: hjust = 0 puts every box's left edge at the line end
    let left = |p: &(String, f64, f64)| p.1 - ggplot_rs::render::text::text_width(&p.0, 10.0) / 2.0;
    assert!(
        pos.iter().all(|p| (left(p) - left(&pos[0])).abs() < 0.02),
        "{pos:?}"
    );
    // the four crowded labels are at least a box height (size 10 + 2·3 pad
    // + 1 gap) apart, in the order of their values (higher value = higher up)
    let mut crowded: Vec<_> = pos.iter().filter(|p| p.0 != "lab4").cloned().collect();
    crowded.sort_by(|a, b| a.2.total_cmp(&b.2));
    for w in crowded.windows(2) {
        assert!(w[1].2 - w[0].2 >= 17.0 - 0.02, "{crowded:?}");
    }
    let order: Vec<&str> = crowded.iter().map(|p| p.0.as_str()).collect();
    assert_eq!(order, ["lab1", "lab3", "lab0", "lab2"]);
}

#[test]
fn horizontal_alignment_keeps_y_and_spreads_x() {
    let data = vec![
        (
            "x".to_string(),
            vec![
                Value::Float(1.0),
                Value::Float(1.01),
                Value::Float(1.02),
                Value::Float(0.0),
                Value::Float(2.0),
            ],
        ),
        ("y".to_string(), vec![Value::Float(1.0); 5]),
        (
            "l".to_string(),
            // the two empty labels only widen the x range
            vec![
                Value::Str("alpha".into()),
                Value::Str("beta".into()),
                Value::Str("gamma".into()),
                Value::Str(String::new()),
                Value::Str(String::new()),
            ],
        ),
    ];
    let svg = GGPlot::new(data)
        .aes(Aes::new().x("x").y("y").label("l"))
        .geom_label_aligned_with(
            GeomLabelAligned::default()
                .alignment(LabelAlignment::Horizontal)
                .min_distance(4.0),
        )
        .render_svg_native()
        .unwrap();
    let mut pos = text_pos(&svg, "");
    pos.retain(|p| ["alpha", "beta", "gamma"].contains(&p.0.as_str()));
    assert_eq!(pos.len(), 3);
    assert!(pos.iter().all(|p| (p.2 - pos[0].2).abs() < 0.02), "{pos:?}");
    pos.sort_by(|a, b| a.1.total_cmp(&b.1));
    let order: Vec<&str> = pos.iter().map(|p| p.0.as_str()).collect();
    assert_eq!(order, ["alpha", "beta", "gamma"]);
    let w = |s: &str| ggplot_rs::render::text::text_width(s, 10.0);
    for (a, b) in [("alpha", "beta"), ("beta", "gamma")] {
        let (pa, pb) = (
            pos.iter().find(|p| p.0 == a).unwrap().1,
            pos.iter().find(|p| p.0 == b).unwrap().1,
        );
        assert!(
            pb - pa >= (w(a) + w(b)) / 2.0 + 6.0 + 4.0 - 0.02,
            "{a}–{b}: {pos:?}"
        );
    }
}

#[test]
fn labels_without_background_draw_no_box_and_skip_empty_labels() {
    let data = vec![
        ("x".to_string(), vec![Value::Float(1.0), Value::Float(2.0)]),
        ("y".to_string(), vec![Value::Float(1.0), Value::Float(2.0)]),
        (
            "l".to_string(),
            vec![Value::Str("only".into()), Value::Str(String::new())],
        ),
    ];
    let with_box = GGPlot::new(data.clone())
        .aes(Aes::new().x("x").y("y").label("l"))
        .geom_label_aligned()
        .render_svg_native()
        .unwrap();
    let without = GGPlot::new(data)
        .aes(Aes::new().x("x").y("y").label("l"))
        .geom_label_aligned_with(GeomLabelAligned::default().background(false))
        .render_svg_native()
        .unwrap();
    assert!(with_box.matches("<rect").count() > without.matches("<rect").count());
    assert_eq!(text_pos(&without, "only").len(), 1);
}

#[test]
fn too_many_labels_for_the_panel_warn() {
    let n = 60;
    let data = vec![
        ("x".to_string(), vec![Value::Float(1.0); n]),
        (
            "y".to_string(),
            (0..n).map(|i| Value::Float(i as f64 * 0.001)).collect(),
        ),
        (
            "l".to_string(),
            (0..n).map(|i| Value::Str(format!("L{i}"))).collect(),
        ),
    ];
    let (_, warnings) = GGPlot::new(data)
        .aes(Aes::new().x("x").y("y").label("l"))
        .geom_label_aligned()
        .render_svg_native_with_warnings(400, 300)
        .unwrap();
    assert!(
        warnings.iter().any(|w| w.contains("do not fit")),
        "{warnings:?}"
    );
}

#[cfg(feature = "spec")]
#[test]
fn spec_label_aligned_with_params() {
    let spec: ggplot_rs::spec::PlotSpec = serde_json::from_str(
        r#"{
            "data": {"x": [1, 1, 1], "y": [5, 5.05, 4.95], "l": ["a", "b", "c"]},
            "aes": {"x": "x", "y": "y", "label": "l"},
            "layers": [{"geom": "label_aligned",
                        "params": {"alignment": "vertical", "min_distance": 3, "hjust": 0, "fill": "grey90"}}]
        }"#,
    )
    .unwrap();
    let svg = ggplot_rs::spec::build_plot(&spec)
        .unwrap()
        .render_svg_native()
        .unwrap();
    assert_eq!(
        text_pos(&svg, "")
            .iter()
            .filter(|p| ["a", "b", "c"].contains(&p.0.as_str()))
            .count(),
        3
    );

    let bad: ggplot_rs::spec::PlotSpec = serde_json::from_str(
        r#"{"data": {"x": [1], "y": [1], "l": ["a"]}, "aes": {"x": "x", "y": "y", "label": "l"},
            "layers": [{"geom": "label_aligned", "params": {"alignment": "diagonal"}}]}"#,
    )
    .unwrap();
    let err = ggplot_rs::spec::build_plot(&bad).err().unwrap();
    assert!(err.contains("unknown alignment"), "{err}");
}

#[test]
fn builders_and_non_finite_settings_fall_back_to_defaults() {
    let data = vec![
        ("x".to_string(), vec![Value::Float(1.0), Value::Float(1.0)]),
        ("y".to_string(), vec![Value::Float(1.0), Value::Float(1.0)]),
        (
            "l".to_string(),
            vec![Value::Str("one".into()), Value::Str("two".into())],
        ),
        (
            "g".to_string(),
            vec![Value::Str("a".into()), Value::Str("b".into())],
        ),
    ];
    let geom = GeomLabelAligned {
        size: f64::NAN,
        alpha: f64::INFINITY,
        hjust: f64::NAN,
        vjust: f64::NAN,
        ..GeomLabelAligned::default()
    }
    .radius(f64::NAN)
    .padding(f64::NAN)
    .min_distance(f64::NAN)
    .fontface(ggplot_rs::render::backend::FontFace::Bold);
    let svg = GGPlot::new(data.clone())
        .aes(Aes::new().x("x").y("y").label("l").color("g").fill("g"))
        .geom_label_aligned_with(geom)
        .theme_dark()
        .render_svg_native()
        .unwrap();
    let pos = text_pos(&svg, "");
    let one = pos.iter().find(|p| p.0 == "one").unwrap();
    let two = pos.iter().find(|p| p.0 == "two").unwrap();
    // size falls back to 10, padding/gap to 0: the boxes are 10 px apart
    assert!((one.2 - two.2).abs() >= 10.0 - 0.02, "{pos:?}");
    assert!(svg.contains("font-weight=\"bold\""));
    assert_eq!(
        LabelAlignment::parse(" H "),
        Some(LabelAlignment::Horizontal)
    );
    assert_eq!(LabelAlignment::parse("v"), Some(LabelAlignment::Vertical));
    // a constant colour / fill / size through the layer-constant path
    let svg = GGPlot::new(data)
        .aes(Aes::new().x("x").y("y").label("l"))
        .geom_label_aligned()
        .layer_constant(ggplot_rs::geom::LayerConstant::Fill((10, 20, 30)))
        .render_svg_native()
        .unwrap();
    assert!(svg.to_lowercase().contains("#0a141e"), "{svg}");
}
