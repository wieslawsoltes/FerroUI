//! Worksheets and the collections of them.

use crate::excel::failed;
use crate::format;
use crate::range::{self, Range};
use crate::{listed, printing, reference, Book, Excel, Mark};
use ferroui_drawingml::theme::Theme;
use ferroui_spreadsheet_core::worksheet::SheetProtection;
use ferroui_spreadsheet_core::{CellRef, Color, RangeRef, SheetId, SheetKind, Visibility, Workbook, Worksheet};
use ferroui_visualbasic_host::Question;
use ferroui_visualbasic_runtime::{
    Call, CallKind, ClassBuilder, Connections, Fault, HostObject, Library, Machine, Object, Outcome, Value,
};
use std::any::Any;
use std::rc::Rc;

/// A sheet of a workbook, with or without cells.
pub(crate) trait SheetLike: HostObject {
    fn place(&self) -> Outcome<SheetPlace>;
}

/// Where a sheet is.
#[derive(Clone)]
pub(crate) struct SheetPlace {
    pub excel: Excel,
    pub book: Rc<dyn Book>,
    pub id: SheetId,
}

/// `Worksheet`
pub(crate) struct SheetObject {
    pub place: SheetPlace,
    connections: Rc<Connections>,
}

impl HostObject for SheetObject {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Worksheet")
    }

    fn is(&self, other: &dyn HostObject) -> bool {
        let own = &self.place;
        (other as &dyn Any)
            .downcast_ref::<Self>()
            .is_some_and(|other| other.place.id == own.id && other.place.book.id() == own.book.id())
    }

    fn connections(&self) -> Option<&Connections> {
        Some(&self.connections)
    }
}

impl SheetLike for SheetObject {
    fn place(&self) -> Outcome<SheetPlace> {
        Ok(self.place.clone())
    }
}

/// The object of a sheet: a `Worksheet`, or a `Chart` for a chart sheet.
pub(crate) fn sheet_object(excel: &Excel, book: &Rc<dyn Book>, id: SheetId) -> Object {
    let kind = excel.read(book, |workbook| workbook.sheet(id).map(|sheet| sheet.kind));
    let place = SheetPlace { excel: excel.clone(), book: book.clone(), id };
    if matches!(kind, Ok(Some(SheetKind::Chart))) {
        return Object::new(crate::charts::Chart::of_sheet(place));
    }
    let connections = excel.connections_of(book.id(), id);
    Object::new(SheetObject { place, connections })
}

/// Which sheets a collection has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SheetsKind {
    All,
    Worksheets,
    Charts,
}

/// `Sheets`, `Worksheets` and `Charts`
pub(crate) struct Sheets {
    pub excel: Excel,
    pub book: Rc<dyn Book>,
    pub kind: SheetsKind,
    /// Some of them: `Sheets(Array("One", "Two"))`.
    pub chosen: Option<Vec<SheetId>>,
}

impl HostObject for Sheets {
    fn class(&self) -> (&'static str, &'static str) {
        let name = match self.kind {
            SheetsKind::All => "Sheets",
            SheetsKind::Worksheets => "Worksheets",
            SheetsKind::Charts => "Charts",
        };
        ("Excel", name)
    }

    fn is_also(&self, class: &str) -> bool {
        class.eq_ignore_ascii_case("Sheets")
    }
}

impl SheetPlace {
    pub fn read<T>(&self, read: impl FnOnce(&Workbook, &Worksheet) -> T) -> Outcome<T> {
        let found = self.excel.read(&self.book, |workbook| workbook.sheet(self.id).map(|sheet| read(workbook, sheet)))?;
        found.ok_or_else(|| Fault::error(424))
    }

    /// The theme of the workbook.
    pub fn theme(&self) -> Outcome<Rc<Theme>> {
        self.book.theme().map_or_else(
            || self.excel.read(&self.book, |workbook| Rc::new(ferroui_spreadsheet_xlsx::theme_of(&Theme::office(), workbook))),
            Ok,
        )
    }

    fn write(&self, change: impl FnOnce(&mut Worksheet)) -> Outcome<()> {
        self.excel.write(&self.book, |workbook| {
            if let Some(sheet) = workbook.sheet_mut(self.id) {
                change(sheet);
            }
            Ok(())
        })
    }

    pub fn range(&self, areas: Vec<RangeRef>) -> Range {
        Range::new(&self.excel, &self.book, self.id, areas)
    }

    pub fn object(&self) -> Object {
        sheet_object(&self.excel, &self.book, self.id)
    }

    /// Shows the sheet, with the events for it.
    pub fn activate(&self, machine: &mut Machine, keeps_group: bool) -> Outcome<()> {
        let (old, visibility) = self.read(|workbook, sheet| (workbook.active_sheet, sheet.visibility))?;
        if visibility != Visibility::Visible {
            return Err(failed("Activate method of Worksheet class failed"));
        }
        self.activate_book(machine)?;
        self.excel.with(&self.book, |document| {
            if !keeps_group && document.workbook().is_grouped() {
                document.group_sheets(&[]);
            }
            document.activate(self.id);
            if !keeps_group {
                document.group_sheets(&[]);
            }
        })?;
        if old != self.id {
            self.excel.raise_for_sheet(machine, (&self.book, old), "Deactivate", &[]);
            self.excel.raise_for_sheet(machine, (&self.book, self.id), "Activate", &[]);
        }
        Ok(())
    }

