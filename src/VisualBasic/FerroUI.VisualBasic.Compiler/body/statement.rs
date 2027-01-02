//! Statements.

use super::bind::{Arguments, Bound, Use, What};
use super::{At, Body, Loop, Operand, Spot, With};
use crate::types::{is_object, is_plain};
use ferroui_visualbasic_runtime::{Base, CallKind, LateCall, Op, Resize, Type, Value};
use ferroui_visualbasic_syntax::{
    fold, BinaryOperator as B, CaseTest, Do, Expression, ExpressionKind, FileMode, For, ForEach, If, OnError, PrintTarget,
    Printed, Resized, Resume, Select, Span, Statement, StatementKind as S, Target,
};

impl<'a> Body<'a> {
    pub(super) fn block(&mut self, list: &'a [Statement]) {
        for statement in list {
            self.free = self.floor;
            self.statement(statement);
        }
        self.free = self.floor;
    }

    /// Evaluates something that stays while the statements inside of a block run.
    fn hold<T>(&mut self, count: usize, inside: impl FnOnce(&mut Self, u16) -> T) -> T {
        let floor = self.floor;
        let first = self.take(count);
        self.floor = self.free;
        let result = inside(self, first);
        self.floor = floor;
        self.free = floor;
        result
    }

    #[expect(clippy::too_many_lines, reason = "one arm for each statement of the language")]
    fn statement(&mut self, statement: &'a Statement) {
        let span = statement.span;
        // Declarations and labels have no steps of their own.
        match &statement.kind {
            S::Label(target) => {
                let label = match target {
                    Target::Label(name) => self.named_labels.get(&fold(&name.text)).copied(),
                    Target::Line(number, _) => {
                        self.lines.push((self.step(), *number as i32));
                        self.line_labels.get(number).copied()
                    }
                };
                if let Some(label) = label {
                    self.place_label(label);
                }
                return;
            }
            S::Variables(_) | S::Constants(_) | S::Mistake => return,
            _ => self.mark(span),
        }
        match &statement.kind {
            S::Let { target, value } => self.let_(target, value),
            S::Set { target, value } => {
                let value = self.value(value, &None);
                let target = self.bind(target);
                self.assign_object(target, value, span);
            }
            S::Align { target, value, is_right } => {
                let from = self.value(value, &None);
                let bound = self.bind(target);
                let Ok(spot) = self.spot_of(bound) else {
                    return self.problem(target.span, "Variable required - can't assign to this expression");
                };
                if matches!(spot.kind, Type::Record(_)) {
                    return self.store(&spot, from);
                }
                let own = self.read(Bound::Place(spot.clone()), &None);
                let result = self.call_hidden("_Align", vec![own, from, Operand::constant((*is_right).into())], Type::String);
                self.store(&spot, result);
            }
            S::Mid { target, start, length, value, is_bytes } => {
                let bound = self.bind(target);
                let Ok(spot) = self.spot_of(bound) else {
                    return self.problem(target.span, "Variable required - can't assign to this expression");
                };
                let start = self.operand(start);
                let length = length.as_ref().map_or_else(|| Operand::constant(Value::Missing), |length| self.operand(length));
                let value = self.operand(value);
                let own = self.read(Bound::Place(spot.clone()), &None);
                let name = if *is_bytes { "_MidB" } else { "_Mid" };
                let result = self.call_hidden(name, vec![own, start, length, value], Type::String);
                self.store(&spot, result);
            }
            S::Call(of) => self.call(of),
            S::ReDim { preserves, list } => list.iter().for_each(|one| self.size(one, *preserves)),
            S::Erase(list) => {
                for target in list {
                    let bound = self.bind(target);
                    match self.spot_of(bound) {
                        Ok(spot) if matches!(spot.kind, Type::Array(_) | Type::Variant) => {
                            let place = self.place(&spot);
                            self.emit(Op::Erase { place });
                        }
                        Ok(_) => self.problem(target.span, "Expected array"),
                        Err(Bound::Wrong) => {}
                        Err(_) => self.problem(target.span, "Expected array"),
                    }
                }
                self.settle();
            }
            S::If(own) => self.if_(own),
            S::Select(own) => self.select(own),
            S::For(own) => self.for_(own),
            S::ForEach(own) => self.for_each(own),
            S::Do(own) => self.do_(own),
            S::With { object, body, .. } => self.with(object, body),
            S::GoTo(target) => {
                let label = self.target(target);
                self.jump(Op::Jump { target: 0 }, label);
            }
            S::GoSub(target) => {
                let label = self.target(target);
                self.jump(Op::GoSub { target: 0 }, label);
            }
            S::Return => self.emit(Op::EndSub {}),
            S::OnNumber { number, targets, is_gosub } => {
                let number = self.operand(number);
                let number = self.register(&number);
                let labels = targets.iter().map(|target| self.target(target)).collect();
                self.lists.push(labels);
                let list = self.lists.len() as u16 - 1;
                self.emit(if *is_gosub { Op::OnNumberSub { number, list } } else { Op::OnNumber { number, list } });
            }
            S::OnError(OnError::GoTo(target)) => {
                let label = self.target(target);
                self.jump(Op::OnErrorGoTo { target: 0 }, label);
            }
            S::OnError(OnError::ResumeNext) => self.emit(Op::OnErrorNext {}),
            S::OnError(OnError::Off) => self.emit(Op::OnErrorOff {}),
            S::OnError(OnError::Forget) => self.emit(Op::OnErrorForget {}),
            S::Resume(Resume::Again) => self.emit(Op::Resume {}),
            S::Resume(Resume::Next) => self.emit(Op::ResumeNext {}),
            S::Resume(Resume::At(target)) => {
                let label = self.target(target);
                self.jump(Op::ResumeAt { target: 0 }, label);
            }
            S::Exit(block) => {
                let label = self.exit(*block, span);
                self.jump(Op::Jump { target: 0 }, label);
            }
            S::End => self.emit(Op::End {}),
            S::Stop => self.emit(Op::Stop {}),
            S::Error(number) => {
                let to = self.take(1);
                self.long(number, to);
                self.emit(Op::Fail { number: to });
            }
            S::RaiseEvent { name, arguments } => {
                let world = self.world;
                let event = world.units[self.module].events.iter().find(|own| fold(&own.name) == fold(&name.text));
                let Some(event) = event.filter(|_| self.info.has_object) else {
                    return self.problem(name.span, "Event not found");
                };
                let count = event.parameters.len() as u16;
                let constant = self.constant_place(&Value::from(fold(&name.text)));
                self.call_with(&event.parameters, None, Arguments::Listed(arguments), None, span, None, &mut |first| Op::Raise {
                    event: constant,
                    first: first + 1,
                    count,
                });
            }
            S::Print { to, list } => self.print(to, list, span),
            S::Write { file, list } => {
                let window = self.take(3);
                self.long(file, window + 1);
                let first = self.take(list.len());
                for (at, value) in list.iter().enumerate() {
                    self.listed(value, first + at as u16);
                }
                self.emit(Op::List { to: window + 2, first, count: list.len() as u16 });
                self.hidden("_Write", window, 2);
            }
            S::Open(own) => {
                let mode = match own.mode {
                    FileMode::Input => 1,
                    FileMode::Output => 2,
                    FileMode::Random => 4,
                    FileMode::Append => 8,
                    FileMode::Binary => 32,
                };
                let access = i32::from(own.can_read) | i32::from(own.can_write) << 1;
                let path = self.operand(&own.path);
                let file = self.operand(&own.file);
                let mut list = vec![path, Operand::constant(Value::Long(mode)), Operand::constant(Value::Long(access)), file];
                list.extend(own.length.as_ref().map(|length| self.operand(length)));
                self.call_hidden("_Open", list, Type::Variant);
            }
            S::Close(list) => {
                let window = self.take(2);
                let first = self.take(list.len());
                for (at, value) in list.iter().enumerate() {
                    self.listed(value, first + at as u16);
                }
                self.emit(Op::List { to: window + 1, first, count: list.len() as u16 });
                self.hidden("_Close", window, 1);
            }
            S::Reset => {
                self.call_hidden("Reset", Vec::new(), Type::Variant);
            }
            S::Input { file, targets } => {
                let number = self.take(1);
                self.long(file, number);
                let floor = self.free;
                for target in targets {
                    self.free = floor;
                    let bound = self.bind(target);
                    let is_text = matches!(&bound, Bound::Place(spot) if matches!(spot.kind, Type::String | Type::Fixed(_)));
                    let list = vec![Operand::register(number, Type::Long), Operand::constant(is_text.into())];
                    let value = self.call_hidden("_Input", list, Type::Variant);
                    self.assign(bound, value, target.span);
                }
            }
            S::LineInput { file, target } => {
                let file = self.operand(file);
                let value = self.call_hidden("_LineInput", vec![file], Type::String);
                let bound = self.bind(target);
                self.assign(bound, value, target.span);
            }
            S::Get { file, record, target } => {
                let file = self.operand(file);
                let record = record.as_ref().map_or_else(|| Operand::constant(Value::Missing), |record| self.operand(record));
                let bound = self.bind(target);
                let Ok(spot) = self.spot_of(bound) else {
                    return self.problem(target.span, "Variable required - can't assign to this expression");
                };
                let own = self.read(Bound::Place(spot.clone()), &None);
                let value = self.call_hidden("_Get", vec![file, record, own], Type::Variant);
                self.store(&spot, value);
            }
            S::Put { file, record, value } => {
                let file = self.operand(file);
                let record = record.as_ref().map_or_else(|| Operand::constant(Value::Missing), |record| self.operand(record));
                let value = self.value(value, &None);
                let is_variant = Operand::constant((value.kind == Type::Variant).into());
                self.call_hidden("_Put", vec![file, record, value, is_variant], Type::Variant);
            }
            S::Seek { file, place: other } | S::Width { file, width: other } => {
                let file = self.operand(file);
                let other = self.operand(other);
                let name = if matches!(statement.kind, S::Seek { .. }) { "_Seek" } else { "_Width" };
                self.call_hidden(name, vec![file, other], Type::Variant);
            }
            S::Lock { file, .. } => {
                let file = self.operand(file);
                self.call_hidden("_Lock", vec![file], Type::Variant);
            }
            S::Rename { from, to } => {
                let from = self.operand(from);
                let to = self.operand(to);
                self.call_hidden("_Name", vec![from, to], Type::Variant);
            }
            S::Label(_) | S::Variables(_) | S::Constants(_) | S::Mistake => {}
        }
    }

