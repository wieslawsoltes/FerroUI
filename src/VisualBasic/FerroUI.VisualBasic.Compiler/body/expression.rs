//! Values of expressions, and jumps that depend on them.

use super::bind::Bound;
use super::{At, Body, Label, LocalEntity, Operand, Want};
use crate::types::{is_number, is_object, is_plain, is_small, result_of, result_of_unary};
use crate::walk;
use crate::world::{Entity, Named};
use ferroui_visualbasic_runtime::{ClassInfo, Op, Type, Value};
use ferroui_visualbasic_syntax::{fold, BinaryOperator as B, Expression, ExpressionKind, Span, TypeName, UnaryOperator};

/// How a comparison sees a value.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Text,
    Number,
    Any,
}

fn side(kind: &Type) -> Side {
    match kind {
        Type::String | Type::Fixed(_) => Side::Text,
        kind if is_plain(kind) => Side::Number,
        _ => Side::Any,
    }
}

impl<'a> Body<'a> {
    /// The value of an expression. It is in the register that is wanted only where that is the
    /// last thing that happens, so that the expression can use the old value of it.
    pub(super) fn value(&mut self, expression: &'a Expression, want: &Want) -> Operand {
        let span = expression.span;
        if matches!(expression.kind, ExpressionKind::Unary(..) | ExpressionKind::Binary(..)) {
            if let Some(value) = self.fold(expression) {
                return Operand::constant(value);
            }
        }
        match &expression.kind {
            ExpressionKind::Literal(own) => Operand::constant(crate::types::literal(own)),
            ExpressionKind::Group(inner) => self.value(inner, want),
            ExpressionKind::Unary(operator, inner) => self.unary(*operator, inner, want),
            ExpressionKind::Binary(operator, one, two) => self.binary(*operator, one, two, want),
            ExpressionKind::IsType(object, of) => self.is_type(object, of, want),
            ExpressionKind::New(of) => self.new_object(of),
            ExpressionKind::AddressOf(inner) => self.address(inner),
            ExpressionKind::Mistake => self.wrong(),
            _ => {
                let bound = self.bind(expression);
                if let Bound::Use(of) = &bound {
                    if !self.has_result(of) {
                        self.problem(span, "Expected Function or variable");
                        return self.wrong();
                    }
                }
                self.read(bound, want)
            }
        }
    }

    /// The value of an expression for an operator: an object stands for its usual member.
    pub(super) fn operand(&mut self, expression: &'a Expression) -> Operand {
        let value = self.value(expression, &None);
        if matches!(value.kind, Type::Record(_) | Type::Array(_)) {
            self.problem(expression.span, "Type mismatch");
            return self.wrong();
        }
        if !value.can_be_object {
            return value;
        }
        match value.at {
            // The machine replaces the object in the register, which has to be one of our own.
            At::Register(from) => {
                let to = self.take(1);
                self.emit(Op::Plain { to, from });
                Operand::temporary(to, Type::Variant).plain()
            }
            _ => Operand { kind: Type::Variant, ..value },
        }
    }

    fn unary(&mut self, operator: UnaryOperator, inner: &'a Expression, want: &Want) -> Operand {
        let mark = self.free;
        let value = self.operand(inner);
        let kind = result_of_unary(operator, &value.kind);
        let from = self.register(&value);
        self.free = mark;
        match operator {
            UnaryOperator::Plus => {
                if value.kind == kind {
                    self.free = self.free.max(from.saturating_add(1).min(self.most));
                    return value;
                }
                let to = self.result(&kind, want);
                let place = self.type_place(&kind);
                self.emit(Op::Convert { to, from, kind: place });
                self.in_result(to, kind, want).plain()
            }
            UnaryOperator::Not => {
                let to = self.result(&kind, want);
                self.emit(Op::Not { to, from });
                self.in_result(to, kind, want).plain()
            }
            UnaryOperator::Negate => self.checked(&kind, want, |to| Op::Negate { to, from }),
        }
    }

