//! The pane with the comments and the answers to them.

use super::replace::scrolling;
use super::solid;
use super::{author_color, flat_button, tools, Pane};
use crate::canvas::brush;
use crate::dialogs::form::{boxed, later, row, text, View};
use crate::session::SessionChange;
use crate::WordCommand;
use ferroui_base::input::{InputElement, Key, KeyEventArgs, KeyModifiers};
use ferroui_base::interactivity::RoutingStrategies;
use ferroui_base::layout::{HorizontalAlignment, VerticalAlignment};
use ferroui_base::media::{Brushes, FontWeight, TextTrimming, TextWrapping};
use ferroui_base::{CornerRadius, Ref, Thickness};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{Border, Button, Control, Dock, DockPanel, StackPanel, TextBlock, TextBox};
use ferroui_word_model::edit::{Editor, Selection};
use ferroui_word_model::{Author, DateNames, DateTime};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// A comment as the pane shows it.
#[derive(Clone, PartialEq)]
struct Note {
    id: u32,
    author: Author,
    initials: String,
    text: String,
}

#[derive(Clone, PartialEq)]
struct CommentThread {
    note: Note,
    /// The text it is about.
    about: String,
    is_done: bool,
    replies: Vec<Note>,
}

/// What is written in the pane and is not in the document yet.
#[derive(Clone, Copy, PartialEq)]
enum Draft {
    New,
    Edit(u32),
}

/// What the cards were made from.
type Shown = (Vec<CommentThread>, Option<u32>, Option<Draft>, bool);

struct Comments {
    pane: Weak<Pane>,
    list: Ref<StackPanel>,
    empty: View,
    draft: Cell<Option<Draft>>,
    /// The thread whose place is selected.
    here: Cell<Option<u32>>,
    shown: RefCell<Option<Shown>>,
}

pub(super) fn fill(pane: &Rc<Pane>) {
    let tools = tools(
        pane,
        &[
            ("New", WordCommand::NewComment),
            ("\u{25B2}", WordCommand::PreviousComment),
            ("\u{25BC}", WordCommand::NextComment),
        ],
    );
    tools.set_margin(Thickness::new(6.0, 0.0, 6.0, 4.0));
    pane.add(Dock::Top, tools);
    let list = StackPanel::new();
    list.set_spacing(8.0);
    let empty = text("There are no comments in this document.");
    let content = StackPanel::new();
    content.children().add(empty.clone());
    content.children().add(list.clone());
    pane.fill(scrolling(content.upcast()));
    let this = Rc::new(Comments {
        pane: Rc::downgrade(pane),
        list,
        empty,
        draft: Cell::new(None),
        here: Cell::new(None),
        shown: RefCell::default(),
    });
    let own = this.clone();
    pane.on_command(move |command| {
        if command == WordCommand::NewComment {
            own.write(Some(Draft::New));
        }
    });
    pane.on_update(move |change: SessionChange| {
        if change.document || change.selection {
            this.update();
        }
    });
}

/// The comments of a document in the order of their places.
fn threads(editor: &Editor) -> Vec<CommentThread> {
    let document = editor.document();
    let note = |comment: &ferroui_word_model::Comment| Note {
        id: comment.id,
        author: comment.author.clone(),
        initials: comment.initials.as_deref().unwrap_or_default().to_owned(),
        text: editor.comment_text(comment.id).unwrap_or_default(),
    };
    let mut threads = Vec::new();
    if document.comments.is_empty() {
        return threads;
    }
    for story in document.shown_stories() {
        for (id, range) in document.commented(story) {
            let comment = document.comment(id);
            let Some(comment) = comment.filter(|comment| comment.parent.is_none()) else {
                continue;
            };
            let replies = document.comments.iter();
            let replies = replies.filter(|reply| reply.parent == Some(id));
            let about = document.text_of(&range);
            let about: String = about.split_whitespace().collect::<Vec<_>>().join(" ");
            threads.push(CommentThread {
                note: note(comment),
                about: about.chars().take(120).collect(),
                is_done: comment.done,
                replies: replies.map(note).collect(),
            });
        }
    }
    threads
}

