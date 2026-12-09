use ggplot_rs::prelude::*;
#[test]
fn kde_uses_relative_weights_on_both_evaluation_paths() {
    for repeat in [1, 600] {
        let x = [0., 0., 1., 1.].repeat(repeat);
        let w = [0., 0., 1., 1.].repeat(repeat);
        let p = GGPlot::new(vec![
            ("x".into(), x.into_iter().map(Value::Float).collect()),
            ("w".into(), w.into_iter().map(Value::Float).collect()),
        ])
        .aes(Aes::new().x("x").weight("w"))
        .geom_density()
        .build();
        let y = p.layers[0].data.column("y").unwrap();
        let (left, right) = (y[0].as_f64().unwrap(), y[511].as_f64().unwrap());
        assert!(right > 20. * left);
        if repeat == 1 {
            assert!((left - 0.040310514).abs() < 0.0001 && (right - 1.013047030).abs() < 0.0001);
        }
    }
}
