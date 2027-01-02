//! The statements of Visual Basic 6 that draw: `Line (0, 0)-Step(10, 5), vbRed, BF` and its kin.
//!
//! They become calls of the methods with these names. The first argument says what stood in the
//! source beside the numbers, and a place that was left out is zero.

use super::{Parsed, Parser};
use crate::{Argument, Expression, ExpressionKind as E, Keyword as K, Literal, Span, Symbol as S, Token, TokenKind};

/// A method whose arguments have a form of their own.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Drawing {
    Line,
    Circle,
    Dot,
    Scale,
}

/// What the first argument is the sum of: `Step` before the first and the second place, no first
/// place at all, and the letters behind the color of a line.
const FIRST_STEP: i16 = 1;
const NO_FIRST: i16 = 2;
const SECOND_STEP: i16 = 4;
const BOX: i16 = 8;
const FILLED: i16 = 16;

fn argument(span: Span, kind: E) -> Argument {
    Argument { name: None, value: Some(Expression { span, kind }), is_by_value: false }
}

fn is_end(token: &Token) -> bool {
    token.kind == TokenKind::Line || token.is(S::Colon) || token.keyword() == Some(K::Else)
}

impl Parser<'_> {
    /// Whether what follows the name of a method is a place, as only the methods that draw have it.
    pub(super) fn drawing(&self, name: &str) -> Option<Drawing> {
        let drawing = match name.len() {
            4 if name.eq_ignore_ascii_case("Line") => Drawing::Line,
            4 if name.eq_ignore_ascii_case("PSet") => Drawing::Dot,
            5 if name.eq_ignore_ascii_case("Scale") => Drawing::Scale,
            6 if name.eq_ignore_ascii_case("Circle") => Drawing::Circle,
            _ => return None,
        };
        if self.is_word(K::Step) && self.behind(1).is_some_and(|next| next.is(S::Open)) {
            return Some(drawing);
        }
        if self.is(S::Minus) {
            let begins = self.behind(1).is_some_and(|next| next.is(S::Open) || next.keyword() == Some(K::Step));
            return (drawing == Drawing::Line && begins).then_some(drawing);
        }
        if !self.is(S::Open) {
            return None;
        }
        // `Line(1, 2) = 5` is an array of the program, and `Scale (5)` its procedure.
        let (mut depth, mut commas, mut at) = (0, 0, 0);
        loop {
            let token = self.behind(at).filter(|token| !is_end(token))?;
            at += 1;
            depth += i32::from(token.is(S::Open)) - i32::from(token.is(S::Close));
            commas += i32::from(depth == 1 && token.is(S::Comma));
            if depth == 0 {
                break;
            }
        }
        let next = self.behind(at).filter(|token| !is_end(token));
        let is_comma = next.is_some_and(|next| next.is(S::Comma));
        let fits = match drawing {
            Drawing::Line | Drawing::Scale => next.is_some_and(|next| next.is(S::Minus)),
            Drawing::Circle => is_comma,
            Drawing::Dot => is_comma || next.is_none(),
        };
        (commas == 1 && fits).then_some(drawing)
    }

    /// `[Step](x, y)`. Says whether it is a step.
    fn place(&mut self, arguments: &mut Vec<Argument>) -> Parsed<bool> {
        let is_step = self.take_word(K::Step);
        self.expect(S::Open, "(")?;
        for (sign, text) in [(S::Comma, ","), (S::Close, ")")] {
            let value = self.expression()?;
            arguments.push(Argument { name: None, value: Some(value), is_by_value: false });
            self.expect(sign, text)?;
        }
        Ok(is_step)
    }

    /// The call of a method that draws, whose name was read.
    pub(super) fn draw(&mut self, callee: Expression, drawing: Drawing) -> Parsed<Expression> {
        let none = Span::new(callee.span.end, callee.span.end);
        let mut places = Vec::new();
        let mut flags = 0;
        if drawing == Drawing::Line && self.is(S::Minus) {
            flags |= NO_FIRST;
            places.extend([0; 2].map(|number| argument(none, E::Literal(Literal::Integer(number)))));
        } else if self.place(&mut places)? {
            flags |= FIRST_STEP;
        }
        if matches!(drawing, Drawing::Line | Drawing::Scale) {
            self.expect(S::Minus, "-")?;
            if self.place(&mut places)? {
                flags |= SECOND_STEP;
            }
        }
        if drawing == Drawing::Line {
            if self.take_if(S::Comma) {
                let color = if self.is(S::Comma) || self.is_end() { None } else { Some(self.expression()?) };
                places.push(Argument { name: None, value: color, is_by_value: false });
                if self.take_if(S::Comma) {
                    let letters = self.name()?;
                    flags |= match letters.text.to_ascii_uppercase().as_str() {
                        "B" => BOX,
                        "BF" => BOX | FILLED,
                        _ => return self.fail_at(letters.span, "Expected: B or BF"),
                    };
                }
            }
        } else if self.take_if(S::Comma) {
            places.extend(self.arguments(false)?);
        }
        let mut arguments = vec![argument(none, E::Literal(Literal::Integer(flags)))];
        arguments.extend(places);
        Ok(Expression { span: callee.span.to(self.before()), kind: E::Call(Box::new(callee), arguments) })
    }
}
