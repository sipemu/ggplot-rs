use ggplot_rs::prelude::*;

#[test]
fn after_stat_rejects_unknown_names_even_inside_an_aggregate() {
    let histogram = |expr| {
        GGPlot::new(vec![("x".into(), vec![Value::Float(1.), Value::Float(2.)])])
            .aes(Aes::new().x("x").after_stat_y(expr))
            .geom_histogram_with(GeomHistogram::default().with_bins(2))
    };
    for source in ["count_typo", "count / sum(count_typo)"] {
        let error = histogram(source)
            .try_build()
            .err()
            .expect("invalid mapping");
        assert!(error.to_string().contains(source));
    }
    for source in ["count / sum(count)", "0.5"] {
        let built = histogram(source).try_build().unwrap();
        assert!(built.layers[0]
            .data
            .column("y")
            .unwrap()
            .iter()
            .all(|v| v.as_f64() == Some(0.5)));
    }
}
