//! What commands do with the controls of a form.

use super::surface::surface_of;
use super::{FormWindow, ORIGIN};
use crate::editor::VisualBasicEditor;
use ferroui_base::{Point, Size};
use ferroui_visualbasic_forms::{FormItem, ItemClass, Kind};
use std::rc::Rc;

/// Gives a control and those in it names that the form does not have yet.
fn give_names(item: &FormItem, others: &mut Vec<String>) {
    let is_control = !matches!(item.class().name, "Page" | "Tab");
    if is_control {
        let is_known = |name: &str| others.iter().any(|own| own.eq_ignore_ascii_case(name));
        if is_known(&item.name()) {
            let class = item.class().name;
            let free = (1..).map(|number| format!("{class}{number}")).find(|name| !is_known(name)).unwrap_or_default();
            item.set_name(&free);
        }
        others.push(item.name().to_string());
    }
    for child in &item.children().clone() {
        give_names(child, others);
    }
}

/// Puts a control into a surface, with a name of its own and behind the others for the tabulator.
fn put_into(within: &FormItem, item: &FormItem) {
    let form = within.form();
    let mut names: Vec<String> = form.controls().iter().map(|own| own.name().to_string()).collect();
    give_names(item, &mut names);
    within.add(item);
    let mut order = within.tab_order();
    order.retain(|own| own != item);
    order.push(item.clone());
    within.set_tab_order(&order);
}

/// Takes controls out of a form, and closes the gaps in the order of the tabulator.
fn take_out(items: &[FormItem]) -> Option<FormItem> {
    let mut last = None;
    for item in items {
        let Some(parent) = item.parent() else { continue };
        parent.remove(item);
        parent.set_tab_order(&parent.tab_order());
        last = Some(parent);
    }
    last
}

impl FormWindow {
    /// Adds a control at a place of the canvas. Without a size it gets the usual one.
    pub fn insert(&self, class: &'static ItemClass, within: &FormItem, at: Point, size: Option<Size>) {
        let host = self.host();
        let Some(room) = host.room_of(within) else { return };
        let item = FormItem::new(class, &self.form().free_name(class.name));
        put_into(within, &item);
        let scale = host.scale_of(&item);
        let grid = self.grid().unwrap_or(0.75);
        let snapped = |pixels: f64| (pixels / scale / grid).round() * grid;
        let scrolled = |name: &str| within.number(name);
        let left = snapped(at.x - ORIGIN.x - room.x) + scrolled("ScrollLeft");
        let top = snapped(at.y - ORIGIN.y - room.y) + scrolled("ScrollTop");
        let [_, _, width, height] = item.area();
        let side = |pixels: f64| snapped(pixels).max(grid);
        let (width, height) = size.map_or((width, height), |size| (side(size.width), side(size.height)));
        item.set_area([left.max(0.0), top.max(0.0), width, height]);
        self.select(vec![item]);
        self.commit(None);
    }

    /// Leaves copies of controls where they were before they were moved.
    pub fn leave_copies(&self, starts: &[(FormItem, [f64; 4])]) {
        for (item, area) in starts {
            let (Some(parent), copy) = (item.parent(), item.copy()) else { continue };
            // The one that stays keeps its name, and the one that goes gets a new one.
            let name = item.name();
            let mut names: Vec<String> = self.form().controls().iter().map(|own| own.name().to_string()).collect();
            give_names(item, &mut names);
            copy.set_name(&name);
            copy.set_area(*area);
            let at = item.place().unwrap_or(0);
            parent.insert(at, &copy);
            let mut order = parent.tab_order();
            order.retain(|own| own != item);
            order.push(item.clone());
            parent.set_tab_order(&order);
        }
    }