    /// Shows the sheet, or adds it to the selected ones.
    pub fn select(&self, machine: &mut Machine, replaces: bool) -> Outcome<()> {
        if replaces {
            return self.activate(machine, false);
        }
        self.excel.with(&self.book, |document| {
            let mut group = document.workbook().grouped_sheets();
            group.push(self.id);
            document.group_sheets(&group);
        })
    }

    fn activate_book(&self, _machine: &mut Machine) -> Outcome<()> {
        // Selecting a worksheet of another workbook does not show that workbook.
        Ok(())
    }

    /// The sheet that is so many tabs away.
    fn beside(&self, by: i64) -> Outcome {
        let found = self.read(|workbook, _| {
            let at = i64::try_from(workbook.sheet_position(self.id)?).ok()? + by;
            workbook.sheet_at(usize::try_from(at).ok()?).map(|sheet| sheet.id)
        })?;
        Ok(found.map_or(Value::NOTHING, |id| sheet_object(&self.excel, &self.book, id).into()))
    }

    pub fn rename(&self, name: &str) -> Outcome<()> {
        self.excel.change(&self.book, |workbook| Ok(workbook.rename_sheet(self.id, name)?))
    }
}

/// Where sheets go: `Before` or `After` of the arguments from `at` on. A `None` in the end is the end.
fn target_of(call: &mut Call<'_>, at: usize) -> Outcome<Option<(SheetPlace, Option<SheetId>)>> {
    for (at, is_after) in [(at, false), (at + 1, true)] {
        if !call.has(at) {
            continue;
        }
        let object = call.object(at)?;
        let place = match (object.downcast::<SheetObject>(), object.downcast::<crate::charts::Chart>()) {
            (Some(sheet), _) => sheet.place()?,
            (_, Some(chart)) => chart.place()?,
            _ => return Err(Fault::mismatch()),
        };
        let before = if is_after {
            let id = place.id;
            place
                .read(|workbook, _| workbook.sheet_position(id).and_then(|at| workbook.sheet_at(at + 1)).map(|sheet| sheet.id))?
        } else {
            Some(place.id)
        };
        return Ok(Some((place, before)));
    }
    Ok(None)
}

/// Copies or moves sheets, also to another workbook, or to a new one without a place.
fn carry(call: &mut Call<'_>, excel: &Excel, book: &Rc<dyn Book>, sheets: &[SheetId], is_copy: bool) -> Outcome<()> {
    let target = target_of(call, 0)?;
    if let Some((place, before)) = &target {
        if place.book.id() == book.id() {
            excel.change(book, |workbook| {
                if is_copy {
                    let copies = workbook.copy_sheets(sheets, *before)?;
                    if let Some(first) = copies.first() {
                        workbook.active_sheet = *first;
                        workbook.group_sheets(&[]);
                    }
                } else {
                    workbook.move_sheets(sheets, *before)?;
                }
                Ok(())
            })?;
            return Ok(());
        }
    }
    let source = excel.settled(call.machine, book, Workbook::clone)?;
    let (goal, before) = match target {
        Some((place, before)) => (place.book, before),
        None => (excel.0.host.create_book().map_err(failed)?, None),
    };
    let is_new = before.is_none() && call.count() == 0;
    excel.change(&goal, |workbook| {
        let old: Vec<SheetId> = workbook.sheets().map(|sheet| sheet.id).collect();
        let position = before.and_then(|before| workbook.sheet_position(before)).unwrap_or(usize::MAX);
        if let Some(first) = workbook.import_sheets(&source, sheets, position)?.first() {
            workbook.active_sheet = *first;
        }
        if is_new {
            // The new workbook has nothing but these sheets.
            for id in old {
                workbook.remove_sheet(id)?;
            }
        }
        Ok(())
    })?;
    if !is_copy {
        excel.change(book, |workbook| sheets.iter().try_for_each(|id| Ok(workbook.remove_sheet(*id)?)))?;
    }
    excel.0.host.activate(&*goal);
    Ok(())
}

