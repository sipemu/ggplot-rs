//! Discrete x labels are rotated when they would collide on the panel as it
//! is drawn, not only when they are too wide for the whole canvas: the left
//! labels, a side legend and facets take their share of the width. Before,
//! `axis_text_x_check_overlap` dropped every label that didn't fit
//! (DataZooDE/anofox-visualization#1630: 2 of a heatmap's 6 columns unnamed).

use ggplot_rs::prelude::*;

const COLS: [&str; 6] = [
    "Axle-OEM",
    "Bolt-Moto",
    "Crank-Auto",
    "Disc-Truck",
    "Ebike-Co",
    "Fleet-Bus",
];

fn s(v: &str) -> Value {
    Value::Str(v.into())
}

fn heatmap(cols: &[&str]) -> GGPlot {
    let (mut x, mut y, mut v) = (vec![], vec![], vec![]);
    for (r, row) in ["north", "south", "west"].iter().enumerate() {
        for (c, col) in cols.iter().enumerate() {
            x.push(s(col));
            y.push(s(row));
            v.push(Value::Float((r * c) as f64));
        }
    }
    GGPlot::new(vec![
        ("x".to_string(), x),
        ("y".to_string(), y),
        ("v".to_string(), v),
    ])
    .aes(Aes::new().x("x").y("y").fill("v"))
    .geom_tile()
    .axis_text_x_check_overlap(true)
}

fn render(p: GGPlot, w: u32) -> String {
    p.render_svg_native_with_size(w, 400).expect("svg")
}

fn missing<'a>(svg: &str, labels: &[&'a str]) -> Vec<&'a str> {
    labels
        .iter()
        .copied()
        .filter(|l| !svg.contains(&format!(">{l}<")))
        .collect()
}

#[test]
fn a_legend_and_row_labels_count_when_deciding_to_rotate() {
    for w in [380, 420, 480, 640] {
        let svg = render(heatmap(&COLS), w);
        assert_eq!(missing(&svg, &COLS), Vec::<&str>::new(), "width {w}");
    }
    assert!(render(heatmap(&COLS), 420).contains("rotate(-45"));
}

#[test]
fn labels_that_fit_stay_flat() {
    let svg = render(heatmap(&COLS), 1100);
    assert!(!svg.contains("rotate(-45"), "{svg}");
    assert_eq!(missing(&svg, &COLS), Vec::<&str>::new());
    let short = ["a", "b", "c", "d"];
    assert!(!render(heatmap(&short), 420).contains("rotate(-45"));
}

#[test]
fn every_facet_panel_names_its_categories() {
    let (mut x, mut y, mut f) = (vec![], vec![], vec![]);
    for facet in ["one", "two", "three"] {
        for (i, c) in ["North", "South", "East", "West"].iter().enumerate() {
            x.push(s(c));
            y.push(Value::Float(i as f64 + 1.0));
            f.push(s(facet));
        }
    }
    let p = GGPlot::new(vec![
        ("x".to_string(), x),
        ("y".to_string(), y),
        ("f".to_string(), f),
    ])
    .aes(Aes::new().x("x").y("y"))
    .geom_col()
    .facet_wrap("f", Some(3))
    .axis_text_x_check_overlap(true);
    let svg = render(p, 480);
    for c in ["North", "South", "East", "West"] {
        assert_eq!(svg.matches(&format!(">{c}<")).count(), 3, "{c}");
    }
}
