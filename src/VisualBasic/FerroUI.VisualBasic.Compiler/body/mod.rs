//! The body of a procedure.

mod bind;
mod call;
mod expression;
mod statement;

use crate::types::is_object;
use crate::world::{Entity, ProcedureInfo, World};
use crate::{walk, Problem};
use ferroui_visualbasic_runtime::{
    Base, LateCall, Link, Local, Member, Op, PlaceInfo, Procedure, Resize, Statement as Mark, Step, Type, Value,
};
use ferroui_visualbasic_syntax::{
    fold, Block, Constants, ExpressionKind, Name, Span, Statement, StatementKind, Target, Variable,
};
use rustc_hash::{FxHashMap, FxHashSet};
use std::collections::hash_map::Entry;
use std::rc::Rc;

/// How many constants of a procedure have a register of their own, which has them from the
/// beginning.
const MOST_FIXED: usize = 32;

/// Where a value is.
#[derive(Clone, Debug)]
pub(crate) enum At {
    /// A variable, or something else that stays.
    Register(u16),
    /// A register that only this value uses.
    Temporary(u16),
    Constant(Value),
}

#[derive(Clone, Debug)]
pub(crate) struct Operand {
    pub at: At,
    pub kind: Type,
    /// Whether the value of a variant can be an object.
    pub can_be_object: bool,
}

impl Operand {
    fn constant(value: Value) -> Self {
        let kind = value.kind();
        Self { at: At::Constant(value), kind, can_be_object: false }
    }

    fn temporary(register: u16, kind: Type) -> Self {
        let can_be_object = kind == Type::Variant || is_object(&kind);
        Self { at: At::Temporary(register), kind, can_be_object }
    }

    fn register(register: u16, kind: Type) -> Self {
        Self { at: At::Register(register), ..Self::temporary(register, kind) }
    }

    /// The result of an operator, which is never an object.
    fn plain(mut self) -> Self {
        self.can_be_object = false;
        self
    }
}

/// A variable with what is behind it.
#[derive(Clone, Debug)]
pub(crate) struct Spot {
    pub base: Base,
    pub steps: Vec<Step>,
    pub kind: Type,
    pub new: Option<u16>,
    pub has_events: bool,
}

impl Spot {
    fn new(base: Base, kind: Type) -> Self {
        Self { base, steps: Vec::new(), kind, new: None, has_events: false }
    }
}

/// A register for a result, with the type that it takes.
pub(crate) type Want = Option<(u16, Type)>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Label(usize);

