//! The description of libraries: what the standard library and the object models of applications
//! have, for the compiler, for the object browser and for calls by name.

use crate::{Call, Fault, Items, Object, Outcome, Type, Value};
use crate::{HostObject, Machine};
use rustc_hash::{FxHashMap, FxHashSet};
use std::borrow::Cow;
use std::cell::OnceCell;
use std::rc::Rc;

/// A library of classes, functions and constants.
pub struct Library {
    /// The name in the source, such as `VBA` or `Excel`.
    pub name: Rc<str>,
    /// The name in the list of references.
    pub title: Rc<str>,
    pub classes: Vec<Class>,
    pub enumerations: Vec<Enumeration>,
    pub constants: Vec<(Rc<str>, Value)>,
    names: OnceCell<FxHashMap<String, Vec<Symbol>>>,
}

/// What a name of a library is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Symbol {
    Class(usize),
    Enumeration(usize),
    /// A member of an enumeration.
    EnumerationMember(usize, usize),
    Constant(usize),
    /// A member of a class that needs no object before it.
    Global(usize, usize),
}

/// A list of named numbers.
#[derive(Clone, Debug)]
pub struct Enumeration {
    pub name: Rc<str>,
    pub members: Vec<(Rc<str>, i32)>,
}

/// How a member is used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CallKind {
    Method,
    Get,
    Let,
    Set,
}

