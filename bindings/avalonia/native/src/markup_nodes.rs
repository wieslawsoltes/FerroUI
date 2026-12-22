//! The nodes of the framework language over the types of .NET: what the code of the markup compiler of .NET does for
//! each, as calls of members of .NET. The nodes of the language itself are the interpreter's.

use crate::managed_markup::{
    ask, boxed, calling, content, delegate, parameter, same, service, type_named, types_of, Build, ManagedEnum, ManagedList, ManagedMember, ManagedServices, THROWN,
};
use crate::markup_types::{Constructor, Field, ManagedType, Method};
use ferroui_base::metadata::{from_markup_value, IServiceProvider, MarkupValue};
use ferroui_base::BoxedValue;
use ferroui_markup_xaml_loader::back_end::numeric_constant;
use ferroui_markup_xaml_loader::compiler_extensions::ast_nodes::*;
use ferroui_markup_xaml_loader::compiler_extensions::group_transformers::NewServiceProviderNode;
use ferroui_markup_xaml_loader::compiler_extensions::transformers::*;
use ferroui_markup_xaml_loader::compiler_extensions::*;
use ferroui_markup_xaml_loader::runtime::foreign::ForeignBackEnd;
use ferroui_markup_xaml_loader::runtime::framework::FrameworkMethodEvaluator;
use ferroui_markup_xaml_loader::runtime::interpreter::*;
use ferroui_markup_xaml::xaml_il::runtime::IXamlIlContextServices;
use std::any::{Any, TypeId};
use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use xamlx::ast::*;
use xamlx::exceptions::{XamlError, XamlResult};
use xamlx::type_system::{IXamlConstructor, IXamlField, IXamlMethod, IXamlProperty, IXamlType};

type Type = Rc<dyn IXamlType>;
type Node = Rc<dyn IXamlAstNode>;
type ValueNode = Rc<dyn IXamlAstValueNode>;
type Context<'a> = EvalContext<'a>;

fn type_value(context: &Context<'_>, type_: &Type) -> MarkupValue {
    Some(context.type_system().type_value(type_))
}

/// A number as a member of an enumeration.
fn member_of(type_: &Type, value: i64) -> MarkupValue {
    boxed(ManagedEnum { type_id: ManagedType::number_of(&**type_), value })
}

/// A method as a value for .NET.
fn method_value(method: Option<&Rc<dyn IXamlMethod>>) -> MarkupValue {
    method.and_then(|method| method.as_any().downcast_ref::<Method>()).and_then(|method| boxed(ManagedMember(method.number())))
}

fn thrown(message: String, line: &dyn IXamlLineInfo) -> XamlError {
    runtime_error(THROWN, message, line)
}

/// A position for what has none.
struct Nowhere;

impl IXamlLineInfo for Nowhere {
    fn line(&self) -> i32 {
        0
    }
    fn position(&self) -> i32 {
        0
    }
    fn set_line(&self, _value: i32) {}
    fn set_position(&self, _value: i32) {}
}

fn own(node: &ValueNode, context: &mut Context<'_>) -> XamlResult<MarkupValue> {
    let type_ = node.type_().get_clr_type()?;
    context.evaluate(&node.as_node(), Some(&type_))
}

fn as_type(node: &ValueNode, context: &mut Context<'_>, type_: &Type) -> XamlResult<MarkupValue> {
    context.evaluate(&node.as_node(), Some(type_))
}

/// The value of a static field.
fn load(field: &Rc<dyn IXamlField>, line: &dyn IXamlLineInfo) -> XamlResult<MarkupValue> {
    match field.as_any().downcast_ref::<Field>() {
        Some(field) => field.get().map_err(|error| thrown(error.to_string(), line)),
        None => constant_value(&field.field_type(), &field.get_literal_value()?, line),
    }
}

fn array(element: &Type, items: Vec<MarkupValue>) -> XamlResult<MarkupValue> {
    same(boxed(ManagedList(ManagedType::number_of(&**element), items)))
}

/// The class of .NET whose objects are methods as the delegates of a path call them.
const MARKUP_MEMBER: &str = "Avalonia.Markup.Xaml.XamlIl.Runtime.MarkupMember";
const PROPERTY_INFO: &str = "Avalonia.Data.Core.ClrPropertyInfo";

/// A delegate of a type that calls a method, with what this always gives it, by the member of [`MARKUP_MEMBER`] that takes as many values.
fn call_of(method: MarkupValue, always: &[MarkupValue], type_: &dyn IXamlType, name: &'static str, count: usize) -> XamlResult<MarkupValue> {
    if method.is_none() {
        return Ok(None);
    }
    let always = boxed(ManagedList(type_named("System.Object"), always.to_vec()));
    calling(type_, MARKUP_MEMBER, ask(MARKUP_MEMBER, ".ctor", &[""; 2], &[method, always])?, name, count)
}

// ---- services -------------------------------------------------------------------------------------------------------

/// The name scope around a context, which it has from the services it was made with.
struct Scope(MarkupValue);

/// The namespaces of a place in a document.
struct NamespacesOf(Rc<XmlNamespaceInfoProvider>);

thread_local! {
    /// The namespaces .NET has an object for.
    static NAMESPACES: RefCell<Vec<(Weak<XmlNamespaceInfoProvider>, MarkupValue)>> = const { RefCell::new(Vec::new()) };
}

