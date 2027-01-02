//! The formula bar and the status bar.

use super::SpreadsheetEditor;
use crate::commands::EditorCommand;
use crate::grid::{CellEditMode, Extends, MAX_ZOOM, MIN_ZOOM};
use ferroui_base::input::{Key, KeyEventArgs};
use ferroui_base::reactive::Subscription;
use ferroui_base::threading::DispatcherPriority;
use ferroui_base::Ref;
use ferroui_controls::primitives::RangeBase;
use ferroui_controls::{MenuFlyout, MenuItem, TextBox};
use ferroui_spreadsheet_core::address::RangeRef;
use ferroui_spreadsheet_core::filter::AutoFilter;
use ferroui_spreadsheet_core::workbook::{CalculationMode, DefinedName};
use ferroui_spreadsheet_core::CellValue;
use std::rc::Rc;

/// What the status bar tells about the selected numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Summaries {
    pub average: bool,
    pub count: bool,
    pub numbers: bool,
    pub minimum: bool,
    pub maximum: bool,
    pub sum: bool,
}

impl Default for Summaries {
    fn default() -> Self {
        Self { average: true, count: true, numbers: false, minimum: false, maximum: false, sum: true }
    }
}

impl SpreadsheetEditor {
    /// Hears the controls of the formula bar and the status bar of a new template.
    pub(super) fn connect_bar(&self) {
        let parts = self.parts.borrow();
        if let Some(name) = &parts.name {
            let weak = self.to_ref().downgrade();
            name.key_down(move |_, e: &KeyEventArgs| {
                let Some(this) = weak.upgrade() else { return };
                match e.key {
                    Key::Enter => this.go_to_typed_name(),
                    Key::Escape => {
                        this.update_bar();
                        this.focus_cells();
                    }
                    _ => return,
                }
                e.set_handled(true);
            });
            let weak = self.to_ref().downgrade();
            name.got_focus(move |sender, _| {
                if let Some(this) = weak.upgrade() {
                    this.grid.finish_edit();
                }
                if let Some(input) = sender.to_ref().cast::<TextBox>() {
                    input.select_all();
                }
            });
        }
        let click = |button: &Option<Ref<ferroui_controls::Button>>, run: fn(&Self)| {
            if let Some(button) = button {
                let weak = self.to_ref().downgrade();
                button.click(move |_, _| {
                    if let Some(this) = weak.upgrade() {
                        run(&this);
                    }
                });
            }
        };
        click(&parts.names, Self::show_names);
        click(&parts.cancel, |this| {
            this.grid.cancel_edit();
            this.focus_cells();
        });
        click(&parts.enter, |this| {
            if this.grid.finish_edit() {
                this.focus_cells();
            }
        });
        click(&parts.function, |this| {
            this.execute(EditorCommand::InsertFunction);
        });
        click(&parts.zoom_text, |this| {
            this.execute(EditorCommand::ZoomTo100);
        });
        if let Some(expand) = &parts.expand {
            expand.set_is_checked(Some(self.is_bar_expanded.get()));
            let weak = self.to_ref().downgrade();
            expand.is_checked_changed(move |sender, _| {
                let Some(this) = weak.upgrade() else { return };
                let button = sender.to_ref().cast::<ferroui_controls::primitives::ToggleButton>();
                this.is_bar_expanded.set(button.is_some_and(|button| button.is_checked() == Some(true)));
                this.arrange_chrome();
            });
        }
        if let Some(zoom) = &parts.zoom {
            // The middle of the slider is 100 %.
            zoom.set_minimum(-100.0);
            zoom.set_maximum(100.0);
            let weak = self.to_ref().downgrade();
            zoom.value_changed(move |_, e| {
                let Some(this) = weak.upgrade() else { return };
                if !this.is_updating.get() {
                    this.grid.set_zoom_percent(zoom_of(e.new_value()));
                }
            });
        }
        if let Some(status) = &parts.status {
            let weak = self.to_ref().downgrade();
            status.context_requested(move |_, e| {
                if let Some(this) = weak.upgrade() {
                    this.show_summary_menu();
                    e.set_handled(true);
                }
            });
        }
    }

    pub(crate) fn post_bar(&self) {
        // Cheap enough for each change: the name of a cell and the mode.
        self.update_bar();
    }

