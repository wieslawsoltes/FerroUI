//! Expressions, and the names of types.

use super::{Failed, Parsed, Parser, MOST_OPERATORS};
use crate::{
    Argument, BasicType, BinaryOperator as B, Expression, ExpressionKind as E, Keyword as K, Literal, Span, Symbol as S, Token,
    TokenKind, TypeName, TypeNameKind, UnaryOperator,
};

/// How tight operators bind.
const NOT: u8 = 6;
const COMPARE: u8 = 7;
const POWER: u8 = 14;

fn operator(token: Token) -> Option<(B, u8)> {
    Some(match token.kind {
        TokenKind::Word(Some(word)) => match word {
            K::Imp => (B::Implies, 1),
            K::Eqv => (B::Equivalent, 2),
            K::Xor => (B::Xor, 3),
            K::Or => (B::Or, 4),
            K::And => (B::And, 5),
            K::Like => (B::Like, COMPARE),
            K::Is => (B::Is, COMPARE),
            K::Mod => (B::Modulo, 10),
            _ => return None,
        },
        TokenKind::Symbol(symbol) => match symbol {
            S::Ampersand => (B::Join, 8),
            S::Plus => (B::Add, 9),
            S::Minus => (B::Subtract, 9),
            S::Backslash => (B::DivideWhole, 11),
            S::Star => (B::Multiply, 12),
            S::Slash => (B::Divide, 12),
            S::Caret => (B::Power, POWER),
            symbol => (comparison(symbol)?, COMPARE),
        },
        _ => return None,
    })
}

pub(super) fn comparison(symbol: S) -> Option<B> {
    Some(match symbol {
        S::Equal => B::Equal,
        S::Unequal => B::Unequal,
        S::Less => B::Less,
        S::Greater => B::Greater,
        S::LessEqual => B::LessEqual,
        S::GreaterEqual => B::GreaterEqual,
        _ => return None,
    })
}

/// The value of a number as it is written.
fn number_of(text: &str) -> Option<Literal> {
    let text = text.trim();
    let sign = text.chars().last().filter(|sign| !sign.is_ascii_alphanumeric() && *sign != '.');
    let digits = if sign.is_some() { &text[..text.len() - 1] } else { text };
    if let Some(digits) = digits.strip_prefix('&') {
        let (digits, radix) = match digits.as_bytes().first()? {
            b'h' | b'H' => (&digits[1..], 16),
            b'o' | b'O' => (&digits[1..], 8),
            _ => (digits, 8),
        };
        let value = u64::from_str_radix(digits, radix).ok()?;
        return match sign {
            Some('^') => Some(Literal::LongLong(value as i64)),
            Some('&') => u32::try_from(value).ok().map(|value| Literal::Long(value as i32)),
            Some('%') => u16::try_from(value).ok().map(|value| Literal::Integer(value as i16)),
            Some(_) => None,
            None => Some(match (u16::try_from(value), u32::try_from(value)) {
                (Ok(value), _) => Literal::Integer(value as i16),
                (_, Ok(value)) => Literal::Long(value as i32),
                _ => Literal::LongLong(value as i64),
            }),
        };
    }
    let is_whole = digits.bytes().all(|digit| digit.is_ascii_digit());
    let real: f64 = digits.replace(['d', 'D'], "e").parse().ok().filter(|value: &f64| value.is_finite())?;
    match sign {
        Some('%') => digits.parse().ok().map(Literal::Integer),
        Some('&') => digits.parse().ok().map(Literal::Long),
        Some('^') => digits.parse().ok().map(Literal::LongLong),
        Some('!') => Some(Literal::Single(real as f32)),
        Some('@') => {
            let value = (real * 10_000.0).round_ties_even();
            (value.abs() < 9.2e18).then_some(Literal::Currency(value as i64))
        }
        Some('#') => Some(Literal::Double(real)),
        Some(_) => None,
        None if is_whole => Some(match (digits.parse::<i16>(), digits.parse::<i32>()) {
            (Ok(value), _) => Literal::Integer(value),
            (_, Ok(value)) => Literal::Long(value),
            _ => Literal::Double(real),
        }),
        None => Some(Literal::Double(real)),
    }
}

