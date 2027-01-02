//! Reads the text of a formula.

use super::expression::{
    Area, BinaryOperator, CellPart, Expression, Reference, SheetPrefix, UnaryOperator, PERCENT_PRECEDENCE, SIGN_PRECEDENCE,
};
use super::table::TableReference;
use crate::address::{parse_column_name, MAX_ROWS};
use crate::calc::{file_prefix, is_known_function};
use crate::value::ErrorKind;
use std::fmt;
use std::sync::Arc;

/// The text is not a formula.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormulaError {
    /// Where the formula stops making sense, in bytes of its text.
    pub position: usize,
    pub message: &'static str,
}

impl fmt::Display for FormulaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at position {}", self.message, self.position)
    }
}

impl std::error::Error for FormulaError {}

/// How deep a formula may nest. Excel allows 64 levels of functions; signs and parentheses count here too.
const MAX_DEPTH: u32 = 256;

/// Reads a formula, with or without its `=`.
pub fn parse_formula(text: &str) -> Result<Expression, FormulaError> {
    let begin = text.len() - text.trim_start().len();
    let begin = if text[begin..].starts_with('=') { begin + 1 } else { begin };
    let mut parser = Parser { text, at: begin, depth: 0, arguments: false };
    let expression = parser.expression(0)?;
    parser.skip_space();
    if parser.at < text.len() {
        return Err(parser.error("unexpected text"));
    }
    Ok(expression)
}

struct Parser<'a> {
    text: &'a str,
    at: usize,
    depth: u32,
    /// Whether a comma separates arguments here, and is not a union.
    arguments: bool,
}

/// What a name, an address or a function begins with and goes on with.
pub(super) fn is_word(character: char) -> bool {
    character.is_alphanumeric() || matches!(character, '_' | '.' | '$' | '\\' | '?')
}

pub(super) fn parse_row_part(text: &str) -> Option<CellPart> {
    let (is_absolute, digits) = text.strip_prefix('$').map_or((false, text), |digits| (true, digits));
    if digits.is_empty() || digits.len() > 7 || digits.starts_with('0') || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let row: u32 = digits.parse().ok()?;
    (row <= MAX_ROWS).then(|| CellPart { index: row - 1, is_absolute })
}

pub(super) fn parse_column_part(text: &str) -> Option<CellPart> {
    let (is_absolute, letters) = text.strip_prefix('$').map_or((false, text), |letters| (true, letters));
    Some(CellPart { index: parse_column_name(letters)?, is_absolute })
}

pub(super) fn parse_cell(text: &str) -> Option<(CellPart, CellPart)> {
    let letters = text.strip_prefix('$').unwrap_or(text).bytes().take_while(u8::is_ascii_alphabetic).count();
    let (column, row) = text.split_at(letters + usize::from(text.starts_with('$')));
    Some((parse_row_part(row)?, parse_column_part(column)?))
}

impl<'a> Parser<'a> {
    fn error(&self, message: &'static str) -> FormulaError {
        FormulaError { position: self.at, message }
    }

