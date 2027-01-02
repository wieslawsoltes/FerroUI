//! The formulas of animations (`fmla`, and the values with `#ppt_x` and its like).

/// What the variables of a formula stand for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Variables {
    /// `$`: the value between two key frames.
    pub input: f64,
    /// The middle of the shape before it was animated, as parts of the slide.
    pub x: f64,
    pub y: f64,
    /// Its size, as parts of the slide.
    pub width: f64,
    pub height: f64,
    /// Its rotation in degrees.
    pub rotation: f64,
}

struct Parser<'a> {
    text: &'a [u8],
    at: usize,
    variables: &'a Variables,
    depth: u32,
}

impl Parser<'_> {
    fn peek(&mut self) -> Option<u8> {
        while self.text.get(self.at).is_some_and(u8::is_ascii_whitespace) {
            self.at += 1;
        }
        self.text.get(self.at).copied()
    }

    fn take(&mut self, character: u8) -> bool {
        let found = self.peek() == Some(character);
        self.at += usize::from(found);
        found
    }

    fn sum(&mut self) -> Option<f64> {
        let mut value = self.product()?;
        while let Some(operator @ (b'+' | b'-')) = self.peek() {
            self.at += 1;
            let other = self.product()?;
            value = if operator == b'+' { value + other } else { value - other };
        }
        Some(value)
    }

    fn product(&mut self) -> Option<f64> {
        let mut value = self.power()?;
        while let Some(operator @ (b'*' | b'/' | b'%')) = self.peek() {
            self.at += 1;
            let other = self.power()?;
            value = match operator {
                b'*' => value * other,
                b'/' => value / other,
                _ => value % other,
            };
        }
        Some(value)
    }

    fn power(&mut self) -> Option<f64> {
        let base = self.unary()?;
        Some(if self.take(b'^') { base.powf(self.unary()?) } else { base })
    }

    fn unary(&mut self) -> Option<f64> {
        // Each level of parentheses comes through here, and a file can have any number of them.
        self.depth += 1;
        if self.depth > 64 {
            return None;
        }
        let value = if self.take(b'-') {
            self.unary().map(|value| -value)
        } else if self.take(b'+') {
            self.unary()
        } else {
            self.factor()
        };
        self.depth -= 1;
        value
    }

    fn factor(&mut self) -> Option<f64> {
        if self.take(b'(') {
            let value = self.sum()?;
            return self.take(b')').then_some(value);
        }
        if self.take(b'$') {
            return Some(self.variables.input);
        }
        self.take(b'#');
        let (start, first) = (self.at, self.peek()?);
        if first.is_ascii_digit() || first == b'.' {
            return self.number();
        }
        while self.text.get(self.at).is_some_and(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.')) {
            self.at += 1;
        }
        let name = std::str::from_utf8(&self.text[start..self.at]).ok()?;
        let variables = self.variables;
        match name.trim_start() {
            "ppt_x" => return Some(variables.x),
            "ppt_y" => return Some(variables.y),
            "ppt_w" => return Some(variables.width),
            "ppt_h" => return Some(variables.height),
            "ppt_r" | "style.rotation" => return Some(variables.rotation),
            "pi" => return Some(std::f64::consts::PI),
            "e" => return Some(std::f64::consts::E),
            _ => {}
        }
        if !self.take(b'(') {
            return None;
        }
        let one = self.sum()?;
        let two = if self.take(b',') { Some(self.sum()?) } else { None };
        if !self.take(b')') {
            return None;
        }
        Some(match name.trim_start() {
            "abs" => one.abs(),
            "acos" => one.acos(),
            "asin" => one.asin(),
            "atan" => one.atan(),
            "ceil" => one.ceil(),
            "cos" => one.cos(),
            "cosh" => one.cosh(),
            "deg" => one.to_degrees(),
            "exp" => one.exp(),
            "floor" => one.floor(),
            "ln" => one.ln(),
            "max" => one.max(two?),
            "min" => one.min(two?),
            "rad" => one.to_radians(),
            // The same frame looks the same every time it is drawn.
            "rand" => crate::reveal::scatter(one.to_bits() as u32) * one,
            "sin" => one.sin(),
            "sinh" => one.sinh(),
            "sqrt" => one.sqrt(),
            "tan" => one.tan(),
            "tanh" => one.tanh(),
            _ => return None,
        })
    }

    fn number(&mut self) -> Option<f64> {
        let start = self.at;
        let digits = |parser: &mut Self| {
            while parser.text.get(parser.at).is_some_and(|byte| byte.is_ascii_digit() || *byte == b'.') {
                parser.at += 1;
            }
        };
        digits(self);
        let end = self.at;
        if matches!(self.text.get(end), Some(b'e' | b'E')) {
            self.at += 1;
            if matches!(self.text.get(self.at), Some(b'-' | b'+')) {
                self.at += 1;
            }
            if self.text.get(self.at).is_some_and(u8::is_ascii_digit) {
                digits(self);
            } else {
                self.at = end;
            }
        }
        std::str::from_utf8(&self.text[start..self.at]).ok()?.parse().ok()
    }
}

/// The value of a formula; `None` when it cannot be read.
pub fn evaluate(formula: &str, variables: &Variables) -> Option<f64> {
    let mut parser = Parser { text: formula.as_bytes(), at: 0, variables, depth: 0 };
    let value = parser.sum()?;
    (parser.peek().is_none() && value.is_finite()).then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formulas_are_evaluated() {
        let variables = Variables { input: 0.5, x: 0.25, y: 0.4, width: 0.2, height: 0.1, rotation: 0.0 };
        let value = |formula: &str| evaluate(formula, &variables);
        let close = |formula: &str, expected: f64| {
            let value = value(formula).unwrap();
            assert!((value - expected).abs() < 1e-9, "{formula} is {value}");
        };
        close("#ppt_x", 0.25);
        close("1+#ppt_h/2", 1.05);
        close("0-#ppt_w/2", -0.1);
        close("#ppt_y-sin(pi*$)/3", 0.4 - 1.0 / 3.0);
        close("(-2^3)*-2+10%4", 18.0);
        close("max(1.5e1, 2)", 15.0);
        close(" #ppt_x + .1 ", 0.35);
        close("2*e", 2.0 * std::f64::consts::E);
        for wrong in ["", "1+", "(1", "foo(1)", "1 2", "1/0", "max(1)", "#ppt_q"] {
            assert_eq!(value(wrong), None, "{wrong}");
        }
        assert_eq!(value(&"(".repeat(100_000)), None);
        assert_eq!(value(&"-".repeat(100_000)), None);
    }
}