/// Deletes sheets, after a question where they have something in them.
pub(crate) fn delete(call: &mut Call<'_>, excel: &Excel, book: &Rc<dyn Book>, sheets: Vec<SheetId>) -> Outcome {
    let has_content = excel.read(book, |workbook| {
        sheets.iter().filter_map(|id| workbook.sheet(*id)).any(|sheet| {
            sheet.cells.formatted_range().is_some() || !sheet.drawings.is_empty() || sheet.kind != SheetKind::Worksheet
        })
    })?;
    let (own, home) = (excel.clone(), book.clone());
    let remove = move |machine: &mut Machine| -> Outcome {
        for id in &sheets {
            own.raise_for_sheet(machine, (&home, *id), "BeforeDelete", &[]);
        }
        let before = own.read(&home, |workbook| workbook.active_sheet)?;
        own.change(&home, |workbook| sheets.iter().try_for_each(|id| Ok(workbook.remove_sheet(*id)?)))?;
        let after = own.read(&home, |workbook| workbook.active_sheet)?;
        if before != after {
            own.raise_for_sheet(machine, (&home, after), "Activate", &[]);
        }
        Ok(Value::TRUE)
    };
    if !excel.0.shows_alerts.get() || !has_content {
        return remove(call.machine);
    }
    let remove = Rc::new(remove);
    let question = Question::new(
        "The selected sheets will be deleted for good. Do you want to continue?",
        "Spreadsheet",
        0x31,
        move |button| {
            let remove = remove.clone();
            if button != 1 {
                return Ok(Value::FALSE);
            }
            Err(Fault::after(Vec::new(), move |machine, _| remove(machine)))
        },
    );
    Err(question.ask())
}

impl Sheets {
    pub(crate) fn new(excel: &Excel, book: &Rc<dyn Book>, kind: SheetsKind) -> Self {
        Self { excel: excel.clone(), book: book.clone(), kind, chosen: None }
    }

    fn list(&self) -> Outcome<Vec<SheetId>> {
        self.excel.read(&self.book, |workbook| {
            let is_in = |sheet: &&Worksheet| match self.kind {
                SheetsKind::All => true,
                SheetsKind::Worksheets => sheet.kind == SheetKind::Worksheet,
                SheetsKind::Charts => sheet.kind == SheetKind::Chart,
            };
            let all = workbook.sheets().filter(is_in).map(|sheet| sheet.id);
            match &self.chosen {
                Some(chosen) => all.filter(|id| chosen.contains(id)).collect(),
                None => all.collect(),
            }
        })
    }

    fn named(&self, value: &Value, sheets: &[SheetId]) -> Outcome<SheetId> {
        if let Value::String(name) = value {
            let found = self.excel.read(&self.book, |workbook| workbook.sheet_named(&name.to_str()).map(|sheet| sheet.id))?;
            return found.filter(|id| sheets.contains(id)).ok_or_else(|| Fault::error(9));
        }
        let at = usize::try_from(value.to_i32()?).ok().and_then(|at| at.checked_sub(1));
        at.and_then(|at| sheets.get(at)).copied().ok_or_else(|| Fault::error(9))
    }

    fn item(&self, call: &mut Call<'_>, at: usize) -> Outcome {
        let sheets = self.list()?;
        let value = call.plain(at)?;
        if let Value::Array(names) = &value {
            let chosen = names.iter().map(|name| self.named(&name, &sheets)).collect::<Outcome<Vec<_>>>()?;
            let own = Self { excel: self.excel.clone(), book: self.book.clone(), kind: self.kind, chosen: Some(chosen) };
            return Ok(Object::new(own).into());
        }
        Ok(sheet_object(&self.excel, &self.book, self.named(&value, &sheets)?).into())
    }

    /// `Add([Before], [After], [Count], [Type])`
    fn add(&self, call: &mut Call<'_>) -> Outcome {
        let before = match target_of(call, 0)? {
            Some((_, before)) => before,
            None => Some(self.excel.read(&self.book, |workbook| workbook.active_sheet)?),
        };
        let count = call.long_or(2, 1)?.clamp(1, 255);
        let is_chart = self.kind == SheetsKind::Charts || call.long_or(3, -4167)? == -4109;
        let old = self.excel.read(&self.book, |workbook| workbook.active_sheet)?;
        if is_chart {
            let id = crate::charts::new_chart_sheet(&self.excel, &self.book, before)?;
            let object = sheet_object(&self.excel, &self.book, id);
            self.excel.raise_for_book(call.machine, &self.book, "NewSheet", &[object.clone().into()]);
            return Ok(object.into());
        }
        let made = self.excel.change(&self.book, |workbook| {
            let mut made = Vec::new();
            for _ in 0..count {
                let position = before.and_then(|before| workbook.sheet_position(before)).unwrap_or(usize::MAX);
                let position = position.min(workbook.sheets().len());
                let name = workbook.free_sheet_name("Sheet");
                made.push(workbook.insert_sheet(position, name)?);
            }
            if let Some(last) = made.last() {
                workbook.active_sheet = *last;
                workbook.group_sheets(&[]);
            }
            Ok(made)
        })?;
        let Some(last) = made.last() else { return Err(Fault::error(1004)) };
        for id in &made {
            let object = sheet_object(&self.excel, &self.book, *id).into();
            self.excel.raise_for_book(call.machine, &self.book, "NewSheet", &[object]);
        }
        self.excel.raise_for_sheet(call.machine, (&self.book, old), "Deactivate", &[]);
        self.excel.raise_for_sheet(call.machine, (&self.book, *last), "Activate", &[]);
        Ok(sheet_object(&self.excel, &self.book, *last).into())
    }