    /// Puts a value into a register of a list.
    fn listed(&mut self, value: &'a Expression, to: u16) {
        let mark = self.free;
        let value = self.value(value, &Some((to, Type::Variant)));
        self.put(value, to, &Type::Variant);
        self.free = mark;
    }

    fn let_(&mut self, target: &'a Expression, value: &'a Expression) {
        let variable = match &target.kind {
            ExpressionKind::Name(_) => match self.bind(target) {
                Bound::Place(Spot { base: Base::Register(register), kind, .. }) => Some((register, kind)),
                _ => None,
            },
            _ => None,
        };
        let mut want = None;
        if let Some((register, kind)) = variable {
            let is_free = kind != Type::Variant || !self.holds_object(register);
            if is_free && matches!(kind, Type::String | Type::Variant) && self.append(target, value, register) {
                return;
            }
            let is_operator = matches!(value.kind, ExpressionKind::Binary(..) | ExpressionKind::Unary(..));
            if is_plain(&kind) && !matches!(kind, Type::Fixed(_)) || is_operator && is_free && kind == Type::Variant {
                want = Some((register, kind));
            }
        }
        let value = self.value(value, &want);
        let target_span = target.span;
        let target = self.bind(target);
        self.assign(target, value, target_span);
    }

    /// `text = text & more` makes the text longer without a copy of it.
    fn append(&mut self, target: &'a Expression, value: &'a Expression, to: u16) -> bool {
        let ExpressionKind::Name(name) = &target.kind else { return false };
        let mut parts = Vec::new();
        let mut first = value;
        while let ExpressionKind::Binary(B::Join, one, two) = &first.kind {
            parts.push(&**two);
            first = one;
        }
        let begins =
            matches!(&first.kind, ExpressionKind::Name(own) if ferroui_visualbasic_syntax::is_same_name(&own.text, &name.text));
        if !begins || parts.is_empty() {
            return false;
        }
        let mark = self.free;
        let mut more: Option<Operand> = None;
        for part in parts.into_iter().rev() {
            let part = self.operand(part);
            more = Some(match more {
                None => part,
                Some(Operand { at: At::Temporary(to), kind, .. }) => {
                    let from = self.register(&part);
                    self.emit(Op::Append { to, from });
                    self.free = to + 1;
                    Operand::temporary(to, kind).plain()
                }
                Some(one) => {
                    let (one, two) = (self.register(&one), self.register(&part));
                    let to = self.take(1);
                    self.emit(Op::Join { to, one, two });
                    Operand::temporary(to, Type::Variant).plain()
                }
            });
        }
        if let Some(more) = more {
            let from = self.register(&more);
            self.emit(Op::Append { to, from });
        }
        self.free = mark;
        true
    }