/// A name of the procedure.
#[derive(Clone, Debug)]
enum LocalEntity {
    Variable(Spot),
    Constant(Option<Value>),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum ConstantKey {
    Number(u8, u64),
    Text(Vec<u16>),
}

impl ConstantKey {
    fn of(value: &Value) -> Option<Self> {
        Some(match value {
            Value::Empty => Self::Number(0, 0),
            Value::Null => Self::Number(1, 0),
            Value::Missing => Self::Number(2, 0),
            Value::Boolean(value) => Self::Number(3, u64::from(*value)),
            Value::Byte(value) => Self::Number(4, u64::from(*value)),
            Value::Integer(value) => Self::Number(5, *value as u64),
            Value::Long(value) => Self::Number(6, *value as u64),
            Value::LongLong(value) => Self::Number(7, *value as u64),
            Value::Single(value) => Self::Number(8, u64::from(value.to_bits())),
            Value::Double(value) => Self::Number(9, value.to_bits()),
            Value::Currency(value) => Self::Number(10, *value as u64),
            Value::Date(value) => Self::Number(11, value.to_bits()),
            Value::Object(None) => Self::Number(12, 0),
            Value::String(text) => Self::Text(text.units().to_vec()),
            _ => return None,
        })
    }
}

/// What a round of compiling found out for the next one.
#[derive(Default)]
pub(crate) struct Known {
    /// Variables that are used without a declaration.
    implicit: Vec<(Rc<str>, Type)>,
    /// Their names, folded.
    names: FxHashSet<String>,
    /// The constants that are used, in this order.
    constants: Vec<Value>,
}

enum Loop {
    Do(Label),
    For(Label),
}

/// The object of a `With`.
#[derive(Clone)]
enum With {
    Object(Operand),
    Spot(Spot),
    Wrong,
}

/// Compiles one procedure.
pub(crate) struct Body<'a> {
    world: &'a World,
    module: usize,
    /// The place of the procedure in the program; `None` for a piece of code of its own.
    procedure: Option<u16>,
    /// The function whose variables the code has as parameters, and the type of its result.
    pub(crate) inside: Option<(u16, Type)>,
    info: ProcedureInfo,
    compares_text: bool,
    is_explicit: bool,
    code: Vec<Op>,
    marks: Vec<Mark>,
    lines: Vec<(u16, i32)>,
    constants: Vec<Value>,
    constant_places: FxHashMap<ConstantKey, u16>,
    types: Vec<Type>,
    places: Vec<PlaceInfo>,
    sizes: Vec<Resize>,
    links: Vec<Link>,
    link_places: FxHashMap<Link, u16>,
    calls: Vec<LateCall>,
    /// The targets of `On … GoTo`.
    lists: Vec<Vec<Label>>,
    /// The step of each label.
    labels: Vec<Option<u16>>,
    jumps: Vec<(usize, Label)>,
    /// The first register that is free, where those of a statement begin, and how many there are.
    free: u16,
    floor: u16,
    most: u16,
    first: Vec<Value>,
    locals: Vec<Local>,
    names: FxHashMap<String, LocalEntity>,
    /// The variants that can hold an object.
    with_objects: FxHashSet<String>,
    fixed: FxHashMap<ConstantKey, u16>,
    known: Known,
    seen: FxHashSet<ConstantKey>,
    named_labels: FxHashMap<String, Label>,
    line_labels: FxHashMap<u32, Label>,
    loops: Vec<Loop>,
    withs: Vec<With>,
    end: Label,
    pub problems: Vec<Problem>,
}

/// Compiles a procedure of a module.
pub(crate) fn compile_procedure(world: &World, at: u16) -> (Procedure, Vec<Problem>) {
    let info = &world.procedures[usize::from(at)];
    let tree = world.tree(info.module);
    let ferroui_visualbasic_syntax::Item::Procedure(own) = &tree.items[info.item] else { return Default::default() };
    let mut known = Known::default();
    let before = world.tables.borrow().problems.len();
    for round in 0.. {
        // Each round finds the same mistakes of declarations.
        world.tables.borrow_mut().problems.truncate(before);
        let count = known.implicit.len();
        let mut body = Body::new(world, info.module, Some(at), info.clone(), known);
        let errors = tree.errors.iter().filter(|error| own.span.contains(error.span.start));
        body.problems.extend(errors.map(|error| Problem::of_syntax(info.module, error)));
        body.run(&own.body, own.is_static, own.end);
        if round > 0 && body.known.implicit.len() == count {
            return body.finish();
        }
        known = body.known;
    }
    Default::default()
}

