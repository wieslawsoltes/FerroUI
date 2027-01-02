//! The menus at the pointer and at the content controls.

use crate::canvas::Choices;
use crate::commands::WordCommand;
use crate::session::WordSession;
use crate::spelling::Misspelling;
use crate::word_editor::WordEditor;
use ferroui_base::utilities::DateTime as Day;
use ferroui_base::{Point, Rect, Ref, Size};
use ferroui_controls::primitives::popup_positioning::{PopupAnchor, PopupGravity};
use ferroui_controls::{
    Calendar, ContextMenu, Control, Flyout, MenuItem, MenuItemToggleType, PlacementMode, Separator,
};
use ferroui_word_model::edit::{Editor, Format, PlacedControl, PlacedForm};
use ferroui_word_model::{ControlKind, DateTime, FormKind, StoryId};
use std::rc::Rc;

/// An item of a menu.
pub(crate) enum Entry {
    Command(WordCommand),
    /// A command with another name than the one it has on buttons.
    Named(&'static str, WordCommand),
    Menu(&'static str, Vec<Entry>),
    /// What a menu has beside the commands: a name, whether it is on, and what it does.
    Other(String, bool, Rc<dyn Fn(&WordEditor)>),
    Line,
}

impl From<WordCommand> for Entry {
    fn from(command: WordCommand) -> Self {
        Self::Command(command)
    }
}

pub(crate) fn commands(commands: &[WordCommand]) -> Vec<Entry> {
    commands.iter().copied().map(Entry::from).collect()
}

impl WordEditor {
    /// Opens the menu for what is selected, and the lists of content controls.
    pub(crate) fn connect_menus(&self, canvas: &crate::WordCanvas) {
        let weak = self.to_ref().downgrade();
        canvas.set_menu_handler(Some(Rc::new(move |at| {
            if let Some(this) = weak.upgrade() {
                let over = this.canvas().clone().upcast();
                let menu = this.open_menu(this.text_menu(), at, over);
                if let Some(menu) = menu {
                    this.show_mini_bar_with(&menu, at);
                }
            }
        })));
        let weak = self.to_ref().downgrade();
        canvas.set_control_handler(Some(Rc::new(move |place, placed| {
            if let Some(this) = weak.upgrade() {
                match placed {
                    Choices::Control(placed) => this.show_choices(place, placed),
                    Choices::Form(placed) => this.show_form_list(place, placed),
                }
            }
        })));
    }

    /// The items for some entries. A command that cannot run now is gray.
    pub(crate) fn items(&self, entries: Vec<Entry>, format: &Format) -> Vec<Ref<Control>> {
        let canvas = self.canvas();
        let keys = crate::canvas::platform_keys().command_modifiers;
        let mut items: Vec<Ref<Control>> = Vec::new();
        for entry in entries {
            let item = MenuItem::new();
            let (name, command) = match entry {
                Entry::Line => {
                    items.push(Separator::new().upcast());
                    continue;
                }
                Entry::Menu(name, entries) => {
                    item.set_header(Some(Rc::new(name.to_owned())));
                    for child in self.items(entries, format) {
                        item.items().add(Some(Control::boxed(&child)));
                    }
                    items.push(item.upcast());
                    continue;
                }
                Entry::Other(name, is_on, run) => {
                    item.set_header(Some(Rc::new(name)));
                    if is_on {
                        item.set_toggle_type(MenuItemToggleType::CheckBox);
                        item.set_is_checked(true);
                    }
                    let weak = self.to_ref().downgrade();
                    item.click(move |_, _| {
                        if let Some(this) = weak.upgrade() {
                            run(&this);
                        }
                    });
                    items.push(item.upcast());
                    continue;
                }
                Entry::Named(name, command) => (name, command),
                Entry::Command(command) => (command.name(), command),
            };
            let state = canvas.state(command, format);
            let name = if command.asks() {
                format!("{name}\u{2026}")
            } else {
                name.to_owned()
            };
            item.set_header(Some(Rc::new(name)));
            item.set_is_enabled(state.is_enabled);
            item.set_input_gesture(command.gesture(keys));
            if command.is_option() {
                item.set_toggle_type(MenuItemToggleType::CheckBox);
                item.set_is_checked(state.is_checked);
            }
            let weak = self.to_ref().downgrade();
            item.click(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    this.run(command);
                }
            });
            items.push(item.upcast());
        }
        items
    }

