//! The galleries and menus for SmartArt: its layouts, styles and colors, and what can be added.

use super::gallery::{Choice, Gallery};
use crate::diagrams::{change_diagram, diagram, insert_diagram, set_branch};
use crate::menus::{commands, Entry};
use crate::panes::WordPane;
use crate::session::WordSession;
use crate::word_editor::WordEditor;
use crate::WordCommand;
use ferroui_controls_office::{diagram_colors, diagram_layouts, diagram_tile, sample_diagram};
use ferroui_openxml_diagram::model::HierarchyBranch;
use ferroui_openxml_diagram::{ColorsKind, Diagram, LayoutKind, StyleKind};
use ferroui_word_model::edit::Editor;
use std::rc::Rc;

/// The size of the pictures of layouts, and of those of the graphic itself.
const LAYOUT: (f64, f64) = (72.0, 52.0);
const LARGE: (f64, f64) = (96.0, 70.0);

/// Every layout as a picture of it, in its categories.
fn layouts(
    session: &Rc<WordSession>,
    run: fn(&mut Editor, LayoutKind),
) -> (Gallery, Vec<LayoutKind>) {
    let mut gallery = Gallery::new(LAYOUT, 6);
    let mut all = Vec::new();
    for (category, kinds) in diagram_layouts() {
        let choice = |kind: LayoutKind| {
            let session = session.clone();
            let tile = diagram_tile(kind.name(), 5.0, move |size| {
                let sample = sample_diagram(kind);
                Some(session.layout(|layout, painter| painter.draw_diagram(layout, &sample, size)))
            });
            Choice::new(tile.name, tile.draw, move |editor| run(editor, kind))
        };
        let choices = kinds.iter().copied().map(choice).collect();
        gallery = gallery.part(category.name(), choices);
        all.extend(kinds);
    }
    (gallery, all)
}

pub(super) fn insert_gallery(session: &Rc<WordSession>) -> Gallery {
    let insert = |editor: &mut Editor, kind: LayoutKind| {
        insert_diagram(editor, kind);
    };
    let gallery = layouts(session, insert).0.without_preview();
    // The nodes are empty, so the next step is to write into them.
    gallery.after(|editor, _| {
        editor.show_pane(WordPane::DiagramText, true);
    })
}

pub(super) fn layout_gallery(session: &Rc<WordSession>) -> Option<Gallery> {
    let now = session.diagram_look()?.layout;
    let set = |editor: &mut Editor, kind: LayoutKind| {
        change_diagram(editor, false, |diagram| {
            diagram.set_layout(kind);
            true
        });
    };
    let (gallery, all) = layouts(session, set);
    Some(gallery.selected(all.iter().position(|kind| Some(*kind) == now)))
}

/// The selected graphic with a change made, when a tile shows it first.
fn seen(
    session: &Rc<WordSession>,
    name: String,
    set: impl Fn(&mut Diagram) + Clone + 'static,
) -> Option<Choice> {
    let known = session.read(diagram)?;
    let width = session.read(|editor| crate::look::selected(editor).map(|drawing| drawing.width));
    let width = ferroui_openxml::units::emu_to_pixels(width?);
    let (session, own) = (session.clone(), set.clone());
    let scale = (width / LARGE.0).clamp(3.0, 10.0);
    let tile = diagram_tile(name, scale, move |size| {
        let mut changed = Diagram::clone(&known);
        own(&mut changed);
        Some(session.layout(|layout, painter| painter.draw_diagram(layout, &changed, size)))
    });
    Some(Choice::new(tile.name, tile.draw, move |editor| {
        change_diagram(editor, false, |diagram| {
            set(diagram);
            true
        });
    }))
}

pub(super) fn style_gallery(session: &Rc<WordSession>) -> Option<Gallery> {
    let now = session.diagram_look()?.style;
    let choice = |style: StyleKind| {
        seen(session, style.name().to_owned(), move |diagram| {
            diagram.set_style(style)
        })
    };
    let choices: Option<Vec<Choice>> = StyleKind::ALL.iter().copied().map(choice).collect();
    let selected = StyleKind::ALL.iter().position(|style| Some(*style) == now);
    Some(Gallery::new(LARGE, 5).part("", choices?).selected(selected))
}

pub(super) fn color_gallery(session: &Rc<WordSession>) -> Option<Gallery> {
    let now = session.diagram_look()?.colors;
    let mut gallery = Gallery::new(LARGE, 5);
    let mut all = Vec::new();
    for (title, kinds) in diagram_colors() {
        let choice = |colors: &ColorsKind| {
            let colors = *colors;
            seen(session, colors.name(), move |diagram| {
                diagram.set_colors(colors)
            })
        };
        let choices: Option<Vec<Choice>> = kinds.iter().map(choice).collect();
        gallery = gallery.part(title, choices?);
        all.extend(kinds);
    }
    Some(gallery.selected(all.iter().position(|colors| Some(*colors) == now)))
}

/// What can be added next to the selected node.
pub(super) fn nodes() -> Vec<Entry> {
    use WordCommand as C;
    commands(&[
        C::AddNodeAfter,
        C::AddNodeBefore,
        C::AddNodeAbove,
        C::AddNodeBelow,
        C::AddAssistant,
    ])
}

/// How the nodes under the selected one of an organization chart are placed.
pub(super) fn branches(session: &WordSession) -> Vec<Entry> {
    const ALL: [(HierarchyBranch, &str); 4] = [
        (HierarchyBranch::Standard, "Standard"),
        (HierarchyBranch::Hanging, "Both"),
        (HierarchyBranch::Left, "Left Hanging"),
        (HierarchyBranch::Right, "Right Hanging"),
    ];
    let now = session.diagram_look().and_then(|look| look.branch);
    let entry = |(branch, name): (HierarchyBranch, &str)| {
        let run = move |this: &WordEditor| {
            if let Some(session) = this.session().filter(|_| !this.is_read_only()) {
                session.edit(|editor| set_branch(editor, branch));
            }
        };
        Entry::Other(name.to_owned(), now == Some(branch), Rc::new(run))
    };
    ALL.into_iter().map(entry).collect()
}

/// The entries for the selected graphic in the menu of the pages.
pub(crate) fn menu(session: &WordSession) -> Vec<Entry> {
    use WordCommand as C;
    let Some(look) = session.diagram_look() else {
        return Vec::new();
    };
    let mut menu = Vec::new();
    if look.has_node {
        menu.push(Entry::Menu("Add Shape", nodes()));
        menu.extend(commands(&[
            C::PromoteNode,
            C::DemoteNode,
            C::MoveNodeUp,
            C::MoveNodeDown,
        ]));
        if look.is_organization_chart {
            menu.push(Entry::Menu("Layout", branches(session)));
        }
        if session.read(crate::diagrams::can_have_picture) {
            menu.push(Entry::Named("Picture", C::NodePicture));
        }
        menu.push(Entry::Line);
    }
    menu.extend(commands(&[
        C::DiagramTextPane,
        C::ReverseDiagram,
        C::ResetDiagram,
    ]));
    menu
}
