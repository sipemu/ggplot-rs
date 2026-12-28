//! #653 — legend keys of a discrete scale whose labels differ from its data
//! levels (here: labels with counts, as a downstream classed legend does)
//! must still draw their glyphs.

use ggplot_rs::prelude::*;
use ggplot_rs::scale::color::ScaleColorDiscrete;
use ggplot_rs::scale::Scale;

/// Delegates to a discrete colour scale but labels each break "level (n)".
#[derive(Clone)]
struct Counted(ScaleColorDiscrete);

fn level_of(v: &Value) -> Value {
    match v {
        Value::Str(s) => Value::Str(s.split(" (").next().unwrap_or(s).to_string()),
        other => other.clone(),
    }
}

impl Scale for Counted {
    fn aesthetic(&self) -> Aesthetic {
        self.0.aesthetic()
    }
    fn train(&mut self, values: &[Value]) {
        self.0.train(values)
    }
    fn map(&self, value: &Value) -> f64 {
        self.0.map(&level_of(value))
    }
    fn breaks(&self) -> Vec<(f64, String)> {
        self.0
            .breaks()
            .into_iter()
            .map(|(p, l)| (p, format!("{l} (2)")))
            .collect()
    }
    fn name(&self) -> &str {
        self.0.name()
    }
    fn set_name(&mut self, name: &str) {
        self.0.set_name(name)
    }
    fn is_discrete(&self) -> bool {
        true
    }
    fn map_to_color(&self, value: &Value) -> Option<(u8, u8, u8)> {
        self.0.map_to_color(&level_of(value))
    }
    fn clone_box(&self) -> Box<dyn Scale> {
        Box::new(self.clone())
    }
}

#[test]
fn relabelled_discrete_legend_keeps_its_keys() {
    let data = vec![
        (
            "x".to_string(),
            (0..6).map(|i| Value::Float(i as f64)).collect(),
        ),
        (
            "y".to_string(),
            (0..6).map(|i| Value::Float(i as f64)).collect(),
        ),
        (
            "g".to_string(),
            ["a", "a", "b", "b", "c", "c"]
                .iter()
                .map(|s| Value::Str(s.to_string()))
                .collect(),
        ),
    ];
    let svg = GGPlot::new(data)
        .aes(Aes::new().x("x").y("y").color("g"))
        .geom_point()
        .scale_color(Counted(ScaleColorDiscrete::new(Aesthetic::Color)))
        .render_svg_native_with_size(400, 300)
        .unwrap();
    assert!(svg.contains("a (2)"), "{svg}");
    // 6 data points + one key glyph per level.
    assert_eq!(svg.matches("<circle").count(), 6 + 3, "{svg}");
}
