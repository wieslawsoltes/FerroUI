//! The pane to get around in the document: its headings, its pages, and what was searched for.

use super::rows::Rows;
use super::{flat_button, Pane};
use crate::canvas::PageView;
use crate::dialogs::form::{row, tabs, View};
use crate::menus::Entry;
use crate::session::{SessionChange, WordSession};
use ferroui_base::input::{InputElement, Key, KeyEventArgs, KeyModifiers, PointerEventArgs};
use ferroui_base::interactivity::RoutingStrategies;
use ferroui_base::layout::{HorizontalAlignment, VerticalAlignment};
use ferroui_base::media::{Brushes, FontWeight, TextTrimming, TextWrapping};
use ferroui_base::{Point, Rect, Ref, Thickness, WeakRef};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::documents::Run;
use ferroui_controls::{
    Border, Control, Dock, DockPanel, ListBoxItem, Panel, StackPanel, TabControl, TextBlock,
    TextBox,
};
use ferroui_word_layout::PaintOptions;
use ferroui_word_model::edit::{Editor, Heading, Search, Selection};
use ferroui_word_model::{StoryId, TextRange};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::{Rc, Weak};

/// The width of a page in the list of them.
const PAGE_WIDTH: f64 = 130.0;
/// How much of the text before and behind a match is shown.
const AROUND: usize = 36;

/// What is in the lists.
struct Navigation {
    search: Ref<TextBox>,
    pane: Weak<Pane>,
    headings: Rows,
    pages: Rows,
    results: Rows,
    tabs: Ref<TabControl>,
    note: Ref<TextBlock>,
    known: RefCell<Rc<[Heading]>>,
    /// The headings that are shown, by their index.
    shown: RefCell<Rc<[usize]>>,
    /// The headings whose lower ones are not shown.
    closed: RefCell<HashSet<(u8, String)>>,
    /// The lowest level that is shown.
    levels: Cell<u8>,
    views: RefCell<Vec<WeakRef<PageView>>>,
    page_count: Cell<usize>,
    found: RefCell<Rc<[TextRange]>>,
    drag: Cell<Option<Drag>>,
}

/// A heading that is moved with the pointer.
#[derive(Clone, Copy)]
struct Drag {
    /// The row of the heading.
    row: usize,
    start: Point,
    /// The row it would be put before, or the end of the list.
    to: Option<usize>,
}

pub(super) fn fill(pane: &Rc<Pane>) {
    let search = TextBox::new();
    search.set_placeholder_text(Some("Search"));
    search.set_text_wrapping(TextWrapping::NoWrap);
    AutomationProperties::set_name(&search, Some("Search"));
    if let Some(known) = pane.form.session.search() {
        search.set_text(Some(&known.text));
    }
    pane.set_focus(search.clone().upcast());
    let line = DockPanel::new();
    line.set_margin(Thickness::new(10.0, 2.0, 6.0, 4.0));
    let tools = row([
        command_button(pane, "\u{25B2}", crate::WordCommand::FindPrevious),
        command_button(pane, "\u{25BC}", crate::WordCommand::FindNext),
        command_button(pane, "\u{2026}", crate::WordCommand::Replace),
    ]);
    DockPanel::set_dock(&tools, Dock::Right);
    line.children().add(tools);
    line.children().add(search.clone());
    pane.add(Dock::Top, line.upcast());
    let note = TextBlock::new();
    note.set_margin(Thickness::new(12.0, 0.0, 10.0, 4.0));
    note.set_text_wrapping(TextWrapping::Wrap);
    note.set_is_visible(false);
    pane.add(Dock::Top, note.clone().upcast());

    let (headings, pages, results) = (Rows::new(), Rows::new(), Rows::new());
    let lists = [
        ("Headings", &headings),
        ("Pages", &pages),
        ("Results", &results),
    ];
    let lists = lists.map(|(name, rows)| {
        AutomationProperties::set_name(&rows.view, Some(name));
        (name, rows.view.clone().upcast())
    });
    let tabs = tabs(lists.into());
    tabs.set_margin(Thickness::new(2.0, 0.0, 0.0, 0.0));
    tabs.set_vertical_alignment(VerticalAlignment::Stretch);
    pane.fill(tabs.clone().upcast());

    let this = Rc::new(Navigation {
        search: search.clone(),
        pane: Rc::downgrade(pane),
        headings,
        pages,
        results,
        tabs,
        note,
        known: RefCell::new(Rc::new([])),
        shown: RefCell::new(Rc::new([])),
        closed: RefCell::default(),
        levels: Cell::new(9),
        views: RefCell::default(),
        page_count: Cell::new(0),
        found: RefCell::new(Rc::new([])),
        drag: Cell::new(None),
    });
    this.connect(&search);
    pane.on_update(move |change| this.update(change));
}