    /// The result of an operator that can give another type when the numbers become too large.
    fn checked(&mut self, kind: &Type, want: &Want, op: impl FnOnce(u16) -> Op) -> Operand {
        let grows = matches!(kind, Type::Byte | Type::Integer | Type::Long | Type::LongLong | Type::Single);
        if !grows {
            let to = self.result(kind, want);
            self.emit(op(to));
            return self.in_result(to, kind.clone(), want).plain();
        }
        let from = self.take(1);
        self.emit(op(from));
        self.free = from;
        let to = self.result(kind, want);
        let place = self.type_place(kind);
        self.emit(Op::Convert { to, from, kind: place });
        self.in_result(to, kind.clone(), want).plain()
    }

    /// Whether the second expression can change the variable that the first one is.
    fn can_change(&self, one: &Expression, two: &'a Expression) -> bool {
        let ExpressionKind::Name(name) = &one.kind else { return false };
        let mut changes = false;
        walk::expressions(two, &mut |expression| {
            let ExpressionKind::Call(of, arguments) = &expression.kind else { return };
            let is_passed = arguments.iter().any(|argument| {
                matches!(&argument.value, Some(Expression { kind: ExpressionKind::Name(own), .. })
                    if ferroui_visualbasic_syntax::is_same_name(&own.text, &name.text))
            });
            changes |= is_passed && !self.is_variable(of);
        });
        changes
    }

    /// Whether the expression is a variable, whose arguments are indexes.
    fn is_variable(&self, expression: &Expression) -> bool {
        let ExpressionKind::Name(name) = &expression.kind else { return false };
        let folded = fold(&name.text);
        match self.names.get(&folded) {
            Some(entity) => matches!(entity, LocalEntity::Variable(_)),
            None => matches!(self.world.name(self.module, &folded), Named::Entity(_, Entity::Variable(_))),
        }
    }

    /// Both operands of an operator, from left to right.
    fn operands(&mut self, one: &'a Expression, two: &'a Expression) -> (Operand, Operand) {
        let mut first = self.operand(one);
        if let (At::Register(from), true) = (&first.at, self.can_change(one, two)) {
            let from = *from;
            let to = self.take(1);
            self.emit(Op::Copy { to, from });
            first.at = At::Temporary(to);
        }
        let second = self.operand(two);
        (first, second)
    }

    fn binary(&mut self, operator: B, one: &'a Expression, two: &'a Expression, want: &Want) -> Operand {
        let mark = self.free;
        if operator == B::Is {
            return self.is_same(one, two, want);
        }
        let (one, two) = self.operands(one, two);
        if operator.is_comparison() {
            let (one, two) = self.comparable(one, two);
            let kind = result_of(operator, &one.kind, &two.kind);
            let (one, two) = (self.register(&one), self.register(&two));
            self.free = mark;
            let to = self.result(&kind, want);
            self.emit(comparison(operator, self.compares_text, to, one, two));
            return self.in_result(to, kind, want).plain();
        }
        let kind = result_of(operator, &one.kind, &two.kind);
        let is_text = |operand: &Operand| side(&operand.kind) == Side::Text;
        if operator == B::Join || operator == B::Add && is_text(&one) && is_text(&two) {
            return self.join(one, two, kind, mark, want);
        }
        if let Some(operand) = self.add_small(operator, &one, &two, &kind, mark, want) {
            return operand;
        }
        if let Some(op) = typed(operator, &kind, (&one.kind, &two.kind)) {
            let (one, two) = (self.number(&one, &kind), self.number(&two, &kind));
            self.free = mark;
            let to = self.result(&kind, want);
            self.emit(op(to, one, two));
            return self.in_result(to, kind, want).plain();
        }
        let (one, two) = (self.register(&one), self.register(&two));
        self.free = mark;
        let compares_text = self.compares_text;
        let op = |to: u16| match operator {
            B::Power => Op::Power { to, one, two },
            B::Multiply => Op::Multiply { to, one, two },
            B::Divide => Op::Divide { to, one, two },
            B::DivideWhole => Op::DivideWhole { to, one, two },
            B::Modulo => Op::Modulo { to, one, two },
            B::Subtract => Op::Subtract { to, one, two },
            B::Like if compares_text => Op::LikeText { to, one, two },
            B::Like => Op::Like { to, one, two },
            B::And => Op::And { to, one, two },
            B::Or => Op::Or { to, one, two },
            B::Xor => Op::Xor { to, one, two },
            B::Equivalent => Op::Equivalent { to, one, two },
            B::Implies => Op::Implies { to, one, two },
            _ => Op::Add { to, one, two },
        };
        if matches!(operator, B::And | B::Or | B::Xor | B::Equivalent | B::Implies) {
            let to = self.result(&kind, want);
            self.emit(op(to));
            return self.in_result(to, kind, want).plain();
        }
        self.checked(&kind, want, op)
    }

