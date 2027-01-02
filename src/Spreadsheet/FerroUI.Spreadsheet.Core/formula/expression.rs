//! The tree of a formula, and its text.

use super::table::TableReference;
use crate::address::{column_name, CellRef, RangeRef, MAX_COLUMNS, MAX_ROWS};
use crate::value::ErrorKind;
use std::fmt::{self, Display as _};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnaryOperator {
    Plus,
    Minus,
    /// `@`: one value of a range or an array, the one in line with the cell of the formula.
    Intersect,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinaryOperator {
    /// `A1:INDEX(B:B,3)`: a range between two references that are not both addresses.
    Range,
    /// A space: the cells two references share.
    Intersection,
    /// A comma: several references as one.
    Union,
    Power,
    Multiply,
    Divide,
    Add,
    Subtract,
    Concatenate,
    Equal,
    NotEqual,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
}

impl BinaryOperator {
    pub const fn text(self) -> &'static str {
        match self {
            Self::Range => ":",
            Self::Intersection => " ",
            Self::Union => ",",
            Self::Power => "^",
            Self::Multiply => "*",
            Self::Divide => "/",
            Self::Add => "+",
            Self::Subtract => "-",
            Self::Concatenate => "&",
            Self::Equal => "=",
            Self::NotEqual => "<>",
            Self::Less => "<",
            Self::LessOrEqual => "<=",
            Self::Greater => ">",
            Self::GreaterOrEqual => ">=",
        }
    }

    /// How strongly the operator binds. A sign is at 6 and `%` at 5: `-2^2` is 4.
    pub(super) const fn precedence(self) -> u8 {
        match self {
            Self::Range => 9,
            Self::Intersection => 8,
            Self::Union => 7,
            Self::Power => 4,
            Self::Multiply | Self::Divide => 3,
            Self::Add | Self::Subtract => 2,
            Self::Concatenate => 1,
            _ => 0,
        }
    }
}

pub(super) const SIGN_PRECEDENCE: u8 = 6;
pub(super) const PERCENT_PRECEDENCE: u8 = 5;
const ATOM_PRECEDENCE: u8 = 10;

/// A row or a column of a reference, and whether it has a `$` and so stays when it is copied.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CellPart {
    pub index: u32,
    pub is_absolute: bool,
}

/// The cells of a reference, as it was written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Area {
    Cell {
        row: CellPart,
        column: CellPart,
    },
    Range {
        first: (CellPart, CellPart),
        last: (CellPart, CellPart),
    },
    /// `2:5`.
    Rows(CellPart, CellPart),
    /// `A:C`.
    Columns(CellPart, CellPart),
}

impl Area {
    /// The area of a range with a `$` before each part.
    pub fn absolute(range: RangeRef) -> Self {
        Self::with_marks(range, [true; 4])
    }

    /// The area of a range without any `$`, as a click on cells writes it.
    pub fn relative(range: RangeRef) -> Self {
        Self::with_marks(range, [false; 4])
    }

    /// The same area at other cells: each `$` stays.
    pub fn moved_to(&self, range: RangeRef) -> Self {
        let marks = match *self {
            Self::Cell { row, column } => [row, column, row, column],
            Self::Range { first, last } => [first.0, first.1, last.0, last.1],
            Self::Rows(first, last) | Self::Columns(first, last) => [first, first, last, last],
        };
        Self::with_marks(range, marks.map(|part| part.is_absolute))
    }

    /// The marks are of the first row and column, and of the last ones.
    fn with_marks(range: RangeRef, marks: [bool; 4]) -> Self {
        let parts = [range.start.row, range.start.column, range.end.row, range.end.column];
        let part = |at: usize| CellPart { index: parts[at], is_absolute: marks[at] };
        if range.is_whole_columns() {
            Self::Columns(part(1), part(3))
        } else if range.is_whole_rows() {
            Self::Rows(part(0), part(2))
        } else if range.is_single_cell() {
            Self::Cell { row: part(0), column: part(1) }
        } else {
            Self::Range { first: (part(0), part(1)), last: (part(2), part(3)) }
        }
    }

