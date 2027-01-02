//! What the modules of a project declare.

use crate::types::{is_object, literal, of_basic, operate, result_of, result_of_unary};
use crate::{Problem, Project, Source};
use ferroui_visualbasic_runtime::{
    self as runtime, Base, CallKind, ClassInfo, ClassMember, Handlers, Library, Member, ModuleKind, Program, RecordType, Symbol,
    Target, Type, TypeInfo, Value,
};
use ferroui_visualbasic_syntax::{
    fold, Access, BasicType, Expression, ExpressionKind, Item, Literal, Module, Name, ProcedureKind, Span, TypeName,
    TypeNameKind, UnaryOperator, Variable,
};
use rustc_hash::FxHashMap;
use std::cell::RefCell;
use std::rc::Rc;

/// Something that a module declares and that expressions can name.
#[derive(Clone, Debug)]
pub(crate) enum Entity {
    Variable(Declared),
    /// A place in [`World::constants`].
    Constant(usize),
    Procedure(ProcedureSet),
    Enumeration(usize),
    /// A place in [`World::externals`].
    External(usize),
}

/// A variable of a module.
#[derive(Clone, Debug)]
pub(crate) struct Declared {
    pub place: Base,
    pub kind: Type,
    /// The class of `As New`, whose object is made when it is used.
    pub new: Option<u16>,
    pub has_events: bool,
}

/// The procedures of one name: a property has up to three.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ProcedureSet {
    /// A `Sub`, a `Function` or a `Property Get`.
    pub call: Option<u16>,
    pub change: Option<u16>,
    pub set: Option<u16>,
}

impl ProcedureSet {
    pub fn of(&self, kind: CallKind) -> Option<u16> {
        match kind {
            CallKind::Method | CallKind::Get => self.call,
            CallKind::Let => self.change,
            CallKind::Set => self.set,
        }
    }

    pub fn any(&self) -> Option<u16> {
        self.call.or(self.change).or(self.set)
    }
}

/// What is known about a procedure before its body is compiled.
#[derive(Clone, Debug)]
pub(crate) struct ProcedureInfo {
    pub name: Rc<str>,
    pub module: usize,
    pub kind: ProcedureKind,
    /// Its place in the items of the module.
    pub item: usize,
    pub parameters: Vec<runtime::Parameter>,
    pub result: Option<Type>,
    pub access: Access,
    pub has_object: bool,
}

impl ProcedureInfo {
    pub fn is_public(&self) -> bool {
        self.access != Access::Private
    }
}

/// A function that `Declare` names.
#[derive(Clone, Debug)]
pub(crate) struct External {
    pub parameters: Vec<runtime::Parameter>,
    pub declared: runtime::Declared,
}

#[derive(Debug)]
pub(crate) struct ConstantInfo {
    pub module: usize,
    pub span: Span,
    value: Option<Expression>,
    /// A member of an enumeration without a value follows this one.
    previous: Option<usize>,
    kind: Option<Type>,
    state: RefCell<State>,
}

#[derive(Clone, Debug)]
enum State {
    Waiting,
    /// Its value is looked for: a constant that needs itself has none.
    Busy,
    Done(Option<Value>),
}

#[derive(Debug)]
pub(crate) struct EnumerationInfo {
    /// The places of the constants.
    pub members: Vec<(Rc<str>, usize)>,
}

/// An event that a class raises.
#[derive(Clone, Debug)]
pub(crate) struct EventInfo {
    pub name: Rc<str>,
    pub parameters: Vec<runtime::Parameter>,
}

/// The names of a module.
#[derive(Debug, Default)]
pub(crate) struct Unit {
    pub names: FxHashMap<String, Entity>,
    /// The names that other modules can use.
    pub public: FxHashMap<String, ()>,
    pub types: FxHashMap<String, TypeEntity>,
    pub members: Vec<ClassMember>,
    pub events: Vec<EventInfo>,
    /// The class of the host's object.
    pub host: Option<(usize, usize)>,
    /// The global variable with the object of the module.
    pub predeclared: Option<u16>,
    pub default: Option<Rc<str>>,
    pub items: Option<Rc<str>>,
    /// The types of names by their first letter.
    letters: Vec<(char, char, BasicType)>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum TypeEntity {
    Record(u16, bool),
    Enumeration(bool),
}

/// What compiling procedures adds to.
#[derive(Debug, Default)]
pub(crate) struct Tables {
    pub classes: Vec<ClassInfo>,
    pub globals: Vec<Member>,
    /// The variables of the objects of each module.
    pub fields: Vec<Vec<Member>>,
    /// The places of variables with `Static`, by their procedure and name.
    pub statics: FxHashMap<(usize, String), Base>,
    pub problems: Vec<Problem>,
}

/// All that is declared in a project.
pub(crate) struct World {
    pub name: Rc<str>,
    pub sources: Vec<Rc<Source>>,
    pub libraries: Vec<Rc<Library>>,
    pub units: Vec<Unit>,
    pub procedures: Vec<ProcedureInfo>,
    pub records: Vec<RecordType>,
    pub externals: Vec<External>,
    pub constants: Vec<ConstantInfo>,
    pub enumerations: Vec<EnumerationInfo>,
    /// The public names of standard modules, with the modules that have them.
    pub public: FxHashMap<String, Vec<usize>>,
    pub tables: RefCell<Tables>,
    /// Whether an object can have a `Class_Terminate`.
    pub terminates: bool,
    /// The program is there already: a piece of code can add no class to it.
    pub is_closed: std::cell::Cell<bool>,
}

/// What a name means outside of a procedure.
#[derive(Clone, Debug)]
pub(crate) enum Named {
    Entity(usize, Entity),
    Module(usize),
    /// A member of the object that the module belongs to.
    OfHost,
    Project,
    Library(usize),
    Symbol(usize, Symbol),
    Ambiguous,
    Nothing,
}

const AFTER_PUBLIC: fn(Access, bool) -> bool = |access, usual| match access {
    Access::Unstated => usual,
    Access::Private => false,
    Access::Public | Access::Friend => true,
};

impl World {
    pub fn new(project: &Project) -> Self {
        let mut world = Self {
            name: project.name.clone(),
            // The last one is for code that belongs to no module.
            sources: project.modules.iter().cloned().chain([Rc::new(Source::standard("", ""))]).collect(),
            libraries: project.libraries.clone(),
            units: std::iter::repeat_with(Unit::default).take(project.modules.len() + 1).collect(),
            procedures: Vec::new(),
            records: Vec::new(),
            externals: Vec::new(),
            constants: Vec::new(),
            enumerations: Vec::new(),
            public: FxHashMap::default(),
            tables: RefCell::default(),
            terminates: false,
            is_closed: std::cell::Cell::new(false),
        };
        world.tables.borrow_mut().fields = vec![Vec::new(); world.sources.len()];
        world.list_classes();
        world.declare_names();
        world.declare_members();
        world.publish();
        world
    }

