use ggplot_rs::prelude::*;

fn plot() -> GGPlot {
    GGPlot::new(vec![
        (
            "x".into(),
            vec![0., 1., 0., 1., 10., 20., 100., 200.]
                .into_iter()
                .map(Value::Float)
                .collect(),
        ),
        (
            "y".into(),
            vec![0., 1., 10., 20., 100., 200., 1000., 2000.]
                .into_iter()
                .map(Value::Float)
                .collect(),
        ),
        (
            "row".into(),
            ["A", "A", "A", "A", "B", "B", "B", "B"]
                .into_iter()
                .map(|s| Value::Str(s.into()))
                .collect(),
        ),
        (
            "col".into(),
            ["P", "P", "Q", "Q", "P", "P", "Q", "Q"]
                .into_iter()
                .map(|s| Value::Str(s.into()))
                .collect(),
        ),
    ])
    .aes(Aes::new().x("x").y("y"))
    .geom_point()
}

fn domains(mode: FacetScales, axis: Aesthetic) -> Vec<(f64, f64)> {
    plot()
        .facet_grid_free(Some("row"), Some("col"), mode)
        .build()
        .panel_scales
        .iter()
        .map(|scales| scales.get(&axis).unwrap().domain().unwrap())
        .collect()
}

#[test]
fn free_x_shares_columns_and_free_y_shares_rows() {
    assert_eq!(
        domains(FacetScales::Free, Aesthetic::X),
        [(0., 20.), (0., 200.), (0., 20.), (0., 200.)]
    );
    assert_eq!(
        domains(FacetScales::Free, Aesthetic::Y),
        [(0., 20.), (0., 20.), (100., 2000.), (100., 2000.)]
    );
    assert_eq!(domains(FacetScales::FreeX, Aesthetic::Y), [(0., 2000.); 4]);
    assert_eq!(domains(FacetScales::FreeY, Aesthetic::X), [(0., 200.); 4]);
}