    /// The register of a number for an operator of a type. A constant has that type already.
    fn number(&mut self, value: &Operand, kind: &Type) -> u16 {
        if let At::Constant(constant) = &value.at {
            if let Ok(constant) = constant.to_kind(kind, 1900) {
                return self.constant(&constant);
            }
        }
        self.register(value)
    }

    /// Joins texts. The result of a join is made longer, so that a chain of them copies nothing
    /// twice.
    fn join(&mut self, one: Operand, two: Operand, kind: Type, mark: u16, want: &Want) -> Operand {
        if let At::Temporary(to) = one.at {
            let from = self.register(&two);
            self.emit(Op::Append { to, from });
            self.free = to + 1;
            return Operand::temporary(to, kind).plain();
        }
        let (one, two) = (self.register(&one), self.register(&two));
        self.free = mark;
        let to = self.result(&kind, want);
        self.emit(Op::Join { to, one, two });
        self.in_result(to, kind, want).plain()
    }

    /// Adds a small number to a `Long`, as loops do.
    fn add_small(&mut self, operator: B, one: &Operand, two: &Operand, kind: &Type, mark: u16, want: &Want) -> Option<Operand> {
        if *kind != Type::Long || !matches!(operator, B::Add | B::Subtract) {
            return None;
        }
        let small = |operand: &Operand| match &operand.at {
            At::Constant(value @ (Value::Integer(_) | Value::Long(_))) => {
                value.to_i32().ok().filter(|value| (-32_000..=32_000).contains(value))
            }
            _ => None,
        };
        let (from, value) = match (small(one), small(two)) {
            (_, Some(value)) => (one, if operator == B::Add { value } else { -value }),
            (Some(value), _) if operator == B::Add => (two, value),
            _ => return None,
        };
        if !is_small(&from.kind) {
            return None;
        }
        let from = self.register(from);
        self.free = mark;
        let to = self.result(kind, want);
        self.emit(Op::AddSmall { to, one: from, value: value as i16 as u16 });
        Some(self.in_result(to, kind.clone(), want).plain())
    }

    /// Makes two values of the kind that a comparison of their types needs.
    fn comparable(&mut self, one: Operand, two: Operand) -> (Operand, Operand) {
        match (side(&one.kind), side(&two.kind)) {
            (Side::Text | Side::Any, Side::Number) => (self.as_number(one), two),
            (Side::Number, Side::Text | Side::Any) => (one, self.as_number(two)),
            (Side::Any, Side::Text) => (self.as_text(one), two),
            (Side::Text, Side::Any) => (one, self.as_text(two)),
            _ => (one, two),
        }
    }

    fn as_number(&mut self, value: Operand) -> Operand {
        let from = self.register(&value);
        let to = self.take(1);
        self.emit(Op::ToNumber { to, from });
        let kind = if side(&value.kind) == Side::Text { Type::Double } else { Type::Variant };
        Operand::temporary(to, kind).plain()
    }

    fn as_text(&mut self, value: Operand) -> Operand {
        let from = self.register(&value);
        let to = self.take(1);
        self.emit(Op::ToText { to, from });
        Operand::temporary(to, Type::Variant).plain()
    }