    /// Whether what is called gives a value.
    pub(super) fn has_result(&self, of: &Use<'a>) -> bool {
        match &of.what {
            What::Procedure(set) => set.call.is_none_or(|at| self.world.procedures[usize::from(at)].result.is_some()),
            What::Member(module) => self.members_of(*module, &of.name, CallKind::Get).is_none_or(|(_, target)| match target {
                ferroui_visualbasic_runtime::Target::Procedure(at) => self.world.procedures[usize::from(at)].result.is_some(),
                ferroui_visualbasic_runtime::Target::Field(_) => true,
            }),
            What::External(at) => self.world.externals[*at].declared.result.is_some(),
            What::Library { .. } | What::Late => true,
        }
    }

    /// A call as a statement.
    fn call(&mut self, of: &'a Expression) {
        if let ExpressionKind::Call(callee, arguments) = &of.kind {
            if let ExpressionKind::Member(Some(debug), name) = &callee.kind {
                let is_assert = matches!(&debug.kind, ExpressionKind::Name(debug) if fold(&debug.text) == "debug")
                    && fold(&name.text) == "assert";
                if let (true, [argument]) = (is_assert, arguments.as_slice()) {
                    if let Some(condition) = &argument.value {
                        let done = self.label();
                        self.jump_when(condition, true, done);
                        self.emit(Op::Stop {});
                        self.place_label(done);
                    }
                    return;
                }
            }
        }
        let bound = self.bind(of);
        let result = match bound {
            Bound::Use(used) => self.invoke(*used, CallKind::Method, None),
            Bound::Wrong => return,
            Bound::Place(_) | Bound::Value(Operand { at: At::Constant(_), .. }) | Bound::Named(_) => {
                return self.problem(of.span, "Expected Sub, Function, or Property");
            }
            Bound::Value(value) => value,
        };
        self.forget(&result);
        if !is_plain(&result.kind) {
            self.settle();
        }
    }

