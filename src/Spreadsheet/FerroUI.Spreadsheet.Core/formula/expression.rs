//! The tree of a formula, and its text.

use crate::address::{column_name, CellRef, RangeRef, MAX_COLUMNS, MAX_ROWS};
use crate::value::ErrorKind;
use std::fmt;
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
    Cell { row: CellPart, column: CellPart },
    Range { first: (CellPart, CellPart), last: (CellPart, CellPart) },
    /// `2:5`.
    Rows(CellPart, CellPart),
    /// `A:C`.
    Columns(CellPart, CellPart),
}

impl Area {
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
    Name { sheet: Option<SheetPrefix>, name: Arc<str> },
    /// A reference to a part of a table; `specifier` is the text inside of the outer brackets.
    Table { table: Option<Arc<str>>, specifier: Arc<str> },
    /// `A1#`: the cells the formula of a cell fills.
    Spill(Box<Expression>),
    Unary(UnaryOperator, Box<Expression>),
    Percent(Box<Expression>),
    Binary(BinaryOperator, Box<Expression>, Box<Expression>),
    Parentheses(Box<Expression>),
    /// The name is in upper case and has no `_xlfn.` in front.
    Call { name: Arc<str>, arguments: Vec<Expression> },
    /// A call of what an expression results in: `LAMBDA(x,x+1)(2)`.
    Invoke { function: Box<Expression>, arguments: Vec<Expression> },
    /// The rows of `{1,2;3,4}`.
    Array(Vec<Vec<Expression>>),
}

impl Expression {
    /// Calls `visit` for every reference in the formula.
    pub fn for_each_reference(&self, visit: &mut impl FnMut(&Reference)) {
        match self {
            Self::Reference(reference) => visit(reference),
            Self::Spill(inner) | Self::Unary(_, inner) | Self::Percent(inner) | Self::Parentheses(inner) => {
                inner.for_each_reference(visit);
            }
            Self::Binary(_, left, right) => {
                left.for_each_reference(visit);
                right.for_each_reference(visit);
            }
            Self::Call { arguments, .. } => arguments.iter().for_each(|argument| argument.for_each_reference(visit)),
            Self::Invoke { function, arguments } => {
                function.for_each_reference(visit);
                arguments.iter().for_each(|argument| argument.for_each_reference(visit));
            }
            Self::Array(rows) => rows.iter().flatten().for_each(|item| item.for_each_reference(visit)),
            _ => {}
        }
    }

    /// The formula with each of its references replaced.
    pub(super) fn map_references(&self, map: &mut impl FnMut(&Reference) -> Expression) -> Expression {
        let list = |items: &[Expression], map: &mut _| items.iter().map(|item| item.map_references(map)).collect();
        match self {
            Self::Reference(reference) => map(reference),
            Self::Spill(inner) => Self::Spill(Box::new(inner.map_references(map))),
            Self::Unary(operator, inner) => Self::Unary(*operator, Box::new(inner.map_references(map))),
            Self::Percent(inner) => Self::Percent(Box::new(inner.map_references(map))),
            Self::Parentheses(inner) => Self::Parentheses(Box::new(inner.map_references(map))),
            Self::Binary(operator, left, right) => {
                let left = Box::new(left.map_references(map));
                Self::Binary(*operator, left, Box::new(right.map_references(map)))
            }
            Self::Call { name, arguments } => Self::Call { name: name.clone(), arguments: list(arguments, map) },
            Self::Invoke { function, arguments } => {
                let function = Box::new(function.map_references(map));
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
        let mut text = self.workbook.as_ref().map_or_else(String::new, |workbook| format!("[{workbook}]"));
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

fn write_list(f: &mut fmt::Formatter<'_>, items: &[Expression]) -> fmt::Result {
    for (index, item) in items.iter().enumerate() {
        if index > 0 {
            f.write_str(",")?;
        }
        // A union among arguments needs its parentheses, or it would be two arguments.
        write_operand(f, item, matches!(item, Expression::Binary(BinaryOperator::Union, ..)))?;
    }
    Ok(())
}

fn write_operand(f: &mut fmt::Formatter<'_>, operand: &Expression, parentheses: bool) -> fmt::Result {
    if parentheses {
        write!(f, "({operand})")
    } else {
        write!(f, "{operand}")
    }
}

impl fmt::Display for Expression {
    /// The text of the formula without its `=`, as Excel shows it in the formula bar.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Number(number) => {
                // Every digit of the number, unless that is longer than its short form.
                let exact = number.to_string();
                if exact.len() <= 21 {
                    return f.write_str(&exact);
                }
                let scientific = format!("{number:E}");
                f.write_str(&if number.abs() >= 1.0 { scientific.replace('E', "E+") } else { scientific })
            }
            Self::Text(text) => write!(f, "\"{}\"", text.replace('"', "\"\"")),
            Self::Boolean(value) => f.write_str(if *value { "TRUE" } else { "FALSE" }),
            Self::Error(error) => error.fmt(f),
            Self::Missing => Ok(()),
            Self::Reference(reference) => reference.fmt(f),
            Self::Name { sheet, name } => {
                if let Some(sheet) = sheet {
                    sheet.fmt(f)?;
                }
                f.write_str(name)
            }
            Self::Table { table, specifier } => write!(f, "{}[{specifier}]", table.as_deref().unwrap_or_default()),
            Self::Spill(inner) => write!(f, "{inner}#"),
            Self::Unary(operator, inner) => {
                f.write_str(match operator {
                    UnaryOperator::Plus => "+",
                    UnaryOperator::Minus => "-",
                    UnaryOperator::Intersect => "@",
                })?;
                write_operand(f, inner, inner.precedence() < SIGN_PRECEDENCE)
            }
            Self::Percent(inner) => {
                write_operand(f, inner, inner.precedence() < PERCENT_PRECEDENCE)?;
                f.write_str("%")
            }
            Self::Binary(operator, left, right) => {
                // Every operator groups from the left.
                let own = operator.precedence();
                write_operand(f, left, left.precedence() < own)?;
                f.write_str(operator.text())?;
                write_operand(f, right, right.precedence() <= own)
            }
            Self::Parentheses(inner) => write!(f, "({inner})"),
            Self::Call { name, arguments } => {
                write!(f, "{name}(")?;
                write_list(f, arguments)?;
                f.write_str(")")
            }
            Self::Invoke { function, arguments } => {
                write!(f, "{function}(")?;
                write_list(f, arguments)?;
                f.write_str(")")
            }
            Self::Array(rows) => {
                f.write_str("{")?;
                for (index, row) in rows.iter().enumerate() {
                    if index > 0 {
                        f.write_str(";")?;
                    }
                    write_list(f, row)?;
                }
                f.write_str("}")
            }
        }
    }
}

/// The last row and column a part of a reference can name.
pub(super) const LIMITS: (u32, u32) = (MAX_ROWS, MAX_COLUMNS);
