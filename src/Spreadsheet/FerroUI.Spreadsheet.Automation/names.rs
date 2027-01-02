//! Names of cells and formulas: `Names` and `Name`.

use crate::excel::failed;
use crate::range::Range;
use crate::{listed, place_of, reference, Book, Excel};
use ferroui_spreadsheet_core::calc::areas_of;
use ferroui_spreadsheet_core::formula::r1c1_to_a1;
use ferroui_spreadsheet_core::{CellRef, DefinedName, Expression, SheetId, Workbook};
use ferroui_visualbasic_runtime::{Call, Fault, HostObject, Library, Object, Outcome, Value};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

/// `Names`: those of the workbook, or of one worksheet.
pub(crate) struct Names {
    pub excel: Excel,
    pub book: Rc<dyn Book>,
    pub sheet: Option<SheetId>,
}

impl HostObject for Names {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Names")
    }
}

/// `Name`
pub(crate) struct Name {
    excel: Excel,
    book: Rc<dyn Book>,
    name: RefCell<Arc<str>>,
    scope: Option<SheetId>,
}

impl HostObject for Name {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Name")
    }
}

/// What a name is called: `Sheet1!Total` for one of a worksheet, and `Print_Area` for a built-in one.
fn shown(workbook: &Workbook, name: &DefinedName) -> String {
    match name.sheet.and_then(|sheet| workbook.sheet(sheet)) {
        Some(sheet) => {
            let is_plain = sheet.name.chars().all(|sign| sign.is_alphanumeric() || sign == '_');
            let sheet = if is_plain { sheet.name.to_string() } else { format!("'{}'", sheet.name.replace('\'', "''")) };
            format!("{sheet}!{}", name.shown_name())
        }
        None => name.shown_name().to_owned(),
    }
}

/// The name without that of a worksheet, and the worksheet it is for.
fn parted(workbook: &Workbook, text: &str) -> Outcome<(String, Option<SheetId>)> {
    let Some((sheet, name)) = text.rsplit_once('!') else { return Ok((text.to_owned(), None)) };
    let sheet = sheet.trim_matches('\'').replace("''", "'");
    let found = workbook.sheet_named(&sheet).ok_or_else(|| failed("The name refers to a worksheet that isn't there."))?;
    Ok((name.to_owned(), Some(found.id)))
}

/// The name as the workbook keeps it.
fn kept(name: &str) -> Arc<str> {
    match name.to_lowercase().as_str() {
        "print_area" => ferroui_spreadsheet_core::workbook::PRINT_AREA.into(),
        "print_titles" => ferroui_spreadsheet_core::workbook::PRINT_TITLES.into(),
        _ => name.into(),
    }
}

/// Gives cells a name: `Range.Name = "Total"`.
pub(crate) fn name_cells(range: &Range, text: &str) -> Outcome<()> {
    let (areas, sheet) = (range.areas()?, range.sheet);
    let (name, scope) = range.read(|workbook| parted(workbook, text))??;
    range.excel.change(&range.book, |workbook| {
        let references = areas.iter().filter_map(|area| workbook.absolute_reference(sheet, *area)).map(Expression::Reference);
        let union = |one, other| {
            let operator = ferroui_spreadsheet_core::formula::BinaryOperator::Union;
            Expression::Binary(operator, Box::new(one), Box::new(other))
        };
        let Some(expression) = references.reduce(union) else { return Ok(()) };
        let name =
            DefinedName { name: kept(&name), sheet: scope, expression: Arc::new(expression), comment: None, is_hidden: false };
        Ok(workbook.set_name(name)?)
    })
}

/// A name, its sheet where it belongs to one, and how it is shown.
type Listed = (Arc<str>, Option<SheetId>, String);

impl Names {
    fn list(&self) -> Outcome<Vec<Listed>> {
        self.excel.read(&self.book, |workbook| {
            let names = workbook.names.iter().filter(|name| self.sheet.is_none() || name.sheet == self.sheet);
            let mut names: Vec<_> = names.map(|name| (name.name.clone(), name.sheet, shown(workbook, name))).collect();
            names.sort_by_key(|(_, _, shown)| shown.to_lowercase());
            names
        })
    }

    fn object(&self, name: &Listed) -> Value {
        Object::new(Name::new(&self.excel, &self.book, name.0.clone(), name.1)).into()
    }

