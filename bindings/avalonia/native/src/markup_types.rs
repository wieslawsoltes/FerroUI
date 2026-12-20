//! The types of .NET as a type system of the markup compiler.
//!
//! .NET numbers its types and members and describes each once, as bytes, when somebody asks for it
//! ([`crate::managed_markup`]). The compiler knows the types of the framework by the names they have in
//! FerroUI (`FerroUI.FerroProperty`), .NET by those of Avalonia (`Avalonia.AvaloniaProperty`): the names are
//! exchanged here and nowhere else.

use crate::managed_markup::{call, describe, find_type, instantiate, is_assignable, ASSEMBLIES, GENERIC_METHOD, GENERIC_TYPE, ARRAY_TYPE, MEMBERS, METHOD, SHELL};
use ferroui_base::metadata::{MarkupInvokeError, MarkupValue, FERRO_XML_NAMESPACE};
use std::any::Any;
use std::cell::{OnceCell, RefCell};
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

/// Reads what .NET wrote: numbers of 32 bits and texts behind their length.
struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn bytes(&mut self, count: usize) -> &[u8] {
        let (head, rest) = self.0.split_at(count.min(self.0.len()));
        self.0 = rest;
        head
    }
    fn number(&mut self) -> i32 {
        self.bytes(4).try_into().map_or(0, i32::from_le_bytes)
    }
    fn long(&mut self) -> i64 {
        self.bytes(8).try_into().map_or(0, i64::from_le_bytes)
    }
    fn text(&mut self) -> String {
        let length = usize::try_from(self.number()).unwrap_or_default();
        String::from_utf8_lossy(self.bytes(length)).into_owned()
    }
    fn list<T>(&mut self, read: impl Fn(&mut Self) -> T) -> Vec<T> {
        (0..self.number()).map(|_| read(self)).collect()
    }
    fn numbers(&mut self) -> Vec<i32> {
        self.list(Self::number)
    }
    /// A constant: its `TypeCode`, or 100 for a type and 101 for an array, and its value.
    fn constant(&mut self, system: &ManagedTypes) -> XamlValue {
        match self.number() {
            3 => XamlValue::Boolean(self.long() != 0),
            4 => XamlValue::Char(u32::try_from(self.long()).ok().and_then(char::from_u32).unwrap_or_default()),
            5 => XamlValue::SByte(self.long() as i8),
            6 => XamlValue::Byte(self.long() as u8),
            7 => XamlValue::Int16(self.long() as i16),
            8 => XamlValue::UInt16(self.long() as u16),
            9 => XamlValue::Int32(self.long() as i32),
            10 => XamlValue::UInt32(self.long() as u32),
            11 => XamlValue::Int64(self.long()),
            12 => XamlValue::UInt64(self.long() as u64),
            13 => XamlValue::Single(f64::from_bits(self.long() as u64) as f32),
            14 => XamlValue::Double(f64::from_bits(self.long() as u64)),
            18 => XamlValue::String(self.text()),
            100 => XamlValue::Type(system.get(self.number())),
            101 => XamlValue::Array(self.list(|reader| reader.constant(system))),
            _ => XamlValue::Null,
        }
    }
    fn attributes(&mut self, system: &ManagedTypes) -> Vec<Rc<dyn IXamlCustomAttribute>> {
        self.list(|reader| {
            Rc::new(Attribute {
                system: system.this.clone(),
                id: reader.number(),
                parameters: reader.list(|reader| reader.constant(system)),
                properties: reader.list(|reader| (reader.text(), reader.constant(system))),
            }) as Rc<dyn IXamlCustomAttribute>
        })
    }
}

/// The types of .NET.
pub struct ManagedTypes {
    this: Weak<Self>,
    types: RefCell<HashMap<i32, Rc<ManagedType>>>,
    /// The numbers of the types by their names; 0 for a name that is none, until another assembly is there.
    names: RefCell<HashMap<String, i32>>,
    assemblies: RefCell<Vec<Rc<Assembly>>>,
    assignable: RefCell<HashMap<(i32, i32), bool>>,
    well_known: OnceCell<Rc<XamlTypeWellKnownTypes>>,
}