    /// Puts the selected controls into the surface at a place, where they are in another one.
    pub fn move_into(&self, point: Point) {
        let moved = self.controls();
        let host = self.host();
        // What is moved is not in the way.
        let find = |own: &FormItem| -> Option<FormItem> {
            let place = Point::new(point.x - ORIGIN.x, point.y - ORIGIN.y);
            let mut found = own.clone();
            loop {
                let inner = if found.class().name == "MultiPage" {
                    found.shown_part().into_iter().collect::<Vec<_>>()
                } else {
                    found.children().clone()
                };
                let next = inner.iter().rev().find(|child| {
                    let holds = child.class().is_container() || child.class().name == "MultiPage";
                    holds && !moved.contains(child) && host.room_of(child).is_some_and(|room| room.contains(place))
                });
                match next {
                    Some(next) => found = next.clone(),
                    None => return surface_of(&found),
                }
            }
        };
        let Some(within) = find(&self.form()) else { return };
        let Some(room) = host.room_of(&within) else { return };
        for item in &moved {
            if item.parent().as_ref() == Some(&within) || *item == within || within.is_in(item) {
                continue;
            }
            let Some(place) = host.place_of(item) else { continue };
            let old = item.parent();
            within.add(item);
            if let Some(old) = old {
                old.set_tab_order(&old.tab_order());
            }
            let mut order = within.tab_order();
            order.retain(|own| own != item);
            order.push(item.clone());
            within.set_tab_order(&order);
            let scale = host.scale_of(item);
            let [_, _, width, height] = item.area();
            let (left, top) = ((place.x - room.x) / scale, (place.y - room.y) / scale);
            let (left, top) = (left + within.number("ScrollLeft"), top + within.number("ScrollTop"));
            let fine = |value: f64| (value * 100.0).round() / 100.0;
            item.set_area([fine(left), fine(top), width, height]);
        }
    }

    /// Moves the selected controls by a step of the grid, or a little, or changes their size.
    pub fn shift(&self, (x, y): (f64, f64), is_size: bool, is_little: bool) {
        let items = if self.first().class().is_form() && is_size { vec![self.form()] } else { self.controls() };
        if items.is_empty() || !self.may_edit() {
            return;
        }
        let step = if is_little { 0.75 } else { self.grid().unwrap_or(0.75) };
        for item in &items {
            let [left, top, width, height] = item.area();
            item.set_area(if is_size {
                [left, top, width + x * step, height + y * step]
            } else {
                [left + x * step, top + y * step, width, height]
            });
        }
        self.commit(Some(if is_size { "size" } else { "move" }));
    }

    /// Selects the next control in the order of the tabulator, or the one before.
    pub fn select_next(&self, is_forward: bool) {
        let first = self.first();
        let within = if first.class().is_container() { Some(first.clone()) } else { first.parent() };
        let Some(within) = within else { return };
        let order = within.tab_order();
        if order.is_empty() {
            return;
        }
        let at = order.iter().position(|own| *own == first);
        let next = match (at, is_forward) {
            (None, true) => 0,
            (None, false) => order.len() - 1,
            (Some(at), true) => (at + 1) % order.len(),
            (Some(at), false) => (at + order.len() - 1) % order.len(),
        };
        self.select(vec![order[next].clone()]);
    }

    pub fn select_all(&self) {
        let Some(within) = surface_of(&self.first()) else { return };
        let within = if self.controls().is_empty() { within } else { self.first().parent().unwrap_or(within) };
        let all = within.children().clone();
        self.select(all);
    }

    /// Takes the selected controls out of the form, or the page that is selected.
    pub fn delete(&self) {
        if self.first().class().name == "Page" {
            return self.delete_page();
        }
        let items = self.controls();
        if items.is_empty() {
            return;
        }
        let left = take_out(&items);
        self.selection.borrow_mut().clear();
        self.commit(None);
        self.select(left.into_iter().collect());
    }

    /// Copies of the selected controls, each with its place.
    pub fn copies(&self) -> Vec<FormItem> {
        let mut items = self.controls();
        items.sort_by_key(|own| own.place());
        items.iter().map(FormItem::copy).collect()
    }