    pub fn range(&self) -> RangeRef {
        match *self {
            Self::Cell { row, column } => RangeRef::cell(CellRef::new(row.index, column.index)),
            Self::Range { first, last } => {
                RangeRef::new(CellRef::new(first.0.index, first.1.index), CellRef::new(last.0.index, last.1.index))
            }
            Self::Rows(first, last) => RangeRef::rows(first.index.min(last.index), first.index.max(last.index)),
            Self::Columns(first, last) => RangeRef::columns(first.index.min(last.index), first.index.max(last.index)),
        }
    }
}

/// The worksheets a reference names: `Sheet1!`, `[2]Sheet1!` or `Sheet1:Sheet3!`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SheetPrefix {
    /// The name or the number of another workbook.
    pub workbook: Option<Arc<str>>,
    /// Empty where only a workbook is named (`[1]!Name`).
    pub first: Arc<str>,
    /// The last sheet of a reference through several sheets.
    pub last: Option<Arc<str>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Reference {
    pub sheet: Option<SheetPrefix>,
    pub area: Area,
}

/// The tree of a formula.
#[derive(Clone, Debug, PartialEq)]
pub enum Expression {
    Number(f64),
    Text(Arc<str>),
    Boolean(bool),
    Error(ErrorKind),
    /// An argument that was left out: `IF(A1,,2)`.
    Missing,
    Reference(Reference),
    Name {
        sheet: Option<SheetPrefix>,
        name: Arc<str>,
    },
    Table(TableReference),
    /// `A1#`: the cells the formula of a cell fills.
    Spill(Box<Expression>),
    Unary(UnaryOperator, Box<Expression>),
    Percent(Box<Expression>),
    Binary(BinaryOperator, Box<Expression>, Box<Expression>),
    Parentheses(Box<Expression>),
    /// The name is in upper case and has no `_xlfn.` in front.
    Call {
        name: Arc<str>,
        arguments: Vec<Expression>,
    },
    /// A call of what an expression results in: `LAMBDA(x,x+1)(2)`.
    Invoke {
        function: Box<Expression>,
        arguments: Vec<Expression>,
    },
    /// The rows of `{1,2;3,4}`.
    Array(Vec<Vec<Expression>>),
    /// A formula of a file that this crate cannot read. It stays as it is and results in `#NAME?`.
    Unknown(Arc<str>),
}

impl Expression {
    /// The reference that the expression is, with or without parentheses.
    pub fn as_reference(&self) -> Option<&Reference> {
        match self {
            Self::Reference(reference) => Some(reference),
            Self::Parentheses(inner) => inner.as_reference(),
            _ => None,
        }
    }

    /// Calls `visit` for every reference in the formula.
    pub fn for_each_reference(&self, visit: &mut impl FnMut(&Reference)) {
        self.visit(&mut |expression| {
            if let Self::Reference(reference) = expression {
                visit(reference);
            }
        });
    }

    /// Calls `visit` for every worksheet that a reference or a name states.
    pub fn for_each_sheet(&self, visit: &mut impl FnMut(&SheetPrefix)) {
        self.visit(&mut |expression| {
            if let Self::Reference(Reference { sheet: Some(sheet), .. }) | Self::Name { sheet: Some(sheet), .. } = expression {
                visit(sheet);
            }
        });
    }

    /// Calls `visit` for the formula and each of its parts.
    pub fn visit(&self, visit: &mut impl FnMut(&Self)) {
        visit(self);
        match self {
            Self::Spill(inner) | Self::Unary(_, inner) | Self::Percent(inner) | Self::Parentheses(inner) => inner.visit(visit),
            Self::Binary(_, left, right) => {
                left.visit(visit);
                right.visit(visit);
            }
            Self::Call { arguments, .. } => arguments.iter().for_each(|argument| argument.visit(visit)),
            Self::Invoke { function, arguments } => {
                function.visit(visit);
                arguments.iter().for_each(|argument| argument.visit(visit));
            }
            Self::Array(rows) => rows.iter().flatten().for_each(|item| item.visit(visit)),
            _ => {}
        }
    }

