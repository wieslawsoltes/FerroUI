//! The menus of forms of Visual Basic 6: the bar below the title, and those that `PopupMenu` opens.

use super::look::PIXELS;
use super::FormHost;
use ferroui_base::input::{Key, KeyGesture, KeyModifiers};
use ferroui_base::media::FontWeight;
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::{AnyValue, IntoRef, Rect, Ref};
use ferroui_controls::{ContextMenu, Control, ItemCollection, Menu, MenuItem, MenuItemToggleType, PlacementMode, Separator};
use ferroui_visualbasic_forms::{FormItem, MenuRequest};
use rustc_hash::FxHashMap;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// The height of the bar, in pixels.
pub(super) const HEIGHT: f64 = 26.0;

/// What an entry does when the user chooses it, or opens the menu that it stands for.
pub(crate) type Run = Rc<dyn Fn(&FormItem)>;

/// The menus of a form that are on the screen.
#[derive(Default)]
pub(super) struct Menus {
    bar: RefCell<Option<Ref<Menu>>>,
    run: RefCell<Option<Run>>,
    entries: RefCell<FxHashMap<usize, Ref<MenuItem>>>,
}

fn is_menu(item: &FormItem) -> bool {
    item.role() == "Menu"
}

fn is_line(item: &FormItem) -> bool {
    item.text("Caption") == "-"
}

/// A caption with the sign for its key that menus here have.
fn header_of(caption: &str) -> String {
    let mut header = String::with_capacity(caption.len() + 1);
    let mut signs = caption.chars().peekable();
    while let Some(sign) = signs.next() {
        match sign {
            '&' if signs.next_if_eq(&'&').is_some() => header.push('&'),
            '&' => header.push('_'),
            '_' => header.push_str("__"),
            other => header.push(other),
        }
    }
    header
}

/// The keys of an entry, as `.frm` files have them: `^A`, `+{F5}`, `{DEL}`.
pub(super) fn keys_of(shortcut: &str) -> Option<(Key, KeyModifiers)> {
    let mut keys = KeyModifiers::NONE;
    let mut rest = shortcut.trim();
    loop {
        let (modifier, next) = match rest.as_bytes().first()? {
            b'^' => (KeyModifiers::CONTROL, &rest[1..]),
            b'+' => (KeyModifiers::SHIFT, &rest[1..]),
            b'%' => (KeyModifiers::ALT, &rest[1..]),
            _ => break,
        };
        keys |= modifier;
        rest = next;
    }
    let name = rest.trim_matches(['{', '}']).to_ascii_uppercase();
    let key = match name.as_str() {
        "DEL" | "DELETE" => Key::Delete,
        "INSERT" | "INS" => Key::Insert,
        "BKSP" | "BACKSPACE" | "BS" => Key::Back,
        _ => {
            let function = name.strip_prefix('F').and_then(|own| own.parse::<i32>().ok()).map(|own| 111 + own);
            let letter = || name.bytes().next().filter(|own| name.len() == 1 && own.is_ascii_alphanumeric()).map(i32::from);
            super::input::key_of(function.or_else(letter)?)?
        }
    };
    Some((key, keys))
}

/// Gives an entry the values of its item.
fn refresh(entry: &MenuItem, item: &FormItem) {
    entry.set_header(Some(Rc::new(header_of(&item.text("Caption")))));
    let is_checked = item.flag("Checked");
    entry.set_toggle_type(if is_checked { MenuItemToggleType::CheckBox } else { MenuItemToggleType::None });
    entry.set_is_checked(is_checked);
    entry.set_is_enabled(item.flag("Enabled"));
    entry.set_is_visible(item.flag("Visible"));
}

impl Menus {
    /// The bar of a form, if it has one.
    pub fn bar(&self, form: &FormItem, run: Run) -> Option<Ref<Menu>> {
        if !form.children().iter().any(is_menu) {
            return None;
        }
        let bar = Menu::new();
        bar.set_height(HEIGHT);
        *self.bar.borrow_mut() = Some(bar.clone());
        *self.run.borrow_mut() = Some(run);
        self.fill_bar(form);
        Some(bar)
    }

    fn fill_bar(&self, form: &FormItem) {
        let Some(bar) = self.bar.borrow().clone() else { return };
        let Some(run) = self.run.borrow().clone() else { return };
        self.entries.take();
        bar.items().clear();
        let mut entries = self.entries.borrow_mut();
        fill(&bar.items(), form, &run, None, &mut |item, entry| {
            entries.insert(item.address(), entry);
        });
        drop(entries);
        self.show_bar(form);
    }

    /// The bar is there as long as one of its menus is.
    fn show_bar(&self, form: &FormItem) {
        if let Some(bar) = &*self.bar.borrow() {
            bar.set_is_visible(form.has_menu_bar());
        }
    }

    /// The pixels that the bar takes from the window.
    pub fn height(&self, form: &FormItem) -> f64 {
        if form.is_classic() && form.has_menu_bar() {
            HEIGHT
        } else {
            0.0
        }
    }

