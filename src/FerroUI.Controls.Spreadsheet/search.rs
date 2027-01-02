//! The bar above the cells for finding and replacing.

use crate::forms::{button, index_of, is_on, label, text_of};
use crate::grid::SpreadsheetGrid;
use crate::session::{now, SpreadsheetSession};
use ferroui_base::input::{InputElementImpl, InputElementImplExt, Key, KeyEventArgs, KeyModifiers};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::{LayoutableImpl, Orientation};
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Ref, StyledElementImpl, Thickness, VisualImpl, WeakRef,
};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{
    Button, CheckBox, ComboBox, Control, ControlImpl, Decorator, ListBox, StackPanel, TextBlock, TextBox, WrapPanel,
};
use ferroui_spreadsheet_core::address::{CellRef, RangeRef};
use ferroui_spreadsheet_core::edit::{FindOptions, LookIn};
use ferroui_spreadsheet_core::style::StyleChange;
use ferroui_spreadsheet_core::{SheetId, Visibility};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

/// The most cells in the list of Find All.
const MOST: usize = 1_000;

/// Finds and replaces in the cells of a session.
#[repr(C)]
pub struct SearchBar {
    base: Decorator,
    session: RefCell<Option<Rc<SpreadsheetSession>>>,
    grid: RefCell<Option<WeakRef<SpreadsheetGrid>>>,
    text: Ref<TextBox>,
    replacement: Ref<TextBox>,
    replacing: Ref<StackPanel>,
    matches_case: Ref<CheckBox>,
    whole_cells: Ref<CheckBox>,
    everywhere: Ref<CheckBox>,
    look_in: Ref<ComboBox>,
    order: Ref<ComboBox>,
    /// Whether the cells have to look as the active one does, or as another did.
    formats: Ref<ComboBox>,
    new_formats: Ref<ComboBox>,
    format: RefCell<Option<Arc<StyleChange>>>,
    new_format: RefCell<Option<Arc<StyleChange>>>,
    result: Ref<TextBlock>,
    list: Ref<ListBox>,
    found: RefCell<Vec<(SheetId, CellRef)>>,
}

ferro_class!(SearchBar: Decorator);
ferroui_base::ferro_class_info!(SearchBar { new: SearchBar::new });
ferro_impl_classes!(SearchBar: StyledElementImpl, InteractiveImpl, ControlImpl, LayoutableImpl, FerroObjectImpl);
ferro_impl_classes!(SearchBar: VisualImpl);

impl InputElementImpl for SearchBar {
    fn on_key_down(this: &Self, e: &KeyEventArgs) {
        let has_shift = e.key_modifiers.contains(KeyModifiers::SHIFT);
        match e.key {
            Key::Escape => this.close(),
            Key::Enter if this.replacement.is_focused() => this.replace(false),
            Key::Enter if this.text.is_focused() => {
                this.find(has_shift);
            }
            Key::F3 | Key::F4 => {
                this.find(has_shift && e.key == Key::F3);
            }
            _ => return Self::parent_on_key_down(this, e),
        }
        e.set_handled(true);
    }
}

fn check(text: &str) -> Ref<CheckBox> {
    let check = CheckBox::new();
    check.set_content(Some(Rc::new(text.to_owned())));
    check.set_margin(Thickness::new(4.0, 0.0, 4.0, 0.0));
    check
}

fn icon(text: &str, name: &str, run: impl Fn() + 'static) -> Ref<Button> {
    let button = button(text, run);
    button.set_background(Some(crate::util::brush(0)));
    button.set_padding(Thickness::symmetric(8.0, 4.0));
    ferroui_controls::ToolTip::set_tip(&button, Some(Rc::new(name.to_owned())));
    AutomationProperties::set_name(&button, Some(name));
    button
}

fn line(controls: Vec<Ref<Control>>) -> Ref<StackPanel> {
    let line = StackPanel::new();
    line.set_orientation(Orientation::Horizontal);
    line.set_spacing(4.0);
    line.set_margin(Thickness::uniform(2.0));
    for control in controls {
        line.children().add(control);
    }
    line
}

