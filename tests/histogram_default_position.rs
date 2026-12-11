use ggplot_rs::prelude::*;

#[test]
fn grouped_histogram_stacks_counts_by_default() {
    let built = GGPlot::new(vec![
        (
            "v".into(),
            [0., 0., 1., 0., 1., 1.].map(Value::Float).to_vec(),
        ),
        (
            "g".into(),
            ["A", "A", "A", "B", "B", "B"]
                .map(|s| Value::Str(s.into()))
                .to_vec(),
        ),
    ])
    .aes(Aes::new().x("v").fill("g"))
    .geom_histogram_with(GeomHistogram::default().with_binwidth(1.))
    .build();
    let d = &built.layers[0].data;
    let numbers = |name| {
        d.column(name)
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(numbers("count"), [2., 1., 1., 2.]);
    assert_eq!(numbers("ymin"), [1., 2., 0., 0.]);
    assert_eq!(numbers("y"), [3., 3., 1., 2.]);
}