impl Parser<'_> {
    pub(super) fn expression(&mut self) -> Parsed<Expression> {
        self.binary(1)
    }

    fn binary(&mut self, least: u8) -> Parsed<Expression> {
        let mut left = self.deeper(Self::unary)?;
        let mut count = 0;
        while let Some((operator, level)) = self.token().and_then(operator).filter(|(_, level)| *level >= least) {
            count += 1;
            if count > MOST_OPERATORS {
                return self.fail("Expression too complex");
            }
            self.at += 1;
            let right = self.deeper(|parser| parser.binary(level + 1))?;
            let span = left.span.to(right.span);
            left = Expression { span, kind: E::Binary(operator, Box::new(left), Box::new(right)) };
        }
        Ok(left)
    }

    fn unary(&mut self) -> Parsed<Expression> {
        let start = self.here();
        let (operator, level) = if self.take_word(K::Not) {
            (UnaryOperator::Not, NOT + 1)
        } else if self.take_if(S::Minus) {
            (UnaryOperator::Negate, POWER)
        } else if self.take_if(S::Plus) {
            (UnaryOperator::Plus, POWER)
        } else {
            return self.postfix(false);
        };
        let inner = self.binary(level)?;
        // `-32768` is a number of its own, as its positive one is too large.
        if operator == UnaryOperator::Negate && inner.kind == E::Literal(Literal::Long(32_768)) {
            return Ok(Expression { span: start.to(inner.span), kind: E::Literal(Literal::Integer(i16::MIN)) });
        }
        Ok(Expression { span: start.to(inner.span), kind: E::Unary(operator, Box::new(inner)) })
    }

    /// Whether the next sign belongs to what is before it: it is right behind, or the line goes on.
    fn is_attached(&self) -> bool {
        let Some(token) = self.token() else { return false };
        let gap = Span::new(self.before().end, token.span.start).of(self.source);
        !token.is_apart || gap.contains(['\n', '\r'])
    }

    /// A value with its members, items and arguments. In a statement a member called `Print` ends
    /// it, as the list behind it has a form of its own, and so do the methods that draw.
    pub(super) fn postfix(&mut self, is_statement: bool) -> Parsed<Expression> {
        let mut value = self.primary()?;
        let mut count = 0;
        if matches!(&value.kind, E::Name(name) | E::Member(None, name) if is_statement && self.drawing(&name.text).is_some()) {
            return Ok(value);
        }
        loop {
            count += 1;
            if count > MOST_OPERATORS {
                return self.fail("Expression too complex");
            }
            let start = value.span;
            let kind = if self.is(S::Dot) && self.is_attached() {
                self.at += 1;
                let name = self.member_name()?;
                let is_print = is_statement && (name.text.eq_ignore_ascii_case("Print") || self.drawing(&name.text).is_some());
                value = Expression { span: start.to(name.span), kind: E::Member(Some(Box::new(value)), name) };
                if is_print {
                    return Ok(value);
                }
                continue;
            } else if self.is(S::Bang) && self.is_attached() {
                self.at += 1;
                E::Item(Some(Box::new(value)), self.member_name()?)
            } else if self.is(S::Open) {
                self.at += 1;
                let arguments = self.arguments(true)?;
                self.expect(S::Close, ")")?;
                E::Call(Box::new(value), arguments)
            } else {
                return Ok(value);
            };
            value = Expression { span: start.to(self.before()), kind };
        }
    }

    /// The array of `ReDim state.items(2).names(5)`, up to its bounds.
    pub(super) fn resized(&mut self) -> Parsed<Expression> {
        let mut value = self.primary()?;
        loop {
            let start = value.span;
            let kind = if self.is(S::Dot) && self.is_attached() {
                self.at += 1;
                E::Member(Some(Box::new(value)), self.member_name()?)
            } else if self.is(S::Open) && self.goes_on_behind_parentheses() {
                self.at += 1;
                let arguments = self.arguments(true)?;
                self.expect(S::Close, ")")?;
                E::Call(Box::new(value), arguments)
            } else {
                return Ok(value);
            };
            value = Expression { span: start.to(self.before()), kind };
        }
    }

    /// Whether a member comes behind the parentheses that begin here.
    fn goes_on_behind_parentheses(&self) -> bool {
        let mut depth = 0;
        let mut at = 0;
        while let Some(token) = self.behind(at).filter(|token| token.kind != TokenKind::Line) {
            at += 1;
            depth += i32::from(token.is(S::Open)) - i32::from(token.is(S::Close));
            if depth == 0 {
                return self.behind(at).is_some_and(|next| next.is(S::Dot) || next.is(S::Open));
            }
        }
        false
    }

    /// Arguments with commas between them, up to a closing parenthesis or the end of the statement.
    pub(super) fn arguments(&mut self, is_in_parentheses: bool) -> Parsed<Vec<Argument>> {
        let is_over = |parser: &Self| if is_in_parentheses { parser.is(S::Close) } else { parser.is_end() };
        let mut arguments = Vec::new();
        if is_over(self) {
            return Ok(arguments);
        }
        loop {
            let is_named = self.behind(1).is_some_and(|token| token.is(S::Assign));
            let name = if is_named { Some(self.member_name()?) } else { None };
            self.at += usize::from(is_named);
            let is_by_value = self.take_word(K::ByVal);
            // `Input(5, #1)` can have the sign of a file.
            self.take_if(S::Hash);
            let is_left_out = !is_named && !is_by_value && (self.is(S::Comma) || is_over(self));
            let value = if is_left_out { None } else { Some(self.expression()?) };
            arguments.push(Argument { name, value, is_by_value });
            if !self.take_if(S::Comma) {
                return Ok(arguments);
            }
        }
    }

    fn primary(&mut self) -> Parsed<Expression> {
        let Some(token) = self.token().filter(|token| token.kind != TokenKind::Line) else {
            return self.fail("Expected: expression");
        };
        let span = token.span;
        let literal = |parser: &mut Self, value: Literal| {
            parser.at += 1;
            Ok(Expression { span, kind: E::Literal(value) })
        };
        match token.kind {
            TokenKind::Number => match number_of(span.of(self.source)) {
                Some(value) => literal(self, value),
                None => self.fail("Overflow"),
            },
            TokenKind::String => {
                let text = span.of(self.source);
                let inner = text[1..].strip_suffix('"').unwrap_or(&text[1..]);
                literal(self, Literal::String(inner.replace("\"\"", "\"").into()))
            }
            TokenKind::Date => {
                let text = span.of(self.source).trim_matches('#');
                literal(self, Literal::Date(crate::date::parse_date(text, 1900).unwrap_or(0.0)))
            }
            TokenKind::Bracketed => {
                self.at += 1;
                Ok(Expression { span, kind: E::Bracketed(span.of(self.source).trim_matches(['[', ']']).into()) })
            }
            TokenKind::Symbol(S::Open) => {
                self.at += 1;
                let inner = self.expression()?;
                self.expect(S::Close, ")")?;
                Ok(Expression { span: span.to(self.before()), kind: E::Group(Box::new(inner)) })
            }
            TokenKind::Symbol(S::Dot) => {
                self.at += 1;
                let name = self.member_name()?;
                Ok(Expression { span: span.to(name.span), kind: E::Member(None, name) })
            }
            TokenKind::Symbol(S::Bang) => {
                self.at += 1;
                let name = self.member_name()?;
                Ok(Expression { span: span.to(name.span), kind: E::Item(None, name) })
            }
            TokenKind::Word(keyword) => match keyword {
                Some(K::True) => literal(self, Literal::Boolean(true)),
                Some(K::False) => literal(self, Literal::Boolean(false)),
                Some(K::Nothing) => literal(self, Literal::Nothing),
                Some(K::Null) => literal(self, Literal::Null),
                Some(K::Empty) => literal(self, Literal::Empty),
                Some(K::Me) => {
                    self.at += 1;
                    Ok(Expression { span, kind: E::Me })
                }
                Some(K::New) => {
                    self.at += 1;
                    let of = self.type_name()?;
                    Ok(Expression { span: span.to(of.span), kind: E::New(of) })
                }
                Some(K::TypeOf) => {
                    self.at += 1;
                    let object = self.postfix(false)?;
                    self.expect_word(K::Is)?;
                    let of = self.type_name()?;
                    Ok(Expression { span: span.to(of.span), kind: E::IsType(Box::new(object), of) })
                }
                Some(K::AddressOf) => {
                    self.at += 1;
                    let procedure = self.postfix(false)?;
                    Ok(Expression { span: span.to(procedure.span), kind: E::AddressOf(Box::new(procedure)) })
                }
                keyword if keyword.is_none_or(K::is_value) => {
                    self.at += 1;
                    Ok(Expression { span, kind: E::Name(self.name_of(token)) })
                }
                _ => self.fail("Expected: expression"),
            },
            _ => self.fail("Expected: expression"),
        }
    }

    /// A type behind `As`, `New` or `Is`.
    pub(super) fn type_name(&mut self) -> Parsed<TypeName> {
        let start = self.here();
        let basic = match self.keyword() {
            Some(K::Boolean) => Some(BasicType::Boolean),
            Some(K::Byte) => Some(BasicType::Byte),
            Some(K::Integer) => Some(BasicType::Integer),
            Some(K::Long) => Some(BasicType::Long),
            Some(K::LongLong) => Some(BasicType::LongLong),
            Some(K::LongPtr) => Some(BasicType::LongPtr),
            Some(K::Single) => Some(BasicType::Single),
            Some(K::Double) => Some(BasicType::Double),
            Some(K::Currency) => Some(BasicType::Currency),
            Some(K::Date) => Some(BasicType::Date),
            Some(K::String) => Some(BasicType::String),
            Some(K::Variant) => Some(BasicType::Variant),
            Some(K::Any) => Some(BasicType::Any),
            Some(K::Object) if !self.behind(1).is_some_and(|token| token.is(S::Dot)) => Some(BasicType::Object),
            _ => None,
        };
        let kind = match basic {
            Some(BasicType::String) if self.behind(1).is_some_and(|token| token.is(S::Star)) => {
                self.at += 2;
                TypeNameKind::FixedString(Box::new(self.postfix(false)?))
            }
            Some(basic) => {
                self.at += 1;
                TypeNameKind::Basic(basic)
            }
            None => {
                let mut names = vec![self.name()?];
                while self.is(S::Dot) {
                    self.at += 1;
                    names.push(self.member_name()?);
                }
                TypeNameKind::Named(names)
            }
        };
        let span = start.to(self.before());
        Ok(TypeName { kind, span, is_new: false, is_array: false })
    }

    /// `As [New] type`, where it is there. A list of indexes behind the type makes it an array.
    pub(super) fn as_type(&mut self) -> Parsed<Option<TypeName>> {
        if !self.take_word(K::As) {
            return Ok(None);
        }
        let is_new = self.take_word(K::New);
        let mut of = self.type_name()?;
        of.is_new = is_new;
        if self.is(S::Open) && self.behind(1).is_some_and(|token| token.is(S::Close)) {
            self.at += 2;
            of.is_array = true;
        }
        Ok(Some(of))
    }

    pub(super) fn string(&mut self) -> Parsed<std::rc::Rc<str>> {
        if self.token().is_some_and(|token| token.kind == TokenKind::String) {
            if let E::Literal(Literal::String(text)) = self.primary()?.kind {
                return Ok(text);
            }
        }
        self.fail::<()>("Expected: string constant")?;
        Err(Failed)
    }
}
