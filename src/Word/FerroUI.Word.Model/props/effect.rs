//! The effects of text (`w14:glow` and the others), which are those of DrawingML with other names.

use super::RunProps;
use ferroui_openxml::{Element, Ns};
use std::sync::Arc;

/// The effects in the order of the file.
const NAMES: [&str; 7] = [
    "glow",
    "shadow",
    "reflection",
    "textOutline",
    "textFill",
    "scene3d",
    "props3d",
];

/// Copies an element from one of the two languages to the other. What is opacity in DrawingML is
/// transparency here.
fn translated(element: &Element, local: &str, to: Ns) -> Element {
    let mut copy = element.clone();
    copy.visit_mut(&mut |element| {
        element.ns = to;
        let attributes = if to == Ns::W14 { Ns::W14 } else { Ns::NONE };
        for attribute in &mut element.attributes {
            attribute.ns = attributes;
        }
        if &*element.local == "alpha" {
            let value = element.attr_ns(attributes, "val");
            if let Some(value) = value.and_then(|value| value.parse::<i32>().ok()) {
                element.set_attr(attributes, "val", (100_000 - value).to_string());
            }
        }
    });
    copy.local = local.into();
    copy
}

impl RunProps {
    /// An effect of the text as an element of DrawingML, which gets the name `local`.
    pub fn drawing_effect(effects: &[Arc<Element>], name: &str, local: &str) -> Option<Element> {
        let effect = effects.iter().find(|effect| &*effect.local == name)?;
        Some(translated(effect, local, Ns::A))
    }

    /// Replaces the effects with some names by new ones, which are elements of DrawingML with the
    /// names they have here.
    pub fn set_effects(&mut self, names: &[&str], new: &[Element]) {
        let mut effects = self.effects.take().unwrap_or_default();
        effects.retain(|effect| !names.contains(&&*effect.local));
        let new = new.iter();
        effects.extend(new.map(|effect| Arc::new(translated(effect, &effect.local, Ns::W14))));
        effects.sort_by_key(|effect| NAMES.iter().position(|name| *name == &*effect.local));
        self.effects = Some(effects);
    }
}