    /// The formula with the worksheets it states replaced; where `map` has none, the reference
    /// becomes `#REF!`.
    pub fn map_sheets(&self, map: &mut impl FnMut(&SheetPrefix) -> Option<SheetPrefix>) -> Self {
        self.map(&mut |expression| {
            let sheet = match expression {
                Self::Reference(Reference { sheet, .. }) | Self::Name { sheet, .. } => sheet.as_ref()?,
                _ => return None,
            };
            let Some(sheet) = map(sheet) else {
                return Some(Self::Error(ErrorKind::Reference));
            };
            Some(match expression {
                Self::Name { name, .. } => Self::Name { sheet: Some(sheet), name: name.clone() },
                Self::Reference(reference) => Self::Reference(Reference { sheet: Some(sheet), area: reference.area }),
                other => other.clone(),
            })
        })
    }

    /// The formula with each of its references replaced.
    pub(crate) fn map_references(&self, map: &mut impl FnMut(&Reference) -> Self) -> Self {
        self.map(&mut |expression| {
            if let Self::Reference(reference) = expression {
                Some(map(reference))
            } else {
                None
            }
        })
    }

    /// The formula with the parts replaced for which `map` has another.
    pub fn map(&self, map: &mut impl FnMut(&Self) -> Option<Self>) -> Self {
        if let Some(new) = map(self) {
            return new;
        }
        fn list<F: FnMut(&Expression) -> Option<Expression>>(items: &[Expression], map: &mut F) -> Vec<Expression> {
            items.iter().map(|item| item.map(map)).collect()
        }
        match self {
            Self::Spill(inner) => Self::Spill(Box::new(inner.map(map))),
            Self::Unary(operator, inner) => Self::Unary(*operator, Box::new(inner.map(map))),
            Self::Percent(inner) => Self::Percent(Box::new(inner.map(map))),
            Self::Parentheses(inner) => Self::Parentheses(Box::new(inner.map(map))),
            Self::Binary(operator, left, right) => {
                let left = Box::new(left.map(map));
                Self::Binary(*operator, left, Box::new(right.map(map)))
            }
            Self::Call { name, arguments } => Self::Call { name: name.clone(), arguments: list(arguments, map) },
            Self::Invoke { function, arguments } => {
                let function = Box::new(function.map(map));
                Self::Invoke { function, arguments: list(arguments, map) }
            }
            Self::Array(rows) => Self::Array(rows.iter().map(|row| list(row, map)).collect()),
            other => other.clone(),
        }
    }

    const fn precedence(&self) -> u8 {
        match self {
            Self::Binary(operator, ..) => operator.precedence(),
            Self::Unary(..) => SIGN_PRECEDENCE,
            Self::Percent(_) => PERCENT_PRECEDENCE,
            Self::Number(number) if number.is_sign_negative() => SIGN_PRECEDENCE,
            _ => ATOM_PRECEDENCE,
        }
    }
}

fn write_part(f: &mut fmt::Formatter<'_>, row: CellPart, column: CellPart) -> fmt::Result {
    write_column(f, column)?;
    write_row(f, row)
}

fn write_row(f: &mut fmt::Formatter<'_>, row: CellPart) -> fmt::Result {
    write!(f, "{}{}", if row.is_absolute { "$" } else { "" }, row.index + 1)
}

fn write_column(f: &mut fmt::Formatter<'_>, column: CellPart) -> fmt::Result {
    write!(f, "{}{}", if column.is_absolute { "$" } else { "" }, column_name(column.index))
}

impl fmt::Display for Area {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Cell { row, column } => write_part(f, row, column),
            Self::Range { first, last } => {
                write_part(f, first.0, first.1)?;
                f.write_str(":")?;
                write_part(f, last.0, last.1)
            }
            Self::Rows(first, last) => {
                write_row(f, first)?;
                f.write_str(":")?;
                write_row(f, last)
            }
            Self::Columns(first, last) => {
                write_column(f, first)?;
                f.write_str(":")?;
                write_column(f, last)
            }
        }
    }
}