impl Comments {
    fn write(self: &Rc<Self>, draft: Option<Draft>) {
        self.draft.set(draft);
        self.update();
    }

    fn update(self: &Rc<Self>) {
        let Some(pane) = self.pane.upgrade() else {
            return;
        };
        let (threads, here, can_edit) = pane
            .form
            .session
            .read(|editor| (threads(editor), editor.comment_here(), editor.can_comment()));
        let new = (threads, here, self.draft.get(), can_edit);
        // What is written somewhere stays as it is until something else is shown.
        if self.shown.borrow().as_ref() == Some(&new) {
            return;
        }
        let moved = self.here.replace(here) != here;
        let (threads, _, draft, can_edit) = &new;
        self.empty
            .set_is_visible(threads.is_empty() && *draft != Some(Draft::New));
        self.list.children().clear();
        if *draft == Some(Draft::New) {
            self.list.children().add(self.new_card());
        }
        for thread in threads {
            let is_here = here == Some(thread.note.id);
            let card = self.card(thread, is_here, *can_edit);
            self.list.children().add(card.clone());
            if is_here && moved && *draft != Some(Draft::New) {
                later(move || card.bring_into_view());
            }
        }
        *self.shown.borrow_mut() = Some(new);
    }

    /// Changes the document, and shows what came of it at once.
    fn edit<T>(self: &Rc<Self>, edit: impl FnOnce(&mut Editor) -> T) -> Option<T> {
        let pane = self.pane.upgrade()?;
        let result = pane.form.session.edit(edit);
        self.update();
        Some(result)
    }