    /// An expression that has to be an object.
    fn object(&mut self, expression: &'a Expression) -> Operand {
        let value = self.value(expression, &None);
        if !is_object(&value.kind) && value.kind != Type::Variant {
            self.problem(expression.span, "Object required");
        }
        value
    }

    fn is_same(&mut self, one: &'a Expression, two: &'a Expression, want: &Want) -> Operand {
        let mark = self.free;
        let (one, two) = (self.object(one), self.object(two));
        let registers = (self.register(&one), self.register(&two));
        let to = self.result(&Type::Boolean, want);
        self.emit(Op::Is { to, one: registers.0, two: registers.1 });
        self.forget(&one);
        self.forget(&two);
        // The result has to stay below what the next operand uses.
        if matches!(want, Some((wanted, _)) if *wanted == to) {
            self.free = mark;
        } else if to != mark {
            self.emit(Op::Move { to: mark, from: to });
            self.free = mark + 1;
            return Operand::temporary(mark, Type::Boolean).plain();
        }
        self.in_result(to, Type::Boolean, want).plain()
    }

    fn is_type(&mut self, object: &'a Expression, of: &'a TypeName, want: &Want) -> Operand {
        let value = self.object(object);
        let register = self.register(&value);
        let kind = self.world.type_named(self.module, of, &|name| self.local_value(name));
        let kind = self.type_place(&kind);
        let to = self.result(&Type::Boolean, want);
        self.emit(Op::IsType { to, object: register, kind });
        self.forget(&value);
        self.in_result(to, Type::Boolean, want).plain()
    }

    fn new_object(&mut self, of: &'a TypeName) -> Operand {
        let kind = self.world.type_named(self.module, of, &|name| self.local_value(name));
        let can_make = match &kind {
            Type::Class(class) => match self.world.class_info(*class) {
                ClassInfo::Module(_) => true,
                ClassInfo::Library { library, class } => {
                    let library = self.world.libraries.iter().find(|own| own.name == library);
                    library.and_then(|own| Some(own.classes[own.class_named(&class)?].create.is_some())).unwrap_or(false)
                }
            },
            _ => false,
        };
        let (Type::Class(class), true) = (&kind, can_make) else {
            self.problem(of.span, "Invalid use of New keyword");
            return self.wrong();
        };
        let first = self.take(2);
        self.emit(Op::New { first, class: *class });
        self.free = first + 1;
        Operand { can_be_object: true, ..Operand::temporary(first, kind) }
    }

    /// `AddressOf` gives a number that stands for a procedure.
    fn address(&mut self, of: &'a Expression) -> Operand {
        let named = match &of.kind {
            ExpressionKind::Name(name) => Some(self.world.name(self.module, &fold(&name.text))),
            _ => None,
        };
        match named {
            Some(Named::Entity(_, Entity::Procedure(set))) if set.call.is_some() => {
                Operand::constant(Value::LongLong(set.call.map_or(0, |at| i64::from(at) + 1)))
            }
            _ => {
                self.problem(of.span, "Invalid use of AddressOf operator");
                self.wrong()
            }
        }
    }

    /// The type of an expression whose type is known without a look at its parts, and which does
    /// nothing but to read variables.
    pub(super) fn quiet_kind(&self, expression: &Expression) -> Option<Type> {
        match &expression.kind {
            ExpressionKind::Literal(own) => Some(crate::types::literal(own).kind()),
            ExpressionKind::Group(inner) => self.quiet_kind(inner),
            ExpressionKind::Name(name) => {
                let folded = fold(&name.text);
                match self.names.get(&folded) {
                    Some(LocalEntity::Variable(spot)) => return spot.new.is_none().then(|| spot.kind.clone()),
                    Some(LocalEntity::Constant(value)) => return value.as_ref().map(Value::kind),
                    None => {}
                }
                match self.world.name(self.module, &folded) {
                    Named::Entity(_, Entity::Variable(own)) => own.new.is_none().then(|| own.kind.clone()),
                    Named::Entity(_, Entity::Constant(at)) => self.world.constant(at).map(|value| value.kind()),
                    _ => None,
                }
            }
            ExpressionKind::Unary(UnaryOperator::Not, inner) => self.quiet_kind(inner).filter(|kind| *kind == Type::Boolean),
            ExpressionKind::Binary(operator, one, two) => {
                let (one, two) = (self.quiet_kind(one)?, self.quiet_kind(two)?);
                let is_sure = match operator {
                    // A text that is no number would be an error.
                    operator if operator.is_comparison() => side(&one) == side(&two) && is_plain(&one),
                    B::And | B::Or => one == Type::Boolean && two == Type::Boolean,
                    _ => false,
                };
                is_sure.then_some(Type::Boolean)
            }
            _ => None,
        }
    }

