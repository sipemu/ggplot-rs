//! #527: charts sized in cm / in / pt with a dpi: the layout is in points, so
//! the text keeps its printed size at any resolution, and vector output
//! carries its physical size.

use ggplot_rs::prelude::*;

fn plot() -> GGPlot {
    let x: Vec<Value> = (0..12).map(|i| Value::Float(i as f64)).collect();
    let y: Vec<Value> = (0..12).map(|i| Value::Float((i * i) as f64)).collect();
    GGPlot::new(vec![("month".into(), x), ("sales".into(), y)])
        .aes(Aes::new().x("month").y("sales"))
        .geom_line()
        .title("Sales by month")
}

fn report() -> PhysicalSize {
    PhysicalSize::new(Length::cm(16.0), Length::cm(7.5))
}

/// The font sizes of the SVG's `<text>` elements.
fn font_sizes(svg: &str) -> Vec<f64> {
    svg.split("font-size=\"")
        .skip(1)
        .filter_map(|t| t.split('"').next()?.trim_end_matches("px").parse().ok())
        .collect()
}

#[test]
fn an_svg_carries_its_physical_size_and_text_in_points() {
    let svg = plot().render_svg_sized(&report()).unwrap();
    assert!(
        svg.contains(r#"width="16cm" height="7.5cm" viewBox="0 0 454 213""#),
        "{}",
        &svg[..svg.find('>').unwrap()]
    );
    // the viewBox is in points: the theme's text reads 8–14 pt on the page
    let sizes = font_sizes(&svg);
    assert!(!sizes.is_empty());
    assert!(sizes.iter().all(|s| (7.0..=16.0).contains(s)), "{sizes:?}");
    // a pixel size is the canvas as before
    let px = plot()
        .render_svg_sized(&PhysicalSize::new(Length::px(800.0), Length::px(600.0)))
        .unwrap();
    assert!(px.contains(r#"width="800" height="600" viewBox="0 0 800 600""#));
    // mixed kinds are refused
    assert!(plot()
        .render_svg_sized(&PhysicalSize::new(Length::cm(16.0), Length::px(600.0)))
        .is_err());
}

#[cfg(feature = "plotters")]
/// The PNG's size and its share of non-white pixels.
fn png_ink(png: &[u8]) -> ((u32, u32), f64) {
    let img = image::load_from_memory(png).unwrap().to_rgba8();
    let dark = img
        .pixels()
        .filter(|p| p.0[0] < 200 || p.0[1] < 200 || p.0[2] < 200)
        .count();
    (
        img.dimensions(),
        dark as f64 / (img.width() * img.height()) as f64,
    )
}

#[cfg(feature = "plotters")]
#[test]
fn doubling_the_dpi_doubles_the_pixels_and_keeps_the_picture() {
    let (d300, ink300) = png_ink(&plot().render_png_sized(&report()).unwrap());
    let (d600, ink600) = png_ink(&plot().render_png_sized(&report().with_dpi(600.0)).unwrap());
    // 16 cm at 300 dpi: 1890 px (the 454 pt canvas × 300/72)
    assert_eq!(d300, (1892, 888));
    assert_eq!(d600, (3783, 1775));
    // the same picture, finer: text and lines cover the same share of it
    assert!(
        (ink600 - ink300).abs() / ink300 < 0.2,
        "{ink300} vs {ink600}"
    );
    // drawn in pixels at the 300 dpi size instead, the text would be tiny:
    // far less of the picture is ink
    let (_, ink_px) = png_ink(&plot().render_png_raster_with_size(1892, 888).unwrap());
    assert!(ink_px < ink300 * 0.6, "{ink_px} vs {ink300}");
}

#[cfg(feature = "plotters")]
#[test]
fn ggsave_writes_physical_sizes() {
    let dir = std::env::temp_dir().join(format!("ggplot-rs-527-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let png = dir.join("c.png");
    plot()
        .ggsave(png.to_str().unwrap(), 4.0, 3.0, 150.0)
        .unwrap();
    let img = image::open(&png).unwrap();
    assert_eq!((img.width(), img.height()), (600, 450));
    let svg = dir.join("c.svg");
    plot()
        .ggsave(svg.to_str().unwrap(), 4.0, 3.0, 150.0)
        .unwrap();
    let text = std::fs::read_to_string(&svg).unwrap();
    assert!(text.contains(r#"width="4in" height="3in" viewBox="0 0 288 216""#));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The JSON spec (npm, CLI `--spec`) takes the same sizes.
#[cfg(feature = "spec")]
#[test]
fn a_spec_takes_physical_sizes_units_and_scale() {
    use ggplot_rs::spec::render_json;
    let data = r#""data": {"x": [1, 2, 3], "y": [2, 4, 3]}, "layers": [{"geom": "line", "aes": {"x": "x", "y": "y"}}]"#;
    let root = |svg: &str| svg[..svg.find('>').unwrap()].to_string();
    let svg = render_json(&format!(
        r#"{{{data}, "width": "16cm", "height": "7.5cm"}}"#
    ))
    .unwrap()
    .0;
    assert!(
        root(&svg).contains(r#"width="16cm" height="7.5cm" viewBox="0 0 454 213""#),
        "{}",
        root(&svg)
    );
    let svg = render_json(&format!(
        r#"{{{data}, "width": 4, "height": 3, "units": "in"}}"#
    ))
    .unwrap()
    .0;
    assert!(
        root(&svg).contains(r#"width="4in" height="3in" viewBox="0 0 288 216""#),
        "{}",
        root(&svg)
    );
    // scale 2: the same page, half the canvas — text twice its theme size
    let svg = render_json(&format!(
        r#"{{{data}, "width": 4, "height": 3, "units": "in", "scale": 2}}"#
    ))
    .unwrap()
    .0;
    assert!(
        root(&svg).contains(r#"width="4in" height="3in" viewBox="0 0 144 108""#),
        "{}",
        root(&svg)
    );
    // pixels as before
    let svg = render_json(&format!(r#"{{{data}, "width": 500, "height": 300}}"#))
        .unwrap()
        .0;
    assert!(
        root(&svg).contains(r#"width="500" height="300" viewBox="0 0 500 300""#),
        "{}",
        root(&svg)
    );
    for bad in [
        r#""width": "16furlongs""#,
        r#""width": 4, "units": "ft""#,
        r#""width": 0"#,
        r#""units": "cm""#,
    ] {
        assert!(
            render_json(&format!(r#"{{{data}, {bad}}}"#)).is_err(),
            "{bad}"
        );
    }
}