    fn button(
        self: &Rc<Self>,
        sign: &str,
        name: &str,
        action: impl Fn(&Rc<Self>) + 'static,
    ) -> Ref<Button> {
        let button = flat_button(sign, name);
        let weak = Rc::downgrade(self);
        button.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                action(&this);
            }
        });
        button
    }

    /// A field with the buttons to take what is written and to leave it.
    fn field(
        self: &Rc<Self>,
        start: &str,
        hint: &str,
        name: &str,
        done: impl Fn(&Rc<Self>, String) + 'static,
        is_open: bool,
    ) -> View {
        let field = TextBox::new();
        field.set_text(Some(start));
        field.set_placeholder_text(Some(hint));
        field.set_accepts_return(true);
        field.set_text_wrapping(TextWrapping::Wrap);
        AutomationProperties::set_name(&field, Some(hint));
        let done = Rc::new(done);
        let (own, written) = (done.clone(), field.downgrade());
        let take = move |this: &Rc<Self>| {
            let text = written.upgrade().and_then(|field| field.text());
            let text = text.unwrap_or_default();
            if !text.trim().is_empty() {
                own(this, text.trim_end().to_owned());
            }
        };
        let take = Rc::new(take);
        let (weak, own) = (Rc::downgrade(self), take.clone());
        field.add_handler_with(
            InputElement::key_down_event(),
            move |_, e: &KeyEventArgs| {
                let Some(this) = weak.upgrade() else { return };
                let keys = KeyModifiers::CONTROL | KeyModifiers::META;
                if e.key == Key::Enter && e.key_modifiers.intersects(keys) {
                    own(&this);
                    e.set_handled(true);
                } else if e.key == Key::Escape && this.draft.get().is_some() {
                    this.write(None);
                    e.set_handled(true);
                }
            },
            RoutingStrategies::TUNNEL,
            false,
        );
        let accept = Button::new();
        accept.set_content(Some(boxed(name)));
        accept.set_padding(Thickness::new(10.0, 3.0, 10.0, 3.0));
        let weak = Rc::downgrade(self);
        accept.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                take(&this);
            }
        });
        let mut buttons: Vec<View> = vec![accept.clone().upcast()];
        if is_open {
            let cancel = self.button("Cancel", "Cancel", |this| this.write(None));
            buttons.push(cancel.upcast());
            let field = field.clone();
            later(move || {
                field.focus();
                field.select_all();
            });
        } else {
            // The button is there once something is written.
            accept.set_is_visible(false);
            let accept = accept.downgrade();
            field.text_changed(move |field, _| {
                let text = field
                    .downcast_ref::<TextBox>()
                    .and_then(|field| field.text());
                if let Some(accept) = accept.upgrade() {
                    accept.set_is_visible(text.is_some_and(|text| !text.trim().is_empty()));
                }
            });
        }
        let all = StackPanel::new();
        all.set_spacing(6.0);
        all.children().add(field);
        all.children().add(row(buttons));
        all.upcast()
    }

    /// The card for a comment that is not in the document yet.
    fn new_card(self: &Rc<Self>) -> View {
        let field = self.field(
            "",
            "Start a comment",
            "Comment",
            |this, text| {
                this.draft.set(None);
                this.edit(|editor| editor.add_comment(&text));
                let editor = this.pane.upgrade().and_then(|pane| pane.editor());
                if let Some(editor) = editor {
                    editor.canvas().focus();
                }
            },
            true,
        );
        card_around(field, true)
    }

    fn card(self: &Rc<Self>, thread: &CommentThread, is_here: bool, can_edit: bool) -> View {
        let all = StackPanel::new();
        all.set_spacing(8.0);
        if !thread.about.is_empty() {
            let about = TextBlock::new();
            about.set_text(Some(&format!("\u{201C}{}\u{201D}", thread.about)));
            about.set_opacity(0.7);
            about.set_font_size(12.0);
            about.set_text_trimming(<dyn TextTrimming>::character_ellipsis());
            all.children().add(about);
        }
        all.children().add(self.note(&thread.note, can_edit));
        for reply in &thread.replies {
            let note = self.note(reply, can_edit);
            note.set_margin(Thickness::new(14.0, 0.0, 0.0, 0.0));
            all.children().add(note);
        }
        let id = thread.note.id;
        if thread.is_done {
            let done = TextBlock::new();
            done.set_text(Some("Resolved"));
            done.set_opacity(0.7);
            all.children().add(done);
        } else if is_here && can_edit {
            let reply = self.field(
                "",
                "Reply",
                "Reply",
                move |this, text| {
                    this.edit(|editor| editor.reply(id, &text));
                },
                false,
            );
            all.children().add(reply);
        }
        if is_here && can_edit {
            let name = if thread.is_done { "Reopen" } else { "Resolve" };
            let is_done = thread.is_done;
            let done = self.button(name, name, move |this| {
                this.edit(|editor| editor.set_comment_done(id, !is_done));
            });
            let delete = self.button(
                "Delete",
                "Delete the comment and its answers",
                move |this| {
                    this.edit(|editor| editor.delete_comment(id));
                },
            );
            all.children().add(row([done.upcast(), delete.upcast()]));
        }
        let card = card_around(all.upcast(), is_here);
        if thread.is_done {
            card.set_opacity(0.7);
        }
        let weak = Rc::downgrade(self);
        card.add_handler(InputElement::tapped_event(), move |_, _| {
            let Some(this) = weak.upgrade() else { return };
            if this.here.get() != Some(id) {
                this.show_place(id);
            }
        });
        AutomationProperties::set_name(
            &card,
            Some(&format!(
                "Comment by {}: {}",
                author_name(&thread.note.author),
                thread.note.text
            )),
        );
        card
    }

    /// Selects the text that a comment is about.
    fn show_place(self: &Rc<Self>, id: u32) {
        let range = self.edit(|editor| {
            let (_, range) = editor.place_of_comment(id)?;
            editor.select(Selection::new(range.start.clone(), range.end.clone()));
            Some(range)
        });
        let editor = self.pane.upgrade().and_then(|pane| pane.editor());
        if let Some((Some(range), editor)) = range.zip(editor) {
            editor.canvas().show_range(&range);
        }
    }

    /// The author, the date and the text of a comment.
    fn note(self: &Rc<Self>, note: &Note, can_edit: bool) -> View {
        let id = note.id;
        let head = DockPanel::new();
        let sign = Border::new();
        sign.set_width(26.0);
        sign.set_height(26.0);
        sign.set_corner_radius(CornerRadius::uniform(13.0));
        let color = author_color(&note.author.name);
        sign.set_background(Some(solid(color)));
        let initials = TextBlock::new();
        initials.set_text(Some(&initials_of(note)));
        initials.set_foreground(Some(Brushes::white()));
        initials.set_font_size(11.0);
        initials.set_horizontal_alignment(HorizontalAlignment::Center);
        initials.set_vertical_alignment(VerticalAlignment::Center);
        sign.set_child(Some(initials.upcast()));
        DockPanel::set_dock(&sign, Dock::Left);
        head.children().add(sign);
        if can_edit {
            let edit = self.button("Edit", "Edit the text of the comment", move |this| {
                this.write(Some(Draft::Edit(id)));
            });
            edit.set_opacity(0.8);
            DockPanel::set_dock(&edit, Dock::Right);
            head.children().add(edit);
        }
        let who = StackPanel::new();
        who.set_margin(Thickness::new(8.0, 0.0, 0.0, 0.0));
        let name = TextBlock::new();
        name.set_text(Some(author_name(&note.author)));
        name.set_font_weight(FontWeight::SemiBold);
        name.set_text_trimming(<dyn TextTrimming>::character_ellipsis());
        who.children().add(name);
        if let Some(date) = date_text(&note.author) {
            let when = TextBlock::new();
            when.set_text(Some(&date));
            when.set_font_size(11.0);
            when.set_opacity(0.7);
            who.children().add(when);
        }
        head.children().add(who);
        let all = StackPanel::new();
        all.set_spacing(4.0);
        all.children().add(head);
        if self.draft.get() == Some(Draft::Edit(id)) {
            all.children().add(self.field(
                &note.text,
                "Text of the comment",
                "Save",
                move |this, text| {
                    this.draft.set(None);
                    this.edit(|editor| editor.set_comment_text(id, &text));
                },
                true,
            ));
        } else {
            all.children().add(text(&note.text));
        }
        all.upcast()
    }
}