    /// Adds copies of controls to the surface that is selected.
    pub fn paste(&self, clip: &[FormItem]) {
        let first = self.first();
        let within = match self.controls().is_empty() || first.class().is_container() || first.class().name == "MultiPage" {
            true => surface_of(&first),
            false => first.parent(),
        };
        let Some(within) = within else { return };
        let step = self.grid().unwrap_or(6.0);
        let taken: Vec<[f64; 4]> = within.children().iter().map(FormItem::area).collect();
        let items: Vec<FormItem> = clip.iter().map(FormItem::copy).collect();
        let areas: Vec<[f64; 4]> = items.iter().map(FormItem::area).collect();
        // They do not cover the ones that they are copies of.
        let is_free = |shift: f64| {
            !areas.iter().any(|own| {
                taken.iter().any(|other| (other[0] - own[0] - shift).abs() < 0.5 && (other[1] - own[1] - shift).abs() < 0.5)
            })
        };
        let shift = (0..50).map(|times| f64::from(times) * step).find(|shift| is_free(*shift)).unwrap_or(0.0);
        for (item, [left, top, width, height]) in items.iter().zip(areas) {
            put_into(&within, item);
            item.set_area([left + shift, top + shift, width, height]);
        }
        self.select(items);
        self.commit(None);
    }

    /// Changes a property of everything that is selected.
    pub fn set_property(&self, name: &str, text: &str) -> Result<(), String> {
        if !self.may_edit() {
            return Ok(());
        }
        let selection = self.selection();
        if name == "(Name)" {
            let item = self.first();
            return match (item.class().is_form(), self.owner.upgrade(), self.project.upgrade()) {
                (true, Some(owner), Some(project)) => owner.rename_module(&project, &self.file.name(), text),
                _ => self.rename(&item, text.trim()),
            };
        }
        let mut result = Ok(());
        for item in &selection {
            if result.is_ok() && item.class().property(name).is_some() {
                result = item.design_text(name, text);
            }
        }
        self.commit(None);
        result
    }

    /// Asks for a value that cannot be written: a font or a picture.
    pub fn choose_value(self: &Rc<Self>, name: &str) {
        let Some(owner) = self.owner.upgrade().filter(|_| self.may_edit()) else { return };
        let items = self.selection();
        let first = self.first();
        let Some(property) = first.class().property(name) else { return };
        let (own, name) = (Rc::downgrade(self), property.name);
        if property.kind == Kind::Font {
            return owner.ask_font(&first.font(), move |font| {
                for item in &items {
                    if item.class().property(name).is_some() {
                        let _ = item.design_font(font.clone());
                    }
                }
                if let Some(this) = own.upgrade() {
                    this.commit(None);
                }
            });
        }
        owner.ask_picture(move |data| {
            let data: Rc<[u8]> = data.into();
            let result = items.iter().try_for_each(|item| item.design_picture(name, Some(data.clone())));
            let Some(this) = own.upgrade() else { return };
            if let (Err(_), Some(owner)) = (result, this.owner.upgrade()) {
                owner.tell("Invalid picture.");
            }
            this.commit(None);
        });
    }

    /// Gives a control, a page or a tab another name.
    fn rename(&self, item: &FormItem, name: &str) -> Result<(), String> {
        if &*item.name() == name {
            return Ok(());
        }
        if !crate::list::is_name(name) {
            return Err(format!("'{name}' is not a legal object name."));
        }
        let others = match item.class().name {
            "Page" | "Tab" => item.parent().map(|own| own.children().clone()).unwrap_or_default(),
            _ => self.form().controls(),
        };
        if others.iter().any(|own| own != item && own.name().eq_ignore_ascii_case(name))
            || self.form().name().eq_ignore_ascii_case(name)
        {
            return Err(format!("Ambiguous name detected: {name}"));
        }
        item.set_name(name);
        self.commit(None);
        Ok(())
    }

    // ----- Pages and tabs -----