/// Whether the name of a sheet has to be in quotes: it has a character that is not of a name, begins
/// with a digit, or reads as a cell.
fn needs_quotes(name: &str) -> bool {
    let is_r1c1 = |name: &str| {
        let upper = name.to_ascii_uppercase();
        let rest = upper.strip_prefix('R').map_or(upper.as_str(), |rest| rest.trim_start_matches(|c: char| c.is_ascii_digit()));
        let rest = rest.strip_prefix('C').map_or(rest, |rest| rest.trim_start_matches(|c: char| c.is_ascii_digit()));
        rest.is_empty()
    };
    !name.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.')
        || name.starts_with(|c: char| c.is_ascii_digit() || c == '.')
        || name.parse::<CellRef>().is_ok()
        || is_r1c1(name)
}

impl fmt::Display for SheetPrefix {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut text = self.workbook.as_ref().map_or_else(String::new, |workbook| {
            let name = workbook.rfind(['/', '\\']).map_or(0, |at| at + 1);
            format!("{}[{}]", &workbook[..name], &workbook[name..])
        });
        text.push_str(&self.first);
        if let Some(last) = &self.last {
            text.push(':');
            text.push_str(last);
        }
        let quoted = (!self.first.is_empty() && needs_quotes(&self.first))
            || self.last.as_ref().is_some_and(|last| needs_quotes(last))
            || self.workbook.as_ref().is_some_and(|workbook| !workbook.chars().all(|c| c.is_alphanumeric() || c == '.'));
        if quoted {
            write!(f, "'{}'!", text.replace('\'', "''"))
        } else {
            write!(f, "{text}!")
        }
    }
}

impl fmt::Display for Reference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(sheet) = &self.sheet {
            sheet.fmt(f)?;
        }
        self.area.fmt(f)
    }
}

/// Writes a formula: as the formula bar shows it, or as a file has it. A file marks the functions
/// that Excel 2007 did not have, and the parameters of `LET` and `LAMBDA`.
struct Writer<'a, 'b> {
    f: &'a mut fmt::Formatter<'b>,
    is_file: bool,
    /// The cell of the formula, for the notation `R1C1`.
    cell: Option<CellRef>,
    parameters: Vec<Arc<str>>,
}

impl Writer<'_, '_> {
    fn list(&mut self, items: &[Expression]) -> fmt::Result {
        for (index, item) in items.iter().enumerate() {
            if index > 0 {
                self.f.write_str(",")?;
            }
            // A union among arguments needs its parentheses, or it would be two arguments.
            self.operand(item, matches!(item, Expression::Binary(BinaryOperator::Union, ..)))?;
        }
        Ok(())
    }

    fn operand(&mut self, operand: &Expression, parentheses: bool) -> fmt::Result {
        if !parentheses {
            return self.expression(operand);
        }
        self.f.write_str("(")?;
        self.expression(operand)?;
        self.f.write_str(")")
    }

    /// `name(argument)` where a file has a function for an operator.
    fn function(&mut self, name: &str, argument: &Expression) -> fmt::Result {
        write!(self.f, "{name}(")?;
        self.expression(argument)?;
        self.f.write_str(")")
    }

    fn number(&mut self, number: f64) -> fmt::Result {
        // Every digit of the number, unless that is longer than its short form.
        let exact = number.to_string();
        if exact.len() <= 21 {
            return self.f.write_str(&exact);
        }
        let scientific = format!("{number:E}");
        self.f.write_str(&if number.abs() >= 1.0 { scientific.replace('E', "E+") } else { scientific })
    }

