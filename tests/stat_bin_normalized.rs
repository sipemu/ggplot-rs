use ggplot_rs::prelude::*;
#[test]
fn normalized_bin_heights_peak_at_one() {
    for col in ["ncount", "ndensity"] {
        let data = vec![("x".into(), [0., 0., 1., 2.].map(Value::Float).to_vec())];
        let p = GGPlot::new(data)
            .aes(Aes::new().x("x").after_stat_y(col))
            .geom_histogram_with(GeomHistogram::default().with_bins(3))
            .build();
        assert_eq!(
            p.layers[0].data.column("y").unwrap(),
            [1., 0.5, 0.5].map(Value::Float)
        );
    }
}