    fn item(&self, call: &mut Call<'_>, at: usize) -> Outcome {
        let names = self.list()?;
        let text = call.plain(at)?;
        if let Value::String(text) = &text {
            // `Names("Total")` also finds the name of a worksheet.
            let wanted = text.to_str().to_lowercase();
            let is_it = |name: &&(Arc<str>, Option<SheetId>, String)| {
                name.2.to_lowercase() == wanted || name.2.rsplit('!').next().is_some_and(|own| own.to_lowercase() == wanted)
            };
            let exact = names.iter().find(|name| name.2.to_lowercase() == wanted);
            return exact.or_else(|| names.iter().find(is_it)).map(|name| self.object(name)).ok_or_else(|| Fault::error(1004));
        }
        let at = place_of(call, at, names.len(), |_| String::new())?;
        Ok(self.object(&names[at]))
    }

    fn add(&self, call: &mut Call<'_>) -> Outcome {
        let text = if call.has(0) { call.string(0)? } else { call.string(6)? };
        let formula = |call: &mut Call<'_>| -> Outcome<(Expression, SheetId)> {
            let active = self.excel.read(&self.book, |workbook| self.sheet.unwrap_or(workbook.active_sheet))?;
            let at = [1, 7, 9, 10].into_iter().find(|at| call.has(*at)).ok_or_else(Fault::argument)?;
            if let Value::Object(Some(object)) = call.argument(at) {
                if let Some(range) = object.downcast::<Range>() {
                    let (area, sheet) = (range.only()?, range.sheet);
                    let reference = self.excel.read(&self.book, |workbook| workbook.absolute_reference(sheet, area))?;
                    return Ok((Expression::Reference(reference.ok_or_else(Fault::argument)?), active));
                }
            }
            let text = call.string(at)?;
            let text = if at >= 9 { r1c1_to_a1(&text, CellRef::new(0, 0)) } else { text };
            Ok((reference::rule_formula(&text)?, active))
        };
        let (expression, active) = formula(call)?;
        let (name, scope) = self.excel.read(&self.book, |workbook| parted(workbook, &text))??;
        let (scope, is_hidden) = (scope.or(self.sheet), !call.flag_or(2, true)?);
        let name = kept(&name);
        self.excel.change(&self.book, |workbook| {
            let expression = Arc::new(workbook.with_sheets(&expression, active));
            let name = DefinedName { name: name.clone(), sheet: scope, expression, comment: None, is_hidden };
            Ok(workbook.set_name(name)?)
        })?;
        Ok(Object::new(Name::new(&self.excel, &self.book, name, scope)).into())
    }
}

impl Name {
    pub(crate) fn new(excel: &Excel, book: &Rc<dyn Book>, name: Arc<str>, scope: Option<SheetId>) -> Self {
        Self { excel: excel.clone(), book: book.clone(), name: RefCell::new(name), scope }
    }

    fn with<T>(&self, read: impl FnOnce(&Workbook, &DefinedName) -> T) -> Outcome<T> {
        let name = self.name.borrow().clone();
        let found = self.excel.read(&self.book, |workbook| {
            let own = workbook.names.iter().find(|own| own.name == name && own.sheet == self.scope)?;
            Some(read(workbook, own))
        })?;
        found.ok_or_else(|| Fault::error(424))
    }

    fn change(&self, change: impl FnOnce(&mut DefinedName)) -> Outcome<()> {
        let mut new = self.with(|_, name| name.clone())?;
        change(&mut new);
        let (old, renamed) = (self.name.borrow().clone(), new.name.clone());
        self.excel.change(&self.book, |workbook| Ok(workbook.change_name(&old, self.scope, new)?))?;
        *self.name.borrow_mut() = renamed;
        Ok(())
    }

    /// The cells that the name stands for.
    pub(crate) fn range(&self) -> Outcome<Range> {
        let environment = reference::environment_of(&self.excel, &self.book)?;
        let areas = self.with(|workbook, name| {
            areas_of(workbook, &environment, &name.expression, self.scope.unwrap_or(workbook.active_sheet))
        })?;
        let areas = areas.filter(|areas| !areas.is_empty()).ok_or_else(crate::range::undefined)?;
        let sheet = areas[0].sheet;
        let ranges = areas.iter().filter(|area| area.sheet == sheet).map(|area| area.range).collect();
        Ok(Range::new(&self.excel, &self.book, sheet, ranges))
    }

