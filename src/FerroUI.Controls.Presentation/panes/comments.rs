//! The pane with the comments on a slide.

use super::form::{button, label, Form};
use super::{flat_button, Pane};
use crate::commands::EditorCommand;
use crate::editor::PresentationEditor;
use crate::util::solid;
use ferroui_base::layout::Orientation;
use ferroui_base::media::{Color, FontWeight, TextWrapping};
use ferroui_base::reactive::Subscription;
use ferroui_base::{CornerRadius, Ref, Thickness, WeakRef};
use ferroui_controls::{Border, Control, Dock, DockPanel, StackPanel, TextBox};
use ferroui_presentation::edit::Editor;
use ferroui_presentation::model::{Comment, CommentStatus};
use std::cell::RefCell;
use std::rc::Rc;

/// A comment as the pane shows it, without the answers.
#[derive(Clone, PartialEq)]
struct Note {
    id: String,
    author: String,
    initials: String,
    created: String,
    text: String,
}

#[derive(Clone, PartialEq)]
struct CommentThread {
    note: Note,
    replies: Vec<Note>,
    is_resolved: bool,
}

pub(super) struct CommentsPane {
    form: Form,
    control: Ref<Control>,
    editor: Rc<RefCell<Option<WeakRef<PresentationEditor>>>>,
    changes: RefCell<Vec<Subscription>>,
}

impl Pane for CommentsPane {
    fn control(&self) -> Ref<Control> {
        self.control.clone()
    }

    fn set_editor(&self, editor: Option<&PresentationEditor>) {
        *self.editor.borrow_mut() = editor.map(|editor| editor.to_ref().downgrade());
        let session = editor.and_then(|editor| editor.session());
        let mut changes = Vec::new();
        if let (Some(session), Some(editor)) = (&session, editor) {
            let form = self.form.clone();
            changes.push(session.changed(move |_| form.update()));
            let form = self.form.clone();
            changes.push(editor.comment_changed(move || form.update()));
        }
        *self.changes.borrow_mut() = changes;
        self.form.set_session(session.as_ref());
    }
}

fn note_of(editor: &Editor, comment: &Comment) -> Note {
    let authors = editor.document().comment_authors();
    let author = authors.iter().find(|author| author.id == comment.author);
    Note {
        id: comment.id.to_string(),
        author: author.map_or_else(|| "Author".to_owned(), |author| author.name.to_string()),
        initials: author.map(|author| author.initials.to_string()).unwrap_or_default(),
        // To the minute: 2026-05-01T10:24:31.120 as 2026-05-01 10:24.
        created: comment.created.chars().take(16).map(|letter| if letter == 'T' { ' ' } else { letter }).collect(),
        text: comment.text.text(),
    }
}

/// A color for each author.
fn color_of(author: &str) -> Color {
    const COLORS: [(u8, u8, u8); 6] = [
        (0x2B, 0x7C, 0xD3),
        (0xC2, 0x4F, 0x2B),
        (0x2E, 0x8B, 0x57),
        (0x84, 0x4D, 0xB5),
        (0xB8, 0x86, 0x0B),
        (0x1B, 0x8A, 0x8F),
    ];
    let sum = author.bytes().fold(0_usize, |sum, byte| sum.wrapping_mul(31).wrapping_add(byte.into()));
    let (red, green, blue) = COLORS[sum % COLORS.len()];
    Color::from_rgb(red, green, blue)
}

