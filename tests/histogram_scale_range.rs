use ggplot_rs::build::BuiltPlot;
use ggplot_rs::data::DataFrame;
use ggplot_rs::prelude::*;

fn data(x: &[f64]) -> Vec<(String, Vec<Value>)> {
    vec![("x".into(), x.iter().copied().map(Value::Float).collect())]
}

fn values(plot: &BuiltPlot, layer: usize, name: &str) -> Vec<f64> {
    column(&plot.layers[layer].data, name)
}

fn column(data: &DataFrame, name: &str) -> Vec<f64> {
    data.column(name)
        .unwrap()
        .iter()
        .map(|value| value.as_f64().unwrap())
        .collect()
}

fn faceted_data(x: &[f64], row: &[&str], col: &[&str]) -> Vec<(String, Vec<Value>)> {
    let strings = |values: &[&str]| {
        values
            .iter()
            .map(|value| Value::Str((*value).into()))
            .collect()
    };
    let mut result = data(x);
    result.push(("row".into(), strings(row)));
    result.push(("col".into(), strings(col)));
    result
}

#[test]
fn histogram_layers_share_a_scale_within_each_free_wrap_panel() {
    let hist = || GeomHistogram::default().with_bins(3);
    let built = GGPlot::new(faceted_data(
        &[0., 1., 100., 110.],
        &["A"; 4],
        &["P", "P", "Q", "Q"],
    ))
    .aes(Aes::new().x("x"))
    .geom_histogram_with(hist())
    .geom_histogram_with(hist())
    .layer_data(faceted_data(
        &[11., 12., 210., 220.],
        &["A"; 4],
        &["P", "P", "Q", "Q"],
    ))
    .facet_wrap_free("col", None, FacetScales::FreeX)
    .build();
    for (panel, expected) in built
        .panels_data
        .iter()
        .zip([[0., 6., 12.], [100., 160., 220.]])
    {
        assert_eq!(column(&panel[0], "x"), expected);
        assert_eq!(column(&panel[1], "x"), expected);
        assert_eq!(column(&panel[0], "count"), [2., 0., 0.]);
        assert_eq!(column(&panel[1], "count"), [0., 0., 2.]);
    }
}

#[test]
fn free_grid_histograms_share_x_breaks_across_rows_and_layers() {
    let hist = || GeomHistogram::default().with_bins(3);
    let built = GGPlot::new(faceted_data(
        &[0., 12., 100., 220.],
        &["A", "B", "A", "B"],
        &["P", "P", "Q", "Q"],
    ))
    .aes(Aes::new().x("x"))
    .geom_histogram_with(hist())
    .geom_histogram_with(hist())
    .layer_data(data(&[6., 160.]))
    .facet_grid_free(Some("row"), Some("col"), FacetScales::FreeX)
    .build();
    for (panel, layers) in built.panels.iter().zip(&built.panels_data) {
        let (centres, counts) = if panel.col == 0 {
            ([0., 80., 160.], [1., 0., 1.])
        } else {
            ([6., 113., 220.], [1., 1., 0.])
        };
        assert_eq!(column(&layers[0], "x"), centres);
        assert_eq!(column(&layers[1], "x"), centres);
        assert_eq!(column(&layers[1], "count"), counts);
    }
    assert_eq!(built.panels.len(), 4);
}

#[test]
fn histogram_layers_share_the_full_x_range() {
    let hist = || GeomHistogram::default().with_bins(3);
    let plot = GGPlot::new(data(&[0., 1., 2.]))
        .aes(Aes::new().x("x"))
        .geom_histogram_with(hist())
        .geom_histogram_with(hist())
        .layer_data(data(&[10., 11., 12.]))
        .build();
    assert_eq!(values(&plot, 0, "x"), vec![0., 6., 12.]);
    assert_eq!(values(&plot, 1, "x"), vec![0., 6., 12.]);
    assert_eq!(values(&plot, 0, "count"), vec![3., 0., 0.]);
    assert_eq!(values(&plot, 1, "count"), vec![0., 0., 3.]);
}

#[test]
fn explicit_limits_set_the_histogram_bin_range() {
    let plot = GGPlot::new(data(&[1., 2., 3.]))
        .aes(Aes::new().x("x"))
        .geom_histogram_with(GeomHistogram::default().with_bins(3))
        .xlim(0., 10.)
        .build();
    assert_eq!(values(&plot, 0, "x"), vec![0., 5., 10.]);
    assert_eq!(values(&plot, 0, "count"), vec![2., 1., 0.]);
}

#[test]
fn other_layer_position_expressions_train_the_transformed_range() {
    let plot = GGPlot::new(data(&[1., 2., 4.]))
        .aes(Aes::new().x("x"))
        .geom_histogram_with(GeomHistogram::default().with_bins(3))
        .geom_point()
        .layer_data(vec![
            ("v".into(), vec![Value::Float(50.)]),
            ("y".into(), vec![Value::Float(1.)]),
        ])
        .layer_aes(Aes::new().x("2 * v").y("y"))
        .scale_x_log10()
        .build();
    assert_eq!(values(&plot, 0, "x"), [0., 1., 2.]);
    assert_eq!(values(&plot, 0, "count"), [2., 1., 0.]);
}

#[test]
fn reference_line_trains_bins_without_inheriting_the_histogram_mapping() {
    let plot = GGPlot::new(vec![(
        "sample".into(),
        [0., 1., 2.].map(Value::Float).to_vec(),
    )])
    .aes(Aes::new().x("sample"))
    .geom_histogram_with(GeomHistogram::default().with_bins(3))
    .geom_vline_aes(Aes::new().xintercept("threshold"))
    .layer_data(vec![
        ("threshold".into(), vec![Value::Float(12.)]),
        ("sample".into(), vec![Value::Float(1000.)]),
    ])
    .build();
    assert_eq!(values(&plot, 0, "x"), [0., 6., 12.]);
    assert_eq!(values(&plot, 0, "count"), [3., 0., 0.]);
    assert_eq!(values(&plot, 1, "xintercept"), [12.]);
}