impl ManagedTypes {
    pub fn new() -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            this: this.clone(),
            types: RefCell::default(),
            names: RefCell::default(),
            assemblies: RefCell::default(),
            assignable: RefCell::default(),
            well_known: OnceCell::new(),
        })
    }

    fn rc(&self) -> Rc<Self> {
        self.this.upgrade().expect("the type system is used through its handle")
    }

    /// The type with a number.
    pub fn get(&self, id: i32) -> Type {
        match self.managed(id) {
            Some(found) => found,
            None => XamlPseudoType::unknown(),
        }
    }

    fn managed(&self, id: i32) -> Option<Rc<ManagedType>> {
        if id <= 0 {
            return None;
        }
        if let Some(found) = self.types.borrow().get(&id) {
            return Some(found.clone());
        }
        let bytes = describe(id, SHELL);
        let mut reader = Reader(&bytes);
        let flags = reader.number();
        let (namespace, name, full_name) = (reader.text(), reader.text(), reader.text());
        let is_own = namespace == "Avalonia" || namespace.starts_with("Avalonia.");
        let own = |name: String| if is_own { ferro_name(&name) } else { name };
        let type_ = Rc::new(ManagedType {
            system: self.this.clone(),
            id,
            flags,
            namespace: own(namespace),
            name: own(name),
            full_name: own(full_name),
            assembly: reader.number(),
            declaring: reader.number(),
            definition: reader.number(),
            element: reader.number(),
            underlying: reader.number(),
            arguments: reader.numbers(),
            parameters: reader.numbers(),
            members: OnceCell::new(),
        });
        self.types.borrow_mut().insert(id, type_.clone());
        Some(type_)
    }

    /// The number of a type by its name in FerroUI or in .NET, 0 for none.
    fn find(&self, name: &str, assembly: i32) -> i32 {
        let key = format!("{assembly}:{name}");
        if let Some(known) = self.names.borrow().get(&key) {
            return *known;
        }
        let mut id = if name.contains("Ferro") { find_type(&net_name(name), assembly) } else { 0 };
        if id == 0 {
            id = find_type(name, assembly);
        }
        self.names.borrow_mut().insert(key, id);
        id
    }

    /// The assemblies that are loaded by now.
    fn loaded(&self) -> Vec<Rc<Assembly>> {
        let known = self.assemblies.borrow().len();
        let bytes = describe(known as i32, ASSEMBLIES);
        let mut reader = Reader(&bytes);
        let more = reader.number();
        if more > 0 {
            // One of them can have a type that was not there before.
            self.names.borrow_mut().retain(|_, id| *id != 0);
        }
        for index in 0..more {
            let name = reader.text();
            let namespaces = reader.list(|reader| (reader.text().replace(NET_XML_NAMESPACE, FERRO_XML_NAMESPACE), ferro_name(&reader.text())));
            self.assemblies.borrow_mut().push(Rc::new(Assembly { system: self.this.clone(), index: known as i32 + index, name, namespaces }));
        }
        self.assemblies.borrow().clone()
    }

    fn method(&self, reader: &mut Reader<'_>) -> Rc<Method> {
        let (id, flags, name) = (reader.number(), reader.number(), reader.text());
        let (declaring, returned) = (reader.number(), reader.number());
        let is_own = self.managed(declaring).is_some_and(|type_| ManagedType::is_own(&type_.namespace));
        Rc::new(Method {
            system: self.rc(),
            id,
            flags,
            name: if is_own { ferro_name(&name) } else { name },
            declaring,
            returned,
            parameters: reader.list(|reader| Parameter { system: self.rc(), id: reader.number(), attributes: reader.attributes(self) }),
            generics: reader.numbers(),
            attributes: reader.attributes(self),
        })
    }
}

