//! Sparklines, scenarios, and what the error checking says about a cell.

mod scenarios;
mod sparklines;

use crate::excel::failed;
use crate::range::Range;
use crate::reference::{cells_named, environment_of};
use crate::sheets::SheetObject;
use ferroui_spreadsheet_core::problems::{Problem, ProblemFinder, ProblemSet};
use ferroui_spreadsheet_core::ErrorKind;
use ferroui_spreadsheet_core::{RangeRef, SheetId};
use ferroui_visualbasic_runtime::{Call, ClassBuilder, Fault, HostObject, Library, Object, Outcome, Value};

/// The cells of a worksheet that a text names.
fn cells_of_text(range: &Range, text: &str) -> Outcome<(SheetId, Vec<RangeRef>)> {
    let found = cells_named(&range.excel, &range.book, range.sheet, text.trim().trim_start_matches('='))?;
    found.ok_or_else(|| failed("The reference is not valid."))
}

// ---- Errors ----

/// `Range.Errors`
struct Errors(Range);

/// `Error`: one of the checks for a cell.
struct Check {
    range: Range,
    problem: Problem,
}

impl HostObject for Errors {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Errors")
    }
}

impl HostObject for Check {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Error")
    }
}

/// The checks by the numbers of `XlErrorChecks`.
const CHECKS: [Problem; 9] = [
    Problem::Error(ErrorKind::Value),
    Problem::TextYear,
    Problem::NumberAsText,
    Problem::InconsistentFormula,
    Problem::OmittedCells,
    Problem::UnlockedFormula,
    Problem::EmptyReference,
    Problem::InvalidValue,
    Problem::InconsistentColumn,
];

impl Errors {
    fn item(&self, call: &mut Call<'_>) -> Outcome {
        let place = usize::try_from(call.long(0)?).ok().and_then(|number| number.checked_sub(1));
        let problem = place.and_then(|place| CHECKS.get(place)).copied().ok_or_else(Fault::argument)?;
        Ok(Object::new(Check { range: self.0.clone(), problem }).into())
    }
}

impl Check {
    fn is_found(&self, call: &mut Call<'_>) -> Outcome<bool> {
        self.range.excel.settled(call.machine, &self.range.book, |_| ())?;
        let (cell, environment) = (self.range.corner()?, environment_of(&self.range.excel, &self.range.book)?);
        let only = ProblemSet::NONE.with(self.problem, true);
        self.range.read_sheet(|workbook, sheet| ProblemFinder::new(workbook, sheet, &environment, only).problem(cell).is_some())
    }

    fn is_ignored(&self) -> Outcome<bool> {
        let cell = self.range.corner()?;
        self.range.read_sheet(|_, sheet| {
            let mut known = sheet.ignored_problems.iter().filter(|own| own.ranges.iter().any(|range| range.contains(cell)));
            known.any(|own| own.problems.contains(self.problem))
        })
    }

    fn ignore(&self) -> Outcome<()> {
        let (areas, sheet) = (self.range.areas()?, self.range.sheet);
        self.range.excel.write(&self.range.book, |workbook| workbook.ignore_problem(sheet, &areas, self.problem))
    }
}

pub(crate) fn add_to_range(class: &mut ClassBuilder<'_, Range>) {
    class.get("Errors As Errors", |_, this| Ok(Object::new(Errors(this.clone())).into()));
    sparklines::add_to_range(class);
}

pub(crate) fn add_to_sheet(class: &mut ClassBuilder<'_, SheetObject>) {
    scenarios::add_to_sheet(class);
}

pub(crate) fn add(library: &mut Library) {
    library.class::<Errors>("Errors", |class| {
        crate::common(class, |this| &this.0.excel, |this| Object::new(this.0.clone()));
        class.get("Item(Index As XlErrorChecks) As Error", |call, this| this.item(call)).is_default();
    });
    library.class::<Check>("Error", |class| {
        crate::common(class, |this| &this.range.excel, |this| Object::new(this.range.clone()));
        class
            .get("Value As Boolean", |call, this| Ok(Value::Boolean(this.is_found(call)?)))
            .is_default()
            .get("Ignore As Boolean", |_, this| Ok(Value::Boolean(this.is_ignored()?)))
            .set("Ignore(Value As Boolean)", |call, this| if call.flag(0)? { this.ignore() } else { Ok(()) });
    });
    sparklines::add(library);
    scenarios::add(library);
}