fn command_button(pane: &Rc<Pane>, sign: &str, command: crate::WordCommand) -> View {
    let button = flat_button(sign, command.name());
    let weak = Rc::downgrade(pane);
    button.click(move |_, _| {
        if let Some(editor) = weak.upgrade().and_then(|pane| pane.editor()) {
            editor.run(command);
        }
    });
    button.upcast()
}

impl Navigation {
    fn session(&self) -> Option<Rc<WordSession>> {
        Some(self.pane.upgrade()?.form.session.clone())
    }

    fn connect(self: &Rc<Self>, search: &Ref<TextBox>) {
        let weak = Rc::downgrade(self);
        search.text_changed(move |sender, _| {
            let text = sender
                .downcast_ref::<TextBox>()
                .and_then(|search| search.text());
            let session = weak.upgrade().and_then(|this| this.session());
            let Some((text, session)) = text.zip(session) else {
                return;
            };
            let known = session.search();
            if known.as_ref().is_some_and(|known| known.text == text) {
                return;
            }
            session.set_search(Some(Search::new(text)));
        });
        let weak = Rc::downgrade(self);
        search.add_handler_with(
            InputElement::key_down_event(),
            move |_, e: &KeyEventArgs| {
                let pane = weak.upgrade().and_then(|this| this.pane.upgrade());
                let editor = pane.and_then(|pane| pane.editor());
                if let (Key::Enter, Some(editor)) = (e.key, editor) {
                    editor.run(if e.key_modifiers.contains(KeyModifiers::SHIFT) {
                        crate::WordCommand::FindPrevious
                    } else {
                        crate::WordCommand::FindNext
                    });
                    e.set_handled(true);
                }
            },
            RoutingStrategies::TUNNEL,
            false,
        );
        let weak = Rc::downgrade(self);
        self.headings.on_pick(move |row| {
            if let Some(this) = weak.upgrade() {
                this.go_to_heading(row);
            }
        });
        let weak = Rc::downgrade(self);
        self.pages.on_pick(move |page| {
            let pane = weak.upgrade().and_then(|this| this.pane.upgrade());
            if let Some(editor) = pane.and_then(|pane| pane.editor()) {
                editor.canvas().go_to_page(page);
            }
        });
        let weak = Rc::downgrade(self);
        self.results.on_pick(move |index| {
            if let Some(this) = weak.upgrade() {
                let range = this.found.borrow().get(index).cloned();
                if let Some(range) = range {
                    this.select(&range);
                }
            }
        });
        for rows in [&self.headings, &self.pages, &self.results] {
            let weak = Rc::downgrade(self);
            rows.on_enter(move |_| {
                let pane = weak.upgrade().and_then(|this| this.pane.upgrade());
                if let Some(editor) = pane.and_then(|pane| pane.editor()) {
                    editor.canvas().focus();
                }
            });
        }
        self.connect_headings();
    }

    fn select(&self, range: &TextRange) {
        let Some(pane) = self.pane.upgrade() else {
            return;
        };
        let selection = Selection::new(range.start.clone(), range.end.clone());
        pane.form.session.edit(|editor| editor.select(selection));
        if let Some(editor) = pane.editor() {
            editor.canvas().show_range(range);
        }
    }

    fn update(self: &Rc<Self>, change: SessionChange) {
        let Some(session) = self.session() else {
            return;
        };
        if change.document {
            self.find_headings(&session);
        }
        if change.document || change.pages {
            self.show_pages(&session);
        }
        if change.document || change.search {
            self.find_results(&session, change.search && !change.document);
            // Another pane can search too.
            if let (true, Some(known)) = (change.search, session.search()) {
                if self.search.text().as_deref() != Some(&known.text) {
                    self.search.set_text(Some(&known.text));
                }
            }
        }
        self.mark_here(&session);
    }