    fn size(&mut self, one: &'a Resized, preserves: bool) {
        self.free = self.floor;
        let bound = self.bind(&one.target);
        let spot = match self.spot_of(bound) {
            Ok(spot) => spot,
            Err(Bound::Wrong) => return,
            Err(_) => return self.problem(one.span, "Expected array"),
        };
        let declared = one.of.as_ref().map(|of| self.world.type_named(self.module, of, &|name| self.local_value(name)));
        let element = match &spot.kind {
            Type::Array(element) => {
                if declared.as_ref().is_some_and(|declared| *declared != **element) {
                    self.problem(one.span, "Can't change data types of array elements");
                }
                (**element).clone()
            }
            Type::Variant => declared.unwrap_or_default(),
            _ => return self.problem(one.span, "Expected array"),
        };
        let first = self.take(one.bounds.len() * 2);
        for (at, bounds) in one.bounds.iter().enumerate() {
            let to = first + 2 * at as u16;
            match &bounds.lowest {
                Some(lowest) => self.long(lowest, to),
                None => self.set_constant(to, &Value::Long(i32::from(self.world.tree(self.module).options.base))),
            }
            self.long(&bounds.highest, to + 1);
        }
        let place = self.place(&spot);
        self.sizes.push(Resize { place, element, first, dimensions: one.bounds.len() as u16, preserves });
        self.emit(Op::ReDim { size: self.sizes.len() as u16 - 1 });
    }

