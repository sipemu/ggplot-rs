use crate::aes::Aesthetic;
use crate::data::Value;
use indexmap::IndexSet;

use super::Scale;

/// Greyscale discrete color scale.
/// Maps discrete levels to evenly-spaced grey values between `start` and `end`.
/// Default range is 0.2 (dark grey) to 0.8 (light grey), where 0.0 = black and 1.0 = white.
#[derive(Clone)]
pub struct ScaleColorGrey {
    aesthetic: Aesthetic,
    name: String,
    start: f64,
    end: f64,
    levels: IndexSet<String>,
    /// Keep levels in data order instead of R's sorted order.
    data_order: bool,
}

impl ScaleColorGrey {
    pub fn new(aesthetic: Aesthetic) -> Self {
        ScaleColorGrey {
            aesthetic,
            name: String::new(),
            start: 0.2,
            end: 0.8,
            levels: IndexSet::new(),
            data_order: false,
        }
    }

    /// Set the grey range. `start` and `end` are values in [0, 1]
    /// where 0.0 = black and 1.0 = white.
    pub fn with_range(mut self, start: f64, end: f64) -> Self {
        self.start = start;
        self.end = end;
        self
    }

    fn grey_for_index(&self, idx: usize) -> u8 {
        let n = self.levels.len().max(1);
        let t = if n == 1 {
            (self.start + self.end) / 2.0
        } else {
            self.start + (self.end - self.start) * (idx as f64 / (n - 1) as f64)
        };
        (t.clamp(0.0, 1.0) * 255.0) as u8
    }
}

impl Scale for ScaleColorGrey {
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
        let key = value.key_str();
        let idx = self.levels.get_index_of(key.as_ref()).unwrap_or(0);
        let g = self.grey_for_index(idx);
        Some((g, g, g))
    }

    fn clone_box(&self) -> Box<dyn Scale> {
        Box::new(self.clone())
    }

    fn reset_training(&mut self) {
        self.levels.clear();
    }
}
