//! What the galleries for SmartArt offer, and how its texts change as they are typed.

use crate::{SceneTarget, Tile};
use ferroui_base::{Matrix, Size};
use ferroui_drawingml::drawing::Scene;
use ferroui_drawingml::text::{TextBody, TextPosition, TextRange};
use ferroui_openxml_diagram::{ColorsKind, Diagram, LayoutCategory, LayoutKind};
use std::cell::OnceCell;

/// The layouts of each category. A layout can be in more than one.
pub fn diagram_layouts() -> Vec<(LayoutCategory, Vec<LayoutKind>)> {
    let of = |category: LayoutCategory| {
        let all = LayoutKind::ALL.iter().copied();
        (category, all.filter(|kind| kind.categories().contains(&category)).collect::<Vec<_>>())
    };
    LayoutCategory::ALL.into_iter().map(of).filter(|(_, kinds)| !kinds.is_empty()).collect()
}

/// The colors that a diagram can have, in groups with their titles.
pub fn diagram_colors() -> Vec<(String, Vec<ColorsKind>)> {
    let all: Vec<ColorsKind> = ColorsKind::all().collect();
    let (primary, rest) = all.split_at(3);
    let (colorful, accents) = rest.split_at(5);
    let mut groups =
        vec![("Primary Theme Colors".to_owned(), primary.to_vec()), ("Colorful".to_owned(), colorful.to_vec())];
    groups
        .extend(accents.chunks(5).enumerate().map(|(index, kinds)| (format!("Accent {}", index + 1), kinds.to_vec())));
    groups
}

/// The levels of the nodes that a new diagram has, which are empty.
pub fn diagram_nodes(kind: LayoutKind) -> &'static [usize] {
    use LayoutKind as L;
    match kind {
        L::OrganizationChart => &[0, 1, 1, 1],
        L::Hierarchy | L::HorizontalHierarchy | L::LabeledHierarchy => &[0, 1, 2, 2, 1, 2],
        L::HierarchyList => &[0, 1, 1, 0, 1, 1],
        L::TitledMatrix | L::BasicRadial | L::DivergingRadial => &[0, 1, 1, 1, 1],
        L::BasicMatrix | L::GridMatrix => &[0, 0, 0, 0],
        L::BasicBlockList
        | L::BasicCycle
        | L::TextCycle
        | L::BlockCycle
        | L::NondirectionalCycle
        | L::BasicBendingProcess
        | L::RepeatingBendingProcess => &[0, 0, 0, 0, 0],
        _ => &[0, 0, 0],
    }
}

/// A diagram with the nodes of a new one.
pub fn sample_diagram(kind: LayoutKind) -> Diagram {
    let texts: Vec<(usize, &str)> = diagram_nodes(kind).iter().map(|level| (*level, "")).collect();
    Diagram::create(kind, &texts)
}

/// A tile with a diagram. `draw` gives its picture when it is first seen: with the colors and the
/// fonts of a document, for an area that is `scale` times as large as the tile.
pub fn diagram_tile(name: impl Into<String>, scale: f64, draw: impl Fn(Size) -> Option<Scene> + 'static) -> Tile {
    let known: OnceCell<Option<(f64, Scene)>> = OnceCell::new();
    Tile::new(name, move |context, area| {
        let area = area.inflate(-4.0);
        if area.width <= 0.0 || area.height <= 0.0 {
            return;
        }
        let made = known.get_or_init(|| {
            let size = Size::new(area.width * scale, area.height * scale);
            Some((size.width, draw(size)?))
        });
        let Some((width, scene)) = made else { return };
        let scale = area.width / width;
        let state =
            context.push_transform(Matrix::create_scale(scale, scale) * Matrix::create_translation(area.x, area.y));
        scene.draw(&mut SceneTarget::new(context));
        context.pop(state);
    })
}

/// The place of a character of the text with all paragraphs, counted in characters.
fn position(text: &[char], at: usize) -> TextPosition {
    let before = &text[..at];
    let paragraph = before.iter().filter(|letter| **letter == '\n').count();
    let start = before.iter().rposition(|letter| *letter == '\n').map_or(0, |index| index + 1);
    TextPosition::new(paragraph, before[start..].iter().map(|letter| letter.len_utf16()).sum())
}

/// Changes the text of a node to what was typed for it. What stays the same keeps its look.
pub fn change_node_text(diagram: &mut Diagram, node: &str, text: &str) -> bool {
    let mut body = diagram.text(node).cloned().unwrap_or_else(|| TextBody::new(""));
    let (old, new): (Vec<char>, Vec<char>) = (body.text().chars().collect(), text.chars().collect());
    let start = old.iter().zip(&new).take_while(|(old, new)| old == new).count();
    let most = old.len().min(new.len()) - start;
    let end = old.iter().rev().zip(new.iter().rev()).take(most).take_while(|(old, new)| old == new).count();
    if start == old.len() && start == new.len() {
        return false;
    }
    let at = body.delete(TextRange::new(position(&old, start), position(&old, old.len() - end)));
    let added: String = new[start..new.len() - end].iter().collect();
    if !added.is_empty() {
        body.insert(at, &added, None);
    }
    diagram.set_text_body(node, body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_layout_and_color_is_offered() {
        let layouts = diagram_layouts();
        assert!(LayoutKind::ALL.iter().all(|kind| layouts.iter().any(|(_, kinds)| kinds.contains(kind))));
        let colors = diagram_colors();
        assert_eq!(colors.len(), 8);
        assert_eq!(colors.iter().map(|(_, kinds)| kinds.len()).sum::<usize>(), ColorsKind::all().count());
        for (title, kinds) in &colors[2..] {
            assert!(kinds.iter().all(|kind| kind.name().ends_with(title.as_str())), "{title}");
        }
    }

    #[test]
    fn a_text_keeps_the_looks_of_what_stays() {
        let mut diagram = Diagram::create(LayoutKind::BasicProcess, &[(0, "One two\u{1F600} three")]);
        let node = diagram.outline()[0].id.clone();
        let mut body = diagram.text(&node).unwrap().clone();
        body.change_characters(TextRange::new(TextPosition::new(0, 10), TextPosition::new(0, 15)), |own| {
            own.bold = Some(true);
        });
        diagram.set_text_body(&node, body);
        assert!(change_node_text(&mut diagram, &node, "One\nand 2\u{1F600} three"));
        let text = diagram.text(&node).unwrap();
        assert_eq!((text.text().as_str(), text.paragraphs.len()), ("One\nand 2\u{1F600} three", 2));
        let last = text.paragraphs[1].runs.last().unwrap();
        assert_eq!((last.properties.bold, &*last.text), (Some(true), "three"));
        assert!(!change_node_text(&mut diagram, &node, "One\nand 2\u{1F600} three"));
    }
}
