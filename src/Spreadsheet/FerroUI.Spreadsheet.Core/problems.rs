//! What looks like a mistake in cells: the green corners of Excel.

use crate::address::{CellRef, RangeRef};
use crate::calc::CalculationEnvironment;
use crate::formula::{Area, Expression, Formula, Reference};
use crate::input::parse_number;
use crate::store::{CellView, ValueView};
use crate::validation::ValidationKind;
use crate::value::ErrorKind;
use crate::workbook::Workbook;
use crate::worksheet::Worksheet;
use std::ops::{BitOr, BitOrAssign};
use std::sync::Arc;

/// A kind of likely mistake.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Problem {
    /// A formula results in an error.
    Error(ErrorKind),
    /// A date is a text with a year of two digits.
    TextYear,
    /// A number is a text.
    NumberAsText,
    /// The formulas on both sides are the same, and this is another one.
    InconsistentFormula,
    /// The range of a formula ends before the numbers next to it do.
    OmittedCells,
    /// A cell with a formula is not locked.
    UnlockedFormula,
    /// A formula refers to empty cells.
    EmptyReference,
    /// A cell of a table does not have the formula of its column.
    InconsistentColumn,
    /// A value of a table breaks the rules for its cell.
    InvalidValue,
}

impl Problem {
    /// The rules in the order of the options of Excel.
    pub const RULES: [Self; 9] = [
        Self::Error(ErrorKind::Value),
        Self::InconsistentColumn,
        Self::TextYear,
        Self::NumberAsText,
        Self::InconsistentFormula,
        Self::OmittedCells,
        Self::UnlockedFormula,
        Self::EmptyReference,
        Self::InvalidValue,
    ];

    const fn bit(self) -> u16 {
        1 << match self {
            Self::Error(_) => 0,
            Self::TextYear => 1,
            Self::NumberAsText => 2,
            Self::InconsistentFormula => 3,
            Self::OmittedCells => 4,
            Self::UnlockedFormula => 5,
            Self::EmptyReference => 6,
            Self::InconsistentColumn => 7,
            Self::InvalidValue => 8,
        }
    }

    /// The name of the mistake, as the menu of the cell shows it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Error(error) => match error {
                ErrorKind::DivisionByZero => "Divide by Zero Error",
                ErrorKind::NotAvailable => "Value Not Available Error",
                ErrorKind::Name => "Invalid Name Error",
                ErrorKind::Null => "Null Error",
                ErrorKind::Number => "Number Error",
                ErrorKind::Reference => "Invalid Cell Reference Error",
                ErrorKind::Value => "Error in Value",
                ErrorKind::Spill => "Spill Range Isn't Blank",
                _ => "Error in Calculation",
            },
            Self::TextYear => "Text Date with 2-Digit Year",
            Self::NumberAsText => "Number Stored as Text",
            Self::InconsistentFormula => "Inconsistent Formula",
            Self::OmittedCells => "Formula Omits Adjacent Cells",
            Self::UnlockedFormula => "Unprotected Formula",
            Self::EmptyReference => "Formula Refers to Empty Cells",
            Self::InconsistentColumn => "Inconsistent Calculated Column Formula",
            Self::InvalidValue => "Data Validation Error",
        }
    }

    /// What is wrong, in a sentence.
    pub const fn description(self) -> &'static str {
        match self {
            Self::Error(error) => match error {
                ErrorKind::DivisionByZero => "The formula or function used is dividing by zero or empty cells.",
                ErrorKind::NotAvailable => "A value is not available to the formula or function.",
                ErrorKind::Name => "The formula contains unrecognized text.",
                ErrorKind::Null => "The ranges in the formula do not intersect.",
                ErrorKind::Number => "There is a problem with a number used in the formula.",
                ErrorKind::Reference => "Moving or deleting cells caused an invalid cell reference.",
                ErrorKind::Value => "A value used in the formula is of the wrong data type.",
                ErrorKind::Spill => "The cells that the array has to fill are not empty.",
                _ => "The formula cannot be calculated.",
            },
            Self::TextYear => "The cell contains a text date with a year of two digits.",
            Self::NumberAsText => "The number in this cell is formatted as text or preceded by an apostrophe.",
            Self::InconsistentFormula => "The formula in this cell differs from the formulas in this area of the spreadsheet.",
            Self::OmittedCells => "The formula in this cell refers to a range that has additional numbers adjacent to it.",
            Self::UnlockedFormula => "This cell contains a formula and is not locked to protect it from being changed.",
            Self::EmptyReference => "The formula in this cell refers to cells that are currently empty.",
            Self::InconsistentColumn => "The formula in this cell differs from the formula of its column in the table.",
            Self::InvalidValue => "The value in this cell does not meet the rules for the data of the cell.",
        }
    }

    /// What the option for the rule is called.
    pub const fn rule_name(self) -> &'static str {
        match self {
            Self::Error(_) => "Cells containing formulas that result in an error",
            Self::TextYear => "Cells containing years represented as 2 digits",
            Self::NumberAsText => "Numbers formatted as text or preceded by an apostrophe",
            Self::InconsistentFormula => "Formulas inconsistent with other formulas in the region",
            Self::OmittedCells => "Formulas which omit cells in a region",
            Self::UnlockedFormula => "Unlocked cells containing formulas",
            Self::EmptyReference => "Formulas referring to empty cells",
            Self::InconsistentColumn => "Inconsistent calculated column formula in tables",
            Self::InvalidValue => "Data entered in a table is invalid",
        }
    }
}

