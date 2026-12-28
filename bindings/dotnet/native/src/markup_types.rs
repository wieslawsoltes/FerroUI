//! The types of .NET as a type system of the markup compiler.
//!
//! What they are and what they have is read in the metadata of their assemblies ([`crate::net_metadata`]), each part when somebody
//! asks for it, so .NET describes nothing. It gives a type or a member a number when one is to be called or made
//! ([`crate::managed_markup`]). The compiler knows the types of the framework by the names they have in FerroUI
//! (`FerroUI.FerroProperty`), .NET by those of Avalonia (`Avalonia.AvaloniaProperty`): the names are exchanged here and nowhere else.

use crate::managed_markup::{
    ask_number, ask_numbers, boxed, call, image_of, is_assignable, load_type, place, resolve, types_of, ManagedMember, ARRAY_PLACE, DYNAMIC_PLACE,
    INSTANCE_PLACE,
};
use crate::net_metadata::*;
use ferroui_base::metadata::{MarkupInvokeError, MarkupValue, FERRO_XML_NAMESPACE};
use std::any::Any;
use std::borrow::Cow;
use std::cell::{Cell, OnceCell, Ref, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use xamlx::exceptions::{XamlError, XamlResult};
use xamlx::type_system::{
    AnonymousParameterInfo, IXamlAssembly, IXamlConstructor, IXamlCustomAttribute, IXamlEventInfo, IXamlField, IXamlMember, IXamlMethod,
    IXamlParameterInfo, IXamlProperty, IXamlType, IXamlTypeSystem, XamlPseudoType, XamlTypeId, XamlTypeWellKnownTypes, XamlValue,
};

type Type = Rc<dyn IXamlType>;

/// The name in FerroUI of a name in Avalonia.
pub fn ferro_name(name: &str) -> String {
    match name.strip_prefix("Avalonia") {
        Some(rest) if rest.is_empty() || rest.starts_with('.') => format!("FerroUI{}", rest.replace("Avalonia", "Ferro")),
        _ => name.replace("Avalonia", "Ferro"),
    }
}

/// The name in Avalonia of a name in FerroUI, for a name of the framework or a message with some.
pub fn net_name(name: &str) -> String {
    name.replace(FERRO_XML_NAMESPACE, NET_XML_NAMESPACE).replace("FerroUI", "Avalonia").replace("Ferro", "Avalonia")
}

/// The XML namespace of the controls in a document of .NET.
const NET_XML_NAMESPACE: &str = "https://github.com/avaloniaui";

/// A document with the XML namespace of FerroUI where it has the one of Avalonia. Everything stays at its place in its line, which
/// the errors tell: spaces behind the quote make up for the shorter name.
pub fn ferro_markup(text: String) -> String {
    let mut text = text;
    for quote in ['"', '\''] {
        let space = " ".repeat(NET_XML_NAMESPACE.len() - FERRO_XML_NAMESPACE.len());
        text = text.replace(&format!("{quote}{NET_XML_NAMESPACE}{quote}"), &format!("{quote}{FERRO_XML_NAMESPACE}{quote}{space}"));
    }
    text
}

/// The types of .NET a thread knows. Each is one object, by what it is.
pub struct ManagedTypes {
    this: Weak<Self>,
    assemblies: RefCell<Vec<Rc<Assembly>>>,
    types: RefCell<HashMap<Key, Rc<ManagedType>>>,
    /// The types .NET has a number for, by it.
    numbers: RefCell<HashMap<isize, Rc<ManagedType>>>,
    /// The types by their names, in one assembly or in all; `None` for a name that is none, until another assembly is there.
    names: RefCell<HashMap<(usize, String), Option<Rc<ManagedType>>>>,
    /// The types that have a code of their own in signatures, by it.
    primitives: [OnceCell<Rc<ManagedType>>; PRIMITIVES.len()],
    /// What .NET answered of the types that take others in ways only it knows.
    taken: RefCell<HashMap<(u32, u32), bool>>,
    well_known: OnceCell<Rc<XamlTypeWellKnownTypes>>,
}

/// All assemblies, where the number of one is asked for.
const ALL: usize = usize::MAX;

/// The names of the types that have a code of their own in signatures, by it.
#[rustfmt::skip]
const PRIMITIVES: [&str; 0x1D] = [
    "", "Void", "Boolean", "Char", "SByte", "Byte", "Int16", "UInt16", "Int32", "UInt32", "Int64", "UInt64", "Single", "Double", "String", "", "",
    "", "", "", "", "", "TypedReference", "", "IntPtr", "UIntPtr", "", "", "Object",
];
const VOID: u8 = 0x01;
pub const STRING: u8 = 0x0E;
const OBJECT: u8 = 0x1C;

/// What a type is, for one object of each: an assembly and a row, or the types it is made of.
#[derive(PartialEq, Eq, Hash)]
enum Key {
    Definition(usize, u32),
    Parameter(usize, u32),
    Instance(u32, Vec<u32>),
    Array(u32, i32),
    Address(u32, bool),
    Dynamic(isize),
    Missing(String),
}

/// What the numbers of the generic parameters in a signature stand for: those of the type, and those of the method.
#[derive(Clone, Copy, Default)]
struct Generics<'a>(&'a [Rc<ManagedType>], &'a [Rc<ManagedType>]);

impl ManagedTypes {
    pub fn new() -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            this: this.clone(),
            assemblies: RefCell::default(),
            types: RefCell::default(),
            numbers: RefCell::default(),
            names: RefCell::default(),
            primitives: Default::default(),
            taken: RefCell::default(),
            well_known: OnceCell::new(),
        })
    }

    /// Finds the types of the runtime library every load needs. One is missing where an application was published without it, which the load says.
    pub fn complete(&self) -> XamlResult<()> {
        if self.well_known.get().is_none() {
            let _ = self.well_known.set(Rc::new(XamlTypeWellKnownTypes::new(self)?));
        }
        Ok(())
    }

    /// The assemblies that are loaded by now.
    fn loaded(&self) -> Ref<'_, Vec<Rc<Assembly>>> {
        let known = self.assemblies.borrow().len();
        for index in known.. {
            let Some((number, image)) = image_of(index) else { break };
            let name = image.text(ASSEMBLY, 1, 7).to_string();
            let assembly = Rc::new_cyclic(|this| Assembly {
                this: this.clone(),
                system: self.this.clone(),
                index,
                number,
                name,
                image,
                assemblies: RefCell::default(),
                types: RefCell::default(),
                attributes: OnceCell::new(),
            });
            self.assemblies.borrow_mut().push(assembly);
        }
        let loaded = self.assemblies.borrow();
        if loaded.len() > known {
            // One of them can have a type that was not there before.
            self.names.borrow_mut().retain(|_, found| found.is_some());
        }
        loaded
    }

    fn assembly(&self, index: usize) -> Option<Rc<Assembly>> {
        let known = self.assemblies.borrow().get(index).cloned();
        known.or_else(|| self.loaded().get(index).cloned())
    }

    /// The one object of a type.
    fn one(&self, key: Key, make: impl FnOnce() -> Made) -> Rc<ManagedType> {
        if let Some(known) = self.types.borrow().get(&key) {
            return known.clone();
        }
        let Made { shape, flags, namespace, name, full_name } = make();
        let id = self.types.borrow().len() as u32;
        let type_ = Rc::new_cyclic(|this| ManagedType {
            this: this.clone(),
            system: self.this.clone(),
            id,
            shape,
            flags,
            namespace,
            name,
            full_name,
            number: OnceCell::new(),
            parameters: OnceCell::new(),
            base: OnceCell::new(),
            interfaces: OnceCell::new(),
            attributes: OnceCell::new(),
            members: OnceCell::new(),
        });
        self.types.borrow_mut().insert(key, type_.clone());
        type_
    }

    /// The type of a row of an assembly.
    fn definition(&self, assembly: &Rc<Assembly>, row: u32) -> Rc<ManagedType> {
        self.one(Key::Definition(assembly.index, row), || {
            let image = assembly.image;
            let (bits, name, space) = (image.cell(TYPE_DEF, row, 0), image.text(TYPE_DEF, row, 1), image.text(TYPE_DEF, row, 2));
            // Reflection tells the namespace of the type another one is in.
            let (namespace, before) = match image.outer(row) {
                0 if space.is_empty() => (String::new(), String::new()),
                0 => {
                    let namespace = own_name(space == "Avalonia" || space.starts_with("Avalonia."), space).into_owned();
                    let before = format!("{namespace}.");
                    (namespace, before)
                }
                outer => {
                    let outer = self.definition(assembly, outer);
                    (outer.namespace.clone(), format!("{}+", outer.full_name))
                }
            };
            let name = own_name(ManagedType::is_own(&namespace), name).into_owned();
            let kind = match image.link(TYPE_DEF, row, 3) {
                (TYPE_REF, base) => (image.text(TYPE_REF, base, 2), image.text(TYPE_REF, base, 1)),
                (TYPE_DEF, base) => (image.text(TYPE_DEF, base, 2), image.text(TYPE_DEF, base, 1)),
                _ => ("", ""),
            };
            let flags = match kind {
                ("System", "Enum") => VALUE | ENUM,
                ("System", "ValueType") if (space, name.as_str()) != ("System", "Enum") => VALUE,
                _ => 0,
            } | if bits & 0x20 != 0 { INTERFACE } else { 0 }
                | match bits & 7 {
                    1 | 2 => PUBLIC,
                    3 => NESTED_PRIVATE,
                    _ => 0,
                };
            Made { shape: Shape::Definition(assembly.clone(), row), flags, full_name: before + &name, namespace, name }
        })
    }

    /// A generic parameter, by its row.
    fn parameter(&self, assembly: &Rc<Assembly>, row: u32) -> Rc<ManagedType> {
        self.one(Key::Parameter(assembly.index, row), || {
            let image = assembly.image;
            let of = match image.link(GENERIC_PARAM, row, 2) {
                (METHOD, method) => image.type_of_method(method),
                (_, type_) => type_,
            };
            let name = image.text(GENERIC_PARAM, row, 3).to_string();
            let namespace = self.definition(assembly, of).namespace.clone();
            Made { shape: Shape::Parameter(assembly.clone(), row), flags: PUBLIC, namespace, full_name: name.clone(), name }
        })
    }

    /// A generic type with arguments.
    fn instance(&self, definition: &Rc<ManagedType>, arguments: Vec<Rc<ManagedType>>) -> Rc<ManagedType> {
        // With its own parameters it is itself.
        if definition.parameters().iter().map(|one| one.id).eq(arguments.iter().map(|one| one.id)) {
            return definition.clone();
        }
        self.one(Key::Instance(definition.id, arguments.iter().map(|one| one.id).collect()), || Made {
            shape: Shape::Instance(definition.clone(), arguments),
            flags: definition.flags,
            namespace: definition.namespace.clone(),
            name: definition.name.clone(),
            full_name: definition.full_name.clone(),
        })
    }

    /// An array: `rank` is 0 for one that counts from 0 in one dimension.
    fn array(&self, element: &Rc<ManagedType>, rank: i32) -> Rc<ManagedType> {
        self.one(Key::Array(element.id, rank), || {
            let commas = match rank {
                0 => String::new(),
                1 => "*".to_string(),
                _ => ",".repeat(rank as usize - 1),
            };
            element.made(Shape::Array(element.clone(), rank), PUBLIC, &format!("[{commas}]"))
        })
    }

    /// The place of a value of a type: a reference, or a pointer.
    fn address(&self, of: &Rc<ManagedType>, is_pointer: bool) -> Rc<ManagedType> {
        self.one(Key::Address(of.id, is_pointer), || of.made(Shape::Address, 0, if is_pointer { "*" } else { "&" }))
    }

    /// A type .NET does not find either.
    fn missing(&self, namespace: &str, name: &str) -> Rc<ManagedType> {
        let full_name = if namespace.is_empty() { name.to_string() } else { format!("{namespace}.{name}") };
        self.one(Key::Missing(full_name.clone()), || Made { shape: Shape::Missing, flags: 0, namespace: namespace.to_string(), name: name.to_string(), full_name })
    }

    /// The type of a number of .NET.
    pub fn numbered(&self, number: isize) -> Option<Rc<ManagedType>> {
        if number == 0 {
            return None;
        }
        if let Some(known) = self.numbers.borrow().get(&number) {
            return Some(known.clone());
        }
        let part = |name: &'static str| self.numbered(ask_number("System.Type", name, &[], &[boxed(ManagedMember(number))]));
        let parts = |name: &'static str| ask_numbers(name, number).into_iter().map(|number| self.numbered(number)).collect::<Option<Vec<_>>>();
        let type_ = match place(number) {
            (INSTANCE_PLACE, _) => self.instance(&part("GetGenericTypeDefinition")?, parts("GetGenericArguments")?),
            (ARRAY_PLACE, rank) => self.array(&part("GetElementType")?, rank),
            // Of a type that is made while the program runs is known what it has of others.
            (DYNAMIC_PLACE, _) => {
                let (base, interfaces) = (part("get_BaseType"), parts("GetInterfaces")?);
                let object = self.primitive(OBJECT);
                self.one(Key::Dynamic(number), || base.as_ref().unwrap_or(&object).made(Shape::Dynamic(base.clone(), interfaces), PUBLIC, ""))
            }
            (assembly, token) => {
                let (assembly, row) = (self.assembly(usize::try_from(assembly).ok()?)?, token as u32 & 0x00FF_FFFF);
                if token >> 24 == GENERIC_PARAM as i32 { self.parameter(&assembly, row) } else { self.definition(&assembly, row) }
            }
        };
        type_.keep_number(self, number);
        Some(type_)
    }

    /// The type of a name in the metadata of an assembly, or where the assembly says it is now.
    fn top(&self, assembly: &Rc<Assembly>, namespace: &str, name: &str) -> Option<Rc<ManagedType>> {
        match assembly.image.named(namespace, name)? {
            Named::Here(row) => Some(self.definition(assembly, row)),
            Named::Moved(to) => match self.referenced(assembly, to) {
                Some(assembly) => self.top(&assembly, namespace, name),
                None => {
                    let full_name = if namespace.is_empty() { name.to_string() } else { format!("{namespace}.{name}") };
                    load_type(&format!("{full_name}, {}", assembly.image.text(ASSEMBLY_REF, to, 6))).and_then(|number| self.numbered(number))
                }
            },
        }
    }

    /// The assembly a reference names, if one with its name is loaded, and no other.
    fn referenced(&self, assembly: &Assembly, row: u32) -> Option<Rc<Assembly>> {
        if let Some(known) = assembly.assemblies.borrow().get(&row) {
            return self.assembly(*known);
        }
        let name = assembly.image.text(ASSEMBLY_REF, row, 6);
        let found = {
            let loaded = self.loaded();
            let mut named = loaded.iter().filter(|one| one.name == name);
            named.next().filter(|_| named.next().is_none()).cloned()?
        };
        assembly.assemblies.borrow_mut().insert(row, found.index);
        Some(found)
    }

    /// The type a reference of an assembly names.
    fn reference(&self, assembly: &Rc<Assembly>, row: u32) -> Rc<ManagedType> {
        if let Some(known) = assembly.types.borrow().get(&row) {
            return known.clone();
        }
        let image = assembly.image;
        let (name, namespace) = (image.text(TYPE_REF, row, 1), image.text(TYPE_REF, row, 2));
        let found = match image.link(TYPE_REF, row, 0) {
            (TYPE_REF, outer) => match &self.reference(assembly, outer).shape {
                Shape::Definition(assembly, outer) => assembly.image.nested(*outer, name).map(|row| self.definition(assembly, row)),
                _ => None,
            },
            (ASSEMBLY_REF, to) => self.referenced(assembly, to).and_then(|assembly| self.top(&assembly, namespace, name)),
            _ => self.top(assembly, namespace, name),
        };
        // What is not loaded yet .NET loads.
        let found = found.or_else(|| self.numbered(resolve(assembly.number, token(TYPE_REF, row))));
        let found = found.unwrap_or_else(|| self.missing(namespace, name));
        assembly.types.borrow_mut().insert(row, found.clone());
        found
    }

    /// The type a row of one of the tables of types stands for.
    fn row(&self, assembly: &Rc<Assembly>, (table, row): (usize, u32), generics: Generics<'_>) -> Rc<ManagedType> {
        match table {
            TYPE_DEF => self.definition(assembly, row),
            TYPE_SPEC => self.signature(assembly, &mut assembly.image.blob(TYPE_SPEC, row, 0), generics),
            _ => self.reference(assembly, row),
        }
    }

    /// A type that has a code of its own in signatures.
    pub fn primitive(&self, code: u8) -> Rc<ManagedType> {
        let known = self.primitives.get(usize::from(code)).unwrap_or(&self.primitives[0]);
        known.get_or_init(|| self.system_type(PRIMITIVES.get(usize::from(code)).copied().unwrap_or_default())).clone()
    }

    /// A type of the namespace `System` of the runtime library.
    fn system_type(&self, name: &str) -> Rc<ManagedType> {
        self.find(&format!("System.{name}"), ALL).unwrap_or_else(|| self.missing("System", name))
    }

    /// The type a signature goes on with.
    fn signature(&self, assembly: &Rc<Assembly>, from: &mut Blob, generics: Generics<'_>) -> Rc<ManagedType> {
        let code = from.byte();
        match code {
            0x0F | 0x10 => self.address(&self.signature(assembly, from, generics), code == 0x0F),
            0x11 | 0x12 => self.row(assembly, from.type_(), generics),
            0x13 | 0x1E => {
                let all = if code == 0x13 { generics.0 } else { generics.1 };
                all.get(from.number() as usize).cloned().unwrap_or_else(|| self.missing("", "T"))
            }
            0x14 => {
                let (element, rank) = (self.signature(assembly, from, generics), from.number());
                // The sizes and the first indices of its dimensions are nothing to its type.
                for _ in 0..2 {
                    (0..from.number()).for_each(|_| _ = from.number());
                }
                self.array(&element, rank as i32)
            }
            0x15 => {
                from.byte();
                let definition = self.row(assembly, from.type_(), generics);
                let arguments = (0..from.number()).map(|_| self.signature(assembly, from, generics)).collect();
                self.instance(&definition, arguments)
            }
            0x1B => {
                if from.byte() & 0x10 != 0 {
                    from.number();
                }
                (0..=from.number()).for_each(|_| drop(self.signature(assembly, from, generics)));
                self.address(&self.primitive(VOID), true)
            }
            0x1D => self.array(&self.signature(assembly, from, generics), 0),
            0x1F | 0x20 => {
                from.number();
                self.signature(assembly, from, generics)
            }
            0x41 | 0x45 => self.signature(assembly, from, generics),
            _ => self.primitive(code),
        }
    }

    /// The type of a name in FerroUI or in .NET, in one assembly or in [`ALL`].
    fn find(&self, name: &str, index: usize) -> Option<Rc<ManagedType>> {
        let key = (index, name.to_string());
        if let Some(known) = self.names.borrow().get(&key) {
            return known.clone();
        }
        let own = if name.contains("Ferro") { self.search(&net_name(name), index) } else { None };
        let found = own.or_else(|| self.search(name, index));
        self.names.borrow_mut().insert(key, found.clone());
        found
    }

    fn search(&self, name: &str, index: usize) -> Option<Rc<ManagedType>> {
        if name.contains(['[', ',', '&', '*']) {
            return self.written(&mut &*name, index);
        }
        if index != ALL {
            return self.within(&self.assembly(index)?, name);
        }
        let loaded = self.loaded().clone();
        loaded.iter().find_map(|assembly| self.within(assembly, name))
    }

    /// The type of a name in an assembly, with the types it is in before a `+`.
    fn within(&self, assembly: &Rc<Assembly>, name: &str) -> Option<Rc<ManagedType>> {
        let mut parts = name.split('+');
        let first = parts.next()?;
        let (namespace, first) = first.rsplit_once('.').unwrap_or(("", first));
        parts.try_fold(self.top(assembly, namespace, first)?, |outer, name| match &outer.shape {
            Shape::Definition(assembly, row) => assembly.image.nested(*row, name).map(|row| self.definition(assembly, row)),
            _ => None,
        })
    }

    /// The type of a name as attributes have it, ``A.B`1[[C, D]][], E, Version=1``, up to the bracket it ends at. A name without an
    /// assembly is one of assembly `index`, or of any.
    fn written(&self, text: &mut &str, index: usize) -> Option<Rc<ManagedType>> {
        let (name, mut rest) = text.split_at(text.find(['[', ']', ',', '&', '*']).unwrap_or(text.len()));
        let mut arguments = Vec::new();
        if rest.starts_with('[') && !rest[1..].starts_with([']', ',', '*']) {
            while let Some(next) = rest.strip_prefix(['[', ',']) {
                rest = next.trim_start();
                // One with an assembly is in brackets of its own.
                let own = rest.strip_prefix('[');
                rest = own.unwrap_or(rest);
                let mut inner = if own.is_some() { rest } else { &rest[..rest.find([',', ']'])?] };
                let length = inner.len();
                arguments.push(self.written(&mut inner, index)?);
                rest = &rest[length - inner.len()..];
                if own.is_some() {
                    rest = rest.strip_prefix(']')?;
                }
            }
            rest = rest.strip_prefix(']')?;
        }
        let mut shapes = Vec::new();
        while let Some(next) = rest.strip_prefix(['[', '&', '*']) {
            if !rest.starts_with('[') {
                shapes.push(if rest.starts_with('&') { -1 } else { -2 });
                rest = next;
                continue;
            }
            let (commas, after) = next.split_once(']')?;
            shapes.push(match commas {
                "" => 0,
                "*" => 1,
                _ => commas.len() as i32 + 1,
            });
            rest = after;
        }
        let mut found = None;
        if let Some(after) = rest.strip_prefix(',') {
            let (assembly, after) = after.split_at(after.find(']').unwrap_or(after.len()));
            let assembly = assembly.split(',').next().unwrap_or_default().trim();
            rest = after;
            let assembly = self.loaded().iter().find(|one| one.name.eq_ignore_ascii_case(assembly)).cloned();
            found = Some(self.within(&assembly?, name)?);
        }
        let found = found.or_else(|| if index == ALL { None } else { self.find(name, index) }).or_else(|| self.find(name, ALL))?;
        let found = if arguments.is_empty() { found } else { self.instance(&found, arguments) };
        *text = rest;
        Some(shapes.into_iter().fold(found, |of, shape| if shape < 0 { self.address(&of, shape == -2) } else { self.array(&of, shape) }))
    }

    /// A method or a constructor of .NET by its name and the names of the types of its parameters, where any name is one that is empty.
    pub fn member(&self, type_: &str, name: &str, parameters: &[&str]) -> Option<Rc<Method>> {
        let type_ = self.find(type_, ALL)?;
        let is_it = |method: &&Rc<Method>| {
            let given = &method.signature().1;
            method.name == name && given.len() == parameters.len() && given.iter().zip(parameters).all(|(one, name)| name.is_empty() || one.type_.full_name == *name)
        };
        let members = type_.members();
        members.methods.iter().chain(members.constructors.iter().map(|constructor| &constructor.0)).find(is_it).cloned()
    }

    /// The type of a name in .NET.
    pub fn named(&self, name: &str) -> Option<Rc<ManagedType>> {
        self.find(name, ALL)
    }
}