    /// Chooses the rows of the place of the caret.
    fn mark_here(&self, session: &WordSession) {
        let (focus, range) =
            session.read(|editor| (editor.selection().focus.clone(), editor.selection().range()));
        if focus.story == StoryId::BODY {
            let known = self.known.borrow().clone();
            let block = focus.path.block as usize;
            let here = known.partition_point(|heading| heading.block() <= block);
            // In place of a heading that is not shown, the one it is under.
            let shown = self.shown.borrow().clone();
            let row = shown.partition_point(|index| *index < here);
            self.headings.choose(row.checked_sub(1), true);
        }
        if let Some(editor) = self.pane.upgrade().and_then(|pane| pane.editor()) {
            let page = editor.canvas().focus_page();
            self.pages.choose(
                Some(page).filter(|page| *page < self.page_count.get()),
                true,
            );
        }
        let found = self.found.borrow().iter().position(|one| *one == range);
        self.results.choose(found, true);
        self.write_note(session);
    }

    // ----- Headings -----

    fn find_headings(self: &Rc<Self>, session: &WordSession) {
        let headings: Rc<[Heading]> = session.ask(Editor::headings).into();
        if *self.known.borrow() == headings {
            return;
        }
        *self.known.borrow_mut() = headings;
        self.show_headings();
    }

    fn show_headings(self: &Rc<Self>) {
        let headings = self.known.borrow().clone();
        let mut shown = Vec::new();
        let mut hidden_under = None;
        for (index, heading) in headings.iter().enumerate() {
            if hidden_under.is_some_and(|level| heading.level > level) {
                continue;
            }
            hidden_under = None;
            if heading.level > self.levels.get() {
                continue;
            }
            shown.push(index);
            let key = (heading.level, heading.text.clone());
            if self.closed.borrow().contains(&key) {
                hidden_under = Some(heading.level);
            }
        }
        let shown: Rc<[usize]> = shown.into();
        *self.shown.borrow_mut() = Rc::clone(&shown);
        let weak = Rc::downgrade(self);
        let chosen = self.headings.chosen();
        self.headings.fill(shown.len(), chosen, move |row| {
            let index = *shown.get(row)?;
            heading_row(&weak.upgrade()?, &headings, index)
        });
    }

    /// Shows or hides what is under a heading.
    fn toggle(self: &Rc<Self>, index: usize) {
        let known = self.known.borrow().clone();
        let Some(heading) = known.get(index) else {
            return;
        };
        let key = (heading.level, heading.text.clone());
        let mut closed = self.closed.borrow_mut();
        if !closed.remove(&key) {
            closed.insert(key);
        }
        drop(closed);
        self.show_headings();
    }

    fn go_to_heading(&self, row: usize) {
        let index = self.shown.borrow().get(row).copied();
        let heading = index.and_then(|index| self.known.borrow().get(index).cloned());
        if let Some(heading) = heading {
            self.select(&TextRange::at(heading.range.start));
        }
    }

    /// The menu of the headings and moving them with the pointer.
    fn connect_headings(self: &Rc<Self>) {
        let list = &self.headings.view;
        let weak = Rc::downgrade(self);
        list.add_handler(InputElement::context_requested_event(), move |_, e| {
            let Some(this) = weak.upgrade() else { return };
            let at = this.pane.upgrade().and_then(|pane| pane.editor());
            let Some(editor) = at else { return };
            let point = e.try_get_position(Some(&editor)).unwrap_or_default();
            this.show_menu(point);
            e.set_handled(true);
        });
        let weak = Rc::downgrade(self);
        list.add_handler_with(
            InputElement::pointer_pressed_event(),
            move |_, e| {
                let Some(this) = weak.upgrade() else { return };
                let point = e.get_position(Some(&this.headings.view));
                let row = this.row_at(point).map(|(row, _)| row);
                let is_left = e.properties().is_left_button_pressed;
                this.drag.set(row.filter(|_| is_left).map(|row| Drag {
                    row,
                    start: point,
                    to: None,
                }));
            },
            RoutingStrategies::TUNNEL,
            true,
        );
        let weak = Rc::downgrade(self);
        list.add_handler_with(
            InputElement::pointer_moved_event(),
            move |_, e: &PointerEventArgs| {
                if let Some(this) = weak.upgrade() {
                    this.drag_to(e.get_position(Some(&this.headings.view)));
                }
            },
            RoutingStrategies::TUNNEL,
            true,
        );
        let weak = Rc::downgrade(self);
        list.add_handler_with(
            InputElement::pointer_released_event(),
            move |_, _| {
                let Some(this) = weak.upgrade() else { return };
                if let Some(drag) = this.drag.take() {
                    this.mark_drop(None);
                    if let Some(to) = drag.to {
                        this.drop_heading(drag.row, to);
                    }
                }
            },
            RoutingStrategies::TUNNEL,
            true,
        );
    }

