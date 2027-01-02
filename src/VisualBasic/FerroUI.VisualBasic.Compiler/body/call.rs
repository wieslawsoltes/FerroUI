//! Calls.

use super::bind::{Arguments, Bound, Use, What};
use super::{At, Body, Operand, Spot};
use crate::types::{is_object, is_plain};
use ferroui_visualbasic_runtime::{Base, CallKind, LateCall, Link, Op, Parameter, Target, Type, Value};
use ferroui_visualbasic_syntax::{fold, is_same_name, Argument, Span};
use std::rc::Rc;

/// What a parameter is given.
#[derive(Clone, Copy)]
enum Given<'a> {
    Nothing,
    Argument(&'a Argument),
    Key(&'a str),
}

/// The arguments in the order of the parameters, and those for `ParamArray`.
struct Gathered<'a> {
    given: Vec<Given<'a>>,
    rest: Vec<&'a Argument>,
    /// One of them fits no parameter, which is the mistake to tell of.
    is_wrong: bool,
}

/// An argument that goes back to its variable after the call.
struct Back {
    from: u16,
    kind: Type,
    spot: Spot,
    /// A register with a reference to the place, which needs the registers of its indexes no more.
    reference: Option<u16>,
}

impl<'a> Body<'a> {
    /// Gives each parameter its argument.
    fn gather(&mut self, names: &[Rc<str>], list: Option<usize>, arguments: Arguments<'a>, span: Span) -> Gathered<'a> {
        let mut gathered = Gathered { given: vec![Given::Nothing; names.len()], rest: Vec::new(), is_wrong: false };
        match arguments {
            Arguments::None => {}
            Arguments::Key(key) => match gathered.given.first_mut() {
                Some(first) => *first = Given::Key(key),
                None => self.problem(span, "Wrong number of arguments or invalid property assignment"),
            },
            Arguments::Listed(arguments) => {
                for (at, argument) in arguments.iter().enumerate() {
                    if let Some(name) = &argument.name {
                        let found = names.iter().position(|own| is_same_name(own, &name.text));
                        match found {
                            Some(at) if matches!(gathered.given[at], Given::Nothing) => {
                                gathered.given[at] = Given::Argument(argument)
                            }
                            Some(_) => self.problem(name.span, "Named argument already specified"),
                            None => {
                                self.problem(name.span, "Named argument not found");
                                gathered.is_wrong = true;
                            }
                        }
                    } else if list.is_some_and(|list| at >= list) {
                        gathered.rest.push(argument);
                    } else if at >= names.len() {
                        self.problem(span, "Wrong number of arguments or invalid property assignment");
                        break;
                    } else if argument.value.is_some() {
                        gathered.given[at] = Given::Argument(argument);
                    }
                }
            }
        }
        gathered
    }

    /// Uses something: calls it, reads it, or gives it a value.
    pub(super) fn invoke(&mut self, of: Use<'a>, kind: CallKind, value: Option<Operand>) -> Operand {
        match of.what.clone() {
            What::Procedure(set) => {
                let at = match kind {
                    CallKind::Set if set.set.is_none() && set.change.is_some() => {
                        self.problem(of.span, "Invalid use of property");
                        return self.wrong();
                    }
                    kind => set.of(kind),
                };
                let Some(at) = at else { return self.through(of, kind, value) };
                let world = self.world;
                let info = &world.procedures[usize::from(at)];
                let object = match (info.has_object, of.object) {
                    (false, _) => None,
                    (true, Some(object)) => Some(object),
                    (true, None) => match self.me(of.span) {
                        Some(me) => Some(me),
                        None => return self.wrong(),
                    },
                };
                let result = info.result.clone();
                self.call_with(&info.parameters, object, of.arguments, value, of.span, result, &mut |first| Op::Call {
                    procedure: at,
                    first,
                })
            }
            What::Member(module) => {
                let Some((member, target)) = self.members_of(module, &of.name, kind) else {
                    return self.through(of, kind, value);
                };
                let world = self.world;
                let (parameters, result) = match target {
                    Target::Procedure(at) => {
                        let info = &world.procedures[usize::from(at)];
                        (info.parameters.clone(), info.result.clone())
                    }
                    Target::Field(field) => {
                        let kind = self.world.tables.borrow().fields[module][usize::from(field)].kind.clone();
                        if value.is_some() {
                            let parameter =
                                Parameter { name: "value".into(), kind, is_by_ref: false, usual: None, is_list: false };
                            (vec![parameter], None)
                        } else {
                            (Vec::new(), Some(kind))
                        }
                    }
                };
                self.call_with(&parameters, of.object, of.arguments, value, of.span, result, &mut |first| Op::CallMember {
                    first,
                    class: module as u16,
                    member,
                })
            }
            What::Library { library, class, has_object } => self.call_library(of, (library, class, has_object), kind, value),
            What::External(at) => {
                if value.is_some() {
                    return self.through(of, kind, value);
                }
                let external = &self.world.externals[at];
                self.call_external(at as u16, &external.parameters, &of, external.declared.result.clone())
            }
            What::Late => self.call_late(&of, kind, value),
        }
    }

    /// Gives a value to the member that stands for a result, as in `Range("A1") = 5`.
    fn through(&mut self, of: Use<'a>, kind: CallKind, value: Option<Operand>) -> Operand {
        let span = of.span;
        let Some(value) = value else {
            self.problem(span, "Invalid use of property");
            return self.wrong();
        };
        let has_result = match &of.what {
            What::Procedure(set) => set.call.is_some_and(|at| self.world.procedures[usize::from(at)].result.is_some()),
            What::Member(module) => self.members_of(*module, &of.name, CallKind::Get).is_some(),
            What::Library { library, class, .. } => {
                self.world.libraries[*library].classes[*class].member(&of.name, CallKind::Get).is_some()
            }
            _ => false,
        };
        if kind == CallKind::Set || !has_result {
            self.problem(span, "Can't assign to read-only property");
            return self.wrong();
        }
        let result = self.invoke(of, CallKind::Get, None);
        if is_plain(&result.kind) || matches!(result.kind, Type::Record(_) | Type::Array(_)) {
            self.problem(span, "Function call on left-hand side of assignment must return Variant or Object");
            return self.wrong();
        }
        let usual = self.usual_member(result, Arguments::None, span);
        if let Bound::Use(mut of) = usual {
            // A usual member that has no function to change it cannot lead on forever.
            if let What::Library { library, class, .. } = of.what {
                if self.world.libraries[library].classes[class].member(&of.name, CallKind::Let).is_none() {
                    of.what = What::Late;
                }
            }
            return self.invoke(*of, CallKind::Let, Some(value));
        }
        self.wrong()
    }

    /// Calls something with the parameters of a procedure.
    #[expect(clippy::too_many_arguments, reason = "the parts of one call")]
    pub(super) fn call_with(
        &mut self,
        parameters: &[Parameter],
        object: Option<Operand>,
        arguments: Arguments<'a>,
        value: Option<Operand>,
        span: Span,
        result: Option<Type>,
        call: &mut dyn FnMut(u16) -> Op,
    ) -> Operand {
        let names: Vec<Rc<str>> = parameters.iter().map(|parameter| parameter.name.clone()).collect();
        let shown = names.len() - usize::from(value.is_some() && !names.is_empty());
        let list = parameters[..shown].iter().position(|parameter| parameter.is_list);
        let gathered = self.gather(&names[..shown], list, arguments, span);
        // What comes back after the call is before the registers of the procedure.
        let goes_back = |parameter: &Parameter, given: &Given<'a>| {
            let is_loose = matches!(parameter.kind, Type::Variant | Type::Object | Type::Class(_) | Type::String);
            parameter.is_by_ref && is_loose && matches!(given, Given::Argument(one) if is_place(one))
        };
        let count = parameters.iter().zip(&gathered.given).filter(|(parameter, given)| goes_back(parameter, given)).count();
        let mut held = self.take(count * 2);
        let has_object = object.is_some();
        let first = self.take(1 + usize::from(has_object) + parameters.len());
        if let Some(object) = object {
            self.put(object, first + 1, &Type::Variant);
        }
        let start = first + 1 + u16::from(has_object);
        let mut backs = Vec::new();
        for (at, parameter) in parameters[..shown].iter().enumerate() {
            let slot = start + at as u16;
            let mark = self.free;
            if parameter.is_list {
                self.pass_list(&gathered.rest, slot);
            } else {
                let given = gathered.given[at];
                if gathered.is_wrong && matches!(given, Given::Nothing) {
                    continue;
                }
                let hold = goes_back(parameter, &given).then(|| {
                    held += 2;
                    held - 2
                });
                self.pass(slot, parameter, given, hold, &mut backs, span);
            }
            self.free = mark;
        }
        if let (Some(value), Some(parameter)) = (value, parameters.last()) {
            let to = start + shown as u16;
            let mark = self.free;
            if is_object(&parameter.kind) || parameter.kind != Type::Variant {
                self.put(value, to, &parameter.kind);
            } else {
                self.put_plain(value, to, &parameter.kind);
            }
            self.free = mark;
        } else if parameters.is_empty() && shown == 0 && !gathered.rest.is_empty() {
            self.problem(span, "Wrong number of arguments or invalid property assignment");
        }
        self.emit(call(first));
        self.free = first + 1;
        for back in backs {
            self.give_back(back);
        }
        Operand::temporary(first, result.unwrap_or(Type::Variant))
    }