fn namespaces(context: &RuntimeContext) -> XamlResult<MarkupValue> {
    let Some(found) = context.get_service(TypeId::of::<NamespacesOf>()).and_then(|found| found.downcast::<NamespacesOf>().ok()) else {
        return Ok(None);
    };
    let known = NAMESPACES.with(|all| {
        all.borrow().iter().find(|(of, _)| std::ptr::eq(of.as_ptr(), Rc::as_ptr(&found.0))).map(|(_, value)| value.clone())
    });
    if let Some(known) = known {
        return Ok(known);
    }
    let mut text = String::new();
    for (prefix, places) in found.0.xml_namespaces().iter() {
        for place in places {
            let namespace = crate::markup_types::net_name(&place.clr_namespace);
            text += &format!("{prefix}\t{namespace}\t{}\n", place.clr_assembly_name.as_deref().unwrap_or_default());
        }
    }
    let value = ask("Avalonia.Markup.Xaml.XamlIl.Runtime.MarkupNamespaces", ".ctor", &["System.String"], &[boxed(text)])?;
    NAMESPACES.with(|all| {
        let mut all = all.borrow_mut();
        all.retain(|(of, _)| of.strong_count() > 0);
        all.push((Rc::downgrade(&found.0), value.clone()));
    });
    Ok(value)
}

fn services_of(provider: Option<&Rc<dyn IServiceProvider>>) -> MarkupValue {
    let found = provider?.get_service(TypeId::of::<ManagedServices>())?;
    found.downcast_ref::<ManagedServices>()?.0.clone()
}

/// The services of the place a context is at, as an object of .NET.
fn services(context: &RuntimeContext) -> XamlResult<MarkupValue> {
    let mut values = vec![
        services_of(context.parent_service_provider().as_ref()),
        context.root_object_field(),
        context.intermediate_root_object(),
        context.target_object(),
        context.target_property(),
        context.base_uri().and_then(|uri| boxed(uri.to_string())),
        namespaces(context)?,
    ];
    values.extend(context.parents_stack());
    let place = ManagedList(type_named("System.Object"), values);
    ask("Avalonia.Markup.Xaml.XamlIl.Runtime.MarkupServices", ".ctor", &["System.Object[]"], &[boxed(place)])
}

struct Services;

impl IXamlIlContextServices for Services {
    fn get_own_service(&self, _: &Rc<RuntimeContext>, _: RuntimeContextService, _: TypeId) -> Option<Rc<dyn Any>> {
        None
    }
    fn get_parent_root_object(&self, parent: &Rc<dyn IServiceProvider>) -> Option<MarkupValue> {
        const ROOT: &str = "Avalonia.Markup.Xaml.IRootObjectProvider";
        match service(services_of(Some(parent)), ROOT).ok()? {
            None => Some(None),
            provider => ask(ROOT, "get_RootObject", &[], &[provider]).ok(),
        }
    }
    fn get_parent_stack(&self, _: &Rc<dyn IServiceProvider>) -> Option<Vec<MarkupValue>> {
        None
    }
}

impl IRuntimeContextServices for Services {
    fn get_namespace_info_service(&self, provider: &Rc<XmlNamespaceInfoProvider>, service_type: TypeId) -> Option<Rc<dyn Any>> {
        (service_type == TypeId::of::<NamespacesOf>()).then(|| Rc::new(NamespacesOf(provider.clone())) as Rc<dyn Any>)
    }
    fn context_value(&self, context: &Rc<RuntimeContext>, _: &dyn IXamlType) -> BoxedValue {
        // Nothing of the application runs here, so nothing is thrown.
        services(context).ok().flatten().unwrap_or_else(|| Rc::new(0))
    }
}

/// The back end of the markup compiler over the types of .NET.
pub struct ManagedBackEnd;

impl ForeignBackEnd for ManagedBackEnd {
    fn configure(&self, interpreter: &mut Interpreter) {
        let nodes = Rc::new(Nodes::default());
        interpreter.services = Rc::new(Services);
        interpreter.node_evaluators.insert(0, nodes.clone());
        interpreter.setter_evaluators.push(nodes.clone());
        interpreter.method_evaluators.push(nodes.clone());
        interpreter.constructor_evaluators.push(nodes.clone());
        interpreter.provide_value_target_property_evaluator = Some(Rc::new(move |context, property| {
            match XamlIlFerroPropertyHelper::try_get_provide_value_target(property) {
                Some(XamlIlProvideValueTargetProperty::FerroProperty(field)) => load(&field, &**property).map(Some),
                Some(XamlIlProvideValueTargetProperty::ClrProperty(clr)) => nodes.property(&clr, None, context).map(Some),
                None => Ok(None),
            }
        }));
        interpreter.context_initializers.push(Rc::new(|context| {
            let around = services_of(context.parent_service_provider().as_ref());
            context.set_extension(Rc::new(Scope(service(around, "Avalonia.Controls.INameScope")?)));
            Ok(())
        }));
    }
    fn scheme(&self) -> &'static str {
        "avares"
    }
    fn can_load(&self, absolute_uri: &str) -> bool {
        let is_there = || {
            let loader = boxed(ManagedMember(type_named("Avalonia.Markup.Xaml.AvaloniaXamlLoader+IRuntimeXamlLoader")));
            let services = ask("Avalonia.AvaloniaLocator", "get_Current", &[], &[])?;
            if ask("Avalonia.IAvaloniaDependencyResolver", "GetService", &["System.Type"], &[services, loader])?.is_none() {
                return Ok(None);
            }
            let uri = ask("System.Uri", ".ctor", &["System.String"], &[boxed(absolute_uri.to_string())])?;
            ask("Avalonia.Platform.AssetLoader", "Exists", &[""; 2], &[uri, None])
        };
        crate::beside::document_of(absolute_uri).is_some() || is_there().is_ok_and(|answer: MarkupValue| from_markup_value::<bool>(&answer) == Some(true))
    }
}

