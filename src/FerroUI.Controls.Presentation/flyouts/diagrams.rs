//! The galleries and menus for SmartArt: its layouts, styles and colors, and what can be added.

use super::gallery::{Choice, Gallery};
use crate::commands::EditorCommand as C;
use crate::editor::menus::{commands, Entry};
use crate::editor::{EditorPane, PresentationEditor};
use ferroui_controls_office::{diagram_colors, diagram_layouts, diagram_nodes, diagram_tile, sample_diagram};
use ferroui_openxml_diagram::model::HierarchyBranch;
use ferroui_openxml_diagram::{ColorsKind, Diagram, LayoutKind, StyleKind};
use ferroui_presentation::edit::Editor;
use std::rc::Rc;
use std::sync::Arc;

/// The size of the pictures of layouts, and of those of the diagram itself.
const LAYOUT: (f64, f64) = (84.0, 60.0);
const LARGE: (f64, f64) = (104.0, 76.0);

/// Every layout as a picture of it, in its categories.
fn layouts(editor: &Editor, run: fn(&mut Editor, LayoutKind)) -> (Gallery, Vec<LayoutKind>) {
    let mut gallery = Gallery::new(LAYOUT, 6);
    let mut all = Vec::new();
    for (category, kinds) in diagram_layouts() {
        let choice = |kind: LayoutKind| {
            let (renderer, context) = (Rc::clone(editor.renderer()), Rc::clone(&editor.laid().context));
            let tile = diagram_tile(kind.name(), 5.0, move |size| {
                Some(renderer.draw_diagram_sample(&context, &sample_diagram(kind), size))
            });
            Choice::new(tile.name, tile.draw, move |editor: &mut Editor| run(editor, kind))
        };
        gallery = gallery.part(category.name(), kinds.iter().copied().map(choice).collect());
        all.extend(kinds);
    }
    (gallery, all)
}

pub(super) fn insert_gallery(editor: &PresentationEditor) -> Option<Gallery> {
    let insert = |editor: &mut Editor, kind: LayoutKind| {
        let nodes: Vec<(usize, &str)> = diagram_nodes(kind).iter().map(|level| (*level, "")).collect();
        editor.insert_diagram(kind, &nodes);
    };
    let gallery = editor.session()?.read(|editor| layouts(editor, insert)).0.without_preview();
    // The nodes are empty, so the next step is to write into them.
    Some(gallery.after(|editor| editor.show_pane(Some(EditorPane::DiagramText))))
}

pub(super) fn layout_gallery(editor: &PresentationEditor) -> Option<Gallery> {
    let set = |editor: &mut Editor, kind: LayoutKind| {
        editor.change_diagram("SmartArt Layout", |diagram| {
            diagram.set_layout(kind);
            true
        });
    };
    editor.session()?.read(|editor| {
        let now = editor.diagram_format()?.layout;
        let (gallery, all) = layouts(editor, set);
        Some(gallery.selected(all.iter().position(|kind| Some(*kind) == now)))
    })
}

/// The layouts for the paragraphs of the selected shape.
pub(super) fn text_gallery(editor: &PresentationEditor) -> Option<Gallery> {
    let make = |editor: &mut Editor, kind: LayoutKind| {
        editor.text_to_diagram(kind);
    };
    Some(editor.session()?.read(|editor| layouts(editor, make)).0)
}

/// The selected diagram with a change made, when a tile shows it first.
fn seen(
    editor: &Editor,
    name: String,
    set: impl Fn(&mut Diagram) + Clone + 'static,
    title: &'static str,
) -> Option<Choice> {
    let diagram: Arc<Diagram> = editor.diagram()?;
    let (renderer, context) = (Rc::clone(editor.renderer()), Rc::clone(&editor.laid().context));
    let width = editor.laid().shape(editor.diagram_id()?)?.size().width;
    let own = set.clone();
    let tile = diagram_tile(name, (width / LARGE.0).clamp(3.0, 10.0), move |size| {
        let mut changed = Diagram::clone(&diagram);
        own(&mut changed);
        Some(renderer.draw_diagram_sample(&context, &changed, size))
    });
    Some(Choice::new(tile.name, tile.draw, move |editor: &mut Editor| {
        editor.change_diagram(title, |diagram| {
            set(diagram);
            true
        });
    }))
}