impl IXamlTypeSystem for ManagedTypes {
    fn assemblies(&self) -> Vec<Rc<dyn IXamlAssembly>> {
        self.loaded().into_iter().map(|assembly| assembly as Rc<dyn IXamlAssembly>).collect()
    }
    fn well_known_types(&self) -> Rc<XamlTypeWellKnownTypes> {
        self.well_known
            .get_or_init(|| match XamlTypeWellKnownTypes::new(self) {
                Ok(types) => Rc::new(types),
                Err(error) => panic!("a type of the runtime library is missing: {error}"),
            })
            .clone()
    }
    fn find_assembly(&self, name: &str) -> Option<Rc<dyn IXamlAssembly>> {
        let net = net_name(name);
        self.loaded()
            .into_iter()
            .find(|assembly| assembly.name.eq_ignore_ascii_case(name) || assembly.name.eq_ignore_ascii_case(&net))
            .map(|assembly| assembly as Rc<dyn IXamlAssembly>)
    }
    fn find_type(&self, name: &str) -> Option<Type> {
        self.managed(self.find(name, -1)).map(|found| found as Type)
    }
    fn find_type_in_assembly(&self, name: &str, assembly: &str) -> Option<Type> {
        self.find_assembly(assembly)?.find_type(name)
    }
}

struct Assembly {
    system: Weak<ManagedTypes>,
    index: i32,
    name: String,
    /// The XML namespaces it defines, each with a namespace of it.
    namespaces: Vec<(String, String)>,
}