fn scope_of(context: &Context<'_>) -> XamlResult<MarkupValue> {
    Ok(context.runtime_context()?.extension::<Scope>().and_then(|scope| scope.0.clone()))
}

// ---- nodes ----------------------------------------------------------------------------------------------------------

/// The evaluators of a group, with what they make once for its nodes.
#[derive(Default)]
struct Nodes {
    paths: RefCell<HashMap<usize, MarkupValue>>,
    properties: RefCell<Vec<(Rc<dyn IXamlProperty>, MarkupValue)>>,
    accessors: OnceCell<MarkupValue>,
}

impl IXamlNodeEvaluator for Nodes {
    fn evaluate(&self, node: &Node, context: &mut Context<'_>) -> Option<XamlResult<EvalResult>> {
        if let Some(n) = node.cast::<XamlConstantNode>() {
            let type_ = match IXamlAstValueNode::type_(&*n).get_clr_type() {
                Ok(type_) if type_.is_enum() => type_,
                _ => return None,
            };
            let value = numeric_constant(&n.constant).and_then(|(value, _)| member_of(&type_, value as i64));
            return Some(Ok(EvalResult::value(type_, value)));
        }
        if let Some(n) = node.cast::<XamlStaticExtensionNode>() {
            return match n.resolve_member(true) {
                Ok(Some(XamlStaticMember::Field(field))) => Some(load(&field, &*n).map(|value| EvalResult::value(field.field_type(), value))),
                _ => None,
            };
        }
        self.value(node, context).or_else(|| manipulation(node, context).map(|done| done.map(|()| EvalResult::void())))
    }
}

impl Nodes {
    /// The nodes with a value.
    fn value(&self, node: &Node, context: &mut Context<'_>) -> Option<XamlResult<EvalResult>> {
        fn typed<N: IXamlAstValueNode + ?Sized>(node: &N, value: XamlResult<MarkupValue>) -> Option<XamlResult<EvalResult>> {
            Some(value.and_then(|value| Ok(EvalResult::value(node.type_().get_clr_type()?, value))))
        }
        if let Some(n) = node.cast::<FerroXamlIlVectorLikeConstantAstNode>() {
            let arguments: Vec<MarkupValue> = n.values().iter().map(|value| boxed(*value)).collect();
            let value = context.call_constructor(n.constructor(), &arguments, &*n);
            return typed(&*n, value);
        }
        if let Some(n) = node.cast::<FerroXamlIlGridLengthAstNode>() {
            let constructor = &n.types().grid_length_constructor_value_type;
            let length = n.grid_length();
            let unit = constructor.parameters().get(1).and_then(|unit| member_of(unit, length.grid_unit_type as i64));
            let value = context.call_constructor(constructor, &[boxed(length.value), unit], &*n);
            return typed(&*n, value);
        }
        if let Some(n) = node.cast::<FerroXamlIlFontFamilyAstNode>() {
            let value = (|| {
                let types = n.types();
                let uri = match context.runtime_context()?.base_uri() {
                    Some(uri) => {
                        let kind = member_of(&types.uri_kind, 0);
                        context.call_constructor(&types.uri_constructor, &[boxed(uri.to_string()), kind], &*n)?
                    }
                    None => None,
                };
                context.call_constructor(&types.font_family_constructor_uri_name, &[uri, boxed(n.text().to_string())], &*n)
            })();
            return typed(&*n, value);
        }
        if let Some(n) = node.cast::<FerroXamlIlArrayConstantAstNode>() {
            let items = n.values().iter().map(|value| as_type(value, context, n.element_type())).collect::<XamlResult<Vec<_>>>();
            return typed(&*n, items.and_then(|items| array(n.element_type(), items)));
        }
        if let Some(n) = node.cast::<FerroXamlIlFerroListConstantAstNode>() {
            let value = (|| {
                let list = context.call_constructor(n.constructor(), &[], &*n)?;
                context.call_method(n.list_set_capacity_method(), &[list.clone(), boxed(n.values().len() as i32)], &*n)?;
                for value in n.values() {
                    let value = as_type(value, context, n.element_type())?;
                    context.call_method(n.list_add_method(), &[list.clone(), value], &*n)?;
                }
                Ok(list)
            })();
            return typed(&*n, value);
        }
        if let Some(n) = node.cast::<XamlIlFerroPropertyNode>() {
            return typed(&*n, n.resolve_ferro_property_field().and_then(|field| load(&field, &*n)));
        }
        if let Some(n) = node.cast::<XamlIlFerroPropertyFieldNode>() {
            return Some(load(n.field(), &*n).map(|value| EvalResult::value(n.field().field_type(), value)));
        }
        if let Some(n) = node.cast::<XamlIlFerroClassProperty>() {
            let value = context.call_method(n.method(), &[boxed(n.class_name().to_string())], &*n);
            return typed(&*n, value);
        }
        if let Some(n) = node.cast::<dyn XamlIlSelectorNode>() {
            return typed(&*n, selector(node, context));
        }
        if let Some(n) = node.cast::<dyn XamlIlQueryNode>() {
            return typed(&*n, query(node, context));
        }
        if let Some(n) = node.cast::<InjectServiceProviderNode>() {
            return typed(&*n, context.runtime_context().and_then(|context| services(context)));
        }
        if let Some(n) = node.cast::<XamlAstContextLocalNode>() {
            return typed(&*n, context.runtime_context().and_then(|context| services(context)));
        }
        if let Some(n) = node.cast::<NewServiceProviderNode>() {
            let value = (|| {
                let types = context.configuration().try_get_ferro_types()?;
                let method = types.runtime_helpers.get_method(|m| m.name() == NewServiceProviderNode::CREATE_ROOT_SERVICE_PROVIDER_METHOD_NAME)?;
                let around = services(context.runtime_context()?)?;
                context.call_method(&method, &[around], &*n)
            })();
            return typed(&*n, value);
        }
        if let Some(n) = node.cast::<XamlIlBindingPathNode>() {
            return typed(&*n, self.path(&n, context));
        }
        if let Some(n) = node.cast::<XamlLoadMethodDelegateNode>() {
            let value = (|| {
                let target = if n.method.is_static() { None } else {
                    context.evaluate(&n.base.value().as_node(), Some(&n.method.declaring_type()))?
                };
                delegate(type_value(context, &n.delegate_type), target, method_value(Some(&n.method)))
            })();
            return Some(value.map(|value| EvalResult::value(n.delegate_type.clone(), value)));
        }
        if let Some(n) = node.cast::<XamlDeferredContentNode>() {
            return typed(&*n, deferred(&n, context));
        }
        None
    }