pub(super) fn style_gallery(editor: &PresentationEditor) -> Option<Gallery> {
    editor.session()?.read(|editor| {
        let now = editor.diagram_format()?.style;
        let choice = |style: StyleKind| {
            seen(editor, style.name().to_owned(), move |diagram| diagram.set_style(style), "SmartArt Style")
        };
        let choices: Option<Vec<Choice>> = StyleKind::ALL.iter().copied().map(choice).collect();
        let selected = StyleKind::ALL.iter().position(|style| Some(*style) == now);
        Some(Gallery::new(LARGE, 5).part("", choices?).selected(selected))
    })
}

pub(super) fn color_gallery(editor: &PresentationEditor) -> Option<Gallery> {
    editor.session()?.read(|editor| {
        let now = editor.diagram_format()?.colors;
        let mut gallery = Gallery::new(LARGE, 5);
        let mut all = Vec::new();
        for (title, kinds) in diagram_colors() {
            let choice = |colors: &ColorsKind| {
                let colors = *colors;
                seen(editor, colors.name(), move |diagram| diagram.set_colors(colors), "SmartArt Colors")
            };
            gallery = gallery.part(title, kinds.iter().map(choice).collect::<Option<Vec<Choice>>>()?);
            all.extend(kinds);
        }
        Some(gallery.selected(all.iter().position(|colors| Some(*colors) == now)))
    })
}

/// What can be added next to the selected node.
pub(super) fn nodes() -> Vec<Entry> {
    commands(&[C::AddNodeAfter, C::AddNodeBefore, C::AddNodeAbove, C::AddNodeBelow, C::AddAssistant])
}

/// How the nodes under the selected one of an organization chart are placed.
pub(super) fn branches(editor: &PresentationEditor) -> Vec<Entry> {
    const ALL: [(HierarchyBranch, &str); 4] = [
        (HierarchyBranch::Standard, "Standard"),
        (HierarchyBranch::Hanging, "Both"),
        (HierarchyBranch::Left, "Left Hanging"),
        (HierarchyBranch::Right, "Right Hanging"),
    ];
    let format = editor.session().and_then(|session| session.read(|editor| editor.diagram_format()));
    let now = format.and_then(|format| format.branch);
    let entry = |(branch, name): (HierarchyBranch, &str)| {
        let run = move |this: &PresentationEditor| {
            if let Some(session) = this.session() {
                session.edit(|editor| editor.set_diagram_branch(branch));
            }
        };
        Entry::Other(name.to_owned(), now == Some(branch), Rc::new(run))
    };
    ALL.into_iter().map(entry).collect()
}

/// The menu for SmartArt on the slide.
pub(crate) fn diagram_menu(editor: &PresentationEditor) -> Vec<Entry> {
    let Some(diagram) = editor.status().and_then(|status| status.diagram) else { return Vec::new() };
    let mut menu = Vec::new();
    if diagram.has_node {
        menu.push(Entry::Menu("Add Shape", nodes()));
        menu.extend(commands(&[C::PromoteNode, C::DemoteNode, C::MoveNodeUp, C::MoveNodeDown]));
        if diagram.format.is_organization_chart {
            menu.push(Entry::Menu("Layout", branches(editor)));
        }
        if diagram.can_have_picture {
            menu.push(C::DiagramPicture.into());
        }
        menu.push(Entry::Line);
    }
    menu.extend(commands(&[C::DiagramTextPane, C::ReverseDiagram, C::ResetDiagram]));
    menu.push(Entry::Menu("Convert", commands(&[C::DiagramToText, C::DiagramToShapes])));
    menu.push(Entry::Line);
    menu
}
