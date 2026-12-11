use ggplot_rs::prelude::*;
use ggplot_rs::scale::{continuous::ScaleContinuous, transform::ScaleTransform};

fn plot() -> GGPlot {
    GGPlot::new(vec![
        (
            "x".into(),
            [1., 10., 100., 1000.]
                .into_iter()
                .map(Value::Float)
                .collect::<Vec<_>>(),
        ),
        (
            "y".into(),
            [1., 2., 3., 4.]
                .into_iter()
                .map(Value::Float)
                .collect::<Vec<_>>(),
        ),
    ])
    .aes(Aes::new().x("x").y("y"))
    .geom_point()
}

#[test]
fn explicit_log_breaks_match_automatic_decades() {
    let built = plot()
        .scale_x_continuous(
            ScaleContinuous::new()
                .with_transform(ScaleTransform::Log10)
                .with_breaks(vec![1., 10., 100., 1000.]),
        )
        .build();
    let actual = built.scales.get(&Aesthetic::X).unwrap().breaks();
    assert_eq!(actual.len(), 4);
    for ((pos, label), (want_pos, want_label)) in actual.iter().zip([
        (0.045455, "1"),
        (0.348485, "10"),
        (0.651515, "100"),
        (0.954545, "1000"),
    ]) {
        assert!((pos - want_pos).abs() < 1e-6);
        assert_eq!(label, want_label);
    }
}

#[test]
fn explicit_log_limits_filter_data_units_in_either_builder_order() {
    for scale in [
        ScaleContinuous::new()
            .with_transform(ScaleTransform::Log10)
            .with_limits(1., 100.),
        ScaleContinuous::new()
            .with_limits(1., 100.)
            .with_transform(ScaleTransform::Log10),
    ] {
        let built = plot().scale_x_continuous(scale).build();
        let x = built.layers[0].data.column("x").unwrap();
        let actual: Vec<_> = x.iter().filter_map(Value::as_f64).collect();
        assert_eq!(actual, vec![0., 1., 2.]);
    }
}