    fn select(&self, machine: &mut Machine) -> Outcome<()> {
        let sheets = self.list()?;
        let first = *sheets.first().ok_or_else(|| Fault::error(1004))?;
        SheetPlace { excel: self.excel.clone(), book: self.book.clone(), id: first }.activate(machine, false)?;
        self.excel.with(&self.book, |document| document.group_sheets(&sheets))
    }
}

const ADD: &str = "Add([Before], [After], [Count], [Type]) As Object";
const ADD_2: &str = "Add2([Before], [After], [Count], [NewLayout]) As Object";

fn add_collection(class: &mut ClassBuilder<'_, Sheets>) {
    crate::common(class, |this| &this.excel, |this| this.excel.book_object(&this.book));
    printing::add_to(class, |this| Ok((this.excel.clone(), this.book.clone(), this.list()?, Vec::new())));
    class
        .get("Count As Long", |_, this| Ok(Value::Long(this.list()?.len() as i32)))
        .function(ADD, |call, this| this.add(call))
        .function(ADD_2, |call, this| {
            call.set(3, Value::Missing);
            this.add(call)
        })
        .method("Copy([Before], [After])", |call, this| carry(call, &this.excel, &this.book, &this.list()?, true))
        .method("Move([Before], [After])", |call, this| carry(call, &this.excel, &this.book, &this.list()?, false))
        .function("Delete As Boolean", |call, this| delete(call, &this.excel, &this.book, this.list()?))
        .method("Select([Replace])", |call, this| this.select(call.machine))
        .method("FillAcrossSheets(Range As Range, [Type As XlFillWith])", |call, this| {
            use ferroui_spreadsheet_core::edit::PasteWhat;
            let range = range::range_argument(call, 0, &this.excel)?;
            let what = match call.long_or(1, -4104)? {
                2 => PasteWhat::Formulas,
                -4122 => PasteWhat::Formats,
                _ => PasteWhat::All,
            };
            let (sheets, areas) = (this.list()?, range.areas()?);
            this.excel.change(&this.book, |workbook| {
                let (active, group) = (workbook.active_sheet, workbook.grouped_sheets());
                workbook.active_sheet = range.sheet;
                workbook.group_sheets(&sheets);
                let result = workbook.fill_across_sheets(&areas, what);
                workbook.active_sheet = active;
                workbook.group_sheets(&group);
                result
            })
        })
        .get("Visible As Variant", |_, this| {
            let sheets = this.list()?;
            let states = this.excel.read(&this.book, |workbook| {
                sheets.iter().filter_map(|id| workbook.sheet(*id)).map(|sheet| sheet.visibility).collect::<Vec<_>>()
            })?;
            Ok(format::common_value(states, |state| Value::Long(number_of_visibility(state))))
        })
        .set("Visible(Value)", |call, this| {
            let visibility = visibility_of(call)?;
            let sheets = this.list()?;
            this.excel.change(&this.book, |workbook| sheets.iter().try_for_each(|id| workbook.set_visibility(*id, visibility)))
        })
        .items(|_, this| {
            let (excel, book) = (this.excel.clone(), this.book.clone());
            Ok(listed(this.list()?.into_iter().map(|id| sheet_object(&excel, &book, id).into()).collect()))
        });
}

fn number_of_visibility(visibility: Visibility) -> i32 {
    match visibility {
        Visibility::Visible => -1,
        Visibility::Hidden => 0,
        Visibility::VeryHidden => 2,
    }
}

fn visibility_of(call: &mut Call<'_>) -> Outcome<Visibility> {
    Ok(match call.plain(0)?.to_i32()? {
        0 => Visibility::Hidden,
        2 => Visibility::VeryHidden,
        _ => Visibility::Visible,
    })
}

/// `Worksheet.Tab`
struct Tab(SheetPlace);

impl HostObject for Tab {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Tab")
    }
}

/// `Worksheet.Protection`
struct Protection(SheetPlace);

impl HostObject for Protection {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Protection")
    }
}

/// `Worksheet.Outline`
struct Outline(SheetPlace);

impl HostObject for Outline {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Outline")
    }
}

const PROTECT: &str = "Protect([Password], [DrawingObjects], [Contents], [Scenarios], [UserInterfaceOnly], \
                       [AllowFormattingCells], [AllowFormattingColumns], [AllowFormattingRows], [AllowInsertingColumns], \
                       [AllowInsertingRows], [AllowInsertingHyperlinks], [AllowDeletingColumns], [AllowDeletingRows], \
                       [AllowSorting], [AllowFiltering], [AllowUsingPivotTables])";