    /// The row at a point of the list, and whether the point is in its lower half.
    fn row_at(&self, point: Point) -> Option<(usize, bool)> {
        let list = &self.headings.view;
        for row in 0..self.shown.borrow().len() {
            let Some(item) = list.container_from_index(row as i32) else {
                continue;
            };
            let area = Rect::from_size(item.bounds().size());
            let corner = item.translate_point(Point::default(), list)?;
            if (corner.y..corner.y + area.height).contains(&point.y) {
                return Some((row, point.y > corner.y + area.height / 2.0));
            }
        }
        None
    }

    fn drag_to(&self, point: Point) {
        let Some(mut drag) = self.drag.get() else {
            return;
        };
        if drag.to.is_none() && (point.y - drag.start.y).abs() < 8.0 {
            return;
        }
        let count = self.shown.borrow().len();
        let to = match self.row_at(point) {
            Some((row, is_below)) => row + usize::from(is_below),
            None if point.y > drag.start.y => count,
            None => 0,
        };
        if drag.to != Some(to) {
            drag.to = Some(to);
            self.drag.set(Some(drag));
            self.mark_drop(Some(to));
        }
    }

    /// Draws a line where a heading would be put.
    fn mark_drop(&self, to: Option<usize>) {
        let count = self.shown.borrow().len();
        for row in 0..count {
            let container = self.headings.view.container_from_index(row as i32);
            let Some(item) = container else { continue };
            let Some(item) = item.downcast_ref::<ListBoxItem>() else {
                continue;
            };
            let edge = match to {
                Some(to) if to == row => Thickness::new(0.0, 2.0, 0.0, 0.0),
                Some(to) if to == count && row + 1 == count => Thickness::new(0.0, 0.0, 0.0, 2.0),
                _ => Thickness::default(),
            };
            if item.border_thickness() != edge {
                item.set_border_thickness(edge);
                item.set_border_brush(Some(Brushes::dodger_blue()));
            }
        }
    }

    fn drop_heading(self: &Rc<Self>, row: usize, to: usize) {
        let shown = self.shown.borrow().clone();
        let Some(index) = shown.get(row).copied() else {
            return;
        };
        let before = shown.get(to).copied();
        let known = self.known.borrow().clone();
        self.change(move |editor| editor.move_heading(&known, index, before));
    }

    fn change(self: &Rc<Self>, change: impl FnOnce(&mut Editor) -> bool) {
        if let Some(session) = self.session() {
            session.edit(change);
            // The next key works on what is there now.
            self.find_headings(&session);
            self.mark_here(&session);
        }
    }

    fn show_menu(self: &Rc<Self>, at: Point) {
        let Some(editor) = self.pane.upgrade().and_then(|pane| pane.editor()) else {
            return;
        };
        let mut entries = Vec::new();
        let row = self.headings.chosen();
        let index = row.and_then(|row| self.shown.borrow().get(row).copied());
        let known = self.known.borrow().clone();
        type Run = Rc<dyn Fn(&Rc<Navigation>)>;
        let other = |name: &str, is_on: bool, run: Run| {
            let weak = Rc::downgrade(self);
            Entry::Other(
                name.to_owned(),
                is_on,
                Rc::new(move |_| {
                    if let Some(this) = weak.upgrade() {
                        run(&this);
                    }
                }),
            )
        };
        if let Some(index) = index {
            type Edit = fn(&mut Editor, &[Heading], usize) -> bool;
            let edits: [(&str, Edit); 4] = [
                ("Promote", |editor, headings, index| {
                    editor.change_heading(headings, index, false)
                }),
                ("Demote", |editor, headings, index| {
                    editor.change_heading(headings, index, true)
                }),
                ("Delete", |editor, headings, index| {
                    editor.select_heading(headings, index) && editor.delete_forward(None)
                }),
                ("Select Heading and Content", |editor, headings, index| {
                    editor.select_heading(headings, index)
                }),
            ];
            for (name, edit) in edits {
                let known = known.clone();
                entries.push(other(
                    name,
                    false,
                    Rc::new(move |this| this.change(|editor| edit(editor, &known, index))),
                ));
                if name == "Demote" || name == "Select Heading and Content" {
                    entries.push(Entry::Line);
                }
            }
        }
        entries.push(other(
            "Expand All",
            false,
            Rc::new(|this| {
                this.closed.borrow_mut().clear();
                this.levels.set(9);
                this.show_headings();
            }),
        ));
        entries.push(other(
            "Collapse All",
            false,
            Rc::new(|this| {
                let known = this.known.borrow().clone();
                let keys = known.iter();
                let keys = keys.map(|heading| (heading.level, heading.text.clone()));
                *this.closed.borrow_mut() = keys.collect();
                this.show_headings();
            }),
        ));
        let levels = (1..=9).map(|level: u8| {
            let name = match level {
                1 => "Show Heading 1".to_owned(),
                level => format!("Show Headings 1-{level}"),
            };
            other(
                &name,
                self.levels.get() == level,
                Rc::new(move |this| {
                    this.levels.set(level);
                    this.show_headings();
                }),
            )
        });
        entries.push(Entry::Menu("Show Heading Levels", levels.collect()));
        editor.show_menu_over(entries, at);
    }

