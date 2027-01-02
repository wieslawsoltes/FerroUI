//! `#If … #End If` and `#Const`: which lines a program has.

use crate::parser::Parser;
use crate::{
    fold, BinaryOperator as B, Expression, ExpressionKind, Keyword, Literal, Span, Symbol, SyntaxError, Token, TokenKind,
    UnaryOperator,
};
use rustc_hash::FxHashMap;
use std::rc::Rc;

/// A value of `#Const`.
#[derive(Clone, Debug, PartialEq)]
pub enum ConstantValue {
    Number(f64),
    Boolean(bool),
    Text(Rc<str>),
}

impl ConstantValue {
    fn number(&self) -> f64 {
        match self {
            Self::Number(number) => *number,
            Self::Boolean(is_true) => f64::from(-i8::from(*is_true)),
            Self::Text(text) => text.trim().parse().unwrap_or(0.0),
        }
    }
}

type Constants = FxHashMap<String, ConstantValue>;

fn evaluate(expression: &Expression, constants: &Constants) -> Option<ConstantValue> {
    use ConstantValue::{Boolean, Number, Text};
    Some(match &expression.kind {
        ExpressionKind::Literal(literal) => match literal {
            Literal::Boolean(is_true) => Boolean(*is_true),
            Literal::Integer(number) => Number(f64::from(*number)),
            Literal::Long(number) => Number(f64::from(*number)),
            Literal::LongLong(number) => Number(*number as f64),
            Literal::Single(number) => Number(f64::from(*number)),
            Literal::Double(number) | Literal::Date(number) => Number(*number),
            Literal::Currency(number) => Number(*number as f64 / 10_000.0),
            Literal::String(text) => Text(text.clone()),
            Literal::Empty | Literal::Null | Literal::Nothing => Number(0.0),
        },
        // A name that no one gave a value is empty.
        ExpressionKind::Name(name) => constants.get(&fold(&name.text)).cloned().unwrap_or(Number(0.0)),
        ExpressionKind::Group(inner) => evaluate(inner, constants)?,
        ExpressionKind::Unary(operator, inner) => {
            let value = evaluate(inner, constants)?;
            match operator {
                UnaryOperator::Negate => Number(-value.number()),
                UnaryOperator::Plus => value,
                UnaryOperator::Not => match value {
                    Boolean(is_true) => Boolean(!is_true),
                    value => Number(!(value.number() as i64) as f64),
                },
            }
        }
        ExpressionKind::Binary(operator, left, right) => {
            let (left, right) = (evaluate(left, constants)?, evaluate(right, constants)?);
            let (one, two) = (left.number(), right.number());
            let order = match (&left, &right) {
                (Text(left), Text(right)) => left.partial_cmp(right),
                _ => one.partial_cmp(&two),
            };
            let bits = |change: fn(i64, i64) -> i64| match (&left, &right) {
                (Boolean(_), Boolean(_)) => Boolean(change(one as i64, two as i64) != 0),
                _ => Number(change(one as i64, two as i64) as f64),
            };
            match operator {
                B::Power => Number(one.powf(two)),
                B::Multiply => Number(one * two),
                B::Divide if two != 0.0 => Number(one / two),
                B::DivideWhole if two.round() != 0.0 => Number((one.round() / two.round()).trunc()),
                B::Modulo if two.round() != 0.0 => Number(one.round() % two.round()),
                B::Divide | B::DivideWhole | B::Modulo => return None,
                B::Add => Number(one + two),
                B::Subtract => Number(one - two),
                B::Equal => Boolean(order?.is_eq()),
                B::Unequal => Boolean(order?.is_ne()),
                B::Less => Boolean(order?.is_lt()),
                B::Greater => Boolean(order?.is_gt()),
                B::LessEqual => Boolean(order?.is_le()),
                B::GreaterEqual => Boolean(order?.is_ge()),
                B::And => bits(|one, two| one & two),
                B::Or => bits(|one, two| one | two),
                B::Xor => bits(|one, two| one ^ two),
                B::Equivalent => bits(|one, two| !(one ^ two)),
                B::Implies => bits(|one, two| !one | two),
                B::Join | B::Like | B::Is => return None,
            }
        }
        _ => return None,
    })
}

