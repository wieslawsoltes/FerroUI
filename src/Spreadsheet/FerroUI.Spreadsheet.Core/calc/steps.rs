//! A formula that is evaluated one part after the other, so that one can see where it goes wrong.

use super::evaluate::{CalculationEnvironment, Complete, Evaluator, Shared};
use super::value::{AreaRef, Value};
use crate::address::{CellRef, RangeRef};
use crate::formula::{Area, BinaryOperator, Expression, Formula, FormulaKind, Reference};
use crate::value::{CellValue, ErrorKind};
use crate::workbook::Workbook;
use crate::worksheet::SheetId;
use std::ops::Range;
use std::sync::Arc;

/// A formula in the middle of its evaluation.
#[derive(Clone, Debug)]
pub struct EvaluationSteps {
    sheet: SheetId,
    cell: CellRef,
    formula: Arc<Formula>,
    /// The formula with the results of the parts that were evaluated.
    shown: Expression,
    /// The part that is evaluated next, by the numbers of the children that lead to it.
    next: Option<Vec<usize>>,
}

/// What is around a part of a formula.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Around {
    /// An operator needs the values of cells.
    Operator,
    /// A function gets the range and not its values.
    Function,
    /// A function that asks where a cell is, or has conditions for cells.
    Place,
}

/// The functions that need the cells themselves and not their values.
const PLACES: [&str; 31] = [
    "AGGREGATE",
    "AREAS",
    "AVERAGEIF",
    "AVERAGEIFS",
    "CELL",
    "COLUMN",
    "COLUMNS",
    "COUNTBLANK",
    "COUNTIF",
    "COUNTIFS",
    "DAVERAGE",
    "DCOUNT",
    "DCOUNTA",
    "DGET",
    "DMAX",
    "DMIN",
    "DSUM",
    "FORMULATEXT",
    "GETPIVOTDATA",
    "ISFORMULA",
    "ISREF",
    "MAXIFS",
    "MINIFS",
    "OFFSET",
    "ROW",
    "ROWS",
    "SHEET",
    "SHEETS",
    "SUBTOTAL",
    "SUMIF",
    "SUMIFS",
];

/// The functions whose parts have names that only they know: they are evaluated at once.
const CLOSED: [&str; 8] = ["BYCOL", "BYROW", "LAMBDA", "LET", "MAKEARRAY", "MAP", "REDUCE", "SCAN"];

/// The text of an array with more values than this says nothing.
const MOST_VALUES: usize = 400;

fn children(expression: &Expression) -> Vec<&Expression> {
    match expression {
        Expression::Spill(inner) | Expression::Unary(_, inner) | Expression::Percent(inner) | Expression::Parentheses(inner) => {
            vec![inner]
        }
        Expression::Binary(_, left, right) => vec![left, right],
        Expression::Call { arguments, .. } => arguments.iter().collect(),
        _ => Vec::new(),
    }
}

fn at<'a>(expression: &'a Expression, path: &[usize]) -> Option<&'a Expression> {
    path.iter().try_fold(expression, |expression, index| children(expression).get(*index).copied())
}

/// The expression with another one at a place.
fn with(expression: &Expression, path: &[usize], new: Expression) -> Expression {
    let Some((first, rest)) = path.split_first() else { return new };
    let mut changed = expression.clone();
    let child = match &mut changed {
        Expression::Spill(inner) | Expression::Unary(_, inner) | Expression::Percent(inner) | Expression::Parentheses(inner) => {
            Some(&mut **inner)
        }
        Expression::Binary(_, left, right) => Some(if *first == 0 { &mut **left } else { &mut **right }),
        Expression::Call { arguments, .. } => arguments.get_mut(*first),
        _ => None,
    };
    if let Some(child) = child {
        *child = with(child, rest, new);
    }
    changed
}

/// The values of a large array, which have no text.
fn is_large_array(expression: &Expression) -> bool {
    matches!(expression, Expression::Unknown(text) if text.starts_with('{'))
}

fn is_value(expression: &Expression) -> bool {
    use Expression as E;
    matches!(expression, E::Number(_) | E::Text(_) | E::Boolean(_) | E::Error(_) | E::Missing | E::Array(_))
        || is_large_array(expression)
}

/// Whether a condition holds; `None` where it is more than one value.
fn truth(expression: &Expression) -> Option<bool> {
    match expression {
        Expression::Boolean(value) => Some(*value),
        Expression::Number(number) => Some(*number != 0.0),
        Expression::Missing => Some(false),
        _ => None,
    }
}