impl<'a> Body<'a> {
    pub(crate) fn new(world: &'a World, module: usize, procedure: Option<u16>, info: ProcedureInfo, known: Known) -> Self {
        let options = world.tree(module).options;
        let first = info.result.as_ref().map_or(Value::Empty, |kind| kind.first_value(&world.records));
        let mut body = Self {
            world,
            module,
            procedure,
            inside: None,
            compares_text: options.compares_text,
            is_explicit: options.is_explicit,
            code: Vec::new(),
            marks: Vec::new(),
            lines: Vec::new(),
            constants: Vec::new(),
            constant_places: FxHashMap::default(),
            types: Vec::new(),
            places: Vec::new(),
            sizes: Vec::new(),
            links: Vec::new(),
            link_places: FxHashMap::default(),
            calls: Vec::new(),
            lists: Vec::new(),
            labels: vec![None],
            jumps: Vec::new(),
            free: 1 + u16::from(info.has_object),
            floor: 0,
            most: 0,
            first: vec![first],
            locals: Vec::new(),
            names: FxHashMap::default(),
            with_objects: FxHashSet::default(),
            fixed: FxHashMap::default(),
            known,
            seen: FxHashSet::default(),
            named_labels: FxHashMap::default(),
            line_labels: FxHashMap::default(),
            loops: Vec::new(),
            withs: Vec::new(),
            end: Label(0),
            problems: Vec::new(),
            info,
        };
        for parameter in body.info.parameters.clone() {
            let register = body.take(1);
            let place = if parameter.is_by_ref { Base::Followed(register) } else { Base::Register(register) };
            body.locals.push(Local { name: parameter.name.clone(), kind: parameter.kind.clone(), place });
            let spot = Spot::new(place, parameter.kind);
            if body.names.insert(fold(&parameter.name), LocalEntity::Variable(spot)).is_some() {
                let span = body.header();
                body.problem(span, "Duplicate declaration in current scope");
            }
        }
        body
    }

    fn header(&self) -> Span {
        match &self.world.tree(self.module).items.get(self.info.item) {
            Some(ferroui_visualbasic_syntax::Item::Procedure(own)) if self.procedure.is_some() => own.header,
            _ => Span::default(),
        }
    }

    fn problem(&mut self, span: Span, message: impl Into<String>) {
        self.problems.push(Problem { module: self.module, span, message: message.into(), is_warning: false });
    }

    fn warn(&mut self, span: Span, message: impl Into<String>) {
        self.problems.push(Problem { module: self.module, span, message: message.into(), is_warning: true });
    }

    /// Takes registers that follow each other.
    fn take(&mut self, count: usize) -> u16 {
        let first = self.free;
        self.free = self.free.saturating_add(count.min(60_000) as u16);
        self.most = self.most.max(self.free);
        first
    }

    fn emit(&mut self, op: Op) {
        self.code.push(op);
    }

    fn step(&self) -> u16 {
        self.code.len().min(usize::from(u16::MAX)) as u16
    }

    fn label(&mut self) -> Label {
        self.labels.push(None);
        Label(self.labels.len() - 1)
    }

    fn place_label(&mut self, label: Label) {
        self.labels[label.0] = Some(self.step());
    }

    /// Emits a step that jumps.
    fn jump(&mut self, op: Op, label: Label) {
        self.jumps.push((self.code.len(), label));
        self.code.push(op);
    }

    /// The steps from here on belong to a statement.
    fn mark(&mut self, span: Span) {
        let mark = Mark { step: self.step(), start: span.start, end: span.end };
        match self.marks.last_mut() {
            Some(last) if last.step == mark.step => *last = mark,
            _ => self.marks.push(mark),
        }
    }

    /// The steps from here on belong to no statement, and no error can lead behind them.
    fn mark_hidden(&mut self) {
        if self.marks.last().is_none_or(|last| last.step != self.step()) {
            self.mark(Span::default());
        }
    }

    fn type_place(&mut self, kind: &Type) -> u16 {
        let at = self.types.iter().position(|own| own == kind).unwrap_or_else(|| {
            self.types.push(kind.clone());
            self.types.len() - 1
        });
        at as u16
    }

    fn place(&mut self, spot: &Spot) -> u16 {
        // Places that are used again are near each other.
        let from = self.places.len().saturating_sub(24);
        let found = self.places[from..].iter().position(|own| own.base == spot.base && own.steps == spot.steps);
        let at = found.map_or(self.places.len(), |at| from + at);
        if at == self.places.len() {
            self.places.push(PlaceInfo { base: spot.base, steps: spot.steps.clone() });
        }
        at as u16
    }

    fn constant_place(&mut self, value: &Value) -> u16 {
        let key = ConstantKey::of(value);
        let next = self.constants.len() as u16;
        if let Some(key) = key {
            match self.constant_places.entry(key) {
                Entry::Occupied(place) => return *place.get(),
                Entry::Vacant(place) => place.insert(next),
            };
        }
        self.constants.push(value.clone());
        next
    }

