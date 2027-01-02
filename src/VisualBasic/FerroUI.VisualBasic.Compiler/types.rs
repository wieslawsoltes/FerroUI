//! The types of results.

use ferroui_visualbasic_runtime::{Outcome, Type, Value};
use ferroui_visualbasic_syntax::{BasicType, BinaryOperator as B, Literal, UnaryOperator};

/// The value of a literal.
pub(crate) fn literal(literal: &Literal) -> Value {
    match literal {
        Literal::Empty => Value::Empty,
        Literal::Null => Value::Null,
        Literal::Nothing => Value::NOTHING,
        Literal::Boolean(value) => Value::Boolean(*value),
        Literal::Integer(value) => Value::Integer(*value),
        Literal::Long(value) => Value::Long(*value),
        Literal::LongLong(value) => Value::LongLong(*value),
        Literal::Single(value) => Value::Single(*value),
        Literal::Double(value) => Value::Double(*value),
        Literal::Currency(value) => Value::Currency(*value),
        Literal::Date(value) => Value::Date(*value),
        Literal::String(text) => Value::text(&**text),
    }
}

pub(crate) fn of_basic(of: BasicType) -> Type {
    match of {
        BasicType::Boolean => Type::Boolean,
        BasicType::Byte => Type::Byte,
        BasicType::Integer => Type::Integer,
        BasicType::Long => Type::Long,
        BasicType::LongLong | BasicType::LongPtr => Type::LongLong,
        BasicType::Single => Type::Single,
        BasicType::Double => Type::Double,
        BasicType::Currency => Type::Currency,
        BasicType::Decimal => Type::Decimal,
        BasicType::Date => Type::Date,
        BasicType::String => Type::String,
        BasicType::Object => Type::Object,
        BasicType::Variant | BasicType::Any => Type::Variant,
    }
}

pub(crate) fn is_object(kind: &Type) -> bool {
    matches!(kind, Type::Object | Type::Class(_))
}

/// Whether the value of an expression of the type is known to be a number or a text.
pub(crate) fn is_plain(kind: &Type) -> bool {
    !matches!(kind, Type::Variant | Type::Object | Type::Class(_) | Type::Record(_) | Type::Array(_))
}

pub(crate) fn is_number(kind: &Type) -> bool {
    is_plain(kind) && !matches!(kind, Type::String | Type::Fixed(_) | Type::Date)
}

/// Whether the machine compares the type as a `Long`.
pub(crate) fn is_small(kind: &Type) -> bool {
    matches!(kind, Type::Byte | Type::Integer | Type::Long)
}

/// A value of a type, to ask the operators for the type of their result.
fn sample(kind: &Type) -> Value {
    match kind {
        Type::Boolean => Value::TRUE,
        Type::Byte => Value::Byte(1),
        Type::Integer => Value::Integer(1),
        Type::Long => Value::Long(1),
        Type::LongLong => Value::LongLong(1),
        Type::Single => Value::Single(1.0),
        Type::Double => Value::Double(1.0),
        Type::Currency => Value::Currency(10_000),
        Type::Decimal => Value::from(ferroui_visualbasic_runtime::Decimal::from_i64(1)),
        Type::Date => Value::Date(1.0),
        _ => Value::text("1"),
    }
}

/// Uses an operator on values as variants do.
pub(crate) fn operate(operator: B, one: &Value, two: &Value, compares_text: bool) -> Outcome {
    let order = |fits: fn(std::cmp::Ordering) -> bool| {
        Ok(one.order(two, compares_text)?.map_or(Value::Null, |order| Value::Boolean(fits(order))))
    };
    match operator {
        B::Power => one.power(two),
        B::Multiply => one.multiply(two),
        B::Divide => one.divide(two),
        B::DivideWhole => one.divide_whole(two),
        B::Modulo => one.modulo(two),
        B::Add => one.add(two),
        B::Subtract => one.subtract(two),
        B::Join => one.join(two),
        B::Equal => order(std::cmp::Ordering::is_eq),
        B::Unequal => order(std::cmp::Ordering::is_ne),
        B::Less => order(std::cmp::Ordering::is_lt),
        B::Greater => order(std::cmp::Ordering::is_gt),
        B::LessEqual => order(std::cmp::Ordering::is_le),
        B::GreaterEqual => order(std::cmp::Ordering::is_ge),
        B::Like => one.like(two, compares_text),
        B::And => one.and(two),
        B::Or => one.or(two),
        B::Xor => one.xor(two),
        B::Equivalent => one.equivalent(two),
        B::Implies => one.implies(two),
        B::Is => Err(ferroui_visualbasic_runtime::Fault::error(424)),
    }
}

/// The type of what an operator gives for two types. It is a variant where one of them is.
pub(crate) fn result_of(operator: B, one: &Type, two: &Type) -> Type {
    if operator == B::Is {
        return Type::Boolean;
    }
    if !is_plain(one) || !is_plain(two) {
        return Type::Variant;
    }
    if operator.is_comparison() || operator == B::Like {
        return Type::Boolean;
    }
    operate(operator, &sample(one), &sample(two), false).map_or(Type::Variant, |value| value.kind())
}

pub(crate) fn result_of_unary(operator: UnaryOperator, kind: &Type) -> Type {
    if !is_plain(kind) {
        return Type::Variant;
    }
    let value = match operator {
        UnaryOperator::Negate => sample(kind).negate(),
        UnaryOperator::Not => sample(kind).not(),
        UnaryOperator::Plus => return if is_number(kind) || *kind == Type::Date { kind.clone() } else { Type::Double },
    };
    value.map_or(Type::Variant, |value| value.kind())
}
