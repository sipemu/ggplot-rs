use crate::aes::Aesthetic;
use crate::data::{DataFrame, Value};
use crate::render::backend::{Linetype, PointShape};
use crate::scale::alpha::ScaleAlphaContinuous;
use crate::scale::color::{ScaleColorContinuous, ScaleColorDiscrete};
use crate::scale::continuous::ScaleContinuous;
use crate::scale::datetime::ScaleDateTime;
use crate::scale::discrete::ScaleDiscrete;
use crate::scale::linetype::ScaleLinetypeDiscrete;
use crate::scale::linewidth::ScaleLinewidthContinuous;
use crate::scale::shape::ScaleShapeDiscrete;
use crate::scale::size::ScaleSizeContinuous;

use super::Scale;

/// Registry of all scales for a plot. Handles auto-detection and training.
pub struct ScaleSet {
    scales: Vec<Box<dyn Scale>>,
    /// Discrete scales keep data order, not R's sorted order (#560).
    data_order: bool,
}

impl ScaleSet {
    pub fn new() -> Self {
        ScaleSet {
            scales: Vec::new(),
            data_order: false,
        }
    }

    /// Add a user-specified scale.
    pub fn add(&mut self, mut scale: Box<dyn Scale>) {
        // Replace existing scale for same aesthetic
        let aes = scale.aesthetic();
        self.scales.retain(|s| s.aesthetic() != aes);
        if self.data_order {
            scale.keep_data_order();
        }
        self.scales.push(scale);
    }

    /// Discrete scales — those here and those added later — keep levels in
    /// data order instead of R's sorted order (#560).
    pub fn set_data_order(&mut self) {
        self.data_order = true;
        for s in &mut self.scales {
            s.keep_data_order();
        }
    }

    /// Give every scale the plot-level default locale (scales with their own
    /// locale keep it; scales without numeric/date labels ignore it).
    pub fn set_default_locale(&mut self, locale: &crate::locale::Locale) {
        for s in &mut self.scales {
            s.set_default_locale(locale);
        }
    }

    /// Get a scale for a specific aesthetic.
    pub fn get(&self, aes: &Aesthetic) -> Option<&dyn Scale> {
        self.scales
            .iter()
            .find(|s| s.aesthetic() == *aes)
            .map(|s| s.as_ref())
    }

    /// Get mutable scale for a specific aesthetic.
    pub fn get_mut(&mut self, aes: &Aesthetic) -> Option<&mut Box<dyn Scale>> {
        self.scales.iter_mut().find(|s| s.aesthetic() == *aes)
    }

    /// Ensure a scale exists for a given aesthetic. Auto-detect type from data.
    pub fn ensure_scale(&mut self, aes: &Aesthetic, data: &DataFrame) {
        if self.get(aes).is_some() {
            return;
        }
        // OHLC values live on the y scale (via the geom's ymin/ymax extents);
        // they get no scale of their own.
        if matches!(
            aes,
            Aesthetic::Open
                | Aesthetic::High
                | Aesthetic::Low
                | Aesthetic::Close
                | Aesthetic::Slope
                | Aesthetic::Intercept
                // Reference-line intercepts live on the x / y scale; the
                // build creates that scale from them only if no layer did
                // (so a `geom_vline(0)` added first can't force a
                // continuous scale onto a discrete axis).
                | Aesthetic::Xintercept
                | Aesthetic::Yintercept
                // Interactive aesthetics carry their value straight through
                // to the mark's attributes — no visual mapping, no legend.
                | Aesthetic::Tooltip
                | Aesthetic::DataAttr(_)
                | Aesthetic::Class
                | Aesthetic::Key
                | Aesthetic::GroupWrap(_)
                // Per-row fontface (#228) is parsed straight into
                // `FontFace` — no visual mapping, no legend.
                | Aesthetic::Fontface
                // Per-row text justification: numbers used as they are.
                | Aesthetic::Hjust
                | Aesthetic::Vjust
                // Boxplot stat="identity" hinges/outliers (B3-5) live on
                // the y scale (via `column_aesthetic`/`Y_FAMILY`/the
                // build's stat_aes training list), not a scale of their
                // own.
                | Aesthetic::Lower
                | Aesthetic::Middle
                | Aesthetic::Upper
                | Aesthetic::Outliers
                // Edge-list node names (flow charts) — no scale.
                | Aesthetic::From
                | Aesthetic::To
                | Aesthetic::Subgroup
                | Aesthetic::Sets
                | Aesthetic::Highlight
        ) {
            return;
        }
        // A position scale created from extent columns alone (`xmin`/`xmax`
        // with no `x`, e.g. a Gantt bar) detects its type from them, so a
        // date range still gets a date scale.
        let fallback: &[&str] = match aes {
            Aesthetic::X => &["xmin", "xmax", "xend"],
            Aesthetic::Y => &["ymin", "ymax", "yend"],
            _ => &[],
        };
        let values = data
            .column(aes.col_name())
            .or_else(|| fallback.iter().find_map(|c| data.column(c)));

        let is_discrete = match values {
            Some(vals) => vals
                .iter()
                .any(|v| matches!(v, Value::Str(_) | Value::Bool(_))),
            None => false,
        };

        let is_datetime = match values {
            Some(vals) => vals.iter().any(|v| v.is_datetime()),
            None => false,
        };

        match aes {
            Aesthetic::Color | Aesthetic::Fill => {
                if is_discrete {
                    let scale = ScaleColorDiscrete::new(aes.clone());
                    self.scales.push(Box::new(scale));
                } else {
                    let scale = ScaleColorContinuous::new(aes.clone());
                    self.scales.push(Box::new(scale));
                }
            }
            Aesthetic::Shape => {
                let scale = ScaleShapeDiscrete::new();
                self.scales.push(Box::new(scale));
            }
            Aesthetic::Linetype => {
                let scale = ScaleLinetypeDiscrete::new();
                self.scales.push(Box::new(scale));
            }
            Aesthetic::Size => {
                let scale = ScaleSizeContinuous::new();
                self.scales.push(Box::new(scale));
            }
            Aesthetic::Linewidth => {
                let scale = ScaleLinewidthContinuous::new();
                self.scales.push(Box::new(scale));
            }
            Aesthetic::Alpha => {
                let scale = ScaleAlphaContinuous::new();
                self.scales.push(Box::new(scale));
            }
            _ => {
                if is_discrete {
                    let scale = ScaleDiscrete::new().for_aesthetic(aes.clone());
                    self.scales.push(Box::new(scale));
                } else if is_datetime {
                    let scale = ScaleDateTime::new().for_aesthetic(aes.clone());
                    self.scales.push(Box::new(scale));
                } else {
                    let scale = ScaleContinuous::new().for_aesthetic(aes.clone());
                    self.scales.push(Box::new(scale));
                }
            }
        }
        if self.data_order {
            if let Some(s) = self.scales.last_mut() {
                s.keep_data_order();
            }
        }
    }

