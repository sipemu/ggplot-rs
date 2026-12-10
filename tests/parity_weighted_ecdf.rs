use ggplot_rs::prelude::*;

#[test]
fn ecdf_uses_observation_weights_and_combines_ties() {
    for (weighted, expected) in [
        (false, [0., 0.5, 0.75, 1., 1.]),
        (true, [0., 0.2, 0.6, 1., 1.]),
    ] {
        let data = vec![
            (
                "value".to_owned(),
                [2., 0., 1., 0.].map(Value::Float).to_vec(),
            ),
            (
                "mass".to_owned(),
                [4., 1., 4., 1.].map(Value::Float).to_vec(),
            ),
        ];
        let aes = Aes::new().x("value");
        let plot = GGPlot::new(data)
            .aes(if weighted { aes.weight("mass") } else { aes })
            .stat_ecdf()
            .build();
        let rows = &plot.layers[0].data;
        assert_eq!(
            rows.column("x").unwrap(),
            [f64::NEG_INFINITY, 0., 1., 2., f64::INFINITY].map(Value::Float)
        );
        assert_eq!(rows.column("y").unwrap(), expected.map(Value::Float));
    }
}