    /// Whether the expression gives `True` or `False` whatever its parts are.
    fn is_boolean(&self, expression: &Expression) -> bool {
        match &expression.kind {
            ExpressionKind::Group(inner) => self.is_boolean(inner),
            ExpressionKind::Binary(B::Is, ..) | ExpressionKind::IsType(..) => true,
            _ => self.quiet_kind(expression) == Some(Type::Boolean),
        }
    }

    /// Jumps when a condition holds, or when it does not.
    pub(super) fn jump_when(&mut self, condition: &'a Expression, holds: bool, label: Label) {
        let mark = self.free;
        match &condition.kind {
            ExpressionKind::Group(inner) => return self.jump_when(inner, holds, label),
            ExpressionKind::Unary(UnaryOperator::Not, inner) if self.is_boolean(inner) => {
                return self.jump_when(inner, !holds, label);
            }
            // The second part is left out where nothing can tell.
            ExpressionKind::Binary(operator @ (B::And | B::Or), one, two)
                if self.is_boolean(one) && self.quiet_kind(two) == Some(Type::Boolean) =>
            {
                let is_and = *operator == B::And;
                if is_and == holds {
                    let skip = self.label();
                    self.jump_when(one, !holds, skip);
                    self.jump_when(two, holds, label);
                    self.place_label(skip);
                } else {
                    self.jump_when(one, holds, label);
                    self.jump_when(two, holds, label);
                }
                return;
            }
            ExpressionKind::Binary(operator, one, two) if operator.is_comparison() && self.fold(condition).is_none() => {
                let (one, two) = self.operands(one, two);
                self.jump_compared(*operator, one, two, holds, label);
                self.free = mark;
                return;
            }
            _ => {}
        }
        let value = self.operand(condition);
        if side(&value.kind) == Side::Number && !is_number(&value.kind) {
            self.problem(condition.span, "Type mismatch");
        }
        if let At::Constant(constant) = &value.at {
            if let Ok(constant) = constant.to_bool() {
                if constant == holds {
                    self.jump(Op::Jump { target: 0 }, label);
                }
                return;
            }
        }
        let condition = self.register(&value);
        self.jump(if holds { Op::JumpIf { condition, target: 0 } } else { Op::JumpUnless { condition, target: 0 } }, label);
        self.free = mark;
    }

    /// Jumps when a comparison holds, or when it does not.
    pub(super) fn jump_compared(&mut self, operator: B, one: Operand, two: Operand, holds: bool, label: Label) {
        if is_small(&one.kind) && is_small(&two.kind) {
            let (one, two) = (self.number(&one, &Type::Long), self.number(&two, &Type::Long));
            // The steps jump where the order is another one.
            let operator = if holds { opposite(operator) } else { operator };
            let target = 0;
            let op = match operator {
                B::Equal => Op::UnlessEqual { one, two, target },
                B::Unequal => Op::UnlessUnequal { one, two, target },
                B::Less => Op::UnlessLess { one, two, target },
                B::LessEqual => Op::UnlessLessEqual { one, two, target },
                B::Greater => Op::UnlessGreater { one, two, target },
                _ => Op::UnlessGreaterEqual { one, two, target },
            };
            return self.jump(op, label);
        }
        let (one, two) = self.comparable(one, two);
        let (one, two) = (self.register(&one), self.register(&two));
        let condition = self.take(1);
        self.emit(comparison(operator, self.compares_text, condition, one, two));
        self.jump(if holds { Op::JumpIf { condition, target: 0 } } else { Op::JumpUnless { condition, target: 0 } }, label);
    }