impl CommentsPane {
    pub fn create() -> Rc<dyn Pane> {
        let form = Form::new();
        let editor: Rc<RefCell<Option<WeakRef<PresentationEditor>>>> = Rc::default();
        let tools = StackPanel::new();
        tools.set_orientation(Orientation::Horizontal);
        tools.set_spacing(6.0);
        let commands = [
            ("New", EditorCommand::NewComment),
            ("▲", EditorCommand::PreviousComment),
            ("▼", EditorCommand::NextComment),
        ];
        for (text, command) in commands {
            let owner = Rc::clone(&editor);
            let button = button(text, move || {
                if let Some(editor) = owner.borrow().as_ref().and_then(WeakRef::upgrade) {
                    editor.execute(command);
                }
            });
            ferroui_controls::ToolTip::set_tip(&button, Some(Rc::new(command.label().to_owned())));
            tools.children().add(button);
        }
        let list = StackPanel::new();
        list.set_spacing(8.0);
        let empty = label("There are no comments on this slide.");
        form.add(empty.clone());
        form.add(list.clone());
        type Shown = (Vec<CommentThread>, Option<String>, Option<String>);
        let shown: RefCell<Option<Shown>> = RefCell::default();
        let (own, owner) = (form.clone(), Rc::clone(&editor));
        form.on_update(move |editor| {
            let thread = |comment: &Comment| CommentThread {
                note: note_of(editor, comment),
                replies: comment.replies.iter().map(|reply| note_of(editor, reply)).collect(),
                is_resolved: comment.status != CommentStatus::Active,
            };
            let comments = if editor.slide().is_some() { editor.comments() } else { Vec::new() };
            let threads: Vec<CommentThread> = comments.iter().map(thread).collect();
            let pane_owner = owner.borrow().as_ref().and_then(WeakRef::upgrade);
            let (current, written) =
                pane_owner.map(|owner| (owner.current_comment(), owner.written_comment())).unwrap_or_default();
            let new = (threads, current, written);
            // A comment that is written stays as it is until it is done.
            if shown.borrow().as_ref() == Some(&new) {
                return;
            }
            let (threads, current, written) = &new;
            empty.set_is_visible(threads.is_empty() && written.is_none());
            list.children().clear();
            if written.as_deref() == Some("") {
                list.children().add(new_card(&own, &owner));
            }
            for thread in threads {
                let is_current = current.as_deref() == Some(&*thread.note.id);
                list.children().add(make_card(&own, &owner, thread, is_current, written.as_deref()));
            }
            *shown.borrow_mut() = Some(new);
        });
        let (top, content) = (tools.upcast(), form.panel().clone().upcast());
        let control = super::frame("Comments", &editor, Some(top), content).upcast();
        Rc::new(Self { form, control, editor, changes: RefCell::default() })
    }
}

type Owner = Rc<RefCell<Option<WeakRef<PresentationEditor>>>>;

fn with_owner(owner: &Owner, run: impl FnOnce(&PresentationEditor)) {
    let editor = owner.borrow().as_ref().and_then(WeakRef::upgrade);
    if let Some(editor) = editor {
        run(&editor);
    }
}

/// A box to write in with buttons to take the text and to leave it. Both are after the event, as
/// they replace the cards.
fn writing(text: &str, hint: &str, owner: &Owner, take: impl Fn(&PresentationEditor, &str) + 'static) -> Ref<Control> {
    let panel = StackPanel::new();
    panel.set_spacing(4.0);
    let input = TextBox::new();
    input.set_text(Some(text));
    input.set_placeholder_text(Some(hint));
    input.set_accepts_return(true);
    input.set_text_wrapping(TextWrapping::Wrap);
    input.set_min_lines(2);
    panel.children().add(input.clone());
    let buttons = StackPanel::new();
    buttons.set_orientation(Orientation::Horizontal);
    buttons.set_spacing(6.0);
    let (own, weak) = (Rc::clone(owner), input.downgrade());
    buttons.children().add(button("Post", move || {
        let text = weak.upgrade().and_then(|input| input.text()).unwrap_or_default();
        with_owner(&own, |editor| {
            editor.set_written_comment(None);
            if !text.trim().is_empty() {
                take(editor, text.trim());
            }
        });
    }));
    let own = Rc::clone(owner);
    buttons.children().add(button("Cancel", move || with_owner(&own, |editor| editor.set_written_comment(None))));
    panel.children().add(buttons);
    let weak = input.downgrade();
    input
        .attached_to_visual_tree(move |_| {
            if let Some(input) = weak.upgrade() {
                input.focus();
            }
        })
        .detach();
    panel.upcast()
}

fn card(child: Ref<Control>, is_current: bool) -> Ref<Border> {
    let card = Border::new();
    card.set_padding(Thickness::uniform(8.0));
    card.set_corner_radius(CornerRadius::uniform(4.0));
    card.set_border_thickness(Thickness::uniform(if is_current { 2.0 } else { 1.0 }));
    card.set_border_brush(Some(solid(match is_current {
        true => Color::from_rgb(0x2B, 0x7C, 0xD3),
        false => Color::from_argb(0x60, 0x80, 0x80, 0x80),
    })));
    card.set_child(Some(child));
    card
}