    fn if_(&mut self, own: &'a If) {
        let end = self.label();
        for (at, branch) in own.branches.iter().enumerate() {
            let next = self.label();
            if at > 0 {
                self.mark(branch.span);
            }
            self.jump_when(&branch.condition, false, next);
            self.block(&branch.body);
            let is_last = at + 1 == own.branches.len() && own.otherwise.is_none();
            if !is_last {
                self.mark_hidden();
                self.jump(Op::Jump { target: 0 }, end);
            }
            self.place_label(next);
        }
        if let Some((_, body)) = &own.otherwise {
            self.block(body);
        }
        self.place_label(end);
    }

    fn select(&mut self, own: &'a Select) {
        let end = self.label();
        self.hold(1, |this, held| {
            let value = this.operand(&own.value);
            let kind = value.kind.clone();
            let constant = matches!(value.at, At::Constant(_)).then(|| value.clone());
            this.put(value, held, &kind);
            let value = constant.unwrap_or_else(|| Operand::register(held, kind).plain());
            for case in &own.cases {
                let (next, body) = (this.label(), this.label());
                this.free = this.floor;
                this.mark(case.span);
                for (at, test) in case.tests.iter().enumerate() {
                    this.free = this.floor;
                    let is_last = at + 1 == case.tests.len();
                    let (holds, label) = if is_last { (false, next) } else { (true, body) };
                    match test {
                        CaseTest::Value(other) => this.jump_to_case(&value, B::Equal, other, holds, label),
                        CaseTest::Is(operator, other) => this.jump_to_case(&value, *operator, other, holds, label),
                        CaseTest::Range(lowest, highest) => {
                            let skip = if is_last { next } else { this.label() };
                            this.jump_to_case(&value, B::GreaterEqual, lowest, false, skip);
                            this.jump_to_case(&value, B::LessEqual, highest, holds, label);
                            if !is_last {
                                this.place_label(skip);
                            }
                        }
                    }
                }
                this.place_label(body);
                this.block(&case.body);
                this.mark_hidden();
                this.jump(Op::Jump { target: 0 }, end);
                this.place_label(next);
            }
            if let Some((_, body)) = &own.otherwise {
                this.block(body);
            }
        });
        self.place_label(end);
    }

    fn jump_to_case(&mut self, value: &Operand, operator: B, other: &'a Expression, holds: bool, label: super::Label) {
        let other = self.operand(other);
        self.jump_compared(operator, value.clone(), other, holds, label);
    }

    /// The variable of a loop.
    fn variable(&mut self, of: &'a Expression) -> Option<Spot> {
        let bound = self.bind(of);
        match self.spot_of(bound) {
            Ok(spot) => Some(spot),
            Err(Bound::Wrong) => None,
            Err(_) => {
                self.problem(of.span, "Variable required - can't assign to this expression");
                None
            }
        }
    }

