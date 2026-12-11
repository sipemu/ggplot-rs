use ggplot_rs::prelude::*;
use ggplot_rs::stat::smooth::SmoothMethod;

fn fits(mapping: Aes) -> Vec<f64> {
    let vals = |values: [f64; 6]| values.into_iter().map(Value::Float).collect();
    let strs = |values: [&str; 6]| values.into_iter().map(|s| Value::Str(s.into())).collect();
    let data = vec![
        ("x".into(), vals([0., 1., 2., 0., 1., 2.])),
        ("y".into(), vals([10., 10., 10., 20., 20., 20.])),
        ("id".into(), vals([1., 1., 1., 2., 2., 2.])),
        ("one".into(), strs(["all"; 6])),
        ("category".into(), strs(["a", "a", "a", "b", "b", "b"])),
    ];
    let built = GGPlot::new(data)
        .aes(mapping.x("x").y("y"))
        .geom_smooth_with(GeomSmooth {
            method: SmoothMethod::Lm,
            se: false,
            ..GeomSmooth::default()
        })
        .build();
    built.layers[0]
        .data
        .column("y")
        .unwrap()
        .iter()
        .map(|value| value.as_f64().unwrap())
        .collect()
}

#[test]
fn numeric_ids_and_discrete_linetypes_split_stat_groups() {
    // ggplot2 4.0.3 fits each flat series on the same 80-point grid.
    for mapping in [Aes::new().group("id"), Aes::new().linetype("category")] {
        let actual = fits(mapping);
        assert_eq!(actual.len(), 160);
        let (a, b) = actual.split_at(80);
        for (series, want) in [(a, 10.0), (b, 20.0)] {
            assert!(series.iter().all(|y| (y - want).abs() < 1e-9));
        }
    }
}

#[test]
fn explicit_group_overrides_inferred_colour_groups() {
    let actual = fits(Aes::new().group("one").color("category"));
    assert_eq!(actual.len(), 80);
    assert!(actual.iter().all(|y| (y - 15.0).abs() < 1e-9));
}