type Function = Rc<dyn Fn(&mut Call<'_>) -> Outcome>;
/// Lists what an object holds, for `For Each`.
type ItemsOf = Rc<dyn Fn(&mut Machine, &Object) -> Outcome<Items>>;

/// A class, or a module of functions.
pub struct Class {
    pub name: Rc<str>,
    pub members: Vec<MemberInfo>,
    /// The signatures of the events.
    pub events: Vec<Signature>,
    /// Whether the members can be used without an object.
    pub is_global: bool,
    /// Whether the members are functions that belong to no object.
    pub is_module: bool,
    /// Whether an object can have more members, which are found when the program runs.
    pub is_open: bool,
    /// Makes an object for `New`.
    pub create: Option<fn(&mut Machine) -> Outcome<Object>>,
    default: Option<usize>,
    pub(crate) items: Option<ItemsOf>,
    names: OnceCell<FxHashMap<String, Vec<usize>>>,
}

/// A member of a class.
pub struct MemberInfo {
    pub name: Rc<str>,
    pub kind: CallKind,
    /// Whether lists leave the member out.
    pub is_hidden: bool,
    text: Cow<'static, str>,
    signature: OnceCell<Signature>,
    pub(crate) function: Function,
}

/// The parameters and the result of a member.
#[derive(Clone, Debug, PartialEq)]
pub struct Signature {
    pub name: Rc<str>,
    pub parameters: Vec<ParameterInfo>,
    pub result: Option<ResultType>,
}

/// A parameter of a member.
#[derive(Clone, Debug, PartialEq)]
pub struct ParameterInfo {
    pub name: Rc<str>,
    pub of: TypeInfo,
    pub is_optional: bool,
    /// Whether it takes all arguments that are left.
    pub is_list: bool,
    /// Whether the member changes the argument.
    pub is_by_ref: bool,
    /// Whether the member wants an object as it is, without `Set`, and not the value that it stands
    /// for. It is written as the type `Any`.
    pub takes_objects: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ResultType {
    pub of: TypeInfo,
    /// Whether the result is `Null` when an argument is.
    pub can_be_null: bool,
}

/// A type in a signature.
#[derive(Clone, Debug, PartialEq)]
pub enum TypeInfo {
    Basic(Type),
    /// The name of a class or of an enumeration, with that of its library where it is another one.
    Named(Rc<str>),
}

impl TypeInfo {
    fn of(name: &str) -> Self {
        let name = name.trim();
        if let Some(element) = name.strip_suffix("()") {
            return match Self::of(element) {
                Self::Basic(of) => Self::Basic(Type::Array(Box::new(of))),
                named @ Self::Named(_) => named,
            };
        }
        Self::Basic(match name {
            "Variant" | "Any" => Type::Variant,
            "Boolean" => Type::Boolean,
            "Byte" => Type::Byte,
            "Integer" => Type::Integer,
            "Long" => Type::Long,
            "LongLong" | "LongPtr" => Type::LongLong,
            "Single" => Type::Single,
            "Double" => Type::Double,
            "Currency" => Type::Currency,
            "Date" => Type::Date,
            "String" => Type::String,
            "Object" => Type::Object,
            _ => return Self::Named(name.into()),
        })
    }

    /// The type for the machine: names of classes are objects, and those of enumerations numbers.
    pub fn to_type(&self, is_class: impl Fn(&str) -> bool) -> Type {
        match self {
            Self::Basic(of) => of.clone(),
            Self::Named(name) if is_class(name) => Type::Object,
            Self::Named(_) => Type::Long,
        }
    }

    pub fn name(&self) -> String {
        match self {
            Self::Basic(Type::Array(element)) => format!("{}()", element.name()),
            Self::Basic(of) => of.name().into(),
            Self::Named(name) => name.to_string(),
        }
    }
}

impl Signature {
    /// Reads `Name(First, [Second As Long], ParamArray Rest) As String`. A `?` behind the last type
    /// says that the result can be `Null`.
    pub fn parse(text: &str) -> Self {
        let end = text.find(['(', ' ']).unwrap_or(text.len());
        let (name, rest) = text.split_at(end);
        let (list, rest) = match rest.strip_prefix('(').and_then(|rest| {
            // The `()` of an array is inside.
            let mut depth = 1;
            let close = rest.find(|character| {
                depth += i32::from(character == '(') - i32::from(character == ')');
                depth == 0
            })?;
            Some((&rest[..close], &rest[close + 1..]))
        }) {
            Some(parts) => parts,
            None => ("", rest),
        };
        let parameters = list.split(',').map(str::trim).filter(|one| !one.is_empty()).map(|one| {
            let (one, is_optional) = match one.strip_prefix('[').and_then(|one| one.strip_suffix(']')) {
                Some(inner) => (inner, true),
                None => (one, false),
            };
            let (one, is_list) = one.strip_prefix("ParamArray ").map_or((one, false), |rest| (rest, true));
            let (one, is_by_ref) = one.strip_prefix("ByRef ").map_or((one, false), |rest| (rest, true));
            let (name, of) = one.split_once(" As ").unwrap_or((one, "Variant"));
            ParameterInfo {
                name: name.into(),
                of: TypeInfo::of(of),
                is_optional: is_optional || is_list,
                is_list,
                is_by_ref,
                takes_objects: of == "Any",
            }
        });
        let result = rest.trim().strip_prefix("As ").map(|of| {
            let (of, can_be_null) = of.strip_suffix('?').map_or((of, false), |of| (of, true));
            ResultType { of: TypeInfo::of(of), can_be_null }
        });
        Self { name: name.into(), parameters: parameters.collect(), result }
    }

    /// The signature as the editor shows it.
    pub fn text(&self) -> String {
        let parameters = self.parameters.iter().map(|one| {
            let list = if one.is_list { "ParamArray " } else { "" };
            let of = match &one.of {
                TypeInfo::Basic(Type::Variant) => String::new(),
                of => format!(" As {}", of.name()),
            };
            let text = format!("{list}{}{of}", one.name);
            if one.is_optional && !one.is_list {
                format!("[{text}]")
            } else {
                text
            }
        });
        let parameters = parameters.collect::<Vec<_>>().join(", ");
        let list = if parameters.is_empty() { String::new() } else { format!("({parameters})") };
        let result = self.result.as_ref().map(|result| format!(" As {}", result.of.name())).unwrap_or_default();
        format!("{}{list}{result}", self.name)
    }
}

impl MemberInfo {
    pub fn signature(&self) -> &Signature {
        self.signature.get_or_init(|| Signature::parse(&self.text))
    }
}

impl Class {
    fn new(name: &str) -> Self {
        Self {
            name: name.into(),
            members: Vec::new(),
            events: Vec::new(),
            is_global: false,
            is_module: false,
            is_open: false,
            create: None,
            default: None,
            items: None,
            names: OnceCell::new(),
        }
    }

    /// The members with a folded name: one, or the forms of a property.
    pub fn named(&self, folded: &str) -> &[usize] {
        let names = self.names.get_or_init(|| {
            let mut names: FxHashMap<String, Vec<usize>> = FxHashMap::default();
            for (at, member) in self.members.iter().enumerate() {
                names.entry(ferroui_visualbasic_syntax::fold(&member.name)).or_default().push(at);
            }
            names
        });
        names.get(folded).map_or(&[], Vec::as_slice)
    }

    /// The member with a folded name for a use. What is no property can be used like one.
    pub fn member(&self, folded: &str, kind: CallKind) -> Option<usize> {
        let named = self.named(folded);
        let of = |kind: CallKind| named.iter().copied().find(|at| self.members[*at].kind == kind);
        match kind {
            CallKind::Method | CallKind::Get => of(CallKind::Get).or_else(|| of(CallKind::Method)),
            CallKind::Let => of(CallKind::Let),
            CallKind::Set => of(CallKind::Set).or_else(|| of(CallKind::Let)),
        }
    }

    /// The name of the member that stands for the object.
    pub fn default_name(&self) -> Option<&str> {
        self.default.map(|at| &*self.members[at].name)
    }

    /// Whether `For Each` can go through an object.
    pub fn has_items(&self) -> bool {
        self.items.is_some()
    }

    pub fn event(&self, name: &str) -> Option<&Signature> {
        self.events.iter().find(|event| event.name.eq_ignore_ascii_case(name))
    }
}

impl Library {
    pub fn new(name: &str, title: &str) -> Self {
        Self {
            name: name.into(),
            title: title.into(),
            classes: Vec::new(),
            enumerations: Vec::new(),
            constants: Vec::new(),
            names: OnceCell::new(),
        }
    }

    /// Adds functions that need no object, in a module of this name.
    pub fn module(&mut self, name: &str, members: impl FnOnce(&mut ModuleBuilder<'_>)) {
        let mut class = Class::new(name);
        class.is_global = true;
        class.is_module = true;
        members(&mut ModuleBuilder(&mut class));
        self.classes.push(class);
    }

    /// Adds a class whose objects are of the type `T`.
    pub fn class<T: HostObject>(&mut self, name: &str, members: impl FnOnce(&mut ClassBuilder<'_, T>)) {
        let mut class = Class::new(name);
        members(&mut ClassBuilder { class: &mut class, last: 0, of: std::marker::PhantomData });
        self.classes.push(class);
    }

    pub fn enumeration(&mut self, name: &str, members: &[(&str, i32)]) {
        let members = members.iter().map(|(name, value)| ((*name).into(), *value)).collect();
        self.enumerations.push(Enumeration { name: name.into(), members });
    }

    pub fn constant(&mut self, name: &str, value: impl Into<Value>) {
        self.constants.push((name.into(), value.into()));
    }

    /// Adds what a program knows of an object model but does not have: using it raises error 445, and lists leave
    /// it out. Each line has a class with its members: `Shape M:Ungroup(Name,[Kind]) P:Nodes E:Moved(ByVal X As Long)`,
    /// where `_` in the parameters of events stands for a blank. Gives the members that the library has already.
    pub fn complete(&mut self, list: &str) -> Vec<String> {
        let mut known = Vec::new();
        let places: FxHashMap<String, usize> =
            self.classes.iter().enumerate().map(|(at, class)| (class.name.to_lowercase(), at)).collect();
        for line in list.lines() {
            let mut parts = line.split(' ');
            let Some(name) = parts.next().filter(|name| !name.is_empty()) else { continue };
            let at = places.get(&name.to_lowercase()).copied().unwrap_or_else(|| {
                self.classes.push(Class::new(name));
                self.classes.len() - 1
            });
            let class = &mut self.classes[at];
            let names: FxHashSet<String> = class.members.iter().map(|member| member.name.to_lowercase()).collect();
            for part in parts {
                let Some((kind, text)) = part.split_once(':') else { continue };
                let own = text.split('(').next().unwrap_or(text);
                if kind == "E" {
                    if class.event(own).is_some() {
                        known.push(format!("{name}.{own}"));
                    } else {
                        class.events.push(Signature::parse(&text.replace('_', " ")));
                    }
                    continue;
                }
                if names.contains(&own.to_lowercase()) {
                    known.push(format!("{name}.{own}"));
                    continue;
                }
                let message: Rc<str> = format!("'{name}.{own}' is not available in this application").into();
                let mut push = |kind: CallKind, text: String| {
                    let message = message.clone();
                    let mut new = member(kind, text, Rc::new(move |_| Err(Fault::described(445, &*message))));
                    new.is_hidden = true;
                    class.members.push(new);
                };
                if kind == "M" {
                    push(CallKind::Method, text.to_owned());
                } else {
                    push(CallKind::Get, text.to_owned());
                    let inner = text.strip_suffix(')').and_then(|text| text.split_once('(')).map(|(_, inner)| inner);
                    push(CallKind::Let, format!("{own}({}Value As Any)", inner.map_or(String::new(), |own| format!("{own}, "))));
                }
            }
        }
        known
    }

    /// What a folded name is.
    pub fn named(&self, folded: &str) -> &[Symbol] {
        let names = self.names.get_or_init(|| {
            let mut names: FxHashMap<String, Vec<Symbol>> = FxHashMap::default();
            let mut add = |name: &str, symbol: Symbol| {
                names.entry(ferroui_visualbasic_syntax::fold(name)).or_default().push(symbol);
            };
            for (at, class) in self.classes.iter().enumerate() {
                add(&class.name, Symbol::Class(at));
                if class.is_global {
                    for (member, info) in class.members.iter().enumerate() {
                        add(&info.name, Symbol::Global(at, member));
                    }
                }
            }
            for (at, of) in self.enumerations.iter().enumerate() {
                add(&of.name, Symbol::Enumeration(at));
                for (member, (name, _)) in of.members.iter().enumerate() {
                    add(name, Symbol::EnumerationMember(at, member));
                }
            }
            for (at, (name, _)) in self.constants.iter().enumerate() {
                add(name, Symbol::Constant(at));
            }
            names
        });
        names.get(folded).map_or(&[], Vec::as_slice)
    }

    /// The class with a name.
    pub fn class_named(&self, name: &str) -> Option<usize> {
        let folded = ferroui_visualbasic_syntax::fold(name);
        self.named(&folded).iter().find_map(|symbol| match symbol {
            Symbol::Class(at) => Some(*at),
            _ => None,
        })
    }
}

/// Adds the functions of a module.
pub struct ModuleBuilder<'a>(&'a mut Class);

fn member(kind: CallKind, text: impl Into<Cow<'static, str>>, function: Function) -> MemberInfo {
    let text = text.into();
    let end = text.find(['(', ' ']).unwrap_or(text.len());
    let name: Rc<str> = text[..end].into();
    MemberInfo { is_hidden: name.starts_with('_'), name, kind, text, signature: OnceCell::new(), function }
}

impl ModuleBuilder<'_> {
    /// Adds a function with a signature such as `Left(String As String, Length As Long) As String`.
    pub fn function(&mut self, signature: &'static str, function: fn(&mut Call<'_>) -> Outcome) -> &mut Self {
        self.0.members.push(member(CallKind::Method, signature, Rc::new(function)));
        self
    }

    /// Adds the function that gives a value, such as that of `Date`, for which there can be a
    /// [`Self::set`].
    pub fn get(&mut self, signature: &'static str, function: fn(&mut Call<'_>) -> Outcome) -> &mut Self {
        self.0.members.push(member(CallKind::Get, signature, Rc::new(function)));
        self
    }

    /// Adds the function that changes a value. The new value is its last argument.
    pub fn set(&mut self, signature: &'static str, function: fn(&mut Call<'_>) -> Outcome<()>) -> &mut Self {
        let function = move |call: &mut Call<'_>| function(call).map(|()| Value::Empty);
        self.0.members.push(member(CallKind::Let, signature, Rc::new(function)));
        self
    }

    /// Adds a member whose function knows more than its arguments.
    pub fn member(
        &mut self,
        kind: CallKind,
        signature: impl Into<Cow<'static, str>>,
        function: impl Fn(&mut Call<'_>) -> Outcome + 'static,
    ) -> &mut Self {
        self.0.members.push(member(kind, signature, Rc::new(function)));
        self
    }
}