    /// Stores what a call left in an argument.
    fn give_back(&mut self, back: Back) {
        let mark = self.free;
        let value = Operand::temporary(back.from, back.kind);
        match back.reference {
            Some(reference) => {
                let from = self.fitted(value, &back.spot.kind, false);
                self.emit(Op::SetFollowed { reference, from });
                self.emit(Op::Clear { to: reference });
            }
            None => self.store(&back.spot, value),
        }
        self.free = mark;
    }

    /// Puts an argument into the register of its parameter.
    fn pass(&mut self, slot: u16, parameter: &Parameter, given: Given<'a>, hold: Option<u16>, backs: &mut Vec<Back>, span: Span) {
        let argument = match given {
            Given::Nothing => {
                match &parameter.usual {
                    Some(usual) => self.set_constant(slot, usual),
                    None => self.problem(span, format!("Argument not optional: {}", parameter.name)),
                }
                return;
            }
            Given::Key(key) => return self.put(Operand::constant(key.into()), slot, &parameter.kind),
            Given::Argument(argument) => argument,
        };
        let Some(expression) = &argument.value else { return };
        if parameter.is_by_ref && is_place(argument) {
            let bound = self.bind(expression);
            let spot = match self.spot_of(bound) {
                Ok(spot) => spot,
                Err(other) => {
                    let value = self.read(other, &None);
                    return self.put(value, slot, &parameter.kind);
                }
            };
            self.ensure(&spot);
            let is_same = spot.kind == parameter.kind
                || matches!((&spot.kind, &parameter.kind), (Type::Variant, Type::Array(_)))
                || matches!((&spot.kind, &parameter.kind), (Type::Fixed(_), Type::Fixed(_)));
            if is_same {
                return self.refer(&spot, slot);
            }
            let can_hold = match &parameter.kind {
                Type::Variant => true,
                Type::String => matches!(spot.kind, Type::Fixed(_)),
                Type::Object | Type::Class(_) => is_object(&spot.kind),
                _ => false,
            };
            let Some(hold) = hold.filter(|_| can_hold) else {
                self.problem(expression.span, "ByRef argument type mismatch");
                return;
            };
            // The procedure changes a copy, which goes back after the call.
            let reference = (!spot.steps.is_empty()).then_some(hold + 1);
            if let Some(reference) = reference {
                self.refer(&spot, reference);
            }
            let value = self.read(Bound::Place(Spot { new: None, ..spot.clone() }), &None);
            self.put(value, hold, &parameter.kind);
            self.refer(&Spot::new(Base::Register(hold), parameter.kind.clone()), slot);
            backs.push(Back { from: hold, kind: parameter.kind.clone(), spot, reference });
            return;
        }
        let value = self.value(expression, &Some((slot, parameter.kind.clone())));
        self.check_array(&value, &parameter.kind, expression.span);
        self.put(value, slot, &parameter.kind);
    }

