//! The pane with the pictures and shapes of a page: which are there, which is over which, and
//! which are not shown.

use super::rows::Rows;
use super::{flat_button, tools, Pane};
use crate::dialogs::form::{row, text, View};
use crate::session::{SessionChange, WordSession};
use crate::WordCommand;
use ferroui_base::input::{InputElement, Key, KeyEventArgs};
use ferroui_base::layout::VerticalAlignment;
use ferroui_base::media::TextTrimming;
use ferroui_base::{Ref, Thickness};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{Dock, DockPanel, StackPanel, TextBlock, TextBox};
use ferroui_controls_office::OfficeIcon;
use ferroui_word_model::edit::{Action, MemberPath};
use ferroui_word_model::{Object, Position, Str};
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// A picture or a shape as the pane shows it.
#[derive(Clone, PartialEq)]
struct Item {
    at: Position,
    /// For what is in a group: the way to it. It is listed under the group.
    member: Option<MemberPath>,
    name: Str,
    hidden: bool,
    /// Only what floats can be hidden and has an order.
    floats: bool,
}

struct Objects {
    pane: Weak<Pane>,
    rows: Rows,
    name: Ref<TextBox>,
    name_line: View,
    empty: View,
    shown: RefCell<Rc<[Item]>>,
}

pub(super) fn fill(pane: &Rc<Pane>) {
    let order = tools(
        pane,
        &[
            ("\u{25B2}", WordCommand::BringForward),
            ("\u{25BC}", WordCommand::SendBackward),
        ],
    );
    let all = ["Show All", "Hide All"].map(|name| flat_button(name, name));
    let top = DockPanel::new();
    top.set_margin(Thickness::new(6.0, 0.0, 6.0, 4.0));
    DockPanel::set_dock(&order, Dock::Right);
    top.children().add(order);
    let [show, hide] = &all;
    top.children().add(row([
        show.clone().upcast::<ferroui_controls::Control>(),
        hide.clone().upcast(),
    ]));
    pane.add(Dock::Top, top.upcast());

    let name = TextBox::new();
    AutomationProperties::set_name(&name, Some("Name"));
    let name_line = StackPanel::new();
    name_line.set_margin(Thickness::new(10.0, 6.0, 10.0, 10.0));
    name_line.set_spacing(4.0);
    name_line.children().add(text("Name"));
    name_line.children().add(name.clone());
    let name_line: View = name_line.upcast();
    pane.add(Dock::Bottom, name_line.clone());

    let rows = Rows::new();
    AutomationProperties::set_name(&rows.view, Some("Pictures and shapes"));
    let empty = text("There are no pictures or shapes on this page.");
    empty.set_margin(Thickness::new(12.0, 4.0, 10.0, 4.0));
    pane.add(Dock::Top, empty.clone());
    pane.fill(rows.view.clone().upcast());

    let this = Rc::new(Objects {
        pane: Rc::downgrade(pane),
        rows,
        name,
        name_line,
        empty,
        shown: RefCell::new(Rc::new([])),
    });
    for (button, hides) in all.iter().zip([false, true]) {
        let own = Rc::downgrade(&this);
        button.click(move |_, _| {
            if let Some(this) = own.upgrade() {
                this.hide(None, hides);
            }
        });
    }
    let own = Rc::downgrade(&this);
    this.rows.on_pick(move |index| {
        if let Some(this) = own.upgrade() {
            this.select(index);
        }
    });
    let own = Rc::downgrade(&this);
    this.name.lost_focus(move |_, _| {
        if let Some(this) = own.upgrade() {
            this.rename();
        }
    });
    let own = Rc::downgrade(&this);
    this.name.add_handler(
        InputElement::key_down_event(),
        move |_, e: &KeyEventArgs| {
            if let (Key::Enter, Some(this)) = (e.key, own.upgrade()) {
                this.rename();
                e.set_handled(true);
            }
        },
    );
    pane.on_update(move |change: SessionChange| {
        if change.document || change.selection || change.pages {
            this.update();
        }
    });
}

/// The pictures and shapes of a page, with the one in front first.
fn items(session: &WordSession, page: usize) -> Vec<Item> {
    let found = session.read(|editor| {
        let document = editor.document();
        let drawings = document.drawings(editor.selection().focus.story);
        let items = drawings.into_iter().filter_map(|(at, object)| {
            let Object::Drawing(drawing) = &*object else {
                return None;
            };
            let members = drawing.members().into_iter().rev().map(|member| Item {
                at: at.clone(),
                member: Some(member.path),
                name: member.name,
                hidden: false,
                floats: false,
            });
            let members: Vec<Item> = members.collect();
            let anchor = drawing.anchor.as_deref();
            let order = anchor.map(|anchor| (!anchor.behind_text, anchor.order));
            let item = Item {
                at,
                member: None,
                name: drawing.name.clone(),
                hidden: drawing.hidden,
                floats: anchor.is_some(),
            };
            Some((order, item, members))
        });
        items.collect::<Vec<_>>()
    });
    let is_here = |(_, item, _): &(_, Item, _)| session.page_of(&item.at, page) == Some(page);
    let mut found: Vec<_> = found.into_iter().filter(is_here).collect();
    // Those in the text are behind all others.
    found.sort_by_key(|(order, ..)| std::cmp::Reverse(*order));
    let all = found.into_iter();
    all.flat_map(|(_, item, members)| std::iter::once(item).chain(members))
        .collect()
}