/// Kinds of mistakes: the rules that are on, or what is ignored in some cells.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ProblemSet(u16);

impl ProblemSet {
    pub const NONE: Self = Self(0);

    /// The rules that Excel has on.
    pub const fn usual() -> Self {
        Self(0x1FF & !Problem::EmptyReference.bit())
    }

    pub const fn contains(self, problem: Problem) -> bool {
        self.0 & problem.bit() != 0
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    #[must_use]
    pub const fn with(self, problem: Problem, is_in: bool) -> Self {
        Self(if is_in { self.0 | problem.bit() } else { self.0 & !problem.bit() })
    }

    /// Whether everything of the other set is in this one.
    pub const fn covers(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}

impl From<Problem> for ProblemSet {
    fn from(problem: Problem) -> Self {
        Self(problem.bit())
    }
}

impl BitOr for ProblemSet {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

impl BitOrAssign for ProblemSet {
    fn bitor_assign(&mut self, other: Self) {
        self.0 |= other.0;
    }
}

/// What the user does not want to be told about some cells.
#[derive(Clone, Debug, PartialEq)]
pub struct IgnoredProblems {
    pub ranges: Vec<RangeRef>,
    pub problems: ProblemSet,
}

/// Looks for mistakes in the cells of a worksheet.
pub struct ProblemFinder<'a> {
    workbook: &'a Workbook,
    sheet: &'a Worksheet,
    environment: &'a CalculationEnvironment,
    rules: ProblemSet,
}

/// A range reads on over at most so many cells to where its formula is.
const FARTHEST: u32 = 200;

/// The formulas are the same for their cells.
fn is_same(one: &Arc<Formula>, other: &Arc<Formula>) -> bool {
    if Arc::ptr_eq(one, other) {
        return true;
    }
    let distance = |one: u32, other: u32| i64::from(one) - i64::from(other);
    let (rows, columns) = (distance(one.origin.row, other.origin.row), distance(one.origin.column, other.origin.column));
    one.expression.is_copy_of(&other.expression, rows, columns)
}

impl<'a> ProblemFinder<'a> {
    pub const fn new(
        workbook: &'a Workbook,
        sheet: &'a Worksheet,
        environment: &'a CalculationEnvironment,
        rules: ProblemSet,
    ) -> Self {
        Self { workbook, sheet, environment, rules }
    }

    /// Calls `visit` for the cells of a range that have a problem, row by row.
    pub fn for_each(&self, range: RangeRef, mut visit: impl FnMut(CellRef, Problem)) {
        if self.rules.is_empty() {
            return;
        }
        self.sheet.cells.for_each_by_row(range, |cell, view| {
            if let Some(problem) = self.problem_of(cell, &view) {
                visit(cell, problem);
            }
        });
    }

    /// The first problem of a cell.
    pub fn problem(&self, cell: CellRef) -> Option<Problem> {
        self.problem_of(cell, &self.sheet.cells.view(cell))
    }

    fn problem_of(&self, cell: CellRef, view: &CellView<'_>) -> Option<Problem> {
        if view.formula.is_none() && !matches!(view.value, ValueView::Text(_)) && self.sheet.tables.is_empty() {
            return None;
        }
        let ignored = || {
            let of_cell = self.sheet.ignored_problems.iter().filter(|item| item.ranges.iter().any(|range| range.contains(cell)));
            of_cell.fold(ProblemSet::NONE, |all, item| all | item.problems)
        };
        let found = Problem::RULES.into_iter().filter(|rule| self.rules.contains(*rule));
        found.filter_map(|rule| self.check(rule, cell, view)).find(|problem| !ignored().contains(*problem))
    }

    fn check(&self, rule: Problem, cell: CellRef, view: &CellView<'_>) -> Option<Problem> {
        let text = match (&view.value, view.formula) {
            (ValueView::Text(text), None) => Some(*text),
            _ => None,
        };
        let is_broken = match rule {
            Problem::Error(_) => {
                let ValueView::Error(error) = view.value else { return None };
                // A formula that waits for other data is no mistake.
                return (view.formula.is_some() && error != ErrorKind::GettingData).then_some(Problem::Error(error));
            }
            Problem::NumberAsText => text.is_some_and(|text| is_number(text)),
            Problem::TextYear => text.is_some_and(|text| has_short_year(text)),
            Problem::InconsistentFormula => self.is_inconsistent(cell, view.formula?),
            Problem::OmittedCells => self.omitted(cell, view.formula?).is_some(),
            Problem::UnlockedFormula => {
                view.formula.is_some()
                    && !self.workbook.styles.get(view.style).protection.locked
                    && !self.sheet.tables.iter().any(|table| table.range.contains(cell))
            }
            Problem::EmptyReference => self.reads_empty_cells(view.formula?.at(cell)),
            Problem::InconsistentColumn => self.is_another_column_formula(cell, view),
            Problem::InvalidValue => {
                !matches!(view.value, ValueView::Empty)
                    && self.sheet.table_at(cell).is_some()
                    && self.sheet.validation_at(cell).is_some_and(|rule| rule.kind != ValidationKind::Any)
                    && self.workbook.broken_validation(self.sheet.id, cell, self.environment).is_some()
            }
        };
        is_broken.then_some(rule)
    }

    fn formula_at(&self, cell: Option<CellRef>) -> Option<&'a Arc<Formula>> {
        self.sheet.cells.formula(cell?)
    }

    fn is_inconsistent(&self, cell: CellRef, formula: &Arc<Formula>) -> bool {
        let on_both_sides = |rows: i64, columns: i64| {
            let before = self.formula_at(cell.offset(-rows, -columns))?;
            let after = self.formula_at(cell.offset(rows, columns))?;
            is_same(before, after).then_some(before)
        };
        let (above, beside) = (on_both_sides(1, 0), on_both_sides(0, 1));
        let is_like = |around: Option<&Arc<Formula>>| around.map(|around| is_same(formula, around));
        // It belongs to a column or to a row.
        match (is_like(above), is_like(beside)) {
            (Some(true), _) | (_, Some(true)) | (None, None) => false,
            _ => self.sheet.table_at(cell).is_none_or(|table| !table.columns.iter().any(|column| column.formula.is_some())),
        }
    }

    /// The range that a formula would have with the numbers next to it, and the one that it has.
    pub fn omitted(&self, cell: CellRef, formula: &Arc<Formula>) -> Option<(RangeRef, RangeRef)> {
        // Only the sum of one range is meant to be that of all numbers.
        let area = single_range(&formula.expression)?;
        let whole = Expression::Reference(Reference { sheet: None, area });
        let (rows, columns) = formula.offset(cell);
        let Expression::Reference(Reference { area, .. }) = whole.copied_by(rows, columns) else { return None };
        let range = area.range();
        let is_column = range.start.column == range.end.column;
        if is_column == (range.start.row == range.end.row) || range.is_whole_columns() || range.is_whole_rows() {
            return None;
        }
        let is_in_line = if is_column { cell.column == range.start.column } else { cell.row == range.start.row };
        if !is_in_line {
            return None;
        }
        let along = |cell: CellRef| if is_column { cell.row } else { cell.column };
        let at = |index: u32| {
            if is_column {
                CellRef::new(index, range.start.column)
            } else {
                CellRef::new(range.start.row, index)
            }
        };
        let is_number = |index: u32| matches!(self.sheet.cells.view(at(index)).value, ValueView::Number(_));
        let (own, first, last) = (along(cell), along(range.start), along(range.end));
        let (mut start, mut end) = (first, last);
        if own > last {
            if own - last > FARTHEST || !(last + 1..own).all(is_number) {
                return None;
            }
            end = own - 1;
            while start > 0 && first - start < FARTHEST && is_number(start - 1) {
                start -= 1;
            }
        } else if own < first {
            if first - own > FARTHEST || !(own + 1..first).all(is_number) {
                return None;
            }
            start = own + 1;
            while end - last < FARTHEST && is_number(end + 1) {
                end += 1;
            }
        }
        // Another formula of the same kind is a sum of its own, and no part of this one.
        let is_sum =
            |index: u32| self.sheet.cells.formula(at(index)).is_some_and(|other| single_range(&other.expression).is_some());
        if (start, end) == (first, last) || (start..first).chain(last + 1..=end).any(is_sum) {
            return None;
        }
        Some((RangeRef::new(at(start), at(end)), range))
    }

    fn reads_empty_cells(&self, expression: Expression) -> bool {
        let mut is_found = false;
        expression.for_each_reference(&mut |reference| {
            let Some((sheet, range)) = self.workbook.range_of(reference, self.sheet.id) else { return };
            let Some(sheet) = self.workbook.sheet(sheet) else { return };
            is_found |= range.is_single_cell() && matches!(sheet.cells.view(range.start).value, ValueView::Empty);
        });
        is_found
    }

    fn is_another_column_formula(&self, cell: CellRef, view: &CellView<'_>) -> bool {
        let Some(table) = self.sheet.tables.iter().find(|table| table.range.contains(cell)) else { return false };
        let Some(rows) = table.data_range().filter(|rows| rows.contains(cell)) else { return false };
        let column = table.columns.get((cell.column - rows.start.column) as usize);
        let Some(wanted) = column.and_then(|column| column.formula.as_deref()) else { return false };
        match view.formula {
            // The formula of a column is written for its first cell.
            Some(formula) => {
                let down = i64::from(formula.origin.row) - i64::from(rows.start.row);
                !formula.expression.is_copy_of(wanted, down, 0)
            }
            None => !matches!(view.value, ValueView::Empty),
        }
    }
}

/// The only range of a formula that is a call of a function for many numbers.
fn single_range(expression: &Expression) -> Option<Area> {
    const SUMS: [&str; 12] =
        ["AVERAGE", "COUNT", "COUNTA", "MAX", "MEDIAN", "MIN", "MODE", "PRODUCT", "STDEV", "SUBTOTAL", "SUM", "VAR"];
    let Expression::Call { name, arguments } = expression else { return None };
    if SUMS.binary_search(&&**name).is_err() {
        return None;
    }
    let mut ranges = arguments.iter().filter(|argument| !matches!(argument, Expression::Number(_)));
    match (ranges.next(), ranges.next()) {
        (Some(Expression::Reference(Reference { sheet: None, area: area @ Area::Range { .. } })), None) => Some(*area),
        _ => None,
    }
}

/// Whether a text is a number, and no date or time.
fn is_number(text: &str) -> bool {
    let first = text.trim_start().as_bytes().first();
    if first.is_none_or(|first| first.is_ascii_alphabetic()) {
        return false;
    }
    let found = parse_number(text, crate::date::DateSystem::default(), 2000);
    found.is_some_and(|(_, format)| format.is_none_or(|format| !format.contains(['d', 'm', 'y', 'h', 's'])))
}

/// Whether a text is a date such as `1/2/95`.
fn has_short_year(text: &str) -> bool {
    let text = text.trim();
    if !text.as_bytes().first().is_some_and(u8::is_ascii_digit) || text.len() > 20 {
        return false;
    }
    let parts: Vec<&str> = text.split(['/', '-']).collect();
    parts.len() == 3
        && parts[2].len() == 2
        && parts[2].bytes().all(|byte| byte.is_ascii_digit())
        && parse_number(text, crate::date::DateSystem::default(), 2000).is_some()
}

impl Workbook {
    /// The next cell with a problem after one of the worksheet, row by row, and from its start again
    /// at the end.
    pub fn next_problem(
        &self,
        sheet: &Worksheet,
        after: Option<CellRef>,
        is_forward: bool,
        environment: &CalculationEnvironment,
        rules: ProblemSet,
    ) -> Option<(CellRef, Problem)> {
        let finder = ProblemFinder::new(self, sheet, environment, rules);
        let (mut before, mut behind) = (Vec::new(), Vec::new());
        finder.for_each(sheet.cells.used_range()?, |cell, problem| {
            let is_behind = after.is_none_or(|after| (cell.row, cell.column) > (after.row, after.column));
            if Some(cell) != after {
                if is_behind { &mut behind } else { &mut before }.push((cell, problem));
            }
        });
        if is_forward {
            behind.first().or_else(|| before.first()).copied()
        } else {
            before.last().or_else(|| behind.last()).copied()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{IgnoredProblems, Problem, ProblemFinder, ProblemSet};
    use crate::{CalculationEnvironment, Calculator, CellRef, CellValue, ErrorKind, Formula, RangeRef, Workbook};
    use std::sync::Arc;

    fn book(cells: &[(&str, &str)]) -> Workbook {
        let mut workbook = Workbook::default();
        let sheet = workbook.active_sheet;
        let store = &mut workbook.sheet_mut(sheet).unwrap().cells;
        for (at, text) in cells {
            let cell: CellRef = at.parse().unwrap();
            match (text.strip_prefix('='), text.strip_prefix('\''), text.parse::<f64>()) {
                (Some(_), ..) => store.set_formula(cell, Some(Arc::new(Formula::parse(text, cell).unwrap()))),
                (_, Some(text), _) => store.set_value(cell, &CellValue::text(text)),
                (_, _, Ok(number)) => store.set_value(cell, &CellValue::Number(number)),
                _ => store.set_value(cell, &CellValue::text(*text)),
            }
        }
        Calculator::new().calculate_all(&mut workbook, &CalculationEnvironment::default());
        workbook
    }

    fn problems(workbook: &Workbook) -> Vec<(String, Problem)> {
        let (sheet, environment) = (workbook.active().unwrap(), CalculationEnvironment::default());
        let finder = ProblemFinder::new(workbook, sheet, &environment, ProblemSet::usual());
        let mut found = Vec::new();
        finder.for_each(sheet.cells.used_range().unwrap(), |cell, problem| found.push((cell.to_string(), problem)));
        found
    }

    fn at(cell: &str, problem: Problem) -> (String, Problem) {
        (cell.to_owned(), problem)
    }

    #[test]
    fn errors_and_numbers_in_texts_are_found() {
        let workbook = book(&[
            ("A1", "'12"),
            ("B1", "'-1,234.5"),
            ("C1", "'12 apples"),
            ("D1", "'1/2/95"),
            ("E1", "'2024"),
            ("F1", "1st"),
            ("A2", "=1/0"),
            ("B2", "=Nothing"),
            ("C2", "'1/2/1995"),
        ]);
        let expected = [
            at("A1", Problem::NumberAsText),
            at("B1", Problem::NumberAsText),
            at("D1", Problem::TextYear),
            at("E1", Problem::NumberAsText),
            at("A2", Problem::Error(ErrorKind::DivisionByZero)),
            at("B2", Problem::Error(ErrorKind::Name)),
        ];
        assert_eq!(problems(&workbook), expected);
        let (sheet, environment) = (workbook.active().unwrap(), CalculationEnvironment::default());
        let next = |after: &str, is_forward| {
            let after = after.parse().ok();
            workbook.next_problem(sheet, after, is_forward, &environment, ProblemSet::usual()).unwrap().0.to_string()
        };
        assert_eq!((next("B1", true), next("B2", true), next("A1", false)), ("D1".into(), "A1".into(), "B2".into()));
    }

    #[test]
    fn a_formula_between_two_others_is_like_them() {
        let mut workbook = book(&[
            ("B1", "=A1*2"),
            ("B2", "=A2*3"),
            ("B3", "=A3*2"),
            ("B4", "=A4*2"),
            ("D1", "=A1+D9"),
            ("E1", "=B1+E9"),
            ("F1", "=C1+F9"),
        ]);
        assert_eq!(problems(&workbook), [at("B2", Problem::InconsistentFormula)]);
        let sheet = workbook.active_sheet;
        let ignored =
            IgnoredProblems { ranges: vec!["A1:B2".parse::<RangeRef>().unwrap()], problems: Problem::InconsistentFormula.into() };
        workbook.sheet_mut(sheet).unwrap().ignored_problems = Arc::new(vec![ignored]);
        assert_eq!(problems(&workbook), []);
    }

    #[test]
    fn a_sum_has_all_numbers_next_to_it() {
        let numbers = [("A1", "Year"), ("A2", "1"), ("A3", "2"), ("A4", "3"), ("A5", "4")];
        let with = |formula: &'static str| {
            let mut cells = numbers.to_vec();
            cells.push(("A6", formula));
            problems(&book(&cells))
        };
        assert_eq!(with("=SUM(A2:A4)"), [at("A6", Problem::OmittedCells)]);
        assert_eq!(with("=SUM(A3:A5)"), [at("A6", Problem::OmittedCells)]);
        assert_eq!(with("=SUM(A2:A5)"), []);
        assert_eq!(with("=SUM(A2,A4)"), []);
        // The sum above is a part of its own.
        let two = book(&[("A1", "1"), ("A2", "2"), ("A3", "=SUM(A1:A2)"), ("A4", "3"), ("A5", "4"), ("A6", "=SUM(A4:A5)")]);
        assert_eq!(problems(&two), []);
    }
}