    fn for_(&mut self, own: &'a For) {
        // The last value, the step, and the variable where it has no register.
        self.hold(3, |this, state| {
            let Some(spot) = this.variable(&own.variable) else {
                this.loops.push(Loop::For(this.end));
                this.block(&own.body);
                this.loops.pop();
                return;
            };
            if !is_plain(&spot.kind) && spot.kind != Type::Variant || matches!(spot.kind, Type::String | Type::Fixed(_)) {
                this.problem(own.variable.span, "Type mismatch");
            }
            let in_register = match (spot.base, spot.steps.is_empty()) {
                (Base::Register(register), true) => Some(register),
                _ => None,
            };
            // Its indexes stay as they are.
            let outer = this.floor;
            this.floor = this.free;
            let kind = spot.kind.clone();
            let from = this.operand(&own.from);
            let to = this.operand(&own.to);
            this.put(to, state, &kind);
            match &own.step {
                Some(step) => {
                    let step = this.operand(step);
                    this.put(step, state + 1, &kind);
                }
                None => this.put(Operand::constant(Value::Integer(1)), state + 1, &kind),
            }
            let variable = in_register.unwrap_or(state + 2);
            this.put(from, variable, &kind);
            let keep = |this: &mut Self| {
                if in_register.is_none() {
                    this.store(&spot, Operand::register(variable, kind.clone()));
                }
            };
            keep(this);
            let (body, exit) = (this.label(), this.label());
            this.jump(Op::First { variable, state, exit: 0 }, exit);
            this.place_label(body);
            keep(this);
            this.loops.push(Loop::For(exit));
            this.block(&own.body);
            this.loops.pop();
            this.mark(own.end);
            if in_register.is_none() {
                let value = this.read(Bound::Place(spot.clone()), &Some((variable, kind.clone())));
                this.put(value, variable, &kind);
            }
            this.jump(Op::Next { variable, state, body: 0 }, body);
            keep(this);
            this.place_label(exit);
            this.floor = outer;
        });
    }

    fn for_each(&mut self, own: &'a ForEach) {
        self.hold(2, |this, state| {
            let Some(spot) = this.variable(&own.variable) else {
                this.loops.push(Loop::For(this.end));
                this.block(&own.body);
                this.loops.pop();
                return;
            };
            if !is_object(&spot.kind) && spot.kind != Type::Variant {
                this.problem(own.variable.span, "For Each control variable must be Variant or Object");
            }
            let outer = this.floor;
            this.floor = this.free;
            let group = this.value(&own.group, &None);
            if is_plain(&group.kind) || matches!(group.kind, Type::Record(_)) {
                this.problem(own.group.span, "For Each may only iterate over a collection object or an array");
            }
            let register = this.register(&group);
            this.emit(Op::Each { state, group: register });
            this.forget(&group);
            let (body, ended, exit) = (this.label(), this.label(), this.label());
            let to = match (spot.base, spot.steps.is_empty(), &spot.kind) {
                (Base::Register(register), true, Type::Variant) => register,
                _ => state + 1,
            };
            this.jump(Op::EachNext { state, to, exit: 0 }, ended);
            this.place_label(body);
            if to == state + 1 {
                this.store(&spot, Operand::temporary(to, Type::Variant));
            }
            this.loops.push(Loop::For(exit));
            this.block(&own.body);
            this.loops.pop();
            this.mark(own.end);
            this.jump(Op::EachNext { state, to, exit: 0 }, ended);
            this.jump(Op::Jump { target: 0 }, body);
            this.place_label(exit);
            this.mark_hidden();
            this.emit(Op::Clear { to: state });
            this.place_label(ended);
            this.floor = outer;
        });
    }

