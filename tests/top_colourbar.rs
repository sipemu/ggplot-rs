//! #670: a colourbar above the panel stays above it.
#![cfg(feature = "plotters")]
use ggplot_rs::prelude::*;

fn attr(element: &str, name: &str) -> Option<f64> {
    let v = element.split(&format!(" {name}=\"")).nth(1)?;
    v.split('"').next()?.parse().ok()
}

#[test]
fn a_colourbar_above_the_panel_stays_above_it() {
    for title in ["score", ""] {
        let col = |f: fn(f64) -> f64| -> Vec<Value> {
            (0..40).map(|i| Value::Float(f(i as f64))).collect()
        };
        let data = vec![
            ("x".to_string(), col(|i| i)),
            ("y".to_string(), col(|i| (i * 1.3).cos())),
            ("score".to_string(), col(|i| -0.72 + i * 0.0087)),
        ];
        let svg = GGPlot::new(data)
            .aes(Aes::new().x("x").y("y").color("score"))
            .geom_point()
            .guide_title(Aesthetic::Color, title)
            .legend_position(LegendPosition::Top)
            .render_svg_with_size(640, 400)
            .unwrap();
        // the panel: the first wide rect that is not the whole canvas
        let panel = svg
            .split('<')
            .filter(|e| e.starts_with("rect"))
            .find(|e| attr(e, "width").is_some_and(|w| w > 400.0 && w < 640.0))
            .and_then(|e| attr(e, "y"))
            .expect("a panel");
        let labels: Vec<f64> = svg
            .split("<text")
            .skip(1)
            // two decimals: the bar's labels, not the y axis's "-0.5"
            .filter(|e| {
                let text = e.split("</text>").next().unwrap();
                text.rsplit('>').next().unwrap().trim().len() == 5
            })
            .filter_map(|e| attr(e, "y"))
            .collect();
        assert!(labels.len() > 1, "{labels:?}");
        assert!(labels.iter().all(|y| *y < panel), "{labels:?} vs {panel}");
    }
}
