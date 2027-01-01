//! The formulas of `=` fields: numbers, operators, functions, and cells of tables.

/// What a formula can name.
pub(crate) trait Names {
    /// The numbers in cells: `A1`, `B2:C5`, `ABOVE`, `LEFT`, `RIGHT`, `BELOW`, each with the
    /// bookmark of a table in front of it where one is named.
    fn cells(&self, table: Option<&str>, cells: &str) -> Option<Vec<f64>>;
    /// The number a bookmark holds.
    fn value(&self, name: &str) -> Option<f64>;
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Number(f64),
    Name(String),
    /// An operator or a bracket.
    Sign(&'static str),
}

const SIGNS: [&str; 16] = [
    "<=", ">=", "<>", "<", ">", "=", "+", "-", "*", "/", "^", "%", "(", ")", ",", ";",
];

fn tokens(text: &str) -> Option<Vec<Token>> {
    let mut tokens = Vec::new();
    let mut rest = text.trim_start();
    while let Some(first) = rest.chars().next() {
        let after = if first.is_ascii_digit() || first == '.' {
            let mut end = 0;
            let bytes = rest.as_bytes();
            while let Some(byte) = bytes.get(end) {
                // A comma between three digits divides thousands; another one divides arguments.
                let groups = *byte == b','
                    && bytes
                        .get(end + 1..end + 4)
                        .is_some_and(|next| next.iter().all(u8::is_ascii_digit))
                    && !bytes.get(end + 4).is_some_and(u8::is_ascii_digit);
                if !(byte.is_ascii_digit() || *byte == b'.' || groups) {
                    break;
                }
                end += 1;
            }
            tokens.push(Token::Number(rest[..end].replace(',', "").parse().ok()?));
            &rest[end..]
        } else if first.is_alphabetic() || first == '_' {
            let end = rest
                .find(|char: char| !(char.is_alphanumeric() || matches!(char, '_' | ':' | '$')))
                .unwrap_or(rest.len());
            tokens.push(Token::Name(rest[..end].replace('$', "")));
            &rest[end..]
        } else if first == '$' {
            // The sign of a currency.
            &rest[1..]
        } else {
            let sign = SIGNS.iter().find(|sign| rest.starts_with(**sign))?;
            tokens.push(Token::Sign(sign));
            &rest[sign.len()..]
        };
        rest = after.trim_start();
    }
    Some(tokens)
}

struct Parser<'n> {
    tokens: Vec<Token>,
    at: usize,
    names: &'n dyn Names,
    depth: usize,
}

/// The result of a formula, or nothing when it cannot be read.
pub(crate) fn evaluate(text: &str, names: &dyn Names) -> Option<f64> {
    let mut parser = Parser {
        tokens: tokens(text)?,
        at: 0,
        names,
        depth: 0,
    };
    let value = parser.comparison()?;
    (parser.at == parser.tokens.len()).then_some(value)
}

/// The number that the text of a cell or a bookmark starts from: `$1,234.50`, `(12)`, `15%`.
/// Several numbers in it are added.
pub(crate) fn number_in(text: &str) -> Option<f64> {
    let mut sum = None;
    let mut rest = text;
    while let Some(start) = rest.find(|char: char| char.is_ascii_digit()) {
        let before = rest[..start].trim_end();
        let end = rest[start..]
            .find(|char: char| !(char.is_ascii_digit() || matches!(char, ',' | '.')))
            .map_or(rest.len(), |end| start + end);
        let digits = rest[start..end]
            .trim_end_matches(['.', ','])
            .replace(',', "");
        let Ok(mut number) = digits.parse::<f64>() else {
            break;
        };
        if before.ends_with('.') && !digits.contains('.') {
            number /= 10_f64.powi(digits.len() as i32);
        }
        let before = before.trim_end_matches(['.', '$', '€', '£', '¥', ' ']);
        if before.ends_with(['-', '(', '\u{2212}']) {
            number = -number;
        }
        if rest[end..].starts_with('%') {
            number /= 100.0;
        }
        sum = Some(sum.unwrap_or(0.0) + number);
        rest = &rest[end..];
    }
    sum
}

fn truth(is: bool) -> f64 {
    f64::from(u8::from(is))
}