    /// The name of what is selected: a name of the workbook, a drawing or a cell.
    pub fn selection_name(&self) -> String {
        let Some(session) = self.session() else {
            return String::new();
        };
        if let [drawing] = self.grid.selected_drawings()[..] {
            let name = session.read_sheet(|_, sheet| {
                sheet.drawings.iter().find(|known| known.id == drawing).map(|drawing| drawing.name.to_string())
            });
            return name.flatten().unwrap_or_default();
        }
        let (sheet, selection, active) = (session.active_sheet(), session.selection(), session.active_cell());
        session.read_workbook(|workbook| {
            let [range] = selection[..] else {
                return active.to_string();
            };
            let is_named = |name: &&DefinedName| {
                !name.is_hidden
                    && !name.name.starts_with("_xlnm.")
                    && name.sheet.is_none_or(|own| own == sheet)
                    && name.expression.as_reference().and_then(|reference| workbook.range_of(reference, sheet))
                        == Some((sheet, range))
            };
            if let Some(name) = workbook.names.iter().find(is_named) {
                return name.name.to_string();
            }
            let worksheet = workbook.sheet(sheet);
            let table = worksheet.and_then(|sheet| sheet.tables.iter().find(|table| table.data_range() == Some(range)));
            table.map_or_else(|| active.to_string(), |table| table.name.to_string())
        })
    }

    pub(super) fn update_bar(&self) {
        let parts = self.parts.borrow();
        self.is_updating.set(true);
        if let Some(name) = parts.name.as_ref().filter(|name| !name.is_keyboard_focus_within()) {
            name.set_text(Some(&self.selection_name()));
        }
        let is_typing = self.grid.edit_mode().is_some();
        for button in [&parts.cancel, &parts.enter].into_iter().flatten() {
            button.set_is_enabled(is_typing);
        }
        if let Some(mode) = &parts.mode {
            mode.set_text(Some(&self.mode_text()));
        }
        let percent = self.grid.zoom_percent();
        if let Some(zoom) = &parts.zoom {
            zoom.set_value(RangeBase::value_property(), slider_of(percent));
        }
        if let Some(text) = &parts.zoom_text {
            text.set_content(Some(Rc::new(format!("{percent}%"))));
        }
        self.is_updating.set(false);
    }

    /// What the left end of the status bar says: what the cells are doing now.
    pub fn mode_text(&self) -> String {
        let Some(session) = self.session() else {
            return String::new();
        };
        #[cfg(feature = "macros")]
        if let Some(text) = self.macros().and_then(|macros| macros.appearance().status) {
            return text;
        }
        let mut text = match self.grid.edit_mode() {
            Some(CellEditMode::Enter) => "Enter",
            Some(CellEditMode::Edit) => "Edit",
            Some(CellEditMode::Point) => "Point",
            None if session.copied_cells().is_some() => "Select destination and press ENTER or choose Paste",
            None if session.copied_format().is_some() => "Select the cells that get the format",
            None => "Ready",
        }
        .to_owned();
        match self.grid.extends() {
            Extends::No => {}
            Extends::Last => text += "   Extend Selection",
            Extends::Another => text += "   Add to Selection",
        }
        if self.grid.is_end_mode() {
            text += "   End Mode";
        }
        #[cfg(feature = "macros")]
        if self.macros().is_some_and(|macros| macros.is_recording()) {
            text += "   Recording Macro";
        }
        if session.grouped_sheets().len() > 1 {
            text += "   Group";
        }
        let has_cycle = session.read(|document| !document.cycles.is_empty() && !document.workbook().calculation.is_iterative);
        if has_cycle {
            text += "   Circular References";
        }
        if session.read_workbook(|workbook| workbook.calculation.mode == CalculationMode::Manual) {
            text += "   Manual Calculation";
        }
        let filtered = session.read_sheet(|_, sheet| {
            let has_criteria = |filter: &AutoFilter| filter.columns.iter().any(|column| column.criteria.is_some());
            let filter = sheet.auto_filter.as_deref().filter(|filter| has_criteria(filter)).map(|filter| filter.range);
            let range = filter.or(sheet.filtered_list)?;
            let (first, last) = (range.start.row + 1, range.end.row);
            let hidden: u32 = sheet
                .rows
                .spans_in(first, last)
                .filter(|(_, _, row)| row.is_hidden)
                .map(|(from, to, _)| to.min(last) - from.max(first) + 1)
                .sum();
            let count = last + 1 - first;
            Some(format!("   {} of {count} records found", count - hidden))
        });
        text + &filtered.flatten().unwrap_or_default()
    }