    fn rest(&self) -> &'a str {
        &self.text[self.at..]
    }

    fn skip_space(&mut self) {
        self.at = self.text.len() - self.rest().trim_start().len();
    }

    fn take(&mut self, text: &str) -> bool {
        let found = self.rest().starts_with(text);
        if found {
            self.at += text.len();
        }
        found
    }

    fn word(&self) -> &'a str {
        let rest = self.rest();
        &rest[..rest.find(|character| !is_word(character)).unwrap_or(rest.len())]
    }

    /// The operator that follows, and where the text goes on after it.
    fn operator(&self) -> Option<(BinaryOperator, usize)> {
        let rest = self.rest();
        let trimmed = rest.trim_start();
        let begin = self.text.len() - trimmed.len();
        let signs = [
            ("<>", BinaryOperator::NotEqual),
            ("<=", BinaryOperator::LessOrEqual),
            (">=", BinaryOperator::GreaterOrEqual),
            ("<", BinaryOperator::Less),
            (">", BinaryOperator::Greater),
            ("=", BinaryOperator::Equal),
            ("&", BinaryOperator::Concatenate),
            ("+", BinaryOperator::Add),
            ("-", BinaryOperator::Subtract),
            ("*", BinaryOperator::Multiply),
            ("/", BinaryOperator::Divide),
            ("^", BinaryOperator::Power),
            (":", BinaryOperator::Range),
        ];
        if let Some((sign, operator)) = signs.into_iter().find(|(sign, _)| trimmed.starts_with(sign)) {
            return Some((operator, begin + sign.len()));
        }
        if trimmed.starts_with(',') {
            return (!self.arguments).then_some((BinaryOperator::Union, begin + 1));
        }
        // A space between two references is an operator; any other space means nothing.
        let begins_reference = trimmed.starts_with(|c: char| is_word(c) || matches!(c, '\'' | '[' | '('));
        (trimmed.len() < rest.len() && begins_reference).then_some((BinaryOperator::Intersection, begin))
    }

    fn expression(&mut self, minimum: u8) -> Result<Expression, FormulaError> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(self.error("the formula nests too deeply"));
        }
        let mut left = self.operand()?;
        loop {
            let before = self.at;
            self.skip_space();
            if self.rest().starts_with('%') && PERCENT_PRECEDENCE >= minimum {
                self.at += 1;
                left = Expression::Percent(Box::new(left));
                continue;
            }
            self.at = before;
            let Some((operator, after)) = self.operator() else {
                break;
            };
            if operator.precedence() < minimum {
                break;
            }
            self.at = after;
            let right = self.expression(operator.precedence() + 1)?;
            left = Expression::Binary(operator, Box::new(left), Box::new(right));
        }
        self.depth -= 1;
        Ok(left)
    }

    fn operand(&mut self) -> Result<Expression, FormulaError> {
        self.skip_space();
        let signs = [("+", UnaryOperator::Plus), ("-", UnaryOperator::Minus), ("@", UnaryOperator::Intersect)];
        for (sign, operator) in signs {
            if self.take(sign) {
                return Ok(Expression::Unary(operator, Box::new(self.expression(SIGN_PRECEDENCE)?)));
            }
        }
        let mut operand = self.atom()?;
        loop {
            if self.take("#") {
                operand = Expression::Spill(Box::new(operand));
            } else if self.rest().starts_with('(')
                && matches!(operand, Expression::Call { .. } | Expression::Invoke { .. } | Expression::Parentheses(_))
            {
                self.at += 1;
                operand = Expression::Invoke { function: Box::new(operand), arguments: self.list()? };
            } else {
                return Ok(operand);
            }
        }
    }

    fn atom(&mut self) -> Result<Expression, FormulaError> {
        let rest = self.rest();
        let Some(first) = rest.chars().next() else {
            return Err(self.error("a value is missing"));
        };
        match first {
            '"' => Ok(Expression::Text(self.quoted('"')?.into())),
            '(' => {
                self.at += 1;
                let outer = std::mem::replace(&mut self.arguments, false);
                let inner = self.expression(0)?;
                self.arguments = outer;
                self.skip_space();
                if !self.take(")") {
                    return Err(self.error("a closing parenthesis is missing"));
                }
                Ok(Expression::Parentheses(Box::new(inner)))
            }
            '{' => self.array(),
            '#' => {
                // `#REF!` may be a longer error's beginning nowhere, so the first match is the error.
                let error = ErrorKind::ALL
                    .into_iter()
                    .find(|error| rest.get(..error.text().len()).is_some_and(|text| text.eq_ignore_ascii_case(error.text())))
                    .ok_or_else(|| self.error("unknown error value"))?;
                self.at += error.text().len();
                Ok(Expression::Error(error))
            }
            '[' => self.table_or_workbook(None),
            '\'' => {
                let begin = self.at;
                let prefix = self.quoted('\'')?;
                if !self.take("!") {
                    self.at = begin;
                    return Err(self.error("a sheet name without a reference"));
                }
                let sheet = split_prefix(&prefix);
                self.after_sheet(sheet)
            }
            _ if first.is_ascii_digit() || first == '.' => self.number_or_rows(),
            _ if is_word(first) => self.named(),
            _ => Err(self.error("unexpected character")),
        }
    }

    /// Text in quotes, in which a doubled quote is one.
    fn quoted(&mut self, quote: char) -> Result<String, FormulaError> {
        let mut text = String::new();
        let mut characters = self.rest().char_indices().skip(1).peekable();
        while let Some((at, character)) = characters.next() {
            if character != quote {
                text.push(character);
            } else if characters.peek().is_some_and(|&(_, next)| next == quote) {
                characters.next();
                text.push(quote);
            } else {
                self.at += at + 1;
                return Ok(text);
            }
        }
        Err(self.error("a closing quote is missing"))
    }

    fn number_or_rows(&mut self) -> Result<Expression, FormulaError> {
        if let Some(area) = self.rows_or_columns() {
            return Ok(Expression::Reference(Reference { sheet: None, area }));
        }
        let bytes = self.rest().as_bytes();
        let digits = |from: usize| bytes[from..].iter().take_while(|byte| byte.is_ascii_digit()).count();
        let mut end = digits(0);
        if bytes.get(end) == Some(&b'.') {
            end += 1 + digits(end + 1);
        }
        if matches!(bytes.get(end), Some(b'e' | b'E')) {
            let sign = usize::from(matches!(bytes.get(end + 1), Some(b'+' | b'-')));
            let exponent = digits(end + 1 + sign);
            if exponent > 0 {
                end += 1 + sign + exponent;
            }
        }
        let number = self.rest()[..end].parse::<f64>().ok().filter(|number| number.is_finite());
        let number = number.ok_or_else(|| self.error("not a number"))?;
        self.at += end;
        Ok(Expression::Number(number))
    }

    /// `2:5` or `A:C`, both parts of one kind.
    fn rows_or_columns(&mut self) -> Option<Area> {
        let first = self.word();
        let rest = self.rest()[first.len()..].strip_prefix(':')?;
        let last = &rest[..rest.find(|character| !is_word(character)).unwrap_or(rest.len())];
        let area = match (parse_row_part(first), parse_row_part(last)) {
            (Some(first), Some(last)) => Area::Rows(first, last),
            _ => Area::Columns(parse_column_part(first)?, parse_column_part(last)?),
        };
        self.at += first.len() + 1 + last.len();
        Some(area)
    }

    /// An address that begins here, if it is one: not a function, and not the beginning of a name.
    fn area(&mut self) -> Option<Area> {
        if let Some(area) = self.rows_or_columns() {
            return Some(area);
        }
        let word = self.word();
        let first = parse_cell(word)?;
        let after = &self.rest()[word.len()..];
        if after.starts_with(['(', '!', '[']) {
            return None;
        }
        self.at += word.len();
        if let Some(rest) = after.strip_prefix(':') {
            let last = &rest[..rest.find(|character| !is_word(character)).unwrap_or(rest.len())];
            if let Some(last_cell) = parse_cell(last).filter(|_| !rest[last.len()..].starts_with(['(', '!', '['])) {
                self.at += 1 + last.len();
                return Some(Area::Range { first, last: last_cell });
            }
        }
        Some(Area::Cell { row: first.0, column: first.1 })
    }

    fn named(&mut self) -> Result<Expression, FormulaError> {
        if let Some(area) = self.area() {
            return Ok(Expression::Reference(Reference { sheet: None, area }));
        }
        let word = self.word();
        let after = &self.rest()[word.len()..];
        if let Some(rest) = after.strip_prefix(':') {
            // `Sheet1:Sheet3!A1`.
            let last = &rest[..rest.find(|character| !is_word(character)).unwrap_or(rest.len())];
            if !last.is_empty() && rest[last.len()..].starts_with('!') {
                self.at += word.len() + last.len() + 2;
                return self.after_sheet(SheetPrefix { workbook: None, first: word.into(), last: Some(last.into()) });
            }
        }
        if after.starts_with('!') {
            self.at += word.len() + 1;
            return self.after_sheet(SheetPrefix { workbook: None, first: word.into(), last: None });
        }
        self.at += word.len();
        if self.take("(") {
            let name = function_name(word);
            let mut arguments = self.list()?;
            // Files have functions for two operators.
            return Ok(match (&*name, arguments.len()) {
                ("SINGLE", 1) => Expression::Unary(UnaryOperator::Intersect, Box::new(arguments.remove(0))),
                ("ANCHORARRAY", 1) => Expression::Spill(Box::new(arguments.remove(0))),
                _ => Expression::Call { name, arguments },
            });
        }
        if after.starts_with('[') {
            return self.table_or_workbook(Some(word.into()));
        }
        if word.eq_ignore_ascii_case("TRUE") || word.eq_ignore_ascii_case("FALSE") {
            return Ok(Expression::Boolean(word.eq_ignore_ascii_case("TRUE")));
        }
        Ok(Expression::Name { sheet: None, name: strip_parameter_prefix(word).into() })
    }

    /// What follows `Sheet1!`.
    fn after_sheet(&mut self, sheet: SheetPrefix) -> Result<Expression, FormulaError> {
        if self.rest().get(..5).is_some_and(|text| text.eq_ignore_ascii_case("#REF!")) {
            self.at += 5;
            return Ok(Expression::Error(ErrorKind::Reference));
        }
        if let Some(area) = self.area() {
            return Ok(Expression::Reference(Reference { sheet: Some(sheet), area }));
        }
        let word = self.word();
        if word.is_empty() {
            return Err(self.error("a reference is missing after the sheet"));
        }
        self.at += word.len();
        if self.take("(") {
            return Ok(Expression::Call { name: format!("{sheet}{}", word.to_uppercase()).into(), arguments: self.list()? });
        }
        Ok(Expression::Name { sheet: Some(sheet), name: word.into() })
    }

    /// `[...]`: a part of a table, or the workbook of `[1]Sheet1!A1`.
    fn table_or_workbook(&mut self, table: Option<Arc<str>>) -> Result<Expression, FormulaError> {
        let rest = self.rest();
        let mut depth = 0;
        let mut escaped = false;
        let end = rest.char_indices().find_map(|(at, character)| {
            match character {
                _ if escaped => escaped = false,
                '\'' => escaped = true,
                '[' => depth += 1,
                ']' => depth -= 1,
                _ => {}
            }
            (depth == 0).then_some(at)
        });
        let Some(end) = end else {
            return Err(self.error("a closing bracket is missing"));
        };
        let inside = &rest[1..end];
        if table.is_none() {
            let after = &rest[end + 1..];
            let sheets = &after[..after.find(|c| !is_word(c) && c != ':').unwrap_or(after.len())];
            if after[sheets.len()..].starts_with('!') {
                self.at += end + 1 + sheets.len() + 1;
                let mut sheet = split_prefix(sheets);
                sheet.workbook = Some(inside.into());
                return self.after_sheet(sheet);
            }
        }
        let reference = TableReference::parse(table, inside).ok_or_else(|| self.error("unknown part of a table"))?;
        self.at += end + 1;
        Ok(Expression::Table(reference))
    }

    /// The arguments up to the closing parenthesis; the opening one is read already.
    fn list(&mut self) -> Result<Vec<Expression>, FormulaError> {
        let outer = std::mem::replace(&mut self.arguments, true);
        let mut items = Vec::new();
        self.skip_space();
        if !self.take(")") {
            loop {
                self.skip_space();
                let is_missing = self.rest().starts_with([',', ')']);
                items.push(if is_missing { Expression::Missing } else { self.expression(0)? });
                self.skip_space();
                if self.take(")") {
                    break;
                }
                if !self.take(",") {
                    return Err(self.error("a comma or a closing parenthesis is missing"));
                }
            }
        }
        self.arguments = outer;
        Ok(items)
    }

    /// An array of constants.
    fn array(&mut self) -> Result<Expression, FormulaError> {
        self.at += 1;
        let mut rows = vec![Vec::new()];
        loop {
            self.skip_space();
            let begin = self.at;
            let is_negative = self.take("-");
            if !is_negative {
                self.take("+");
            }
            let item = match self.atom()? {
                Expression::Number(number) => Expression::Number(if is_negative { -number } else { number }),
                item @ (Expression::Text(_) | Expression::Boolean(_) | Expression::Error(_))
                    if self.at > begin && !is_negative =>
                {
                    item
                }
                _ => {
                    self.at = begin;
                    return Err(self.error("an array holds constants only"));
                }
            };
            rows.last_mut().expect("there is a first row").push(item);
            self.skip_space();
            if self.take(";") {
                rows.push(Vec::new());
            } else if self.take("}") {
                break;
            } else if !self.take(",") {
                return Err(self.error("a closing brace is missing"));
            }
        }
        if rows.iter().any(|row| row.len() != rows[0].len()) {
            return Err(self.error("the rows of an array have the same length"));
        }
        Ok(Expression::Array(rows))
    }
}