impl Parser<'_> {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.at)
    }

    fn sign(&mut self, signs: &[&'static str]) -> Option<&'static str> {
        match self.peek() {
            Some(Token::Sign(sign)) if signs.contains(sign) => {
                let sign = *sign;
                self.at += 1;
                Some(sign)
            }
            _ => None,
        }
    }

    fn comparison(&mut self) -> Option<f64> {
        self.depth += 1;
        if self.depth > 64 {
            return None;
        }
        let mut left = self.sum()?;
        while let Some(sign) = self.sign(&["<=", ">=", "<>", "<", ">", "="]) {
            let right = self.sum()?;
            left = truth(match sign {
                "<=" => left <= right,
                ">=" => left >= right,
                "<>" => left != right,
                "<" => left < right,
                ">" => left > right,
                _ => left == right,
            });
        }
        self.depth -= 1;
        Some(left)
    }

    fn sum(&mut self) -> Option<f64> {
        let mut left = self.product()?;
        while let Some(sign) = self.sign(&["+", "-"]) {
            let right = self.product()?;
            left = if sign == "+" {
                left + right
            } else {
                left - right
            };
        }
        Some(left)
    }

    fn product(&mut self) -> Option<f64> {
        let mut left = self.power()?;
        while let Some(sign) = self.sign(&["*", "/"]) {
            let right = self.power()?;
            left = if sign == "*" {
                left * right
            } else if right == 0.0 {
                return None;
            } else {
                left / right
            };
        }
        Some(left)
    }

    fn power(&mut self) -> Option<f64> {
        let mut left = self.single()?;
        while self.sign(&["^"]).is_some() {
            left = left.powf(self.single()?);
        }
        Some(left)
    }

    fn single(&mut self) -> Option<f64> {
        if self.sign(&["-"]).is_some() {
            return Some(-self.single()?);
        }
        if self.sign(&["+"]).is_some() {
            return self.single();
        }
        let token = self.peek()?.clone();
        self.at += 1;
        let value = match token {
            Token::Number(number) => number,
            Token::Sign("(") => {
                let value = self.comparison()?;
                self.sign(&[")"])?;
                value
            }
            Token::Sign(_) => return None,
            Token::Name(name) => self.named(&name)?,
        };
        Some(if self.sign(&["%"]).is_some() {
            value / 100.0
        } else {
            value
        })
    }

    fn named(&mut self, name: &str) -> Option<f64> {
        let upper = name.to_ascii_uppercase();
        match &*upper {
            "TRUE" => return Some(1.0),
            "FALSE" => return Some(0.0),
            _ => {}
        }
        let is_function = matches!(
            &*upper,
            "ABS"
                | "AND"
                | "AVERAGE"
                | "COUNT"
                | "DEFINED"
                | "IF"
                | "INT"
                | "MAX"
                | "MIN"
                | "MOD"
                | "NOT"
                | "OR"
                | "PRODUCT"
                | "ROUND"
                | "SIGN"
                | "SUM"
        );
        if is_function && self.sign(&["("]).is_some() {
            return self.function(&upper);
        }
        // The bookmark of a table, with cells of it.
        if let Some(Token::Name(cells)) = self.peek().cloned() {
            if let Some(values) = self.names.cells(Some(name), &cells) {
                self.at += 1;
                return Some(values.iter().sum());
            }
        }
        if let Some(values) = self.names.cells(None, name) {
            return Some(values.iter().sum());
        }
        self.names.value(name)
    }

    fn function(&mut self, name: &str) -> Option<f64> {
        if name == "DEFINED" {
            // Whether what is in the brackets can be computed.
            let start = self.at;
            let value = self.comparison();
            self.at = start;
            let mut open = 1;
            while open > 0 {
                match self.peek()? {
                    Token::Sign("(") => open += 1,
                    Token::Sign(")") => open -= 1,
                    _ => {}
                }
                self.at += 1;
            }
            return Some(truth(value.is_some()));
        }
        let mut values = Vec::new();
        while self.sign(&[")"]).is_none() {
            if !values.is_empty() {
                self.sign(&[",", ";"])?;
            }
            values.extend(self.argument()?);
            self.peek()?;
        }
        let first = values.first().copied();
        let second = values.get(1).copied();
        let sum: f64 = values.iter().sum();
        Some(match name {
            "SUM" => sum,
            "PRODUCT" => values.iter().product(),
            "COUNT" => values.len() as f64,
            "AVERAGE" if !values.is_empty() => sum / values.len() as f64,
            "MIN" => values.iter().copied().reduce(f64::min)?,
            "MAX" => values.iter().copied().reduce(f64::max)?,
            "ABS" => first?.abs(),
            "INT" => first?.floor(),
            "SIGN" => match first? {
                value if value > 0.0 => 1.0,
                value if value < 0.0 => -1.0,
                _ => 0.0,
            },
            "NOT" => truth(first? == 0.0),
            "AND" => truth(first? != 0.0 && second? != 0.0),
            "OR" => truth(first? != 0.0 || second? != 0.0),
            "MOD" if second? != 0.0 => first? - second? * (first? / second?).floor(),
            "ROUND" => {
                let scale = 10_f64.powf(second.unwrap_or(0.0).trunc());
                (first? * scale).round() / scale
            }
            "IF" => {
                if first? != 0.0 {
                    second?
                } else {
                    *values.get(2)?
                }
            }
            _ => return None,
        })
    }

    /// The values of an argument: cells have one each.
    fn argument(&mut self) -> Option<Vec<f64>> {
        if let Some(Token::Name(name)) = self.peek().cloned() {
            let next = self.tokens.get(self.at + 1);
            let ends =
                |token: Option<&Token>| matches!(token, Some(Token::Sign("," | ";" | ")")) | None);
            if let Some(Token::Name(cells)) = next {
                if ends(self.tokens.get(self.at + 2)) {
                    if let Some(values) = self.names.cells(Some(&name), cells) {
                        self.at += 2;
                        return Some(values);
                    }
                }
            }
            if ends(next) {
                if let Some(values) = self.names.cells(None, &name) {
                    self.at += 1;
                    return Some(values);
                }
            }
        }
        Some(vec![self.comparison()?])
    }
}

/// The rows and columns of a name such as `A1`, `B2:C5`, `A:A` or `2:3`, counted from 0. An
/// absent number means all of them.
pub(crate) fn cell_names(text: &str) -> Option<[(Option<usize>, Option<usize>); 2]> {
    let one = |text: &str| -> Option<(Option<usize>, Option<usize>)> {
        let end = text
            .find(|char: char| !char.is_ascii_alphabetic())
            .unwrap_or(text.len());
        let (letters, digits) = text.split_at(end);
        let column = letters.bytes().try_fold(0_usize, |column, letter| {
            (column < 1000)
                .then(|| column * 26 + usize::from(letter.to_ascii_uppercase() - b'A') + 1)
        })?;
        let row = match digits {
            "" => None,
            digits => Some(digits.parse::<usize>().ok()?.checked_sub(1)?),
        };
        let column = column.checked_sub(1);
        (row.is_some() || column.is_some()).then_some((row, column))
    };
    match text.split_once(':') {
        Some((first, last)) => Some([one(first)?, one(last)?]),
        None => {
            let (row, column) = one(text)?;
            // A word alone is no column.
            (row.is_some() && column.is_some()).then_some([(row, column); 2])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixed;

    impl Names for Fixed {
        fn cells(&self, table: Option<&str>, cells: &str) -> Option<Vec<f64>> {
            match (table, cells) {
                (None, "ABOVE") => Some(vec![1.0, 2.0, 3.0]),
                (Some("T"), "A1:B2") => Some(vec![10.0, 20.0]),
                (None, cells) => cell_names(cells).map(|_| vec![4.0]),
                _ => None,
            }
        }

        fn value(&self, name: &str) -> Option<f64> {
            (name == "Price").then_some(7.5)
        }
    }

    #[test]
    fn formulas() {
        for (text, value) in [
            ("1 + 2 * 3", 7.0),
            ("(1+2)*3^2", 27.0),
            ("-2^2", 4.0),
            ("1,234.5 + 1", 1235.5),
            ("10%", 0.1),
            ("SUM(ABOVE)", 6.0),
            ("AVERAGE(ABOVE) + A1", 6.0),
            ("SUM(T A1:B2, 5)", 35.0),
            ("COUNT(ABOVE,A1)", 4.0),
            ("IF(Price > 7, 1, 2)", 1.0),
            ("ROUND(2.345, 2)", 2.35),
            ("MOD(7,3)", 1.0),
            ("DEFINED(Nothing)", 0.0),
            ("DEFINED(Price)", 1.0),
            ("MAX(1;5;3)", 5.0),
            ("NOT(1=1)", 0.0),
        ] {
            let result = evaluate(text, &Fixed).unwrap_or(f64::NAN);
            assert!((result - value).abs() < 0.006, "{text}: {result}");
        }
        for text in ["1 +", "1/0", "Nothing", "SUM(", "(1", "1 2", "#"] {
            assert_eq!(evaluate(text, &Fixed), None, "{text}");
        }
    }

    #[test]
    fn numbers_in_text() {
        for (text, value) in [
            ("$1,234.50", Some(1234.5)),
            ("(12)", Some(-12.0)),
            ("-3 kg", Some(-3.0)),
            ("15%", Some(0.15)),
            ("none", None),
            (".5", Some(0.5)),
        ] {
            assert_eq!(number_in(text), value, "{text}");
        }
        assert_eq!(cell_names("B3"), Some([(Some(2), Some(1)); 2]));
        assert_eq!(cell_names("A:B"), Some([(None, Some(0)), (None, Some(1))]));
        assert_eq!(cell_names("TOTAL"), None);
    }
}