/// Finds the part of an expression that is evaluated next.
fn find_next(expression: &Expression, around: Around, path: &mut Vec<usize>) -> bool {
    use Expression as E;
    let mut into = |index: usize, child: &Expression, around: Around| {
        path.push(index);
        let is_found = find_next(child, around, path);
        if !is_found {
            path.pop();
        }
        is_found
    };
    match expression {
        _ if is_value(expression) => false,
        E::Reference(reference) => match around {
            Around::Operator => true,
            Around::Function => reference.area.range().is_single_cell(),
            Around::Place => false,
        },
        // Parts of it have no value of their own.
        E::Binary(BinaryOperator::Range | BinaryOperator::Union | BinaryOperator::Intersection, ..) => true,
        E::Binary(_, left, right) => {
            let _ = into(0, left, Around::Operator) || into(1, right, Around::Operator);
            true
        }
        E::Unary(_, inner) | E::Percent(inner) | E::Parentheses(inner) => {
            into(0, inner, Around::Operator);
            true
        }
        E::Call { name, arguments } => {
            let inner = if PLACES.contains(&&**name) { Around::Place } else { Around::Function };
            match &**name {
                name if CLOSED.contains(&name) => {}
                "IF" | "IFERROR" | "IFNA" | "CHOOSE" => {
                    let Some(first) = arguments.first() else { return true };
                    if into(0, first, inner) {
                        return true;
                    }
                    let index = match (name.as_ref(), first) {
                        ("IF", first) => truth(first).map(|holds| if holds { 1 } else { 2 }),
                        ("IFERROR", E::Error(_)) | ("IFNA", E::Error(ErrorKind::NotAvailable)) => Some(1),
                        ("CHOOSE", E::Number(number)) if *number >= 1.0 => Some(*number as usize),
                        _ => None,
                    };
                    if let Some((index, chosen)) = index.and_then(|index| Some((index, arguments.get(index)?))) {
                        into(index, chosen, inner);
                    }
                }
                // Only the first condition is always looked at.
                "IFS" | "SWITCH" => {
                    if let Some(first) = arguments.first() {
                        into(0, first, inner);
                    }
                }
                _ => {
                    let _ = arguments.iter().enumerate().any(|(index, argument)| into(index, argument, inner));
                }
            }
            true
        }
        _ => true,
    }
}

impl EvaluationSteps {
    /// Begins with the formula of a cell. `None` where there is none.
    pub fn new(workbook: &Workbook, sheet: SheetId, cell: CellRef) -> Option<Self> {
        let formula = workbook.sheet(sheet)?.cells.formula(cell)?.clone();
        let mut steps = Self { sheet, cell, shown: formula.at(cell), formula, next: None };
        steps.find();
        Some(steps)
    }

    fn find(&mut self) {
        let mut path = Vec::new();
        self.next = find_next(&self.shown, Around::Operator, &mut path).then_some(path);
    }

    /// The cell with the formula.
    pub fn cell(&self) -> (SheetId, CellRef) {
        (self.sheet, self.cell)
    }

    /// The formula as far as it is evaluated, and the bytes of the part that is next. There is none
    /// when the formula has its result.
    pub fn text(&self) -> (String, Option<Range<usize>>) {
        const PLACE: &str = "\u{1}";
        let Some((path, part)) = self.next.as_ref().and_then(|path| Some((path, at(&self.shown, path)?))) else {
            return (self.shown.to_string(), None);
        };
        let part = part.to_string();
        let text = with(&self.shown, path, Expression::Unknown(PLACE.into())).to_string();
        let Some(start) = text.find(PLACE) else { return (text, None) };
        (text.replacen(PLACE, &part, 1), Some(start..start + part.len()))
    }

    /// The cell that is read next: one can look at how it got its value.
    pub fn next_cell(&self, workbook: &Workbook) -> Option<(SheetId, CellRef)> {
        let Expression::Reference(reference) = at(&self.shown, self.next.as_ref()?)? else { return None };
        let (sheet, range) = workbook.range_of(reference, self.sheet)?;
        range.is_single_cell().then_some((sheet, range.start))
    }

    /// Evaluates the next part. Says whether there was one.
    pub fn step(&mut self, workbook: &Workbook, environment: &CalculationEnvironment) -> bool {
        let Some(path) = self.next.take() else { return false };
        let Some(before) = at(&self.shown, &path) else { return false };
        // What a choice gives was seen already.
        let is_choice = |name: &str| matches!(name, "IF" | "IFS" | "IFERROR" | "IFNA" | "CHOOSE" | "SWITCH");
        let is_read = match before {
            Expression::Reference(_) => true,
            Expression::Call { name, .. } => is_choice(name),
            _ => false,
        };
        // The value is that of the original, because results are written shorter than they are.
        let whole = self.formula.at(self.cell);
        let part = at(&whole, &path).unwrap_or(before);
        let mut shared = Shared::new(environment.seed);
        let mut evaluator = Evaluator::new(workbook, environment, &mut shared, &Complete, self.sheet, self.cell, self.cell);
        evaluator.is_single = self.formula.kind == FormulaKind::Single;
        let value = evaluator.evaluate(part);
        let new = match value {
            Value::Area(area) if !is_read => reference_to(workbook, area, self.sheet),
            value => {
                let value = evaluator.operand(value);
                match &value {
                    Value::Array(array) if array.len() > MOST_VALUES => Expression::Unknown("{…}".into()),
                    Value::Array(array) => {
                        let rows = (0..array.rows()).map(|row| array.row_values(row).map(literal).collect());
                        Expression::Array(rows.collect())
                    }
                    Value::Lambda(_) => Expression::Error(ErrorKind::Calculation),
                    Value::Areas(_) => Expression::Error(ErrorKind::Value),
                    _ => literal(&evaluator.one(value)),
                }
            }
        };
        self.shown = with(&self.shown, &path, new);
        self.find();
        true
    }
}