    /// Puts a constant into a register.
    fn set_constant(&mut self, to: u16, value: &Value) {
        let op = match value {
            Value::Empty => Op::Clear { to },
            Value::Boolean(value) => Op::Boolean { to, value: u16::from(*value) },
            Value::Integer(value) => Op::Integer { to, value: *value as u16 },
            Value::Long(value) => Op::Long { to, low: *value as u16, high: (*value as u32 >> 16) as u16 },
            other => Op::Constant { to, index: self.constant_place(other) },
        };
        self.emit(op);
    }

    /// A register with a constant.
    fn constant(&mut self, value: &Value) -> u16 {
        if let Some(key) = ConstantKey::of(value) {
            if let Some(register) = self.fixed.get(&key) {
                return *register;
            }
            if self.seen.len() < MOST_FIXED && self.seen.insert(key) {
                self.known.constants.push(value.clone());
            }
        }
        let to = self.take(1);
        self.set_constant(to, value);
        to
    }

    /// The register of a value.
    fn register(&mut self, operand: &Operand) -> u16 {
        match &operand.at {
            At::Register(at) | At::Temporary(at) => *at,
            At::Constant(value) => self.constant(&value.clone()),
        }
    }

    /// A register for a result of a type: the one that is wanted, or a new one.
    fn result(&mut self, kind: &Type, want: &Want) -> u16 {
        match want {
            Some((register, wanted)) if wanted == kind || *wanted == Type::Variant => *register,
            _ => self.take(1),
        }
    }

    /// Puts a value into a register of a type. An object stays one in a variant.
    fn put(&mut self, value: Operand, to: u16, kind: &Type) {
        let is_temporary = matches!(value.at, At::Temporary(_));
        let from = match value.at {
            At::Constant(constant) => {
                let is_dated = matches!((&constant, kind), (Value::String(_), Type::Date));
                match constant.to_kind(kind, 1900) {
                    Ok(converted) if !is_dated => return self.set_constant(to, &converted),
                    _ => {
                        self.set_constant(to, &constant);
                        to
                    }
                }
            }
            At::Register(from) | At::Temporary(from) => {
                let is_same = value.kind == *kind
                    || *kind == Type::Variant
                    || *kind == Type::Object && is_object(&value.kind)
                    || *kind == Type::String && matches!(value.kind, Type::Fixed(_));
                if is_same {
                    if from != to {
                        self.emit(if is_temporary { Op::Move { to, from } } else { Op::Copy { to, from } });
                    }
                    return;
                }
                from
            }
        };
        let op = match (&value.kind, kind) {
            (Type::Integer, Type::Long) => Op::IntegerToLong { to, from },
            (Type::Integer | Type::Long, Type::Double) => Op::LongToDouble { to, from },
            _ => Op::Convert { to, from, kind: self.type_place(kind) },
        };
        self.emit(op);
        if from != to && is_temporary && is_object(&value.kind) {
            self.emit(Op::Clear { to: from });
        }
    }

    /// Puts a value into a register as an assignment without `Set` does: an object gives its usual
    /// member.
    fn put_plain(&mut self, value: Operand, to: u16, kind: &Type) {
        if *kind == Type::Variant && value.can_be_object {
            let from = self.register(&value);
            self.emit(Op::Plain { to, from });
            return;
        }
        self.put(value, to, kind);
    }

    /// The same for the new value of a property: an object that stands for no value is passed itself.
    fn put_offered(&mut self, value: Operand, to: u16) {
        if value.can_be_object {
            let from = self.register(&value);
            self.emit(Op::Offer { to, from });
            return;
        }
        self.put(value, to, &Type::Variant);
    }

    /// Lets go of a value that nothing used.
    fn forget(&mut self, value: &Operand) {
        if let At::Temporary(to) = value.at {
            if !crate::types::is_plain(&value.kind) {
                self.emit(Op::Clear { to });
            }
        }
    }

    /// An object that is gone can have a `Class_Terminate`.
    fn settle(&mut self) {
        if self.world.terminates {
            self.emit(Op::Settle {});
        }
    }

