//! Finds what names and members are, and reads and changes it.

use super::{At, Body, LocalEntity, Operand, Spot, Want, With};
use crate::types::is_object;
use crate::world::{Entity, Named, ProcedureSet};
use ferroui_visualbasic_runtime::{Base, CallKind, ClassInfo, Op, Step, Symbol, Type, Value};
use ferroui_visualbasic_syntax::{fold, Argument, Expression, ExpressionKind, Name, Span};
use std::rc::Rc;

/// The arguments behind something.
#[derive(Clone, Copy)]
pub(super) enum Arguments<'a> {
    None,
    Listed(&'a [Argument]),
    /// The name behind `!`, as one text.
    Key(&'a str),
}

impl Arguments<'_> {
    pub fn is_empty(&self) -> bool {
        matches!(self, Self::None | Self::Listed([]))
    }
}

/// What can be called.
#[derive(Clone)]
pub(super) enum What {
    /// A procedure of a standard module, or of the object itself.
    Procedure(ProcedureSet),
    /// A public member of a class of the program.
    Member(usize),
    /// A member of a class of a library, or a function of one.
    Library {
        library: usize,
        class: usize,
        has_object: bool,
    },
    External(usize),
    /// Something that is found while the program runs.
    Late,
}

/// Something that is called, or a property that is given a value.
#[derive(Clone)]
pub(super) struct Use<'a> {
    pub what: What,
    pub object: Option<Operand>,
    /// The name in lower case; empty for the member that stands for an object.
    pub name: Rc<str>,
    pub arguments: Arguments<'a>,
    pub span: Span,
}

/// What an expression leads to.
pub(super) enum Bound<'a> {
    Value(Operand),
    Place(Spot),
    Use(Box<Use<'a>>),
    /// Something without a value, such as a module.
    Named(Named),
    Wrong,
}

impl<'a> Body<'a> {
    pub(super) fn wrong(&mut self) -> Operand {
        Operand { kind: Type::Variant, can_be_object: true, ..Operand::constant(Value::Empty) }
    }