    /// The description of a property, or of an item of one.
    fn property(&self, property: &Rc<dyn IXamlProperty>, arguments: Option<&[ValueNode]>, context: &mut Context<'_>) -> XamlResult<MarkupValue> {
        if arguments.is_none() {
            if let Some((_, known)) = self.properties.borrow().iter().find(|(known, _)| known.equals(&**property)) {
                return Ok(known.clone());
            }
        }
        let name = if arguments.is_some() { "Item".to_string() } else { property.name() };
        let index = arguments.unwrap_or_default().iter().map(|argument| own(argument, context)).collect::<XamlResult<Vec<_>>>()?;
        let getter = call_of(method_value(property.getter().as_ref()), &index, &*parameter(PROPERTY_INFO, ".ctor", 4, 1)?, "Get", 1)?;
        let setter = call_of(method_value(property.setter().as_ref()), &index, &*parameter(PROPERTY_INFO, ".ctor", 4, 2)?, "Set", 2)?;
        let made = ask(PROPERTY_INFO, ".ctor", &[""; 4], &[boxed(name), getter, setter, type_value(context, &property.property_type())])?;
        if arguments.is_none() {
            self.properties.borrow_mut().push((property.clone(), made.clone()));
        }
        Ok(made)
    }

    /// A compiled path: once for a node, as long as no step of it depends on the place it is used in.
    fn path(&self, node: &Rc<XamlIlBindingPathNode>, context: &mut Context<'_>) -> XamlResult<MarkupValue> {
        let key = Rc::as_ptr(node) as *const () as usize;
        if let Some(known) = self.paths.borrow().get(&key) {
            return Ok(known.clone());
        }
        let types = context.configuration().try_get_ferro_types()?;
        let builder_type = types.compiled_binding_path_builder.clone();
        let builder = context.call_constructor(&builder_type.get_constructor(Some(&[]))?, &[], &**node)?;
        let step = |context: &mut Context<'_>, name: &str, arguments: Vec<MarkupValue>| {
            let method = builder_type.get_method(|m| {
                m.name() == name && !m.is_generic_method() && m.parameters().len() == arguments.len()
            })?;
            let mut all = vec![builder.clone()];
            all.extend(arguments);
            context.call_method(&method, &all, &**node)
        };
        let mut is_shared = true;
        let steps: Vec<_> = node.transform_elements.borrow().iter().chain(node.elements.borrow().iter()).cloned().collect();
        use XamlIlBindingPathElementNode as Step;
        for element in &steps {
            match element {
                Step::Not(_) => step(context, "Not", vec![])?,
                Step::StreamObservable(_) => step(context, "StreamObservable", vec![])?,
                Step::StreamTask(_) => step(context, "StreamTask", vec![])?,
                Step::SelfElement(_) => step(context, "Self", vec![])?,
                Step::TemplatedParent(_) => step(context, "TemplatedParent", vec![])?,
                Step::FindAncestor(e) => step(context, "Ancestor", vec![type_value(context, &e.type_), boxed(e.level)])?,
                Step::FindVisualAncestor(e) => step(context, "VisualAncestor", vec![type_value(context, &e.type_), boxed(e.level)])?,
                Step::ElementName(e) => {
                    is_shared = false;
                    step(context, "ElementName", vec![scope_of(context)?, boxed(e.name.clone())])?
                }
                Step::FerroProperty(e) => {
                    let property = load(&e.field, &**node)?;
                    let factory = self.factory(&types, "CreateFerroPropertyAccessor", &builder_type, None, context)?;
                    step(context, "Property", vec![property, factory, boxed(e.accepts_null)])?
                }
                Step::ClrProperty(e) => {
                    let property = self.property(&e.property, None, context)?;
                    let factory = self.inpc(&types, &builder_type, context)?;
                    step(context, "Property", vec![property, factory, boxed(e.accepts_null)])?
                }
                Step::ClrIndexer(e) => {
                    let property = self.property(&e.property, Some(&e.values), context)?;
                    let factory = match e.accessor_factory(context.configuration())? {
                        XamlIlPropertyAccessorFactory::Indexer { index } => {
                            let index = own(&index, context)?;
                            self.factory(&types, "CreateIndexerPropertyAccessor", &builder_type, Some(index), context)?
                        }
                        _ => self.inpc(&types, &builder_type, context)?,
                    };
                    step(context, "Property", vec![property, factory])?
                }
                Step::ArrayIndexer(e) => {
                    let int = types.int.clone();
                    let indices = array(&int, e.values.iter().map(|index| boxed(*index)).collect())?;
                    step(context, "ArrayElement", vec![indices, type_value(context, &e.type_())])?
                }
                Step::TypeCast(e) => step(context, "TypeCast", vec![type_value(context, &e.type_)])?,
                Step::ClrMethod(e) => {
                    let mut taken = e.method.parameters();
                    taken.push(e.method.return_type());
                    let taken = types_of(taken.iter().map(|type_| ManagedType::number_of(&**type_)).collect());
                    let type_ = ask("System.Linq.Expressions.Expression", "GetDelegateType", &["System.Type[]"], &[taken])?;
                    let type_ = ask("System.Type", "get_TypeHandle", &[], &[type_])?;
                    let method = ask("System.Reflection.MethodBase", "get_MethodHandle", &[], &[method_value(Some(&e.method))])?;
                    step(context, "Method", vec![method, type_, boxed(e.accepts_null)])?
                }
                Step::ClrMethodAsCommand(e) => {
                    let taken = builder_type.get_method(|m| m.name() == "Command")?.parameters();
                    let execute = call_of(method_value(Some(&e.execute_method)), &[], &*taken[1], "Set", 2)?;
                    let can = call_of(method_value(e.can_execute_method.as_ref()), &[], &*taken[2], "Can", 2)?;
                    let string = context.configuration().well_known_types().string.clone();
                    let names = array(&string, e.depends_on_properties.iter().map(|name| boxed(name.clone())).collect())?;
                    step(context, "Command", vec![boxed(e.execute_method.name()), execute, can, names])?
                }
                Step::XBindFunction(_) | Step::XBindEventHandler(_) => return Err(XamlError::not_supported("x:Bind has no counterpart in Avalonia")),
            };
        }
        let path = step(context, "Build", vec![])?;
        if is_shared {
            self.paths.borrow_mut().insert(key, path.clone());
        }
        Ok(path)
    }

    /// A method of the factory of accessors, as the delegate a step of a path takes: with the index of an item, where it takes one too.
    fn factory(&self, types: &FerroXamlIlWellKnownTypes, name: &str, builder: &Type, index: Option<MarkupValue>, context: &Context<'_>) -> XamlResult<MarkupValue> {
        let method = types.property_info_accessor_factory.get_method(|m| m.name() == name)?;
        let taking = builder.get_method(|m| m.name() == "Property" && !m.is_generic_method() && m.parameters().len() == 3)?;
        let (type_, method) = (&taking.parameters()[1], method_value(Some(&method)));
        match index {
            Some(index) => call_of(method, &[index], &**type_, "Make", 2),
            None => delegate(type_value(context, type_), None, method),
        }
    }

    fn inpc(&self, types: &FerroXamlIlWellKnownTypes, builder: &Type, context: &Context<'_>) -> XamlResult<MarkupValue> {
        if let Some(known) = self.accessors.get() {
            return Ok(known.clone());
        }
        let made = self.factory(types, "CreateInpcPropertyAccessor", builder, None, context)?;
        Ok(self.accessors.get_or_init(|| made).clone())
    }
}