    /// The value of an expression that is always the same.
    fn fold(&self, expression: &ferroui_visualbasic_syntax::Expression) -> Option<Value> {
        self.world.fold(self.module, expression, &|name| self.local_value(name))
    }

    fn local_value(&self, name: &str) -> Option<Option<Value>> {
        self.names.get(name).map(|entity| match entity {
            LocalEntity::Constant(value) => value.clone(),
            LocalEntity::Variable(_) => None,
        })
    }

    /// Declares the variables, constants and labels of the procedure, wherever they are in it.
    fn declare(&mut self, body: &'a [Statement], is_static: bool) {
        let mut statements = Vec::new();
        walk::statements(body, &mut |statement| statements.push(statement));
        for statement in &statements {
            match &statement.kind {
                StatementKind::Variables(list) => {
                    for variable in &list.list {
                        self.declare_variable(variable, is_static || list.is_static);
                    }
                }
                StatementKind::Constants(list) => self.declare_constants(list),
                StatementKind::Label(target) => {
                    let label = self.label();
                    let (is_double, span) = match target {
                        Target::Label(name) => (self.named_labels.insert(fold(&name.text), label).is_some(), name.span),
                        Target::Line(number, span) => (self.line_labels.insert(*number, label).is_some(), *span),
                    };
                    if is_double {
                        self.problem(span, "Duplicate label in current scope");
                    }
                }
                _ => {}
            }
        }
        for statement in &statements {
            if let StatementKind::ReDim { list, .. } = &statement.kind {
                for one in list {
                    if let ExpressionKind::Name(name) = &one.target.kind {
                        self.declare_sized(name, one.of.as_ref());
                    }
                }
            }
        }
        for (name, kind) in self.known.implicit.clone() {
            self.add_local(&name, kind, None);
        }
        for value in std::mem::take(&mut self.known.constants) {
            if let Some(key) = ConstantKey::of(&value) {
                let register = self.take(1);
                self.first.push(value);
                self.fixed.insert(key, register);
            }
        }
        for statement in statements {
            self.find_objects(statement);
        }
    }

