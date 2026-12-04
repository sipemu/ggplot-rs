//! #560: discrete levels sort as ggplot2's factor levels — axes, legends,
//! colours and stacking — unless data order is asked for or the chart type
//! carries its own order.

use ggplot_rs::prelude::*;

fn strs(v: &[&str]) -> Vec<Value> {
    v.iter().map(|s| Value::Str(s.to_string())).collect()
}

fn bars() -> GGPlot {
    GGPlot::new(vec![
        (
            "cls".to_string(),
            strs(&["suv", "compact", "2seater", "suv"]),
        ),
        ("drv".to_string(), strs(&["f", "4", "r", "4"])),
    ])
    .aes(Aes::new().x("cls").fill("drv"))
    .geom_bar()
}

fn labels(b: &ggplot_rs::build::BuiltPlot, aes: Aesthetic) -> Vec<String> {
    b.scales
        .get(&aes)
        .unwrap()
        .breaks()
        .into_iter()
        .map(|(_, l)| l)
        .collect()
}

#[test]
fn levels_colours_and_stacking_follow_r() {
    // R: x 2seater, compact, suv; fill 4 = #F8766D, f = #00BA38, r = #619CFF;
    // at suv "4" stacks on top of "f" (ymin 1, ymax 2).
    let b = bars().build();
    assert_eq!(labels(&b, Aesthetic::X), ["2seater", "compact", "suv"]);
    assert_eq!(labels(&b, Aesthetic::Fill), ["4", "f", "r"]);
    let fill = b.scales.get(&Aesthetic::Fill).unwrap();
    for (lvl, rgb) in [
        ("4", (248, 118, 109)),
        ("f", (0, 186, 56)),
        ("r", (97, 156, 255)),
    ] {
        assert_eq!(
            fill.map_to_color(&Value::Str(lvl.into())),
            Some(rgb),
            "level {lvl}"
        );
    }
    let d = &b.layers[0].data;
    let row = (0..d.nrows())
        .find(|&i| {
            d.column("x").unwrap()[i].key_str() == "suv"
                && d.column("fill").unwrap()[i].key_str() == "4"
        })
        .unwrap();
    assert_eq!(d.column("ymin").unwrap()[row].as_f64(), Some(1.0));
    assert_eq!(d.column("y").unwrap()[row].as_f64(), Some(2.0), "its top");
}

#[test]
fn data_order_on_request() {
    let b = bars().levels_in_data_order().build();
    assert_eq!(labels(&b, Aesthetic::X), ["suv", "compact", "2seater"]);
    assert_eq!(labels(&b, Aesthetic::Fill), ["f", "4", "r"]);
}

#[test]
fn a_pareto_keeps_its_own_order() {
    let b = GGPlot::new(vec![
        ("cause".to_string(), strs(&["a", "b", "c"])),
        (
            "n".to_string(),
            vec![Value::Float(1.0), Value::Float(5.0), Value::Float(3.0)],
        ),
    ])
    .aes(Aes::new().x("cause").y("n"))
    .geom_pareto()
    .build();
    assert_eq!(labels(&b, Aesthetic::X), ["b", "c", "a"]);
}

/// Every discrete scale sorts its levels, or keeps data order on request.
#[test]
fn every_discrete_scale_sorts_or_keeps_data_order() {
    use ggplot_rs::render::backend::{Linetype, PointShape};
    use ggplot_rs::scale::color::{RGBAColor, ScaleColorDiscrete};
    use ggplot_rs::scale::discrete::ScaleDiscrete;
    use ggplot_rs::scale::grey::ScaleColorGrey;
    use ggplot_rs::scale::linetype::ScaleLinetypeDiscrete;
    use ggplot_rs::scale::linetype_manual::ScaleLinetypeManual;
    use ggplot_rs::scale::manual::ScaleManual;
    use ggplot_rs::scale::shape::ScaleShapeDiscrete;
    use ggplot_rs::scale::shape_manual::ScaleShapeManual;
    use ggplot_rs::scale::values::ScaleValueManual;
    use ggplot_rs::scale::Scale;

    let red = RGBAColor::new(200, 0, 0);
    let scales = || -> Vec<Box<dyn Scale>> {
        vec![
            Box::new(ScaleDiscrete::new()),
            Box::new(ScaleColorDiscrete::new(Aesthetic::Fill)),
            Box::new(ScaleColorGrey::new(Aesthetic::Fill)),
            Box::new(ScaleShapeDiscrete::new()),
            Box::new(ScaleLinetypeDiscrete::new()),
            Box::new(ScaleManual::new(
                Aesthetic::Fill,
                vec![("a", red), ("b", red)],
            )),
            Box::new(ScaleShapeManual::new(vec![
                ("a", PointShape::Circle),
                ("b", PointShape::Square),
            ])),
            Box::new(ScaleLinetypeManual::new(vec![
                ("a", Linetype::Solid),
                ("b", Linetype::Dashed),
            ])),
            Box::new(ScaleValueManual::new(
                Aesthetic::Size,
                vec![("b", 1.0), ("a", 2.0)],
            )),
        ]
    };
    let data = strs(&["b", "a"]);
    let labels = |s: &dyn Scale| s.breaks().into_iter().map(|(_, l)| l).collect::<Vec<_>>();
    for mut s in scales() {
        s.train(&data);
        assert_eq!(labels(s.as_ref()), ["a", "b"], "{:?} sorts", s.aesthetic());
    }
    for (i, mut s) in scales().into_iter().enumerate() {
        s.keep_data_order();
        s.train(&data);
        // manual scales list their configured levels first (a, b), the
        // rest the data's order (b, a)
        let want: &[&str] = if (5..8).contains(&i) {
            &["a", "b"]
        } else {
            &["b", "a"]
        };
        assert_eq!(labels(s.as_ref()), want, "scale {i} keeps data order");
    }
}

/// A manual scale maps by name, whatever order its values are listed in and
/// however its levels sort.
#[test]
fn manual_scales_map_by_name() {
    use ggplot_rs::render::backend::Linetype;
    use ggplot_rs::scale::color::RGBAColor;
    use ggplot_rs::scale::linetype_manual::ScaleLinetypeManual;
    use ggplot_rs::scale::manual::ScaleManual;
    use ggplot_rs::scale::Scale;

    let (red, blue) = (RGBAColor::new(200, 0, 0), RGBAColor::new(0, 0, 200));
    let mut fill = ScaleManual::new(Aesthetic::Fill, vec![("b", red), ("a", blue)]);
    fill.train(&strs(&["a", "b"]));
    assert_eq!(
        fill.map_to_color(&Value::Str("a".into())),
        Some((0, 0, 200))
    );
    assert_eq!(
        fill.map_to_color(&Value::Str("b".into())),
        Some((200, 0, 0))
    );
    let mut lt = ScaleLinetypeManual::new(vec![
        ("solid", Linetype::Solid),
        ("dashed", Linetype::Dashed),
    ]);
    lt.train(&strs(&["solid", "dashed"]));
    assert_eq!(
        lt.map_to_linetype(&Value::Str("dashed".into())),
        Some(Linetype::Dashed)
    );
}