/// Calls the function of `Selectors` or `StyleQueries` a node stands for, with what it goes on from.
fn chained(node: &Node, method: XamlResult<Rc<dyn IXamlMethod>>, previous: MarkupValue, arguments: Vec<MarkupValue>, context: &mut Context<'_>) -> XamlResult<MarkupValue> {
    let mut all = vec![previous];
    all.extend(arguments);
    context.call_method(&method?, &all, &**node)
}

fn selector(node: &Node, context: &mut Context<'_>) -> XamlResult<MarkupValue> {
    let types = context.configuration().try_get_ferro_types()?;
    let previous = match node.cast::<dyn XamlIlSelectorNode>().and_then(|node| node.previous()) {
        Some(previous) => selector(&previous.as_node(), context)?,
        None => None,
    };
    if node.is::<XamlIlSelectorInitialNode>() {
        return Ok(None);
    }
    if let Some(n) = node.cast::<XamlIlTypeSelector>() {
        let of = type_value(context, &n.target_type);
        return chained(node, n.builder_method(&types), previous, vec![of], context);
    }
    if let Some(n) = node.cast::<XamlIlStringSelector>() {
        return chained(node, n.builder_method(&types), previous, vec![boxed(n.string())], context);
    }
    if let Some(n) = node.cast::<XamlIlCombinatorSelector>() {
        return chained(node, n.builder_method(&types), previous, vec![], context);
    }
    if let Some(n) = node.cast::<XamlIlNotSelector>() {
        let argument = selector(&n.argument.clone().as_node(), context)?;
        return chained(node, n.builder_method(&types), previous, vec![argument], context);
    }
    if let Some(n) = node.cast::<XamlIlNthChildSelector>() {
        return chained(node, n.builder_method(&types), previous, vec![boxed(n.step), boxed(n.offset)], context);
    }
    let object = types.xaml_il_types.object.clone();
    if let Some(n) = node.cast::<XamlIlPropertyEqualsSelector>() {
        let property = load(&n.resolve_ferro_property_field()?, &*n)?;
        let value = as_type(&n.value(), context, &object)?;
        return chained(node, n.builder_method(&types), previous, vec![property, value], context);
    }
    if let Some(n) = node.cast::<XamlIlAttachedPropertyEqualsSelector>() {
        let property = load(&n.property_filed(), &*n)?;
        let value = as_type(&n.value(), context, &object)?;
        return chained(node, n.builder_method(&types), previous, vec![property, value], context);
    }
    if let Some(n) = node.cast::<XamlIlNestingSelector>() {
        return chained(node, n.builder_method(&types), previous, vec![], context);
    }
    if let Some(n) = node.cast::<XamlIlOrSelectorNode>() {
        let mut members = n.selectors().into_iter().map(|member| selector(&member.as_node(), context)).collect::<XamlResult<Vec<_>>>()?;
        if members.len() == 1 {
            return Ok(members.remove(0));
        }
        let list = array(&n.type_().get_clr_type()?, members)?;
        return context.call_method(&n.builder_method(&types)?, &[list], &*n);
    }
    Err(XamlError::load_exception(format!("There is no selector for {}", node.type_name()), Some(&**node)))
}