    fn show_menu(&self, entries: Vec<Entry>, at: Point) {
        self.open_menu(entries, at, self.canvas().clone().upcast());
    }

    /// Opens a menu at a point of the editor, as the panes do.
    pub(crate) fn show_menu_over(&self, entries: Vec<Entry>, at: Point) {
        self.open_menu(entries, at, self.to_ref().upcast());
    }

    fn open_menu(
        &self,
        entries: Vec<Entry>,
        at: Point,
        over: Ref<Control>,
    ) -> Option<Ref<ContextMenu>> {
        let format = self.canvas().format()?;
        let menu = ContextMenu::new();
        for item in self.items(entries, &format) {
            menu.items().add(Some(Control::boxed(&item)));
        }
        menu.set_placement(PlacementMode::BottomEdgeAlignedLeft);
        menu.set_placement_rect(Some(Rect::from_position_size(at, Size::new(1.0, 1.0))));
        menu.open_at(Some(&over));
        Some(menu)
    }

    /// The entries for the selection.
    pub(crate) fn text_menu(&self) -> Vec<Entry> {
        use WordCommand as C;
        let canvas = self.canvas();
        let (Some(session), Some(format)) = (self.session(), canvas.format()) else {
            return Vec::new();
        };
        let is_on = |command| canvas.state(command, &format).is_enabled;
        let mut menu = self.spelling_entries(&session);
        menu.extend(commands(&[C::Cut, C::Copy]));
        menu.push(Entry::Menu(
            "Paste Options",
            vec![
                Entry::Named("Keep Source Formatting", C::PasteSource),
                Entry::Named("Merge Formatting", C::PasteMerge),
                Entry::Named("Use Destination Styles", C::Paste),
                Entry::Named("Keep Text Only", C::PasteText),
            ],
        ));
        menu.push(Entry::Line);
        if canvas.is_in_equation() {
            menu.extend(commands(&[
                C::EquationProfessional,
                C::EquationLinear,
                C::EquationDisplay,
                C::EquationText,
            ]));
            menu.push(Entry::Line);
            if is_on(C::InsertEquationRow) {
                menu.extend(commands(&[
                    C::InsertEquationRow,
                    C::InsertEquationColumn,
                    C::DeleteEquationRow,
                    C::DeleteEquationColumn,
                ]));
                menu.push(Entry::Line);
            }
            menu.extend(commands(&[
                C::FontDialog,
                C::ParagraphDialog,
                C::EquationPane,
            ]));
            return menu;
        }
        if canvas.selected_object().is_some() {
            self.add_object_entries(&mut menu);
            return menu;
        }
        let (at, is_caret) = session.read(|editor| {
            let selection = editor.selection();
            (selection.range().start, selection.is_caret())
        });
        if is_on(C::AcceptChange) && session.read(Editor::has_change_here) {
            menu.extend(commands(&[C::AcceptChange, C::RejectChange]));
            menu.push(Entry::Line);
        }
        let in_table = session.read(|editor| editor.selected_cells().is_some());
        if in_table {
            self.add_table_entries(&mut menu);
        }
        if is_on(C::ControlDialog) {
            menu.extend(commands(&[C::ControlDialog, C::RemoveControl]));
            if is_on(C::RepeatItem) {
                menu.extend(commands(&[C::RepeatItem, C::RemoveItem]));
            }
            menu.push(Entry::Line);
        }
        if is_on(C::RestartList) && !canvas.state(C::Bullets, &format).is_checked {
            menu.extend(commands(&[
                C::RestartList,
                C::ContinueList,
                C::NumberValueDialog,
            ]));
            menu.push(Entry::Line);
        }
        let level = format.paragraph.outline_level;
        if at.story == StoryId::BODY && level.is_some_and(|level| level < 9) {
            menu.push(Entry::Menu(
                "Expand/Collapse",
                vec![
                    Entry::Named("Expand Heading", C::ExpandHeading),
                    Entry::Named("Collapse Heading", C::CollapseHeading),
                    C::ExpandAllHeadings.into(),
                    C::CollapseAllHeadings.into(),
                ],
            ));
            menu.push(Entry::Line);
        }
        let in_field = session.read(|editor| {
            let story = editor.document().story(at.story);
            story.is_some_and(|story| !story.fields_at(&at).is_empty())
        });
        if in_field {
            if is_on(C::CitationDialog) {
                menu.push(C::CitationDialog.into());
            }
            for command in [C::FormFieldDialog, C::FormulaDialog] {
                if is_on(command) {
                    menu.push(command.into());
                }
            }
            menu.extend(commands(&[C::UpdateFields, C::ToggleFieldCodes]));
            menu.push(C::UnlinkFields.into());
            menu.push(Entry::Line);
        }
        menu.extend(commands(&[C::FontDialog, C::ParagraphDialog]));
        if !in_table {
            menu.push(Entry::Menu(
                "Select",
                commands(&[C::SelectAll, C::SelectSimilar]),
            ));
        }
        menu.push(Entry::Line);
        self.add_link_entries(&mut menu);
        if is_on(C::DeleteComment) {
            menu.push(C::DeleteComment.into());
        } else if !is_caret || session.view_options().shows_comments {
            menu.push(C::NewComment.into());
        }
        menu
    }