/// The name of a function as the model keeps it. Files write newer functions with a prefix.
fn function_name(word: &str) -> Arc<str> {
    let upper = word.to_uppercase();
    if !upper.starts_with('_') && !is_known_function(&upper) {
        // The function of a macro, or a name with a function: it stays as its author writes it.
        return word.into();
    }
    if let Some(name) = upper.strip_prefix("_XLPM.") {
        return name.into();
    }
    let Some(prefixed) = upper.strip_prefix("_XLFN.") else {
        return upper.into();
    };
    let name = prefixed.strip_prefix("_XLWS.").unwrap_or(prefixed);
    if matches!(name, "SINGLE" | "ANCHORARRAY") || !file_prefix(name).is_empty() {
        return name.into();
    }
    // A function of a later version has to get the same name in a file again.
    format!("{}{name}", if name.len() < prefixed.len() { "_xlfn._xlws." } else { "_xlfn." }).into()
}

/// Files write the parameters of `LET` and `LAMBDA` with a prefix.
fn strip_parameter_prefix(word: &str) -> &str {
    word.get(..6).filter(|prefix| prefix.eq_ignore_ascii_case("_xlpm.")).map_or(word, |_| &word[6..])
}

/// The parts of `[Book]First:Last`.
fn split_prefix(text: &str) -> SheetPrefix {
    let (workbook, sheets) = match text.find('[').zip(text.rfind(']')) {
        // A path before the brackets belongs to the workbook.
        Some((open, close)) if open < close => {
            (Some(format!("{}{}", &text[..open], &text[open + 1..close]).into()), &text[close + 1..])
        }
        _ => (None, text),
    };
    match sheets.split_once(':') {
        Some((first, last)) => SheetPrefix { workbook, first: first.into(), last: Some(last.into()) },
        None => SheetPrefix { workbook, first: sheets.into(), last: None },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(formula: &str) -> String {
        parse_formula(formula).unwrap_or_else(|error| panic!("{formula}: {error}")).to_string()
    }

    /// The tree with a pair of brackets around every operation.
    fn grouped(formula: &str) -> String {
        fn show(expression: &Expression) -> String {
            match expression {
                Expression::Binary(operator, left, right) => {
                    format!("[{}{}{}]", show(left), operator.text(), show(right))
                }
                Expression::Unary(UnaryOperator::Minus, inner) => format!("[-{}]", show(inner)),
                Expression::Percent(inner) => format!("[{}%]", show(inner)),
                Expression::Parentheses(inner) => show(inner),
                other => other.to_string(),
            }
        }
        show(&parse_formula(formula).unwrap())
    }

    #[test]
    fn formulas_are_written_as_they_were_read() {
        for formula in [
            "1+2*3",
            "(1+2)*3",
            "-2^2",
            "50%",
            "A1",
            "$A$1:B$2",
            "A:C",
            "$2:5",
            "SUM(A1:A10,C1)",
            "SUM((A1,B2),3)",
            "IF(A1,,2)",
            "RAND()",
            "\"a \"\"quoted\"\" text\"",
            "{1,2;-3,\"x\"}",
            "{TRUE,#N/A}",
            "Sheet1!A1",
            "'My Sheet'!A1:B2",
            "'It''s'!A1",
            "Sheet1:Sheet3!B2",
            "[1]Sheet1!A1",
            "'[Budget 2026.xlsx]Year One'!$A$1",
            "Total*2",
            "Sheet1!Total",
            "Table1[Amount]",
            "Table1[[#Totals],[Amount]]",
            "[@Price]*[@Count]",
            "Table1[@[Unit price]:[Count]]",
            "Table1[[A]:[B 2]]",
            "Table1[#All]",
            "Table1[[#Headers],[#Data],[A'#1]]",
            "Table1[a ''b]",
            "A1#",
            "SUM(A1#)",
            "@A1:A10",
            "#REF!",
            "A1:INDEX(B:B,3)",
            "LAMBDA(x,x+1)(2)",
            "A1:B2 B1:C3",
            "LOG10(5)",
            "1E+30",
            "0.1",
        ] {
            assert_eq!(text(formula), formula);
        }
    }

    #[test]
    fn operators_group_as_in_excel() {
        for (formula, groups) in [
            ("-2^2", "[[-2]^2]"),
            ("2^3^2", "[[2^3]^2]"),
            ("2^-1", "[2^[-1]]"),
            ("-A1%", "[[-A1]%]"),
            ("1-2-3", "[[1-2]-3]"),
            ("1+2&3+4", "[[1+2]&[3+4]]"),
            ("1=2&3", "[1=[2&3]]"),
            ("2*3%", "[2*[3%]]"),
            ("1 - -2", "[1-[-2]]"),
            ("1<=2", "[1<=2]"),
        ] {
            assert_eq!(grouped(formula), groups, "{formula}");
        }
    }

    #[test]
    fn spaces_case_and_file_prefixes_are_normalized() {
        for (formula, written) in [
            ("= sum( a1 , 2 ) ", "SUM(A1,2)"),
            ("=_xlfn._xlws.FILTER(A1:A3,B1:B3)", "FILTER(A1:A3,B1:B3)"),
            ("=_xlfn.LET(_xlpm.x,1,_xlpm.x+1)", "LET(x,1,x+1)"),
            ("=_XLFN.NOT.YET.KNOWN(1)", "_xlfn.NOT.YET.KNOWN(1)"),
            ("=true", "TRUE"),
            ("=1.50", "1.5"),
            ("=Sheet1!#REF!", "#REF!"),
        ] {
            assert_eq!(text(formula), written, "{formula}");
        }
    }

    #[test]
    fn a_file_has_prefixes_and_functions_for_new_operators() {
        for (formula, file) in [
            ("FILTER(A1:A3,B1:B3)", "_xlfn._xlws.FILTER(A1:A3,B1:B3)"),
            ("LET(x,1,x+y)", "_xlfn.LET(_xlpm.x,1,_xlpm.x+y)"),
            ("LAMBDA(a,b,a+b)(1,x)", "_xlfn.LAMBDA(_xlpm.a,_xlpm.b,_xlpm.a+_xlpm.b)(1,x)"),
            ("SUM(A1#)+@B1:B3", "SUM(_xlfn.ANCHORARRAY(A1))+_xlfn.SINGLE(B1:B3)"),
            ("T[@Price]", "T[[#This Row],[Price]]"),
            ("IFERROR(1,STDEV.S(A1:A3))", "IFERROR(1,_xlfn.STDEV.S(A1:A3))"),
        ] {
            let expression = parse_formula(formula).unwrap();
            assert_eq!(expression.to_file_text(), file);
            assert_eq!(parse_formula(file), Ok(expression));
        }
    }

    #[test]
    fn what_looks_like_an_address_but_is_none_is_a_name() {
        for formula in ["XFE1", "A1048577", "ABCD1", "A0", "_A1", "Tax.2026"] {
            assert!(matches!(parse_formula(formula), Ok(Expression::Name { .. })), "{formula}");
        }
    }

    #[test]
    fn the_sheet_is_quoted_only_where_it_has_to_be() {
        for (formula, written) in [
            ("='Sheet1'!A1", "Sheet1!A1"),
            ("='A1'!A1", "'A1'!A1"),
            ("='2026'!A1", "'2026'!A1"),
            ("='R1C1'!A1", "'R1C1'!A1"),
            ("='Zażółć'!A1", "Zażółć!A1"),
            ("='a-b'!A1", "'a-b'!A1"),
        ] {
            assert_eq!(text(formula), written, "{formula}");
        }
    }

    #[test]
    fn mistakes_are_reported_where_they_are() {
        for (formula, position) in
            [("=", 1), ("=1+", 3), ("=(1", 3), ("=SUM(1", 6), ("=\"a", 1), ("=1 2)", 4), ("={A1}", 2), ("={1,2;3}", 8)]
        {
            assert_eq!(parse_formula(formula).map_err(|error| error.position), Err(position), "{formula}");
        }
        assert!(parse_formula(&"(".repeat(100_000)).is_err());
        assert!(parse_formula(&"-".repeat(100_000)).is_err());
    }
}