fn query(node: &Node, context: &mut Context<'_>) -> XamlResult<MarkupValue> {
    let types = context.configuration().try_get_ferro_types()?;
    let known = context.configuration().well_known_types();
    let previous = match node.cast::<dyn XamlIlQueryNode>().and_then(|node| node.previous()) {
        Some(previous) => query(&previous.as_node(), context)?,
        None => None,
    };
    if node.is::<XamlIlQueryInitialNode>() {
        return Ok(None);
    }
    let compared = |method: &XamlResult<Rc<dyn IXamlMethod>>, operator: i32, value: f64| {
        let operator_type = method.as_ref().ok().and_then(|method| method.parameters().get(1).cloned());
        vec![operator_type.and_then(|type_| member_of(&type_, i64::from(operator))), boxed(value)]
    };
    if let Some(n) = node.cast::<XamlIlWidthQuery>() {
        let method = n.builder_method(&types);
        let arguments = compared(&method, n.operator_value(), n.value);
        return chained(node, method, previous, arguments, context);
    }
    if let Some(n) = node.cast::<XamlIlHeightQuery>() {
        let method = n.builder_method(&types);
        let arguments = compared(&method, n.operator_value(), n.value);
        return chained(node, method, previous, arguments, context);
    }
    if let Some(n) = node.cast::<XamlIlTypeQuery>() {
        let of = type_value(context, &n.target_type);
        return chained(node, n.builder_method(&types, &known), previous, vec![of], context);
    }
    if let Some(n) = node.cast::<XamlIlStringQuery>() {
        return chained(node, n.builder_method(&types, &known), previous, vec![boxed(n.string())], context);
    }
    if let Some(n) = node.cast::<XamlIlCombinatorQuery>() {
        return chained(node, n.builder_method(&types), previous, vec![], context);
    }
    let (members, method, type_) = if let Some(n) = node.cast::<XamlIlOrQueryNode>() {
        (n.queries(), n.builder_method(&types), n.type_().get_clr_type()?)
    } else if let Some(n) = node.cast::<XamlIlAndQueryNode>() {
        (n.queries(), n.builder_method(&types), n.type_().get_clr_type()?)
    } else {
        return Err(XamlError::load_exception(format!("There is no query for {}", node.type_name()), Some(&**node)));
    };
    let mut members = members.into_iter().map(|member| query(&member.as_node(), context)).collect::<XamlResult<Vec<_>>>()?;
    if members.len() == 1 {
        return Ok(members.remove(0));
    }
    let list = array(&type_, members)?;
    context.call_method(&method?, &[list], &**node)
}

/// The nodes that do something to the object they are in.
fn manipulation(node: &Node, context: &mut Context<'_>) -> Option<XamlResult<()>> {
    if let Some(n) = node.cast::<FerroNameScopeRegistrationXamlIlNode>() {
        return Some((|| {
            let (target, scope) = (context.target()?, scope_of(context)?);
            let name = own(&n.name(), context)?;
            let register = context.configuration().try_get_ferro_types()?.i_name_scope_register.clone();
            context.call_method(&register, &[scope, name, target], &*n).map(drop)
        })());
    }
    if let Some(n) = node.cast::<HandleRootObjectScopeNode>() {
        return Some((|| {
            let (target, scope) = (context.target()?, scope_of(context)?);
            let types = context.configuration().try_get_ferro_types()?;
            if context.type_system().is_instance(&target, &*types.styled_element) {
                context.call_method(&types.name_scope_set_name_scope, &[target, scope.clone()], &*n)?;
            }
            context.call_method(&types.i_name_scope_complete, &[scope], &*n).map(drop)
        })());
    }
    if let Some(n) = node.cast::<XamlSourceInfoValueManipulation>() {
        return Some((|| {
            let target = context.target()?;
            let info = source_info(&n.types, n.line(), n.position(), n.document.as_deref(), context, &*n)?;
            context.call_method(&n.types.xaml_source_info_setter, &[target, info], &*n).map(drop)
        })());
    }
    if let Some(n) = node.cast::<EnsureCapacityNode>() {
        return Some((|| {
            let target = context.target()?;
            let types = context.configuration().try_get_ferro_types()?;
            let resources = match &n.resources_getter {
                Some(getter) => context.call_method(getter, &[target], &*n)?,
                None => target,
            };
            if !context.type_system().is_instance(&resources, &*types.resource_dictionary) {
                return Ok(());
            }
            let count = context.call_method(&types.resource_dictionary_get_count, std::slice::from_ref(&resources), &*n)?;
            let capacity = from_markup_value::<i32>(&count).unwrap_or_default() + n.capacity;
            context.call_method(&types.resource_dictionary_ensure_capacity, &[resources, boxed(capacity)], &*n).map(drop)
        })());
    }
    node.is::<DevelopmentKeyNode>().then_some(Ok(()))
}