    /// The control with the pages or tabs that commands for them are for.
    pub fn pages(&self) -> Option<FormItem> {
        let first = self.first();
        let holds = |own: &FormItem| matches!(own.class().name, "MultiPage" | "TabStrip");
        if holds(&first) {
            Some(first)
        } else {
            first.parent().filter(holds)
        }
    }

    /// Adds a page or a tab, and shows it.
    pub fn add_page(&self) {
        let Some(pages) = self.pages() else { return };
        if pages.add_part(None, None).is_none() {
            return;
        }
        let last = pages.children().len() as i32 - 1;
        let _ = pages.design("Value", last.into());
        self.select(vec![pages]);
        self.commit(None);
    }

    /// Takes the page or the tab that is shown away.
    pub fn delete_page(&self) {
        let Some(pages) = self.pages() else { return };
        let Some(shown) = pages.shown_part() else { return };
        let at = shown.place().unwrap_or(0);
        pages.remove(&shown);
        let count = pages.children().len() as i32;
        let _ = pages.design("Value", (at as i32).min(count - 1).into());
        self.select(vec![pages]);
        self.commit(None);
    }
}

impl VisualBasicEditor {
    /// Runs a command for the form in front. Says whether it is one for forms.
    pub(in crate::editor) fn use_on_form(
        self: &Rc<Self>,
        window: &Rc<FormWindow>,
        command: super::super::VisualBasicCommand,
    ) -> bool {
        use super::super::VisualBasicCommand as C;
        match command {
            C::Undo | C::Redo => {
                if window.may_edit() {
                    window.step_back(command == C::Redo);
                }
            }
            C::Copy => *self.clip.borrow_mut() = window.copies(),
            C::Cut => {
                if window.may_edit() {
                    *self.clip.borrow_mut() = window.copies();
                    window.delete();
                }
            }
            C::Paste => {
                let clip = self.clip.borrow().clone();
                if window.may_edit() {
                    window.paste(&clip);
                }
            }
            C::Delete => {
                if window.may_edit() {
                    window.delete();
                }
            }
            C::SelectAll => window.select_all(),
            C::TabOrder => self.ask_tab_order(window),
            C::NewPage | C::DeletePage => {
                if window.may_edit() {
                    if command == C::NewPage {
                        window.add_page()
                    } else {
                        window.delete_page()
                    }
                }
            }
            C::RenamePage => self.ask_page_name(window),
            C::MovePage => self.ask_page_order(window),
            _ => return window.arrange(command),
        }
        true
    }

    /// Whether a command for forms can be used with what is selected.
    pub(in crate::editor) fn is_enabled_on_form(&self, window: &FormWindow, command: super::super::VisualBasicCommand) -> bool {
        use super::super::VisualBasicCommand as C;
        let is_free = !window.is_locked();
        let count = window.controls().len();
        match command {
            C::Undo => is_free && window.can_undo(false),
            C::Redo => is_free && window.can_undo(true),
            C::Cut => is_free && count > 0,
            C::Copy => count > 0,
            C::Paste => is_free && !self.clip.borrow().is_empty(),
            C::Delete => is_free && (count > 0 || window.first().class().name == "Page"),
            C::SelectAll => true,
            C::TabOrder => is_free,
            C::NewPage => is_free && window.pages().is_some(),
            C::DeletePage | C::RenamePage => is_free && window.pages().is_some_and(|own| own.shown_part().is_some()),
            C::MovePage => is_free && window.pages().is_some_and(|own| own.children().len() > 1),
            C::AlignLefts
            | C::AlignCenters
            | C::AlignRights
            | C::AlignTops
            | C::AlignMiddles
            | C::AlignBottoms
            | C::SameWidth
            | C::SameHeight
            | C::SameSize => is_free && count > 1,
            C::SpaceHorizontally | C::SpaceVertically => is_free && count > 2,
            C::AlignToGrid
            | C::CenterHorizontally
            | C::CenterVertically
            | C::SizeToFit
            | C::BringToFront
            | C::SendToBack
            | C::BringForward
            | C::SendBackward => is_free && count > 0,
            _ => false,
        }
    }
}
