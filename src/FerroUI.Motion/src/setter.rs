//! Named `MotionSetter` objects for live pose, theme token, and parameter tweaking.

use crate::animation::MotionTarget;
use crate::value::MotionValue;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Static/initial property assignment registered in `MotionRegistry` so the editor
/// can tweak scene poses, colors, and parameters live alongside animations.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MotionSetter {
    pub id: String,
    pub selector: String,
    pub properties: BTreeMap<String, MotionValue>,
}

impl MotionSetter {
    pub fn new(id: impl Into<String>, selector: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            selector: selector.into(),
            properties: BTreeMap::new(),
        }
    }

    pub fn with_property(mut self, name: impl Into<String>, value: MotionValue) -> Self {
        self.properties.insert(name.into(), value);
        self
    }

    pub fn set(&mut self, name: impl Into<String>, value: MotionValue) {
        self.properties.insert(name.into(), value);
    }

    pub fn remove(&mut self, name: &str) -> bool {
        self.properties.remove(name).is_some()
    }

    pub fn apply_to_target(&self, target: &mut dyn MotionTarget) {
        for (prop, val) in &self.properties {
            target.write_property(prop, val);
        }
    }
}