    /// Train all scales on data from one layer.
    pub fn train_layer(&mut self, data: &DataFrame) {
        for scale in &mut self.scales {
            let col_name = scale.aesthetic().col_name().to_string();
            if let Some(values) = data.column(&col_name) {
                scale.train(values);
            }
        }
    }

    /// Map a single value through the appropriate scale.
    pub fn map_value(&self, aes: &Aesthetic, value: &Value) -> f64 {
        self.get(aes).map(|s| s.map(value)).unwrap_or(0.0)
    }

    /// Map a value to an RGB color through the appropriate color/fill scale.
    pub fn map_color(&self, aes: &Aesthetic, value: &Value) -> Option<(u8, u8, u8)> {
        self.get(aes).and_then(|s| s.map_to_color(value))
    }

    /// The `aes` scale's configured na-pattern, if any (`ScaleFillBinned::
    /// na_pattern`, #206) — a geom checks this for a row/key it would
    /// otherwise draw with the scale's flat na colour, before falling
    /// back to [`map_color`](Self::map_color)'s plain result.
    pub fn na_fill_pattern(&self, aes: &Aesthetic) -> Option<crate::render::backend::FillPattern> {
        self.get(aes).and_then(|s| s.na_fill_pattern())
    }

    /// Map a value to a point shape through the shape scale.
    pub fn map_shape(&self, value: &Value) -> Option<PointShape> {
        self.get(&Aesthetic::Shape)
            .and_then(|s| s.map_to_shape(value))
    }

    /// Map a value to a linetype through the linetype scale.
    pub fn map_linetype(&self, value: &Value) -> Option<Linetype> {
        self.get(&Aesthetic::Linetype)
            .and_then(|s| s.map_to_linetype(value))
    }

    /// Map a value to a point size through the size scale.
    pub fn map_size(&self, value: &Value) -> Option<f64> {
        self.get(&Aesthetic::Size)
            .and_then(|s| s.map_to_size(value))
    }

    /// Map a value to an alpha (opacity) through the alpha scale.
    pub fn map_alpha(&self, value: &Value) -> Option<f64> {
        self.get(&Aesthetic::Alpha)
            .and_then(|s| s.map_to_alpha(value))
    }

    /// Map a value to a stroke width through the linewidth scale.
    pub fn map_linewidth(&self, value: &Value) -> Option<f64> {
        self.get(&Aesthetic::Linewidth)
            .and_then(|s| s.map_to_size(value))
    }

    /// Override the domain limits for a scale (used by coord_cartesian zoom).
    pub fn set_limits(&mut self, aes: &Aesthetic, min: f64, max: f64) {
        if let Some(scale) = self.get_mut(aes) {
            scale.set_limits(min, max);
        }
    }

    /// Get the secondary axis for an aesthetic, if one exists.
    pub fn sec_axis(&self, aes: &Aesthetic) -> Option<&crate::scale::sec_axis::SecAxis> {
        self.get(aes).and_then(|s| s.sec_axis())
    }

    /// Get all scales.
    pub fn iter(&self) -> impl Iterator<Item = &dyn Scale> {
        self.scales.iter().map(|s| s.as_ref())
    }
}

impl Clone for ScaleSet {
    fn clone(&self) -> Self {
        ScaleSet {
            scales: self.scales.iter().map(|s| s.clone_box()).collect(),
            data_order: self.data_order,
        }
    }
}

impl Default for ScaleSet {
    fn default() -> Self {
        Self::new()
    }
}
