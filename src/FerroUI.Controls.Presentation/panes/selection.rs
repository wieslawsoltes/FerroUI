//! The pane with the names of everything on the slide, from the front to the back.

use super::form::{button, label, Form};
use super::rows::Rows;
use super::{flat_button, Pane};
use crate::commands::EditorCommand;
use crate::editor::PresentationEditor;
use ferroui_base::input::{InputElement, Key};
use ferroui_base::layout::Orientation;
use ferroui_base::reactive::Subscription;
use ferroui_base::{Ref, Thickness, WeakRef};
use ferroui_controls::{Control, Dock, DockPanel, SelectionMode, StackPanel, TextBox};
use ferroui_presentation::edit::Selection;
use ferroui_presentation::model::{Shape, ShapeContent};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

#[derive(Clone, PartialEq)]
struct Row {
    shape: u32,
    name: String,
    /// How many groups are around it.
    depth: usize,
    is_hidden: bool,
}

pub(super) struct SelectionPane {
    form: Form,
    control: Ref<Control>,
    editor: Rc<RefCell<Option<WeakRef<PresentationEditor>>>>,
    changes: RefCell<Option<Subscription>>,
}

impl Pane for SelectionPane {
    fn control(&self) -> Ref<Control> {
        self.control.clone()
    }

    fn set_editor(&self, editor: Option<&PresentationEditor>) {
        *self.editor.borrow_mut() = editor.map(|editor| editor.to_ref().downgrade());
        let session = editor.and_then(|editor| editor.session());
        *self.changes.borrow_mut() = session.as_ref().map(|session| {
            let form = self.form.clone();
            session.changed(move |_| form.update())
        });
        self.form.set_session(session.as_ref());
    }
}

/// The shapes from the front to the back, each group before what is in it.
fn add_rows(shapes: &[Arc<Shape>], depth: usize, rows: &mut Vec<Row>) {
    for shape in shapes.iter().rev() {
        let name = match &*shape.name {
            "" => format!("Object {}", shape.id),
            name => name.to_owned(),
        };
        rows.push(Row { shape: shape.id, name, depth, is_hidden: shape.is_hidden });
        if let ShapeContent::Group(children) = &shape.content {
            add_rows(children, depth + 1, rows);
        }
    }
}

impl SelectionPane {
    pub fn create() -> Rc<dyn Pane> {
        let form = Form::new();
        let editor: Rc<RefCell<Option<WeakRef<PresentationEditor>>>> = Rc::default();
        let tools = StackPanel::new();
        tools.set_orientation(Orientation::Horizontal);
        tools.set_spacing(6.0);
        for (text, is_hidden) in [("Show All", false), ("Hide All", true)] {
            let form = form.clone();
            tools.children().add(button(text, move || {
                let Some(session) = form.session() else { return };
                session.edit(|editor| {
                    let shapes: Vec<u32> = editor.sheet().shapes.iter().map(|shape| shape.id).collect();
                    let selection = editor.selection().clone();
                    editor.select(Selection::shapes(shapes));
                    editor.change_shapes("Selection Pane", |shape, _| shape.is_hidden = is_hidden);
                    editor.select(selection);
                });
            }));
        }
        for (text, command) in [("▲", EditorCommand::BringForward), ("▼", EditorCommand::SendBackward)] {
            let owner = Rc::clone(&editor);
            let button = button(text, move || {
                if let Some(editor) = owner.borrow().as_ref().and_then(WeakRef::upgrade) {
                    editor.execute(command);
                }
            });
            ferroui_controls::ToolTip::set_tip(&button, Some(Rc::new(command.label().to_owned())));
            tools.children().add(button);
        }
        let ids: Rc<RefCell<Vec<u32>>> = Rc::default();
        let (own, known, rows_form) = (form.clone(), Rc::clone(&ids), form.clone());
        let rows = Rows::new(
            move |row: &Row| make_row(&rows_form, row),
            move |chosen| {
                let shapes = known.borrow().clone();
                let shapes = chosen.iter().filter_map(|index| shapes.get(*index).copied()).collect();
                if let Some(session) = own.session() {
                    session.edit(|editor| editor.select(Selection::shapes(shapes)));
                }
            },
        );
        rows.list.set_selection_mode(SelectionMode::MULTIPLE);
        form.add(rows.list.clone());
        form.on_update(move |editor| {
            let mut all = Vec::new();
            add_rows(&editor.sheet().shapes, 0, &mut all);
            *ids.borrow_mut() = all.iter().map(|row| row.shape).collect();
            let selected = &editor.selection().shapes;
            let is_selected = |(_, row): &(usize, &Row)| selected.contains(&row.shape);
            let selected: Vec<usize> = all.iter().enumerate().filter(is_selected).map(|(index, _)| index).collect();
            rows.set(all, &selected);
        });
        let (top, content) = (tools.upcast(), form.panel().clone().upcast());
        let control = super::frame("Selection", &editor, Some(top), content).upcast();
        Rc::new(Self { form, control, editor, changes: RefCell::default() })
    }
}

fn make_row(form: &Form, row: &Row) -> Ref<Control> {
    let panel = DockPanel::new();
    panel.set_margin(Thickness::new(row.depth as f64 * 16.0, 0.0, 0.0, 0.0));
    let (shape, is_hidden) = (row.shape, row.is_hidden);
    let eye = flat_button(if is_hidden { "—" } else { "👁" }, if is_hidden { "Show" } else { "Hide" });
    let own = form.clone();
    eye.click(move |_, _| {
        if let Some(session) = own.session() {
            session.edit(|editor| editor.set_shape_hidden(shape, !is_hidden));
        }
    });
    DockPanel::set_dock(&eye, Dock::Right);
    panel.children().add(eye);
    let name = label(&row.name);
    name.set_opacity(if is_hidden { 0.5 } else { 1.0 });
    panel.children().add(name.clone());
    // A double click on the name begins to change it.
    let (own, old, weak) = (form.clone(), row.name.clone(), panel.downgrade());
    name.add_handler(InputElement::double_tapped_event(), move |_, e| {
        let (Some(panel), Some(session)) = (weak.upgrade(), own.session()) else { return };
        e.set_handled(true);
        let children = panel.children();
        if children.count() == 0 {
            return;
        }
        let label = children.get(children.count() - 1);
        label.set_is_visible(false);
        let input = TextBox::new();
        input.set_text(Some(&old));
        let take = {
            let (session, old, input, label) = (session, old.clone(), input.downgrade(), label.downgrade());
            move |takes: bool| {
                let Some(input) = input.upgrade().filter(|input| input.is_visible()) else { return };
                input.set_is_visible(false);
                if let Some(label) = label.upgrade() {
                    label.set_is_visible(true);
                }
                let text = input.text().unwrap_or_default();
                if takes && !text.trim().is_empty() && text != old {
                    session.edit(|editor| editor.rename_shape(shape, text.trim()));
                }
            }
        };
        let take = Rc::new(take);
        let on_key = Rc::clone(&take);
        input.add_handler(InputElement::key_down_event(), move |_, e| {
            if matches!(e.key, Key::Enter | Key::Escape) {
                e.set_handled(true);
                on_key(e.key == Key::Enter);
            }
        });
        input.add_handler(InputElement::lost_focus_event(), move |_, _| take(true));
        children.add(input.clone());
        input.focus();
        input.select_all();
    });
    panel.upcast()
}