    pub(super) fn post_summary(&self) {
        self.post(&self.is_summary_posted, DispatcherPriority::BACKGROUND, |this| {
            this.is_summary_posted.set(false);
            let text = this.summary_text();
            if let Some(summary) = &this.parts.borrow().summary {
                summary.set_text(Some(&text));
            }
            if this.summary.replace(text.clone()) != text {
                for (_, handler) in this.summary_handlers.snapshot().iter() {
                    handler();
                }
            }
        });
    }

    /// The sum and the like as the status bar shows it. It follows what is selected when there is
    /// time for it.
    pub fn summary(&self) -> String {
        self.summary.borrow().clone()
    }

    /// Calls a handler when the [`summary`](Self::summary) is another one.
    pub fn summary_changed(&self, handler: impl Fn() + 'static) -> Subscription {
        crate::util::subscribe(&self.summary_handlers, Rc::new(handler))
    }

    /// The sum and the like of the selected cells, with the format of the active one.
    pub fn summary_text(&self) -> String {
        let Some(session) = self.session() else {
            return String::new();
        };
        let (sheet, selection, active) = (session.active_sheet(), session.selection(), session.active_cell());
        session.read_workbook(|workbook| {
            let summary = workbook.summary(sheet, &selection);
            if summary.count < 2 {
                return String::new();
            }
            let wanted = self.summaries.get();
            let style = workbook.sheet(sheet).map(|sheet| sheet.style(active)).unwrap_or_default();
            let format = workbook.styles.number_format(style);
            let number = |value: f64| {
                // The digits after the point of a sum that no format cuts.
                let value = (value * 1e10).round() / 1e10;
                format
                    .format(&CellValue::Number(if value.is_finite() { value } else { 0.0 }), workbook.dates)
                    .text
                    .trim()
                    .to_owned()
            };
            let has_numbers = summary.numbers > 0;
            let mut parts = Vec::new();
            let mut add = |is_shown: bool, name: &str, value: String| {
                if is_shown {
                    parts.push(format!("{name}: {value}"));
                }
            };
            add(wanted.average && has_numbers, "Average", number(summary.average().unwrap_or(0.0)));
            add(wanted.count, "Count", summary.count.to_string());
            add(wanted.numbers && has_numbers, "Numerical Count", summary.numbers.to_string());
            add(wanted.minimum && has_numbers, "Min", number(summary.minimum));
            add(wanted.maximum && has_numbers, "Max", number(summary.maximum));
            add(wanted.sum && has_numbers, "Sum", number(summary.sum));
            parts.join("     ")
        })
    }