    pub fn problem(&self, module: usize, span: Span, message: impl Into<String>) {
        let problem = Problem { module, span, message: message.into(), is_warning: false };
        self.tables.borrow_mut().problems.push(problem);
    }

    /// The classes of the modules come first, and then those of libraries that `New` can make.
    fn list_classes(&mut self) {
        let mut tables = self.tables.borrow_mut();
        for (at, source) in self.sources.iter().enumerate() {
            if source.is_class() {
                tables.classes.push(ClassInfo::Module(at as u16));
            }
        }
        for library in &self.libraries {
            for class in library.classes.iter().filter(|class| class.create.is_some()) {
                tables.classes.push(ClassInfo::Library { library: library.name.clone(), class: class.name.clone() });
            }
        }
        drop(tables);
        for (at, source) in self.sources.iter().enumerate() {
            self.units[at].host = source.host.as_ref().and_then(|(library, class)| {
                let library = self.libraries.iter().position(|own| own.name.eq_ignore_ascii_case(library))?;
                Some((library, self.libraries[library].class_named(class)?))
            });
        }
    }

    /// The place of a class in the program. It is `None` for one that a closed program does not
    /// have.
    pub fn class(&self, class: ClassInfo) -> Option<u16> {
        let classes = &mut self.tables.borrow_mut().classes;
        if let Some(at) = classes.iter().position(|own| *own == class) {
            return Some(at as u16);
        }
        if self.is_closed.get() || classes.len() >= usize::from(u16::MAX) {
            return None;
        }
        classes.push(class);
        Some(classes.len() as u16 - 1)
    }

    pub fn class_of_module(&self, module: usize) -> Type {
        self.class(ClassInfo::Module(module as u16)).map_or(Type::Object, Type::Class)
    }

    pub fn class_of_library(&self, library: usize, class: usize) -> Type {
        let library = &self.libraries[library];
        let class = ClassInfo::Library { library: library.name.clone(), class: library.classes[class].name.clone() };
        self.class(class).map_or(Type::Object, Type::Class)
    }

    pub fn class_info(&self, at: u16) -> ClassInfo {
        self.tables.borrow().classes[usize::from(at)].clone()
    }

