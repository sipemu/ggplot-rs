use ggplot_rs::prelude::*;
#[test]
fn fixed_and_free_x_facets_use_their_own_scale_ranges() {
    for (mode, expected) in [
        (FacetScales::Fixed, [3., 0., 0., 0., 0., 3.]),
        (FacetScales::FreeX, [1.; 6]),
    ] {
        let data = vec![
            (
                "x".into(),
                [0., 1., 2., 10., 11., 12.].map(Value::Float).to_vec(),
            ),
            (
                "g".into(),
                ["a", "a", "a", "b", "b", "b"]
                    .map(|x| Value::Str(x.into()))
                    .to_vec(),
            ),
        ];
        let built = GGPlot::new(data)
            .aes(Aes::new().x("x"))
            .geom_histogram_with(GeomHistogram::default().with_bins(3))
            .facet_wrap_free("g", None, mode)
            .build();
        assert_eq!(
            built.layers[0].data.column("count").unwrap(),
            expected.map(Value::Float)
        );
    }
}