    /// What can be done with a wrong word at the caret.
    fn spelling_entries(&self, session: &Rc<WordSession>) -> Vec<Entry> {
        let at = session.read(|editor| {
            let range = editor.selection().range();
            (!self.canvas().is_read_only() && range.start.path == range.end.path)
                .then_some(range.start)
        });
        let found = at.and_then(|at| session.misspelling_at(&at));
        let Some(found) = found else {
            return Vec::new();
        };
        let entry = |name: &str, act: fn(&WordSession, &Misspelling)| {
            let found = found.clone();
            let run: Rc<dyn Fn(&Self)> = Rc::new(move |this| {
                if let Some(session) = this.session() {
                    act(&session, &found);
                }
            });
            Entry::Other(name.to_owned(), false, run)
        };
        let mut entries: Vec<Entry> = Vec::new();
        if found.is_repeated {
            entries.push(entry("Delete Repeated Word", |session, found| {
                session.correct(found, None);
            }));
        } else {
            let words = session.suggestions(&found).into_iter().take(5);
            entries.extend(words.map(|word| {
                let (found, with) = (found.clone(), word.clone());
                let run: Rc<dyn Fn(&Self)> = Rc::new(move |this| {
                    if let Some(session) = this.session() {
                        session.correct(&found, Some(&with));
                    }
                });
                Entry::Other(word, false, run)
            }));
            if !entries.is_empty() {
                entries.push(Entry::Line);
            }
        }
        entries.push(entry("Ignore", |session, found| {
            session.ignore_once(found);
        }));
        if !found.is_repeated {
            entries.push(entry("Ignore All", |session, found| {
                session.ignore_word(&found.word);
            }));
            entries.push(entry("Add to Dictionary", |session, found| {
                session.add_word(&found.word);
            }));
        }
        entries.extend([WordCommand::Spelling.into(), Entry::Line]);
        entries
    }

    fn add_table_entries(&self, menu: &mut Vec<Entry>) {
        use WordCommand as C;
        let mut insert = commands(&[C::InsertColumnLeft, C::InsertColumnRight]);
        insert.extend(commands(&[C::InsertRowAbove, C::InsertRowBelow]));
        insert.push(C::InsertCellsDialog.into());
        menu.push(Entry::Menu("Insert", insert));
        menu.push(Entry::Menu(
            "Delete",
            commands(&[
                C::DeleteCellsDialog,
                C::DeleteColumns,
                C::DeleteRows,
                C::DeleteTable,
            ]),
        ));
        menu.push(Entry::Menu(
            "Select",
            commands(&[C::SelectCell, C::SelectColumn, C::SelectRow, C::SelectTable]),
        ));
        menu.extend(commands(&[
            C::MergeCells,
            C::SplitCellsDialog,
            C::SplitTable,
        ]));
        let mut size = commands(&[C::FitContents, C::FitWindow, C::FixColumns]);
        size.push(Entry::Line);
        size.extend(commands(&[C::DistributeRows, C::DistributeColumns]));
        menu.push(Entry::Menu("Size", size));
        let mut align = commands(&[C::CellTop, C::CellMiddle, C::CellBottom]);
        align.push(Entry::Line);
        align.extend(commands(&[C::AlignLeft, C::AlignCenter, C::AlignRight]));
        menu.push(Entry::Menu("Cell Alignment", align));
        menu.extend(commands(&[
            C::TextDirection,
            C::RepeatHeader,
            C::BordersDialog,
            C::TableDialog,
        ]));
        menu.push(Entry::Line);
    }