impl SearchBar {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Decorator::construct(),
            session: RefCell::default(),
            grid: RefCell::default(),
            text: TextBox::new(),
            replacement: TextBox::new(),
            replacing: StackPanel::new(),
            matches_case: check("Match case"),
            whole_cells: check("Entire cell"),
            everywhere: check("Whole workbook"),
            look_in: ComboBox::new(),
            order: ComboBox::new(),
            formats: ComboBox::new(),
            new_formats: ComboBox::new(),
            format: RefCell::default(),
            new_format: RefCell::default(),
            result: label(""),
            list: ListBox::new(),
            found: RefCell::default(),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        let panel = WrapPanel::new();
        panel.set_margin(Thickness::uniform(6.0));
        this.text.set_width(190.0);
        this.text.set_placeholder_text(Some("Find what"));
        this.replacement.set_width(190.0);
        this.replacement.set_placeholder_text(Some("Replace with"));
        crate::forms::set_choices(&this.look_in, &["Formulas", "Values", "Notes"], 0);
        crate::forms::set_choices(&this.order, &["By Rows", "By Columns"], 0);
        crate::forms::set_choices(&this.formats, &["Any Format", "Format of Active Cell"], 0);
        crate::forms::set_choices(&this.new_formats, &["Keep Format", "Format of Active Cell"], 0);
        for is_new in [false, true] {
            let list = if is_new { &this.new_formats } else { &this.formats };
            AutomationProperties::set_name(list, Some(if is_new { "Format to Replace With" } else { "Format to Find" }));
            let weak = this.downgrade();
            list.selection_changed(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    this.choose_format(is_new);
                }
            });
        }
        let run = |run: fn(&Self)| {
            let weak = this.downgrade();
            move || {
                if let Some(this) = weak.upgrade() {
                    run(&this);
                }
            }
        };
        panel.children().add(line(vec![
            this.text.clone().upcast(),
            icon(
                "▲",
                "Find Previous",
                run(|this| {
                    this.find(true);
                }),
            )
            .upcast(),
            icon(
                "▼",
                "Find Next",
                run(|this| {
                    this.find(false);
                }),
            )
            .upcast(),
            button("Find All", run(Self::find_all)).upcast(),
        ]));
        this.replacing.set_orientation(Orientation::Horizontal);
        this.replacing.set_spacing(4.0);
        this.replacing.set_margin(Thickness::uniform(2.0));
        this.replacing.children().add(this.replacement.clone());
        this.replacing.children().add(this.new_formats.clone());
        this.replacing.children().add(button("Replace", run(|this| this.replace(false))));
        this.replacing.children().add(button("Replace All", run(|this| this.replace(true))));
        panel.children().add(this.replacing.clone());
        panel.children().add(line(vec![
            this.look_in.clone().upcast(),
            this.order.clone().upcast(),
            this.formats.clone().upcast(),
        ]));
        panel.children().add(line(vec![
            this.matches_case.clone().upcast(),
            this.whole_cells.clone().upcast(),
            this.everywhere.clone().upcast(),
        ]));
        this.result.set_margin(Thickness::new(8.0, 0.0, 8.0, 0.0));
        panel.children().add(this.result.clone());
        panel.children().add(icon("✕", "Close", run(Self::close)));
        this.list.set_max_height(140.0);
        this.list.set_is_visible(false);
        this.list.set_margin(Thickness::new(8.0, 0.0, 8.0, 6.0));
        let weak = this.downgrade();
        this.list.selection_changed(move |_, _| {
            if let Some(this) = weak.upgrade() {
                let chosen = usize::try_from(this.list.selected_index()).ok();
                let place = chosen.and_then(|chosen| this.found.borrow().get(chosen).copied());
                if let Some((sheet, cell)) = place {
                    this.show(sheet, cell);
                }
            }
        });
        let all = StackPanel::new();
        all.children().add(panel);
        all.children().add(this.list.clone());
        this.set_child(Some(all.upcast()));
        this
    }

    pub(crate) fn set_grid(&self, grid: &Ref<SpreadsheetGrid>) {
        *self.grid.borrow_mut() = Some(grid.downgrade());
    }

    pub(crate) fn set_session(&self, session: Option<&Rc<SpreadsheetSession>>) {
        *self.session.borrow_mut() = session.cloned();
        self.forget();
    }

    /// Opens the bar, with the fields for replacing or without.
    pub fn open(&self, is_replacing: bool) {
        self.replacing.set_is_visible(is_replacing);
        self.set_is_visible(true);
        self.result.set_text(Some(""));
        self.text.focus();
        self.text.select_all();
    }

    pub fn close(&self) {
        self.set_is_visible(false);
        self.forget();
        if let Some(grid) = self.grid() {
            grid.focus_cells();
        }
    }

    fn forget(&self) {
        self.found.borrow_mut().clear();
        self.list.items().clear();
        self.list.set_is_visible(false);
    }

    /// What is looked for.
    pub fn set_text(&self, text: &str) {
        self.text.set_text(Some(text));
    }

    pub fn set_replacement(&self, text: &str) {
        self.replacement.set_text(Some(text));
    }

    /// What the bar says about the last search.
    pub fn result(&self) -> String {
        self.result.text().unwrap_or_default()
    }

    fn grid(&self) -> Option<Ref<SpreadsheetGrid>> {
        self.grid.borrow().as_ref().and_then(WeakRef::upgrade)
    }

    fn choose_format(&self, is_new: bool) {
        let list = if is_new { &self.new_formats } else { &self.formats };
        let session = self.session.borrow().clone().filter(|_| index_of(list) == 1);
        let format = session.and_then(|session| {
            let cell = session.active_cell();
            session.read_sheet(|workbook, sheet| StyleChange::all_of(workbook.styles.get(sheet.style(cell))))
        });
        *(if is_new { &self.new_format } else { &self.format }).borrow_mut() = format.map(Arc::new);
    }

    /// Whether there is something to look for.
    fn is_empty(options: &FindOptions) -> bool {
        options.text.is_empty() && options.format.is_none()
    }

    fn options(&self) -> FindOptions {
        FindOptions {
            text: text_of(&self.text).into(),
            match_case: is_on(&self.matches_case),
            whole_cell: is_on(&self.whole_cells),
            look_in: [LookIn::Formulas, LookIn::Values, LookIn::Comments][index_of(&self.look_in).min(2)],
            by_columns: index_of(&self.order) == 1,
            format: self.format.borrow().clone(),
            new_format: self.new_format.borrow().clone(),
        }
    }

    /// The worksheets to look at, from the active one on.
    fn sheets(&self, session: &SpreadsheetSession) -> Vec<SheetId> {
        let active = session.active_sheet();
        if !is_on(&self.everywhere) {
            return vec![active];
        }
        session.read_workbook(|workbook| {
            let shown = workbook.sheets().filter(|sheet| sheet.visibility == Visibility::Visible).map(|sheet| sheet.id);
            let mut shown: Vec<SheetId> = shown.collect();
            let at = shown.iter().position(|sheet| *sheet == active).unwrap_or(0);
            shown.rotate_left(at);
            shown
        })
    }

    /// The selected cells, where a search stays in them.
    fn range(&self, session: &SpreadsheetSession) -> Option<RangeRef> {
        let selection = session.selection();
        let active = session.active_cell();
        let is_merge = || session.read_sheet(|_, sheet| sheet.merge_at(active)).flatten() == selection.first().copied();
        match selection[..] {
            [range] if !range.is_single_cell() && !is_on(&self.everywhere) && !is_merge() => Some(range),
            _ => None,
        }
    }

    fn show(&self, sheet: SheetId, cell: CellRef) {
        let (Some(session), Some(grid)) = (self.session.borrow().clone(), self.grid()) else {
            return;
        };
        session.activate(sheet);
        let selection = session.selection();
        // In a larger selection only the active cell moves.
        if matches!(selection[..], [range] if !range.is_single_cell() && range.contains(cell)) {
            session.select(&selection, cell);
            grid.show_range(RangeRef::cell(cell));
        } else {
            grid.select_cell(cell);
        }
    }

    /// Goes to the next cell that has the text, or to the one before.
    pub fn find(&self, is_backwards: bool) -> bool {
        let Some(session) = self.session.borrow().clone() else {
            return false;
        };
        let options = self.options();
        if Self::is_empty(&options) {
            return false;
        }
        let (range, from) = (self.range(&session), session.active_cell());
        let sheets = self.sheets(&session);
        let found = session.read_workbook(|workbook| {
            let here = workbook.find_next(sheets[0], range, from, is_backwards, &options);
            let key = |cell: CellRef| {
                if options.by_columns {
                    (cell.column, cell.row)
                } else {
                    (cell.row, cell.column)
                }
            };
            let is_on = here.is_some_and(|cell| if is_backwards { key(cell) < key(from) } else { key(cell) > key(from) });
            if is_on || sheets.len() == 1 {
                return here.map(|cell| (sheets[0], cell));
            }
            // The next worksheet, before this one begins again.
            let others: Vec<SheetId> =
                if is_backwards { sheets[1..].iter().rev().copied().collect() } else { sheets[1..].to_vec() };
            let other = others.into_iter().find_map(|sheet| {
                let cells = workbook.find_all(sheet, None, &options);
                let cell = if is_backwards { cells.last() } else { cells.first() };
                cell.map(|found| (sheet, found.cell))
            });
            other.or(here.map(|cell| (sheets[0], cell)))
        });
        match found {
            Some((sheet, cell)) => {
                self.result.set_text(Some(""));
                self.show(sheet, cell);
            }
            None => self.result.set_text(Some("Not found")),
        }
        found.is_some()
    }

    pub(crate) fn find_next(&self) {
        if Self::is_empty(&self.options()) {
            self.open(self.replacing.is_visible());
        } else {
            self.find(false);
        }
    }

    /// Lists every cell that has the text.
    pub fn find_all(&self) {
        let Some(session) = self.session.borrow().clone() else {
            return;
        };
        let options = self.options();
        self.forget();
        if Self::is_empty(&options) {
            return;
        }
        let (range, sheets) = (self.range(&session), self.sheets(&session));
        let (rows, count) = session.read_workbook(|workbook| {
            let mut rows = Vec::new();
            let mut count = 0;
            for sheet in sheets {
                let name = workbook.sheet(sheet).map(|sheet| sheet.name.to_string()).unwrap_or_default();
                for found in workbook.find_all(sheet, range, &options) {
                    count += 1;
                    if rows.len() < MOST {
                        let formula = found.formula.map(|formula| format!("    {formula}")).unwrap_or_default();
                        rows.push((found.sheet, found.cell, format!("{name}!{}    {}{formula}", found.cell, found.value)));
                    }
                }
            }
            (rows, count)
        });
        self.result.set_text(Some(&if count == 1 { "1 cell found".to_owned() } else { format!("{count} cells found") }));
        for (_, _, text) in &rows {
            self.list.items().add(Some(Rc::new(text.clone())));
        }
        self.list.set_is_visible(!rows.is_empty());
        *self.found.borrow_mut() = rows.into_iter().map(|(sheet, cell, _)| (sheet, cell)).collect();
    }

    /// Replaces the text in the active cell and goes on, or in every cell.
    pub fn replace(&self, all: bool) {
        let Some(session) = self.session.borrow().clone() else {
            return;
        };
        if self.grid().is_some_and(|grid| grid.is_read_only()) {
            return;
        }
        let (options, new) = (self.options(), text_of(&self.replacement));
        if Self::is_empty(&options) {
            return;
        }
        if !all {
            let (sheet, cell) = (session.active_sheet(), session.active_cell());
            let is_here =
                session.read_workbook(|workbook| !workbook.find_all(sheet, Some(RangeRef::cell(cell)), &options).is_empty());
            if is_here {
                #[cfg(feature = "macros")]
                session.note(crate::session::Noted::Step(ferroui_spreadsheet_automation::StepDetails::Replace {
                    range: Some(RangeRef::cell(cell)),
                    options: options.clone(),
                    new: new.as_str().into(),
                }));
                session.edit("Replace", Some(cell.row..=cell.row), |workbook| {
                    workbook.replace_in(sheet, cell, &options, &new, now())
                });
            }
            self.find(false);
            return;
        }
        let (range, sheets) = (self.range(&session), self.sheets(&session));
        #[cfg(feature = "macros")]
        session.note(crate::session::Noted::Step(ferroui_spreadsheet_automation::StepDetails::Replace {
            range,
            options: options.clone(),
            new: new.as_str().into(),
        }));
        let count = session.try_edit("Replace", None, |workbook| {
            let mut count = 0;
            for sheet in sheets {
                match workbook.replace_all(sheet, range, &options, &new, now()) {
                    Ok(changed) => count += changed,
                    Err(ferroui_spreadsheet_core::EditError::NoData) => {}
                    Err(error) => return Err(error),
                }
            }
            if count == 0 {
                Err(ferroui_spreadsheet_core::EditError::NoData)
            } else {
                Ok(count)
            }
        });
        let text = match count {
            Ok(1) => "1 replacement".to_owned(),
            Ok(count) => format!("{count} replacements"),
            Err(ferroui_spreadsheet_core::EditError::NoData) => "Not found".to_owned(),
            Err(error) => error.to_string(),
        };
        self.result.set_text(Some(&text));
    }
}
