//! ggplot2 4.0.3 parity fixes for #608, #610, #611, #612, #620, #625.
//! Expected values are ggplot2 4.0.3 `layer_data()` / `ggplot_build()` output.

use ggplot_rs::prelude::*;

fn f(v: &[f64]) -> Vec<Value> {
    v.iter().map(|x| Value::Float(*x)).collect()
}

fn s(v: &[&str]) -> Vec<Value> {
    v.iter().map(|x| Value::Str((*x).into())).collect()
}

fn floats(built: &ggplot_rs::build::BuiltPlot, layer: usize, col: &str) -> Vec<f64> {
    built.layers[layer]
        .data
        .column(col)
        .unwrap_or_else(|| panic!("no column {col}"))
        .iter()
        .map(|v| v.as_f64().unwrap_or(f64::NAN))
        .collect()
}

/// #608: geom_histogram stacks grouped bars by default.
#[test]
fn grouped_histogram_stacks_by_default_608() {
    let built = GGPlot::new(vec![
        ("x".to_string(), f(&[0., 0., 1., 0., 1., 1.])),
        ("g".to_string(), s(&["A", "A", "A", "B", "B", "B"])),
    ])
    .aes(Aes::new().x("x").fill("g"))
    .geom_histogram_with(GeomHistogram::default().with_binwidth(1.0))
    .build();
    // R: y = [3,3,1,2], ymin = [1,2,0,0] (A stacked on top of B)
    assert_eq!(floats(&built, 0, "y"), vec![3., 3., 1., 2.]);
    assert_eq!(floats(&built, 0, "ymin"), vec![1., 2., 0., 0.]);
}

/// #612: a value within 1e-8 bin widths above a break counts in the lower
/// bin (R's fuzz); one 1e-4 above does not.
#[test]
fn histogram_break_fuzz_612() {
    let counts = |mid: f64| {
        let built = GGPlot::new(vec![("x".to_string(), f(&[0.0, mid, 1.0]))])
            .aes(Aes::new().x("x"))
            .geom_histogram_with(GeomHistogram::default().with_binwidth(1.0))
            .build();
        floats(&built, 0, "count")
    };
    assert_eq!(counts(0.5 + 1e-10), vec![2., 1.]);
    assert_eq!(counts(0.5 + 1e-4), vec![1., 2.]);
    assert_eq!(counts(0.5), vec![2., 1.]);
}

/// #620: an unknown after_stat variable fails the build (ggplot2 errors with
/// "object 'count_typo' not found") instead of silently keeping `count`.
#[test]
fn unknown_after_stat_variable_errors_620() {
    let res = GGPlot::new(vec![("x".to_string(), f(&[1., 2., 3.]))])
        .aes(Aes::new().x("x").after_stat_y("count_typo"))
        .geom_histogram_with(GeomHistogram::default().with_bins(3))
        .try_build();
    let err = res
        .err()
        .expect("unknown after_stat column must fail the build");
    assert!(err.to_string().contains("count_typo"), "{err}");

    // Valid columns and expressions still map without a warning.
    let built = GGPlot::new(vec![("x".to_string(), f(&[1., 2., 3.]))])
        .aes(Aes::new().x("x").after_stat_y("count / sum(count)"))
        .geom_histogram_with(GeomHistogram::default().with_bins(3))
        .try_build()
        .unwrap();
    assert!(built.warnings.iter().all(|w| !w.contains("after_stat")));
    let sum: f64 = floats(&built, 0, "y").iter().sum();
    assert!((sum - 1.0).abs() < 1e-12);
}

/// #625: whiskers end at the hinges at the latest, never inside the box.
#[test]
fn boxplot_whiskers_never_inside_box_625() {
    let built = GGPlot::new(vec![
        ("g".to_string(), s(&["a"; 4])),
        ("y".to_string(), f(&[0., 1., 2., 3.])),
    ])
    .aes(Aes::new().x("g").y("y"))
    .geom_boxplot_with(GeomBoxplot::default().with_coef(0.0))
    .build();
    let stats: Vec<f64> = ["ymin", "lower", "middle", "upper", "ymax"]
        .iter()
        .map(|c| floats(&built, 0, c)[0])
        .collect();
    // R: 0.75 0.75 1.5 2.25 2.25
    assert_eq!(stats, vec![0.75, 0.75, 1.5, 2.25, 2.25]);
}

/// Vertex counts of every `<polyline>` in an SVG.
fn polyline_vertex_counts(svg: &str) -> Vec<usize> {
    svg.split("<polyline")
        .skip(1)
        .filter_map(|el| {
            let start = el.find("points=\"")? + 8;
            let end = el[start..].find('"')? + start;
            Some(el[start..end].split_whitespace().count())
        })
        .collect()
}

/// #610: smooth groups sharing a colour are drawn as separate paths.
#[test]
fn smooth_groups_with_shared_colour_stay_separate_610() {
    let svg = GGPlot::new(vec![
        ("x".to_string(), f(&[0., 1., 2., 0., 1., 2.])),
        ("y".to_string(), f(&[10., 10., 10., 20., 20., 20.])),
        ("g".to_string(), s(&["a", "a", "a", "b", "b", "b"])),
        ("c".to_string(), s(&["same"; 6])),
    ])
    .aes(Aes::new().x("x").y("y").group("g").color("c"))
    .geom_smooth_with(GeomSmooth {
        method: SmoothMethod::Lm,
        se: false,
        n_points: 3,
        ..Default::default()
    })
    .render_svg_native_with_size(400, 300)
    .unwrap();
    let counts = polyline_vertex_counts(&svg);
    assert!(!counts.iter().any(|&n| n > 3), "joined path: {counts:?}");
    assert_eq!(counts.iter().filter(|&&n| n == 3).count(), 2, "{counts:?}");
}

/// #611: scale limits don't remove a facet panel whose rows all fall
/// outside them; the panel stays, empty.
#[test]
fn scale_limits_keep_emptied_facet_panel_611() {
    let data = || {
        vec![
            ("x".to_string(), f(&[0., 1., 10., 11.])),
            ("y".to_string(), f(&[1., 2., 3., 4.])),
            ("f".to_string(), s(&["A", "A", "B", "B"])),
        ]
    };
    let built = GGPlot::new(data())
        .aes(Aes::new().x("x").y("y"))
        .geom_point()
        .facet_wrap("f", None)
        .xlim(0.0, 2.0)
        .build();
    let labels: Vec<_> = built.panels.iter().map(|p| p.label.clone()).collect();
    assert_eq!(labels, vec!["A", "B"]);
    assert_eq!(
        built.panels_data[1][0].nrows(),
        0,
        "B has no drawable points"
    );

    let built = GGPlot::new(data())
        .aes(Aes::new().x("x").y("y"))
        .geom_point()
        .facet_grid(None, Some("f"))
        .xlim(0.0, 2.0)
        .build();
    assert_eq!(built.panels.len(), 2);
}