/// What worksheets and chart sheets have.
pub(crate) fn add_sheet_members<T: SheetLike>(class: &mut ClassBuilder<'_, T>) {
    fn source<T: SheetLike>(this: &T) -> Outcome<printing::Source> {
        let SheetPlace { excel, book, id } = this.place()?;
        Ok((excel, book, vec![id], Vec::new()))
    }
    printing::add_to(class, source::<T>);
    printing::add_export(class, source::<T>);
    class
        .get("Name As String", |_, this| Ok(Value::text(this.place()?.read(|_, sheet| sheet.name.to_string())?)))
        .set("Name(Value As String)", |call, this| this.place()?.rename(&call.string(0)?))
        .get("CodeName As String", |_, this| {
            Ok(Value::text(this.place()?.read(|_, sheet| sheet.code_name.as_deref().unwrap_or_default().to_owned())?))
        })
        .get("Index As Long", |_, this| {
            let place = this.place()?;
            let at = place.read(|workbook, sheet| workbook.sheet_position(sheet.id))?;
            Ok(Value::Long(at.map_or(0, |at| at as i32 + 1)))
        })
        .get("Next As Object", |_, this| this.place()?.beside(1))
        .get("Previous As Object", |_, this| this.place()?.beside(-1))
        .get("Visible As XlSheetVisibility", |_, this| {
            Ok(Value::Long(number_of_visibility(this.place()?.read(|_, sheet| sheet.visibility)?)))
        })
        .set("Visible(Value As XlSheetVisibility)", |call, this| {
            let (place, visibility) = (this.place()?, visibility_of(call)?);
            place.excel.change(&place.book, |workbook| workbook.set_visibility(place.id, visibility))
        })
        .method("Activate", |call, this| this.place()?.activate(call.machine, true))
        .method("Select([Replace])", |call, this| {
            let replaces = call.flag_or(0, true)?;
            this.place()?.select(call.machine, replaces)
        })
        .method("Copy([Before], [After])", |call, this| {
            let place = this.place()?;
            carry(call, &place.excel, &place.book, &[place.id], true)
        })
        .method("Move([Before], [After])", |call, this| {
            let place = this.place()?;
            carry(call, &place.excel, &place.book, &[place.id], false)
        })
        .function("Delete As Boolean", |call, this| {
            let place = this.place()?;
            delete(call, &place.excel, &place.book, vec![place.id])
        })
        .get("Tab As Tab", |_, this| Ok(Object::new(Tab(this.place()?)).into()))
        .method(PROTECT, |call, this| protect(call, &this.place()?))
        .method("Unprotect([Password])", |call, this| {
            let place = this.place()?;
            let known = place.read(|_, sheet| sheet.protection.password.clone())?;
            check_password(call, 0, &place.excel, known.as_ref())?;
            place.excel.change(&place.book, |workbook| workbook.protect_sheet(place.id, SheetProtection::default()))
        })
        .get("ProtectContents As Boolean", |_, this| {
            Ok(Value::Boolean(this.place()?.read(|_, sheet| sheet.protection.is_enabled)?))
        })
        .get("ProtectDrawingObjects As Boolean", |_, this| {
            let protection = this.place()?.read(|_, sheet| sheet.protection.clone())?;
            Ok(Value::Boolean(protection.is_enabled && !protection.edit_objects))
        })
        .get("ProtectScenarios As Boolean", |_, this| {
            let protection = this.place()?.read(|_, sheet| sheet.protection.clone())?;
            Ok(Value::Boolean(protection.is_enabled && !protection.edit_scenarios))
        })
        .get("ProtectionMode As Boolean", |_, _| Ok(Value::FALSE))
        .get("PageSetup As PageSetup", |_, this| Ok(Object::new(crate::page::PageSetup(this.place()?)).into()))
        .get("Shapes As Shapes", |_, this| Ok(Object::new(crate::shapes::Shapes(this.place()?)).into()));
}

/// An error unless the password of an argument is the known one.
pub(crate) fn check_password(
    call: &mut Call<'_>,
    at: usize,
    excel: &Excel,
    known: Option<&ferroui_spreadsheet_core::worksheet::PasswordHash>,
) -> Outcome<()> {
    let Some(known) = known else { return Ok(()) };
    let given = call.optional_text(at)?.map(|text| text.to_str()).unwrap_or_default();
    if excel.0.host.is_password(known, &given) {
        return Ok(());
    }
    Err(failed("The password you supplied is not correct. Verify that the CAPS LOCK key is off and be sure to use the correct capitalization."))
}

fn protect(call: &mut Call<'_>, place: &SheetPlace) -> Outcome<()> {
    let password = call.optional_text(0)?.map(|text| text.to_str()).filter(|text| !text.is_empty());
    let password = match password {
        Some(password) => {
            let hash = place.excel.0.host.password_hash(&password);
            Some(hash.ok_or_else(|| failed("A password is not possible here."))?)
        }
        None => None,
    };
    let old = place.read(|_, sheet| sheet.protection.clone())?;
    let protection = SheetProtection {
        is_enabled: call.flag_or(2, true)?,
        select_locked_cells: old.select_locked_cells,
        select_unlocked_cells: old.select_unlocked_cells,
        edit_objects: !call.flag_or(1, true)?,
        edit_scenarios: !call.flag_or(3, true)?,
        format_cells: call.flag_or(5, false)?,
        format_columns: call.flag_or(6, false)?,
        format_rows: call.flag_or(7, false)?,
        insert_columns: call.flag_or(8, false)?,
        insert_rows: call.flag_or(9, false)?,
        insert_hyperlinks: call.flag_or(10, false)?,
        delete_columns: call.flag_or(11, false)?,
        delete_rows: call.flag_or(12, false)?,
        sort: call.flag_or(13, false)?,
        auto_filter: call.flag_or(14, false)?,
        pivot_tables: call.flag_or(15, false)?,
        password,
    };
    place.excel.change(&place.book, |workbook| workbook.protect_sheet(place.id, protection))
}