    // ----- Pages -----

    fn show_pages(self: &Rc<Self>, session: &Rc<WordSession>) {
        // There are no pages to go to where they are not seen.
        let has_pages = session.view_options().layout.arrangement.has_edges();
        let count = session.layout(|layout, _| layout.page_count());
        let count = if has_pages { count } else { 0 };
        if self.page_count.replace(count) != count {
            let weak = Rc::downgrade(self);
            let chosen = self.pages.chosen().filter(|page| *page < count);
            self.pages.fill(count, chosen, move |page| {
                let this = weak.upgrade()?;
                let session = this.session()?;
                let (view, page_view) = page_row(&session, page);
                let mut views = this.views.borrow_mut();
                views.retain(|view| view.upgrade().is_some());
                views.push(page_view.downgrade());
                Some(view)
            });
            return;
        }
        let views: Vec<_> = self
            .views
            .borrow()
            .iter()
            .filter_map(WeakRef::upgrade)
            .collect();
        for view in views {
            show_page(&view, session, view.page());
        }
    }

    // ----- Results -----

    fn find_results(self: &Rc<Self>, session: &Rc<WordSession>, is_new: bool) {
        let Some(search) = session.search() else {
            *self.found.borrow_mut() = Rc::new([]);
            self.results.fill(0, None, |_| None);
            return;
        };
        let found = session.ask(|editor| {
            let stories = editor.document().shown_stories().into_iter();
            let mut all: Vec<TextRange> = Vec::new();
            for story in stories {
                if let Ok(found) = editor.matches(&search, story) {
                    all.extend(found.iter().cloned());
                }
            }
            all
        });
        let found: Rc<[TextRange]> = found.into();
        *self.found.borrow_mut() = Rc::clone(&found);
        let own = Rc::clone(session);
        self.results.fill(found.len(), None, move |index| {
            let range = found.get(index)?;
            Some(result_row(&own.read(|editor| around(editor, range))?))
        });
        if is_new && !search.is_empty() {
            self.tabs.set_selected_index(2);
        }
    }

    fn write_note(&self, session: &WordSession) {
        let note = session.search().map(|search| {
            let error = session.ask(|editor| editor.matches(&search, StoryId::BODY).err());
            let count = self.found.borrow().len();
            match (error, self.results.chosen(), count) {
                (Some(error), ..) => format!("Nothing was searched for, because {error}."),
                (_, _, 0) => "No results".to_owned(),
                (_, Some(index), count) => format!("Result {} of {count}", index + 1),
                (_, _, 1) => "1 result".to_owned(),
                (_, _, count) => format!("{count} results"),
            }
        });
        self.note.set_is_visible(note.is_some());
        self.note.set_text(note.as_deref());
    }
}

