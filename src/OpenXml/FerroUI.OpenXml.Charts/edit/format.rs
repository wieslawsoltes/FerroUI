//! Changes of the look of a part that begin with the one it has, as the commands for shapes and
//! texts make them.

use super::ChartEditor;
use crate::draw::Part;
use crate::kind::ChartKind;
use crate::model::ChartSpace;
use ferroui_drawingml::effect::Effects;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::line::Line;
use ferroui_drawingml::properties::edit as set;
use ferroui_drawingml::text::CharacterProperties;
use ferroui_openxml::xml::{Element, Node};
use ferroui_openxml::Ns;

fn is_text_properties(element: &Element) -> bool {
    element.ns == Ns::A && matches!(&*element.local, "defRPr" | "rPr" | "endParaRPr")
}

/// Each change gets the chart as it was read from the same markup.
impl ChartEditor<'_> {
    /// Fills a part. In a chart with lines, the fill of a series is that of its marks.
    pub fn set_fill(&mut self, space: &ChartSpace, part: Part, fill: &Fill) -> bool {
        if !space.fills_marks(part) {
            return self.format(part, |properties| set::set_fill(properties, Some(fill)));
        }
        self.format_marker(part, |marker| {
            let mut properties = marker.child(Ns::C, "spPr").cloned().unwrap_or_else(|| Element::new(Ns::C, "spPr"));
            set::set_fill(&mut properties, Some(fill));
            marker.children.retain(|node| !matches!(node, Node::Element(child) if child.is(Ns::C, "spPr")));
            marker.push(properties);
        })
    }

    /// Gives a part its automatic fill again.
    pub fn clear_fill(&mut self, space: &ChartSpace, part: Part) -> bool {
        if !space.fills_marks(part) {
            return self.format(part, |properties| set::set_fill(properties, None));
        }
        self.format_marker(part, |marker| {
            if let Some(properties) = marker.child_mut(Ns::C, "spPr") {
                set::set_fill(properties, None);
            }
        })
    }

    /// Gives a part its automatic line again.
    pub fn clear_line(&mut self, part: Part) -> bool {
        self.format(part, |properties| set::set_line(properties, None))
    }

    /// Changes the line of a part or the one around it.
    pub fn change_line(&mut self, space: &ChartSpace, part: Part, change: impl FnOnce(&mut Line)) -> bool {
        let known = space.properties_of(part).and_then(|known| known.line.as_deref().cloned());
        let mut line = known.unwrap_or_default();
        change(&mut line);
        self.format(part, |properties| set::set_line(properties, Some(&line)))
    }

    pub fn change_effects(&mut self, space: &ChartSpace, part: Part, change: impl FnOnce(&mut Effects)) -> bool {
        let known = space.properties_of(part).and_then(|known| known.effects.as_deref().cloned());
        let mut effects = known.unwrap_or_default();
        change(&mut effects);
        self.format(part, |properties| set::set_effects(properties, Some(&effects)))
    }

    /// Changes the look of the text of a part; that of the whole chart changes all its texts.
    /// `change` gets what a text says itself, and that with what it inherits.
    pub fn change_characters(
        &mut self,
        space: &ChartSpace,
        part: Part,
        change: &dyn Fn(&mut CharacterProperties, &CharacterProperties),
    ) -> bool {
        if !part.has_text() {
            return false;
        }
        let base = space.characters_of(part);
        let edit = |element: &mut Element| {
            let mut own = CharacterProperties::read(element);
            let mut resolved = own.clone();
            resolved.inherit(&base);
            change(&mut own, &resolved);
            *element = own.write(&element.local);
        };
        if part != Part::ChartArea {
            return self.format_text(part, edit);
        }
        // The texts without a look of their own have that of the chart.
        if !self.format_text(part, |_| {}) {
            return false;
        }
        self.space.visit_mut(&mut |element| {
            if is_text_properties(element) {
                edit(element);
            }
        });
        self.finish();
        true
    }

    /// The number of the series that a part belongs to, what kind it has, and whether it is on the
    /// second axes.
    pub fn series_kind(&self, space: &ChartSpace, part: Part) -> Option<(usize, ChartKind, bool)> {
        let (group, series) = part.series()?;
        let kind = self.group_kinds().get(group).copied().flatten()?;
        Some((self.series_number(group, series), kind, space.is_secondary(group)))
    }

    /// Writes the text of a title; an empty one takes the title away.
    pub fn set_title_text(&mut self, part: Part, text: &str) -> bool {
        match text.trim() {
            "" => self.delete(part),
            _ => self.set_title(part, Some(text)),
        }
    }
}