impl IXamlAssembly for Assembly {
    fn name(&self) -> String {
        self.name.clone()
    }
    fn custom_attributes(&self) -> Vec<Rc<dyn IXamlCustomAttribute>> {
        let Some(system) = self.system.upgrade().filter(|_| !self.namespaces.is_empty()) else { return Vec::new() };
        let id = system.find("FerroUI.Metadata.XmlnsDefinitionAttribute", -1);
        let attribute = |(xml, namespace): &(String, String)| {
            Rc::new(Attribute {
                system: self.system.clone(),
                id,
                parameters: vec![XamlValue::String(xml.clone()), XamlValue::String(namespace.clone())],
                properties: Vec::new(),
            }) as Rc<dyn IXamlCustomAttribute>
        };
        self.namespaces.iter().map(attribute).collect()
    }
    fn find_type(&self, full_name: &str) -> Option<Type> {
        let system = self.system.upgrade()?;
        let id = system.find(full_name, self.index);
        system.managed(id).map(|found| found as Type)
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
const GENERIC_DEFINITION: i32 = 256;
const LITERAL: i32 = 512;

/// A type of .NET.
pub struct ManagedType {
    system: Weak<ManagedTypes>,
    pub id: i32,
    flags: i32,
    namespace: String,
    name: String,
    full_name: String,
    assembly: i32,
    declaring: i32,
    definition: i32,
    element: i32,
    underlying: i32,
    arguments: Vec<i32>,
    parameters: Vec<i32>,
    members: OnceCell<Members>,
}

struct Members {
    base: i32,
    interfaces: Vec<i32>,
    attributes: Vec<Rc<dyn IXamlCustomAttribute>>,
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

    fn system(&self) -> Rc<ManagedTypes> {
        self.system.upgrade().expect("the types live as long as their system")
    }

    fn types(&self, ids: &[i32]) -> Vec<Type> {
        let system = self.system();
        ids.iter().map(|id| system.get(*id)).collect()
    }

    fn members(&self) -> &Members {
        self.members.get_or_init(|| {
            let bytes = describe(self.id, MEMBERS);
            let system = self.system();
            let mut reader = Reader(&bytes);
            let (base, interfaces, attributes) = (reader.number(), reader.numbers(), reader.attributes(&system));
            let methods = reader.list(|reader| system.method(reader));
            let method = |index: i32| usize::try_from(index).ok().and_then(|index| methods.get(index).cloned());
            let constructors = reader.list(|reader| Rc::new(Constructor(system.method(reader))));
            let properties = reader.list(|reader| {
                Rc::new(Property {
                    system: system.clone(),
                    declaring: self.id,
                    name: reader.text(),
                    type_: reader.number(),
                    getter: method(reader.number()),
                    setter: method(reader.number()),
                    indexer: reader.numbers(),
                    attributes: reader.attributes(&system),
                })
            });
            let events = reader.list(|reader| {
                Rc::new(Event {
                    system: system.clone(),
                    declaring: self.id,
                    name: reader.text(),
                    add: method(reader.number()),
                    remove: method(reader.number()),
                })
            });
            let fields = reader.list(|reader| {
                Rc::new(Field {
                    system: system.clone(),
                    declaring: self.id,
                    id: reader.number(),
                    flags: reader.number(),
                    name: reader.text(),
                    type_: reader.number(),
                    literal: reader.constant(&system),
                    attributes: reader.attributes(&system),
                })
            });
            Members { base, interfaces, attributes, methods, constructors, properties, events, fields }
        })
    }

    fn is_own(namespace: &str) -> bool {
        namespace == "FerroUI" || namespace.starts_with("FerroUI.")
    }
}

fn instance(system: &Rc<ManagedTypes>, id: i32, kind: i32, arguments: &[Type]) -> XamlResult<i32> {
    let ids: Vec<i32> = arguments.iter().filter_map(|argument| ManagedType::of(&**argument)).map(|argument| argument.id).collect();
    match if ids.len() == arguments.len() { instantiate(id, kind, &ids) } else { 0 } {
        0 => Err(XamlError::type_system_exception(format!(
            "{} can not be made with [{}]",
            system.get(id).full_name(),
            arguments.iter().map(|argument| argument.full_name()).collect::<Vec<_>>().join(", ")
        ))),
        made => Ok(made),
    }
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
        if self.arguments.is_empty() {
            return self.full_name.clone();
        }
        let arguments: Vec<String> = self.types(&self.arguments).iter().map(|argument| argument.full_name()).collect();
        format!("{}[{}]", self.full_name, arguments.join(","))
    }
    fn is_public(&self) -> bool {
        self.flags & PUBLIC != 0
    }
    fn is_nested_private(&self) -> bool {
        self.flags & NESTED_PRIVATE != 0
    }
    fn assembly(&self) -> Option<Rc<dyn IXamlAssembly>> {
        let index = usize::try_from(self.assembly).ok()?;
        let system = self.system();
        let known = system.assemblies.borrow().get(index).cloned();
        known.or_else(|| system.loaded().get(index).cloned()).map(|assembly| assembly as Rc<dyn IXamlAssembly>)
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
        self.members().attributes.clone()
    }
    fn generic_arguments(&self) -> Vec<Type> {
        self.types(&self.arguments)
    }
    fn is_assignable_from(&self, type_: &dyn IXamlType) -> bool {
        if XamlPseudoType::is_null(type_) {
            return !self.is_value_type() || (self as &dyn IXamlType).is_nullable();
        }
        let Some(from) = ManagedType::of(type_) else { return false };
        if from.id == self.id {
            return true;
        }
        let system = self.system();
        let known = system.assignable.borrow().get(&(self.id, from.id)).copied();
        known.unwrap_or_else(|| {
            let answer = is_assignable(self.id, from.id);
            system.assignable.borrow_mut().insert((self.id, from.id), answer);
            answer
        })
    }
    fn make_generic_type(&self, arguments: &[Type]) -> XamlResult<Type> {
        let system = self.system();
        instance(&system, self.id, GENERIC_TYPE, arguments).map(|id| system.get(id))
    }
    fn generic_type_definition(&self) -> Option<Type> {
        self.system().managed(self.definition).map(|definition| definition as Type)
    }
    fn is_array(&self) -> bool {
        self.element != 0
    }
    fn array_element_type(&self) -> Option<Type> {
        self.system().managed(self.element).map(|element| element as Type)
    }
    fn make_array_type(&self, dimensions: i32) -> XamlResult<Type> {
        match instantiate(self.id, ARRAY_TYPE, &[dimensions]) {
            0 => Err(XamlError::argument("An array type needs at least one dimension")),
            id => Ok(self.system().get(id)),
        }
    }
    fn base_type(&self) -> Option<Type> {
        self.system().managed(self.members().base).map(|base| base as Type)
    }
    fn declaring_type(&self) -> Option<Type> {
        self.system().managed(self.declaring).map(|declaring| declaring as Type)
    }
    fn is_value_type(&self) -> bool {
        self.flags & VALUE != 0
    }
    fn is_enum(&self) -> bool {
        self.flags & ENUM != 0
    }
    fn interfaces(&self) -> Vec<Type> {
        self.types(&self.members().interfaces)
    }
    fn is_interface(&self) -> bool {
        self.flags & INTERFACE != 0
    }
    fn get_enum_underlying_type(&self) -> XamlResult<Type> {
        match self.system().managed(self.underlying) {
            Some(underlying) => Ok(underlying),
            None => Err(XamlError::invalid_operation(format!("{} is not an enum", self.full_name()))),
        }
    }
    fn generic_parameters(&self) -> Vec<Type> {
        self.types(&self.parameters)
    }
    fn is_function_pointer(&self) -> bool {
        false
    }
    fn equals(&self, other: &dyn IXamlType) -> bool {
        ManagedType::of(other).is_some_and(|other| other.id == self.id)
    }
    fn get_hash_code(&self) -> u64 {
        self.id as u64
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

struct Attribute {
    system: Weak<ManagedTypes>,
    id: i32,
    parameters: Vec<XamlValue>,
    properties: Vec<(String, XamlValue)>,
}

impl IXamlCustomAttribute for Attribute {
    fn type_(&self) -> Type {
        self.system.upgrade().map_or_else(XamlPseudoType::unknown, |system| system.get(self.id))
    }
    fn parameters(&self) -> Vec<XamlValue> {
        self.parameters.clone()
    }
    fn properties(&self) -> HashMap<String, XamlValue> {
        self.properties.iter().cloned().collect()
    }
    fn equals(&self, other: &dyn IXamlCustomAttribute) -> bool {
        std::ptr::addr_eq(self as *const Self, other.as_any() as *const dyn Any)
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

#[derive(Clone)]
struct Parameter {
    system: Rc<ManagedTypes>,
    id: i32,
    attributes: Vec<Rc<dyn IXamlCustomAttribute>>,
}

impl IXamlParameterInfo for Parameter {
    fn parameter_type(&self) -> Type {
        self.system.get(self.id)
    }
    fn custom_attributes(&self) -> Vec<Rc<dyn IXamlCustomAttribute>> {
        self.attributes.clone()
    }
}

/// A method of .NET.
pub struct Method {
    system: Rc<ManagedTypes>,
    pub id: i32,
    flags: i32,
    name: String,
    declaring: i32,
    returned: i32,
    parameters: Vec<Parameter>,
    generics: Vec<i32>,
    attributes: Vec<Rc<dyn IXamlCustomAttribute>>,
}

impl Method {
    pub fn invoke(&self, arguments: &[MarkupValue]) -> Result<MarkupValue, MarkupInvokeError> {
        call(self.id, arguments)
    }
    fn parameter(&self, index: usize) -> XamlResult<Rc<dyn IXamlParameterInfo>> {
        match self.parameters.get(index) {
            Some(parameter) if parameter.attributes.is_empty() => {
                Ok(Rc::new(AnonymousParameterInfo::with_index(parameter.parameter_type(), index)))
            }
            Some(parameter) => Ok(Rc::new(parameter.clone())),
            None => Err(XamlError::internal("ArgumentOutOfRangeException", format!("{} doesn't have a parameter {index}", self.name))),
        }
    }
}

impl IXamlMember for Method {
    fn name(&self) -> String {
        self.name.clone()
    }
    fn declaring_type(&self) -> Type {
        self.system.get(self.declaring)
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
        self.flags & GENERIC_DEFINITION != 0
    }
    fn is_generic_method(&self) -> bool {
        !self.generics.is_empty()
    }
    fn is_generic_method_definition(&self) -> bool {
        self.flags & GENERIC_DEFINITION != 0
    }
    fn return_type(&self) -> Type {
        self.system.get(self.returned)
    }
    fn parameters(&self) -> Vec<Type> {
        self.parameters.iter().map(IXamlParameterInfo::parameter_type).collect()
    }
    fn make_generic_method(&self, arguments: &[Type]) -> XamlResult<Rc<dyn IXamlMethod>> {
        let ids: Vec<i32> = arguments.iter().filter_map(|argument| ManagedType::of(&**argument)).map(|argument| argument.id).collect();
        match if ids.len() == arguments.len() { instantiate(self.id, GENERIC_METHOD, &ids) } else { 0 } {
            0 => Err(XamlError::argument(format!("{} can not be made with these {} type arguments", self.name, arguments.len()))),
            id => Ok(self.system.method(&mut Reader(&describe(id, METHOD)))),
        }
    }
    fn custom_attributes(&self) -> Vec<Rc<dyn IXamlCustomAttribute>> {
        self.attributes.clone()
    }
    fn get_parameter_info(&self, index: usize) -> XamlResult<Rc<dyn IXamlParameterInfo>> {
        self.parameter(index)
    }
    fn generic_parameters(&self) -> Vec<Type> {
        if self.is_generic_method_definition() { self.generics.iter().map(|id| self.system.get(*id)).collect() } else { Vec::new() }
    }
    fn generic_arguments(&self) -> Vec<Type> {
        self.generics.iter().map(|id| self.system.get(*id)).collect()
    }
    fn equals(&self, other: &dyn IXamlMethod) -> bool {
        other.as_any().downcast_ref::<Self>().is_some_and(|other| other.id == self.id)
    }
    fn get_hash_code(&self) -> u64 {
        self.id as u64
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
        other.as_any().downcast_ref::<Self>().is_some_and(|other| other.0.id == self.0.id)
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

struct Property {
    system: Rc<ManagedTypes>,
    declaring: i32,
    name: String,
    type_: i32,
    getter: Option<Rc<Method>>,
    setter: Option<Rc<Method>>,
    indexer: Vec<i32>,
    attributes: Vec<Rc<dyn IXamlCustomAttribute>>,
}

impl IXamlMember for Property {
    fn name(&self) -> String {
        self.name.clone()
    }
    fn declaring_type(&self) -> Type {
        self.system.get(self.declaring)
    }
}

impl IXamlProperty for Property {
    fn property_type(&self) -> Type {
        self.system.get(self.type_)
    }
    fn setter(&self) -> Option<Rc<dyn IXamlMethod>> {
        self.setter.clone().map(|method| method as Rc<dyn IXamlMethod>)
    }
    fn getter(&self) -> Option<Rc<dyn IXamlMethod>> {
        self.getter.clone().map(|method| method as Rc<dyn IXamlMethod>)
    }
    fn custom_attributes(&self) -> Vec<Rc<dyn IXamlCustomAttribute>> {
        self.attributes.clone()
    }
    fn indexer_parameters(&self) -> Vec<Type> {
        self.indexer.iter().map(|id| self.system.get(*id)).collect()
    }
    fn equals(&self, other: &dyn IXamlProperty) -> bool {
        other.as_any().downcast_ref::<Self>().is_some_and(|other| {
            other.declaring == self.declaring && other.name == self.name && other.indexer == self.indexer
        })
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

struct Event {
    system: Rc<ManagedTypes>,
    declaring: i32,
    name: String,
    add: Option<Rc<Method>>,
    remove: Option<Rc<Method>>,
}

impl IXamlMember for Event {
    fn name(&self) -> String {
        self.name.clone()
    }
    fn declaring_type(&self) -> Type {
        self.system.get(self.declaring)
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
        other.as_any().downcast_ref::<Self>().is_some_and(|other| other.declaring == self.declaring && other.name == self.name)
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// A field of .NET.
pub struct Field {
    system: Rc<ManagedTypes>,
    declaring: i32,
    id: i32,
    flags: i32,
    name: String,
    type_: i32,
    literal: XamlValue,
    attributes: Vec<Rc<dyn IXamlCustomAttribute>>,
}

impl Field {
    /// The value of a static field.
    pub fn get(&self) -> Result<MarkupValue, MarkupInvokeError> {
        call(self.id, &[])
    }
}

impl IXamlMember for Field {
    fn name(&self) -> String {
        self.name.clone()
    }
    fn declaring_type(&self) -> Type {
        self.system.get(self.declaring)
    }
}

impl IXamlField for Field {
    fn field_type(&self) -> Type {
        self.system.get(self.type_)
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
        if self.is_literal() { Ok(self.literal.clone()) } else { Err(XamlError::invalid_operation(format!("Field {} is not a literal", self.name))) }
    }
    fn custom_attributes(&self) -> Vec<Rc<dyn IXamlCustomAttribute>> {
        self.attributes.clone()
    }
    fn equals(&self, other: &dyn IXamlField) -> bool {
        other.as_any().downcast_ref::<Self>().is_some_and(|other| other.id == self.id)
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}