    fn show_summary_menu(&self) {
        let Some(target) = self.parts.borrow().status.clone() else {
            return;
        };
        let flyout = MenuFlyout::new();
        let shown = self.summaries.get();
        type Toggle = fn(&mut Summaries);
        let kinds: [(&str, bool, Toggle); 6] = [
            ("Average", shown.average, |shown| shown.average = !shown.average),
            ("Count", shown.count, |shown| shown.count = !shown.count),
            ("Numerical Count", shown.numbers, |shown| shown.numbers = !shown.numbers),
            ("Minimum", shown.minimum, |shown| shown.minimum = !shown.minimum),
            ("Maximum", shown.maximum, |shown| shown.maximum = !shown.maximum),
            ("Sum", shown.sum, |shown| shown.sum = !shown.sum),
        ];
        for (name, is_on, change) in kinds {
            let item = MenuItem::new();
            item.set_header(Some(Rc::new(name.to_owned())));
            item.set_toggle_type(ferroui_controls::MenuItemToggleType::CheckBox);
            item.set_is_checked(is_on);
            let weak = self.to_ref().downgrade();
            item.click(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    let mut shown = this.summaries.get();
                    change(&mut shown);
                    this.summaries.set(shown);
                    this.post_summary();
                }
            });
            flyout.items().add(Some(Rc::new(item)));
        }
        flyout.show_at_with(&target, true);
    }

    // The name box

    /// The names that the list of the name box has.
    pub fn listed_names(&self) -> Vec<String> {
        let Some(session) = self.session() else {
            return Vec::new();
        };
        let sheet = session.active_sheet();
        session.read_workbook(|workbook| {
            let of_here = |name: &&DefinedName| {
                !name.is_hidden && name.sheet.is_none_or(|own| own == sheet) && name.expression.as_reference().is_some()
            };
            let names = workbook.names.iter().filter(of_here).map(|name| name.shown_name().to_owned());
            let tables = workbook.sheets().flat_map(|sheet| sheet.tables.iter()).map(|table| table.name.to_string());
            let mut names: Vec<String> = names.chain(tables).collect();
            names.sort_by_key(|name| name.to_lowercase());
            names
        })
    }

    fn show_names(&self) {
        let Some(target) = self.parts.borrow().names.clone() else {
            return;
        };
        let flyout = MenuFlyout::new();
        let names = self.listed_names();
        if names.is_empty() {
            let item = MenuItem::new();
            item.set_header(Some(Rc::new("There are no names".to_owned())));
            item.set_is_enabled(false);
            flyout.items().add(Some(Rc::new(item)));
        }
        for name in names {
            let item = MenuItem::new();
            item.set_header(Some(Rc::new(name.clone())));
            let weak = self.to_ref().downgrade();
            item.click(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    let _ = this.grid.go_to(&name) || this.grid.go_to(&format!("_xlnm.{name}"));
                    this.focus_cells();
                }
            });
            flyout.items().add(Some(Rc::new(item)));
        }
        flyout.show_at(&target);
    }

    /// Goes to what the name box has, or gives the selected cells this name.
    fn go_to_typed_name(&self) {
        let text = self.parts.borrow().name.as_ref().and_then(|name| name.text()).unwrap_or_default();
        let text = text.trim();
        if text.is_empty() || self.grid.go_to(text) {
            self.focus_cells();
            return;
        }
        let Some(session) = self.session() else {
            return;
        };
        // Several ranges with commas.
        if let Some(ranges) = text.contains(',').then(|| session.ranges_named(text)).flatten() {
            session.select(&ranges, ranges[0].start);
            self.grid.show_range(ranges[0]);
            self.focus_cells();
            return;
        }
        if self.define_name(text, None, None) {
            self.focus_cells();
        }
        self.update_bar();
    }

    /// Gives the selected cells a name: in the workbook, or on one worksheet.
    pub(super) fn define_name(&self, name: &str, refers_to: Option<&str>, comment: Option<&str>) -> bool {
        let Some(session) = self.session().filter(|_| !self.is_read_only()) else {
            return false;
        };
        let (sheet, selection) = (session.active_sheet(), session.selection());
        let range = selection.last().copied().unwrap_or(RangeRef::cell(session.active_cell()));
        let done = session.edit("Define Name", None, |workbook| {
            let expression = match refers_to {
                Some(text) => ferroui_spreadsheet_core::formula::parse_formula(text)?,
                None => {
                    let reference =
                        workbook.absolute_reference(sheet, range).ok_or(ferroui_spreadsheet_core::EditError::NoData)?;
                    ferroui_spreadsheet_core::formula::parse_formula(&reference.to_string())?
                }
            };
            let comment = comment.filter(|comment| !comment.is_empty()).map(Into::into);
            workbook.set_name(DefinedName {
                name: name.into(),
                sheet: None,
                expression: expression.into(),
                comment,
                is_hidden: false,
            })?;
            Ok(())
        });
        done.is_some()
    }
}

/// The zoom for a place of the slider, whose middle is 100 %.
fn zoom_of(value: f64) -> u32 {
    let percent = if value < 0.0 {
        100.0 + value / 100.0 * (100.0 - f64::from(MIN_ZOOM))
    } else {
        100.0 + value / 100.0 * (f64::from(MAX_ZOOM) - 100.0)
    };
    // Near the middle it is the middle.
    if value.abs() < 3.0 {
        100
    } else {
        percent.round() as u32
    }
}

fn slider_of(percent: u32) -> f64 {
    let percent = f64::from(percent);
    if percent < 100.0 {
        (percent - 100.0) / (100.0 - f64::from(MIN_ZOOM)) * 100.0
    } else {
        (percent - 100.0) / (f64::from(MAX_ZOOM) - 100.0) * 100.0
    }
}
