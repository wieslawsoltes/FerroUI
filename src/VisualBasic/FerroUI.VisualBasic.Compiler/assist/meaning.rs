//! What names and expressions are.

use crate::walk;
use crate::world::{Entity, Named, World};
use ferroui_visualbasic_runtime::{CallKind, Symbol, Type, TypeInfo};
use ferroui_visualbasic_syntax::{
    fold, is_same_name, parse_expression, Access, BasicType, BinaryOperator, Constant, Declare, Enumeration, Event, Expression,
    ExpressionKind, Item, Keyword, Literal, Module, Name, Parameter, Procedure, ProcedureKind, Span, Statement, StatementKind,
    TokenKind, TypeDeclaration, TypeName, TypeNameKind, Variable,
};
use rustc_hash::FxHashMap;

use super::SuggestionKind;

/// A type with what the machine does not need to know of it.
#[derive(Clone, Debug, Default)]
pub(super) enum Kind<'a> {
    #[default]
    Variant,
    Basic(Type),
    /// An object of a module.
    Module(usize),
    /// An object of a class of a library.
    Class(usize, usize),
    Record(usize, &'a TypeDeclaration),
    Enumeration(&'a Enumeration),
    /// An enumeration of a library.
    Numbers(usize, usize),
    Array(Box<Kind<'a>>),
}

/// Something in the source that gives a name a meaning.
#[derive(Clone, Copy, Debug)]
pub(super) enum Declaration<'a> {
    /// A variable, and whether others can use it.
    Variable(&'a Variable, bool),
    Parameter(&'a Parameter),
    Constant(&'a Constant, bool),
    Type(&'a TypeDeclaration),
    Enumeration(&'a Enumeration),
    /// A member of an enumeration.
    Number(&'a Enumeration, usize),
    Declare(&'a Declare),
    Event(&'a Event),
    Procedure(&'a Procedure),
    /// A variable that no statement declares, and its place.
    Implicit(&'a Name),
}

/// What a name or an expression stands for.
#[derive(Clone, Debug)]
pub(super) enum Thing<'a> {
    Local(Declaration<'a>),
    Declared(usize, Declaration<'a>),
    Module(usize),
    Project,
    Library(usize),
    Symbol(usize, Symbol),
    /// A member of an object of a library.
    Member(usize, usize, usize),
    /// A value without a name.
    Value(Kind<'a>),
}

impl<'a> Declaration<'a> {
    /// What an item of a module declares; the members of an enumeration come behind it.
    pub fn all_of(item: &'a Item) -> Box<dyn Iterator<Item = Self> + 'a> {
        match item {
            Item::Variables(own) => {
                let is_public = own.access == Access::Public;
                Box::new(own.list.iter().map(move |variable| Self::Variable(variable, is_public)))
            }
            Item::Constants(own) => {
                let is_public = own.access == Access::Public;
                Box::new(own.list.iter().map(move |constant| Self::Constant(constant, is_public)))
            }
            Item::Type(own) => Box::new(std::iter::once(Self::Type(own))),
            Item::Enumeration(own) => {
                Box::new(std::iter::once(Self::Enumeration(own)).chain((0..own.members.len()).map(|at| Self::Number(own, at))))
            }
            Item::Declare(own) => Box::new(std::iter::once(Self::Declare(own))),
            Item::Event(own) => Box::new(std::iter::once(Self::Event(own))),
            Item::Procedure(own) => Box::new(std::iter::once(Self::Procedure(own))),
            Item::Implements(_) | Item::DefaultTypes(_) => Box::new(std::iter::empty()),
        }
    }

    pub fn name(&self) -> &'a Name {
        match self {
            Self::Variable(own, _) => &own.name,
            Self::Parameter(own) => &own.name,
            Self::Constant(own, _) => &own.name,
            Self::Type(own) => &own.name,
            Self::Enumeration(own) => &own.name,
            Self::Number(own, at) => &own.members[*at].0,
            Self::Declare(own) => &own.name,
            Self::Event(own) => &own.name,
            Self::Procedure(own) => &own.name,
            Self::Implicit(name) => name,
        }
    }

    pub fn is_public(&self) -> bool {
        match self {
            Self::Variable(_, is_public) | Self::Constant(_, is_public) => *is_public,
            Self::Type(own) => own.access != Access::Private,
            Self::Enumeration(own) | Self::Number(own, _) => own.access != Access::Private,
            Self::Declare(own) => own.access != Access::Private,
            Self::Event(own) => own.access != Access::Private,
            Self::Procedure(own) => own.access != Access::Private,
            Self::Parameter(_) | Self::Implicit(_) => false,
        }
    }

    pub fn kind(&self, is_class: bool) -> SuggestionKind {
        match self {
            Self::Variable(_, true) if is_class => SuggestionKind::Property,
            Self::Variable(..) | Self::Parameter(_) | Self::Implicit(_) => SuggestionKind::Variable,
            Self::Constant(..) | Self::Number(..) => SuggestionKind::Constant,
            Self::Type(_) => SuggestionKind::Type,
            Self::Enumeration(_) => SuggestionKind::Enumeration,
            Self::Event(_) => SuggestionKind::Event,
            Self::Procedure(own) if !matches!(own.kind, ProcedureKind::Sub | ProcedureKind::Function) => SuggestionKind::Property,
            Self::Declare(_) | Self::Procedure(_) => SuggestionKind::Method,
        }
    }
}

/// A module as it is seen from one of its places.
pub(super) struct View<'a> {
    pub world: &'a World,
    pub module: usize,
    pub tree: &'a Module,
    /// The procedure with the place.
    pub procedure: Option<&'a Procedure>,
    pub locals: FxHashMap<String, Declaration<'a>>,
    /// The objects of the `With` blocks around the place.
    withs: Vec<Expression>,
}

impl<'a> View<'a> {
    pub fn new(world: &'a World, module: usize, text: &str, tree: &'a Module, place: u32) -> Self {
        let procedure = tree.procedure_at(place);
        let mut view = Self { world, module, tree, procedure, locals: FxHashMap::default(), withs: Vec::new() };
        let Some(procedure) = procedure else { return view };
        let own = text.get(procedure.span.start as usize..place as usize).unwrap_or_default();
        view.withs = withs_of(own);
        for parameter in &procedure.parameters {
            view.locals.insert(fold(&parameter.name.text), Declaration::Parameter(parameter));
        }
        walk::statements(&procedure.body, &mut |statement: &'a Statement| match &statement.kind {
            StatementKind::Variables(own) => {
                for variable in &own.list {
                    view.locals.entry(fold(&variable.name.text)).or_insert(Declaration::Variable(variable, false));
                }
            }
            StatementKind::Constants(own) => {
                for constant in &own.list {
                    view.locals.entry(fold(&constant.name.text)).or_insert(Declaration::Constant(constant, false));
                }
            }
            _ => {}
        });
        if !tree.options.is_explicit {
            // A name that gets a value is a variable as well.
            walk::statements(&procedure.body, &mut |statement: &'a Statement| {
                let name = match &statement.kind {
                    StatementKind::Let { target, .. } | StatementKind::Set { target, .. } => match &target.kind {
                        ExpressionKind::Name(name) => name,
                        _ => return,
                    },
                    _ => return,
                };
                let folded = fold(&name.text);
                if !view.locals.contains_key(&folded) && matches!(world.name(module, &folded), Named::Nothing) {
                    view.locals.insert(folded, Declaration::Implicit(name));
                }
            });
        }
        view
    }

    /// The declaration whose name is at a place.
    pub fn declared_at(&self, place: u32) -> Option<Thing<'a>> {
        let is_here = |declaration: &Declaration<'a>| {
            let span = declaration.name().span;
            !matches!(declaration, Declaration::Implicit(_)) && span.start <= place && place <= span.end
        };
        if let Some(own) = self.locals.values().find(|own| is_here(own)) {
            return Some(Thing::Local(*own));
        }
        self.tree.items.iter().flat_map(Declaration::all_of).find(is_here).map(|own| Thing::Declared(self.module, own))
    }

    /// The declaration of a name in a module. The `Get` of a property comes before its others.
    pub fn declaration(&self, module: usize, folded: &str) -> Option<Declaration<'a>> {
        let tree = if module == self.module { self.tree } else { &self.world.sources[module].module };
        let all = tree.items.iter().flat_map(Declaration::all_of);
        let mut found = all.filter(|own| is_same_name(&own.name().text, folded));
        let first = found.next()?;
        let changes = |own: &Declaration<'_>| matches!(own, Declaration::Procedure(own) if matches!(own.kind, ProcedureKind::PropertyLet | ProcedureKind::PropertySet));
        if changes(&first) {
            return found.find(|own| !changes(own)).or(Some(first));
        }
        Some(first)
    }

    /// The type that names stand for.
    pub fn type_thing(&self, names: &[&str]) -> Option<Thing<'a>> {
        let (name, qualifier) = match names {
            [name] => (fold(name), None),
            [.., qualifier, name] => (fold(name), Some(fold(qualifier))),
            [] => return None,
        };
        let world = self.world;
        let in_module = |module: usize, needs_public: bool| {
            let tree = if module == self.module { self.tree } else { &world.sources[module].module };
            let all = tree.items.iter().flat_map(Declaration::all_of);
            let mut types = all.filter(|own| matches!(own, Declaration::Type(_) | Declaration::Enumeration(_)));
            types
                .find(|own| is_same_name(&own.name().text, &name) && (!needs_public || own.is_public()))
                .map(|own| Thing::Declared(module, own))
        };
        let in_project = || {
            let class =
                || world.sources.iter().position(|own| own.is_class() && is_same_name(&own.name, &name)).map(Thing::Module);
            let others = || (0..world.sources.len()).find_map(|at| in_module(at, true));
            in_module(self.module, false).or_else(class).or_else(others)
        };
        let in_library = |at: usize| {
            let library = &world.libraries[at];
            let is_type = |symbol: &&Symbol| match symbol {
                Symbol::Class(class) => !library.classes[*class].is_module,
                Symbol::Enumeration(_) => true,
                _ => false,
            };
            library.named(&name).iter().find(is_type).map(|symbol| Thing::Symbol(at, *symbol))
        };
        match qualifier {
            Some(qualifier) => {
                if let Some(own) = world.sources.iter().position(|own| is_same_name(&own.name, &qualifier)) {
                    return in_module(own, own != self.module);
                }
                if is_same_name(&world.name, &qualifier) {
                    return in_project();
                }
                in_library(world.libraries.iter().position(|own| is_same_name(&own.name, &qualifier))?)
            }
            None => in_project().or_else(|| (0..world.libraries.len()).find_map(in_library)),
        }
    }

    /// The type of something that is declared.
    pub fn kind_named(&self, of: &TypeName) -> Kind<'a> {
        let names = match &of.kind {
            TypeNameKind::Basic(of) => return Kind::of(crate::types::of_basic(*of)),
            TypeNameKind::FixedString(_) => return Kind::Basic(Type::String),
            TypeNameKind::Named(names) => names,
        };
        let names: Vec<&str> = names.iter().map(|name| &*name.text).collect();
        self.type_thing(&names).map_or(Kind::Basic(Type::Object), |thing| self.kind_of_type(&thing))
    }

    /// The values that a type has.
    pub fn kind_of_type(&self, thing: &Thing<'a>) -> Kind<'a> {
        match thing {
            Thing::Module(at) => Kind::Module(*at),
            Thing::Declared(module, Declaration::Type(own)) => Kind::Record(*module, own),
            Thing::Declared(_, Declaration::Enumeration(own)) => Kind::Enumeration(own),
            Thing::Symbol(library, Symbol::Class(class)) => Kind::Class(*library, *class),
            Thing::Symbol(library, Symbol::Enumeration(at)) => Kind::Numbers(*library, *at),
            _ => Kind::Variant,
        }
    }

    fn kind_or_usual(&self, module: usize, of: Option<&TypeName>, name: &Name) -> Kind<'a> {
        match of {
            Some(of) if of.is_array => Kind::Array(Box::new(self.kind_named(of))),
            Some(of) => self.kind_named(of),
            None => Kind::of(self.world.usual_type(module, name)),
        }
    }

    /// The type of a parameter or a result in a library.
    pub fn kind_of_info(&self, library: usize, of: &TypeInfo) -> Kind<'a> {
        let name = match of {
            TypeInfo::Basic(Type::Array(element)) => return Kind::Array(Box::new(Kind::of((**element).clone()))),
            TypeInfo::Basic(of) => return Kind::of(of.clone()),
            TypeInfo::Named(name) => name,
        };
        let libraries = &self.world.libraries;
        let (first, name) = match name.split_once('.') {
            Some((other, name)) => (libraries.iter().position(|own| is_same_name(&own.name, other)), name),
            None => (Some(library), &**name),
        };
        let folded = fold(name);
        let found = first.into_iter().chain(0..libraries.len()).find_map(|at| {
            libraries[at].named(&folded).iter().find_map(|symbol| match symbol {
                Symbol::Class(class) => Some(Kind::Class(at, *class)),
                Symbol::Enumeration(own) => Some(Kind::Numbers(at, *own)),
                _ => None,
            })
        });
        found.unwrap_or(Kind::Basic(Type::Object))
    }

    /// The type of what a declaration gives.
    pub fn kind_of_declaration(&self, module: usize, declaration: &Declaration<'a>) -> Kind<'a> {
        match declaration {
            Declaration::Variable(own, _) => {
                let kind = self.kind_or_usual(module, own.of.as_ref(), &own.name);
                if own.bounds.is_some() {
                    Kind::Array(Box::new(kind))
                } else {
                    kind
                }
            }
            Declaration::Parameter(own) => {
                let kind = self.kind_or_usual(module, own.of.as_ref(), &own.name);
                if own.is_array || own.is_list {
                    Kind::Array(Box::new(kind))
                } else {
                    kind
                }
            }
            Declaration::Constant(own, _) => own.of.as_ref().map_or(Kind::Variant, |of| self.kind_named(of)),
            Declaration::Number(own, _) | Declaration::Enumeration(own) => Kind::Enumeration(own),
            Declaration::Type(own) => Kind::Record(module, own),
            Declaration::Declare(own) => self.kind_or_usual(module, own.result.as_ref(), &own.name),
            Declaration::Procedure(own) => match own.kind {
                ProcedureKind::Function | ProcedureKind::PropertyGet => {
                    self.kind_or_usual(module, own.result.as_ref(), &own.name)
                }
                ProcedureKind::Sub => Kind::Variant,
                // The value is the last parameter.
                _ => own.parameters.last().map_or(Kind::Variant, |last| self.kind_or_usual(module, last.of.as_ref(), &last.name)),
            },
            Declaration::Event(_) => Kind::Variant,
            Declaration::Implicit(name) => Kind::of(self.world.usual_type(module, name)),
        }
    }

    pub fn kind_of(&self, thing: &Thing<'a>) -> Kind<'a> {
        let libraries = &self.world.libraries;
        match thing {
            Thing::Local(own) => self.kind_of_declaration(self.module, own),
            Thing::Declared(module, own) => self.kind_of_declaration(*module, own),
            Thing::Module(at) if self.world.sources[*at].is_predeclared => Kind::Module(*at),
            Thing::Module(_) | Thing::Project | Thing::Library(_) => Kind::Variant,
            Thing::Member(library, class, member) | Thing::Symbol(library, Symbol::Global(class, member)) => {
                let signature = libraries[*library].classes[*class].members[*member].signature();
                match &signature.result {
                    Some(result) => self.kind_of_info(*library, &result.of),
                    // What only can be changed has its value as the last parameter.
                    None => signature.parameters.last().map_or(Kind::Variant, |last| self.kind_of_info(*library, &last.of)),
                }
            }
            Thing::Symbol(library, symbol) => match symbol {
                Symbol::Enumeration(at) | Symbol::EnumerationMember(at, _) => Kind::Numbers(*library, *at),
                Symbol::Constant(at) => Kind::of(libraries[*library].constants[*at].1.kind()),
                Symbol::Class(class) => Kind::Class(*library, *class),
                Symbol::Global(..) => Kind::Variant,
            },
            Thing::Value(kind) => kind.clone(),
        }
    }

    /// What an expression in text stands for.
    pub fn meaning_of(&self, text: &str) -> Option<Thing<'a>> {
        self.meaning(&parse_expression(text).ok()?, self.withs.len(), 0)
    }

    /// The object of the `With` around the place.
    pub fn with_object(&self) -> Option<Kind<'a>> {
        let inner = self.withs.len().checked_sub(1)?;
        Some(self.kind_of(&self.meaning(&self.withs[inner], inner, 0)?))
    }

    fn meaning(&self, expression: &Expression, withs: usize, depth: usize) -> Option<Thing<'a>> {
        if depth > 200 {
            return None;
        }
        let value = |kind: Type| Some(Thing::Value(Kind::of(kind)));
        let kind_of = |expression: &Expression| self.meaning(expression, withs, depth + 1).map(|own| self.kind_of(&own));
        match &expression.kind {
            ExpressionKind::Name(name) => self.name(&fold(&name.text)),
            ExpressionKind::Me => Some(Thing::Value(Kind::Module(self.module))),
            ExpressionKind::Bracketed(_) => Some(Thing::Value(Kind::Variant)),
            ExpressionKind::Literal(literal) => value(crate::types::literal(literal).kind()),
            ExpressionKind::Member(Some(of), name) => {
                let of = self.meaning(of, withs, depth + 1)?;
                self.member(&of, &fold(&name.text))
            }
            ExpressionKind::Member(None, name) => {
                let inner = withs.checked_sub(1)?;
                let of = self.meaning(self.withs.get(inner)?, inner, depth + 1)?;
                self.member(&of, &fold(&name.text))
            }
            ExpressionKind::Item(of, _) => {
                let kind = match of {
                    Some(of) => kind_of(of)?,
                    None => self.with_object()?,
                };
                Some(Thing::Value(self.item_of(kind, 0)))
            }
            ExpressionKind::Call(of, arguments) => {
                let of = self.meaning(of, withs, depth + 1)?;
                let kind = self.kind_of(&of);
                // `Worksheets()` and a function with parameters: the arguments belong to it.
                if arguments.is_empty() || self.takes_arguments(&of) {
                    return Some(Thing::Value(kind));
                }
                Some(Thing::Value(self.item_of(kind, 0)))
            }
            ExpressionKind::Group(of) => kind_of(of).map(Thing::Value),
            ExpressionKind::Unary(operator, of) => {
                let kind = kind_of(of).unwrap_or_default();
                value(crate::types::result_of_unary(*operator, &kind.to_type()))
            }
            ExpressionKind::Binary(operator, one, two) => {
                let (one, two) = (kind_of(one).unwrap_or_default(), kind_of(two).unwrap_or_default());
                if *operator == BinaryOperator::Join {
                    return value(Type::String);
                }
                value(crate::types::result_of(*operator, &one.to_type(), &two.to_type()))
            }
            ExpressionKind::IsType(..) => value(Type::Boolean),
            ExpressionKind::New(of) => Some(Thing::Value(self.kind_named(of))),
            ExpressionKind::AddressOf(_) => value(Type::LongLong),
            ExpressionKind::Mistake => None,
        }
    }

    /// Whether arguments behind something are its own, and not those of its result.
    fn takes_arguments(&self, thing: &Thing<'a>) -> bool {
        match thing {
            Thing::Local(Declaration::Procedure(own)) | Thing::Declared(_, Declaration::Procedure(own)) => match own.kind {
                ProcedureKind::PropertyLet | ProcedureKind::PropertySet => own.parameters.len() > 1,
                _ => !own.parameters.is_empty(),
            },
            Thing::Declared(_, Declaration::Declare(_)) => true,
            Thing::Member(library, class, member) | Thing::Symbol(library, Symbol::Global(class, member)) => {
                let member = &self.world.libraries[*library].classes[*class].members[*member];
                let own = usize::from(matches!(member.kind, CallKind::Let | CallKind::Set));
                member.signature().parameters.len() > own
            }
            _ => false,
        }
    }

    /// The type of an item of an array or a collection.
    fn item_of(&self, kind: Kind<'a>, depth: usize) -> Kind<'a> {
        if depth > 8 {
            return Kind::Variant;
        }
        let usual = match &kind {
            Kind::Array(element) => return (**element).clone(),
            Kind::Class(library, class) => {
                let class = &self.world.libraries[*library].classes[*class];
                class.default_name().map(fold)
            }
            Kind::Module(at) => self.world.units.get(*at).and_then(|unit| unit.default.as_deref().map(fold)),
            _ => None,
        };
        let Some(member) = usual.and_then(|name| self.member_of_kind(&kind, &name)) else { return Kind::Variant };
        let result = self.kind_of(&member);
        if self.takes_arguments(&member) {
            result
        } else {
            self.item_of(result, depth + 1)
        }
    }

    /// What a name means at the place.
    pub fn name(&self, folded: &str) -> Option<Thing<'a>> {
        if let Some(own) = self.locals.get(folded) {
            return Some(Thing::Local(*own));
        }
        // Names of the text that is not compiled yet.
        if let Some(own) = self.declaration(self.module, folded) {
            return Some(Thing::Declared(self.module, own));
        }
        self.thing_of(self.world.name(self.module, folded), folded)
    }

    fn thing_of(&self, named: Named, folded: &str) -> Option<Thing<'a>> {
        Some(match named {
            Named::Entity(module, Entity::Variable(_))
                if self.world.sources[module].parts.iter().any(|part| fold(&part.name) == folded) =>
            {
                return self.part(module, folded);
            }
            Named::Entity(module, _) => Thing::Declared(module, self.declaration(module, folded)?),
            Named::Module(at) => Thing::Module(at),
            Named::OfHost => {
                let (library, class) = self.world.units.get(self.module)?.host?;
                let member = *self.world.libraries[library].classes[class].named(folded).first()?;
                Thing::Member(library, class, member)
            }
            Named::Project => Thing::Project,
            Named::Library(at) => Thing::Library(at),
            Named::Symbol(at, symbol) => Thing::Symbol(at, symbol),
            Named::Ambiguous | Named::Nothing => return None,
        })
    }

    /// A control of a form.
    fn part(&self, module: usize, folded: &str) -> Option<Thing<'a>> {
        let part = self.world.sources[module].parts.iter().find(|part| fold(&part.name) == folded)?;
        let library = self.world.libraries.iter().position(|own| is_same_name(&own.name, &part.library))?;
        Some(Thing::Value(Kind::Class(library, self.world.libraries[library].class_named(&part.class)?)))
    }

    /// A member behind something.
    pub fn member(&self, of: &Thing<'a>, folded: &str) -> Option<Thing<'a>> {
        let named = match of {
            Thing::Module(at) if !self.world.sources[*at].is_predeclared => Named::Module(*at),
            Thing::Project => Named::Project,
            Thing::Library(at) => Named::Library(*at),
            Thing::Symbol(at, symbol @ (Symbol::Class(_) | Symbol::Enumeration(_))) => Named::Symbol(*at, *symbol),
            Thing::Declared(module, Declaration::Enumeration(own)) => {
                let at = own.members.iter().position(|(name, _)| is_same_name(&name.text, folded))?;
                return Some(Thing::Declared(*module, Declaration::Number(own, at)));
            }
            _ => return self.member_of_kind(&self.kind_of(of), folded),
        };
        self.thing_of(self.world.name_in(self.module, &named, folded)?, folded)
    }

    /// A member of an object or a record.
    pub fn member_of_kind(&self, kind: &Kind<'a>, folded: &str) -> Option<Thing<'a>> {
        match kind {
            Kind::Module(at) => {
                if let Some(part) = self.part(*at, folded) {
                    return Some(part);
                }
                if let Some(own) = self.declaration(*at, folded).filter(|own| *at == self.module || own.is_public()) {
                    return Some(Thing::Declared(*at, own));
                }
                let (library, class) = self.world.units.get(*at)?.host?;
                self.member_of_kind(&Kind::Class(library, class), folded)
            }
            Kind::Class(library, class) => {
                let own = &self.world.libraries[*library].classes[*class];
                let member = own.member(folded, CallKind::Get).or_else(|| own.named(folded).first().copied())?;
                Some(Thing::Member(*library, *class, member))
            }
            Kind::Record(module, own) => {
                let member = own.members.iter().find(|member| is_same_name(&member.name.text, folded))?;
                Some(Thing::Declared(*module, Declaration::Variable(member, true)))
            }
            _ => None,
        }
    }

    /// The name of a type.
    pub fn name_of(&self, kind: &Kind<'a>) -> String {
        match kind {
            Kind::Variant => "Variant".to_owned(),
            Kind::Basic(Type::Class(at)) => match self.world.class_info(*at) {
                ferroui_visualbasic_runtime::ClassInfo::Module(at) => self.world.sources[usize::from(at)].name.to_string(),
                ferroui_visualbasic_runtime::ClassInfo::Library { class, .. } => class.to_string(),
            },
            Kind::Basic(of) => of.name().to_owned(),
            Kind::Module(at) => self.world.sources[*at].name.to_string(),
            Kind::Class(library, class) => self.world.libraries[*library].classes[*class].name.to_string(),
            Kind::Record(_, own) => own.name.text.to_string(),
            Kind::Enumeration(own) => own.name.text.to_string(),
            Kind::Numbers(library, at) => self.world.libraries[*library].enumerations[*at].name.to_string(),
            Kind::Array(element) => format!("{}()", self.name_of(element)),
        }
    }

    /// A declaration as one line.
    pub fn text_of_declaration(&self, module: usize, declaration: Declaration<'a>) -> String {
        let name = &declaration.name().text;
        let kind = || self.name_of(&self.kind_of_declaration(module, &declaration));
        match declaration {
            Declaration::Variable(own, _) => match &own.bounds {
                Some(_) => format!("{name}() As {}", kind().trim_end_matches("()")),
                None => format!("{name} As {}", kind()),
            },
            Declaration::Parameter(_) | Declaration::Implicit(_) => format!("{name} As {}", kind()),
            Declaration::Constant(..) => match self.value_of(module, name) {
                Some(value) => format!("Const {name} = {value}"),
                None => format!("Const {name}"),
            },
            Declaration::Number(own, _) => match self.value_of(module, name) {
                Some(value) => format!("{}.{name} = {value}", own.name.text),
                None => format!("{}.{name}", own.name.text),
            },
            Declaration::Type(_) => format!("Type {name}"),
            Declaration::Enumeration(_) => format!("Enum {name}"),
            Declaration::Declare(_) | Declaration::Event(_) | Declaration::Procedure(_) => {
                let words = match declaration {
                    Declaration::Procedure(own) => own.kind.text().split(' ').next().unwrap_or_default(),
                    Declaration::Declare(own) if own.is_function => "Declare Function",
                    Declaration::Declare(_) => "Declare Sub",
                    _ => "Event",
                };
                let signature = self.signature_of(&Thing::Declared(module, declaration)).map(|own| own.text).unwrap_or_default();
                format!("{words} {signature}")
            }
        }
    }

    fn value_of(&self, module: usize, name: &str) -> Option<String> {
        let Entity::Constant(at) = self.world.units.get(module)?.names.get(&fold(name))? else { return None };
        text_of_value(&self.world.constant(*at)?)
    }

    /// What is known about something as one line.
    pub fn text_of(&self, thing: &Thing<'a>) -> Option<String> {
        let libraries = &self.world.libraries;
        Some(match thing {
            Thing::Local(own) => self.text_of_declaration(self.module, *own),
            Thing::Declared(module, own) => self.text_of_declaration(*module, *own),
            Thing::Module(at) => {
                let words = if self.world.sources[*at].is_class() { "Class" } else { "Module" };
                format!("{words} {}", self.world.sources[*at].name)
            }
            Thing::Project => format!("Project {}", self.world.name),
            Thing::Library(at) => format!("Library {}", libraries[*at].name),
            Thing::Member(..) | Thing::Symbol(_, Symbol::Global(..)) => self.signature_of(thing)?.text,
            Thing::Symbol(library, symbol) => match symbol {
                Symbol::Class(class) => format!("Class {}", libraries[*library].classes[*class].name),
                Symbol::Enumeration(at) => format!("Enum {}", libraries[*library].enumerations[*at].name),
                Symbol::EnumerationMember(at, member) => {
                    let own = &libraries[*library].enumerations[*at];
                    format!("{}.{} = {}", own.name, own.members[*member].0, own.members[*member].1)
                }
                Symbol::Constant(at) => {
                    let (name, value) = &libraries[*library].constants[*at];
                    text_of_value(value).map_or_else(|| format!("Const {name}"), |value| format!("Const {name} = {value}"))
                }
                Symbol::Global(..) => return None,
            },
            Thing::Value(kind) => self.name_of(kind),
        })
    }
}

impl Kind<'_> {
    pub fn of(kind: Type) -> Self {
        match kind {
            Type::Variant => Self::Variant,
            Type::Array(element) => Self::Array(Box::new(Self::of(*element))),
            kind => Self::Basic(kind),
        }
    }

    fn to_type(&self) -> Type {
        match self {
            Self::Variant | Self::Record(..) => Type::Variant,
            Self::Basic(of) => of.clone(),
            Self::Module(_) | Self::Class(..) => Type::Object,
            Self::Enumeration(..) | Self::Numbers(..) => Type::Long,
            Self::Array(element) => Type::Array(Box::new(element.to_type())),
        }
    }
}

/// A value as source would have it. Control characters are left out.
pub(super) fn text_of_value(value: &ferroui_visualbasic_runtime::Value) -> Option<String> {
    use ferroui_visualbasic_runtime::Value;
    match value {
        Value::String(_) => {
            let text: String =
                value.to_str().ok()?.chars().map(|own| if own.is_control() { ' ' } else { own }).take(200).collect();
            Some(format!("\"{}\"", text.replace('"', "\"\"")))
        }
        Value::Object(_) => Some("Nothing".to_owned()),
        value => value.to_str().ok(),
    }
}

/// The objects of the `With` blocks that are open at the end of a text.
fn withs_of(text: &str) -> Vec<Expression> {
    let pieces = ferroui_visualbasic_syntax::tokens(text);
    let mut open = Vec::new();
    for line in pieces.split(|token| token.kind == TokenKind::Line || token.is(ferroui_visualbasic_syntax::Symbol::Colon)) {
        let word = |at: usize| line.get(at).and_then(|token| token.keyword());
        match (word(0), word(1)) {
            (Some(Keyword::With), _) => {
                let rest = line[1..].split(|token| token.kind == TokenKind::Comment).next().unwrap_or_default();
                let (Some(first), Some(last)) = (rest.first(), rest.last()) else {
                    open.push(Expression { span: Span::default(), kind: ExpressionKind::Mistake });
                    continue;
                };
                let expression = parse_expression(first.span.to(last.span).of(text));
                open.push(expression.unwrap_or(Expression { span: Span::default(), kind: ExpressionKind::Mistake }));
            }
            (Some(Keyword::End), Some(Keyword::With)) => {
                open.pop();
            }
            _ => {}
        }
    }
    open
}

/// The names of the types of the language.
pub(super) const BASIC: [BasicType; 14] = [
    BasicType::Boolean,
    BasicType::Byte,
    BasicType::Currency,
    BasicType::Date,
    BasicType::Double,
    BasicType::Integer,
    BasicType::Long,
    BasicType::LongLong,
    BasicType::LongPtr,
    BasicType::Object,
    BasicType::Single,
    BasicType::String,
    BasicType::Variant,
    BasicType::Any,
];

/// A literal as it is written in a declaration.
pub(super) fn text_of_usual(usual: &Expression) -> String {
    match &usual.kind {
        ExpressionKind::Literal(Literal::String(text)) => format!("\"{}\"", text.replace('"', "\"\"")),
        ExpressionKind::Literal(literal) => text_of_value(&crate::types::literal(literal)).unwrap_or_default(),
        ExpressionKind::Name(name) => name.text.to_string(),
        ExpressionKind::Member(Some(of), name) => format!("{}.{}", text_of_usual(of), name.text),
        ExpressionKind::Unary(ferroui_visualbasic_syntax::UnaryOperator::Negate, of) => format!("-{}", text_of_usual(of)),
        _ => "…".to_owned(),
    }
}