/// A `#If` around a line.
struct Condition {
    span: Span,
    is_included: bool,
    /// One of its branches was included.
    is_done: bool,
    had_else: bool,
}

/// Leaves out the lines with directives, and those that their conditions exclude.
pub(crate) fn apply(
    source: &str,
    tokens: Vec<Token>,
    known: &[(Rc<str>, ConstantValue)],
    errors: &mut Vec<SyntaxError>,
) -> Vec<Token> {
    let begins = |tokens: &[Token]| tokens.first().is_some_and(|first| first.is(Symbol::Hash));
    if !tokens.split(|token| token.kind == TokenKind::Line).any(begins) {
        return tokens;
    }
    let mut constants: Constants = known.iter().map(|(name, value)| (fold(name), value.clone())).collect();
    let mut conditions: Vec<Condition> = Vec::new();
    let mut kept = Vec::with_capacity(tokens.len());
    for line in tokens.split_inclusive(|token| token.kind == TokenKind::Line) {
        let is_included = conditions.iter().all(|condition| condition.is_included);
        let keyword = line.get(1).filter(|_| begins(line)).and_then(Token::keyword);
        let Some(keyword) = keyword else {
            if is_included {
                kept.extend_from_slice(line);
            }
            continue;
        };
        let span = line[0].span.to(line.iter().rev().find(|token| token.kind != TokenKind::Line).unwrap_or(&line[0]).span);
        let mut fail = |message: &str| errors.push(SyntaxError { span, message: message.to_owned() });
        let mut condition = |constants: &Constants| {
            let end = line.iter().position(|token| token.keyword() == Some(Keyword::Then));
            let parts = line.get(2..end.unwrap_or(line.len())).unwrap_or_default().to_vec();
            let (expression, mistakes) = Parser::new(source, parts).whole_expression();
            let value = evaluate(&expression, constants).filter(|_| mistakes.is_empty() && end.is_some());
            if value.is_none() {
                fail("Syntax error");
            }
            value.is_some_and(|value| value.number() != 0.0)
        };
        match keyword {
            Keyword::Const if is_included => {
                let name = line.get(2).filter(|token| matches!(token.kind, TokenKind::Word(_)));
                let is_equal = line.get(3).is_some_and(|token| token.is(Symbol::Equal));
                let (expression, mistakes) = Parser::new(source, line.get(4..).unwrap_or_default().to_vec()).whole_expression();
                match (name, evaluate(&expression, &constants)) {
                    (Some(name), Some(value)) if is_equal && mistakes.is_empty() => {
                        constants.insert(fold(name.span.of(source)), value);
                    }
                    _ => fail("Syntax error"),
                }
            }
            Keyword::Const => {}
            Keyword::If => {
                let is_true = is_included && condition(&constants);
                conditions.push(Condition { span, is_included: is_true, is_done: is_true || !is_included, had_else: false });
            }
            Keyword::ElseIf | Keyword::Else => {
                let is_outer = conditions.iter().rev().skip(1).all(|outer| outer.is_included);
                let Some(last) = conditions.last_mut().filter(|last| !last.had_else) else {
                    fail("#Else without #If");
                    continue;
                };
                let is_else = keyword == Keyword::Else;
                last.had_else = is_else;
                let was_done = last.is_done;
                last.is_included = is_outer && !was_done && (is_else || condition(&constants));
                last.is_done |= last.is_included;
            }
            Keyword::End | Keyword::EndIf => {
                if conditions.pop().is_none() {
                    fail("#End If without #If");
                }
            }
            _ if is_included => fail("Syntax error"),
            _ => {}
        }
    }
    for open in conditions {
        errors.push(SyntaxError { span: open.span, message: "#If without #End If".to_owned() });
    }
    kept
}
