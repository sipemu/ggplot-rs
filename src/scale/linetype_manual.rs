use crate::aes::Aesthetic;
use crate::data::Value;
use crate::render::backend::Linetype;
use indexmap::IndexSet;

use super::Scale;

/// Manual linetype scale — maps named levels to user-specified linetypes.
#[derive(Clone, Debug)]
pub struct ScaleLinetypeManual {
    name: String,
    levels: IndexSet<String>,
    /// Keep levels in data order instead of R's sorted order.
    data_order: bool,
    /// The levels named in `new`, in their order: level i takes value i.
    configured: Vec<String>,
    linetypes: Vec<Linetype>,
}

impl ScaleLinetypeManual {
    pub fn new(values: Vec<(&str, Linetype)>) -> Self {
        let levels: IndexSet<String> = values.iter().map(|(k, _)| k.to_string()).collect();
        let configured: Vec<String> = levels.iter().cloned().collect();
        let linetypes: Vec<Linetype> = values.into_iter().map(|(_, lt)| lt).collect();
        ScaleLinetypeManual {
            name: String::new(),
            levels,
            data_order: false,
            configured,
            linetypes,
        }
    }
}

impl Scale for ScaleLinetypeManual {
    fn aesthetic(&self) -> Aesthetic {
        Aesthetic::Linetype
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

    fn map_to_linetype(&self, value: &Value) -> Option<Linetype> {
        // Empty manual vector: no mapping → the geom's default (no panic).
        if self.linetypes.is_empty() {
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
        Some(self.linetypes[idx % self.linetypes.len()].clone())
    }

    fn clone_box(&self) -> Box<dyn Scale> {
        Box::new(self.clone())
    }

    fn reset_training(&mut self) {
        self.levels.clear();
    }
}