fn source_info(types: &FerroXamlIlWellKnownTypes, line: i32, position: i32, document: Option<&str>, context: &mut Context<'_>, at: &dyn IXamlLineInfo) -> XamlResult<MarkupValue> {
    let document = document.and_then(|document| boxed(document.to_string()));
    context.call_constructor(&types.xaml_source_info_constructor, &[boxed(line), boxed(position), document], at)
}

/// Content that is built when somebody asks for it, as often as they ask.
fn deferred(node: &Rc<XamlDeferredContentNode>, context: &mut Context<'_>) -> XamlResult<MarkupValue> {
    let object = context.configuration().well_known_types().object.clone();
    let result = node.deferred_content_customization_type_parameter().cloned().unwrap_or_else(|| object.clone());
    let (interpreter, document) = (context.interpreter().clone(), context.document().clone());
    let value = node.value();
    let scope = Rc::as_ptr(node) as *const () as usize;
    let around = services(context.runtime_context()?)?;
    let build: Build = Rc::new(move |provider: Option<Rc<dyn IServiceProvider>>, _| {
        let inner = interpreter.create_context(provider.clone(), &document, &*value)?;
        if let Some(root) = provider.and_then(|provider| interpreter.services.get_parent_root_object(&provider)) {
            inner.set_root_object(root);
        }
        EvalContext::new(&interpreter, Some(inner), document.clone(), scope).evaluate(&value.as_node(), Some(&object))
    });
    let types = context.configuration().try_get_ferro_types()?;
    let factory = types.runtime_helpers.get_method(|method| method.name() == "DeferredTransformationFactoryV2")?;
    let (_, build) = content(build, &*factory.parameters()[0], "Build")?;
    // The factory gives a method of the content, which is what is asked for it.
    let made = context.call_method(&factory.make_generic_method(&[result])?, &[build, around], &**node)?;
    ask("System.Delegate", "get_Target", &[], &[made])
}

// ---- members --------------------------------------------------------------------------------------------------------

impl IXamlConstructorEvaluator for Nodes {
    fn invoke(&self, constructor: &Rc<dyn IXamlConstructor>, _: &mut Context<'_>, arguments: &[MarkupValue]) -> Option<XamlResult<MarkupValue>> {
        let constructor = constructor.as_any().downcast_ref::<Constructor>()?;
        Some(constructor.invoke(arguments).map_err(|error| thrown(error.to_string(), &Nowhere)))
    }
}

impl IXamlMethodEvaluator for Nodes {
    fn invoke(&self, method: &Rc<dyn IXamlMethod>, context: &mut Context<'_>, arguments: &[MarkupValue]) -> Option<XamlResult<MarkupValue>> {
        let any = method.as_any();
        if let Some(method) = any.downcast_ref::<Method>() {
            return Some(method.invoke(arguments).map_err(|error| thrown(error.to_string(), &Nowhere)));
        }
        if let Some(getter) = any.downcast_ref::<FerroAttachedInstancePropertyGetterMethod>() {
            return Some((|| {
                let property = load(&getter.parent.field, &Nowhere)?;
                context.call_method(&getter.parent.get_value_method()?, &[arguments.first().cloned().flatten(), property], &Nowhere)
            })());
        }
        if let Some(options) = any.downcast_ref::<OptionsMarkupExtensionMethod>() {
            return Some(chosen(method, options, context, arguments));
        }
        // The methods of another document of the group take services of FerroUI.
        let mut taken = arguments.to_vec();
        if let Some(first @ Some(_)) = taken.first_mut() {
            let services: Rc<dyn IServiceProvider> = Rc::new(ManagedServices(first.take()));
            *first = boxed(services);
        }
        FrameworkMethodEvaluator.invoke(method, context, &taken)
    }
}

/// The value of the first option that holds, or the one for none.
fn chosen(method: &Rc<dyn IXamlMethod>, options: &OptionsMarkupExtensionMethod, context: &mut Context<'_>, arguments: &[MarkupValue]) -> XamlResult<MarkupValue> {
    let container = &options.extension_node_container;
    let wanted = method.return_type();
    let given = |node: &ValueNode, context: &mut Context<'_>| {
        let type_ = node.type_().get_clr_type()?;
        let value = own(node, context)?;
        context.convert(&**node, value, &type_, &wanted)
    };
    for branch in container.branches() {
        let mut values = Vec::with_capacity(3);
        if !branch.condition_method.is_static() {
            values.push(arguments.first().cloned().flatten());
        }
        if branch.has_context() {
            values.push(services(context.runtime_context()?)?);
        }
        values.push(own(&branch.option(), context)?);
        let holds = context.call_method(&branch.condition_method, &values, &*branch)?;
        if from_markup_value::<bool>(&holds) == Some(true) {
            return given(&branch.value(), context);
        }
    }
    match container.default_node() {
        Some(node) => given(&node, context),
        None if wanted.is_value_type() && !wanted.is_nullable() => {
            ask("System.Runtime.CompilerServices.RuntimeHelpers", "GetUninitializedObject", &["System.Type"], &[type_value(context, &wanted)])
        },
        None => Ok(None),
    }
}

/// The value of an argument of a setter, which comes as a node or is known already.
enum Argument<'a> {
    Known(&'a [MarkupValue]),
    Nodes(&'a [ValueNode], &'a [Type]),
}

impl Argument<'_> {
    fn get(&self, index: usize, context: &mut Context<'_>) -> XamlResult<MarkupValue> {
        let missing = || XamlError::internal("ArgumentOutOfRangeException", "A setter has fewer values than parameters");
        match self {
            Argument::Known(values) => values.get(index).cloned().ok_or_else(missing),
            Argument::Nodes(nodes, types) => {
                let (node, type_) = nodes.get(index).zip(types.get(index)).ok_or_else(missing)?;
                as_type(node, context, type_)
            }
        }
    }
}