fn literal(value: &CellValue) -> Expression {
    match value {
        CellValue::Empty => Expression::Number(0.0),
        CellValue::Number(number) => Expression::Number(*number),
        CellValue::Text(text) => Expression::Text(text.clone()),
        CellValue::Boolean(value) => Expression::Boolean(*value),
        CellValue::Error(error) => Expression::Error(*error),
    }
}

/// The cells that a name or a function led to.
fn reference_to(workbook: &Workbook, area: AreaRef, home: SheetId) -> Expression {
    let range: RangeRef = area.range;
    if area.sheet == home {
        return Expression::Reference(Reference { sheet: None, area: Area::absolute(range) });
    }
    workbook.absolute_reference(area.sheet, range).map_or(Expression::Error(ErrorKind::Reference), Expression::Reference)
}

#[cfg(test)]
mod tests {
    use super::EvaluationSteps;
    use crate::{CalculationEnvironment, Calculator, CellRef, CellValue, Formula, Workbook};
    use std::sync::Arc;

    /// The states of a formula in F1, the next part of each in brackets.
    fn states(formula: &str) -> Vec<String> {
        let mut workbook = Workbook::default();
        let sheet = workbook.active_sheet;
        let cells = &mut workbook.sheet_mut(sheet).unwrap().cells;
        for (at, value) in [("A1", 2.0), ("A2", 3.0), ("A3", 4.0)] {
            cells.set_value(at.parse().unwrap(), &CellValue::Number(value));
        }
        cells.set_value("B1".parse().unwrap(), &CellValue::text("pear"));
        let cell: CellRef = "F1".parse().unwrap();
        cells.set_formula(cell, Some(Arc::new(Formula::parse(formula, cell).unwrap())));
        let environment = CalculationEnvironment::default();
        Calculator::new().calculate_all(&mut workbook, &environment);
        let result = workbook.sheet(sheet).unwrap().cells.value(cell);
        let mut steps = EvaluationSteps::new(&workbook, sheet, cell).unwrap();
        let mut states = Vec::new();
        loop {
            let (mut text, next) = steps.text();
            if let Some(next) = next {
                text.insert(next.end, ']');
                text.insert(next.start, '[');
            }
            states.push(text);
            assert!(states.len() < 30, "{states:?}");
            if !steps.step(&workbook, &environment) {
                break;
            }
        }
        // In the end it is what the cell shows.
        let shown = match result {
            CellValue::Text(text) => format!("\"{text}\""),
            value => value.to_string(),
        };
        assert_eq!(states.last(), Some(&shown));
        states
    }

    #[test]
    fn a_formula_is_evaluated_from_the_inside() {
        assert_eq!(states("=(A1+A2)*2"), ["([A1]+A2)*2", "(2+[A2])*2", "([2+3])*2", "[(5)]*2", "[5*2]", "10"]);
        assert_eq!(states("=SUM(A1:A3)/A1"), ["[SUM(A1:A3)]/A1", "9/[A1]", "[9/2]", "4.5"]);
        assert_eq!(states("=-A1%"), ["-[A1]%", "[-2]%", "[-2%]", "-0.02"]);
    }

    #[test]
    fn only_the_chosen_part_is_looked_at() {
        assert_eq!(
            states("=IF(A1>A2,1/0,A3)"),
            ["IF([A1]>A2,1/0,A3)", "IF(2>[A2],1/0,A3)", "IF([2>3],1/0,A3)", "IF(FALSE,1/0,[A3])", "[IF(FALSE,1/0,4)]", "4"]
        );
        assert_eq!(states("=IFERROR(1/0,\"none\")"), ["IFERROR([1/0],\"none\")", "[IFERROR(#DIV/0!,\"none\")]", "\"none\""]);
        assert_eq!(states("=CHOOSE(2,1/0,A1)"), ["CHOOSE(2,1/0,[A1])", "[CHOOSE(2,1/0,2)]", "2"]);
    }

    #[test]
    fn functions_get_the_cells_that_they_ask_for() {
        assert_eq!(states("=ROW(A3)+1"), ["[ROW(A3)]+1", "[3+1]", "4"]);
        assert_eq!(states("=SUM(OFFSET(A1,1,0))"), ["SUM([OFFSET(A1,1,0)])", "SUM([$A$2])", "[SUM(3)]", "3"]);
        assert_eq!(states("=LET(x,A1,x*2)"), ["[LET(x,A1,x*2)]", "4"]);
        assert_eq!(states("=SUM(A1:A3*2)"), ["SUM([A1:A3]*2)", "SUM([{2;3;4}*2])", "[SUM({4;6;8})]", "18"]);
        // An empty cell is no text and no number, whatever is shown for it.
        assert_eq!(states("=C1=\"\""), ["[C1]=\"\"", "[0=\"\"]", "TRUE"]);
    }
}