/// The number a row goes by in .NET.
fn token(table: usize, row: u32) -> i32 {
    (table as i32) << 24 | row as i32
}

/// The name in FerroUI of what is the framework's, and the name itself of everything else. The compiler asks for namespaces, types and methods by it; a
/// document names properties, events and fields, so those keep their names.
fn own_name(is_own: bool, name: &'static str) -> Cow<'static, str> {
    if is_own && name.contains("Avalonia") { Cow::Owned(ferro_name(name)) } else { Cow::Borrowed(name) }
}

impl IXamlTypeSystem for ManagedTypes {
    fn assemblies(&self) -> Vec<Rc<dyn IXamlAssembly>> {
        self.loaded().iter().map(|assembly| assembly.clone() as Rc<dyn IXamlAssembly>).collect()
    }
    fn well_known_types(&self) -> Rc<XamlTypeWellKnownTypes> {
        self.complete().expect("a load has looked for the types of the runtime library");
        self.well_known.get().expect("they are complete").clone()
    }
    fn find_assembly(&self, name: &str) -> Option<Rc<dyn IXamlAssembly>> {
        let net = net_name(name);
        let loaded = self.loaded();
        let found = loaded.iter().find(|assembly| assembly.name.eq_ignore_ascii_case(name) || assembly.name.eq_ignore_ascii_case(&net));
        found.map(|assembly| assembly.clone() as Rc<dyn IXamlAssembly>)
    }
    fn find_type(&self, name: &str) -> Option<Type> {
        self.find(name, ALL).map(|found| found as Type)
    }
    fn find_type_in_assembly(&self, name: &str, assembly: &str) -> Option<Type> {
        self.find_assembly(assembly)?.find_type(name)
    }
}

struct Assembly {
    this: Weak<Self>,
    system: Weak<ManagedTypes>,
    index: usize,
    /// The number .NET has for it.
    number: isize,
    name: String,
    image: &'static Image,
    /// The assemblies and the types it refers to, by the rows of the references.
    assemblies: RefCell<HashMap<u32, usize>>,
    types: RefCell<HashMap<u32, Rc<ManagedType>>>,
    attributes: OnceCell<Attributes>,
}

type Attributes = Vec<Rc<dyn IXamlCustomAttribute>>;

impl Assembly {
    fn system(&self) -> Rc<ManagedTypes> {
        self.system.upgrade().expect("the assemblies live as long as their system")
    }

    /// The attributes of a row whose namespace and name are wanted.
    fn attributes(&self, table: usize, row: u32, is_wanted: impl Fn(&str, &str) -> bool) -> Vec<Attribute> {
        let Some(this) = self.this.upgrade() else { return Vec::new() };
        let (system, image) = (self.system(), self.image);
        let read = |row: u32| {
            let constructor = image.link(ATTRIBUTE, row, 1);
            let of = if constructor.0 == METHOD { (TYPE_DEF, image.type_of_method(constructor.1)) } else { image.link(MEMBER_REF, constructor.1, 0) };
            let is_named = matches!(of.0, TYPE_DEF | TYPE_REF);
            let (name, namespace) = if is_named { (image.text(of.0, of.1, 1), image.text(of.0, of.1, 2)) } else { ("", "") };
            is_wanted(namespace, name).then(|| Attribute {
                type_: system.row(&this, of, Generics::default()),
                assembly: this.clone(),
                row,
                constructor,
                values: OnceCell::new(),
            })
        };
        image.attributes(table, row).filter_map(read).collect()
    }

    /// The attributes of a row that say something to markup: what the compilers of C# add does not, but for the name of the indexer of a type.
    fn told(&self, table: usize, row: u32) -> Attributes {
        let told = self.attributes(table, row, |namespace, name| !namespace.starts_with("System") || namespace == "System.ComponentModel" || name == "DefaultMemberAttribute");
        told.into_iter().map(|attribute| Rc::new(attribute) as Rc<dyn IXamlCustomAttribute>).collect()
    }
}

impl IXamlAssembly for Assembly {
    fn name(&self) -> String {
        self.name.clone()
    }
    fn custom_attributes(&self) -> Vec<Rc<dyn IXamlCustomAttribute>> {
        // Its XML namespaces, each with a namespace of it.
        let read = || {
            let spaces = self.attributes(ASSEMBLY, 1, |_, name| name == "XmlnsDefinitionAttribute");
            let own = |attribute: Attribute| {
                let texts = attribute.values().0.iter().filter_map(XamlValue::as_str);
                let texts = texts.enumerate().map(|(index, text)| if index == 0 { text.replace(NET_XML_NAMESPACE, FERRO_XML_NAMESPACE) } else { ferro_name(text) });
                let values = (texts.map(XamlValue::String).collect(), HashMap::new());
                Rc::new(Attribute { values: OnceCell::from(values), ..attribute }) as Rc<dyn IXamlCustomAttribute>
            };
            spaces.into_iter().map(own).collect()
        };
        self.attributes.get_or_init(read).clone()
    }
    fn find_type(&self, full_name: &str) -> Option<Type> {
        self.system().find(full_name, self.index).map(|found| found as Type)
    }
    fn equals(&self, other: &dyn IXamlAssembly) -> bool {
        other.as_any().downcast_ref::<Self>().is_some_and(|other| other.index == self.index)
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

const INTERFACE: i32 = 1;
const VALUE: i32 = 2;
const ENUM: i32 = 4;
const PUBLIC: i32 = 8;
const NESTED_PRIVATE: i32 = 16;
const STATIC: i32 = 32;
const FAMILY: i32 = 64;
const PRIVATE: i32 = 128;
const LITERAL: i32 = 512;

/// What a type is.
enum Shape {
    /// A row of an assembly.
    Definition(Rc<Assembly>, u32),
    /// A generic parameter, by its row.
    Parameter(Rc<Assembly>, u32),
    /// A generic type with arguments.
    Instance(Rc<ManagedType>, Vec<Rc<ManagedType>>),
    /// An array of a type, with the number of its dimensions, or 0 for a plain one.
    Array(Rc<ManagedType>, i32),
    /// The place of a value.
    Address,
    /// A type that was made while the program runs: its base type and its interfaces.
    Dynamic(Option<Rc<ManagedType>>, Vec<Rc<ManagedType>>),
    Missing,
}

/// What a type is made with.
struct Made {
    shape: Shape,
    flags: i32,
    namespace: String,
    name: String,
    full_name: String,
}

/// A type of .NET.
pub struct ManagedType {
    this: Weak<Self>,
    system: Weak<ManagedTypes>,
    id: u32,
    shape: Shape,
    flags: i32,
    namespace: String,
    name: String,
    full_name: String,
    number: OnceCell<isize>,
    parameters: OnceCell<Vec<Rc<ManagedType>>>,
    base: OnceCell<Option<Rc<ManagedType>>>,
    interfaces: OnceCell<Vec<Rc<ManagedType>>>,
    attributes: OnceCell<Attributes>,
    members: OnceCell<Members>,
}

#[derive(Default)]
struct Members {
    methods: Vec<Rc<Method>>,
    constructors: Vec<Rc<Constructor>>,
    properties: Vec<Rc<Property>>,
    events: Vec<Rc<Event>>,
    fields: Vec<Rc<Field>>,
}

impl ManagedType {
    pub(crate) fn of(type_: &dyn IXamlType) -> Option<&Self> {
        type_.as_any().downcast_ref()
    }

    /// The number of a type of the compiler in .NET, 0 for one that is not of .NET.
    pub(crate) fn number_of(type_: &dyn IXamlType) -> isize {
        Self::of(type_).map_or(0, Self::number)
    }

    fn system(&self) -> Rc<ManagedTypes> {
        self.system.upgrade().expect("the types live as long as their system")
    }

    /// The number .NET has for it, 0 for none.
    pub fn number(&self) -> isize {
        if let Some(known) = self.number.get() {
            return *known;
        }
        let number = match &self.shape {
            Shape::Definition(assembly, row) => resolve(assembly.number, token(TYPE_DEF, *row)),
            Shape::Instance(definition, arguments) => numbers(arguments).map_or(0, |arguments| {
                ask_number("System.Type", "MakeGenericType", &["System.Type[]"], &[boxed(ManagedMember(definition.number())), types_of(arguments)])
            }),
            Shape::Array(element, 0) => ask_number("System.Type", "MakeArrayType", &[], &[boxed(ManagedMember(element.number()))]),
            Shape::Array(element, rank) => {
                ask_number("System.Type", "MakeArrayType", &["System.Int32"], &[boxed(ManagedMember(element.number())), boxed(*rank)])
            }
            _ => 0,
        };
        self.keep_number(&self.system(), number);
        number
    }

    /// Where it is in .NET: the number and the name of its assembly, and its name there. `None` for one that is in the metadata of none, or in another type.
    pub(crate) fn in_net(&self) -> Option<(isize, &str, String)> {
        let (assembly, row) = self.place().filter(|(assembly, row)| assembly.image.outer(*row) == 0)?;
        let (name, space) = (assembly.image.text(TYPE_DEF, row, 1), assembly.image.text(TYPE_DEF, row, 2));
        Some((assembly.number, &assembly.name, if space.is_empty() { name.to_owned() } else { format!("{space}.{name}") }))
    }

    fn keep_number(&self, system: &ManagedTypes, number: isize) {
        // It can have one already: the one it is asked for by now.
        let _ = self.number.set(number);
        if let Some(this) = self.this.upgrade().filter(|_| number != 0) {
            system.numbers.borrow_mut().insert(number, this);
        }
    }

    /// What a type made of this one is made with.
    fn made(&self, shape: Shape, flags: i32, behind: &str) -> Made {
        let name = format!("{}{behind}", self.name);
        let full_name = if self.namespace.is_empty() { name.clone() } else { format!("{}.{name}", self.namespace) };
        Made { shape, flags, namespace: self.namespace.clone(), name, full_name }
    }

    fn is_own(namespace: &str) -> bool {
        namespace == "FerroUI" || namespace.starts_with("FerroUI.")
    }

    /// Where its metadata is.
    fn place(&self) -> Option<(&Rc<Assembly>, u32)> {
        match &self.shape {
            Shape::Definition(assembly, row) => Some((assembly, *row)),
            Shape::Instance(definition, _) => definition.place(),
            _ => None,
        }
    }

    /// The generic parameters of a definition.
    fn parameters(&self) -> &[Rc<ManagedType>] {
        let Shape::Definition(assembly, row) = &self.shape else { return &[] };
        let system = self.system();
        self.parameters.get_or_init(|| assembly.image.generics(TYPE_DEF, *row).map(|row| system.parameter(assembly, row)).collect())
    }

    /// What the numbers of its generic parameters stand for in its metadata.
    fn generics(&self) -> &[Rc<ManagedType>] {
        match &self.shape {
            Shape::Instance(_, arguments) => arguments,
            _ => self.parameters(),
        }
    }

    pub(crate) fn base(&self) -> Option<&Rc<ManagedType>> {
        let read = || {
            let system = self.system();
            match &self.shape {
                Shape::Array(..) => Some(system.system_type("Array")),
                Shape::Parameter(..) => Some(system.primitive(OBJECT)),
                Shape::Dynamic(base, _) => base.clone(),
                _ => {
                    let (assembly, row) = self.place()?;
                    let base = assembly.image.link(TYPE_DEF, row, 3);
                    (base.1 != 0).then(|| system.row(assembly, base, Generics(self.generics(), &[])))
                }
            }
        };
        self.base.get_or_init(read).as_ref()
    }

    /// Its interfaces, those of its base type first and those of an interface behind it.
    fn all_interfaces(&self) -> &[Rc<ManagedType>] {
        fn add(all: &mut Vec<Rc<ManagedType>>, one: &Rc<ManagedType>) {
            if !all.iter().any(|known| known.id == one.id) {
                all.push(one.clone());
                one.all_interfaces().iter().for_each(|inner| add(all, inner));
            }
        }
        self.interfaces.get_or_init(|| {
            if matches!(self.shape, Shape::Parameter(..)) {
                return Vec::new();
            }
            let system = self.system();
            let mut all = self.base().map_or_else(Vec::new, |base| base.all_interfaces().to_vec());
            match &self.shape {
                Shape::Array(element, 0) => {
                    for name in ["IList`1", "ICollection`1", "IEnumerable`1", "IReadOnlyList`1", "IReadOnlyCollection`1"] {
                        let definition = system.system_type(&format!("Collections.Generic.{name}"));
                        add(&mut all, &system.instance(&definition, vec![element.clone()]));
                    }
                }
                Shape::Dynamic(_, interfaces) => interfaces.iter().for_each(|one| add(&mut all, one)),
                _ => {
                    if let Some((assembly, row)) = self.place() {
                        for row in assembly.image.interfaces(row) {
                            add(&mut all, &system.row(assembly, assembly.image.link(INTERFACE_IMPL, row, 1), Generics(self.generics(), &[])));
                        }
                    }
                }
            }
            all
        })
    }

    fn members(&self) -> &Members {
        self.members.get_or_init(|| {
            let (Some((assembly, row)), Some(this)) = (self.place(), self.this.upgrade()) else { return Members::default() };
            let (image, system, is_own) = (assembly.image, self.system(), Self::is_own(&self.namespace));
            let first = image.methods(row).start;
            let mut constructors = Vec::new();
            let read = |row: u32| {
                let bits = image.cell(METHOD, row, 2);
                Rc::new_cyclic(|method| Method {
                    this: method.clone(),
                    declaring: this.clone(),
                    assembly: assembly.clone(),
                    row,
                    flags: access(bits) | if bits & 0x10 != 0 { STATIC } else { 0 },
                    name: own_name(is_own, image.text(METHOD, row, 3)),
                    generics: image.generics(METHOD, row).map(|row| system.parameter(assembly, row)).collect(),
                    definition: None,
                    made: RefCell::default(),
                    number: Cell::default(),
                    signature: OnceCell::new(),
                    attributes: OnceCell::new(),
                })
            };
            let all: Vec<Rc<Method>> = image.methods(row).map(read).collect();
            let method = |of: usize, row: u32, part: u32| {
                let found = image.accessor(of, row, part).checked_sub(first)?;
                all.get(found as usize).cloned()
            };
            let properties = image.properties(row).map(|row| {
                Rc::new(Property {
                    declaring: this.clone(),
                    assembly: assembly.clone(),
                    row,
                    name: Cow::Borrowed(image.text(PROPERTY, row, 1)),
                    getter: method(PROPERTY, row, 2),
                    setter: method(PROPERTY, row, 1),
                    signature: OnceCell::new(),
                    attributes: OnceCell::new(),
                })
            });
            let events = image.events(row).map(|row| {
                let name = Cow::Borrowed(image.text(EVENT, row, 1));
                Rc::new(Event { declaring: this.clone(), name, add: method(EVENT, row, 8), remove: method(EVENT, row, 16) })
            });
            let fields = image.fields(row).map(|row| {
                let bits = image.cell(FIELD, row, 0);
                Rc::new(Field {
                    declaring: this.clone(),
                    assembly: assembly.clone(),
                    row,
                    flags: access(bits) | if bits & 0x10 != 0 { STATIC } else { 0 } | if bits & 0x40 != 0 { LITERAL } else { 0 },
                    name: Cow::Borrowed(image.text(FIELD, row, 1)),
                    number: Cell::default(),
                    type_: OnceCell::new(),
                    attributes: OnceCell::new(),
                })
            });
            let (properties, events, fields) = (properties.collect(), events.collect(), fields.collect());
            let mut methods = all;
            methods.retain(|method| {
                if method.name == ".ctor" {
                    constructors.push(Rc::new(Constructor(method.clone())));
                }
                !method.name.starts_with(".c")
            });
            Members { methods, constructors, properties, events, fields }
        })
    }

    /// The code of the numbers of an enumeration.
    fn underlying(&self) -> Option<u8> {
        let (assembly, row) = self.place().filter(|_| self.flags & ENUM != 0)?;
        let image = assembly.image;
        // It is the type of its one field that is not static.
        let field = image.fields(row).find(|field| image.cell(FIELD, *field, 0) & 0x10 == 0)?;
        image.blob(FIELD, field, 2).0.get(1).copied()
    }

    /// Whether a value of another type is one of this type.
    fn takes(&self, from: &ManagedType) -> bool {
        let is_this = |type_: &ManagedType| type_.id == self.id;
        if is_this(from) {
            return true;
        }
        if let Shape::Instance(definition, arguments) = &self.shape {
            if definition.full_name == "System.Nullable`1" {
                return arguments.iter().any(|argument| argument.id == from.id);
            }
        }
        if matches!(from.shape, Shape::Address | Shape::Missing) || matches!(self.shape, Shape::Address | Shape::Missing | Shape::Parameter(..)) {
            return false;
        }
        let above = || std::iter::successors(from.base(), |type_| type_.base());
        if from.all_interfaces().iter().chain(above()).any(|type_| is_this(type_)) || self.full_name == "System.Object" {
            return true;
        }
        // What is left are arrays, and generic types whose parameters vary: that .NET knows.
        let is_asked = match (&self.shape, &from.shape) {
            (Shape::Array(..), Shape::Array(..)) => true,
            (Shape::Instance(definition, _), _) => {
                let is_alike = |type_: &ManagedType| matches!(&type_.shape, Shape::Instance(other, _) if other.id == definition.id);
                (matches!(from.shape, Shape::Array(..)) || definition.varies()) && (is_alike(from) || from.all_interfaces().iter().any(|type_| is_alike(type_)))
            }
            _ => false,
        };
        is_asked && {
            let system = self.system();
            let known = system.taken.borrow().get(&(self.id, from.id)).copied();
            known.unwrap_or_else(|| {
                let answer = is_assignable(self.number(), from.number());
                system.taken.borrow_mut().insert((self.id, from.id), answer);
                answer
            })
        }
    }

    /// Whether a definition has a parameter that is `in` or `out`.
    fn varies(&self) -> bool {
        self.place().is_some_and(|(assembly, row)| assembly.image.generics(TYPE_DEF, row).any(|row| assembly.image.cell(GENERIC_PARAM, row, 1) & 3 != 0))
    }
}

/// The access bits of a member as flags.
fn access(bits: u32) -> i32 {
    match bits & 7 {
        1 => PRIVATE,
        4 | 5 => FAMILY,
        6 => PUBLIC,
        _ => 0,
    }
}

/// The number in a place, which is asked for when there is none yet.
fn asked(place: &Cell<isize>, ask: impl FnOnce() -> isize) -> isize {
    if place.get() == 0 {
        place.set(ask());
    }
    place.get()
}

/// The numbers of types in .NET, if all have one.
fn numbers(types: &[Rc<ManagedType>]) -> Option<Vec<isize>> {
    types.iter().map(|type_| Some(type_.number()).filter(|number| *number != 0)).collect()
}

/// Types of the compiler as those of .NET they are, if all are.
fn managed(types: &[Type]) -> Option<Vec<Rc<ManagedType>>> {
    types.iter().map(|type_| ManagedType::of(&**type_)?.this.upgrade()).collect()
}

fn types(all: &[Rc<ManagedType>]) -> Vec<Type> {
    all.iter().map(|type_| type_.clone() as Type).collect()
}

fn as_type(type_: Option<&Rc<ManagedType>>) -> Option<Type> {
    type_.map(|type_| type_.clone() as Type)
}

impl IXamlType for ManagedType {
    fn id(&self) -> XamlTypeId {
        XamlTypeId::Named(format!("#{}", self.id))
    }
    fn name(&self) -> String {
        self.name.clone()
    }
    fn namespace(&self) -> Option<String> {
        Some(self.namespace.clone())
    }
    fn full_name(&self) -> String {
        let Shape::Instance(_, arguments) = &self.shape else { return self.full_name.clone() };
        let arguments: Vec<String> = arguments.iter().map(|argument| argument.full_name()).collect();
        format!("{}[{}]", self.full_name, arguments.join(","))
    }
    fn is_public(&self) -> bool {
        self.flags & PUBLIC != 0
    }
    fn is_nested_private(&self) -> bool {
        self.flags & NESTED_PRIVATE != 0
    }
    fn assembly(&self) -> Option<Rc<dyn IXamlAssembly>> {
        match &self.shape {
            Shape::Array(element, _) => element.assembly(),
            Shape::Parameter(assembly, _) => Some(assembly.clone()),
            _ => self.place().map(|(assembly, _)| assembly.clone() as Rc<dyn IXamlAssembly>),
        }
    }
    fn properties(&self) -> Vec<Rc<dyn IXamlProperty>> {
        self.members().properties.iter().map(|item| item.clone() as Rc<dyn IXamlProperty>).collect()
    }
    fn events(&self) -> Vec<Rc<dyn IXamlEventInfo>> {
        self.members().events.iter().map(|item| item.clone() as Rc<dyn IXamlEventInfo>).collect()
    }
    fn fields(&self) -> Vec<Rc<dyn IXamlField>> {
        self.members().fields.iter().map(|item| item.clone() as Rc<dyn IXamlField>).collect()
    }
    fn methods(&self) -> Vec<Rc<dyn IXamlMethod>> {
        self.members().methods.iter().map(|item| item.clone() as Rc<dyn IXamlMethod>).collect()
    }
    fn constructors(&self) -> Vec<Rc<dyn IXamlConstructor>> {
        self.members().constructors.iter().map(|item| item.clone() as Rc<dyn IXamlConstructor>).collect()
    }
    fn custom_attributes(&self) -> Vec<Rc<dyn IXamlCustomAttribute>> {
        self.attributes.get_or_init(|| self.place().map_or_else(Vec::new, |(assembly, row)| assembly.told(TYPE_DEF, row))).clone()
    }
    fn generic_arguments(&self) -> Vec<Type> {
        if let Shape::Instance(_, arguments) = &self.shape { types(arguments) } else { Vec::new() }
    }
    fn is_assignable_from(&self, type_: &dyn IXamlType) -> bool {
        if XamlPseudoType::is_null(type_) {
            return !self.is_value_type() || (self as &dyn IXamlType).is_nullable();
        }
        ManagedType::of(type_).is_some_and(|from| self.takes(from))
    }
    fn make_generic_type(&self, arguments: &[Type]) -> XamlResult<Type> {
        let made = self.this.upgrade().zip(managed(arguments)).filter(|(this, given)| this.parameters().len() == given.len());
        // .NET knows whether the arguments are what the type wants.
        made.map(|(this, given)| self.system().instance(&this, given)).filter(|made| made.number() != 0).map(|made| made as Type).ok_or_else(|| {
            let arguments: Vec<String> = arguments.iter().map(|argument| argument.full_name()).collect();
            XamlError::type_system_exception(format!("{} can not be made with [{}]", self.full_name(), arguments.join(", ")))
        })
    }
    fn generic_type_definition(&self) -> Option<Type> {
        if let Shape::Instance(definition, _) = &self.shape { Some(definition.clone()) } else { None }
    }
    fn is_array(&self) -> bool {
        matches!(self.shape, Shape::Array(..))
    }
    fn array_element_type(&self) -> Option<Type> {
        if let Shape::Array(element, _) = &self.shape { Some(element.clone()) } else { None }
    }
    fn make_array_type(&self, dimensions: i32) -> XamlResult<Type> {
        match self.this.upgrade().filter(|_| dimensions > 0) {
            Some(this) => Ok(self.system().array(&this, if dimensions == 1 { 0 } else { dimensions })),
            None => Err(XamlError::argument("An array type needs at least one dimension")),
        }
    }
    fn base_type(&self) -> Option<Type> {
        as_type(self.base())
    }
    fn declaring_type(&self) -> Option<Type> {
        let (assembly, row) = match &self.shape {
            Shape::Parameter(assembly, row) => match assembly.image.link(GENERIC_PARAM, *row, 2) {
                (METHOD, method) => (assembly, assembly.image.type_of_method(method)),
                (_, type_) => (assembly, type_),
            },
            _ => self.place().map(|(assembly, row)| (assembly, assembly.image.outer(row)))?,
        };
        (row != 0).then(|| self.system().definition(assembly, row) as Type)
    }
    fn is_value_type(&self) -> bool {
        self.flags & VALUE != 0
    }
    fn is_enum(&self) -> bool {
        self.flags & ENUM != 0
    }
    fn interfaces(&self) -> Vec<Type> {
        types(self.all_interfaces())
    }
    fn is_interface(&self) -> bool {
        self.flags & INTERFACE != 0
    }
    fn get_enum_underlying_type(&self) -> XamlResult<Type> {
        match self.underlying() {
            Some(code) => Ok(self.system().primitive(code)),
            None => Err(XamlError::invalid_operation(format!("{} is not an enum", self.full_name()))),
        }
    }
    fn generic_parameters(&self) -> Vec<Type> {
        types(self.parameters())
    }
    fn is_function_pointer(&self) -> bool {
        false
    }
    fn equals(&self, other: &dyn IXamlType) -> bool {
        ManagedType::of(other).is_some_and(|other| other.id == self.id)
    }
    fn get_hash_code(&self) -> u64 {
        u64::from(self.id)
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

struct Attribute {
    type_: Rc<ManagedType>,
    assembly: Rc<Assembly>,
    row: u32,
    /// The table and the row of its constructor.
    constructor: (usize, u32),
    values: OnceCell<(Vec<XamlValue>, HashMap<String, XamlValue>)>,
}

/// How the value of an argument of an attribute is written.
enum Form {
    /// A number, by its code.
    Number(u8),
    Text,
    Type,
    /// The value says it itself.
    Any,
    List(Box<Form>),
}

impl Attribute {
    fn values(&self) -> &(Vec<XamlValue>, HashMap<String, XamlValue>) {
        self.values.get_or_init(|| {
            let (image, (table, row)) = (self.assembly.image, self.constructor);
            let mut from = image.blob(ATTRIBUTE, self.row, 2);
            let mut signature = image.blob(table, row, if table == METHOD { 4 } else { 2 });
            // Before the arguments are a number that is always 1, and the kind of the call; the constructor returns nothing.
            from.take(2);
            signature.byte();
            let count = signature.number();
            signature.byte();
            let parameters = (0..count).map(|_| {
                let form = self.form(&mut signature);
                self.value(&form, &mut from)
            });
            let parameters = parameters.collect();
            let named = (0..from.fixed(2)).map(|_| {
                from.byte();
                let form = self.form(&mut from);
                (from.text().unwrap_or_default().to_string(), self.value(&form, &mut from))
            });
            (parameters, named.collect())
        })
    }

    /// The form of a value, from a signature or from the attribute.
    fn form(&self, from: &mut Blob) -> Form {
        let system = self.assembly.system();
        match from.byte() {
            STRING => Form::Text,
            0x50 => Form::Type,
            OBJECT | 0x51 => Form::Any,
            0x1D => Form::List(Box::new(self.form(from))),
            0x55 => Form::Number(self.named(from.text()).and_then(|type_| type_.underlying()).unwrap_or(0x08)),
            code @ 0x11..=0x13 => {
                let type_ = match code {
                    0x13 => self.type_.generics().get(from.number() as usize).cloned(),
                    _ => Some(system.row(&self.assembly, from.type_(), Generics(self.type_.generics(), &[]))),
                };
                let code = type_.as_ref().and_then(|type_| type_.underlying().or_else(|| (0x02..STRING).find(|code| system.primitive(*code).id == type_.id)));
                match (code, type_) {
                    (Some(code), _) => Form::Number(code),
                    (None, Some(type_)) if type_.full_name == "System.String" => Form::Text,
                    _ => Form::Type,
                }
            }
            code => Form::Number(code),
        }
    }

    fn value(&self, form: &Form, from: &mut Blob) -> XamlValue {
        match form {
            Form::Number(code) => constant(*code, from),
            Form::Text => from.text().map_or(XamlValue::Null, |text| XamlValue::String(text.to_string())),
            Form::Type => self.named(from.text()).map_or(XamlValue::Null, |type_| XamlValue::Type(type_)),
            Form::Any => {
                let form = self.form(from);
                self.value(&form, from)
            }
            Form::List(form) => match from.fixed(4) as u32 {
                u32::MAX => XamlValue::Null,
                count => XamlValue::Array((0..count).map_while(|_| (!from.0.is_empty()).then(|| self.value(form, from))).collect()),
            },
        }
    }

    /// The type of a name in an attribute.
    fn named(&self, name: Option<&str>) -> Option<Rc<ManagedType>> {
        let (name, system) = (name?, self.assembly.system());
        system.written(&mut &*name, self.assembly.index).or_else(|| system.numbered(load_type(name)?))
    }
}

/// A number behind its code, or the text of a constant.
fn constant(code: u8, from: &mut Blob) -> XamlValue {
    match code {
        0x02 => XamlValue::Boolean(from.byte() != 0),
        0x03 => XamlValue::Char(char::from_u32(from.fixed(2) as u32).unwrap_or_default()),
        0x04 => XamlValue::SByte(from.byte() as i8),
        0x05 => XamlValue::Byte(from.byte()),
        0x06 => XamlValue::Int16(from.fixed(2) as i16),
        0x07 => XamlValue::UInt16(from.fixed(2) as u16),
        0x08 => XamlValue::Int32(from.fixed(4) as i32),
        0x09 => XamlValue::UInt32(from.fixed(4) as u32),
        0x0A => XamlValue::Int64(from.fixed(8) as i64),
        0x0B => XamlValue::UInt64(from.fixed(8)),
        0x0C => XamlValue::Single(f32::from_bits(from.fixed(4) as u32)),
        0x0D => XamlValue::Double(f64::from_bits(from.fixed(8))),
        STRING => {
            let units: Vec<u16> = from.0.chunks_exact(2).map(|unit| u16::from_le_bytes([unit[0], unit[1]])).collect();
            XamlValue::String(String::from_utf16_lossy(&units))
        }
        _ => XamlValue::Null,
    }
}

impl IXamlCustomAttribute for Attribute {
    fn type_(&self) -> Type {
        self.type_.clone()
    }
    fn parameters(&self) -> Vec<XamlValue> {
        self.values().0.clone()
    }
    fn properties(&self) -> HashMap<String, XamlValue> {
        self.values().1.clone()
    }
    fn equals(&self, other: &dyn IXamlCustomAttribute) -> bool {
        std::ptr::addr_eq(self as *const Self, other.as_any() as *const dyn Any)
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

struct Parameter {
    type_: Rc<ManagedType>,
    assembly: Rc<Assembly>,
    /// Its row, or 0 for one the metadata says nothing about.
    row: u32,
    attributes: OnceCell<Attributes>,
}

impl IXamlParameterInfo for Parameter {
    fn parameter_type(&self) -> Type {
        self.type_.clone()
    }
    fn custom_attributes(&self) -> Vec<Rc<dyn IXamlCustomAttribute>> {
        self.attributes.get_or_init(|| if self.row == 0 { Vec::new() } else { self.assembly.told(PARAM, self.row) }).clone()
    }
}

/// A method of .NET.
pub struct Method {
    this: Weak<Self>,
    declaring: Rc<ManagedType>,
    assembly: Rc<Assembly>,
    row: u32,
    flags: i32,
    name: Cow<'static, str>,
    /// Its own type parameters, or what it has for them.
    generics: Vec<Rc<ManagedType>>,
    /// The generic method it is made of, and the ones that are made of it.
    definition: Option<Rc<Method>>,
    made: RefCell<Vec<Rc<Method>>>,
    number: Cell<isize>,
    signature: OnceCell<(Rc<ManagedType>, Vec<Rc<Parameter>>)>,
    attributes: OnceCell<Attributes>,
}

impl Method {
    /// The number .NET has for it, 0 for none.
    pub fn number(&self) -> isize {
        asked(&self.number, || match &self.definition {
            Some(definition) => numbers(&self.generics).map_or(0, |arguments| {
                let arguments = [boxed(ManagedMember(definition.number())), types_of(arguments)];
                ask_number("System.Reflection.MethodInfo", "MakeGenericMethod", &["System.Type[]"], &arguments)
            }),
            None => resolve(self.declaring.number(), token(METHOD, self.row)),
        })
    }

    pub fn invoke(&self, arguments: &[MarkupValue]) -> Result<MarkupValue, MarkupInvokeError> {
        call(self.number(), arguments)
    }

    /// What it returns, and what it takes.
    fn signature(&self) -> &(Rc<ManagedType>, Vec<Rc<Parameter>>) {
        self.signature.get_or_init(|| {
            let (image, system) = (self.assembly.image, self.declaring.system());
            let mut from = image.blob(METHOD, self.row, 4);
            if from.byte() & 0x10 != 0 {
                from.number();
            }
            let generics = Generics(self.declaring.generics(), &self.generics);
            let count = from.number();
            let returned = system.signature(&self.assembly, &mut from, generics);
            let parameter = |number: u32| {
                let type_ = system.signature(&self.assembly, &mut from, generics);
                Rc::new(Parameter { type_, assembly: self.assembly.clone(), row: image.parameter(self.row, number), attributes: OnceCell::new() })
            };
            (returned, (1..=count).map(parameter).collect())
        })
    }

    /// The method with type arguments.
    pub fn with(&self, arguments: Vec<Rc<ManagedType>>) -> Option<Rc<Self>> {
        let is_same = |made: &&Rc<Self>| made.generics.iter().map(|one| one.id).eq(arguments.iter().map(|one| one.id));
        if let Some(known) = self.made.borrow().iter().find(is_same) {
            return Some(known.clone());
        }
        let made = Rc::new_cyclic(|this| Self {
            this: this.clone(),
            declaring: self.declaring.clone(),
            assembly: self.assembly.clone(),
            row: self.row,
            flags: self.flags,
            name: self.name.clone(),
            generics: arguments,
            definition: self.this.upgrade(),
            made: RefCell::default(),
            number: Cell::default(),
            signature: OnceCell::new(),
            attributes: OnceCell::new(),
        });
        // .NET knows whether the arguments are what the method wants.
        (made.number() != 0).then(|| {
            self.made.borrow_mut().push(made.clone());
            made
        })
    }

    fn is_same(&self, other: &Self) -> bool {
        self.row == other.row
            && self.declaring.id == other.declaring.id
            && self.definition.is_some() == other.definition.is_some()
            && self.generics.iter().map(|one| one.id).eq(other.generics.iter().map(|one| one.id))
    }

    fn parameter(&self, index: usize) -> XamlResult<Rc<dyn IXamlParameterInfo>> {
        match self.signature().1.get(index) {
            Some(parameter) if parameter.custom_attributes().is_empty() => Ok(Rc::new(AnonymousParameterInfo::with_index(parameter.parameter_type(), index))),
            Some(parameter) => Ok(parameter.clone()),
            None => Err(XamlError::internal("ArgumentOutOfRangeException", format!("{} doesn't have a parameter {index}", self.name))),
        }
    }
}

impl IXamlMember for Method {
    fn name(&self) -> String {
        self.name.to_string()
    }
    fn declaring_type(&self) -> Type {
        self.declaring.clone()
    }
}

impl IXamlMethod for Method {
    fn is_public(&self) -> bool {
        self.flags & PUBLIC != 0
    }
    fn is_private(&self) -> bool {
        self.flags & PRIVATE != 0
    }
    fn is_family(&self) -> bool {
        self.flags & FAMILY != 0
    }
    fn is_static(&self) -> bool {
        self.flags & STATIC != 0
    }
    fn contains_generic_parameters(&self) -> bool {
        self.is_generic_method_definition()
    }
    fn is_generic_method(&self) -> bool {
        !self.generics.is_empty()
    }
    fn is_generic_method_definition(&self) -> bool {
        self.definition.is_none() && !self.generics.is_empty()
    }
    fn return_type(&self) -> Type {
        self.signature().0.clone()
    }
    fn parameters(&self) -> Vec<Type> {
        self.signature().1.iter().map(|parameter| parameter.parameter_type()).collect()
    }
    fn make_generic_method(&self, arguments: &[Type]) -> XamlResult<Rc<dyn IXamlMethod>> {
        match managed(arguments).filter(|given| given.len() == self.generics.len()).and_then(|given| self.with(given)) {
            Some(made) => Ok(made),
            None => Err(XamlError::argument(format!("{} can not be made with these {} type arguments", self.name, arguments.len()))),
        }
    }
    fn custom_attributes(&self) -> Vec<Rc<dyn IXamlCustomAttribute>> {
        self.attributes.get_or_init(|| self.assembly.told(METHOD, self.row)).clone()
    }
    fn get_parameter_info(&self, index: usize) -> XamlResult<Rc<dyn IXamlParameterInfo>> {
        self.parameter(index)
    }
    fn generic_parameters(&self) -> Vec<Type> {
        if self.is_generic_method_definition() { types(&self.generics) } else { Vec::new() }
    }
    fn generic_arguments(&self) -> Vec<Type> {
        types(&self.generics)
    }
    fn equals(&self, other: &dyn IXamlMethod) -> bool {
        other.as_any().downcast_ref::<Self>().is_some_and(|other| self.is_same(other))
    }
    fn get_hash_code(&self) -> u64 {
        u64::from(self.declaring.id) << 32 | u64::from(self.row)
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// A constructor of .NET.
pub struct Constructor(Rc<Method>);

impl Constructor {
    pub fn invoke(&self, arguments: &[MarkupValue]) -> Result<MarkupValue, MarkupInvokeError> {
        self.0.invoke(arguments)
    }
}

impl IXamlMember for Constructor {
    fn name(&self) -> String {
        ".ctor".to_string()
    }
    fn declaring_type(&self) -> Type {
        self.0.declaring_type()
    }
}

impl IXamlConstructor for Constructor {
    fn is_public(&self) -> bool {
        self.0.is_public()
    }
    fn is_static(&self) -> bool {
        self.0.is_static()
    }
    fn parameters(&self) -> Vec<Type> {
        IXamlMethod::parameters(&*self.0)
    }
    fn get_parameter_info(&self, index: usize) -> XamlResult<Rc<dyn IXamlParameterInfo>> {
        self.0.parameter(index)
    }
    fn equals(&self, other: &dyn IXamlConstructor) -> bool {
        other.as_any().downcast_ref::<Self>().is_some_and(|other| self.0.is_same(&other.0))
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

struct Property {
    declaring: Rc<ManagedType>,
    assembly: Rc<Assembly>,
    row: u32,
    name: Cow<'static, str>,
    getter: Option<Rc<Method>>,
    setter: Option<Rc<Method>>,
    signature: OnceCell<(Rc<ManagedType>, Vec<Rc<ManagedType>>)>,
    attributes: OnceCell<Attributes>,
}

impl Property {
    /// Its type, and those of the arguments of an indexer.
    fn signature(&self) -> &(Rc<ManagedType>, Vec<Rc<ManagedType>>) {
        self.signature.get_or_init(|| {
            let mut from = self.assembly.image.blob(PROPERTY, self.row, 2);
            from.byte();
            let count = from.number();
            let system = self.declaring.system();
            let mut next = || system.signature(&self.assembly, &mut from, Generics(self.declaring.generics(), &[]));
            (next(), (0..count).map(|_| next()).collect())
        })
    }
}

impl IXamlMember for Property {
    fn name(&self) -> String {
        self.name.to_string()
    }
    fn declaring_type(&self) -> Type {
        self.declaring.clone()
    }
}

impl IXamlProperty for Property {
    fn property_type(&self) -> Type {
        self.signature().0.clone()
    }
    fn setter(&self) -> Option<Rc<dyn IXamlMethod>> {
        self.setter.clone().map(|method| method as Rc<dyn IXamlMethod>)
    }
    fn getter(&self) -> Option<Rc<dyn IXamlMethod>> {
        self.getter.clone().map(|method| method as Rc<dyn IXamlMethod>)
    }
    fn custom_attributes(&self) -> Vec<Rc<dyn IXamlCustomAttribute>> {
        self.attributes.get_or_init(|| self.assembly.told(PROPERTY, self.row)).clone()
    }
    fn indexer_parameters(&self) -> Vec<Type> {
        types(&self.signature().1)
    }
    fn equals(&self, other: &dyn IXamlProperty) -> bool {
        other.as_any().downcast_ref::<Self>().is_some_and(|other| other.declaring.id == self.declaring.id && other.row == self.row)
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

struct Event {
    declaring: Rc<ManagedType>,
    name: Cow<'static, str>,
    add: Option<Rc<Method>>,
    remove: Option<Rc<Method>>,
}

impl IXamlMember for Event {
    fn name(&self) -> String {
        self.name.to_string()
    }
    fn declaring_type(&self) -> Type {
        self.declaring.clone()
    }
}

impl IXamlEventInfo for Event {
    fn add(&self) -> Option<Rc<dyn IXamlMethod>> {
        self.add.clone().map(|method| method as Rc<dyn IXamlMethod>)
    }
    fn remove(&self) -> Option<Rc<dyn IXamlMethod>> {
        self.remove.clone().map(|method| method as Rc<dyn IXamlMethod>)
    }
    fn equals(&self, other: &dyn IXamlEventInfo) -> bool {
        other.as_any().downcast_ref::<Self>().is_some_and(|other| other.declaring.id == self.declaring.id && other.name == self.name)
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// A field of .NET.
pub struct Field {
    declaring: Rc<ManagedType>,
    assembly: Rc<Assembly>,
    row: u32,
    flags: i32,
    name: Cow<'static, str>,
    number: Cell<isize>,
    type_: OnceCell<Rc<ManagedType>>,
    attributes: OnceCell<Attributes>,
}

impl Field {
    /// The number .NET has for it, 0 for none.
    pub fn number(&self) -> isize {
        asked(&self.number, || resolve(self.declaring.number(), token(FIELD, self.row)))
    }

    /// The value of a static field.
    pub fn get(&self) -> Result<MarkupValue, MarkupInvokeError> {
        call(self.number(), &[])
    }
}

impl IXamlMember for Field {
    fn name(&self) -> String {
        self.name.to_string()
    }
    fn declaring_type(&self) -> Type {
        self.declaring.clone()
    }
}

impl IXamlField for Field {
    fn field_type(&self) -> Type {
        let read = || {
            let mut from = self.assembly.image.blob(FIELD, self.row, 2);
            from.byte();
            self.declaring.system().signature(&self.assembly, &mut from, Generics(self.declaring.generics(), &[]))
        };
        self.type_.get_or_init(read).clone()
    }
    fn is_public(&self) -> bool {
        self.flags & PUBLIC != 0
    }
    fn is_static(&self) -> bool {
        self.flags & STATIC != 0
    }
    fn is_literal(&self) -> bool {
        self.flags & LITERAL != 0
    }
    fn get_literal_value(&self) -> XamlResult<XamlValue> {
        if !self.is_literal() {
            return Err(XamlError::invalid_operation(format!("Field {} is not a literal", self.name)));
        }
        let (image, row) = (self.assembly.image, self.assembly.image.constant(self.row));
        Ok(constant(image.cell(CONSTANT, row, 0) as u8, &mut image.blob(CONSTANT, row, 2)))
    }
    fn custom_attributes(&self) -> Vec<Rc<dyn IXamlCustomAttribute>> {
        self.attributes.get_or_init(|| self.assembly.told(FIELD, self.row)).clone()
    }
    fn equals(&self, other: &dyn IXamlField) -> bool {
        other.as_any().downcast_ref::<Self>().is_some_and(|other| other.declaring.id == self.declaring.id && other.row == self.row)
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}