fn add_cells(class: &mut ClassBuilder<'_, SheetObject>) {
    class
        .get("Cells([RowIndex], [ColumnIndex]) As Range", |call, this| {
            let all = this.place.range(vec![RangeRef::ALL]);
            Ok(Object::new(if call.has(0) { all.item(call, 0)? } else { all }).into())
        })
        .get("Range(Cell1, [Cell2]) As Range", |call, this| {
            let place = &this.place;
            Ok(Object::new(range::cells_of(call, 0, &place.excel, &place.book, place.id)?).into())
        })
        .get("Rows([RowIndex]) As Range", |call, this| {
            let rows = this.place.range(vec![RangeRef::ALL]).whole(true)?;
            Ok(Object::new(if call.has(0) { rows.item(call, 0)? } else { rows }).into())
        })
        .get("Columns([ColumnIndex]) As Range", |call, this| {
            let columns = this.place.range(vec![RangeRef::ALL]).whole(false)?;
            Ok(Object::new(if call.has(0) { columns.item(call, 0)? } else { columns }).into())
        })
        .get("UsedRange As Range", |_, this| {
            let used = this.place.read(|_, sheet| sheet.cells.formatted_range())?;
            Ok(Object::new(this.place.range(vec![used.unwrap_or(RangeRef::cell(CellRef::new(0, 0)))])).into())
        })
        .get("CircularReference As Range", |_, this| {
            let place = &this.place;
            let cycles = place.excel.with(&place.book, |document| document.cycles.clone())?;
            let found = cycles.iter().find(|(sheet, _)| *sheet == place.id);
            Ok(found.map_or(Value::NOTHING, |(_, cell)| Object::new(place.range(vec![RangeRef::cell(*cell)])).into()))
        })
        .function("Evaluate(Name) As Variant", |call, this| {
            let place = &this.place;
            let text = call.string(0)?;
            evaluate(call.machine, &place.excel, &place.book, place.id, &text)
        })
        .method("Calculate", |call, this| {
            let place = &this.place;
            place.excel.calculate(call.machine, &place.book, |document| document.calculate())?;
            place.excel.raise_for_sheet(call.machine, (&place.book, place.id), "Calculate", &[]);
            Ok(())
        })
        .method("Paste([Destination], [Link])", |call, this| {
            let place = &this.place;
            let selects = !call.has(0);
            let target = if call.has(0) {
                range::range_argument(call, 0, &place.excel)?
            } else {
                range::selection_of(&place.excel, &place.book, place.id)?
            };
            if crate::shapes::paste(place, &target)? {
                return Ok(());
            }
            let is_linked = call.flag_or(1, false)?;
            range::paste_marked(call.machine, &target, is_linked, selects)
        })
        .method(PASTE_SPECIAL, |call, this| {
            let place = &this.place;
            let target = range::selection_of(&place.excel, &place.book, place.id)?;
            let is_linked = call.flag_or(1, false)?;
            range::paste_marked(call.machine, &target, is_linked, true)
        })
        .get("StandardWidth As Double", |_, this| {
            let digit = this.place.book.digit_width();
            Ok(Value::Double(digit.shown_width(this.place.read(|_, sheet| sheet.columns.default_size)?)))
        })
        .set("StandardWidth(Value As Double)", |call, this| {
            let size = this.place.book.digit_width().width_of_shown(call.number(0)?);
            this.place.write(|sheet| std::sync::Arc::make_mut(&mut sheet.columns).default_size = size)
        })
        .get("StandardHeight As Double", |_, this| Ok(Value::Double(this.place.read(|_, sheet| sheet.rows.default_size)?)))
        .get("Type As XlSheetType", |_, _| Ok(Value::Long(-4167)))
        .get("ScrollArea As String", |_, _| Ok(Value::text("")))
        .set("ScrollArea(Value As String)", |_, _| Ok(()));
}

const PASTE_SPECIAL: &str = "PasteSpecial([Format], [Link], [DisplayAsIcon], [IconFileName], [IconIndex], [IconLabel], \
                             [NoHTMLFormatting])";

/// What a text results in: cells, a value, or an error as a value.
pub(crate) fn evaluate(machine: &mut Machine, excel: &Excel, book: &Rc<dyn Book>, sheet: SheetId, text: &str) -> Outcome {
    if let Ok(Some((sheet, areas))) = reference::cells_named(excel, book, sheet, text.trim_start_matches('=')) {
        return Ok(excel.range_object(book, sheet, areas).into());
    }
    excel.settled(machine, book, |_| ())?;
    Ok(crate::values::result(&reference::evaluate(excel, book, sheet, text)?))
}

