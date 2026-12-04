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