    fn refers_to(&self, is_r1c1: bool) -> Outcome {
        let from = CellRef::new(0, 0);
        let text = self.with(|_, name| if is_r1c1 { name.expression.to_r1c1(from) } else { name.expression.to_string() })?;
        Ok(Value::text(format!("={text}")))
    }

    fn set_formula(&self, text: &str) -> Outcome<()> {
        let expression = reference::rule_formula(text)?;
        let expression = self.excel.read(&self.book, |workbook| workbook.with_sheets(&expression, workbook.active_sheet))?;
        self.change(|name| name.expression = Arc::new(expression))
    }
}

const ADD: &str = "Add([Name], [RefersTo], [Visible], [MacroType], [ShortcutKey], [Category], [NameLocal], \
                   [RefersToLocal], [CategoryLocal], [RefersToR1C1], [RefersToR1C1Local]) As Name";

pub(crate) fn add(library: &mut Library) {
    library.class::<Names>("Names", |class| {
        crate::common(
            class,
            |this| &this.excel,
            |this| match this.sheet {
                Some(sheet) => this.excel.sheet_object(&this.book, sheet),
                None => this.excel.book_object(&this.book),
            },
        );
        class
            .get("Count As Long", |_, this| Ok(Value::Long(this.list()?.len() as i32)))
            .function("Item([Index], [IndexLocal], [RefersTo]) As Name", |call, this| this.item(call, 0))
            .is_default()
            .function(ADD, |call, this| this.add(call))
            .items(|_, this| {
                let names = this.list()?;
                Ok(listed(names.iter().map(|name| this.object(name)).collect()))
            });
    });
    library.class::<Name>("Name", |class| {
        crate::common(
            class,
            |this| &this.excel,
            |this| match this.scope {
                Some(sheet) => this.excel.sheet_object(&this.book, sheet),
                None => this.excel.book_object(&this.book),
            },
        );
        class
            .get("_Default As String", |_, this| this.refers_to(false))
            .is_default()
            .get("Name As String", |_, this| Ok(Value::text(this.with(shown)?)))
            .set("Name(Value As String)", |call, this| {
                let (name, _) = this.excel.read(&this.book, |workbook| parted(workbook, &call.string(0)?))??;
                this.change(|own| own.name = name.into())
            })
            .get("NameLocal As String", |_, this| Ok(Value::text(this.with(shown)?)))
            .get("Index As Long", |_, this| {
                let names = Names { excel: this.excel.clone(), book: this.book.clone(), sheet: None }.list()?;
                let name = this.name.borrow();
                let at = names.iter().position(|own| own.0 == *name && own.1 == this.scope);
                Ok(Value::Long(at.map_or(0, |at| at as i32 + 1)))
            })
            .get("RefersTo As Variant", |_, this| this.refers_to(false))
            .set("RefersTo(Value)", |call, this| this.set_formula(&call.string(0)?))
            .get("RefersToLocal As Variant", |_, this| this.refers_to(false))
            .set("RefersToLocal(Value)", |call, this| this.set_formula(&call.string(0)?))
            .get("RefersToR1C1 As Variant", |_, this| this.refers_to(true))
            .set("RefersToR1C1(Value)", |call, this| this.set_formula(&r1c1_to_a1(&call.string(0)?, CellRef::new(0, 0))))
            .get("Value As String", |_, this| this.refers_to(false))
            .set("Value(Value As String)", |call, this| this.set_formula(&call.string(0)?))
            .get("RefersToRange As Range", |_, this| Ok(Object::new(this.range()?).into()))
            .get("Visible As Boolean", |_, this| Ok(Value::Boolean(this.with(|_, name| !name.is_hidden)?)))
            .set("Visible(Value As Boolean)", |call, this| {
                let is_hidden = !call.flag(0)?;
                this.change(|name| name.is_hidden = is_hidden)
            })
            .get("Comment As String", |_, this| {
                Ok(Value::text(this.with(|_, name| name.comment.as_deref().unwrap_or_default().to_owned())?))
            })
            .set("Comment(Value As String)", |call, this| {
                let text = call.string(0)?;
                this.change(|name| name.comment = (!text.is_empty()).then(|| text.into()))
            })
            .method("Delete", |_, this| {
                let name = this.name.borrow().clone();
                this.excel.change(&this.book, |workbook| {
                    workbook.remove_name(&name, this.scope);
                    Ok(())
                })
            });
    });
}
