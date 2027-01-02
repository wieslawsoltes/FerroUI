//! The galleries and menus for SmartArt: its layouts, styles and colors, and what can be added.

use super::gallery::{Choice, Gallery};
use super::sample::DrawingSamples;
use crate::commands::EditorCommand as C;
use crate::editor::menus::{commands, Entry};
use crate::editor::objects::Objects;
use crate::editor::SpreadsheetEditor;
use ferroui_controls_office::{diagram_colors, diagram_layouts, diagram_tile, sample_diagram, Tile};
use ferroui_openxml_diagram::model::HierarchyBranch;
use ferroui_openxml_diagram::{ColorsKind, Diagram, LayoutKind, StyleKind};
use std::rc::Rc;

/// The size of the pictures of layouts, and of those of the diagram itself.
const LAYOUT: (f64, f64) = (84.0, 60.0);
const LARGE: (f64, f64) = (104.0, 76.0);

/// Every layout as a picture of it, in its categories.
fn layouts(
    editor: &SpreadsheetEditor,
    step: &'static str,
    choice: impl Fn(Tile, LayoutKind) -> Choice,
) -> Option<(Gallery, Vec<LayoutKind>)> {
    let samples = DrawingSamples::new(&*editor.session()?);
    let (mut gallery, mut all) = (Gallery::new(step, LAYOUT, 6), Vec::new());
    for (category, kinds) in diagram_layouts() {
        let tile = |kind: LayoutKind| {
            let samples = Rc::clone(&samples);
            let draw = move |size| Some(samples.diagram(&sample_diagram(kind), &[], size));
            choice(diagram_tile(kind.name(), 5.0, draw), kind)
        };
        gallery = gallery.part(category.name(), kinds.iter().copied().map(tile).collect());
        all.extend(kinds);
    }
    Some((gallery, all))
}

pub(super) fn insert_gallery(editor: &SpreadsheetEditor) -> Option<Gallery> {
    let insert = |tile: Tile, kind| Choice::act(tile.name, tile.draw, move |editor| editor.insert_diagram(kind));
    Some(layouts(editor, "Insert SmartArt", insert)?.0)
}

pub(super) fn layout_gallery(editor: &SpreadsheetEditor) -> Option<Gallery> {
    let now = LayoutKind::from_id(editor.grid().selected_diagram()?.layout.id());
    let scope = editor.objects()?.scope();
    let set = |tile: Tile, kind: LayoutKind| {
        let change = move |objects: &mut Objects| {
            objects.change_diagram("SmartArt Layout", |diagram| {
                diagram.set_layout(kind);
                true
            });
        };
        Choice::new(tile.name, tile.draw, scope.change(change))
    };
    let (gallery, all) = layouts(editor, "SmartArt Layout", set)?;
    Some(gallery.selected(all.iter().position(|kind| Some(*kind) == now)))
}

/// What a choice does to a diagram.
type Change = Rc<dyn Fn(&mut Diagram)>;

/// Makes a choice that shows the selected diagram with a change made.
fn seen(editor: &SpreadsheetEditor, step: &'static str) -> Option<impl Fn(String, Change) -> Choice> {
    let (diagram, scope) = (editor.grid().selected_diagram()?, editor.objects()?.scope());
    let samples = DrawingSamples::new(&*editor.session()?);
    let images: Rc<[_]> = editor.diagram_images().into();
    let width = editor.grid().size_of(*editor.grid().selected_drawings().first()?)?.width;
    Some(move |name: String, set: Change| {
        let (own, diagram, samples, images) = (Rc::clone(&set), Rc::clone(&diagram), Rc::clone(&samples), Rc::clone(&images));
        let tile = diagram_tile(name, (width / LARGE.0).clamp(3.0, 10.0), move |size| {
            let mut changed = Diagram::clone(&diagram);
            own(&mut changed);
            Some(samples.diagram(&changed, &images, size))
        });
        let change = move |objects: &mut Objects| {
            objects.change_diagram(step, |diagram| {
                set(diagram);
                true
            });
        };
        Choice::new(tile.name, tile.draw, scope.change(change))
    })
}

pub(super) fn style_gallery(editor: &SpreadsheetEditor) -> Option<Gallery> {
    let (now, choice) = (editor.grid().selected_diagram()?, seen(editor, "SmartArt Style")?);
    let now = StyleKind::from_id(&now.style.description.id);
    let style = |style: StyleKind| {
        let set: Rc<dyn Fn(&mut Diagram)> = Rc::new(move |diagram: &mut Diagram| diagram.set_style(style));
        choice(style.name().to_owned(), set)
    };
    let selected = StyleKind::ALL.iter().position(|style| Some(*style) == now);
    Some(
        Gallery::new("SmartArt Style", LARGE, 5).part("", StyleKind::ALL.iter().copied().map(style).collect()).selected(selected),
    )
}

pub(super) fn color_gallery(editor: &SpreadsheetEditor) -> Option<Gallery> {
    let (now, choice) = (editor.grid().selected_diagram()?, seen(editor, "SmartArt Colors")?);
    let now = ColorsKind::from_id(&now.colors.description.id);
    let (mut gallery, mut all) = (Gallery::new("SmartArt Colors", LARGE, 5), Vec::new());
    for (title, kinds) in diagram_colors() {
        let colors = |colors: &ColorsKind| {
            let colors = *colors;
            let set: Rc<dyn Fn(&mut Diagram)> = Rc::new(move |diagram: &mut Diagram| diagram.set_colors(colors));
            choice(colors.name(), set)
        };
        gallery = gallery.part(title, kinds.iter().map(colors).collect());
        all.extend(kinds);
    }
    Some(gallery.selected(all.iter().position(|colors| Some(*colors) == now)))
}

/// What can be added next to the selected node.
pub(crate) fn nodes() -> Vec<Entry> {
    commands(&[C::AddNodeAfter, C::AddNodeBefore, C::AddNodeAbove, C::AddNodeBelow, C::AddAssistant])
}

/// How the nodes under the selected one of an organization chart are placed.
pub(crate) fn branches(editor: &SpreadsheetEditor) -> Vec<Entry> {
    const ALL: [(HierarchyBranch, &str); 4] = [
        (HierarchyBranch::Standard, "Standard"),
        (HierarchyBranch::Hanging, "Both"),
        (HierarchyBranch::Left, "Left Hanging"),
        (HierarchyBranch::Right, "Right Hanging"),
    ];
    let grid = editor.grid();
    let (Some(diagram), Some(node)) = (grid.selected_diagram(), grid.diagram_node()) else { return Vec::new() };
    let now = diagram.branch_layout(&node);
    let entry = |(branch, name): (HierarchyBranch, &'static str)| {
        let node = node.clone();
        Entry::other(name.to_owned(), now == Some(branch), move |editor: &SpreadsheetEditor| {
            editor.grid().change_diagram("SmartArt Layout", false, |diagram| diagram.set_branch_layout(&node, branch))
        })
    };
    ALL.into_iter().map(entry).collect()
}