impl Objects {
    fn session(&self) -> Option<Rc<WordSession>> {
        Some(self.pane.upgrade()?.form.session.clone())
    }

    fn update(self: &Rc<Self>) {
        let Some(pane) = self.pane.upgrade() else {
            return;
        };
        let (session, Some(editor)) = (&pane.form.session, pane.editor()) else {
            return;
        };
        let items: Rc<[Item]> = items(session, editor.canvas().focus_page()).into();
        let selected = session.read(|editor| {
            let members = editor.selected_members();
            let member = members.and_then(|(_, members)| members.last().cloned());
            Some((editor.selected_object()?, member))
        });
        let chosen = selected.and_then(|(at, member)| {
            let is_it = |item: &Item| item.at == at && item.member == member;
            items.iter().position(is_it)
        });
        self.empty.set_is_visible(items.is_empty());
        let item = chosen.map(|index| &items[index]);
        self.name_line.set_is_visible(item.is_some());
        let name = item.map(|item| item.name.to_string()).unwrap_or_default();
        if !self.name.is_keyboard_focus_within() {
            self.name.set_text(Some(&name));
        }
        let is_same = *self.shown.borrow() == items;
        if is_same {
            self.rows.choose(chosen, true);
            return;
        }
        *self.shown.borrow_mut() = items.clone();
        let own = Rc::downgrade(self);
        self.rows.fill(items.len(), chosen, move |index| {
            own.upgrade()?.row_of(items.get(index)?)
        });
    }

    fn row_of(self: &Rc<Self>, item: &Item) -> Option<View> {
        let line = DockPanel::new();
        if let Some(member) = &item.member {
            line.set_margin(Thickness::new(16.0 * member.len() as f64, 0.0, 0.0, 0.0));
        }
        let tip = if item.hidden { "Show" } else { "Hide" };
        let eye = flat_button("", tip);
        let icon = OfficeIcon::of(if item.hidden {
            "HideShape"
        } else {
            "ShowShape"
        });
        eye.set_content(Some(Rc::new(icon)));
        eye.set_padding(Thickness::new(3.0, 1.0, 3.0, 1.0));
        eye.set_is_enabled(item.floats);
        AutomationProperties::set_name(&eye, Some(&format!("{tip} {}", item.name)));
        let (own, at, hides) = (Rc::downgrade(self), item.at.clone(), !item.hidden);
        eye.click(move |_, _| {
            if let Some(this) = own.upgrade() {
                this.hide(Some(&at), hides);
            }
        });
        // What is in a group is seen when the group is.
        eye.set_opacity(if item.member.is_some() { 0.0 } else { 1.0 });
        DockPanel::set_dock(&eye, Dock::Right);
        line.children().add(eye);
        let name = TextBlock::new();
        name.set_text(Some(&*item.name));
        name.set_text_trimming(<dyn TextTrimming>::character_ellipsis());
        name.set_vertical_alignment(VerticalAlignment::Center);
        line.children().add(name);
        Some(line.upcast())
    }

    fn select(&self, index: usize) {
        let item = self.shown.borrow().get(index).cloned();
        let (Some(session), Some(item)) = (self.session(), item) else {
            return;
        };
        session.edit(|editor| match item.member {
            Some(member) => editor.select_members(&item.at, &[member]),
            None => editor.select_objects(std::slice::from_ref(&item.at)),
        });
    }

    /// Hides an object or shows it again, or all that are in the list.
    fn hide(&self, one: Option<&Position>, hides: bool) {
        let Some(session) = self.session() else {
            return;
        };
        let items = self.shown.borrow().clone();
        let items = items.iter().filter(|item| {
            item.floats && item.hidden != hides && one.is_none_or(|one| *one == item.at)
        });
        let places: Vec<Position> = items.map(|item| item.at.clone()).collect();
        if places.is_empty() {
            return;
        }
        session.edit(|editor| {
            editor.change(Action::Object, |editor| {
                for at in &places {
                    editor.change_drawing(at, |drawing| {
                        drawing.set_hidden(hides);
                    });
                }
            });
        });
    }

    fn rename(&self) {
        let new = self.name.text().unwrap_or_default();
        let new = new.trim();
        let Some(session) = self.session().filter(|_| !new.is_empty()) else {
            return;
        };
        session.edit(|editor| {
            let Some(at) = editor.selected_object() else {
                return;
            };
            let drawing = editor.selected_drawing();
            if drawing.is_some_and(|drawing| *drawing.name != *new) {
                editor.change_chosen(&at, |drawing| {
                    drawing.rename(new);
                });
            }
        });
    }
}