    fn check_array(&mut self, value: &Operand, kind: &Type, span: Span) {
        if matches!(kind, Type::Array(_)) && !matches!(value.kind, Type::Array(_) | Type::Variant) {
            self.problem(span, "Type mismatch: array or user-defined type expected");
        }
    }

    /// The arguments of a `ParamArray`, as one array.
    fn pass_list(&mut self, rest: &[&'a Argument], slot: u16) {
        let first = self.take(rest.len());
        for (at, argument) in rest.iter().enumerate() {
            let to = first + at as u16;
            let mark = self.free;
            match &argument.value {
                Some(value) => {
                    let value = self.value(value, &Some((to, Type::Variant)));
                    self.put(value, to, &Type::Variant);
                }
                None => self.set_constant(to, &Value::Missing),
            }
            self.free = mark;
        }
        self.emit(Op::List { to: slot, first, count: rest.len() as u16 });
    }

    fn link(&mut self, link: Link) -> u16 {
        if let Some(at) = self.link_places.get(&link) {
            return *at;
        }
        let at = self.links.len() as u16;
        self.links.push(link.clone());
        self.link_places.insert(link, at);
        at
    }

    fn call_library(&mut self, of: Use<'a>, at: (usize, usize, bool), kind: CallKind, value: Option<Operand>) -> Operand {
        let (library, class, has_object) = at;
        let world = self.world;
        let info = &world.libraries[library];
        let class = &info.classes[class];
        let Some(member) = class.member(&of.name, kind) else { return self.through(of, kind, value) };
        let member = &class.members[member];
        if !has_object && value.is_none() && library == 0 {
            if let Some(result) = self.call_known(&of) {
                return result;
            }
        }
        let signature = member.signature();
        let parameters = &signature.parameters;
        let names: Vec<Rc<str>> = parameters.iter().map(|parameter| parameter.name.clone()).collect();
        let shown = names.len() - usize::from(value.is_some() && !names.is_empty());
        let list = parameters[..shown].iter().position(|parameter| parameter.is_list);
        let gathered = self.gather(&names[..shown], list, of.arguments, of.span);
        let last = gathered.given.iter().rposition(|given| !matches!(given, Given::Nothing)).map_or(0, |at| at + 1);
        let count = match (value.is_some(), list) {
            (true, _) => parameters.len(),
            (false, Some(list)) if !gathered.rest.is_empty() => list + 1,
            _ => last,
        };
        let changes = parameters.iter().any(|parameter| parameter.is_by_ref);
        let mut held = self.take(if changes { parameters.len() } else { 0 });
        let first = self.take(1 + usize::from(has_object) + count);
        if let Some(object) = of.object {
            self.put(object, first + 1, &Type::Variant);
        }
        let start = first + 1 + u16::from(has_object);
        let mut can_be_null = false;
        let mut backs = Vec::new();
        for (at, parameter) in parameters[..shown].iter().enumerate() {
            let slot = start + at as u16;
            let mark = self.free;
            match gathered.given[at] {
                _ if parameter.is_list && at < count => self.pass_list(&gathered.rest, slot),
                Given::Nothing => {
                    if !parameter.is_optional && !gathered.is_wrong {
                        self.problem(of.span, format!("Argument not optional: {}", parameter.name));
                    } else if at < count {
                        self.set_constant(slot, &Value::Missing);
                    }
                }
                Given::Key(key) => self.set_constant(slot, &key.into()),
                Given::Argument(Argument { value: Some(expression), .. }) => {
                    let value = if parameter.is_by_ref && is_place_of(expression) {
                        let bound = self.bind(expression);
                        match self.spot_of(bound) {
                            Ok(spot) => {
                                self.ensure(&spot);
                                let reference = (!spot.steps.is_empty()).then_some(held);
                                if let Some(reference) = reference {
                                    self.refer(&spot, reference);
                                    held += 1;
                                }
                                backs.push(Back { from: slot, kind: Type::Variant, spot: spot.clone(), reference });
                                self.read(Bound::Place(Spot { new: None, ..spot }), &None)
                            }
                            Err(other) => self.read(other, &None),
                        }
                    } else {
                        self.value(expression, &Some((slot, Type::Variant)))
                    };
                    can_be_null |= !is_plain(&value.kind);
                    self.put(value, slot, &Type::Variant);
                }
                Given::Argument(_) => {}
            }
            self.free = mark;
        }
        if let Some(value) = value {
            let to = start + shown as u16;
            let mark = self.free;
            if kind == CallKind::Set || parameters.last().is_some_and(|parameter| parameter.takes_objects) {
                self.put(value, to, &Type::Variant);
            } else {
                self.put_offered(value, to);
            }
            self.free = mark;
        }
        let link = Link {
            library: info.name.clone(),
            class: class.name.clone(),
            member: member.name.clone(),
            kind: member.kind,
            has_object,
            changes: !backs.is_empty(),
        };
        let link = self.link(link);
        self.emit(Op::CallHost { link, first, count: count as u16 });
        self.free = start + count as u16;
        for back in backs {
            self.give_back(back);
        }
        self.free = first + 1;
        let kind = match &signature.result {
            Some(result) if result.can_be_null && can_be_null => return Operand::temporary(first, Type::Variant).plain(),
            Some(result) => world.type_of_info(library, &result.of),
            None => Type::Variant,
        };
        // Other libraries are trusted less to give what they say.
        if library != 0 && is_plain(&kind) {
            let place = self.type_place(&kind);
            self.emit(Op::Convert { to: first, from: first, kind: place });
        }
        Operand::temporary(first, kind)
    }

    /// Functions of the standard library that the compiler knows.
    fn call_known(&mut self, of: &Use<'a>) -> Option<Operand> {
        let Arguments::Listed(arguments) = of.arguments else { return None };
        let kind = match &*of.name {
            "cbool" => Type::Boolean,
            "cbyte" => Type::Byte,
            "ccur" => Type::Currency,
            "cdate" => Type::Date,
            "cdbl" => Type::Double,
            "cdec" => Type::Decimal,
            "cint" => Type::Integer,
            "clng" => Type::Long,
            "clnglng" | "clngptr" => Type::LongLong,
            "csng" => Type::Single,
            "cstr" => Type::String,
            "array" if self.world.tree(self.module).options.base == 1 => {
                let first = self.take(2);
                let all: Vec<&Argument> = arguments.iter().collect();
                self.pass_list(&all, first + 1);
                self.hidden("_ArrayFrom1", first, 1);
                self.free = first + 1;
                return Some(Operand::temporary(first, Type::Variant).plain());
            }
            "len" | "lenb" => {
                let [Argument { value: Some(value), name: None, .. }] = arguments else { return None };
                let kind = self.quiet_kind(value)?;
                let size = match kind {
                    Type::Byte => 1,
                    Type::Boolean | Type::Integer => 2,
                    Type::Long | Type::Single => 4,
                    Type::LongLong | Type::Double | Type::Currency | Type::Date => 8,
                    _ => return None,
                };
                return Some(Operand::constant(Value::Long(size)));
            }
            _ => return None,
        };
        let [Argument { value: Some(value), name: None, .. }] = arguments else { return None };
        let mark = self.free;
        let value = self.value(value, &None);
        if value.kind == kind {
            return Some(value.plain());
        }
        if let At::Constant(constant) = &value.at {
            if let (Ok(converted), false) = (constant.to_kind(&kind, 1900), kind == Type::Date) {
                return Some(Operand::constant(converted));
            }
        }
        let from = self.register(&value);
        self.free = mark;
        let to = self.take(1);
        let place = self.type_place(&kind);
        self.emit(Op::Convert { to, from, kind: place });
        Some(Operand::temporary(to, kind))
    }

    /// Calls a hidden function of the standard library, whose arguments are in registers.
    pub(super) fn hidden(&mut self, name: &str, first: u16, count: u16) {
        let library = &self.world.libraries[0];
        let folded = fold(name);
        let class = library.classes.iter().find(|class| !class.named(&folded).is_empty());
        let link = Link {
            library: library.name.clone(),
            class: class.map_or_else(|| "".into(), |class| class.name.clone()),
            member: name.into(),
            kind: CallKind::Method,
            has_object: false,
            changes: false,
        };
        let link = self.link(link);
        self.emit(Op::CallHost { link, first, count });
    }

    /// Calls a hidden function with values that are evaluated already.
    pub(super) fn call_hidden(&mut self, name: &str, arguments: Vec<Operand>, result: Type) -> Operand {
        let first = self.take(1 + arguments.len());
        let count = arguments.len() as u16;
        for (at, argument) in arguments.into_iter().enumerate() {
            self.put(argument, first + 1 + at as u16, &Type::Variant);
        }
        self.hidden(name, first, count);
        self.free = first + 1;
        Operand::temporary(first, result).plain()
    }

    fn call_external(&mut self, at: u16, parameters: &[Parameter], of: &Use<'a>, result: Option<Type>) -> Operand {
        let names: Vec<Rc<str>> = parameters.iter().map(|parameter| parameter.name.clone()).collect();
        let gathered = self.gather(&names, None, of.arguments, of.span);
        let first = self.take(1 + parameters.len());
        for (at, parameter) in parameters.iter().enumerate() {
            let slot = first + 1 + at as u16;
            let mark = self.free;
            match gathered.given[at] {
                Given::Argument(argument @ Argument { value: Some(expression), .. })
                    if parameter.is_by_ref && is_place(argument) =>
                {
                    let bound = self.bind(expression);
                    match self.spot_of(bound) {
                        Ok(spot) => self.refer(&spot, slot),
                        Err(other) => {
                            let value = self.read(other, &None);
                            self.put(value, slot, &parameter.kind);
                        }
                    }
                }
                given => self.pass(slot, parameter, given, None, &mut Vec::new(), of.span),
            }
            self.free = mark;
        }
        self.emit(Op::CallDeclared { declared: at, first });
        self.free = first + 1;
        Operand::temporary(first, result.unwrap_or(Type::Variant))
    }

    /// Calls a member that is found by its name while the program runs.
    fn call_late(&mut self, of: &Use<'a>, kind: CallKind, value: Option<Operand>) -> Operand {
        let mut names = Vec::new();
        let arguments: Vec<Given<'a>> = match of.arguments {
            Arguments::None => Vec::new(),
            Arguments::Key(key) => vec![Given::Key(key)],
            Arguments::Listed(list) => {
                names.extend(list.iter().filter_map(|argument| argument.name.as_ref()).map(|name| Rc::from(fold(&name.text))));
                // Those with a name are behind the others.
                let plain = list.iter().filter(|argument| argument.name.is_none());
                plain.chain(list.iter().filter(|argument| argument.name.is_some())).map(Given::Argument).collect()
            }
        };
        let can_change = |given: &Given<'a>| value.is_none() && matches!(given, Given::Argument(one) if is_place(one));
        let mut held = self.take(arguments.iter().filter(|given| can_change(given)).count());
        let count = arguments.len() + usize::from(value.is_some());
        let first = self.take(2 + count);
        if let Some(object) = of.object.clone() {
            self.put(object, first + 1, &Type::Variant);
        }
        let mut backs = Vec::new();
        for (at, given) in arguments.iter().enumerate() {
            let slot = first + 2 + at as u16;
            let mark = self.free;
            match given {
                Given::Key(key) => self.set_constant(slot, &Value::from(*key)),
                Given::Argument(Argument { value: Some(expression), .. }) => {
                    let value = if can_change(given) {
                        let bound = self.bind(expression);
                        match self.spot_of(bound) {
                            Ok(spot) => {
                                self.ensure(&spot);
                                let reference = (!spot.steps.is_empty()).then_some(held);
                                if let Some(reference) = reference {
                                    self.refer(&spot, reference);
                                    held += 1;
                                }
                                backs.push(Back { from: slot, kind: Type::Variant, spot: spot.clone(), reference });
                                self.read(Bound::Place(Spot { new: None, ..spot }), &None)
                            }
                            Err(other) => self.read(other, &None),
                        }
                    } else {
                        self.value(expression, &Some((slot, Type::Variant)))
                    };
                    self.put(value, slot, &Type::Variant);
                }
                _ => self.set_constant(slot, &Value::Missing),
            }
            self.free = mark;
        }
        if let Some(value) = value {
            let to = first + 2 + arguments.len() as u16;
            let mark = self.free;
            // The member that is found takes an object as it is, or the value that it stands for.
            self.put(value, to, &Type::Variant);
            self.free = mark;
        }
        self.calls.push(LateCall { name: of.name.clone(), kind, count: count as u16, names });
        self.emit(Op::CallLate { call: self.calls.len() as u16 - 1, first });
        self.free = first + 2 + count as u16;
        for back in backs {
            let done = self.label();
            self.jump(Op::JumpIfMissing { register: back.from, target: 0 }, done);
            self.give_back(back);
            self.place_label(done);
        }
        self.free = first + 1;
        Operand::temporary(first, Type::Variant)
    }
}

/// Whether the argument can be changed by the procedure.
fn is_place(argument: &Argument) -> bool {
    !argument.is_by_value && argument.value.as_ref().is_some_and(is_place_of)
}

fn is_place_of(expression: &ferroui_visualbasic_syntax::Expression) -> bool {
    expression.is_place() || matches!(expression.kind, ferroui_visualbasic_syntax::ExpressionKind::Me)
}