    fn add_chart_entries(&self, session: &WordSession, menu: &mut Vec<Entry>) {
        use crate::flyouts::charts;
        if !self.canvas().is_read_only() {
            if session.chart_part().is_some() {
                let delete: Rc<dyn Fn(&Self)> = Rc::new(|this| {
                    if let Some(session) = this.session() {
                        session.delete_chart_part();
                    }
                });
                menu.push(Entry::Other("Delete".to_owned(), false, delete));
            }
            let series = charts::series_kinds(session);
            if !series.is_empty() {
                menu.push(Entry::Menu("Series Chart Type", series));
            }
            menu.push(Entry::Menu("Chart Elements", charts::elements(session)));
            menu.extend(commands(&[
                WordCommand::EditChartData,
                WordCommand::SwitchRowColumn,
            ]));
        }
        menu.push(Entry::Menu("Select", charts::parts(session)));
    }

    fn add_diagram_entries(&self, session: &WordSession, menu: &mut Vec<Entry>) {
        if !self.canvas().is_read_only() {
            menu.extend(crate::flyouts::diagrams::menu(session));
        }
    }

    fn add_link_entries(&self, menu: &mut Vec<Entry>) {
        use WordCommand as C;
        let format = self.canvas().format();
        if format.is_some_and(|format| self.canvas().state(C::OpenLink, &format).is_enabled) {
            menu.push(C::OpenLink.into());
            menu.push(Entry::Named("Edit Link", C::LinkDialog));
            menu.push(C::RemoveLink.into());
        } else {
            menu.push(C::LinkDialog.into());
        }
    }

    fn add_object_entries(&self, menu: &mut Vec<Entry>) {
        use WordCommand as C;
        let is_picture = self
            .canvas()
            .format()
            .is_some_and(|format| self.canvas().state(C::Crop, &format).is_enabled);
        let is_embedded = self
            .session()
            .is_some_and(|session| session.read(|editor| editor.selected_embedding().is_some()));
        let chart = self.session().filter(|session| session.has_chart());
        let format = match is_picture {
            true => "Format Picture\u{2026}",
            false if chart.is_some() => "Format Chart\u{2026}",
            false => "Format Shape\u{2026}",
        };
        if let Some(session) = chart {
            self.add_chart_entries(&session, menu);
        } else if let Some(session) = self.session().filter(|session| session.has_diagram()) {
            self.add_diagram_entries(&session, menu);
        } else if is_embedded {
            menu.extend(commands(&[C::SaveObject, C::ReplaceObject]));
        } else if is_picture {
            menu.extend(commands(&[C::Crop, C::ChangePicture]));
        } else {
            let edit: Rc<dyn Fn(&Self)> = Rc::new(|this| {
                this.canvas().open_object_text();
            });
            menu.push(Entry::Other("Edit Text".to_owned(), false, edit));
        }
        menu.push(Entry::Line);
        menu.push(Entry::Menu(
            "Group",
            commands(&[C::GroupObjects, C::UngroupObjects]),
        ));
        menu.push(Entry::Menu(
            "Bring to Front",
            commands(&[C::BringToFront, C::BringForward, C::WrapFront]),
        ));
        menu.push(Entry::Menu(
            "Send to Back",
            commands(&[C::SendToBack, C::SendBackward, C::WrapBehind]),
        ));
        menu.push(Entry::Menu(
            "Wrap Text",
            commands(&[
                C::WrapInline,
                C::WrapSquare,
                C::WrapTight,
                C::WrapThrough,
                C::WrapTopBottom,
                C::WrapBehind,
                C::WrapFront,
            ]),
        ));
        menu.push(Entry::Menu(
            "Rotate",
            commands(&[
                C::RotateRight,
                C::RotateLeft,
                C::FlipVertical,
                C::FlipHorizontal,
            ]),
        ));
        menu.push(Entry::Line);
        menu.push(C::SaveAsPicture.into());
        self.add_link_entries(menu);
        menu.extend(commands(&[
            C::CaptionDialog,
            C::AltTextDialog,
            C::ObjectDialog,
        ]));
        menu.push(Entry::Named(format, C::FormatPane));
    }