fn heading_row(this: &Rc<Navigation>, headings: &[Heading], index: usize) -> Option<View> {
    let heading = headings.get(index)?;
    let has_lower = headings
        .get(index + 1)
        .is_some_and(|next| next.level > heading.level && next.level <= this.levels.get());
    let line = DockPanel::new();
    line.set_margin(Thickness::new(
        f64::from(heading.level - 1) * 12.0,
        0.0,
        0.0,
        0.0,
    ));
    // Something that can be clicked wherever it has nothing drawn.
    line.set_background(Some(Brushes::transparent()));
    let sign = TextBlock::new();
    sign.set_width(16.0);
    sign.set_font_size(10.0);
    sign.set_vertical_alignment(VerticalAlignment::Center);
    sign.set_background(Some(Brushes::transparent()));
    if has_lower {
        let key = (heading.level, heading.text.clone());
        let is_closed = this.closed.borrow().contains(&key);
        sign.set_text(Some(if is_closed { "\u{25B6}" } else { "\u{25E2}" }));
        let weak = Rc::downgrade(this);
        sign.add_handler(InputElement::pointer_pressed_event(), move |_, e| {
            if let Some(this) = weak.upgrade() {
                this.toggle(index);
                e.set_handled(true);
            }
        });
    }
    DockPanel::set_dock(&sign, Dock::Left);
    line.children().add(sign);
    let text = TextBlock::new();
    text.set_text(Some(&match heading.number.as_str() {
        "" => heading.text.clone(),
        number => format!("{number} {}", heading.text),
    }));
    text.set_text_trimming(<dyn TextTrimming>::character_ellipsis());
    line.children().add(text);
    Some(line.upcast())
}

fn show_page(view: &PageView, session: &Rc<WordSession>, page: usize) {
    let scale = session.layout(|layout, _| PAGE_WIDTH / layout.page_size(page).0.max(1.0));
    let options = PaintOptions {
        scale,
        background: true,
        ..PaintOptions::default()
    };
    view.show(session, page, options, true);
    view.set_scale(scale);
}

fn page_row(session: &Rc<WordSession>, page: usize) -> (View, Ref<PageView>) {
    let view = PageView::new();
    show_page(&view, session, page);
    view.set_horizontal_alignment(HorizontalAlignment::Left);
    view.set_vertical_alignment(VerticalAlignment::Top);
    let size = session.layout(|layout, _| layout.page_size(page));
    let paper = Panel::new();
    paper.set_width(PAGE_WIDTH);
    paper.set_height((PAGE_WIDTH / size.0.max(1.0) * size.1).round());
    paper.children().add(view.clone());
    let edge = Border::new();
    edge.set_child(Some(paper.upcast::<Control>()));
    edge.set_horizontal_alignment(HorizontalAlignment::Center);
    let number = TextBlock::new();
    number.set_text(Some(&(page + 1).to_string()));
    number.set_horizontal_alignment(HorizontalAlignment::Center);
    let all = StackPanel::new();
    all.set_spacing(4.0);
    all.set_margin(Thickness::new(0.0, 6.0, 0.0, 2.0));
    all.children().add(edge);
    all.children().add(number);
    AutomationProperties::set_name(&all, Some(&format!("Page {}", page + 1)));
    (all.upcast(), view)
}

/// The text of a match with some of what is before and behind it in its paragraph.
fn around(editor: &Editor, range: &TextRange) -> Option<[String; 3]> {
    let document = editor.document();
    let length = document.paragraph(&range.start)?.len();
    let (from, to) = (range.start.offset as usize, range.end.offset as usize);
    let is_one = range.start.path == range.end.path;
    let to = if is_one { to } else { length };
    let part = |from: usize, to: usize| {
        let text = document.text_of(&TextRange {
            start: range.start.with_offset(from),
            end: range.start.with_offset(to),
        });
        text.replace(['\n', '\t'], " ")
    };
    let before = from.saturating_sub(AROUND / 2);
    let behind = (to + AROUND).min(length);
    let mut first = part(before, from);
    if before > 0 {
        // Without the word that is cut.
        let word = first.find(' ').map_or(0, |space| space + 1);
        first = format!("\u{2026}{}", &first[word..]);
    }
    let mut last = part(to, behind);
    if behind < length {
        let word = last.rfind(' ').unwrap_or(last.len());
        last.truncate(word);
        last.push('\u{2026}');
    }
    Some([first, part(from, to), last])
}

fn result_row([before, text, behind]: &[String; 3]) -> View {
    let line = TextBlock::new();
    line.set_text_wrapping(TextWrapping::Wrap);
    line.set_max_lines(3);
    line.set_text_trimming(<dyn TextTrimming>::character_ellipsis());
    if let Some(inlines) = line.inlines() {
        for (part, is_bold) in [(before, false), (text, true), (behind, false)] {
            let run = Run::new();
            run.set_text(Some(part));
            if is_bold {
                run.set_font_weight(FontWeight::Bold);
            }
            inlines.add(run);
        }
    }
    AutomationProperties::set_name(&line, Some(&format!("{before}{text}{behind}")));
    line.upcast()
}