    /// Finds what an expression leads to. What is before the last member is evaluated.
    pub(super) fn bind(&mut self, expression: &'a Expression) -> Bound<'a> {
        let span = expression.span;
        match &expression.kind {
            ExpressionKind::Name(name) => self.bind_name(name, false),
            ExpressionKind::Bracketed(text) => self.bind_bracketed(text, span),
            ExpressionKind::Me => match self.me(span) {
                Some(me) => Bound::Value(me),
                None => Bound::Wrong,
            },
            ExpressionKind::Member(Some(of), name) => {
                let of = self.bind(of);
                self.member(of, name)
            }
            ExpressionKind::Member(None, name) => match self.withs.last().cloned() {
                Some(With::Object(object)) => self.object_member(object, name),
                Some(With::Spot(spot)) => self.member(Bound::Place(spot), name),
                Some(With::Wrong) => Bound::Wrong,
                None => {
                    self.problem(span, "Invalid or unqualified reference");
                    Bound::Wrong
                }
            },
            ExpressionKind::Item(Some(of), name) => {
                let of = self.bind(of);
                self.with_arguments(of, Arguments::Key(&name.text), span)
            }
            ExpressionKind::Item(None, name) => match self.withs.last().cloned() {
                Some(With::Object(object)) => self.with_arguments(Bound::Value(object), Arguments::Key(&name.text), span),
                Some(With::Spot(spot)) => self.with_arguments(Bound::Place(spot), Arguments::Key(&name.text), span),
                Some(With::Wrong) => Bound::Wrong,
                None => {
                    self.problem(span, "Invalid or unqualified reference");
                    Bound::Wrong
                }
            },
            ExpressionKind::Call(of, arguments) => {
                let bound = match &of.kind {
                    ExpressionKind::Name(name) => self.bind_name(name, true),
                    _ => self.bind(of),
                };
                self.with_arguments(bound, Arguments::Listed(arguments), span)
            }
            _ => Bound::Value(self.value(expression, &None)),
        }
    }

    /// The object of the module.
    pub(super) fn me(&mut self, span: Span) -> Option<Operand> {
        if !self.info.has_object {
            self.problem(span, "Invalid use of Me keyword");
            return None;
        }
        Some(Operand::register(1, self.world.class_of_module(self.module)))
    }

    fn is_me(&self, object: &Operand) -> bool {
        self.info.has_object && matches!(object.at, At::Register(1))
    }

    pub(super) fn bind_name(&mut self, name: &'a Name, is_called: bool) -> Bound<'a> {
        let folded = fold(&name.text);
        match self.names.get(&folded) {
            Some(LocalEntity::Variable(spot)) => return Bound::Place(spot.clone()),
            Some(LocalEntity::Constant(value)) => {
                return value.clone().map_or(Bound::Wrong, |value| Bound::Value(Operand::constant(value)))
            }
            None => {}
        }
        let named = self.world.name(self.module, &folded);
        match named {
            Named::Nothing if is_called => {
                self.problem(name.span, "Sub or Function not defined");
                Bound::Wrong
            }
            Named::Nothing => self.undeclared(name),
            Named::Ambiguous => {
                self.problem(name.span, format!("Ambiguous name detected: {}", name.text));
                Bound::Wrong
            }
            Named::OfHost => match self.me(name.span) {
                Some(me) => self.object_member(me, name),
                None => Bound::Wrong,
            },
            named => self.named(named, folded.into(), name.span),
        }
    }

    fn undeclared(&mut self, name: &'a Name) -> Bound<'a> {
        if self.is_explicit {
            self.problem(name.span, "Variable not defined");
            return Bound::Wrong;
        }
        let kind = self.world.usual_type(self.module, name);
        if self.known.names.insert(fold(&name.text)) {
            self.known.implicit.push((name.text.clone(), kind.clone()));
        }
        // The next round knows it.
        Bound::Place(Spot::new(Base::Register(0), kind))
    }

    /// `[A1]` is what the application makes of it, unless it is a name that is written this way.
    fn bind_bracketed(&mut self, text: &'a str, span: Span) -> Bound<'a> {
        let folded = fold(text);
        if let Some(LocalEntity::Variable(spot)) = self.names.get(&folded) {
            return Bound::Place(spot.clone());
        }
        match self.world.name(self.module, &folded) {
            Named::Nothing | Named::Ambiguous | Named::OfHost => {}
            // `[Rate]` is a name of the workbook, and not the function of its application.
            Named::Symbol(_, Symbol::Global(..)) => {}
            named => return self.named(named, folded.into(), span),
        }
        for library in 0..self.world.libraries.len() {
            if let Some(symbol @ Symbol::Global(..)) = self.world.symbol(library, "evaluate") {
                let bound = self.named(Named::Symbol(library, symbol), "evaluate".into(), span);
                return self.with_arguments(bound, Arguments::Key(text), span);
            }
        }
        self.problem(span, "External name not defined");
        Bound::Wrong
    }

    /// What a name that was found stands for.
    fn named(&mut self, named: Named, folded: Rc<str>, span: Span) -> Bound<'a> {
        let used =
            |what: What| Bound::Use(Box::new(Use { what, object: None, name: folded.clone(), arguments: Arguments::None, span }));
        match named {
            Named::Entity(_, Entity::Variable(own)) => {
                Bound::Place(Spot { new: own.new, has_events: own.has_events, ..Spot::new(own.place, own.kind) })
            }
            Named::Entity(_, Entity::Constant(at)) => {
                self.world.constant(at).map_or(Bound::Wrong, |value| Bound::Value(Operand::constant(value)))
            }
            Named::Entity(_, Entity::Procedure(set)) => used(What::Procedure(set)),
            Named::Entity(_, Entity::External(at)) => used(What::External(at)),
            Named::Symbol(library, symbol) => match symbol {
                Symbol::Global(class, _) => used(What::Library { library, class, has_object: false }),
                symbol => match self.world.symbol_value(library, symbol) {
                    Some(value) => Bound::Value(Operand::constant(value)),
                    None => Bound::Named(named),
                },
            },
            named => Bound::Named(named),
        }
    }

    /// The object that a class has of itself, such as a form or a sheet.
    fn own_object(&mut self, module: usize) -> Option<Operand> {
        let global = self.world.units[module].predeclared?;
        let kind = self.world.class_of_module(module);
        let to = self.take(1);
        if self.world.module_kind(module) == ferroui_visualbasic_runtime::ModuleKind::Document {
            self.emit(Op::Global { to, index: global });
        } else {
            self.take(1);
            self.free = to + 1;
            self.emit(Op::Predeclared { first: to, module: module as u16 });
        }
        Some(Operand::temporary(to, kind))
    }

    /// A member of something.
    pub(super) fn member(&mut self, of: Bound<'a>, name: &'a Name) -> Bound<'a> {
        let folded = fold(&name.text);
        match of {
            Bound::Wrong => Bound::Wrong,
            Bound::Named(named) => {
                if let Some(found) = self.world.name_in(self.module, &named, &folded) {
                    return self.named(found, folded.into(), name.span);
                }
                if let Named::Module(module) = named {
                    if let Some(object) = self.own_object(module) {
                        return self.object_member(object, name);
                    }
                }
                self.problem(name.span, "Method or data member not found");
                Bound::Wrong
            }
            Bound::Place(spot) if matches!(spot.kind, Type::Record(_)) => self.record_member(spot, name),
            other => {
                let object = self.read(other, &None);
                self.object_member(object, name)
            }
        }
    }

    fn record_member(&mut self, mut spot: Spot, name: &'a Name) -> Bound<'a> {
        let Type::Record(record) = spot.kind else { return Bound::Wrong };
        let members = &self.world.records[usize::from(record)].members;
        let Some(at) = members.iter().position(|member| ferroui_visualbasic_syntax::is_same_name(&member.name, &name.text))
        else {
            self.problem(name.span, "Method or data member not found");
            return Bound::Wrong;
        };
        spot.steps.push(Step::Member(at as u16));
        spot.kind = members[at].kind.clone();
        spot.new = None;
        spot.has_events = false;
        Bound::Place(spot)
    }

    /// A member of an object.
    pub(super) fn object_member(&mut self, object: Operand, name: &'a Name) -> Bound<'a> {
        let folded: Rc<str> = fold(&name.text).into();
        let span = name.span;
        let used = |what: What, object: Operand| {
            Bound::Use(Box::new(Use { what, object: Some(object), name: folded.clone(), arguments: Arguments::None, span }))
        };
        if &*folded == "_newenum" && (is_object(&object.kind) || object.kind == Type::Variant) {
            // What `For Each` goes through is known from the object.
            return Bound::Value(Operand { kind: Type::Object, can_be_object: true, ..object });
        }
        let class = match &object.kind {
            Type::Class(class) => self.world.class_info(*class),
            Type::Object | Type::Variant => return used(What::Late, object),
            Type::Record(_) => {
                // The record is a value, such as the result of a function.
                let At::Temporary(register) = object.at else { return Bound::Wrong };
                return self.record_member(Spot::new(Base::Register(register), object.kind), name);
            }
            _ => {
                self.problem(span, "Invalid qualifier");
                return Bound::Wrong;
            }
        };
        let host = match class {
            ClassInfo::Module(module) => {
                let module = usize::from(module);
                let unit = &self.world.units[module];
                let is_me = self.is_me(&object);
                match unit.names.get(&*folded) {
                    Some(Entity::Variable(own)) if is_me => {
                        return Bound::Place(Spot {
                            new: own.new,
                            has_events: own.has_events,
                            ..Spot::new(own.place, own.kind.clone())
                        });
                    }
                    Some(Entity::Procedure(set)) if is_me => return used(What::Procedure(*set), object),
                    Some(Entity::Variable(_) | Entity::Procedure(_)) if unit.public.contains_key(&*folded) => {
                        return used(What::Member(module), object);
                    }
                    _ => {}
                }
                match (unit.host, &self.world.sources[module].host) {
                    (Some(host), _) => host,
                    // The library of the host is not there.
                    (None, Some(_)) => return used(What::Late, object),
                    (None, None) => {
                        self.problem(span, "Method or data member not found");
                        return Bound::Wrong;
                    }
                }
            }
            ClassInfo::Library { library, class } => {
                let libraries = &self.world.libraries;
                let found = libraries
                    .iter()
                    .position(|own| own.name == library)
                    .and_then(|at| Some((at, libraries[at].class_named(&class)?)));
                match found {
                    Some(found) => found,
                    None => return used(What::Late, object),
                }
            }
        };
        let (library, class) = host;
        let of = &self.world.libraries[library].classes[class];
        if of.named(&folded).is_empty() {
            if !of.is_open {
                self.warn(span, format!("Method or data member not found: {}.{}", of.name, name.text));
            }
            return used(What::Late, object);
        }
        used(What::Library { library, class, has_object: true }, object)
    }

    /// The member that stands for an object.
    pub(super) fn usual_member(&mut self, object: Operand, arguments: Arguments<'a>, span: Span) -> Bound<'a> {
        let mut host = None;
        let mut found = None;
        if let Type::Class(class) = &object.kind {
            match self.world.class_info(*class) {
                ClassInfo::Module(module) => {
                    let module = usize::from(module);
                    let unit = &self.world.units[module];
                    found = unit.default.clone().map(|name| (What::Member(module), name));
                    host = unit.host;
                }
                ClassInfo::Library { library, class } => {
                    let libraries = &self.world.libraries;
                    let at = libraries.iter().position(|own| own.name == library);
                    host = at.and_then(|at| Some((at, libraries[at].class_named(&class)?)));
                }
            }
        }
        if let (None, Some((library, class))) = (&found, host) {
            let name = self.world.libraries[library].classes[class].default_name();
            found = name.map(|name| (What::Library { library, class, has_object: true }, fold(name).into()));
        }
        let (what, name) = found.unwrap_or((What::Late, "".into()));
        let of = Use { what, object: Some(object), name, arguments, span };
        if matches!(arguments, Arguments::None) || self.takes_arguments(&of) {
            return Bound::Use(Box::new(of));
        }
        // The arguments are for what the member gives, as in `Form1!Text1` with its `Controls`.
        let own = of.object.as_ref().map(|own| own.kind.clone());
        let result = self.read(Bound::Use(Box::new(Use { arguments: Arguments::None, ..of })), &None);
        if Some(&result.kind) == own.as_ref() {
            let (what, name) = (What::Late, "".into());
            return Bound::Use(Box::new(Use { what, object: Some(result), name, arguments, span }));
        }
        self.with_arguments(Bound::Value(result), arguments, span)
    }

    /// Whether what is called has parameters. Without them, arguments are for its result.
    fn takes_arguments(&self, of: &Use<'a>) -> bool {
        match &of.what {
            What::Procedure(set) => set.any().is_none_or(|at| {
                let info = &self.world.procedures[usize::from(at)];
                // The last parameter of `Property Let` is the value.
                let count = info.parameters.len() - usize::from(set.call.is_none() && !info.parameters.is_empty());
                count > 0 || info.result.is_none()
            }),
            What::Member(module) => self.members_of(*module, &of.name, CallKind::Get).is_none_or(|(_, target)| match target {
                ferroui_visualbasic_runtime::Target::Procedure(at) => {
                    let info = &self.world.procedures[usize::from(at)];
                    !info.parameters.is_empty() || info.result.is_none()
                }
                ferroui_visualbasic_runtime::Target::Field(_) => false,
            }),
            What::Library { library, class, .. } => {
                let class = &self.world.libraries[*library].classes[*class];
                class.member(&of.name, CallKind::Get).is_none_or(|at| !class.members[at].signature().parameters.is_empty())
            }
            What::External(_) | What::Late => true,
        }
    }

    /// The place of a member in a class of the program, for a use.
    pub(super) fn members_of(
        &self,
        module: usize,
        name: &str,
        kind: CallKind,
    ) -> Option<(u16, ferroui_visualbasic_runtime::Target)> {
        let members = &self.world.units[module].members;
        let of = |kind: CallKind| members.iter().position(|member| member.kind == kind && &*member.name == name);
        let at = match kind {
            CallKind::Get | CallKind::Method => of(CallKind::Get).or_else(|| of(CallKind::Method)),
            CallKind::Let => of(CallKind::Let),
            CallKind::Set => of(CallKind::Set).or_else(|| of(CallKind::Let)),
        }?;
        Some((at as u16, members[at].target))
    }

    /// Something with arguments behind it: a call, or an element.
    pub(super) fn with_arguments(&mut self, of: Bound<'a>, arguments: Arguments<'a>, span: Span) -> Bound<'a> {
        match of {
            Bound::Wrong => {
                self.look_at(arguments);
                Bound::Wrong
            }
            Bound::Named(named) => {
                if let Named::Module(module) = named {
                    if let Some(object) = self.own_object(module) {
                        return self.usual_member(object, arguments, span);
                    }
                }
                self.look_at(arguments);
                self.problem(span, "Expected procedure, not module");
                Bound::Wrong
            }
            Bound::Use(mut of) => {
                if matches!(of.arguments, Arguments::None) && (arguments.is_empty() || self.takes_arguments(&of)) {
                    of.arguments = arguments;
                    of.span = span;
                    return Bound::Use(of);
                }
                let value = self.read(Bound::Use(of), &None);
                self.with_arguments(Bound::Value(value), arguments, span)
            }
            Bound::Place(spot) => self.element(spot, arguments, span),
            Bound::Value(value) => {
                if is_object(&value.kind) {
                    return self.usual_member(value, arguments, span);
                }
                if !matches!(value.kind, Type::Variant | Type::Array(_)) {
                    self.look_at(arguments);
                    self.problem(span, "Expected array");
                    return Bound::Wrong;
                }
                let register = self.register(&value);
                self.element(Spot::new(Base::Register(register), value.kind), arguments, span)
            }
        }
    }

    /// Finds the mistakes of arguments that nothing uses.
    fn look_at(&mut self, arguments: Arguments<'a>) {
        if let Arguments::Listed(list) = arguments {
            for value in list.iter().filter_map(|argument| argument.value.as_ref()) {
                let mark = self.free;
                self.value(value, &None);
                self.free = mark;
            }
        }
    }

    fn element(&mut self, mut spot: Spot, arguments: Arguments<'a>, span: Span) -> Bound<'a> {
        let is_plain_list = match arguments {
            Arguments::Listed(list) => list.iter().all(|argument| argument.name.is_none() && argument.value.is_some()),
            Arguments::Key(_) => true,
            Arguments::None => return Bound::Place(spot),
        };
        let kind = match &spot.kind {
            Type::Array(element) => (**element).clone(),
            Type::Variant if is_plain_list => Type::Variant,
            Type::Variant | Type::Object | Type::Class(_) => {
                let object = self.read(Bound::Place(spot), &None);
                return self.usual_member(object, arguments, span);
            }
            _ => {
                self.look_at(arguments);
                self.problem(span, "Expected array");
                return Bound::Wrong;
            }
        };
        if arguments.is_empty() {
            return Bound::Place(spot);
        }
        let (first, count) = match arguments {
            Arguments::Listed([Argument { value: Some(index), .. }]) => {
                // One index can stay where it is.
                let index = self.value(index, &None);
                let index = if matches!(index.kind, Type::Object | Type::Class(_)) {
                    let to = self.take(1);
                    self.put_plain(index, to, &Type::Variant);
                    to
                } else {
                    self.register(&index)
                };
                (index, 1)
            }
            Arguments::Listed(list) => {
                if !is_plain_list {
                    self.problem(span, "Expected array");
                    return Bound::Wrong;
                }
                let first = self.take(list.len());
                for (at, argument) in list.iter().enumerate() {
                    let to = first + at as u16;
                    let Some(value) = &argument.value else { continue };
                    let mark = self.free;
                    let value = self.value(value, &Some((to, Type::Variant)));
                    self.put(value, to, &Type::Variant);
                    self.free = mark;
                }
                (first, list.len() as u16)
            }
            Arguments::Key(name) => {
                let value = Value::from(name);
                (self.constant(&value), 1)
            }
            Arguments::None => return Bound::Place(spot),
        };
        spot.steps.push(Step::Item { first, count });
        // Each element of `list(1 To 3) As New Person` is made when it is used.
        spot.new = spot.new.filter(|_| matches!(kind, Type::Class(_)));
        spot.kind = kind;
        spot.has_events = false;
        Bound::Place(spot)
    }

    /// The variable that a function gives its result with.
    fn result_spot(&self, of: &Use<'a>) -> Option<Spot> {
        let What::Procedure(set) = of.what else { return None };
        if !matches!(of.arguments, Arguments::None) {
            return None;
        }
        if let Some((_, kind)) = self.inside.as_ref().filter(|(at, _)| set.call == Some(*at)) {
            let first = 1 + u16::from(self.info.has_object);
            return Some(Spot::new(Base::Followed(first), kind.clone()));
        }
        self.is_own(&Entity::Procedure(set))
            .then(|| self.info.result.clone())
            .flatten()
            .map(|kind| Spot::new(Base::Register(0), kind))
    }

    /// The place that an expression leads to, where it is one.
    pub(super) fn spot_of(&self, bound: Bound<'a>) -> Result<Spot, Bound<'a>> {
        match bound {
            Bound::Place(spot) => Ok(spot),
            Bound::Use(of) => self.result_spot(&of).ok_or(Bound::Use(of)),
            other => Err(other),
        }
    }

    /// Makes the object of `As New` where it is not there yet.
    pub(super) fn ensure(&mut self, spot: &Spot) {
        let Some(class) = spot.new.filter(|_| matches!(spot.kind, Type::Class(_))) else { return };
        let done = self.label();
        let mark = self.free;
        let held = match (spot.base, spot.steps.is_empty()) {
            (Base::Register(register), true) => register,
            _ => {
                let to = self.take(1);
                self.load(spot, to);
                to
            }
        };
        self.jump(Op::JumpIfObject { object: held, target: 0 }, done);
        let first = self.take(2);
        self.emit(Op::New { first, class });
        let made = Operand::temporary(first, Type::Class(class));
        self.store(spot, made);
        self.place_label(done);
        self.free = mark;
    }

    /// Copies what a place has into a register.
    fn load(&mut self, spot: &Spot, to: u16) {
        let op = match (spot.base, spot.steps.as_slice()) {
            (Base::Register(from), []) => Op::Copy { to, from },
            (Base::Followed(reference), []) => Op::Follow { to, reference },
            (Base::Global(index), []) => Op::Global { to, index },
            (Base::Field(index), []) => Op::Field { to, index },
            // The array of a variant can be an object as well.
            (Base::Register(array), [Step::Item { first, count: 1 }]) if spot.kind != Type::Variant => {
                Op::Item { to, array, index: *first }
            }
            _ => Op::Get { to, place: self.place(spot) },
        };
        self.emit(op);
    }

    /// The value of something.
    pub(super) fn read(&mut self, of: Bound<'a>, want: &Want) -> Operand {
        let of = match self.spot_of(of) {
            Ok(spot) => {
                self.ensure(&spot);
                if let (Base::Register(register), []) = (spot.base, spot.steps.as_slice()) {
                    return Operand::register(register, spot.kind);
                }
                let to = self.result(&spot.kind, want);
                self.load(&spot, to);
                return self.in_result(to, spot.kind, want);
            }
            Err(other) => other,
        };
        match of {
            Bound::Value(value) => value,
            Bound::Use(of) => self.invoke(*of, CallKind::Get, None),
            Bound::Named(Named::Module(module)) => match self.own_object(module) {
                Some(object) => object,
                None => {
                    let name = self.world.sources[module].name.clone();
                    self.problem(Span::default(), format!("Expected variable or procedure, not module: {name}"));
                    self.wrong()
                }
            },
            Bound::Named(_) => {
                self.problem(Span::default(), "Expected variable or procedure, not module");
                self.wrong()
            }
            Bound::Place(_) | Bound::Wrong => self.wrong(),
        }
    }

    /// A result that is in the register that was wanted, or in one of its own.
    pub(super) fn in_result(&self, register: u16, kind: Type, want: &Want) -> Operand {
        if matches!(want, Some((wanted, _)) if *wanted == register) {
            Operand::register(register, kind)
        } else {
            Operand::temporary(register, kind)
        }
    }

    /// Stores a value at a place, as `Set` and calls do.
    pub(super) fn store(&mut self, spot: &Spot, value: Operand) {
        let mark = self.free;
        if let (Base::Register(to), []) = (spot.base, spot.steps.as_slice()) {
            self.put(value, to, &spot.kind);
            return;
        }
        let from = self.fitted(value, &spot.kind, false);
        self.keep(spot, from);
        self.free = mark;
    }

    /// A register with a value of a type.
    pub(super) fn fitted(&mut self, value: Operand, kind: &Type, is_plain: bool) -> u16 {
        let is_same = value.kind == *kind || *kind == Type::Variant || *kind == Type::Object && is_object(&value.kind);
        if is_same && !matches!(value.at, At::Constant(_)) && !(is_plain && *kind == Type::Variant && value.can_be_object) {
            return self.register(&value);
        }
        if let At::Constant(constant) = &value.at {
            let is_dated = matches!((constant, kind), (Value::String(_), Type::Date));
            if let (Ok(converted), false) = (constant.to_kind(kind, 1900), is_dated) {
                return self.constant(&converted);
            }
        }
        let to = self.take(1);
        if is_plain {
            self.put_plain(value, to, kind);
        } else {
            self.put(value, to, kind);
        }
        to
    }

    /// Stores a register, which has the right type already.
    fn keep(&mut self, spot: &Spot, from: u16) {
        let op = match (spot.base, spot.steps.as_slice()) {
            (Base::Register(to), []) => Op::Copy { to, from },
            (Base::Followed(reference), []) => Op::SetFollowed { reference, from },
            (Base::Global(index), []) => Op::SetGlobal { index, from },
            (Base::Field(index), []) => Op::SetField { index, from },
            (Base::Register(array), [Step::Item { first, count: 1 }]) if spot.kind != Type::Variant => {
                Op::PutItem { array, index: *first, from }
            }
            _ => Op::Put { place: self.place(spot), from },
        };
        self.emit(op);
    }

    /// `target = value`
    pub(super) fn assign(&mut self, target: Bound<'a>, value: Operand, span: Span) {
        let target = match self.spot_of(target) {
            Ok(spot) => {
                if is_object(&spot.kind) {
                    self.ensure(&spot);
                    let object = self.read(Bound::Place(Spot { new: None, ..spot }), &None);
                    let usual = self.usual_member(object, Arguments::None, span);
                    return self.assign(usual, value, span);
                }
                if matches!(spot.kind, Type::Array(_)) && !matches!(value.kind, Type::Array(_) | Type::Variant) {
                    self.problem(span, "Can't assign to array");
                    return;
                }
                let mark = self.free;
                if let (Base::Register(to), []) = (spot.base, spot.steps.as_slice()) {
                    let is_changed = spot.kind == Type::Variant && self.holds_object(to);
                    if is_changed {
                        let from = self.fitted(value, &Type::Variant, true);
                        self.emit(Op::Let { to, from });
                    } else {
                        self.put_plain(value, to, &spot.kind);
                    }
                } else {
                    let from = self.fitted(value, &spot.kind, true);
                    if spot.kind == Type::Variant {
                        let place = self.place(&spot);
                        self.emit(Op::PutLet { place, from });
                    } else {
                        self.keep(&spot, from);
                    }
                }
                self.free = mark;
                return;
            }
            Err(other) => other,
        };
        match target {
            Bound::Use(of) => {
                self.invoke(*of, CallKind::Let, Some(value));
            }
            Bound::Value(object) if is_object(&object.kind) => {
                let usual = self.usual_member(object, Arguments::None, span);
                self.assign(usual, value, span);
            }
            Bound::Value(Operand { at: At::Constant(_), .. }) => self.problem(span, "Assignment to constant not permitted"),
            Bound::Value(_) | Bound::Named(_) => self.problem(span, "Expected variable or property"),
            Bound::Place(_) | Bound::Wrong => {}
        }
    }

    /// Whether the variant in a register can hold an object.
    pub(super) fn holds_object(&self, register: u16) -> bool {
        self.with_objects.iter().any(
            |name| matches!(self.names.get(name), Some(LocalEntity::Variable(spot)) if spot.base == Base::Register(register)),
        ) || register == 0
    }

    /// `Set target = value`
    pub(super) fn assign_object(&mut self, target: Bound<'a>, value: Operand, span: Span) {
        if matches!(value.kind, Type::Record(_) | Type::Array(_)) || crate::types::is_plain(&value.kind) {
            self.problem(span, "Object required");
            return;
        }
        let target = match self.spot_of(target) {
            Ok(spot) => {
                if crate::types::is_plain(&spot.kind) || matches!(spot.kind, Type::Record(_) | Type::Array(_)) {
                    self.problem(span, "Object required");
                    return;
                }
                let mark = self.free;
                if value.kind == Type::Variant && !matches!(spot.kind, Type::Class(_)) {
                    let register = self.register(&value);
                    let kind = self.type_place(&Type::Object);
                    self.emit(Op::CheckObject { register, kind });
                }
                if let (true, Base::Field(field), []) = (spot.has_events, spot.base, spot.steps.as_slice()) {
                    let from = self.fitted(value.clone(), &spot.kind, false);
                    self.emit(Op::Connect { field, from });
                    self.forget(&value);
                } else {
                    let from = value.clone();
                    self.store(&spot, value);
                    if !matches!((spot.base, spot.steps.as_slice()), (Base::Register(_), [])) {
                        self.forget(&from);
                    }
                }
                self.free = mark;
                self.settle();
                return;
            }
            Err(other) => other,
        };
        match target {
            Bound::Use(of) => {
                self.invoke(*of, CallKind::Set, Some(value));
            }
            Bound::Value(_) | Bound::Named(_) => self.problem(span, "Expected variable or property"),
            Bound::Place(_) | Bound::Wrong => {}
        }
    }

    /// A reference to a place, for a parameter with `ByRef`.
    pub(super) fn refer(&mut self, spot: &Spot, to: u16) {
        let op = match (spot.base, spot.steps.is_empty()) {
            // It refers to the variable of the caller already, or has the value itself.
            (Base::Followed(_), true) => Op::Refer { to, place: self.place(spot) },
            _ => Op::Refer { to, place: self.place(spot) },
        };
        self.emit(op);
    }
}
