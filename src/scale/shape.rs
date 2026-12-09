use crate::aes::Aesthetic;
use crate::data::Value;
use crate::render::backend::PointShape;
use indexmap::IndexSet;

use super::Scale;

/// Discrete shape scale — maps categories to point shapes.
#[derive(Clone, Debug)]
pub struct ScaleShapeDiscrete {
    name: String,
    levels: IndexSet<String>,
    /// Keep levels in data order instead of R's sorted order.
    data_order: bool,
}

impl Default for ScaleShapeDiscrete {
    fn default() -> Self {
        Self::new()
    }
}

impl ScaleShapeDiscrete {
    pub fn new() -> Self {
        ScaleShapeDiscrete {
            name: String::new(),
            levels: IndexSet::new(),
            data_order: false,
        }
    }
}

impl Scale for ScaleShapeDiscrete {
    fn aesthetic(&self) -> Aesthetic {
        Aesthetic::Shape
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

    fn map_to_shape(&self, value: &Value) -> Option<PointShape> {
        let key = value.key_str();
        use PointShape::*;
        let palette = [Circle, Triangle, Square, Plus, SquareCross, Asterisk];
        let shape = self
            .levels
            .get_index_of(key.as_ref())
            .and_then(|i| palette.get(i))
            .copied();
        Some(shape.unwrap_or(Blank))
    }

    fn validate(&self, warnings: &mut Vec<String>) {
        if self.levels.len() > 6 {
            warnings.push(format!("The default shape palette supports 6 levels; {} were requested. Use a manual shape scale for additional levels.", self.levels.len()));
        }
    }

    fn clone_box(&self) -> Box<dyn Scale> {
        Box::new(self.clone())
    }

    fn reset_training(&mut self) {
        self.levels.clear();
    }
}
