use ggplot_rs::prelude::*;

#[test]
fn computed_aesthetics_read_bin_centres_in_data_units() {
    let build = |expr, log_y| {
        let p = GGPlot::new(vec![(
            "v".into(),
            [1., 10., 100.].map(Value::Float).to_vec(),
        )])
        .aes(Aes::new().x("v").after_stat_y(expr))
        .geom_histogram_with(GeomHistogram::default().with_bins(3))
        .scale_x_log10();
        let built = if log_y { p.scale_y_log10() } else { p }.build();
        built.layers[0]
            .data
            .column("y")
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(build("x", false), [1., 10., 100.]);
    assert_eq!(build("x + count", false), [2., 11., 101.]);
    assert_eq!(build("x", true), [0., 1., 2.]);
}