    fn expression(&mut self, expression: &Expression) -> fmt::Result {
        match expression {
            Expression::Number(number) => self.number(*number),
            Expression::Text(text) => write!(self.f, "\"{}\"", text.replace('"', "\"\"")),
            Expression::Boolean(value) => self.f.write_str(if *value { "TRUE" } else { "FALSE" }),
            Expression::Error(error) => error.fmt(self.f),
            Expression::Missing => Ok(()),
            Expression::Unknown(text) => self.f.write_str(text),
            Expression::Reference(reference) => {
                let Some(cell) = self.cell else { return reference.fmt(self.f) };
                if let Some(sheet) = &reference.sheet {
                    sheet.fmt(self.f)?;
                }
                self.f.write_str(&reference.area.to_r1c1(cell))
            }
            Expression::Name { sheet, name } => {
                if let Some(sheet) = sheet {
                    sheet.fmt(self.f)?;
                } else if self.is_file && self.parameters.iter().any(|known| known.eq_ignore_ascii_case(name)) {
                    self.f.write_str("_xlpm.")?;
                }
                self.f.write_str(name)
            }
            Expression::Table(reference) => reference.write(self.f, self.is_file),
            Expression::Spill(inner) if self.is_file => self.function("_xlfn.ANCHORARRAY", inner),
            Expression::Spill(inner) => {
                self.expression(inner)?;
                self.f.write_str("#")
            }
            Expression::Unary(UnaryOperator::Intersect, inner) if self.is_file => self.function("_xlfn.SINGLE", inner),
            Expression::Unary(operator, inner) => {
                self.f.write_str(match operator {
                    UnaryOperator::Plus => "+",
                    UnaryOperator::Minus => "-",
                    UnaryOperator::Intersect => "@",
                })?;
                self.operand(inner, inner.precedence() < SIGN_PRECEDENCE)
            }
            Expression::Percent(inner) => {
                self.operand(inner, inner.precedence() < PERCENT_PRECEDENCE)?;
                self.f.write_str("%")
            }
            Expression::Binary(operator, left, right) => {
                // Every operator groups from the left.
                let own = operator.precedence();
                self.operand(left, left.precedence() < own)?;
                self.f.write_str(operator.text())?;
                self.operand(right, right.precedence() <= own)
            }
            Expression::Parentheses(inner) => self.operand(inner, true),
            Expression::Call { name, arguments } => {
                let known = self.parameters.len();
                if self.is_file {
                    self.f.write_str(crate::calc::file_prefix(name))?;
                    let names = match &**name {
                        "LET" => arguments.as_chunks::<2>().0.iter().map(|[name, _]| name).collect(),
                        "LAMBDA" => arguments.split_last().map_or_else(Vec::new, |(_, names)| names.iter().collect()),
                        _ => Vec::new(),
                    };
                    self.parameters.extend(names.into_iter().filter_map(Expression::as_plain_name).cloned());
                }
                write!(self.f, "{name}(")?;
                self.list(arguments)?;
                self.parameters.truncate(known);
                self.f.write_str(")")
            }
            Expression::Invoke { function, arguments } => {
                self.expression(function)?;
                self.f.write_str("(")?;
                self.list(arguments)?;
                self.f.write_str(")")
            }
            Expression::Array(rows) => {
                self.f.write_str("{")?;
                for (index, row) in rows.iter().enumerate() {
                    if index > 0 {
                        self.f.write_str(";")?;
                    }
                    self.list(row)?;
                }
                self.f.write_str("}")
            }
        }
    }
}

impl fmt::Display for Expression {
    /// The text of the formula without its `=`, as Excel shows it in the formula bar.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Writer { f, is_file: false, cell: None, parameters: Vec::new() }.expression(self)
    }
}

/// Displays a formula as a file has it.
struct FileText<'a>(&'a Expression);

impl fmt::Display for FileText<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Writer { f, is_file: true, cell: None, parameters: Vec::new() }.expression(self.0)
    }
}

/// Displays a formula in the notation `R1C1`, as the cell has it.
pub(super) struct R1C1Text<'a>(pub &'a Expression, pub CellRef);

impl fmt::Display for R1C1Text<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Writer { f, is_file: false, cell: Some(self.1), parameters: Vec::new() }.expression(self.0)
    }
}

impl Expression {
    /// The text of the formula in a file.
    pub fn to_file_text(&self) -> String {
        FileText(self).to_string()
    }

    /// The name, where the expression is one without a worksheet.
    pub(crate) const fn as_plain_name(&self) -> Option<&Arc<str>> {
        match self {
            Self::Name { sheet: None, name } => Some(name),
            _ => None,
        }
    }
}

/// The last row and column a part of a reference can name.
pub(super) const LIMITS: (u32, u32) = (MAX_ROWS, MAX_COLUMNS);