const SAVE_AS: &str = "SaveAs(Filename As String, [FileFormat], [Password], [WriteResPassword], [ReadOnlyRecommended], \
                       [CreateBackup], [AddToMru], [TextCodepage], [TextVisualLayout], [Local])";

fn add_lists(class: &mut ClassBuilder<'_, SheetObject>) {
    use crate::comments::{Comments, Hyperlinks};
    class
        .get("Names As Names", |_, this| {
            let place = &this.place;
            let names = crate::names::Names { excel: place.excel.clone(), book: place.book.clone(), sheet: Some(place.id) };
            Ok(Object::new(names).into())
        })
        .get("Comments As Comments", |_, this| {
            let SheetPlace { excel, book, id } = this.place.clone();
            Ok(Object::new(Comments { excel, book, sheet: id, is_threaded: false }).into())
        })
        .get("CommentsThreaded As CommentsThreaded", |_, this| {
            let SheetPlace { excel, book, id } = this.place.clone();
            Ok(Object::new(Comments { excel, book, sheet: id, is_threaded: true }).into())
        })
        .get("Hyperlinks As Hyperlinks", |_, this| {
            Ok(Object::new(Hyperlinks { range: this.place.range(vec![RangeRef::ALL]), is_sheet: true }).into())
        })
        .get("Protection As Protection", |_, this| Ok(Object::new(Protection(this.place.clone())).into()))
        .get("Outline As Outline", |_, this| Ok(Object::new(Outline(this.place.clone())).into()))
        .get("DisplayRightToLeft As Boolean", |_, this| Ok(Value::Boolean(this.place.read(|_, sheet| sheet.view.right_to_left)?)))
        .set("DisplayRightToLeft(Value As Boolean)", |call, this| {
            let (place, is_set) = (&this.place, call.flag(0)?);
            place.excel.with(&place.book, |document| {
                document.change_view(place.id, |view| view.right_to_left = is_set);
            })
        })
        .method(SAVE_AS, |call, this| {
            let book = this.place.excel.book_object(&this.place.book);
            let arguments: Vec<Value> = (0..5).map(|at| call.argument(at).clone()).collect();
            call.machine.invoke(&book, "saveas", CallKind::Method, &arguments).map(drop)
        })
        .method("ClearArrows", |_, this| {
            this.place.book.mark(this.place.id, Mark::NoArrows);
            Ok(())
        })
        .method("CircleInvalid", |call, this| {
            this.place.excel.settled(call.machine, &this.place.book, |_| ())?;
            this.place.book.mark(this.place.id, Mark::InvalidCells);
            Ok(())
        })
        .method("ClearCircles", |_, this| {
            this.place.book.mark(this.place.id, Mark::NoCircles);
            Ok(())
        });
    crate::lists::add_to_sheet(class);
    crate::page::add_to_sheet(class);
    crate::charts::add_to_sheet(class);
    crate::shapes::add_to_sheet(class);
    crate::pivots::add_to_sheet(class);
    crate::analysis::add_to_sheet(class);
    crate::extras::add_to_sheet(class);
}

/// The events of worksheets. Those of workbooks and of the application have the sheet before the
/// other arguments.
const EVENTS: [&str; 12] = [
    "Activate",
    "BeforeDelete",
    "BeforeDoubleClick(Target As Range, Cancel As Boolean)",
    "BeforeRightClick(Target As Range, Cancel As Boolean)",
    "Calculate",
    "Change(Target As Range)",
    "Deactivate",
    "FollowHyperlink(Target As Hyperlink)",
    "PivotTableAfterValueChange(TargetPivotTable As PivotTable, TargetRange As Range)",
    "PivotTableUpdate(Target As PivotTable)",
    "SelectionChange(Target As Range)",
    "TableUpdate(Target As Object)",
];