/// Adds the members of a class. Of two with the same name and kind the first one counts, so that a
/// class can have its own before it takes those that it shares with others.
pub struct ClassBuilder<'a, T> {
    class: &'a mut Class,
    /// The member that was added last.
    last: usize,
    of: std::marker::PhantomData<T>,
}

impl<T: HostObject> ClassBuilder<'_, T> {
    fn push(&mut self, new: MemberInfo) {
        let members = &mut self.class.members;
        let known = members.iter().position(|own| own.kind == new.kind && own.name.eq_ignore_ascii_case(&new.name));
        self.last = known.unwrap_or(members.len());
        if known.is_none() {
            members.push(new);
        }
    }

    fn add(&mut self, kind: CallKind, signature: &'static str, function: fn(&mut Call<'_>, &T) -> Outcome) -> &mut Self {
        let function = move |call: &mut Call<'_>| {
            let this = call.this.clone().ok_or_else(|| Fault::error(91))?;
            function(call, this.downcast::<T>().ok_or_else(|| Fault::error(438))?)
        };
        self.push(member(kind, signature, Rc::new(function)));
        self
    }

    /// Adds a method that gives a value.
    pub fn function(&mut self, signature: &'static str, function: fn(&mut Call<'_>, &T) -> Outcome) -> &mut Self {
        self.add(CallKind::Method, signature, function)
    }

    /// Adds a method.
    pub fn method(&mut self, signature: &'static str, function: fn(&mut Call<'_>, &T) -> Outcome<()>) -> &mut Self {
        let function = move |call: &mut Call<'_>| {
            let this = call.this.clone().ok_or_else(|| Fault::error(91))?;
            function(call, this.downcast::<T>().ok_or_else(|| Fault::error(438))?).map(|()| Value::Empty)
        };
        self.push(member(CallKind::Method, signature, Rc::new(function)));
        self
    }

    /// Adds a member whose function knows more than its arguments, such as its name.
    pub fn member(
        &mut self,
        kind: CallKind,
        signature: impl Into<Cow<'static, str>>,
        function: impl Fn(&mut Call<'_>) -> Outcome + 'static,
    ) -> &mut Self {
        self.push(member(kind, signature, Rc::new(function)));
        self
    }

    /// Whether there is a member with this name in any case.
    pub fn has(&self, name: &str) -> bool {
        self.class.members.iter().any(|member| member.name.eq_ignore_ascii_case(name))
    }

    /// Adds a property.
    pub fn get(&mut self, signature: &'static str, function: fn(&mut Call<'_>, &T) -> Outcome) -> &mut Self {
        self.add(CallKind::Get, signature, function)
    }

    fn add_setter(
        &mut self,
        kind: CallKind,
        signature: &'static str,
        function: fn(&mut Call<'_>, &T) -> Outcome<()>,
    ) -> &mut Self {
        let function = move |call: &mut Call<'_>| {
            let this = call.this.clone().ok_or_else(|| Fault::error(91))?;
            function(call, this.downcast::<T>().ok_or_else(|| Fault::error(438))?).map(|()| Value::Empty)
        };
        self.push(member(kind, signature, Rc::new(function)));
        self
    }

    /// Adds the function that gives a property a value, which is the last argument.
    pub fn set(&mut self, signature: &'static str, function: fn(&mut Call<'_>, &T) -> Outcome<()>) -> &mut Self {
        self.add_setter(CallKind::Let, signature, function)
    }

    /// Adds the function for `Set object.property = value`.
    pub fn set_object(&mut self, signature: &'static str, function: fn(&mut Call<'_>, &T) -> Outcome<()>) -> &mut Self {
        self.add_setter(CallKind::Set, signature, function)
    }

    /// The member that was added last stands for the object.
    pub fn is_default(&mut self) -> &mut Self {
        self.class.default = Some(self.last);
        self
    }

    /// Lists leave out the member that was added last.
    pub fn is_hidden(&mut self) -> &mut Self {
        if let Some(last) = self.class.members.get_mut(self.last) {
            last.is_hidden = true;
        }
        self
    }

    /// Adds an event.
    pub fn event(&mut self, signature: &str) -> &mut Self {
        self.class.events.push(Signature::parse(signature));
        self
    }

    /// `New` can make an object.
    pub fn create(&mut self, create: fn(&mut Machine) -> Outcome<Object>) -> &mut Self {
        self.class.create = Some(create);
        self
    }

    /// `For Each` goes through these values.
    pub fn items(&mut self, items: fn(&mut Machine, &T) -> Outcome<Items>) -> &mut Self {
        self.class.items = Some(Rc::new(move |machine: &mut Machine, this: &Object| {
            items(machine, this.downcast::<T>().ok_or_else(|| Fault::error(438))?)
        }));
        self
    }

    /// An object can have other members as well, such as what only some controls have.
    pub fn is_open(&mut self) -> &mut Self {
        self.class.is_open = true;
        self
    }

    /// The members can be used without an object, as those of the application.
    pub fn is_global(&mut self) -> &mut Self {
        self.class.is_global = true;
        self
    }
}
