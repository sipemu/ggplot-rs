use crate::aes::Aesthetic;
use crate::data::Value;
use indexmap::IndexSet;

use super::color::RGBAColor;
use super::Scale;

/// Manual color scale — maps named levels to user-specified colors.
#[derive(Clone, Debug)]
pub struct ScaleManual {
    aesthetic: Aesthetic,
    name: String,
    levels: IndexSet<String>,
    /// Keep levels in data order instead of R's sorted order.
    data_order: bool,
    /// The levels named in `new`, in their order: level i takes value i.
    configured: Vec<String>,
    colors: Vec<RGBAColor>,
    /// The levels the legend lists ([`with_breaks`](Self::with_breaks)).
    listed: Option<Vec<String>>,
}

impl ScaleManual {
    pub fn new(aesthetic: Aesthetic, values: Vec<(&str, RGBAColor)>) -> Self {
        let levels: IndexSet<String> = values.iter().map(|(k, _)| k.to_string()).collect();
        let configured: Vec<String> = levels.iter().cloned().collect();
        let colors: Vec<RGBAColor> = values.iter().map(|(_, c)| *c).collect();
        ScaleManual {
            aesthetic,
            name: String::new(),
            levels,
            data_order: false,
            configured,
            colors,
            listed: None,
        }
    }

    /// The levels the legend lists, in this order (ggplot2's `breaks =`,
    /// #673); the others are drawn in their colour without an entry. See
    /// [`ScaleColorDiscrete::with_breaks`](super::color::ScaleColorDiscrete::with_breaks).
    pub fn with_breaks(mut self, levels: Vec<String>) -> Self {
        self.listed = Some(levels);
        self
    }
}

impl Scale for ScaleManual {
    fn aesthetic(&self) -> Aesthetic {
        self.aesthetic.clone()
    }

    fn keep_data_order(&mut self) {
        self.data_order = true;
    }

    fn train(&mut self, values: &[Value]) {
        super::level_order::train_levels(&mut self.levels, values, self.data_order);
    }

    fn map(&self, value: &Value) -> f64 {
        let key = value.key_str();
        self.levels
            .get_index_of(key.as_ref())
            .map(|i| i as f64)
            .unwrap_or(0.0)
    }

    fn breaks(&self) -> Vec<(f64, String)> {
        if let Some(listed) = &self.listed {
            return listed
                .iter()
                .filter_map(|l| Some((self.levels.get_index_of(l)? as f64, l.clone())))
                .collect();
        }
        self.levels
            .iter()
            .enumerate()
            .map(|(i, label)| (i as f64, label.clone()))
            .collect()
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn set_name(&mut self, name: &str) {
        self.name = name.to_string();
    }

    fn is_discrete(&self) -> bool {
        true
    }

    fn map_to_color(&self, value: &Value) -> Option<(u8, u8, u8)> {
        // No values supplied (`scale_color_manual(vec![])`): no mapping, so
        // the geom falls back to its default colour instead of panicking.
        if self.colors.is_empty() {
            return None;
        }
        let key = value.key_str();
        // by name (a level's own value, whatever the level order, #560);
        // a level not named takes the next value by position
        let idx = self
            .configured
            .iter()
            .position(|c| c == key.as_ref())
            .or_else(|| self.levels.get_index_of(key.as_ref()))
            .unwrap_or(0);
        // Wrap around when there are more levels than colours.
        let c = self.colors[idx % self.colors.len()];
        Some((c.r, c.g, c.b))
    }

    fn clone_box(&self) -> Box<dyn Scale> {
        Box::new(self.clone())
    }

    fn reset_training(&mut self) {
        self.levels.clear();
    }
}