pub(crate) fn add(library: &mut Library) {
    for name in ["Sheets", "Worksheets", "Charts"] {
        library.class::<Sheets>(name, |class| {
            add_collection(class);
            match name {
                "Worksheets" => class.get("Item(Index) As Worksheet", |call, this| this.item(call, 0)),
                "Charts" => class.get("Item(Index) As Chart", |call, this| this.item(call, 0)),
                _ => class.get("Item(Index) As Object", |call, this| this.item(call, 0)),
            }
            .is_default();
        });
    }
    library.class::<SheetObject>("Worksheet", |class| {
        crate::common(class, |this| &this.place.excel, |this| this.place.excel.book_object(&this.place.book));
        add_sheet_members(class);
        add_cells(class);
        add_lists(class);
        for event in EVENTS {
            class.event(event);
        }
    });
    library.class::<Tab>("Tab", |class| {
        crate::common(class, |this| &this.0.excel, |this| this.0.object());
        class
            .get("Color As Variant", |_, this| {
                let color = this.0.read(|workbook, sheet| sheet.tab_color.and_then(|color| workbook.palette.resolve(color)))?;
                Ok(color.map_or(Value::FALSE, |color| Value::Double(f64::from(format::color_number(color)))))
            })
            .set("Color(Value)", |call, this| {
                let color = match call.plain(0)? {
                    Value::Boolean(false) => None,
                    _ => Some(format::color_argument(call, 0)?),
                };
                this.0.write(|sheet| sheet.tab_color = color)
            })
            .get("ColorIndex As XlColorIndex", |_, this| {
                let color = this.0.read(|_, sheet| sheet.tab_color)?;
                Ok(Value::Long(match color {
                    Some(Color::Indexed { index, .. }) if index >= 8 => i32::from(index) - 7,
                    Some(_) => format::AUTOMATIC,
                    None => format::NONE,
                }))
            })
            .set("ColorIndex(Value As XlColorIndex)", |call, this| {
                let color = format::color_of_index(call.long(0)?)?;
                this.0.write(|sheet| sheet.tab_color = color)
            })
            .get("ThemeColor As Variant", |_, this| {
                let color = this.0.read(|_, sheet| sheet.tab_color)?;
                Ok(match color {
                    Some(Color::Theme { index, .. }) => Value::Long(i32::from(index) + 1),
                    _ => Value::Long(format::NONE),
                })
            })
            .set("ThemeColor(Value)", |call, this| {
                let color = format::theme_color(call.long(0)?)?;
                this.0.write(|sheet| sheet.tab_color = Some(color))
            })
            .set("TintAndShade(Value)", |call, this| {
                let by = call.number(0)?;
                this.0.write(|sheet| sheet.tab_color = sheet.tab_color.map(|color| format::with_tint(color, by)))
            });
    });
    library.class::<Protection>("Protection", |class| {
        fn flag(this: &Protection, read: impl FnOnce(&SheetProtection) -> bool) -> Outcome {
            Ok(Value::Boolean(this.0.read(|_, sheet| read(&sheet.protection))?))
        }
        class
            .get("AllowFormattingCells As Boolean", |_, this| flag(this, |own| own.format_cells))
            .get("AllowFormattingColumns As Boolean", |_, this| flag(this, |own| own.format_columns))
            .get("AllowFormattingRows As Boolean", |_, this| flag(this, |own| own.format_rows))
            .get("AllowInsertingColumns As Boolean", |_, this| flag(this, |own| own.insert_columns))
            .get("AllowInsertingRows As Boolean", |_, this| flag(this, |own| own.insert_rows))
            .get("AllowInsertingHyperlinks As Boolean", |_, this| flag(this, |own| own.insert_hyperlinks))
            .get("AllowDeletingColumns As Boolean", |_, this| flag(this, |own| own.delete_columns))
            .get("AllowDeletingRows As Boolean", |_, this| flag(this, |own| own.delete_rows))
            .get("AllowSorting As Boolean", |_, this| flag(this, |own| own.sort))
            .get("AllowFiltering As Boolean", |_, this| flag(this, |own| own.auto_filter))
            .get("AllowUsingPivotTables As Boolean", |_, this| flag(this, |own| own.pivot_tables));
    });
    library.class::<Outline>("Outline", |class| {
        crate::common(class, |this| &this.0.excel, |this| this.0.object());
        class
            .function("ShowLevels([RowLevels], [ColumnLevels]) As Variant", |call, this| {
                let mut level = |at: usize| -> Outcome<Option<u8>> {
                    let level = call.long_or(at, 0)?;
                    Ok(u8::try_from(level).ok().filter(|level| (1..=8).contains(level)))
                };
                let (rows, columns) = (level(0)?, level(1)?);
                this.0.excel.change(&this.0.book, |workbook| {
                    if let Some(level) = rows {
                        workbook.show_outline_level(this.0.id, true, level)?;
                    }
                    match columns {
                        Some(level) => workbook.show_outline_level(this.0.id, false, level),
                        None => Ok(()),
                    }
                })?;
                Ok(Value::TRUE)
            })
            .get("SummaryRow As XlSummaryRow", |_, this| Ok(Value::Long(i32::from(this.0.read(|_, sheet| sheet.summary_below)?))))
            .set("SummaryRow(Value As XlSummaryRow)", |call, this| {
                let is_below = call.long(0)? != 0;
                this.0.write(|sheet| sheet.summary_below = is_below)
            })
            .get("SummaryColumn As XlSummaryColumn", |_, this| {
                Ok(Value::Long(if this.0.read(|_, sheet| sheet.summary_right)? { -4152 } else { -4131 }))
            })
            .set("SummaryColumn(Value As XlSummaryColumn)", |call, this| {
                let is_right = call.long(0)? != -4131;
                this.0.write(|sheet| sheet.summary_right = is_right)
            })
            .get("AutomaticStyles As Boolean", |_, _| Ok(Value::FALSE))
            .set("AutomaticStyles(Value As Boolean)", |_, _| Ok(()));
    });
}