fn new_card(form: &Form, owner: &Owner) -> Ref<Border> {
    let form = form.clone();
    let child = writing("", "Start a conversation", owner, move |editor, text| {
        let Some(session) = form.session() else { return };
        let (author, initials) = session.author();
        session.edit(|editor| editor.add_comment(&author, &initials, text));
        let last = session.read(|editor| editor.comments().last().map(|comment| comment.id.to_string()));
        editor.set_current_comment(last.as_deref());
    });
    card(child, true)
}

/// The author, the time and the text.
fn make_note(form: &Form, owner: &Owner, note: &Note, written: Option<&str>) -> Ref<Control> {
    let panel = StackPanel::new();
    panel.set_spacing(4.0);
    let heading = DockPanel::new();
    let badge = Border::new();
    badge.set_background(Some(solid(color_of(&note.author))));
    badge.set_corner_radius(CornerRadius::uniform(11.0));
    badge.set_padding(Thickness::new(6.0, 3.0, 6.0, 3.0));
    badge.set_margin(Thickness::new(0.0, 0.0, 6.0, 0.0));
    let initials = label(&note.initials);
    initials.set_foreground(Some(solid(Color::from_rgb(255, 255, 255))));
    initials.set_font_size(10.0);
    badge.set_child(Some(initials.upcast::<Control>()));
    DockPanel::set_dock(&badge, Dock::Left);
    heading.children().add(badge);
    let time = label(&note.created);
    time.set_opacity(0.65);
    time.set_font_size(11.0);
    DockPanel::set_dock(&time, Dock::Right);
    heading.children().add(time);
    let author = label(&note.author);
    author.set_font_weight(FontWeight::SemiBold);
    heading.children().add(author);
    panel.children().add(heading);
    if written == Some(&*format!("edit:{}", note.id)) {
        let (form, id) = (form.clone(), note.id.clone());
        panel.children().add(writing(&note.text, "", owner, move |_, text| {
            if let Some(session) = form.session() {
                session.edit(|editor| editor.edit_comment(&id, text));
            }
        }));
    } else {
        panel.children().add(label(&note.text));
    }
    panel.upcast()
}

fn make_card(
    form: &Form,
    owner: &Owner,
    thread: &CommentThread,
    is_current: bool,
    written: Option<&str>,
) -> Ref<Border> {
    let panel = StackPanel::new();
    panel.set_spacing(6.0);
    panel.children().add(make_note(form, owner, &thread.note, written));
    for reply in &thread.replies {
        let note = make_note(form, owner, reply, written);
        note.set_margin(Thickness::new(16.0, 2.0, 0.0, 0.0));
        panel.children().add(note);
    }
    let id = thread.note.id.clone();
    let tools = StackPanel::new();
    tools.set_orientation(Orientation::Horizontal);
    let add = |text: &str, run: Box<dyn Fn()>| {
        let button = flat_button(text, text);
        button.click(move |_, _| run());
        tools.children().add(button);
    };
    if !thread.is_resolved {
        let key = format!("reply:{id}");
        if written == Some(&*key) {
            let (own, comment) = (form.clone(), id.clone());
            panel.children().add(writing("", "Reply", owner, move |_, text| {
                let Some(session) = own.session() else { return };
                let (author, initials) = session.author();
                session.edit(|editor| editor.reply_to_comment(&comment, &author, &initials, text));
            }));
        } else {
            let owner = Rc::clone(owner);
            add("Reply", Box::new(move || with_owner(&owner, |editor| editor.set_written_comment(Some(&key)))));
        }
        let (owner, key) = (Rc::clone(owner), format!("edit:{id}"));
        add("Edit", Box::new(move || with_owner(&owner, |editor| editor.set_written_comment(Some(&key)))));
    }
    let (own, comment, is_resolved) = (form.clone(), id.clone(), thread.is_resolved);
    let text = if is_resolved { "Reopen" } else { "Resolve" };
    add(
        text,
        Box::new(move || {
            if let Some(session) = own.session() {
                session.edit(|editor| editor.resolve_comment(&comment, !is_resolved));
            }
        }),
    );
    let (own, comment) = (form.clone(), id.clone());
    add(
        "Delete",
        Box::new(move || {
            if let Some(session) = own.session() {
                session.edit(|editor| editor.delete_comment(&comment));
            }
        }),
    );
    panel.children().add(tools);
    let card = card(panel.upcast(), is_current);
    card.set_opacity(if thread.is_resolved { 0.6 } else { 1.0 });
    let owner = Rc::clone(owner);
    card.tapped(move |_, _| with_owner(&owner, |editor| editor.set_current_comment(Some(&id))));
    card
}