impl IXamlSetterEvaluator for Nodes {
    fn evaluate(&self, setter: &Rc<dyn IXamlPropertySetter>, context: &mut Context<'_>, target: &MarkupValue, arguments: &[MarkupValue]) -> Option<XamlResult<()>> {
        set(setter, context, target, &Argument::Known(arguments), &Nowhere)
    }
    fn evaluate_with_arguments(&self, setter: &Rc<dyn IXamlPropertySetter>, context: &mut Context<'_>, target: &MarkupValue, arguments: &[ValueNode]) -> Option<XamlResult<()>> {
        match arguments.first() {
            Some(first) => set(setter, context, target, &Argument::Nodes(arguments, &setter.parameters()), &**first),
            None => set(setter, context, target, &Argument::Known(&[]), &Nowhere),
        }
    }
}

fn set(setter: &Rc<dyn IXamlPropertySetter>, context: &mut Context<'_>, target: &MarkupValue, arguments: &Argument<'_>, at: &dyn IXamlLineInfo) -> Option<XamlResult<()>> {
    let any = setter.as_any();
    let bind = |context: &mut Context<'_>, field: &Rc<dyn IXamlField>, index: usize| {
        let binding = arguments.get(index, context)?;
        let bind = context.configuration().try_get_ferro_types()?.ferro_object_bind_method.clone();
        context.call_method(&bind, &[target.clone(), load(field, at)?, binding], at).map(drop)
    };
    // The assignment of a value with a priority.
    let assign = |context: &mut Context<'_>, field: &Rc<dyn IXamlField>, value: MarkupValue, priority: Option<MarkupValue>| {
        let types = context.configuration().try_get_ferro_types()?;
        let priority = priority.unwrap_or_else(|| member_of(&types.binding_priority, 0));
        context.call_method(&types.ferro_object_set_value_method, &[target.clone(), load(field, at)?, value, priority], at).map(drop)
    };
    if let Some(s) = any.downcast_ref::<BindingSetter>() {
        return Some(bind(context, s.ferro_property(), 0));
    }
    // A binding decides its own priority.
    if let Some(s) = any.downcast_ref::<BindingWithPrioritySetter>() {
        return Some(bind(context, s.ferro_property(), 1));
    }
    if let Some(s) = any.downcast_ref::<SetValueWithPrioritySetter>() {
        return Some((|| {
            let value = arguments.get(1, context)?;
            let priority = arguments.get(0, context)?;
            assign(context, s.ferro_property(), value, Some(priority))
        })());
    }
    if let Some(s) = any.downcast_ref::<UnsetValueSetter>() {
        return Some((|| {
            let types = context.configuration().try_get_ferro_types()?;
            let unset = types.ferro_property.fields().into_iter().find(|field| field.name() == "UnsetValue");
            let unset = load(&unset.ok_or_else(|| XamlError::invalid_operation("There is no UnsetValue"))?, at)?;
            assign(context, s.ferro_property(), unset, None)
        })());
    }
    if let Some(s) = any.downcast_ref::<FerroAttachedInstancePropertySetterMethod>() {
        return Some((|| {
            let value = arguments.get(0, context)?;
            assign(context, &s.parent.field, value, None)
        })());
    }
    if let Some(s) = any.downcast_ref::<XamlIlDirectCallPropertySetter>() {
        return Some((|| {
            let value = arguments.get(0, context)?;
            context.call_method(&s.method, &[target.clone(), value], at).map(drop)
        })());
    }
    if let Some(s) = any.downcast_ref::<ClassValueSetter>() {
        return Some((|| {
            let value = arguments.get(0, context)?;
            let getter = s.types.styled_element_classes_property.getter().ok_or_else(|| XamlError::invalid_operation("Classes can not be read"))?;
            let classes = context.call_method(&getter, std::slice::from_ref(target), at)?;
            context.call_method(&s.classes_set_method()?, &[classes, boxed(s.class_name.clone()), value], at).map(drop)
        })());
    }
    if let Some(s) = any.downcast_ref::<ClassBindingSetter>() {
        return Some((|| {
            let binding = arguments.get(0, context)?;
            context.call_method(&s.types.classes_bind_method, &[target.clone(), boxed(s.class_name.clone()), binding, None], at).map(drop)
        })());
    }
    if let Some(s) = any.downcast_ref::<XamlDirectCallAddHandler>() {
        return Some((|| {
            let handler = arguments.get(0, context)?;
            let routes = s.add_method.parameters().get(2).and_then(|routes| member_of(routes, 5));
            context.call_method(&s.add_method, &[target.clone(), load(&s.event_field, at)?, handler, routes, boxed(false)], at).map(drop)
        })());
    }
    if let Some(s) = any.downcast_ref::<ResourceAdderSetter>() {
        return Some((|| {
            let dictionary = match &s.getter {
                Some(getter) => context.call_method(getter, std::slice::from_ref(target), at)?,
                None => target.clone(),
            };
            let key = arguments.get(0, context)?;
            let value = arguments.get(1, context)?;
            context.call_method(&s.adder, &[dictionary.clone(), key.clone(), value], at)?;
            if s.emit_source_info {
                let info = source_info(&s.types, s.line, s.position, s.document.as_deref(), context, at)?;
                context.call_method(&s.types.xaml_source_info_dictionary_setter, &[dictionary, key, info], at)?;
            }
            Ok(())
        })());
    }
    None
}