    /// A property of an entry changed, or entries came or went.
    pub fn changed(&self, form: &FormItem, item: &FormItem, is_list: bool) {
        let entry = self.entries.borrow().get(&item.address()).cloned();
        match entry.filter(|_| !is_list && !is_line(item)) {
            Some(entry) => {
                refresh(&entry, item);
                self.show_bar(form);
            }
            None => self.fill_bar(form),
        }
    }

    /// Opens the menu of the bar with a letter.
    pub fn open(&self, form: &FormItem, letter: char) -> bool {
        let is_it = |own: &&FormItem| {
            let key = own.text("Accelerator").chars().next();
            is_menu(own) && own.flag("Visible") && own.flag("Enabled") && key.is_some_and(|own| own.eq_ignore_ascii_case(&letter))
        };
        let found = form.children().iter().find(is_it).map(FormItem::address);
        let Some(entry) = found.and_then(|own| self.entries.borrow().get(&own).cloned()) else { return false };
        entry.focus();
        entry.open();
        true
    }
}

/// Puts the entries of a menu into a list.
fn fill(
    items: &ItemCollection,
    parent: &FormItem,
    run: &Run,
    usual: Option<&FormItem>,
    made: &mut dyn FnMut(&FormItem, Ref<MenuItem>),
) {
    for item in parent.children().iter().filter(|own| is_menu(own)) {
        if is_line(item) {
            let line = Separator::new();
            line.set_is_visible(item.flag("Visible"));
            items.add(Some(Rc::new(line) as Rc<dyn AnyValue>));
            continue;
        }
        let entry = MenuItem::new();
        refresh(&entry, item);
        if let Some((key, keys)) = keys_of(&item.text("Shortcut")) {
            entry.set_input_gesture(Some(KeyGesture::new(key, keys)));
        }
        if usual == Some(item) {
            entry.set_font_weight(FontWeight::Bold);
        }
        let (own, clicked) = (run.clone(), item.clone());
        let has_entries = item.children().iter().any(is_menu);
        if has_entries {
            // The procedure can change the entries before they are seen.
            entry.submenu_opened(move |sender, e| {
                let is_own = e.source().is_some_and(|source| std::ptr::addr_eq(&*source, sender));
                if is_own {
                    own(&clicked);
                }
            });
        } else {
            entry.click(move |_, e| {
                own(&clicked);
                e.set_handled(true);
            });
        }
        fill(&entry.items(), item, run, usual, made);
        made(item, entry.clone());
        items.add(Some(Rc::new(entry) as Rc<dyn AnyValue>));
    }
}

/// Opens a menu over a form, and tells which entry the user chose when it is closed.
pub(super) fn pop_up(
    host: &Rc<FormHost>,
    root: &Ref<Control>,
    request: &MenuRequest,
    done: impl FnOnce(Option<FormItem>) + 'static,
) {
    let menu = ContextMenu::new();
    let chosen: Rc<RefCell<Option<FormItem>>> = Rc::default();
    let (own, form) = (chosen.clone(), Rc::downgrade(host));
    let run: Run = Rc::new(move |item| {
        if item.children().iter().any(is_menu) {
            // One that opens others has its event at once.
            if let Some(host) = Weak::upgrade(&form) {
                host.click(item);
            }
        } else {
            *own.borrow_mut() = Some(item.clone());
        }
    });
    fill(&menu.items(), &request.menu, &run, request.usual.as_ref(), &mut |_, _| {});
    if menu.items().count() == 0 {
        return done(None);
    }
    match request.at {
        Some([x, y]) => {
            menu.set_placement(PlacementMode::BottomEdgeAlignedLeft);
            menu.set_placement_rect(Some(Rect::new((x * PIXELS).round(), (y * PIXELS).round(), 1.0, 1.0)));
        }
        None => menu.set_placement(PlacementMode::Pointer),
    }
    let done = Cell::new(Some(done));
    let weak = root.downgrade();
    menu.closed(move |_, _| {
        let Some(done) = done.take() else { return };
        let (chosen, root) = (chosen.clone(), weak.clone());
        // The entry can tell that it was clicked after that.
        let tell = move || {
            if let Some(root) = root.upgrade() {
                root.set_context_menu(None::<Ref<ContextMenu>>);
            }
            done(chosen.borrow_mut().take());
        };
        Dispatcher::ui_thread().post_local(tell, DispatcherPriority::INPUT);
    });
    root.set_context_menu(Some(menu.clone()));
    menu.open_at(Some(root));
}

/// The bar and the form below it.
pub(super) fn with_bar(bar: Ref<Menu>, root: &Ref<super::FormControl>) -> Ref<Control> {
    use ferroui_controls::{Dock, DockPanel};
    let parts = DockPanel::new();
    DockPanel::set_dock(&bar, Dock::Top);
    parts.children().add(bar);
    parts.children().add(root.clone());
    parts.into_ref()
}