    fn do_(&mut self, own: &'a Do) {
        let (top, exit) = (self.label(), self.label());
        self.place_label(top);
        if let (Some(condition), false) = (&own.condition, own.is_last) {
            self.jump_when(condition, own.is_until, exit);
        }
        if !own.is_while {
            self.loops.push(Loop::Do(exit));
        }
        self.block(&own.body);
        if !own.is_while {
            self.loops.pop();
        }
        self.mark(own.end);
        match (&own.condition, own.is_last) {
            (Some(condition), true) => self.jump_when(condition, !own.is_until, top),
            _ => self.jump(Op::Jump { target: 0 }, top),
        }
        self.place_label(exit);
    }

    fn with(&mut self, object: &'a Expression, body: &'a [Statement]) {
        self.hold(1, |this, held| {
            let bound = this.bind(object);
            let own = match this.spot_of(bound) {
                Ok(spot) if matches!(spot.kind, Type::Record(_)) => With::Spot(spot),
                Ok(spot) => this.held(Bound::Place(spot), held, object.span),
                Err(Bound::Wrong) => With::Wrong,
                Err(other) => this.held(other, held, object.span),
            };
            let is_object = matches!(own, With::Object(_));
            // The registers of the indexes of a place stay as they are.
            let outer = this.floor;
            if let With::Spot(_) = own {
                this.floor = this.free;
            }
            this.withs.push(own);
            this.block(body);
            this.withs.pop();
            this.floor = outer;
            if is_object {
                this.mark_hidden();
                this.emit(Op::Clear { to: held });
                this.settle();
            }
        });
    }

    fn held(&mut self, bound: Bound<'a>, held: u16, span: Span) -> With {
        let value = self.read(bound, &None);
        if is_plain(&value.kind) || matches!(value.kind, Type::Array(_)) {
            self.problem(span, "With object must be user-defined type, Object, or Variant");
            return With::Wrong;
        }
        let kind = value.kind.clone();
        self.put(value, held, &kind);
        With::Object(Operand::register(held, kind))
    }

    fn print(&mut self, to: &'a PrintTarget, list: &'a [Printed], span: Span) {
        // The immediate window prints into itself.
        let is_immediate = self.procedure.is_none() && matches!(to, PrintTarget::Object(None));
        let to = if is_immediate { &PrintTarget::Debug } else { to };
        let object = match to {
            PrintTarget::Object(Some(object)) => Some(self.value(object, &None)),
            PrintTarget::Object(None) => match self.me(span) {
                Some(me) => Some(me),
                None => return,
            },
            _ => None,
        };
        let window = self.take(3);
        match to {
            PrintTarget::File(file) => self.long(file, window + 1),
            PrintTarget::Debug => self.set_constant(window + 1, &Value::Long(0)),
            // The text for an object is made by the same function.
            PrintTarget::Object(_) => self.set_constant(window + 1, &Value::Long(-1)),
        }
        let first = self.take(list.len() * 2);
        for (at, piece) in list.iter().enumerate() {
            let slot = first + 2 * at as u16;
            let (code, value) = match piece {
                Printed::Value(value) => (0, Some(value)),
                Printed::Zone => (1, None),
                Printed::Spaces(count) => (2, Some(count)),
                Printed::Tab(place) => (3, place.as_ref()),
                Printed::Join => (4, None),
            };
            self.set_constant(slot, &Value::Integer(code));
            match value {
                Some(value) => self.listed(value, slot + 1),
                None => self.set_constant(slot + 1, &Value::Missing),
            }
        }
        self.emit(Op::List { to: window + 2, first, count: list.len() as u16 * 2 });
        self.hidden("_Print", window, 2);
        if let Some(object) = object {
            let first = self.take(3);
            self.put(object, first + 1, &Type::Variant);
            self.emit(Op::Move { to: first + 2, from: window });
            self.calls.push(LateCall { name: "print".into(), kind: CallKind::Method, count: 1, names: Vec::new() });
            self.emit(Op::CallLate { call: self.calls.len() as u16 - 1, first });
        }
    }
}
