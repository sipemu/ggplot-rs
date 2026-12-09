use ggplot_rs::prelude::*;
#[test]
fn proportion_is_computed_within_each_group() {
    let data = vec![
        ("x".into(), [1., 1., 2., 2.].map(Value::Float).to_vec()),
        (
            "g".into(),
            ["a", "a", "a", "b"].map(|v| Value::Str(v.into())).to_vec(),
        ),
    ];
    let p = GGPlot::new(data)
        .aes(Aes::new().x("x").group("g").after_stat_y("prop"))
        .geom_bar()
        .position(ggplot_rs::position::identity::PositionIdentity)
        .build();
    let d = &p.layers[0].data;
    assert_eq!(d.column("prop"), d.column("y"));
    assert_eq!(
        d.column("prop").unwrap(),
        [2. / 3., 1. / 3., 1.].map(Value::Float)
    );
}