    /// The names of types and constants, which other declarations need.
    fn declare_names(&mut self) {
        for at in 0..self.sources.len() {
            let source = self.sources[at].clone();
            for item in &source.module.items {
                match item {
                    Item::DefaultTypes(of) => {
                        let letters =
                            of.letters.iter().map(|(first, last)| (first.to_ascii_lowercase(), last.to_ascii_lowercase(), of.of));
                        self.units[at].letters.extend(letters);
                    }
                    Item::Type(of) => {
                        let is_public = AFTER_PUBLIC(of.access, true);
                        let place = self.records.len() as u16;
                        self.records.push(RecordType { name: of.name.text.clone(), members: Vec::new() });
                        self.add_type(at, &of.name, TypeEntity::Record(place, is_public));
                    }
                    Item::Enumeration(of) => {
                        let is_public = AFTER_PUBLIC(of.access, true);
                        let place = self.enumerations.len();
                        let mut members = Vec::new();
                        let mut previous = None;
                        for (name, value) in &of.members {
                            let constant = ConstantInfo {
                                module: at,
                                span: name.span,
                                value: value.clone(),
                                previous,
                                kind: Some(Type::Long),
                                state: RefCell::new(State::Waiting),
                            };
                            self.constants.push(constant);
                            previous = Some(self.constants.len() - 1);
                            members.push((name.text.clone(), self.constants.len() - 1));
                            self.add(at, name, Entity::Constant(self.constants.len() - 1), is_public);
                        }
                        self.enumerations.push(EnumerationInfo { members });
                        self.add_type(at, &of.name, TypeEntity::Enumeration(is_public));
                        let folded = fold(&of.name.text);
                        if let std::collections::hash_map::Entry::Vacant(free) = self.units[at].names.entry(folded) {
                            free.insert(Entity::Enumeration(place));
                            if is_public {
                                self.units[at].public.insert(fold(&of.name.text), ());
                            }
                        }
                    }
                    Item::Constants(of) => {
                        let is_public = AFTER_PUBLIC(of.access, false);
                        for constant in &of.list {
                            let kind = match (&constant.of, constant.name.sign) {
                                (Some(TypeName { kind: TypeNameKind::Basic(of), .. }), _) => Some(of_basic(*of)),
                                (None, Some(sign)) => Some(of_basic(sign)),
                                _ => None,
                            };
                            self.constants.push(ConstantInfo {
                                module: at,
                                span: constant.name.span,
                                value: Some(constant.value.clone()),
                                previous: None,
                                kind,
                                state: RefCell::new(State::Waiting),
                            });
                            self.add(at, &constant.name, Entity::Constant(self.constants.len() - 1), is_public);
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    fn add_type(&mut self, module: usize, name: &Name, of: TypeEntity) {
        if self.units[module].types.insert(fold(&name.text), of).is_some() {
            self.problem(module, name.span, format!("Ambiguous name detected: {}", name.text));
        }
    }

    fn add(&mut self, module: usize, name: &Name, entity: Entity, is_public: bool) {
        let folded = fold(&name.text);
        if self.units[module].names.insert(folded.clone(), entity).is_some() {
            self.problem(module, name.span, format!("Ambiguous name detected: {}", name.text));
        }
        if is_public {
            self.units[module].public.insert(folded, ());
        }
    }

    /// The types of variables, records, procedures and events.
    fn declare_members(&mut self) {
        // A public type can be used before the module that has it.
        for at in 0..self.sources.len() {
            let source = self.sources[at].clone();
            for item in &source.module.items {
                if let Item::Type(of) = item {
                    let Some(TypeEntity::Record(place, _)) = self.units[at].types.get(&fold(&of.name.text)).copied() else {
                        continue;
                    };
                    let mut members: Vec<Member> = Vec::new();
                    for member in &of.members {
                        if members.iter().any(|own| ferroui_visualbasic_syntax::is_same_name(&own.name, &member.name.text)) {
                            self.problem(at, member.span, "Duplicate declaration in current scope");
                        }
                        members.push(self.member(at, member, &|_| None).0);
                    }
                    self.records[usize::from(place)].members = members;
                }
            }
        }
        self.check_records();
        for at in 0..self.sources.len() {
            let source = self.sources[at].clone();
            self.declare_parts(at, &source);
            for (place, item) in source.module.items.iter().enumerate() {
                match item {
                    Item::Variables(list) => {
                        for variable in &list.list {
                            self.declare_variable(at, &source, variable, AFTER_PUBLIC(list.access, false));
                        }
                    }
                    Item::Procedure(procedure) => self.declare_procedure(at, place, procedure),
                    Item::Declare(of) => {
                        let parameters = self.parameters(at, &of.parameters);
                        let result = of.is_function.then(|| self.result_type(at, of.result.as_ref(), &of.name));
                        let declared = runtime::Declared {
                            library: of.library.clone(),
                            function: of.alias.clone().unwrap_or_else(|| of.name.text.clone()),
                            count: parameters.len() as u16,
                            result,
                        };
                        self.externals.push(External { parameters, declared });
                        self.add(at, &of.name, Entity::External(self.externals.len() - 1), AFTER_PUBLIC(of.access, true));
                    }
                    Item::Event(of) => {
                        let parameters = self.parameters(at, &of.parameters);
                        self.units[at].events.push(EventInfo { name: of.name.text.clone(), parameters });
                    }
                    _ => {}
                }
            }
            if source.is_predeclared {
                let mut tables = self.tables.borrow_mut();
                self.units[at].predeclared = Some(tables.globals.len() as u16);
                tables.globals.push(Member { name: source.name.clone(), kind: Type::Object, bounds: None });
            }
        }
    }

    /// Records that have themselves as a member would never end.
    fn check_records(&mut self) {
        fn reaches(records: &[RecordType], from: u16, wanted: u16, levels: usize) -> bool {
            levels > records.len()
                || records[usize::from(from)].members.iter().any(|member| {
                    let kind = match &member.kind {
                        // An array without bounds has no elements at first.
                        Type::Array(element) if member.bounds.is_some() => element,
                        other => other,
                    };
                    matches!(kind, Type::Record(inner) if *inner == wanted || reaches(records, *inner, wanted, levels + 1))
                })
        }
        for at in 0..self.records.len() {
            if reaches(&self.records, at as u16, at as u16, 0) {
                let name = self.records[at].name.clone();
                self.records[at].members.retain(|member| !matches!(member.kind, Type::Record(_) | Type::Array(_)));
                self.problem(0, Span::default(), format!("Circular dependencies between modules: {name}"));
            }
        }
    }

    /// The controls of a form are variables of its module that get events.
    fn declare_parts(&mut self, at: usize, source: &Source) {
        for part in &source.parts {
            let library = self.libraries.iter().position(|own| own.name.eq_ignore_ascii_case(&part.library));
            let class = library.and_then(|library| Some((library, self.libraries[library].class_named(&part.class)?)));
            let kind = class.map_or(Type::Object, |(library, class)| self.class_of_library(library, class));
            let place = self.add_field(at, Member { name: part.name.clone(), kind: kind.clone(), bounds: None });
            let name = Name { text: part.name.clone(), span: Span::default(), sign: None };
            self.add(at, &name, Entity::Variable(Declared { place, kind, new: None, has_events: true }), true);
            if let Base::Field(field) = place {
                // Others can use it as `Form1.Text1`, and nothing can replace it.
                let name: Rc<str> = fold(&part.name).into();
                let member = ClassMember { name, kind: CallKind::Get, target: Target::Field(field), is_public: true };
                self.units[at].members.push(member);
            }
        }
    }

    /// Adds a variable of a module: one of the program, or one of each object.
    pub fn add_field(&self, module: usize, member: Member) -> Base {
        let mut tables = self.tables.borrow_mut();
        let list = if self.sources[module].is_class() { &mut tables.fields[module] } else { &mut tables.globals };
        list.push(member);
        let at = (list.len() - 1).min(usize::from(u16::MAX - 1)) as u16;
        if self.sources[module].is_class() {
            Base::Field(at)
        } else {
            Base::Global(at)
        }
    }

    fn declare_variable(&mut self, at: usize, source: &Source, variable: &Variable, is_public: bool) {
        let (member, new) = self.member(at, variable, &|_| None);
        let kind = member.kind.clone();
        let place = self.add_field(at, member);
        if variable.has_events && !(source.is_class() && is_object(&kind)) {
            self.problem(at, variable.span, "Only valid in object module");
        }
        let has_events = variable.has_events;
        self.add(at, &variable.name, Entity::Variable(Declared { place, kind: kind.clone(), new, has_events }), is_public);
        if let (true, true, Base::Field(field)) = (source.is_class(), is_public, place) {
            let name: Rc<str> = fold(&variable.name.text).into();
            let target = Target::Field(field);
            let mut add = |kind| self.units[at].members.push(ClassMember { name: name.clone(), kind, target, is_public: true });
            add(CallKind::Get);
            if !is_object(&kind) {
                add(CallKind::Let);
            }
            if is_object(&kind) || kind == Type::Variant {
                add(CallKind::Set);
            }
        }
    }

    fn declare_procedure(&mut self, at: usize, item: usize, procedure: &ferroui_visualbasic_syntax::Procedure) {
        let source = self.sources[at].clone();
        let folded = fold(&procedure.name.text);
        let parameters = self.parameters(at, &procedure.parameters);
        let result = procedure.kind.has_result().then(|| self.result_type(at, procedure.result.as_ref(), &procedure.name));
        let place = self.procedures.len() as u16;
        let is_change = matches!(procedure.kind, ProcedureKind::PropertyLet | ProcedureKind::PropertySet);
        if is_change && parameters.is_empty() {
            self.problem(at, procedure.header, "Argument required for Property Let or Property Set");
        }
        self.procedures.push(ProcedureInfo {
            name: procedure.name.text.clone(),
            module: at,
            kind: procedure.kind,
            item,
            parameters,
            result,
            access: procedure.access,
            has_object: source.is_class(),
        });
        let is_public = self.procedures[usize::from(place)].is_public();
        let mut set = match self.units[at].names.get(&folded) {
            Some(Entity::Procedure(set)) => *set,
            Some(_) => {
                self.problem(at, procedure.name.span, format!("Ambiguous name detected: {}", procedure.name.text));
                return;
            }
            None => ProcedureSet::default(),
        };
        let slot = match procedure.kind {
            ProcedureKind::PropertyLet => &mut set.change,
            ProcedureKind::PropertySet => &mut set.set,
            _ => &mut set.call,
        };
        let is_double = slot.replace(place).is_some();
        // `Sub` and `Property Let` cannot share a name either.
        let is_mixed = set.change.or(set.set).is_some()
            && set.call.is_some_and(|call| self.procedures[usize::from(call)].kind != ProcedureKind::PropertyGet);
        if is_double || is_mixed {
            self.problem(at, procedure.name.span, format!("Ambiguous name detected: {}", procedure.name.text));
            return;
        }
        self.units[at].names.insert(folded.clone(), Entity::Procedure(set));
        if is_public {
            self.units[at].public.insert(folded.clone(), ());
        }
        if source.is_class() && is_public {
            let kind = match procedure.kind {
                ProcedureKind::Sub | ProcedureKind::Function => CallKind::Method,
                ProcedureKind::PropertyGet => CallKind::Get,
                ProcedureKind::PropertyLet => CallKind::Let,
                ProcedureKind::PropertySet => CallKind::Set,
            };
            self.units[at].members.push(ClassMember {
                name: folded.clone().into(),
                kind,
                target: Target::Procedure(place),
                is_public: procedure.access != Access::Friend,
            });
        }
        if source.is_class() && ["class_terminate", "userform_terminate", "form_terminate"].contains(&folded.as_str()) {
            self.terminates = true;
        }
        // What the editor does not show: the member that stands for the object, and the one that
        // `For Each` uses.
        for attribute in &procedure.attributes {
            if attribute.name.eq_ignore_ascii_case("VB_UserMemId") {
                match attribute.values.first() {
                    Some(Literal::Integer(0)) => self.units[at].default = Some(folded.as_str().into()),
                    Some(Literal::Integer(-4)) => self.units[at].items = Some(folded.as_str().into()),
                    _ => {}
                }
            }
        }
    }

    /// The names that other modules see without naming the module.
    fn publish(&mut self) {
        for (at, unit) in self.units.iter().enumerate() {
            if self.sources[at].is_class() {
                // Only the constants and types of a class are seen outside of it.
                for name in unit.public.keys() {
                    if matches!(unit.names.get(name), Some(Entity::Constant(_) | Entity::Enumeration(_))) {
                        self.public.entry(name.clone()).or_default().push(at);
                    }
                }
                continue;
            }
            for name in unit.public.keys() {
                self.public.entry(name.clone()).or_default().push(at);
            }
        }
        // Variables and procedures of the attributes of a module.
        for at in 0..self.sources.len() {
            let source = self.sources[at].clone();
            for attribute in &source.module.attributes {
                let (Some(of), true) = (&attribute.of, attribute.name.eq_ignore_ascii_case("VB_UserMemId")) else { continue };
                match attribute.values.first() {
                    Some(Literal::Integer(0)) => self.units[at].default = Some(fold(of).into()),
                    Some(Literal::Integer(-4)) => self.units[at].items = Some(fold(of).into()),
                    _ => {}
                }
            }
        }
    }

    /// The type of a name that has none, by its sign or its first letter.
    pub fn usual_type(&self, module: usize, name: &Name) -> Type {
        if let Some(sign) = name.sign {
            return of_basic(sign);
        }
        let first = name.text.chars().next().unwrap_or('a').to_ascii_lowercase();
        let of = self.units[module].letters.iter().find(|(from, to, _)| (*from..=*to).contains(&first));
        of.map_or(Type::Variant, |(_, _, of)| of_basic(*of))
    }

    /// A variable with its bounds, and the class of `As New`.
    pub fn member(&self, module: usize, variable: &Variable, locals: &Locals<'_>) -> (Member, Option<u16>) {
        let kind = match &variable.of {
            Some(of) => self.type_named(module, of, locals),
            None => self.usual_type(module, &variable.name),
        };
        let new = match (&variable.of, &kind) {
            (Some(of), Type::Class(class)) if of.is_new => Some(*class),
            _ => None,
        };
        let name = variable.name.text.clone();
        let Some(list) = &variable.bounds else { return (Member { name, kind, bounds: None }, new) };
        let base = i32::from(self.sources[module].module.options.base);
        let mut bounds = Vec::new();
        for bound in list {
            let number = |expression: &Expression| {
                let value = self.fold(module, expression, locals).and_then(|value| value.to_i32().ok());
                if value.is_none() {
                    self.problem(module, expression.span, "Constant expression required");
                }
                value
            };
            let lowest = bound.lowest.as_ref().map_or(Some(base), number);
            let highest = number(&bound.highest);
            if let (Some(lowest), Some(highest)) = (lowest, highest) {
                if highest < lowest {
                    self.problem(module, variable.span, "Range has no values");
                }
                bounds.push((lowest, highest.max(lowest)));
            }
        }
        let count = bounds.iter().map(|(lowest, highest)| i64::from(*highest) - i64::from(*lowest) + 1);
        if count.fold(1_i64, i64::saturating_mul) > 1 << 27 {
            self.problem(module, variable.span, "Fixed or static data can't be larger than 64K");
            bounds.clear();
        }
        let bounds = (!bounds.is_empty()).then_some(bounds);
        (Member { name, kind: Type::Array(Box::new(kind)), bounds }, new)
    }

    fn result_type(&self, module: usize, of: Option<&TypeName>, name: &Name) -> Type {
        match of {
            Some(of) => {
                let kind = self.type_named(module, of, &|_| None);
                if of.is_array {
                    Type::Array(Box::new(kind))
                } else {
                    kind
                }
            }
            None => self.usual_type(module, name),
        }
    }

    fn parameters(&self, module: usize, list: &[ferroui_visualbasic_syntax::Parameter]) -> Vec<runtime::Parameter> {
        let of = |parameter: &ferroui_visualbasic_syntax::Parameter| {
            let kind = match &parameter.of {
                Some(of) => self.type_named(module, of, &|_| None),
                None => self.usual_type(module, &parameter.name),
            };
            let usual = parameter.is_optional.then(|| match &parameter.usual {
                Some(value) => {
                    let found = self.fold(module, value, &|_| None).and_then(|value| value.to_kind(&kind, 1900).ok());
                    if found.is_none() {
                        self.problem(module, value.span, "Constant expression required");
                    }
                    found.unwrap_or_default()
                }
                None if kind == Type::Variant => Value::Missing,
                None => kind.first_value(&self.records),
            });
            let kind = if parameter.is_array || parameter.is_list { Type::Array(Box::new(kind)) } else { kind };
            runtime::Parameter {
                name: parameter.name.text.clone(),
                kind,
                is_by_ref: !parameter.is_by_value && !parameter.is_list,
                usual,
                is_list: parameter.is_list,
            }
        };
        list.iter().map(of).collect()
    }

    /// The type that a name stands for.
    pub fn type_named(&self, module: usize, of: &TypeName, locals: &Locals<'_>) -> Type {
        let names = match &of.kind {
            TypeNameKind::Basic(of) => return of_basic(*of),
            TypeNameKind::FixedString(length) => {
                let length = self.fold(module, length, locals).and_then(|length| length.to_i32().ok());
                return match length {
                    Some(length @ 1..=65_535) => Type::Fixed(length as u32),
                    _ => {
                        self.problem(module, of.span, "Constant expression required");
                        Type::String
                    }
                };
            }
            TypeNameKind::Named(names) => names,
        };
        let found = self.find_type(module, names);
        if found.is_none() {
            self.problem(module, of.span, "User-defined type not defined");
        }
        found.unwrap_or(Type::Object)
    }

    pub fn find_type(&self, module: usize, names: &[Name]) -> Option<Type> {
        let (name, qualifiers) = names.split_last()?;
        let folded = fold(&name.text);
        let of_entity = |entity: TypeEntity| match entity {
            TypeEntity::Record(at, _) => Type::Record(at),
            TypeEntity::Enumeration(..) => Type::Long,
        };
        let is_public = |entity: &TypeEntity| matches!(entity, TypeEntity::Record(_, true) | TypeEntity::Enumeration(true));
        let in_project = || {
            if let Some(own) = self.units[module].types.get(&folded) {
                return Some(of_entity(*own));
            }
            if let Some(class) = self.sources.iter().position(|own| own.is_class() && fold(&own.name) == folded) {
                return Some(self.class_of_module(class));
            }
            self.units.iter().find_map(|unit| unit.types.get(&folded).filter(|of| is_public(of))).map(|of| of_entity(*of))
        };
        let in_library = |at: usize| {
            self.libraries[at].named(&folded).iter().find_map(|symbol| match symbol {
                Symbol::Class(class) if !self.libraries[at].classes[*class].is_module => Some(self.class_of_library(at, *class)),
                Symbol::Enumeration(_) => Some(Type::Long),
                _ => None,
            })
        };
        if let Some(qualifier) = qualifiers.last() {
            let qualifier = fold(&qualifier.text);
            if let Some(own) = self.sources.iter().position(|own| fold(&own.name) == qualifier) {
                return self.units[own].types.get(&folded).filter(|of| own == module || is_public(of)).map(|of| of_entity(*of));
            }
            if fold(&self.name) == qualifier {
                return in_project();
            }
            let library = self.libraries.iter().position(|own| fold(&own.name) == qualifier)?;
            return in_library(library);
        }
        in_project().or_else(|| (0..self.libraries.len()).find_map(in_library)).or_else(|| {
            // Every object has this interface.
            ["iunknown", "idispatch"].contains(&folded.as_str()).then_some(Type::Object)
        })
    }

    /// The type of a member of a library.
    pub fn type_of_info(&self, library: usize, of: &TypeInfo) -> Type {
        let name = match of {
            TypeInfo::Basic(of) => return of.clone(),
            TypeInfo::Named(name) => name,
        };
        let (from, name) = match name.split_once('.') {
            Some((other, name)) => (self.libraries.iter().position(|own| own.name.eq_ignore_ascii_case(other)), name),
            None => (Some(library), &**name),
        };
        let found = from.and_then(|at| Some((at, self.libraries[at].class_named(name)?)));
        let found = found.or_else(|| (0..self.libraries.len()).find_map(|at| Some((at, self.libraries[at].class_named(name)?))));
        found.map_or(Type::Long, |(library, class)| self.class_of_library(library, class))
    }

    /// What a folded name means in a module, outside of its procedures.
    pub fn name(&self, module: usize, folded: &str) -> Named {
        if let Some(own) = self.units[module].names.get(folded) {
            return Named::Entity(module, own.clone());
        }
        if let Some((library, class)) = self.units[module].host {
            if !self.libraries[library].classes[class].named(folded).is_empty() {
                return Named::OfHost;
            }
        }
        if let Some(modules) = self.public.get(folded) {
            return match modules.as_slice() {
                [one] => Named::Entity(*one, self.units[*one].names[folded].clone()),
                _ => Named::Ambiguous,
            };
        }
        if let Some(at) = self.sources.iter().position(|own| fold(&own.name) == folded) {
            return Named::Module(at);
        }
        if fold(&self.name) == folded {
            return Named::Project;
        }
        for at in 0..self.libraries.len() {
            if let Some(symbol) = self.symbol(at, folded) {
                return Named::Symbol(at, symbol);
            }
        }
        match self.libraries.iter().position(|own| fold(&own.name) == folded) {
            Some(at) => Named::Library(at),
            None => Named::Nothing,
        }
    }

    /// What a name of a library means in an expression: functions and constants come before
    /// classes.
    pub fn symbol(&self, library: usize, folded: &str) -> Option<Symbol> {
        let symbols = self.libraries[library].named(folded);
        let is_value = |symbol: &&Symbol| !matches!(symbol, Symbol::Class(_) | Symbol::Enumeration(_));
        symbols.iter().find(is_value).or_else(|| symbols.first()).copied()
    }

    pub fn symbol_value(&self, library: usize, symbol: Symbol) -> Option<Value> {
        let library = &self.libraries[library];
        match symbol {
            Symbol::Constant(at) => Some(library.constants[at].1.clone()),
            Symbol::EnumerationMember(at, member) => Some(Value::Long(library.enumerations[at].members[member].1)),
            _ => None,
        }
    }

    /// The value of a constant of a module.
    pub fn constant(&self, at: usize) -> Option<Value> {
        let constant = &self.constants[at];
        match &*constant.state.borrow() {
            State::Done(value) => return value.clone(),
            State::Busy => return None,
            State::Waiting => {}
        }
        constant.state.replace(State::Busy);
        let value = match (&constant.value, constant.previous) {
            (Some(value), _) => self.fold(constant.module, value, &|_| None),
            (None, Some(previous)) => {
                self.constant(previous).and_then(|value| value.to_i32().ok()?.checked_add(1)).map(Value::Long)
            }
            (None, None) => Some(Value::Long(0)),
        };
        let value = value.and_then(|value| match &constant.kind {
            Some(kind) => value.to_kind(kind, 1900).ok(),
            None => Some(value),
        });
        constant.state.replace(State::Done(value.clone()));
        if value.is_none() {
            let span = constant.value.as_ref().map_or(constant.span, |value| value.span);
            self.problem(constant.module, span, "Constant expression required");
        }
        value
    }

    /// The value of an expression that is always the same. `locals` tells of the names of a
    /// procedure: `Some(None)` is one that is no constant.
    pub fn fold(&self, module: usize, expression: &Expression, locals: &Locals<'_>) -> Option<Value> {
        match &expression.kind {
            ExpressionKind::Literal(own) => Some(literal(own)),
            ExpressionKind::Group(inner) => self.fold(module, inner, locals),
            ExpressionKind::Name(name) => {
                let folded = fold(&name.text);
                if let Some(local) = locals(&folded) {
                    return local;
                }
                self.named_value(self.name(module, &folded))
            }
            ExpressionKind::Member(Some(of), name) => {
                let of = self.qualifier(module, of, locals)?;
                self.named_value(self.name_in(module, &of, &fold(&name.text))?)
            }
            ExpressionKind::Unary(operator, inner) => {
                let value = self.fold(module, inner, locals)?;
                if !crate::types::is_plain(&value.kind()) {
                    return None;
                }
                let result = match operator {
                    UnaryOperator::Negate => value.negate(),
                    UnaryOperator::Not => value.not(),
                    UnaryOperator::Plus => Ok(value.clone()),
                };
                result.ok()?.to_kind(&result_of_unary(*operator, &value.kind()), 1900).ok()
            }
            ExpressionKind::Binary(operator, one, two) => {
                // The end is looked at first, as a long chain is seldom all constants.
                let two = self.fold(module, two, locals)?;
                let one = self.fold(module, one, locals)?;
                if !crate::types::is_plain(&one.kind()) || !crate::types::is_plain(&two.kind()) {
                    return None;
                }
                let compares_text = self.sources[module].module.options.compares_text;
                let kind = result_of(*operator, &one.kind(), &two.kind());
                let (one, two) = comparable(*operator, one, two)?;
                operate(*operator, &one, &two, compares_text).ok()?.to_kind(&kind, 1900).ok()
            }
            _ => None,
        }
    }

    fn named_value(&self, named: Named) -> Option<Value> {
        match named {
            Named::Entity(_, Entity::Constant(at)) => self.constant(at),
            Named::Symbol(library, symbol) => self.symbol_value(library, symbol),
            _ => None,
        }
    }

    /// Something that has no value, and only leads to other names.
    pub fn qualifier(&self, module: usize, expression: &Expression, locals: &Locals<'_>) -> Option<Named> {
        let named = match &expression.kind {
            ExpressionKind::Name(name) => {
                let folded = fold(&name.text);
                if locals(&folded).is_some() {
                    return None;
                }
                self.name(module, &folded)
            }
            ExpressionKind::Member(Some(of), name) => {
                let of = self.qualifier(module, of, locals)?;
                self.name_in(module, &of, &fold(&name.text))?
            }
            _ => return None,
        };
        let leads = matches!(
            named,
            Named::Module(_)
                | Named::Project
                | Named::Library(_)
                | Named::Entity(_, Entity::Enumeration(_))
                | Named::Symbol(_, Symbol::Class(_) | Symbol::Enumeration(_))
        );
        leads.then_some(named)
    }

    /// A name behind a module, a library or an enumeration.
    pub fn name_in(&self, module: usize, of: &Named, folded: &str) -> Option<Named> {
        Some(match of {
            Named::Module(at) => {
                let unit = &self.units[*at];
                if *at != module && !unit.public.contains_key(folded) {
                    return None;
                }
                let entity = unit.names.get(folded)?;
                // The variables and procedures of a class need its object.
                if self.sources[*at].is_class() && !matches!(entity, Entity::Constant(_) | Entity::Enumeration(_)) {
                    return None;
                }
                Named::Entity(*at, entity.clone())
            }
            Named::Project => match self.sources.iter().position(|own| fold(&own.name) == folded) {
                Some(at) => Named::Module(at),
                None => {
                    let modules = self.public.get(folded)?;
                    Named::Entity(modules[0], self.units[modules[0]].names[folded].clone())
                }
            },
            Named::Library(at) => Named::Symbol(*at, self.symbol(*at, folded)?),
            Named::Entity(at, Entity::Enumeration(own)) => {
                let members = &self.enumerations[*own].members;
                let (_, constant) = members.iter().find(|(name, _)| fold(name) == folded)?;
                Named::Entity(*at, Entity::Constant(*constant))
            }
            Named::Symbol(at, Symbol::Enumeration(own)) => {
                let members = &self.libraries[*at].enumerations[*own].members;
                let member = members.iter().position(|(name, _)| fold(name) == folded)?;
                Named::Symbol(*at, Symbol::EnumerationMember(*own, member))
            }
            Named::Symbol(at, Symbol::Class(class)) => {
                let of = &self.libraries[*at].classes[*class];
                let member = of.named(folded).first().filter(|_| of.is_global)?;
                Named::Symbol(*at, Symbol::Global(*class, *member))
            }
            _ => return None,
        })
    }

    /// The procedures for the events of a variable, and the classes that a module implements.
    fn handlers_of(&self, at: usize, prefix: &str, events: &dyn Fn(&str) -> Option<usize>) -> Vec<(Rc<str>, u16)> {
        let prefix = fold(prefix) + "_";
        let mut handlers = Vec::new();
        for (place, procedure) in self.procedures.iter().enumerate().filter(|(_, procedure)| procedure.module == at) {
            let folded = fold(&procedure.name);
            let Some(event) = folded.strip_prefix(&prefix) else { continue };
            let Some(count) = events(event) else { continue };
            if procedure.parameters.len() > count {
                let item = &self.sources[at].module.items[procedure.item];
                if let Item::Procedure(own) = item {
                    let message = "Procedure declaration does not match description of event or procedure having the same name";
                    self.problem(at, own.header, message);
                }
                continue;
            }
            handlers.push((event.into(), place as u16));
        }
        handlers
    }

    /// How many arguments an event of a class has.
    fn event_count(&self, class: &Type, event: &str) -> Option<usize> {
        let Type::Class(class) = class else { return Some(usize::MAX) };
        match self.class_info(*class) {
            ClassInfo::Module(at) => {
                let events = &self.units[usize::from(at)].events;
                events.iter().find(|own| fold(&own.name) == event).map(|event| event.parameters.len())
            }
            ClassInfo::Library { library, class } => {
                let library = self.libraries.iter().find(|own| own.name == library)?;
                let class = &library.classes[library.class_named(&class)?];
                class.event(event).map(|event| event.parameters.len())
            }
        }
    }

    fn interfaces_of(&self, at: usize) -> Vec<(u16, Vec<Option<Target>>)> {
        let mut interfaces = Vec::new();
        for item in &self.sources[at].module.items {
            let Item::Implements(of) = item else { continue };
            let Type::Class(class) = self.type_named(at, of, &|_| None) else { continue };
            let ClassInfo::Module(interface) = self.class_info(class) else {
                self.problem(at, of.span, "Bad interface for Implements: interface is not a class of the project");
                continue;
            };
            let name = self.sources[usize::from(interface)].name.clone();
            let mut targets = Vec::new();
            for member in &self.units[usize::from(interface)].members {
                let wanted = format!("{}_{}", fold(&name), member.name);
                let found = match self.units[at].names.get(&wanted) {
                    Some(Entity::Procedure(set)) => {
                        set.of(member.kind).or(if member.kind == CallKind::Set { set.change } else { None })
                    }
                    _ => None,
                };
                if found.is_none() {
                    let message = format!("Object module needs to implement '{}' for interface '{name}'", member.name);
                    self.problem(at, of.span, message);
                }
                targets.push(found.map(Target::Procedure));
            }
            interfaces.push((interface, targets));
        }
        interfaces
    }

    /// The description of the modules for the machine.
    pub fn modules(&self) -> Vec<runtime::Module> {
        let describe = |(at, source): (usize, &Rc<Source>)| {
            let unit = &self.units[at];
            let procedure = |name: &str| match unit.names.get(name) {
                Some(Entity::Procedure(set)) => set.call,
                _ => None,
            };
            let mut handlers = Vec::new();
            let mut parts = Vec::new();
            if source.is_class() {
                let mut variables: Vec<(&String, &Declared)> = unit
                    .names
                    .iter()
                    .filter_map(|(name, entity)| match entity {
                        Entity::Variable(own) if own.has_events => Some((name, own)),
                        _ => None,
                    })
                    .collect();
                variables.sort_by_key(|(_, own)| match own.place {
                    Base::Field(field) => field,
                    _ => 0,
                });
                for (name, own) in variables {
                    let Base::Field(field) = own.place else { continue };
                    if source.parts.iter().any(|part| fold(&part.name) == *name) {
                        parts.push(field);
                    }
                    let events = self.handlers_of(at, name, &|event| self.event_count(&own.kind, event));
                    if !events.is_empty() {
                        handlers.push(Handlers { field, events });
                    }
                }
            }
            let mut first_names = vec!["class"];
            let own_class = source.host.as_ref().map(|(_, class)| fold(class));
            first_names.extend(own_class.as_deref());
            if let (Some((library, class)), Some(name)) = (unit.host, &own_class) {
                let of = &self.libraries[library].classes[class];
                // `Initialize` and `Terminate` are called by the machine.
                let count = |event: &str| match event {
                    "initialize" | "terminate" => None,
                    event => of.event(event).map(|event| event.parameters.len()),
                };
                let events = self.handlers_of(at, name, &count);
                if !events.is_empty() {
                    handlers.push(Handlers { field: u16::MAX, events });
                }
            }
            let named = |event: &str| first_names.iter().find_map(|first| procedure(&format!("{first}_{event}")));
            let tables = self.tables.borrow();
            let mut globals: Vec<runtime::Local> = Vec::new();
            for (name, entity) in &unit.names {
                if let Entity::Variable(own) = entity {
                    if let Base::Global(place) = own.place {
                        let shown =
                            tables.globals.get(usize::from(place)).map_or_else(|| name.as_str().into(), |own| own.name.clone());
                        globals.push(runtime::Local { name: shown, kind: own.kind.clone(), place: own.place });
                    }
                }
            }
            globals.sort_by_key(|own| match own.place {
                Base::Global(place) => place,
                _ => 0,
            });
            let fields = tables.fields[at].clone();
            drop(tables);
            let of_module = |(place, procedure): (usize, &ProcedureInfo)| (procedure.module == at).then_some(place as u16);
            runtime::Module {
                name: source.name.clone(),
                kind: source.kind,
                fields,
                members: unit.members.clone(),
                interfaces: self.interfaces_of(at),
                handlers,
                parts,
                default: unit.default.clone(),
                items: unit.items.clone(),
                initialize: source.is_class().then(|| named("initialize")).flatten(),
                terminate: source.is_class().then(|| named("terminate")).flatten(),
                predeclared: unit.predeclared,
                procedures: self.procedures.iter().enumerate().filter_map(of_module).collect(),
                globals,
            }
        };
        self.sources.iter().enumerate().map(describe).collect()
    }

    /// The procedure that an executable begins with: the one that the project names, or `Main`.
    pub fn start(&self, program: &Program, name: Option<&str>) -> Option<u16> {
        let name = name.map_or("main", |name| name.trim().trim_start_matches("Sub ").trim());
        program.procedure_named(name)
    }

    pub fn module_kind(&self, at: usize) -> ModuleKind {
        self.sources[at].kind
    }

    pub fn tree(&self, at: usize) -> &Module {
        &self.sources[at].module
    }
}

/// What is known of the names of a procedure: `Some(Some(value))` for a constant, and `Some(None)`
/// for a variable.
pub(crate) type Locals<'a> = dyn Fn(&str) -> Option<Option<Value>> + 'a;

/// Two values as a comparison of their types sees them: a text and a number are compared as
/// numbers.
fn comparable(operator: ferroui_visualbasic_syntax::BinaryOperator, one: Value, two: Value) -> Option<(Value, Value)> {
    if !operator.is_comparison() {
        return Some((one, two));
    }
    let number = |value: Value| value.to_f64().ok().map(Value::Double);
    Some(match (&one, &two) {
        (Value::String(_), Value::String(_)) => (one, two),
        (Value::String(_), _) => (number(one)?, two),
        (_, Value::String(_)) => (one, number(two)?),
        _ => (one, two),
    })
}
