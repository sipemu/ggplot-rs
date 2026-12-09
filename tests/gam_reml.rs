use ggplot_rs::prelude::*;

/// Reference: ggplot2 4.0.3 with mgcv 1.9-4, layer_data(geom_smooth()).
/// x = (0:999)/100; y = sin(x) + (((0:999)*13) %% 17 - 8)/20.
#[test]
fn cubic_shrinkage_smooth_matches_the_r_curve_and_band() {
    let x: Vec<_> = (0..1000).map(|i| i as f64 / 100.).collect();
    let y = x
        .iter()
        .enumerate()
        .map(|(i, x)| Value::Float(x.sin() + (((i * 13) % 17) as f64 - 8.) / 20.))
        .collect();
    let plot = GGPlot::new(vec![
        ("x".into(), x.into_iter().map(Value::Float).collect()),
        ("y".into(), y),
    ])
    .aes(Aes::new().x("x").y("y"))
    .geom_smooth_with(GeomSmooth::default().gam())
    .build();
    let d = &plot.layers[0].data;
    let reference = include_str!("../validation/fixtures/stat_smooth_gam_reml.csv");
    assert_eq!(d.nrows(), 80);
    for (i, line) in reference.lines().skip(1).enumerate() {
        for (name, value) in ["x", "y", "ymin", "ymax"].iter().zip(line.split(',')) {
            let got = d.column(name).unwrap()[i].as_f64().unwrap();
            let want: f64 = value.parse().unwrap();
            assert!(
                (got - want).abs() < 0.0001,
                "row {i} {name}: {got} vs {want}"
            );
        }
    }
}