    /// Finds the variants that can hold an object: an assignment to one that does changes the
    /// object.
    fn find_objects(&mut self, statement: &'a Statement) {
        let mut names = Vec::new();
        let mut add = |expression: &'a ferroui_visualbasic_syntax::Expression| {
            if let ExpressionKind::Name(name) = &expression.kind {
                names.push(fold(&name.text));
            }
        };
        match &statement.kind {
            StatementKind::Set { target, .. } => add(target),
            StatementKind::ForEach(own) => add(&own.variable),
            _ => {}
        }
        walk::expressions_of(statement, &mut |expression| {
            if let ExpressionKind::Call(_, arguments) = &expression.kind {
                arguments.iter().filter_map(|argument| argument.value.as_ref()).for_each(&mut add);
            }
        });
        self.with_objects.extend(names);
    }

    /// `ReDim` declares an array that nothing else declares.
    fn declare_sized(&mut self, name: &'a Name, of: Option<&'a ferroui_visualbasic_syntax::TypeName>) {
        let folded = fold(&name.text);
        let is_known = self.names.contains_key(&folded)
            || !matches!(self.world.name(self.module, &folded), crate::world::Named::Nothing | crate::world::Named::Symbol(..));
        if !is_known {
            let kind = match of {
                Some(of) => self.world.type_named(self.module, of, &|own| self.local_value(own)),
                None => self.world.usual_type(self.module, name),
            };
            self.add_local(&name.text, Type::Array(Box::new(kind)), None);
        }
    }

    fn add_local(&mut self, name: &Rc<str>, kind: Type, first: Option<Value>) -> Spot {
        let register = self.take(1);
        self.first.push(first.unwrap_or_else(|| kind.first_value(&self.world.records)));
        let place = Base::Register(register);
        self.locals.push(Local { name: name.clone(), kind: kind.clone(), place });
        let spot = Spot::new(place, kind);
        self.names.insert(fold(name), LocalEntity::Variable(spot.clone()));
        spot
    }

    fn declare_variable(&mut self, variable: &'a Variable, is_static: bool) {
        let folded = fold(&variable.name.text);
        if self.names.contains_key(&folded) {
            self.problem(variable.span, "Duplicate declaration in current scope");
            return;
        }
        let (member, new) = self.world.member(self.module, variable, &|name| self.local_value(name));
        if is_static {
            let key = (self.procedure.map_or(usize::MAX, usize::from), folded.clone());
            let known = self.world.tables.borrow().statics.get(&key).copied();
            let place = known.unwrap_or_else(|| {
                let place = self.world.add_field(self.module, member.clone());
                self.world.tables.borrow_mut().statics.insert(key, place);
                place
            });
            self.locals.push(Local { name: member.name, kind: member.kind.clone(), place });
            let spot = Spot { new, ..Spot::new(place, member.kind) };
            self.names.insert(folded, LocalEntity::Variable(spot));
            return;
        }
        let Member { name, kind, .. } = &member;
        let first = member.first_value(&self.world.records);
        let spot = self.add_local(name, kind.clone(), Some(first));
        self.names.insert(folded, LocalEntity::Variable(Spot { new, ..spot }));
    }

    fn declare_constants(&mut self, list: &'a Constants) {
        for constant in &list.list {
            let folded = fold(&constant.name.text);
            if self.names.contains_key(&folded) {
                self.problem(constant.name.span, "Duplicate declaration in current scope");
                continue;
            }
            let kind = match (&constant.of, constant.name.sign) {
                (Some(of), _) => Some(self.world.type_named(self.module, of, &|name| self.local_value(name))),
                (None, Some(sign)) => Some(crate::types::of_basic(sign)),
                _ => None,
            };
            let value = self.fold(&constant.value).and_then(|value| match kind {
                Some(kind) => value.to_kind(&kind, 1900).ok(),
                None => Some(value),
            });
            if value.is_none() {
                self.problem(constant.value.span, "Constant expression required");
            }
            self.names.insert(folded, LocalEntity::Constant(value));
        }
    }

    /// Compiles the statements.
    fn run(&mut self, body: &'a [Statement], is_static: bool, end: Span) {
        let header = self.header();
        if header != Span::default() {
            // The debugger stands at the first line before the procedure begins.
            self.mark(header);
            self.emit(Op::Jump { target: 1 });
        }
        self.declare(body, is_static);
        self.floor = self.free;
        self.block(body);
        self.leave(end);
    }

    fn leave(&mut self, end: Span) {
        self.place_label(self.end);
        self.mark(end);
        self.emit(Op::Return {});
    }

    /// Compiles statements that are no procedure.
    pub(crate) fn statements(&mut self, body: &'a [Statement]) {
        self.is_explicit = false;
        self.run(body, false, Span::default());
    }

    /// Compiles an expression, whose value becomes the result.
    pub(crate) fn result_of(&mut self, expression: &'a ferroui_visualbasic_syntax::Expression) {
        self.declare(&[], false);
        self.floor = self.free;
        self.mark(expression.span);
        let value = self.value(expression, &None);
        self.put(value, 0, &Type::Variant);
        self.leave(Span::default());
    }

    pub(crate) fn into_known(self) -> Known {
        self.known
    }

    /// The compiled procedure. One with mistakes only tells of them.
    pub(crate) fn finish(mut self) -> (Procedure, Vec<Problem>) {
        if self.code.len() >= usize::from(u16::MAX) || self.most >= 60_000 || self.places.len() > usize::from(u16::MAX) {
            let span = self.header();
            self.problem(span, "Procedure too large");
        }
        for (at, label) in std::mem::take(&mut self.jumps) {
            let target = self.labels[label.0].unwrap_or(0);
            set_target(&mut self.code[at], target);
        }
        let jumps = self.lists.iter().map(|list| list.iter().map(|label| self.labels[label.0].unwrap_or(0)).collect()).collect();
        let mut procedure = Procedure {
            name: self.info.name.clone(),
            module: self.module as u16,
            parameters: self.info.parameters.clone(),
            result: self.info.result.clone(),
            has_object: self.info.has_object,
            is_public: self.info.is_public(),
            registers: self.most.max(self.free),
            first: self.first,
            code: self.code,
            constants: self.constants,
            types: self.types,
            places: self.places,
            sizes: self.sizes,
            links: self.links,
            calls: self.calls,
            jumps,
            statements: self.marks,
            lines: self.lines,
            locals: self.locals,
        };
        if let Some(mistake) = self.problems.iter().find(|problem| !problem.is_warning) {
            let text = Value::from(format!("Compile error: {}", mistake.message));
            let register = 1 + u16::from(procedure.has_object) + procedure.parameters.len() as u16;
            procedure.registers = procedure.registers.clamp(register + 1, 60_000);
            procedure.constants = vec![text];
            procedure.code = vec![Op::Constant { to: register, index: 0 }, Op::Fail { number: register }, Op::Return {}];
            let mark = Mark { step: 0, start: mistake.span.start, end: mistake.span.end };
            procedure.statements = vec![mark];
            procedure.lines.clear();
            procedure.first.truncate(usize::from(procedure.registers));
        }
        (procedure, self.problems)
    }

    /// The label of a `GoTo`.
    fn target(&mut self, target: &Target) -> Label {
        let (found, span) = match target {
            Target::Label(name) => (self.named_labels.get(&fold(&name.text)), name.span),
            Target::Line(number, span) => (self.line_labels.get(number), *span),
        };
        match found {
            Some(label) => *label,
            None => {
                self.problem(span, "Label not defined");
                self.end
            }
        }
    }

    /// The label that `Exit` leads to.
    fn exit(&mut self, block: Block, span: Span) -> Label {
        use ferroui_visualbasic_syntax::ProcedureKind as P;
        let found = match block {
            Block::Do => self.loops.iter().rev().find_map(|own| if let Loop::Do(label) = own { Some(*label) } else { None }),
            Block::For => self.loops.iter().rev().find_map(|own| if let Loop::For(label) = own { Some(*label) } else { None }),
            Block::Sub => (self.info.kind == P::Sub || self.procedure.is_none()).then_some(self.end),
            Block::Function => (self.info.kind == P::Function).then_some(self.end),
            Block::Property => (!matches!(self.info.kind, P::Sub | P::Function)).then_some(self.end),
        };
        found.unwrap_or_else(|| {
            let message = match block {
                Block::Do => "Exit Do not within Do...Loop",
                Block::For => "Exit For not within For...Next",
                Block::Sub => "Exit Sub not allowed in Function or Property",
                Block::Function => "Exit Function not allowed in Sub or Property",
                Block::Property => "Exit Property not allowed in Function or Sub",
            };
            self.problem(span, message);
            self.end
        })
    }

    /// Whether the procedure is one of a name.
    fn is_own(&self, entity: &Entity) -> bool {
        matches!(entity, Entity::Procedure(set) if set.call.is_some() && set.call == self.procedure)
    }
}

/// Gives a step that jumps its target.
fn set_target(op: &mut Op, to: u16) {
    match op {
        Op::Jump { target }
        | Op::JumpIf { target, .. }
        | Op::JumpUnless { target, .. }
        | Op::UnlessEqual { target, .. }
        | Op::UnlessUnequal { target, .. }
        | Op::UnlessLess { target, .. }
        | Op::UnlessLessEqual { target, .. }
        | Op::UnlessGreater { target, .. }
        | Op::UnlessGreaterEqual { target, .. }
        | Op::JumpIfObject { target, .. }
        | Op::JumpIfMissing { target, .. }
        | Op::First { exit: target, .. }
        | Op::Next { body: target, .. }
        | Op::EachNext { exit: target, .. }
        | Op::OnErrorGoTo { target }
        | Op::ResumeAt { target }
        | Op::GoSub { target } => *target = to,
        _ => {}
    }
}
