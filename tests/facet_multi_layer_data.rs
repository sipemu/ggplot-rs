use ggplot_rs::prelude::*;

fn data(facets: &[(&str, &str)]) -> Vec<(String, Vec<Value>)> {
    let x: Vec<_> = facets
        .iter()
        .enumerate()
        .map(|(i, _)| Value::Float(i as f64))
        .collect();
    vec![
        ("x".into(), x.clone()),
        ("y".into(), x),
        (
            "a".into(),
            facets
                .iter()
                .map(|(a, _)| Value::Str((*a).into()))
                .collect(),
        ),
        (
            "b".into(),
            facets
                .iter()
                .map(|(_, b)| Value::Str((*b).into()))
                .collect(),
        ),
    ]
}

#[test]
fn layer_data_uses_its_own_combination_of_facet_columns() {
    let built = GGPlot::new(data(&[("A", "P"), ("B", "Q")]))
        .aes(Aes::new().x("x").y("y"))
        .geom_point()
        .geom_point()
        .layer_data(data(&[("A", "P")]))
        .facet_grid_multi(None, &["a", "b"], FacetScales::Fixed, FacetSpace::Fixed)
        .geom_point()
        .layer_data(data(&[("B", "Q"), ("C", "R")]))
        .geom_point()
        .layer_data(vec![
            ("x".into(), vec![Value::Float(0.)]),
            ("y".into(), vec![Value::Float(0.)]),
        ])
        .build();
    let sizes: Vec<Vec<_>> = built
        .panels_data
        .iter()
        .map(|layers| layers.iter().map(|layer| layer.nrows()).collect())
        .collect();
    assert_eq!(
        sizes,
        [vec![1, 1, 0, 1], vec![1, 0, 1, 1], vec![0, 0, 1, 1]]
    );
}