    /// Puts a number of type `Long` into a register.
    pub(super) fn long(&mut self, expression: &'a Expression, to: u16) {
        let mark = self.free;
        let value = self.value(expression, &Some((to, Type::Long)));
        self.expect_plain(&value, expression.span);
        self.put(value, to, &Type::Long);
        self.free = mark;
    }

    pub(super) fn expect_plain(&mut self, value: &Operand, span: Span) {
        if matches!(value.kind, Type::Array(_) | Type::Record(_)) {
            self.problem(span, "Type mismatch");
        }
    }
}

fn opposite(operator: B) -> B {
    match operator {
        B::Equal => B::Unequal,
        B::Unequal => B::Equal,
        B::Less => B::GreaterEqual,
        B::LessEqual => B::Greater,
        B::Greater => B::LessEqual,
        _ => B::Less,
    }
}

fn comparison(operator: B, compares_text: bool, to: u16, one: u16, two: u16) -> Op {
    match (operator, compares_text) {
        (B::Equal, false) => Op::Equal { to, one, two },
        (B::Unequal, false) => Op::Unequal { to, one, two },
        (B::Less, false) => Op::Less { to, one, two },
        (B::LessEqual, false) => Op::LessEqual { to, one, two },
        (B::Greater, false) => Op::Greater { to, one, two },
        (_, false) => Op::GreaterEqual { to, one, two },
        (B::Equal, true) => Op::EqualText { to, one, two },
        (B::Unequal, true) => Op::UnequalText { to, one, two },
        (B::Less, true) => Op::LessText { to, one, two },
        (B::LessEqual, true) => Op::LessEqualText { to, one, two },
        (B::Greater, true) => Op::GreaterText { to, one, two },
        (_, true) => Op::GreaterEqualText { to, one, two },
    }
}

/// The step for numbers whose types are known.
fn typed(operator: B, kind: &Type, of: (&Type, &Type)) -> Option<fn(u16, u16, u16) -> Op> {
    let are = |fits: fn(&Type) -> bool| fits(of.0) && fits(of.1);
    let is_real = |kind: &Type| matches!(kind, Type::Integer | Type::Long | Type::Single | Type::Double);
    Some(match (kind, operator) {
        (Type::Integer, B::Add) if are(|kind| *kind == Type::Integer) => |to, one, two| Op::AddInteger { to, one, two },
        (Type::Integer, B::Subtract) if are(|kind| *kind == Type::Integer) => |to, one, two| Op::SubtractInteger { to, one, two },
        (Type::Integer, B::Multiply) if are(|kind| *kind == Type::Integer) => |to, one, two| Op::MultiplyInteger { to, one, two },
        (Type::Long, B::Add) if are(is_small) => |to, one, two| Op::AddLong { to, one, two },
        (Type::Long, B::Subtract) if are(is_small) => |to, one, two| Op::SubtractLong { to, one, two },
        (Type::Long, B::Multiply) if are(is_small) => |to, one, two| Op::MultiplyLong { to, one, two },
        (Type::Long, B::DivideWhole) if are(is_small) => |to, one, two| Op::DivideLong { to, one, two },
        (Type::Long, B::Modulo) if are(is_small) => |to, one, two| Op::ModuloLong { to, one, two },
        (Type::Double, B::Add) if are(is_real) => |to, one, two| Op::AddDouble { to, one, two },
        (Type::Double, B::Subtract) if are(is_real) => |to, one, two| Op::SubtractDouble { to, one, two },
        (Type::Double, B::Multiply) if are(is_real) => |to, one, two| Op::MultiplyDouble { to, one, two },
        (Type::Double, B::Divide) if are(is_real) => |to, one, two| Op::DivideDouble { to, one, two },
        _ => return None,
    })
}
