//! #657 — constant (unmapped) aesthetics per layer, ggplot2's
//! `geom_point(size = 1)`: every geom that takes a constant renders with it,
//! and one it has no setting for warns instead of failing.

use ggplot_rs::geom::LayerConstant as C;
use ggplot_rs::prelude::*;
use ggplot_rs::render::backend::Linetype;

fn data() -> Vec<(String, Vec<Value>)> {
    let f = |v: &[f64]| v.iter().map(|&x| Value::Float(x)).collect::<Vec<_>>();
    vec![
        ("x".into(), f(&[1.0, 2.0, 3.0, 4.0])),
        ("y".into(), f(&[2.0, 4.0, 3.0, 5.0])),
        ("lo".into(), f(&[1.0, 3.0, 2.0, 4.0])),
        ("hi".into(), f(&[3.0, 5.0, 4.0, 6.0])),
        ("x2".into(), f(&[1.5, 2.5, 3.5, 4.5])),
        ("y2".into(), f(&[2.5, 4.5, 3.5, 5.5])),
        (
            "label".into(),
            ["a", "b", "c", "d"]
                .iter()
                .map(|s| Value::Str(s.to_string()))
                .collect(),
        ),
    ]
}

const ALL: [C; 6] = [
    C::Colour((200, 10, 20)),
    C::Fill((10, 200, 20)),
    C::Alpha(0.5),
    C::Size(2.0),
    C::Linewidth(1.2),
    C::Linetype(Linetype::Dashed),
];

#[test]
fn every_geom_renders_with_the_constants_it_takes() {
    type Add = fn(GGPlot) -> GGPlot;
    let geoms: Vec<(&str, Aes, Add)> = vec![
        ("point", Aes::new().x("x").y("y"), |p| p.geom_point()),
        ("jitter", Aes::new().x("x").y("y"), |p| p.geom_jitter()),
        ("line", Aes::new().x("x").y("y"), |p| p.geom_line()),
        ("path", Aes::new().x("x").y("y"), |p| p.geom_path()),
        ("step", Aes::new().x("x").y("y"), |p| p.geom_step()),
        ("area", Aes::new().x("x").y("y"), |p| p.geom_area()),
        ("col", Aes::new().x("x").y("y"), |p| p.geom_col()),
        ("bar", Aes::new().x("x"), |p| p.geom_bar()),
        ("histogram", Aes::new().x("y"), |p| p.geom_histogram()),
        ("density", Aes::new().x("y"), |p| p.geom_density()),
        ("freqpoly", Aes::new().x("y"), |p| p.geom_freqpoly()),
        ("smooth", Aes::new().x("x").y("y"), |p| p.geom_smooth()),
        ("ribbon", Aes::new().x("x").ymin("lo").ymax("hi"), |p| {
            p.geom_ribbon()
        }),
        ("stepribbon", Aes::new().x("x").ymin("lo").ymax("hi"), |p| {
            p.geom_stepribbon()
        }),
        ("errorbar", Aes::new().x("x").ymin("lo").ymax("hi"), |p| {
            p.geom_errorbar()
        }),
        ("linerange", Aes::new().x("x").ymin("lo").ymax("hi"), |p| {
            p.geom_linerange()
        }),
        (
            "pointrange",
            Aes::new().x("x").y("y").ymin("lo").ymax("hi"),
            |p| p.geom_pointrange(),
        ),
        (
            "crossbar",
            Aes::new().x("x").y("y").ymin("lo").ymax("hi"),
            |p| p.geom_crossbar(),
        ),
        (
            "segment",
            Aes::new().x("x").y("y").xend("x2").yend("y2"),
            |p| p.geom_segment(),
        ),
        (
            "rect",
            Aes::new().xmin("x").xmax("x2").ymin("y").ymax("y2"),
            |p| p.geom_rect(),
        ),
        ("tile", Aes::new().x("x").y("y"), |p| p.geom_tile()),
        ("polygon", Aes::new().x("x").y("y"), |p| p.geom_polygon()),
        ("text", Aes::new().x("x").y("y").label("label"), |p| {
            p.geom_text()
        }),
        ("label", Aes::new().x("x").y("y").label("label"), |p| {
            p.geom_label()
        }),
        ("boxplot", Aes::new().x("label").y("y"), |p| {
            p.geom_boxplot()
        }),
        ("violin", Aes::new().x("label").y("y"), |p| p.geom_violin()),
        ("rug", Aes::new().x("x").y("y"), |p| p.geom_rug()),
        ("hline", Aes::new().x("x").y("y"), |p| {
            p.geom_point().geom_hline(3.0)
        }),
        ("vline", Aes::new().x("x").y("y"), |p| {
            p.geom_point().geom_vline(2.0)
        }),
        ("abline", Aes::new().x("x").y("y"), |p| {
            p.geom_point().geom_abline(1.0, 0.0)
        }),
    ];
    for (name, aes, add) in geoms {
        let mut plot = add(GGPlot::new(data()).aes(aes));
        for c in ALL {
            plot = plot.layer_constant(c);
        }
        let (svg, warnings) = plot
            .render_svg_native_with_warnings(300, 200)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(svg.starts_with("<svg"), "{name}");
        // Each geom takes some constants; it warns only for the rest.
        let ignored = warnings
            .iter()
            .filter(|w| w.contains("ignoring constant"))
            .count();
        assert!(ignored < ALL.len(), "{name} took no constant: {warnings:?}");
    }
}

#[test]
fn a_constant_colour_wins_over_the_primary_colour() {
    let svg = GGPlot::new(data())
        .aes(Aes::new().x("x").y("y"))
        .geom_point()
        .layer_constant(C::Colour((200, 10, 20)))
        .primary_color((1, 2, 3))
        .render_svg_native_with_size(300, 200)
        .unwrap();
    assert!(svg.contains("#C80A14"), "{svg}");
    assert!(!svg.contains("#010203"), "{svg}");
}