fn card_around(content: View, is_here: bool) -> View {
    let card = Border::new();
    card.set_padding(Thickness::new(10.0, 8.0, 10.0, 8.0));
    card.set_corner_radius(CornerRadius::uniform(4.0));
    card.set_border_thickness(Thickness::uniform(1.0));
    let (edge, ground) = if is_here {
        (0xFF2B_7CD3, 0x142B_7CD3)
    } else {
        (0x5080_8080, 0x0C80_8080)
    };
    card.set_border_brush(Some(brush(edge)));
    card.set_background(Some(brush(ground)));
    card.set_child(Some(content));
    card.upcast::<Control>()
}

fn initials_of(note: &Note) -> String {
    if !note.initials.is_empty() {
        return note.initials.chars().take(3).collect();
    }
    let words = author_name(&note.author).split_whitespace();
    let letters = words.filter_map(|word| word.chars().next());
    letters.take(2).flat_map(char::to_uppercase).collect()
}

/// The name of an author, who may have given none.
pub(super) fn author_name(author: &Author) -> &str {
    if author.name.is_empty() {
        "Author"
    } else {
        &author.name
    }
}

/// When somebody wrote something, to the minute.
pub(super) fn date_text(author: &Author) -> Option<String> {
    struct Names;
    impl DateNames for Names {}
    let date = DateTime::parse(author.date.as_deref()?)?;
    Some(date.format("d MMM yyyy HH:mm", &Names))
}