    /// Shows what can be chosen for a content control at the button beside it.
    fn show_choices(&self, place: Rect, placed: &PlacedControl) {
        match &placed.control.kind {
            ControlKind::ComboBox(list) | ControlKind::DropDown(list) => {
                let entries = list.items.iter().enumerate();
                let entries = entries.filter(|(_, (_, stored))| !stored.is_empty());
                let entries = entries.map(|(index, (shown, stored))| {
                    let name = if shown.is_empty() { stored } else { shown };
                    let placed = placed.clone();
                    let choose: Rc<dyn Fn(&Self)> = Rc::new(move |this| {
                        if let Some(session) = this.session() {
                            session.edit(|editor| editor.choose_item(&placed, index));
                        }
                    });
                    Entry::Other(name.to_string(), false, choose)
                });
                let mut entries: Vec<Entry> = entries.collect();
                if entries.is_empty() {
                    // Nothing can be chosen before the items are made.
                    entries.push(WordCommand::ControlDialog.into());
                }
                self.show_menu(entries, place.bottom_left());
            }
            ControlKind::Date(date) => {
                let value = date.value.as_deref().and_then(DateTime::parse);
                self.show_calendar(place, placed, value);
            }
            ControlKind::Picture => {
                self.choose_picture(WordCommand::InsertPicture);
            }
            _ => {}
        }
    }

    /// Shows the items of a list of a form at the button beside it.
    fn show_form_list(&self, place: Rect, placed: &PlacedForm) {
        let FormKind::List(list) = &placed.data.kind else {
            return;
        };
        let chosen = list.index();
        let entries = list.items.iter().enumerate().map(|(index, item)| {
            let placed = placed.clone();
            let choose: Rc<dyn Fn(&Self)> = Rc::new(move |this| {
                if let Some(session) = this.session() {
                    session.edit(|editor| editor.choose_form_item(&placed, index));
                }
            });
            Entry::Other(item.clone(), chosen == index, choose)
        });
        self.show_menu(entries.collect(), place.bottom_left());
    }

    fn show_calendar(&self, place: Rect, placed: &PlacedControl, value: Option<DateTime>) {
        let calendar = Calendar::new();
        let value = value.and_then(|value| {
            Day::try_new(value.year, i32::from(value.month), i32::from(value.day))
        });
        if let Some(value) = value {
            calendar.set_display_date(value);
            calendar.set_selected_date(Some(value));
        }
        let flyout = Flyout::new();
        flyout.set_content(Some(Control::boxed(&calendar)));
        let (weak, placed) = (self.to_ref().downgrade(), placed.clone());
        let (own, shown) = (flyout.downgrade(), calendar.downgrade());
        calendar
            .selected_dates_changed(move |_| {
                let day = shown
                    .upgrade()
                    .and_then(|calendar| calendar.selected_date());
                let (Some(this), Some(day)) = (weak.upgrade(), day) else {
                    return;
                };
                if let Some(flyout) = own.upgrade() {
                    flyout.hide();
                }
                let date = DateTime {
                    year: day.year(),
                    month: day.month() as u8,
                    day: day.day() as u8,
                    ..DateTime::default()
                };
                if let Some(session) = this.session() {
                    session.edit(|editor| editor.set_control_date(&placed, date));
                }
                this.canvas().focus();
            })
            .detach();
        flyout.set_placement(PlacementMode::AnchorAndGravity);
        flyout.set_placement_anchor(PopupAnchor::TOP_LEFT);
        flyout.set_placement_gravity(PopupGravity::BOTTOM_RIGHT);
        flyout.set_horizontal_offset(place.x);
        flyout.set_vertical_offset(place.bottom());
        flyout.show_at_with(self.canvas(), false);
    }
}
