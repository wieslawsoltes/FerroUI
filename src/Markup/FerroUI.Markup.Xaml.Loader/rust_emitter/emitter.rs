//! Walks the transformed AST of a document and writes the Rust statements
//! that build it: one emit per evaluation of the interpreter
//! (`runtime/interpreter/evaluators.rs`, `runtime/framework/nodes.rs`), in
//! the same order. Anything outside the supported set is reported as
//! [`UnsupportedNode`]; nothing approximate is written.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::rc::Rc;

use xamlx::ast::XamlAstExtensions as _;
use xamlx::ast::XamlAstNodeExtensions as _;
use xamlx::ast::{
    visit_node, IXamlAstNode, IXamlAstValueNode, IXamlAstVisitor, IXamlPropertySetter, XamlAstCompilerLocalNode,
    XamlAstContextLocalNode, XamlAstNeedsParentStackValueNode, XamlAstRuntimeCastNode,
    XamlAstImperativeValueManipulation, XamlAstLocalInitializationNodeEmitter, XamlAstManipulationImperativeNode,
    XamlAstNewClrObjectNode, XamlAstTextNode, XamlConstantNode, XamlDirectCallPropertySetter, XamlLoadMethodDelegateNode, XamlManipulationGroupNode,
    XamlNullExtensionNode, XamlRootObjectNode,
    XamlMarkupExtensionNode, XamlNoReturnMethodCallNode, XamlObjectInitializationNode, XamlPropertyAssignmentNode, XamlStaticExtensionNode,
    XamlStaticMember, XamlStaticOrTargetedReturnMethodCallNode, XamlTypeExtensionNode, XamlWrappedMethod, XamlDeferredContentNode,
    XamlDeferredContentInitializeIntermediateRootNode,
    XamlValueNodeWithBeginInit,
};
use xamlx::exceptions::{XamlError, XamlResult};
use xamlx::transform::transformers::AdderSetter;
use xamlx::transform::TransformerConfiguration;
use xamlx::type_system::{IXamlConstructor, IXamlField, IXamlMethod, IXamlProperty, IXamlType, XamlValue};

use crate::compiler_extensions::ast_nodes::{
    FerroXamlIlFerroListConstantAstNode, FerroXamlIlFontFamilyAstNode, FerroXamlIlGridLengthAstNode, FerroXamlIlVectorLikeConstantAstNode,
};
use crate::compiler_extensions::group_transformers::NewServiceProviderNode;
use super::compiled_resources::CompiledDocumentBuildMethod;
use crate::compiler_extensions::transformers::{
    ClassBindingSetter, ClassValueSetter, CombinatorSelectorType, EnsureCapacityNode, FerroNameScopeRegistrationXamlIlNode, FerroXamlIlWellKnownTypesExtensions,
    HandleRootObjectScopeNode, OptionsMarkupExtensionMethod, ResourceAdderSetter, XamlIlAttachedPropertyEqualsSelector,
    XamlIlCombinatorSelector, XamlIlDirectCallPropertySetter, XamlIlNestingSelector, XamlIlNotSelector,
    XamlIlNthChildSelector, XamlIlNthChildSelectorType, XamlIlOrSelectorNode, XamlIlPropertyEqualsSelector,
    XamlDirectCallAddHandler, XamlIlSelectorInitialNode, XamlIlSelectorNode, XamlIlStringSelector, XamlIlStringSelectorType, XamlIlTypeSelector,
    XamlIlAndQueryNode, XamlIlHeightQuery, XamlIlOrQueryNode, XamlIlQueryInitialNode, XamlIlQueryNode, XamlIlWidthQuery,
    XamlSourceInfoValueManipulation, XamlSourceStamp, DevelopmentKeyNode,
};
use crate::compiler_extensions::transformers::x_bind::{XBindEventKind, XBindEventSetter};
use crate::compiler_extensions::{
    BindingSetter, BindingWithPrioritySetter, SetValueWithPrioritySetter, UnsetValueSetter, XBindEventHandlerPathElementNode,
    XBindFunctionArgument, XBindFunctionPathElementNode, XBindLiteral, XamlIlBindingPathElementNode, XamlIlBindingPathNode, XamlIlClrPropertyPathElementNode,
    XamlIlClrIndexerPathElementNode, XamlIlClrMethodAsCommandPathElementNode, XamlIlFerroClassProperty, XamlIlFerroPropertyFieldNode,
    XamlIlFerroPropertyHelper, XamlIlFerroPropertyNode, XamlIlProvideValueTargetProperty,
};
use crate::back_end::{context_definition, numeric_constant, plan_setters, FRAMEWORK_CONTEXT};

use super::{BytecodeImage, transform::PathType};
use super::emit_types::{
    DeclaredKind, EmitClass, EmitMarkup, EmitProperty, EmitTypes, FieldValue, FrameworkType, Handle, Known, MethodInfo, TypeKey,
};
use super::source::rust_string_literal;

#[path = "on_demand.rs"]
mod on_demand;
#[path = "binding_program.rs"]
mod binding_program;

#[path = "construction.rs"]
mod construction;
#[path = "setter_choice.rs"]
mod setter_choice;

/// Runs of theme resources written as row tables (#568).
#[path = "theme_rows.rs"]
pub(crate) mod theme_rows;

/// Control themes, selector chains, resource setter choices and template bindings written as
/// tables (#568, step 5).
#[path = "theme_styles.rs"]
pub(crate) mod theme_styles;

#[path = "selector_visitor.rs"]
mod selector_visitor;

/// The runs of the units of a compiled theme (#568).
#[path = "theme_units.rs"]
pub(crate) mod theme_units;

/// Why a document is not eligible for emission: the first node (or member)
/// the emitter has no exact Rust for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnsupportedNode {
    /// The type name of the AST node.
    pub node_type_name: String,
    /// What about the node is not supported.
    pub reason: String,
    pub line: i32,
    pub position: i32,
}

impl fmt::Display for UnsupportedNode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {} (line {} position {})", self.node_type_name, self.reason, self.line, self.position)
    }
}

impl std::error::Error for UnsupportedNode {}

type EmitResult<T> = Result<T, UnsupportedNode>;

fn unsupported(node: &Rc<dyn IXamlAstNode>, reason: impl Into<String>) -> UnsupportedNode {
    UnsupportedNode {
        node_type_name: node.type_name().to_string(),
        reason: reason.into(),
        line: node.line(),
        position: node.position(),
    }
}

fn failed(node: &Rc<dyn IXamlAstNode>, error: XamlError) -> UnsupportedNode {
    unsupported(node, format!("the node could not be examined: {}", error.message()))
}

/// The Rust type of an emitted expression.
#[derive(Clone, Copy)]
enum Kind<'a> {
    /// The expression has exactly the Rust type `id`; `nullable` is the
    /// key of `Option<that type>` when the type has a nullable form.
    Exact { id: TypeKey<'a>, nullable: Option<TypeKey<'a>> },
    /// The expression is a local holding `Ref<class>`.
    Class(&'a dyn EmitClass),
    /// `{x:Null}`.
    Null,
    /// A `System.Type` value (`{x:Type}`): a class of the object model or a
    /// markup type. It has no Rust form of its own: it is written in the
    /// representation the destination declares ([`Emitter::coerce`]).
    SystemType { class: Option<&'a dyn EmitClass>, markup: Option<&'a dyn EmitMarkup>, primitive: Option<&'static str> },
}

struct Typed<'a> {
    expr: String,
    kind: Kind<'a>,
}

/// `snake_case` of a class name, for the names of locals only (the names
/// of Rust items always come from metadata): a word starts at an upper-case
/// letter that follows a lower-case letter or a digit, and at the last
/// upper-case letter of a run that is followed by a lower-case letter.
fn snake_case(name: &str) -> String {
    let characters: Vec<char> = name.chars().collect();
    let mut result = String::with_capacity(name.len() + 4);
    for (index, &current) in characters.iter().enumerate() {
        if !current.is_ascii_alphanumeric() {
            result.push('_');
            continue;
        }
        if index > 0 && current.is_ascii_uppercase() {
            let previous = characters[index - 1];
            let next_is_lower = characters.get(index + 1).is_some_and(|next| next.is_ascii_lowercase());
            if previous.is_ascii_lowercase() || previous.is_ascii_digit() || (previous.is_ascii_uppercase() && next_is_lower)
            {
                result.push('_');
            }
        }
        result.push(current.to_ascii_lowercase());
    }
    result
}

/// A public Rust path from the registries as an absolute path
/// (`::ferroui_controls::Border`), which no item of the including module can
/// shadow.
fn absolute(path: &str) -> String {
    match path.starts_with("::") {
        true => path.to_string(),
        false => format!("::{path}"),
    }
}


/// `expr` as an owned value: a local is cloned (it may be used again), any other
/// expression is a temporary and is moved.
fn owned(expr: &str) -> String {
    match is_identifier(expr) {
        true => format!("::core::clone::Clone::clone(&{expr})"),
        false => expr.to_string(),
    }
}

/// Whether `text` is a plain identifier (the name of a local).
fn is_identifier(text: &str) -> bool {
    let mut characters = text.chars();
    match characters.next() {
        Some(first) if first.is_ascii_alphabetic() || first == '_' => {}
        _ => return false,
    }
    characters.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn f64_literal(value: f64) -> String {
    match value {
        _ if value.is_nan() => "::core::primitive::f64::NAN".to_string(),
        f64::INFINITY => "::core::primitive::f64::INFINITY".to_string(),
        f64::NEG_INFINITY => "::core::primitive::f64::NEG_INFINITY".to_string(),
        _ => format!("{value:?}_f64"),
    }
}

fn f32_literal(value: f32) -> String {
    match value {
        _ if value.is_nan() => "::core::primitive::f32::NAN".to_string(),
        f32::INFINITY => "::core::primitive::f32::INFINITY".to_string(),
        f32::NEG_INFINITY => "::core::primitive::f32::NEG_INFINITY".to_string(),
        _ => format!("{value:?}_f32"),
    }
}

/// The nodes that need the parent stack or have a node below them that
/// does (the decision of the interpreter's `ParentStackVisitor`): an object
/// initialisation of such a node pushes its object onto the parent stack of
/// the context.
struct ParentStackNodes {
    nodes: HashSet<usize>,
    parents: Vec<usize>,
}

impl IXamlAstVisitor for ParentStackNodes {
    fn visit(&mut self, node: Rc<dyn IXamlAstNode>) -> XamlResult<Rc<dyn IXamlAstNode>> {
        if node.as_needs_parent_stack().is_some_and(|n| n.needs_parent_stack()) {
            self.nodes.insert(node_address(&node));
            self.nodes.extend(self.parents.iter().copied());
        }
        Ok(node)
    }
    fn push(&mut self, node: Rc<dyn IXamlAstNode>) {
        self.parents.push(node_address(&node));
    }
    fn pop(&mut self) {
        self.parents.pop();
    }
}

/// A `System.Type` value in the representation the Rust type `target`
/// declares (`RuntimeTypeValue::to_declared` of the run-time loader): an
/// untyped target takes the class reference of a class of the object model
/// and the canonical handle of any other type; `&'static TypeInfo` the class
/// reference; [`ValueType`](ferroui_base::data::core::ValueType) and
/// `TypeId` the canonical handle; each also as `Option<_>`. `None` if the
/// type has no such representation.
/// The Rust type that holds an untyped value (`object`), as generated code names it: the
/// type `ValueType::object()` is the value type of.
const OBJECT_TYPE_NAME: &str = "::core::option::Option<::ferroui_base::BoxedValue>";

fn system_type_as(
    types: &dyn EmitTypes,
    class: Option<&dyn EmitClass>,
    markup: Option<&dyn EmitMarkup>,
    primitive: Option<&'static str>,
    target: TypeKey<'_>,
) -> Option<String> {
    let class_expr = match class {
        Some(class) => Some(format!("<{} as ::ferroui_base::StaticType>::TYPE", absolute(class.rust_path()?))),
        None => None,
    };
    let handle_expr = match (&class_expr, markup) {
        (Some(class_expr), _) => Some(format!("rt::class_handle({class_expr})")),
        (None, None) if primitive.is_some() => primitive.map(|name| format!("::ferroui_base::data::core::ValueType::of::<{name}>()")),
        (None, Some(markup)) => {
            let path = markup.rust_path()?;
            let qualified = match markup.rust_path_is_trait() {
                true => format!("dyn {}", absolute(path)),
                false => absolute(path),
            };
            markup.handles().first()?;
            Some(format!("rt::markup_handle(<{qualified} as ::ferroui_base::metadata::MarkupTyped>::MARKUP)"))
        }
        (None, None) => None,
    };
    if target == types.known(Known::Object) {
        return class_expr.or(handle_expr).map(|expr| format!("rt::boxed({expr})"));
    }
    if target == types.known(Known::Class) {
        return class_expr;
    }
    if target == types.known(Known::OptionClass) {
        return class_expr.map(|expr| format!("::core::option::Option::Some({expr})"));
    }
    if target == types.known(Known::ValueType) {
        return handle_expr;
    }
    if target == types.known(Known::OptionValueType) {
        return handle_expr.map(|expr| format!("::core::option::Option::Some({expr})"));
    }
    if target == types.known(Known::TypeId) {
        return handle_expr.map(|expr| format!("{expr}.id()"));
    }
    if target == types.known(Known::OptionTypeId) {
        return handle_expr.map(|expr| format!("::core::option::Option::Some({expr}.id())"));
    }
    None
}

/// Whether `type_` is a list of the runtime library that markup creates: `Some(Some(T))`
/// for `System.Collections.Generic.List<T>`, `Some(None)` for
/// `System.Collections.ArrayList`. The run-time loader creates one list type for both
/// (`RuntimeList`); an instantiation of `List<T>` a crate declares metadata for has a
/// declared constructor and is not asked.
fn runtime_list_element(type_: &Rc<dyn IXamlType>) -> Option<Option<Rc<dyn IXamlType>>> {
    if type_.full_name() == crate::core_table::ARRAY_LIST {
        return Some(None);
    }
    let definition = type_.generic_type_definition()?;
    if definition.full_name() != crate::core_table::LIST_DEFINITION {
        return None;
    }
    match type_.generic_arguments().as_slice() {
        [element_type] => Some(Some(element_type.clone())),
        _ => None,
    }
}

/// The values a property setter is performed with.
enum SetterValues<'v, 'a> {
    /// Only check that the statement can be written (no value is used).
    Checked,
    /// The setter takes no value (an unset-value setter).
    None,
    /// The evaluated value, of its static type, and its node.
    Typed(&'v Typed<'a>, &'v Rc<dyn IXamlAstNode>),
    /// The local holding the value in its untyped form (a choice at run
    /// time), and the node of the value.
    Untyped(&'v str, &'v Rc<dyn IXamlAstNode>),
}

/// The method of a direct call property setter (`XamlDirectCallPropertySetter`,
/// or the framework's `XamlIlDirectCallPropertySetter` of `Setter.Value`, a
/// method taking `object` called with the value of its static type).
fn direct_setter_method(setter: &Rc<dyn IXamlPropertySetter>) -> Option<&Rc<dyn IXamlMethod>> {
    let any = setter.as_any();
    Some(match any.downcast_ref::<XamlDirectCallPropertySetter>() {
        Some(direct) => direct.method(),
        None => &any.downcast_ref::<XamlIlDirectCallPropertySetter>()?.method,
    })
}

/// The declaration and invocation form of a non-routed event subscription.
struct SubscribedEvent {
    declaring: Rc<dyn IXamlType>,
    name: String,
    is_static: bool,
    /// The event declares a remover, which finds a handler by its method and target.
    paired: bool,
}

/// The event a direct call property setter subscribes to, when its method is the
/// subscription of an event of its declaring type (`add_Name`): the declaring type and the
/// name of the event.
fn subscribed_event(setter: &Rc<dyn IXamlPropertySetter>) -> Option<SubscribedEvent> {
    let method = setter.as_any().downcast_ref::<XamlDirectCallPropertySetter>()?.method();
    let declaring = method.declaring_type();
    let event = declaring
        .events()
        .into_iter()
        .find(|event| event.add().is_some_and(|add| node_address(&add) == node_address(method)))?;
    let paired = event.remove().is_some();
    Some(SubscribedEvent { declaring, name: event.name(), is_static: method.is_static(), paired })
}

/// The call `call` of a member; a `fallible` member's error is the load
/// error of the run-time loader at `node` (`rt::invoked`: the exception that
/// wraps the exception of an invoked member).
fn invoked(call: String, fallible: bool, node: &Rc<dyn IXamlAstNode>) -> String {
    match fallible {
        true => format!("rt::invoked({call}, {}, {})?", node.line(), node.position()),
        false => call,
    }
}

/// The statements of a setter added to a style (`<Setter Property=".." Value=".."/>` in a
/// style or a control theme) as the shared helpers of `rt` write them: `lines` are the
/// statements the emitter wrote for the setter, `call` is the call of `StyleBase.Add` with
/// it. The helpers make the same calls of the typed functions in the same order
/// (`Setter::__markup_new_0`, `context.push_parent` if the setter is on the parent stack,
/// `Setter::__markup_set_Property`, the statements of the value, `Setter::__markup_set_Value`
/// with `rt::setter_value`, `context.pop_parent`, `StyleBase::__markup_Add_0`):
///
/// - a value without statements of its own: `rt::add_setter(style, property, value)`;
/// - otherwise `let setter = rt::new_setter(property)` before the statements of the value
///   and `rt::add_setter_value(style, &setter, value)` after them, with
///   `rt::new_setter_with_parent` and `rt::add_setter_value_with_parent` for a setter on the
///   parent stack.
///
/// `None` (the statements are kept as they are) for any other shape: another constructor,
/// another order of the members, a member call that can fail, a value that names the setter.
fn fused_setter_add(types: &dyn EmitTypes, lines: &[String], call: &str) -> Option<Vec<String>> {
    let setter = types.framework_path(FrameworkType::Setter)?;
    let style_base = types.framework_path(FrameworkType::StyleBase)?;
    let setter_base = types.framework_path(FrameworkType::SetterBase)?;
    let statements: Vec<&str> = lines.iter().map(|line| line.strip_prefix("    ").unwrap_or(line)).collect();
    let (first, mut rest) = statements.split_first()?;
    let local = first.strip_prefix("let ")?.strip_suffix(&format!(" = {setter}::__markup_new_0();"))?;
    if !is_identifier(local) {
        return None;
    }
    let style = call
        .strip_prefix(&format!("{style_base}::__markup_Add_0("))?
        .strip_suffix(&format!(", ::core::clone::Clone::clone(&{local}) as ::std::rc::Rc<dyn {setter_base}>)"))?;
    if !is_plain_borrow(style) {
        return None;
    }
    let push = format!("context.push_parent(rt::to_value({local}.clone()));");
    let with_parent = rest.first() == Some(&push.as_str());
    if with_parent {
        rest = &rest[1..];
        if rest.last() != Some(&"context.pop_parent();") {
            return None;
        }
        rest = &rest[..rest.len() - 1];
    }
    // The marker of `Property`, its assignment, the marker of `Value`.
    let [property_marker, set_property, value_marker, rest @ ..] = rest else { return None };
    if !property_marker.starts_with("// ") || !value_marker.starts_with("// ") {
        return None;
    }
    let property = set_property
        .strip_prefix(&format!("{setter}::__markup_set_Property(&{local}, ::core::option::Option::Some("))?
        .strip_suffix("));")?;
    let (set_value, value_statements) = rest.split_last()?;
    let value = set_value
        .strip_prefix(&format!("{setter}::__markup_set_Value(&{local}, rt::setter_value(&{local}, "))?
        .strip_suffix("));")?;
    let names_local = |text: &str| {
        text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).any(|word| word == local)
    };
    if names_local(property) || names_local(value) || value_statements.iter().any(|statement| names_local(statement)) {
        return None;
    }
    let mut fused = Vec::with_capacity(value_statements.len() + 3);
    if with_parent {
        if let Some(key) = dynamic_resource_setter_value(types, value_statements, value) {
            fused.push(format!("    {value_marker}"));
            fused.push(format!("    rt::add_dynamic_resource_setter_with_parent(&context, {style}, {property}, {key});"));
            return Some(fused);
        }
    }
    if value_statements.is_empty() && !with_parent {
        fused.push(format!("    rt::add_setter({style}, {property}, {value});"));
        return Some(fused);
    }
    let suffix = if with_parent { "_with_parent" } else { "" };
    let context = if with_parent { "&context, " } else { "" };
    fused.push(format!("    let {local} = rt::new_setter{suffix}({context}{property});"));
    fused.push(format!("    {value_marker}"));
    fused.extend(value_statements.iter().map(|statement| format!("    {statement}")));
    fused.push(format!("    rt::add_setter_value{suffix}({context}{style}, &{local}, {value});"));
    Some(fused)
}

/// The body of deferred content that is `{StaticResource key}` alone (a resource of a dictionary
/// that names another resource) as the shared helper of `rt` writes it: `lines` are the
/// statements the emitter wrote for the body and `returned` its value. The helper
/// `rt::static_resource_content(service_provider, &DOCUMENT, key, line, position)` creates the
/// context of the build, the extension (`StaticResourceExtension::__markup_new_0`), sets its
/// `ResourceKey` and calls `ProvideValue` with the context, with the error of an invoked member
/// at the position, as the statements do. The marker of `ResourceKey` is kept.
///
/// `None` (the statements are kept as they are) for any other shape: the constructor with the
/// key, other members, another service provider.
fn fused_static_resource_content(types: &dyn EmitTypes, lines: &[String], returned: &str, document: &str) -> Option<Vec<String>> {
    let extension = types.framework_path(FrameworkType::StaticResourceExtension)?;
    let StaticResourceAlias { marker, key, line, column } = static_resource_alias(&extension, lines, returned)?;
    Some(vec![
        format!("    {marker}"),
        format!("    rt::static_resource_content(service_provider, &{document}, {key}, {line}, {column})"),
    ])
}

/// The parts of a body that is `{StaticResource key}` alone ([`static_resource_alias`]): the
/// marker of `ResourceKey`, the key (a Rust string literal) and the position of `ProvideValue`.
struct StaticResourceAlias<'s> {
    marker: &'s str,
    key: &'s str,
    line: &'s str,
    column: &'s str,
}

/// The parts of the body `lines`, returning `returned`, of deferred content that is
/// `{StaticResource key}` alone, with `extension` the path of `StaticResourceExtension`: the
/// extension created, its `ResourceKey` set to a text, `ProvideValue` with the context. `None`
/// for any other body.
fn static_resource_alias<'s>(extension: &str, lines: &'s [String], returned: &str) -> Option<StaticResourceAlias<'s>> {
    let statements: Vec<&str> = lines.iter().map(|line| line.strip_prefix("    ").unwrap_or(line)).collect();
    let &[create, marker, set_key, provide] = statements.as_slice() else { return None };
    if create != format!("let static_resource_extension_0 = {extension}::__markup_new_0();") || !marker.starts_with("// ") {
        return None;
    }
    let key = set_key
        .strip_prefix(&format!("{extension}::__markup_set_ResourceKey(&static_resource_extension_0, rt::string_object("))?
        .strip_suffix("));")?;
    let position = provide
        .strip_prefix(&format!(
            "let provided_0 = rt::invoked({extension}::__markup_ProvideValue_0(&static_resource_extension_0, rt::service_provider(&context)), "
        ))?
        .strip_suffix(")?;")?;
    let (line, column) = position.split_once(", ")?;
    if !is_string_literal(key) || line.parse::<i32>().is_err() || column.parse::<i32>().is_err() || returned != "rt::to_value(provided_0)" {
        return None;
    }
    Some(StaticResourceAlias { marker, key, line, column })
}

/// The literal of `::std::string::String::from("..")`, the form in which the emitter writes text
/// of the markup: the string literal alone, `None` for any other expression.
fn string_literal_of(expr: &str) -> Option<&str> {
    let literal = expr.strip_prefix("::std::string::String::from(")?.strip_suffix(')')?;
    is_string_literal(literal).then_some(literal)
}

/// Whether `text` is one Rust string literal (`"..."` with escapes, as `rust_string_literal`
/// writes it) and nothing else.
fn is_string_literal(text: &str) -> bool {
    let Some(inner) = text.strip_prefix('"').and_then(|rest| rest.strip_suffix('"')) else { return false };
    let mut escaped = false;
    for c in inner.chars() {
        match (escaped, c) {
            (true, _) => escaped = false,
            (false, '\\') => escaped = true,
            (false, '"') => return false,
            _ => {}
        }
    }
    !escaped
}

/// The key of a setter value that is `{DynamicResource key}`, as the statements of the value
/// write it (the extension created with the key, `ProvideValue` with `Setter.Value` as the
/// provide-value target property) and `value`, the provided value as an object: the setter is
/// then one call of `rt::add_dynamic_resource_setter_with_parent`, which makes those calls in
/// the same order. `None` for any other value.
fn dynamic_resource_setter_value<'s>(types: &dyn EmitTypes, statements: &[&'s str], value: &str) -> Option<&'s str> {
    let extension = types.framework_path(FrameworkType::DynamicResourceExtension)?;
    let [create, provide] = statements else { return None };
    let (local, key) = keyed_resource_extension(&extension, *create)?;
    let (provided, target) = provided_value(&extension, local, *provide)?;
    (target == "rt::setter_value_property()" && value == format!("rt::to_object(::core::clone::Clone::clone(&{provided}))"))
        .then_some(key)
}

/// `let <local> = DynamicResourceExtension::__markup_new_1(rt::string_object(<key>));`: the
/// local and the key.
fn keyed_resource_extension<'s>(extension: &str, statement: &'s str) -> Option<(&'s str, &'s str)> {
    let (local, created) = statement.strip_prefix("let ")?.split_once(" = ")?;
    let key = created.strip_prefix(&format!("{extension}::__markup_new_1(rt::string_object("))?.strip_suffix("));")?;
    (is_identifier(local) && is_string_literal(key)).then_some((local, key))
}

/// `let <provided> = rt::provide_value(&context, <target>, &<local>, <extension>::__markup_ProvideValue_0);`:
/// the local of the provided value and the provide-value target property.
fn provided_value<'s>(extension: &str, local: &str, statement: &'s str) -> Option<(&'s str, &'s str)> {
    let (provided, call) = statement.strip_prefix("let ")?.split_once(" = ")?;
    let target = call
        .strip_prefix("rt::provide_value(&context, ")?
        .strip_suffix(&format!(", &{local}, {extension}::__markup_ProvideValue_0);"))?;
    is_identifier(provided).then_some((provided, target))
}

/// The binding setter of a registered property whose value is `{DynamicResource key}`, as the
/// shared helper of `rt` writes it: `lines` end with the statements of the value (the extension
/// created with the key, `ProvideValue` with the property as the provide-value target property)
/// and `statement` is the call of `rt::bind` with the provided value.
/// `rt::bind_dynamic_resource(&context, target, property, key, line, position)` makes the same
/// calls in the same order. `None` (the statements are kept) for any other shape.
fn fused_dynamic_resource_bind(types: &dyn EmitTypes, lines: &[String], statement: &str) -> Option<String> {
    let extension = types.framework_path(FrameworkType::DynamicResourceExtension)?;
    let [.., create, provide] = lines else { return None };
    let (local, key) = keyed_resource_extension(&extension, create.strip_prefix("    ")?)?;
    let (provided, target) = provided_value(&extension, local, provide.strip_prefix("    ")?)?;
    let property = target.strip_prefix("rt::property_value(")?.strip_suffix(')')?;
    let (object, rest) = statement.strip_prefix("rt::bind(")?.split_once(".upcast_ref::<::ferroui_base::FerroObject>(), ")?;
    let (line, column) = rest.strip_prefix(&format!("{property}, {provided}, "))?.strip_suffix(")?;")?.split_once(", ")?;
    if !is_identifier(object) || line.parse::<i32>().is_err() || column.parse::<i32>().is_err() {
        return None;
    }
    Some(format!(
        "rt::bind_dynamic_resource(&context, {object}.upcast_ref::<::ferroui_base::FerroObject>(), {property}, {key}, {line}, {column})?;"
    ))
}

/// The binding setter of a registered property whose value is `{TemplateBinding source}`, as the
/// shared helper of `rt` writes it: `lines` end with the statements of the value (the binding
/// created for the property of the templated parent, `ProvideValue`) and `statement` is the call
/// of `rt::bind` with the provided binding. `rt::bind_template_binding(target, property, source,
/// line, position)` makes the same calls in the same order. `None` (the statements are kept) for
/// any other shape.
fn fused_template_binding_bind(types: &dyn EmitTypes, lines: &[String], statement: &str, source_first: bool) -> Option<String> {
    let template_binding = types.framework_path(FrameworkType::TemplateBinding)?;
    let [.., create, provide] = lines else { return None };
    let (local, source) = create.strip_prefix("    let ")?.split_once(" = ")?;
    let source = source.strip_prefix(&format!("{template_binding}::__markup_new_1("))?.strip_suffix(");")?;
    let (provided, call) = provide.strip_prefix("    let ")?.split_once(" = ")?;
    if call != format!("{template_binding}::__markup_ProvideValue_0(&{local});") {
        return None;
    }
    let source_path = source.strip_prefix("rt::property(")?.strip_suffix(')')?;
    let (object, rest) = statement.strip_prefix("rt::bind(")?.split_once(".upcast_ref::<::ferroui_base::FerroObject>(), ")?;
    let (property, rest) = rest.split_once(&format!(", {provided}, "))?;
    let (line, column) = rest.strip_suffix(")?;")?.split_once(", ")?;
    let plain_call = |text: &str| text.starts_with("::") && text.ends_with("()") && !text[..text.len() - 2].contains(['(', ')', ' ']);
    if !is_identifier(local) || !is_identifier(provided) || !is_identifier(object) || !plain_call(source_path) || !plain_call(property)
        || line.parse::<i32>().is_err() || column.parse::<i32>().is_err()
    {
        return None;
    }
    let receiver = format!("{object}.upcast_ref::<::ferroui_base::FerroObject>()");
    Some(if source_first {
        format!("rt::bind_template_binding_from({receiver}, {source}, {property}, {line}, {column})?;")
    } else {
        format!("rt::bind_template_binding({receiver}, {property}, {source}, {line}, {column})?;")
    })
}

/// The body of deferred content written as native code, with each value a template gives a registered property as a call
/// of `FerroObject::set_template_value`: the value with the priority of a template, without the handle that takes it
/// away again, which no statement keeps. The local of a priority that nothing else names goes with it. Runs last, so
/// that everything else reads the statements as they were.
fn template_values(lines: Vec<String>) -> Vec<String> {
    const PRIORITY: &str = "::ferroui_base::data::BindingPriority::Template";
    let local_of = |line: &str| -> Option<String> {
        let (name, value) = line.trim_start().strip_prefix("let ")?.split_once(" = ")?;
        (value.strip_suffix(';')? == PRIORITY).then(|| name.to_owned())
    };
    let priorities: HashMap<String, usize> = lines.iter().filter_map(|line| local_of(line)).map(|name| (name, 0)).collect();
    let mut uses = priorities;
    let mut body = Vec::with_capacity(lines.len());
    for line in lines {
        let statement = line.trim_start();
        let written = (|| {
            let (target, call) = statement.split_once(".set_value_with_priority(")?;
            let (arguments, priority) = call.strip_suffix(");")?.rsplit_once(", ")?;
            let is_template = priority == PRIORITY || uses.contains_key(priority);
            let indent = &line[..line.len() - statement.len()];
            (is_identifier(target) && is_template).then(|| format!("{indent}{target}.set_template_value({arguments});"))
        })();
        let line = written.unwrap_or(line);
        if !line.trim_start().starts_with("//") && local_of(&line).is_none() {
            for name in identifiers(&line) {
                if let Some(count) = uses.get_mut(&name) {
                    *count += 1;
                }
            }
        }
        body.push(line);
    }
    body.retain(|line| local_of(line).is_none_or(|name| uses[&name] > 0));
    body
}

/// The body of deferred content written as native code, with each value of
/// `{StaticResource key}` for a registered property as one call of the shared helper of `rt`
/// (#568): the three statements of the value (the extension created with the key,
/// `rt::provide_value_invoked` with the property as the provide-value target property, the
/// provided value held as a node value) are `rt::static_resource_value(&context, property, key,
/// line, position)?`, which makes the same calls in the same order. The statement that assigns
/// the value (the setter chosen at run time) stays. Runs after the shapes of the row tables and
/// of the control themes were read, so that they read the statements as they were.
fn shared_static_resource_values(types: &dyn EmitTypes, lines: Vec<String>) -> Vec<String> {
    let Some(extension) = types.framework_path(FrameworkType::StaticResourceExtension) else { return lines };
    let create = format!("{extension}::__markup_new_1(rt::string_object(");
    if !lines.iter().any(|line| line.contains(&create)) {
        return lines;
    }
    let mut uses: HashMap<String, usize> = HashMap::new();
    for line in lines.iter().filter(|line| !line.trim_start().starts_with("//")) {
        for name in identifiers(line) {
            *uses.entry(name).or_default() += 1;
        }
    }
    let mut body = Vec::with_capacity(lines.len());
    let mut index = 0;
    while index < lines.len() {
        let window = lines.get(index..index + 3);
        let fused = window.and_then(|window| fused_static_resource_value(&extension, window, &uses));
        if let Some(fused) = fused {
            body.push(fused);
            index += 3;
        } else {
            body.push(lines[index].clone());
            index += 1;
        }
    }
    body
}

/// The call of `rt::static_resource_value` for `window` if it is the three statements of a
/// `{StaticResource}` value for a registered property ([`shared_static_resource_values`]) whose
/// extension and provided value no other statement names.
fn fused_static_resource_value(extension: &str, window: &[String], uses: &HashMap<String, usize>) -> Option<String> {
    let [create, provide, value] = window else { return None };
    let indent = &create[..create.len() - create.trim_start().len()];
    let (local, created) = create.strip_prefix(indent)?.strip_prefix("let ")?.split_once(" = ")?;
    let key = created.strip_prefix(&format!("{extension}::__markup_new_1(rt::string_object("))?.strip_suffix("));")?;
    let (provided, call) = provide.strip_prefix(indent)?.strip_prefix("let ")?.split_once(" = ")?;
    let arguments = call.strip_prefix("rt::provide_value_invoked(&context, rt::property_value(")?;
    let (property, rest) = arguments.split_once("), &")?;
    let rest = rest.strip_prefix(&format!("{local}, {extension}::__markup_ProvideValue_0, "))?;
    let (line, column) = rest.strip_suffix(")?;")?.split_once(", ")?;
    let (held, converted) =
        value.strip_prefix(indent)?.strip_prefix("let ")?.split_once(": ::ferroui_base::metadata::MarkupValue = ")?;
    let plain_call = |text: &str| {
        text.starts_with("::") && text.ends_with("()") && !text[..text.len() - 2].contains(['(', ')', ' '])
    };
    let named_once = |name: &str| uses.get(name) == Some(&2);
    if converted != format!("rt::to_value({provided});")
        || ![local, provided, held].into_iter().all(is_identifier)
        || !is_string_literal(key)
        || !plain_call(property)
        || line.parse::<i32>().is_err()
        || column.parse::<i32>().is_err()
        || !named_once(local)
        || !named_once(provided)
    {
        return None;
    }
    Some(format!(
        "{indent}let {held}: ::ferroui_base::metadata::MarkupValue = \
         rt::static_resource_value(&context, {property}, {key}, {line}, {column})?;"
    ))
}

/// The Rust path of the markup extension of `{CompiledBinding}`, as the type systems of the
/// emitter name it.
const COMPILED_BINDING_EXTENSION: &str = "::ferroui_markup_xaml::markup_extensions::CompiledBindingExtension";

/// The class whose members a [`COMPILED_BINDING_EXTENSION`] inherits, and which it provides.
const COMPILED_BINDING: &str = "::ferroui_base::data::CompiledBinding";

const CLEAR_TARGET_PROPERTY: &str = "context.set_target_property(::core::option::Option::None);";

/// The body of deferred content written as native code, where a `{CompiledBinding}` is described in the binding it provides:
/// the extension is a binding, and gives a copy of itself with the anchor of its place. Where no other statement names the
/// extension, the binding is described at once and gets the anchor (`rt::provided_binding`). A binding that a setter takes at
/// once is one call before that ([`fused_compiled_binding_bind`]).
fn described_bindings(lines: Vec<String>) -> Vec<String> {
    let created = format!(" = {COMPILED_BINDING_EXTENSION}::__markup_new_");
    let mut written: HashMap<usize, Option<String>> = HashMap::new();
    for (start, line) in lines.iter().enumerate() {
        let local = line.trim_start().strip_prefix("let ").and_then(|line| line.split_once(&created));
        if let Some(statements) = local.and_then(|(local, _)| described_binding(&lines, start, local)) {
            written.extend(statements);
        }
    }
    let line_at = |(index, line)| written.remove(&index).unwrap_or(Some(line));
    lines.into_iter().enumerate().filter_map(line_at).collect()
}

/// The statements of [`described_bindings`] for the extension that the line `start` of `lines` creates in `local`, each with
/// the line it replaces (`None` where the line goes). `None` for the whole if a statement does anything else with the
/// extension than to set an inherited member and to have it provide its value.
fn described_binding(lines: &[String], start: usize, local: &str) -> Option<Vec<(usize, Option<String>)>> {
    let member = format!("{COMPILED_BINDING}::__markup_set_");
    let extension = format!("(&rt::cast(::core::clone::Clone::clone(&{local}), ");
    let provide = format!(
        " = {COMPILED_BINDING_EXTENSION}::__markup_ProvideValue_0(&{local}, \
         ::core::option::Option::Some(rt::service_provider(&context)));"
    );
    let is_local = |name: &String| name == local;
    let mut statements = vec![(start, Some(lines[start].replacen(COMPILED_BINDING_EXTENSION, COMPILED_BINDING, 1)))];
    let mut is_provided = false;
    for (index, line) in lines.iter().enumerate().skip(start + 1) {
        if line.trim_start().starts_with("//") || !identifiers(line).iter().any(is_local) {
            continue;
        }
        if is_provided {
            return None;
        }
        if let Some((provided, "")) = line.split_once(&provide) {
            let sets_property = |line: &str| line.starts_with("context.set_target_property(") && line != CLEAR_TARGET_PROPERTY;
            let is_set = sets_property(lines[index - 1].trim_start());
            let is_cleared = lines.get(index + 1).is_some_and(|line| line.trim_start() == CLEAR_TARGET_PROPERTY);
            if is_set != is_cleared {
                return None;
            }
            if is_set {
                statements.extend([(index - 1, None), (index + 1, None)]);
            }
            statements.push((index, Some(format!("{provided} = rt::provided_binding(&context, &{local});"))));
            is_provided = true;
            continue;
        }
        let (set, rest) = line.split_once(&extension)?;
        let (position, value) = rest.split_once(")?, ")?;
        let is_position = position.split(", ").all(|number| number.parse::<i32>().is_ok());
        if !set.trim_start().starts_with(&member) || !is_position || identifiers(value).iter().any(is_local) {
            return None;
        }
        statements.push((index, Some(format!("{set}(&{local}, {value}"))));
    }
    is_provided.then_some(statements)
}

/// The binding setter of a registered property whose value is `{CompiledBinding path}` with no
/// other member of the extension set, as the shared helper of `rt` writes it: `lines` end with
/// the statements of the value (the extension created with the path, the property set as the
/// provide-value target property, `ProvideValue` with the context as the service provider, the
/// target property cleared) and `statement` is the call of `rt::bind` with the provided binding.
/// `rt::bind_compiled_binding(&context, target, property, path, line, position)` makes the same
/// calls in the same order. `None` (the statements are kept) for any other shape.
fn fused_compiled_binding_bind(lines: &[String], statement: &str) -> Option<String> {
    let [.., create, target, provide, clear] = lines else { return None };
    let (local, created) = create.strip_prefix("    let ")?.split_once(" = ")?;
    let path = created.strip_prefix(&format!("{COMPILED_BINDING_EXTENSION}::__markup_new_1("))?.strip_suffix(");")?;
    let property = target.strip_prefix("    context.set_target_property(rt::property_value(")?.strip_suffix("));")?;
    let (provided, call) = provide.strip_prefix("    let ")?.split_once(" = ")?;
    let provide_value = format!(
        "{COMPILED_BINDING_EXTENSION}::__markup_ProvideValue_0(&{local}, \
         ::core::option::Option::Some(rt::service_provider(&context)));"
    );
    if call != provide_value || clear.trim_start() != CLEAR_TARGET_PROPERTY {
        return None;
    }
    let receiver = ".upcast_ref::<::ferroui_base::FerroObject>(), ";
    let (object, rest) = statement.strip_prefix("rt::bind(")?.split_once(receiver)?;
    let rest = rest.strip_prefix(&format!("{property}, {provided}, "))?;
    let (line, column) = rest.strip_suffix(")?;")?.split_once(", ")?;
    let plain_call = |text: &str| {
        text.starts_with("::") && text.ends_with("()") && !text[..text.len() - 2].contains(['(', ')', ' '])
    };
    let path_local = path.strip_suffix(".clone()")?;
    if !is_identifier(local) || !is_identifier(provided) || !is_identifier(object) || !is_identifier(path_local)
        || !plain_call(property) || line.parse::<i32>().is_err() || column.parse::<i32>().is_err()
    {
        return None;
    }
    Some(format!(
        "rt::bind_compiled_binding(&context, {object}.upcast_ref::<::ferroui_base::FerroObject>(), \
         {property}, {path}, {line}, {column})?;"
    ))
}

/// A deferred resource added to a resource dictionary under a text key, as the shared helper of
/// `rt` writes it: `last` is the statement that created the deferred content `local`
/// (`rt::defer`) and `call` the call of `ResourceDictionary.AddDeferred` with it, both at one
/// position. `rt::add_deferred_resource(dictionary, key, type, &context, build, line, position)`
/// makes the same calls in the same order. `None` (the statements are kept) for any other shape.
fn fused_deferred_resource_add(types: &dyn EmitTypes, last: &str, local: &str, call: &str) -> Option<String> {
    let dictionary_type = types.framework_path(FrameworkType::ResourceDictionary)?;
    let deferred_content = types.framework_path(FrameworkType::DeferredContent)?;
    let deferred = last.strip_prefix(&format!("    let {local} = rt::defer("))?.strip_suffix(")?;")?;
    let (result_type, rest) = deferred.split_once(", &context, ")?;
    let (build, position) = rest.split_once(", ")?;
    let rest = call.strip_prefix(&format!("rt::invoked({dictionary_type}::__markup_AddDeferred_1("))?;
    let rest = rest.strip_suffix(&format!(", ::core::clone::Clone::clone(&{local}) as ::std::rc::Rc<dyn {deferred_content}>), {position})?"))?;
    let (dictionary, key) = rest.split_once(", rt::string_object(")?;
    let key = key.strip_suffix(')')?;
    if !is_identifier(local) || !is_identifier(build) || !is_plain_borrow(dictionary) || !is_string_literal(key) {
        return None;
    }
    Some(format!("rt::add_deferred_resource({dictionary}, {key}, {result_type}, &context, {build}, {position})?;"))
}

ferroui_base::ferro_thread_local! {
    /// Whether the emitter resolves declared properties at compile time
    /// ([`set_compile_time_declared_properties`]).
    static COMPILE_TIME_DECLARED_PROPERTIES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Turns on (or off) the resolution of the declared properties of `rt::clr_property_info` and
/// `rt::path_property` at compile time on this thread (#603), and returns what it was: the emitter
/// then writes `rt::declared_clr_property_info` and `rt::declared_path_property` with the position
/// of the property in its declaration, where the type system knows it, and the run-time helpers
/// take the property at that position instead of searching the declaration by its name (they still
/// find it by name when the declaration changed since). Off by default, so that the checked-in
/// generated files stay what they are; a host turns it on around a compilation, and the files it
/// writes are then to be regenerated.
pub fn set_compile_time_declared_properties(enabled: bool) -> bool {
    COMPILE_TIME_DECLARED_PROPERTIES.with(|cell| cell.replace(enabled))
}

fn compile_time_declared_properties() -> bool {
    COMPILE_TIME_DECLARED_PROPERTIES.with(std::cell::Cell::get)
}

ferroui_base::ferro_thread_local! {
    /// Whether the emitter writes the plain properties of compiled binding paths through the typed
    /// functions of their declarations ([`set_typed_path_properties`]).
    static TYPED_PATH_PROPERTIES: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

/// Turns off (or on) the plain properties of compiled binding paths written through the typed
/// functions of their declarations on this thread (#1492), and returns what it was. On, the
/// default, the emitter writes `rt::typed_path_property` wherever the declaration of the property
/// has typed accessor functions, and the by-name forms (`rt::path_property`, or
/// `rt::declared_path_property` with [`set_compile_time_declared_properties`]) only for the other
/// properties. Off, every plain property of a path is written by name, as before #1492.
pub fn set_typed_path_properties(enabled: bool) -> bool {
    TYPED_PATH_PROPERTIES.with(|cell| cell.replace(enabled))
}

fn typed_path_properties() -> bool {
    TYPED_PATH_PROPERTIES.with(std::cell::Cell::get)
}

/// The arguments of `rt::clr_property_info` for `Setter.Value`, which
/// `rt::setter_value_property()` passes.
const SETTER_VALUE_PROPERTY_INFO_ARGUMENTS: &str =
    "<::ferroui_base::styling::Setter as ::ferroui_base::metadata::MarkupTyped>::MARKUP, \"Value\", false, ::ferroui_base::data::core::ValueType::object(), false";

/// The arguments of `rt::clr_property_info` for a member of a binding.
macro_rules! binding_member_arguments {
    ($owner:literal, $name:literal, $handle:literal) => {
        concat!(
            "<::ferroui_base::data::",
            $owner,
            " as ::ferroui_base::metadata::MarkupTyped>::MARKUP, \"",
            $name,
            "\", false, rt::markup_handle(<",
            $handle,
            " as ::ferroui_base::metadata::MarkupTyped>::MARKUP), false"
        )
    };
}

/// The members of a binding that are the target property of a nested markup extension, and the
/// helper that describes each from the member alone (#603): the same description, without naming
/// the declaration of the binding or of the type of the member.
const BINDING_TARGET_PROPERTIES: [(&str, &str); 5] = [
    (
        binding_member_arguments!(
            "TemplateBinding",
            "Converter",
            "dyn ::ferroui_base::data::converters::IValueConverter"
        ),
        "rt::template_binding_converter_property()",
    ),
    (
        binding_member_arguments!(
            "CompiledBinding",
            "Converter",
            "dyn ::ferroui_base::data::converters::IValueConverter"
        ),
        "rt::compiled_binding_converter_property()",
    ),
    (
        binding_member_arguments!(
            "MultiBinding",
            "Bindings",
            "::ferroui_base::collections::FerroList<::std::rc::Rc<dyn ::ferroui_base::data::BindingBase>>"
        ),
        "rt::multi_binding_bindings_property()",
    ),
    (
        binding_member_arguments!(
            "MultiBinding",
            "Converter",
            "dyn ::ferroui_base::data::converters::IMultiValueConverter"
        ),
        "rt::multi_binding_converter_property()",
    ),
    (
        binding_member_arguments!("ReflectionBinding", "RelativeSource", "::ferroui_base::data::RelativeSource"),
        "rt::reflection_binding_relative_source_property()",
    ),
];

/// The helper of [`BINDING_TARGET_PROPERTIES`] for these arguments of `rt::clr_property_info`.
fn binding_target_property(arguments: &str) -> Option<&'static str> {
    BINDING_TARGET_PROPERTIES.iter().find(|(known, _)| *known == arguments).map(|(_, helper)| *helper)
}

/// Whether `text` borrows a local without evaluating anything: `&local`, or
/// `local.upcast_ref::<Base>()`.
fn is_plain_borrow(text: &str) -> bool {
    if let Some(local) = text.strip_prefix('&') {
        return is_identifier(local);
    }
    match text.split_once(".upcast_ref::<") {
        Some((local, rest)) => {
            is_identifier(local) && rest.strip_suffix(">()").is_some_and(|path| !path.contains(['(', ')']))
        }
        None => false,
    }
}

/// A borrow of the expression `text`: a cast (`value as Rc<dyn Contract>`, see
/// `coerce_to_contract`) is parenthesised, `&` binds tighter than `as`.
fn borrowed(text: &str) -> String {
    match text.contains(" as ") {
        true => format!("&({text})"),
        false => format!("&{text}"),
    }
}

/// The value held untyped in `local` as the argument `index` of `member`
/// (`rt::exact`, its type inferred from where it goes).
fn untyped_argument(local: &str, member: &str, index: usize, node: &Rc<dyn IXamlAstNode>) -> String {
    format!(
        "rt::exact({local}.clone(), {}, {index}, {}, {})?",
        rust_string_literal(member),
        node.line(),
        node.position()
    )
}

/// The ticks of a time span literal: `TimeSpan.FromTicks(ticks)` of a constant, what the
/// compiler makes of the text of a time span (`FerroXamlIlLanguageParseIntrinsics`).
fn time_span_literal(node: &Rc<dyn IXamlAstNode>) -> Option<i64> {
    let call = node.as_method_call_base_node()?;
    let method = call.method.borrow().clone();
    if method.name() != "FromTicks" || !method.declaring_type().is("System", "TimeSpan") {
        return None;
    }
    let arguments = call.arguments.borrow().clone();
    let [argument] = arguments.as_slice() else { return None };
    let constant = argument.clone().as_node().cast::<XamlConstantNode>()?;
    match &constant.constant {
        XamlValue::Int64(ticks) => Some(*ticks),
        _ => None,
    }
}

/// The text of a URI literal: `new Uri(text, kind)` of two constants, what the compiler makes
/// of the text of a URI (`FerroXamlIlLanguageParseIntrinsics`).
fn uri_literal(n: &XamlAstNewClrObjectNode) -> Option<String> {
    let type_ = n.type_.borrow().get_clr_type().ok()?;
    if !type_.is("System", "Uri") {
        return None;
    }
    let arguments = n.arguments.borrow().clone();
    let [text, kind] = arguments.as_slice() else { return None };
    let text = text.clone().as_node().cast::<XamlConstantNode>()?;
    let kind = kind.clone().as_node().cast::<XamlConstantNode>()?;
    match (&text.constant, &kind.constant) {
        (XamlValue::String(text), XamlValue::Int32(_)) => Some(text.clone()),
        _ => None,
    }
}

/// The commands of a path data literal (#603): `StreamGeometry.Parse(text)` or
/// `Geometry.Parse(text)` of a text, what the compiler makes of the path data of a geometry
/// (`Data="M 0 0 L 10 10"`), recorded with the parser of the run-time library
/// ([`PathCommand::record`](ferroui_base::media::PathCommand::record)) and written as the
/// elements of a constant table. `None` (the text is parsed when the document is loaded, and a
/// failure is the load error it is) for text the parser refuses and for a number a literal
/// cannot state.
fn path_data_literal(method: &Rc<dyn IXamlMethod>, arguments: &[Rc<dyn IXamlAstValueNode>]) -> Option<Vec<ferroui_base::media::PathCommand>> {
    use ferroui_base::media::PathCommand;
    let declaring = method.declaring_type();
    if method.name() != "Parse" || !(declaring.is("FerroUI.Media", "StreamGeometry") || declaring.is("FerroUI.Media", "Geometry")) {
        return None;
    }
    let [argument] = arguments else { return None };
    let text = argument.clone().as_node().cast::<XamlAstTextNode>()?.text();
    let commands = PathCommand::record(&text).ok()?;
    if !commands.iter().all(PathCommand::is_finite) {
        return None;
    }
    Some(commands)
}

fn native_path_commands(commands: &[ferroui_base::media::PathCommand]) -> String {
    use ferroui_base::media::{FillRule, PathCommand, SweepDirection};
    let number = |value: f64| format!("{value:?}_f64");
    let point = |point: ferroui_base::Point| format!("::ferroui_base::Point::new({}, {})", number(point.x), number(point.y));
    let command = |command: &PathCommand| -> String {
        const COMMAND: &str = "::ferroui_base::media::PathCommand";
        match *command {
            PathCommand::SetFillRule(fill_rule) => {
                let rule = match fill_rule {
                    FillRule::EvenOdd => "EvenOdd",
                    FillRule::NonZero => "NonZero",
                };
                format!("{COMMAND}::SetFillRule(::ferroui_base::media::FillRule::{rule})")
            }
            PathCommand::BeginFigure(start_point, is_filled) => format!("{COMMAND}::BeginFigure({}, {is_filled})", point(start_point)),
            PathCommand::LineTo(end_point, is_stroked) => format!("{COMMAND}::LineTo({}, {is_stroked})", point(end_point)),
            PathCommand::QuadraticBezierTo(control_point, end_point, is_stroked) => {
                format!("{COMMAND}::QuadraticBezierTo({}, {}, {is_stroked})", point(control_point), point(end_point))
            }
            PathCommand::CubicBezierTo(control_point1, control_point2, end_point, is_stroked) => format!(
                "{COMMAND}::CubicBezierTo({}, {}, {}, {is_stroked})",
                point(control_point1),
                point(control_point2),
                point(end_point)
            ),
            PathCommand::ArcTo(end_point, size, rotation_angle, is_large_arc, sweep_direction, is_stroked) => {
                let sweep = match sweep_direction {
                    SweepDirection::CounterClockwise => "CounterClockwise",
                    SweepDirection::Clockwise => "Clockwise",
                };
                format!(
                    "{COMMAND}::ArcTo({}, ::ferroui_base::Size::new({}, {}), {}, {is_large_arc}, ::ferroui_base::media::SweepDirection::{sweep}, {is_stroked})",
                    point(end_point),
                    number(size.width),
                    number(size.height),
                    number(rotation_angle)
                )
            }
            PathCommand::EndFigure(is_closed) => format!("{COMMAND}::EndFigure({is_closed})"),
        }
    };
    commands.iter().map(command).collect::<Vec<_>>().join(", ")
}

/// The text of a culture literal: `CultureInfo.Parse(text)` of a text, what the compiler
/// makes of the text of a culture (the parse of its markup metadata: an IETF language tag).
fn culture_literal(node: &Rc<dyn IXamlAstNode>) -> Option<String> {
    let call = node.as_method_call_base_node()?;
    let method = call.method.borrow().clone();
    if method.name() != "Parse" || !method.declaring_type().is("System.Globalization", "CultureInfo") {
        return None;
    }
    let arguments = call.arguments.borrow().clone();
    let [argument] = arguments.as_slice() else { return None };
    Some(argument.clone().as_node().cast::<XamlAstTextNode>()?.text())
}

struct Emitter<'a> {
    /// What the type system the document was transformed with states for the emitter.
    types: &'a dyn EmitTypes,
    configuration: &'a TransformerConfiguration,
    document_name: &'a str,
    lines: Vec<String>,
    /// The number of locals named after each class.
    local_names: HashMap<String, usize>,
    /// The compiler locals initialised so far, by the address of their node.
    compiler_locals: HashMap<usize, (String, Kind<'a>)>,
    /// The position of the node being emitted: where a failed conversion is reported.
    position: std::cell::Cell<(i32, i32)>,
    /// The nodes that need the parent stack, by address ([`ParentStackNodes`]).
    parent_stack_nodes: HashSet<usize>,
    /// The constant of the base URI and the namespace information of the
    /// document (`rt::DocumentInfo`): what every context of the document gets.
    document: String,
    /// Whether the statements written so far in the current scope (the
    /// build function, or the body of deferred content) use the context and
    /// the name scope.
    uses_context: bool,
    uses_name_scope: bool,
    /// The functions of the other documents of the group.
    documents: &'a DocumentFunctions<'a>,
    /// The property assignments being emitted, the innermost last: the
    /// property a markup extension provides its value for is the one of the
    /// innermost (the interpreter's nearest parent assignment node).
    assignments: Vec<Rc<XamlPropertyAssignmentNode>>,
    /// The name of the function being emitted: the build functions of its
    /// deferred content are named after it.
    function_name: &'a str,
    /// The build functions of the deferred content of the document, in the
    /// order their content appears in the document (a slot is reserved when
    /// the content starts, so nested content follows the content around it).
    deferred_functions: Vec<String>,
    /// The functions of the content that waits for its first reader, in the order of the objects it belongs to
    /// ([`Self::leave_content`]).
    content_functions: Vec<String>,
    /// The statements written for the object that is being initialised that add to a property whose content can
    /// wait.
    additions: Vec<on_demand::Addition>,
    /// The Rust types of the locals whose type the emitter states (`let` of
    /// an object created with its default constructor): what a part of a
    /// split function can be passed ([`split_into_parts`]).
    local_types: HashMap<String, String>,
    /// Lexical namespace meanings currently installed by generated RAII guards. Root-only
    /// documents emit exactly the existing fast path without additional context operations.
    namespace_aliases: HashMap<String, String>,
    root_namespace_aliases: HashMap<String, String>,
    /// Scoped tables are shared by the document's guards and deferred factories. A merged
    /// dictionary can contribute thousands of values with the same lexical declaration.
    namespace_tables: Vec<ScopedNamespaceTable>,
    /// The types the reflection-binding paths of the document name outside every unit of the
    /// theme ([`reflection_path_types_by_unit`]): every namespace table of the document gives
    /// each to the entry it is found through.
    path_types: Vec<PathType>,
    /// The types of the paths of each unit (#612, root D): an entry of a unit whose documents
    /// have such paths pushes a table with them around its code, and its deferred content
    /// builds with that table, so the document's table names no class only a unit's binding
    /// needs.
    unit_path_types: HashMap<u32, Vec<PathType>>,
    /// The types of the unit whose entry is being written, while it has paths.
    entry_path_types: Option<Vec<PathType>>,
    /// The locals that hold a time span literal ([`time_span_literal`]), with its ticks:
    /// a member that declares a `Duration` takes the literal only when it is not negative
    /// ([`Emitter::coerce_time_span_literal`]).
    time_span_literals: HashMap<String, i64>,
    /// The expressions of the URI literals of the document ([`uri_literal`]), with their
    /// text: a member that declares a `UriRef` or a `Url` takes the literal only when it is
    /// one ([`Emitter::refused_uri_literal`]).
    uri_literals: HashMap<String, String>,
    /// The locals that hold a culture literal ([`culture_literal`]), with its text: a member
    /// that declares a `Locale` takes the literal only when it is a BCP-47 tag
    /// ([`Emitter::refused_locale_literal`]).
    culture_literals: HashMap<String, String>,
    /// The paths of the framework types the rows of theme resources name (#568); `None` when
    /// the type system lacks one, and then nothing is written as rows.
    row_paths: Option<theme_rows::RowPaths>,
    /// The deferred content in one of the shapes of the rows, by the name of its build
    /// function, with the slot of the function ([`theme_rows::deferred_row`]).
    deferred_rows: HashMap<String, (usize, theme_rows::DeferredRow)>,
    /// The statements written so far that a row can replace, by their text
    /// ([`theme_rows::RowStatement`]).
    row_statements: HashMap<String, theme_rows::RowStatement>,
    resolved_calls: std::cell::RefCell<construction::Calls>,
    /// The row tables of the runs written as rows, in the order of their calls: the name of the
    /// table, the text of the document and the run ([`theme_rows::row_tables_in`]).
    row_tables: Vec<(String, String, theme_rows::RowRun)>,
    /// How deep the content being written is in deferred content: the entries of units are
    /// marked only at the top level, in the function of the document ([`theme_units`]).
    deferred_depth: usize,
    /// The tables of control themes and template bindings and the items they share (#568,
    /// [`theme_styles`]).
    theme_styles: theme_styles::StylePool,
    /// The theme dictionaries the body assigned a key outside every unit (#853,
    /// [`theme_units::ThemeUnitPlan::keys_in_runs`]), by the local that holds them.
    keyed_theme_dictionaries: HashSet<String>,
    /// The conditions of conditional namespaces tested around the code being written.
    load_conditions: Vec<xamlx::parsers::XamlLoadCondition>,
}

/// The tests [`Emitter::enter_load_conditions`] opened, and the compiler locals before them.
struct LoadConditionGuards<'a> {
    opened: usize,
    compiler_locals: HashMap<usize, (String, Kind<'a>)>,
}

struct ScopedNamespaceTable {
    aliases: HashMap<String, String>,
    /// The types of the unit's paths the table adds to the document's (#612, root D).
    unit_types: Option<Vec<PathType>>,
    name: String,
    source: String,
}

fn node_address<T: ?Sized>(node: &Rc<T>) -> usize {
    Rc::as_ptr(node) as *const () as usize
}

impl<'a> Emitter<'a> {
    /// `expr` as a value of a Rust type the emitter names, with its nullable form.
    fn exact(&self, known: Known, expr: String) -> Typed<'a> {
        Typed { expr, kind: Kind::Exact { id: self.types.known(known), nullable: Some(self.types.option_of_known(known)) } }
    }

    /// The context as the service provider an argument takes.
    fn service_provider_argument(&self) -> Typed<'a> {
        Typed {
            expr: "rt::service_provider(&context)".to_string(),
            kind: Kind::Exact {
                id: self.types.known(Known::ServiceProvider),
                nullable: Some(self.types.known(Known::OptionServiceProvider)),
            },
        }
    }

    /// The method of a direct call property setter, as the type system states it.
    fn direct_setter(&self, setter: &Rc<dyn IXamlPropertySetter>) -> Option<MethodInfo<'a>> {
        self.types.method(direct_setter_method(setter)?.as_ref())
    }

    fn line(&mut self, text: String) {
        self.lines.push(format!("    {text}"));
    }

    /// The unit of `assignment` when it is the key a merged theme dictionary assigns again to the
    /// theme dictionary `target` it was merged into (#853, with
    /// [`theme_units::ThemeUnitPlan::keys_in_runs`]): an assignment of
    /// `IThemeVariantProvider.Key` in the body of the function of the document, recorded as an
    /// entry of a unit, to a dictionary the body assigned a key outside every unit before. The
    /// merge joins only theme dictionaries with equal keys, so it writes the key the dictionary
    /// has. Any other key assignment of a theme dictionary is recorded as its first.
    fn theme_key_reassignment(
        &mut self,
        node: &Rc<dyn IXamlAstNode>,
        assignment: &XamlPropertyAssignmentNode,
        target: &Typed<'a>,
    ) -> Option<u32> {
        let plan = theme_units::ThemeUnitPlan::current();
        // An entry under a condition stays out of the units: their code is written unguarded.
        if !plan.keys_in_runs()
            || self.deferred_depth != 0
            || !self.load_conditions.is_empty()
            || assignment.property.name() != "Key"
        {
            return None;
        }
        if assignment.property.declaring_type.borrow().full_name() != "FerroUI.Controls.IThemeVariantProvider" {
            return None;
        }
        let unit = self.documents.units().and_then(|units| units.unit_of(node));
        match unit {
            Some(unit) if self.keyed_theme_dictionaries.contains(&target.expr) => Some(unit),
            _ => {
                self.keyed_theme_dictionaries.insert(target.expr.clone());
                None
            }
        }
    }

    /// The position marker of 9.3.6: `// <document>(line,position) <what>`.
    fn marker(&mut self, node: &Rc<dyn IXamlAstNode>, what: &str) {
        let document = self.document_name.replace(['\r', '\n'], " ");
        self.line(format!("// {document}({},{}) {what}", node.line(), node.position()));
    }

    fn local_for(&mut self, class: &'a dyn EmitClass) -> String {
        self.local_named(&snake_case(class.name()))
    }

    /// `value` held in a local: the expression is evaluated exactly once, here, and every use
    /// of the result names the local. A value that already is a local is returned as it is.
    fn bind(&mut self, value: &Typed<'a>, base: &str) -> Typed<'a> {
        if is_identifier(&value.expr) {
            return Typed { expr: value.expr.clone(), kind: value.kind };
        }
        let local = self.local_named(base);
        self.line(format!("let {local} = {};", value.expr));
        // A URI literal stays one in the local that holds it.
        if let Some(text) = self.uri_literals.get(&value.expr).cloned() {
            self.uri_literals.insert(local.clone(), text);
        }
        Typed { expr: local, kind: value.kind }
    }

    fn local_named(&mut self, base: &str) -> String {
        let counter = self.local_names.entry(base.to_string()).or_insert(0);
        let name = format!("{base}_{counter}");
        *counter += 1;
        name
    }

    // --- values -------------------------------------------------------------

    fn value(&mut self, node: &Rc<dyn IXamlAstNode>) -> EmitResult<Typed<'a>> {
        let scope = self.enter_namespace_scope(node);
        let result = self.value_scoped(node);
        let result = match (&scope, result) {
            // Expressions must be evaluated while the lexical provider is still installed.
            (Some(_), Ok(value)) if matches!(value.kind, Kind::Class(_) | Kind::Exact { .. }) => {
                Ok(self.bind(&value, "scoped_value"))
            }
            (_, result) => result,
        };
        self.leave_namespace_scope(scope);
        result
    }
    fn enter_namespace_scope(&mut self, node: &Rc<dyn IXamlAstNode>) -> Option<(String, HashMap<String, String>)> {
        let scope = node.namespace_scope()?;
        if scope.aliases() == &self.namespace_aliases {
            return None;
        }
        let previous = std::mem::replace(&mut self.namespace_aliases, scope.aliases().clone());
        let guard = self.local_named("namespace_scope");
        let table = self.scoped_namespace_table(scope.aliases());
        self.uses_context = true;
        self.line(format!("let {guard} = rt::push_namespace_scope(&context, {table});"));
        Some((guard, previous))
    }
    fn leave_namespace_scope(&mut self, scope: Option<(String, HashMap<String, String>)>) {
        if let Some((guard, previous)) = scope {
            self.line(format!("::core::mem::drop({guard});"));
            self.namespace_aliases = previous;
        }
    }
    /// Opens a test of each condition that guards `assignment` and is not tested around it
    /// already (a conditional namespace that is only answered when the document loads).
    fn enter_load_conditions(&mut self, node: &Rc<dyn IXamlAstNode>) -> Option<LoadConditionGuards<'a>> {
        let last_value = node
            .cast::<XamlPropertyAssignmentNode>()
            .and_then(|assignment| assignment.values.borrow().last().and_then(|value| value.namespace_scope()));
        let mut opened = 0;
        let mut locals = None;
        for scope in [node.namespace_scope(), last_value].iter().flatten() {
            for condition in scope.load_conditions() {
                if self.load_conditions.contains(condition) {
                    continue;
                }
                // A local of the block is not visible after it.
                locals.get_or_insert_with(|| self.compiler_locals.clone());
                self.line(format!(
                    "if rt::xaml_condition({}, {}) {{",
                    rust_string_literal(&condition.name),
                    rust_string_literal(&condition.argument),
                ));
                self.load_conditions.push(condition.clone());
                opened += 1;
            }
        }
        locals.map(|compiler_locals| LoadConditionGuards { opened, compiler_locals })
    }
    fn leave_load_conditions(&mut self, guards: Option<LoadConditionGuards<'a>>) {
        let Some(guards) = guards else { return };
        for _ in 0..guards.opened {
            self.line("}".to_string());
            self.load_conditions.pop();
        }
        self.compiler_locals = guards.compiler_locals;
    }
    fn scoped_namespace_table(&mut self, aliases: &HashMap<String, String>) -> String {
        if aliases == &self.root_namespace_aliases && self.entry_path_types.is_none() {
            return format!("{}.namespaces", self.document);
        }
        let unit_types = self.entry_path_types.clone();
        if let Some(table) =
            self.namespace_tables.iter().find(|table| table.aliases == *aliases && table.unit_types == unit_types)
        {
            return table.name.clone();
        }
        let name = format!("{}_XML_NAMESPACES_{}", self.function_name.to_uppercase(), self.namespace_tables.len());
        let mut path_types = self.path_types.clone();
        for path_type in unit_types.iter().flatten() {
            if !path_types.contains(path_type) {
                path_types.push(path_type.clone());
            }
        }
        self.namespace_tables.push(ScopedNamespaceTable {
            aliases: aliases.clone(),
            unit_types,
            name: name.clone(),
            source: super::transform::namespace_table_for_aliases(self.configuration, aliases, &path_types),
        });
        name
    }
    fn value_scoped(&mut self, node: &Rc<dyn IXamlAstNode>) -> EmitResult<Typed<'a>> {
        if let Some(group) = node.as_value_with_manipulation_node() {
            // `value_with_manipulation`: the value, then its manipulation unless it is an empty group.
            let created = self.value(&group.value().as_node())?;
            if let Some(manipulation) = group.manipulation() {
                let empty = manipulation
                    .cast::<XamlManipulationGroupNode>()
                    .is_some_and(|inner| inner.children.borrow().is_empty());
                if !empty {
                    // The value is evaluated once; the manipulation and the consumer use it. The
                    // local is named after the type of the value (`setter_3`).
                    let base = match group.value().type_().get_clr_type() {
                        Ok(type_) => snake_case(&type_.name()),
                        Err(_) => "value".to_string(),
                    };
                    let created = self.bind(&created, &base);
                    self.manipulation(&manipulation.as_node(), &created)?;
                    return Ok(created);
                }
            }
            return Ok(created);
        }
        if let Some(n) = node.cast::<XamlAstNewClrObjectNode>() {
            return self.new_object(node, &n);
        }
        if let Some(n) = node.cast::<XamlValueNodeWithBeginInit>() {
            return self.value_with_begin_init(node, &n);
        }
        if let Some(n) = node.cast::<XamlAstLocalInitializationNodeEmitter>() {
            return self.local_initialization(node, &n);
        }
        if node.is::<XamlAstCompilerLocalNode>() {
            let (expr, kind) = self
                .compiler_locals
                .get(&node_address(node))
                .cloned()
                .ok_or_else(|| unsupported(node, "a compiler local that is read before it is initialised"))?;
            return Ok(Typed { expr, kind });
        }
        if let Some(n) = node.cast::<XamlAstTextNode>() {
            return Ok(self.exact(Known::String, format!("::std::string::String::from({})", rust_string_literal(&n.text()))));
        }
        if node.is::<XamlStaticOrTargetedReturnMethodCallNode>() {
            return self.method_call_value(node);
        }
        if node.is::<XamlNullExtensionNode>() {
            return Ok(Typed { expr: "::core::option::Option::None".to_string(), kind: Kind::Null });
        }
        if let Some(n) = node.cast::<XamlMarkupExtensionNode>() {
            return self.markup_extension(node, &n);
        }
        if let Some(n) = node.cast::<XamlDeferredContentNode>() {
            return self.deferred_content(node, &n);
        }
        if let Some(n) = node.cast::<XamlDeferredContentInitializeIntermediateRootNode>() {
            // The root of the deferred content: created, then the intermediate root of the context.
            let value = self.value(&n.value().as_node())?;
            if self.shares_element_statements(&value) {
                // A styled element: one function for each class of element.
                self.uses_context = true;
                self.line(format!("rt::set_intermediate_root(&context, &{});", value.expr));
                return Ok(value);
            }
            let untyped = match value.kind {
                Kind::Class(_) => format!("rt::to_value({}.clone())", value.expr),
                Kind::Exact { .. } => format!("rt::to_value({})", value.expr),
                Kind::Null | Kind::SystemType { .. } => {
                    return Err(unsupported(node, "an intermediate root that is not an object"));
                }
            };
            self.uses_context = true;
            self.line(format!("context.set_intermediate_root_object({untyped});"));
            return Ok(value);
        }
        if let Some(n) = node.cast::<XamlIlBindingPathNode>() {
            return self.binding_path(node, &n);
        }
        if let Some(n) = node.cast::<XamlLoadMethodDelegateNode>() {
            return self.method_delegate(node, &n);
        }
        if node.is::<NewServiceProviderNode>() {
            // `XamlIlRuntimeHelpers.CreateRootServiceProviderV3(context)`.
            let types = self.configuration.try_get_ferro_types().map_err(|e| failed(node, e))?;
            let method = types
                .runtime_helpers
                .get_method(|m| m.name() == NewServiceProviderNode::CREATE_ROOT_SERVICE_PROVIDER_METHOD_NAME)
                .map_err(|e| failed(node, e))?;
            let runtime = self.types.method(method.as_ref())
                .ok_or_else(|| unsupported(node, "CreateRootServiceProviderV3 is not a method of the run-time type system"))?;
            self.uses_context = true;
            let context = self.service_provider_argument();
            let call = self.declared_call(node, &runtime, &[context])?;
            let returned = self.declared_return(node, &runtime)?;
            let local = self.local_named("service_provider");
            self.line(format!("let {local} = {call};"));
            return Ok(Typed { expr: format!("{local}.clone()"), kind: self.kind_of(returned) });
        }
        if node.cast::<dyn XamlIlSelectorNode>().is_some() {
            return Ok(match self.selector(node)? {
                Some(local) => Typed {
                    expr: format!("{local}.clone()"),
                    kind: Kind::Exact {
                        id: self.types.known(Known::Selector),
                        nullable: Some(self.types.known(Known::OptionSelector)),
                    },
                },
                None => Typed { expr: "::core::option::Option::None".to_string(), kind: Kind::Null },
            });
        }
        if node.cast::<dyn XamlIlQueryNode>().is_some() {
            return Ok(match self.query(node)? {
                Some(local) => Typed {
                    expr: format!("{local}.clone()"),
                    kind: Kind::Exact {
                        id: self.types.known(Known::StyleQuery),
                        nullable: Some(self.types.option_of_known(Known::StyleQuery)),
                    },
                },
                None => Typed { expr: "::core::option::Option::None".to_string(), kind: Kind::Null },
            });
        }
        if let Some(n) = node.cast::<FerroXamlIlFontFamilyAstNode>() {
            // `new FontFamily(context.BaseUri, text)`.
            self.uses_context = true;
            let base_uri = Typed {
                expr: "context.base_uri()".to_string(),
                kind: Kind::Exact { id: self.types.option_of_known(Known::Url), nullable: None },
            };
            let text = self.exact(Known::String, format!("::std::string::String::from({})", rust_string_literal(n.text())));
            let constructor = n.types().font_family_constructor_uri_name.clone();
            return self.constructor_call(node, &constructor, &[base_uri, text]);
        }
        if let Some(n) = node.cast::<XamlIlFerroPropertyNode>() {
            let field = n.resolve_ferro_property_field().map_err(|e| failed(node, e))?;
            return self.property_field(node, &field);
        }
        if let Some(n) = node.cast::<XamlIlFerroPropertyFieldNode>() {
            return self.property_field(node, n.field());
        }
        if let Some(n) = node.cast::<XamlIlFerroClassProperty>() {
            // `StyledElementExtensions.GetClassProperty(className)`: the property of the class.
            return Ok(self.exact(Known::Property, format!("rt::class_property({})", rust_string_literal(n.class_name()))));
        }
        if let Some(n) = node.cast::<XamlTypeExtensionNode>() {
            // `typeof(T)`: the type, written where it goes.
            let type_ = n.value().get_clr_type().map_err(|e| failed(node, e))?;
            if !self.types.is_own(&*type_) {
                return Err(unsupported(node, "a type that is not one of the run-time type system"));
            }
            let class = self.types.class_of(&*type_);
            let markup = match class {
                Some(_) => None,
                None => self.types.metadata_of(&*type_),
            };
            let primitive = self.types.handle_of(&*type_).and_then(|handle| match handle.is_object() {
                // `typeof(object)`: the type of a target that takes any value, which is
                // the type that holds an untyped value (`ValueType::object()`).
                true => Some(OBJECT_TYPE_NAME),
                false => self.types.primitive_type_name(handle.id()),
            });
            if class.is_none() && markup.is_none() && primitive.is_none() {
                return Err(unsupported(node, format!("{} has no metadata", type_.full_name())));
            }
            return Ok(Typed { expr: String::new(), kind: Kind::SystemType { class, markup, primitive } });
        }
        if let Some(n) = node.cast::<XamlConstantNode>() {
            let type_ = IXamlAstValueNode::type_(&*n).get_clr_type().map_err(|e| failed(node, e))?;
            return self.constant(node, &type_, &n.constant);
        }
        if let Some(n) = node.cast::<XamlStaticExtensionNode>() {
            return self.static_member(node, &n);
        }
        if let Some(n) = node.cast::<FerroXamlIlVectorLikeConstantAstNode>() {
            let arguments: Vec<Typed> = n.values().iter().map(|value| self.exact(Known::F64, f64_literal(*value))).collect();
            return self.constructor_call(node, n.constructor(), &arguments);
        }
        if let Some(n) = node.cast::<FerroXamlIlFerroListConstantAstNode>() {
            return self.list_constant(node, &n);
        }
        if let Some(n) = node.cast::<FerroXamlIlGridLengthAstNode>() {
            let types = n.types().clone();
            let constructor = types.grid_length_constructor_value_type.clone();
            let unit_type = constructor
                .parameters()
                .get(1)
                .cloned()
                .ok_or_else(|| unsupported(node, "the grid length constructor doesn't take a unit"))?;
            let grid_length = n.grid_length();
            let value = self.exact(Known::F64, f64_literal(grid_length.value));
            let unit = self.enum_member(node, &unit_type, i64::from(grid_length.grid_unit_type as i32))?;
            return self.constructor_call(node, &constructor, &[value, unit]);
        }
        if let Some(n) = node.cast::<XamlAstNeedsParentStackValueNode>() {
            // A value that is evaluated with the parent stack (the text a type converter
            // converts when the document is loaded): its value, in a context that has the
            // parents ([`Self::object_initialization`] pushes them for a node below it).
            self.uses_context = true;
            return self.value(&n.base.value().as_node());
        }
        if let Some(n) = node.cast::<XamlAstRuntimeCastNode>() {
            return self.runtime_cast(node, &n);
        }
        if let Some(n) = node.cast::<XamlAstContextLocalNode>() {
            return self.context_local(node, &n);
        }
        Err(unsupported(node, "no emitter for this value node"))
    }

    /// `(T) value` of a value of type `object` (`XamlAstRuntimeCastNode`: what a type
    /// converter returned, `(T) new Converter().ConvertFrom(context, CultureInfo.InvariantCulture, text)`):
    /// the checked cast of the interpreter to a reference type (`rt::cast_checked`: null
    /// passes, an instance of the type is held in the handle of its own class, anything
    /// else is the loader's error). The result is still held untyped: the member that takes
    /// it converts it to the Rust type it declares, as the run-time loader does.
    fn runtime_cast(&mut self, node: &Rc<dyn IXamlAstNode>, cast: &Rc<XamlAstRuntimeCastNode>) -> EmitResult<Typed<'a>> {
        let type_ = cast.type_.borrow().get_clr_type().map_err(|e| failed(node, e))?;
        let value_node = cast.value().as_node();
        if type_.is_value_type() {
            // `unbox.any`: not emitted. The refusal names the converter of a converted text.
            let converter = value_node
                .as_method_call_base_node()
                .and_then(|call| call.arguments.borrow().first().cloned())
                .and_then(|first| first.type_().get_clr_type().ok())
                .map(|converter| format!(" by its type converter {}", converter.full_name()))
                .unwrap_or_default();
            return Err(unsupported(node, format!("a value converted to the value type {}{converter} when the document is loaded", type_.full_name())));
        }
        let handle = self.handle_expr(node, &type_)?;
        let object = self.types.known(Known::Object);
        let value = self.value(&value_node)?;
        let untyped = self
            .coerce(&value, object)
            .ok_or_else(|| unsupported(node, format!("the value cast to {} cannot be stated as an object", type_.full_name())))?;
        let local = self.local_named("cast");
        let name = rust_string_literal(&type_.full_name());
        let expression = format!("rt::cast_checked({untyped}, {handle}, {name}, {}, {})?", node.line(), node.position());
        if self.documents.backend.uses_construction_programs() && is_identifier(&value.expr)
            && matches!(value.kind, Kind::Exact { id, .. } if id == object) && untyped == owned(&value.expr) {
            self.record_resolved_call(&expression, construction::ResolvedCall {
                kind: construction::CallKind::Member,
                inputs: vec![construction::CallInput::Register(value.expr.clone(), false), construction::CallInput::Text(name)],
                import: format!("Call(|args| {{ let value = args.value::<::ferroui_base::metadata::MarkupValue>()?.clone(); let name = args.text()?; let cast = rt::cast_checked(value, {handle}, name, args.line, args.column)?; Ok(Some(rt::ConstructionRegister::Value(Box::new(cast)))) }})"),
                result: Some(("::ferroui_base::metadata::MarkupValue".to_owned(), false)),
                line: node.line(), column: node.position(),
            });
        }
        self.line(format!("let {local} = {expression};"));
        Ok(Typed { expr: local, kind: Kind::Exact { id: object, nullable: None } })
    }

    /// The context of the document as a value (`XamlAstContextLocalNode`): the type
    /// descriptor context a type converter converts in, which is the context itself (it
    /// carries the base URI of the document and the parent stack), or the service
    /// provider it is.
    fn context_local(&mut self, node: &Rc<dyn IXamlAstNode>, local: &Rc<XamlAstContextLocalNode>) -> EmitResult<Typed<'a>> {
        let type_ = IXamlAstValueNode::type_(&**local).get_clr_type().map_err(|e| failed(node, e))?;
        self.uses_context = true;
        if type_.full_name() != "System.ComponentModel.ITypeDescriptorContext" {
            let service_provider = self.types.known(Known::ServiceProvider);
            return match self.types.handle_of(&*type_) {
                Some(handle) if handle.id() == service_provider => Ok(self.service_provider_argument()),
                _ => Err(unsupported(node, format!("the context as a value of {}", type_.full_name()))),
            };
        }
        Ok(Typed {
            expr: "rt::type_descriptor_context(&context)".to_string(),
            kind: Kind::Exact {
                id: self.types.known(Known::TypeDescriptorContext),
                nullable: Some(self.types.known(Known::OptionTypeDescriptorContext)),
            },
        })
    }

    /// `new T()` of a class of the object model with its default constructor.
    fn new_object(&mut self, node: &Rc<dyn IXamlAstNode>, n: &Rc<XamlAstNewClrObjectNode>) -> EmitResult<Typed<'a>> {
        let type_ = n.type_.borrow().get_clr_type().map_err(|e| failed(node, e))?;
        let is_declared = self.types.constructor(n.constructor.as_ref()).is_some_and(|c| c.declared.is_some());
        if !is_declared {
            if let Some(element_type) = runtime_list_element(&type_) {
                return self.new_runtime_list(node, n, &type_, element_type);
            }
        }
        if is_declared {
            // A constructor of metadata (with or without arguments): the arguments in order,
            // then the typed function.
            let values = n.arguments.borrow().clone();
            let mut arguments = Vec::with_capacity(values.len());
            for value in &values {
                arguments.push(self.value(&value.as_node())?);
            }
            let created = self.constructor_call(node, &n.constructor, &arguments)?;
            // A URI literal is remembered with its text: a member that declares a `UriRef` or a
            // `Url` takes it only when it is one.
            if let Some(text) = uri_literal(n) {
                self.uri_literals.insert(created.expr.clone(), text);
            }
            return Ok(created);
        }
        if !n.arguments.borrow().is_empty() {
            return Err(unsupported(node, "constructor arguments"));
        }
        self.default_object(node, &type_, &n.constructor)
    }

    /// `new List<T>()` and `new ArrayList()` of the runtime library: the list the run-time
    /// loader creates for both (`RuntimeList`, the element type and the untyped items),
    /// with the element type by the full name the compiler resolved.
    fn new_runtime_list(
        &mut self,
        node: &Rc<dyn IXamlAstNode>,
        n: &Rc<XamlAstNewClrObjectNode>,
        type_: &Rc<dyn IXamlType>,
        element_type: Option<Rc<dyn IXamlType>>,
    ) -> EmitResult<Typed<'a>> {
        // The one constructor the table of runtime library types gives the list.
        let is_default_constructor = self.types.constructor(n.constructor.as_ref()).is_some_and(|c| c.parameters.is_empty());
        if !is_default_constructor || !n.arguments.borrow().is_empty() {
            return Err(unsupported(node, format!("a constructor of {} with arguments", type_.full_name())));
        }
        let expr = match element_type {
            Some(element_type) => format!("rt::RuntimeList::of({})", rust_string_literal(&element_type.full_name())),
            None => "rt::RuntimeList::untyped()".to_string(),
        };
        if self.documents.backend.uses_construction_programs() {
            let mut inputs = Vec::new();
            let make = construction::closed_value(&expr, &mut inputs).expect("resolved list constructor");
            let args = if inputs.is_empty() { "_" } else { "args" };
            self.record_resolved_call(&expr, construction::ResolvedCall {
                kind: construction::CallKind::Member, inputs,
                import: format!("Call(|{args}| Ok(Some(rt::ConstructionRegister::Value(Box::new({make})))))"),
                result: Some(("rt::RuntimeList".into(), false)), line: 0, column: 0,
            });
        }
        Ok(self.exact(Known::RuntimeList, expr))
    }

    /// `list.Add(item)` of a list of the runtime library created in markup
    /// (`XamlDirectCallPropertySetter` of the adder of the list): the item as the type
    /// the adder declares (the element type of a `List<T>`, `object` for an `ArrayList`),
    /// held untyped as the run-time loader holds the value of a node, then added. What
    /// `ArrayList.Add` returns (the index) is dropped, as the interpreter drops it.
    fn runtime_list_add(
        &mut self,
        node: &Rc<dyn IXamlAstNode>,
        assignment: &Rc<XamlPropertyAssignmentNode>,
        add: &MethodInfo<'a>,
        target: &Typed<'a>,
    ) -> EmitResult<()> {
        let property_name = assignment.property.name();
        // The adder is a member the type system builds: it states the type of the item,
        // not a Rust type, so the item is stated as the handle of that type.
        let parameter = match add.parameters.as_slice() {
            [parameter] => self.types.handle_of(&**parameter),
            _ => None,
        };
        let Some(parameter) = parameter else {
            return Err(unsupported(node, format!("{property_name}: the element type of the list has no Rust type")));
        };
        self.marker(node, &property_name);
        let mut values = self.assignment_values(node, assignment)?;
        let (Some(value), true) = (values.pop(), values.is_empty()) else {
            return Err(unsupported(node, format!("{property_name}: an item of a list with more than one value")));
        };
        self.position.set((node.line(), node.position()));
        let cannot = || unsupported(node, format!("{property_name}: the item cannot be stated as `{}`", parameter.name()));
        let item = match self.coerce_static(&value, parameter.id()) {
            Some(item) if parameter.is_object() => item,
            Some(item) => format!("rt::to_value({item})"),
            None => {
                // A cast the untyped value conversions register (a view model held in its
                // `Rc`, cast to the type of the list): the element type has no Rust type
                // generated code could name for `rt::cast`, whose target would be left to
                // inference (and fall back to `()`), so the value is cast to the handle of
                // the element type at run time and held untyped (`rt::cast_untyped`).
                let (from, expr) = match value.kind {
                    Kind::Exact { id, .. } => (id, owned(&value.expr)),
                    Kind::Class(class) => (class.handle().ok_or_else(cannot)?, format!("{}.clone()", value.expr)),
                    Kind::Null | Kind::SystemType { .. } => return Err(cannot()),
                };
                if from == self.types.known(Known::RuntimeList) || !self.types.is_assignable(from, parameter.id()) {
                    return Err(cannot());
                }
                let element_type = add.parameters.first().cloned().ok_or_else(cannot)?;
                let handle = self.handle_expr(node, &element_type)?;
                let (line, position) = self.position.get();
                format!("rt::cast_untyped({expr}, {handle}, {line}, {position})?")
            }
        };
        let statement = format!("rt::RuntimeList::add(&{}, {item})", target.expr);
        if self.documents.backend.uses_construction_programs() && is_identifier(&target.expr) {
            let mut inputs = vec![construction::CallInput::Register(target.expr.clone(), false)];
            if let Some(item) = construction::closed_value(&item, &mut inputs) {
                self.record_resolved_call(&statement, construction::ResolvedCall {
                    kind: construction::CallKind::Member, inputs,
                    import: format!("Call(|args| {{ let list = args.value::<rt::RuntimeList>()?; rt::RuntimeList::add(list, {item}); Ok(None) }})"),
                    result: None, line: 0, column: 0,
                });
            }
        }
        self.line(format!("{statement};"));
        Ok(())
    }

    /// `new T()` of a class of the object model through its default
    /// constructor (`T::new()`).
    fn default_object(
        &mut self,
        node: &Rc<dyn IXamlAstNode>,
        type_: &Rc<dyn IXamlType>,
        constructor: &Rc<dyn IXamlConstructor>,
    ) -> EmitResult<Typed<'a>> {
        let class = self
            .types
            .class_of(&**type_)
            .ok_or_else(|| unsupported(node, format!("{} is not a class of the object model", type_.full_name())))?;
        let is_default_constructor = self.types.constructor(constructor.as_ref()).is_some_and(|c| c.parameters.is_empty() && c.built);
        if !is_default_constructor || !class.has_default_constructor() {
            return Err(unsupported(node, format!("{} has no default constructor", type_.full_name())));
        }
        if self.types.has_class_document(class) {
            return Err(unsupported(node, format!("{} is a class with markup of its own", type_.full_name())));
        }
        let path = class
            .rust_path()
            .ok_or_else(|| unsupported(node, format!("no public Rust path is recorded for {}", type_.full_name())))?;
        let local = self.local_for(class);
        self.marker(node, class.name());
        // A theme the application trims (#568, step 3) is constructed from the units the
        // application keeps: `with_parts` over the table of the build, which `new()` is
        // `with_parts` over the table of all units with. The tables have the classes that can be
        // constructed so (#849); any other class is constructed with `new()`.
        let parts = self.configuration.get_extra::<super::transform::ThemePartsTables>().ok();
        match parts.as_ref().and_then(|parts| parts.table_of(&class.full_name()).map(str::to_string)) {
            // The wider of the table the application registered and the table of this crate
            // (#846): a library that constructs a theme gets the units its application needs.
            Some(table) => self.line(format!(
                "let {local} = {}::{}(::core::option::Option::None, rt::wider_theme_parts({}, {table}));",
                absolute(path),
                super::transform::PARTS_CONSTRUCTOR,
                rust_string_literal(&class.full_name())
            )),
            None => self.line(format!("let {local} = {}::new();", absolute(path))),
        }
        self.local_types.insert(local.clone(), format!("::ferroui_base::Ref<{}>", absolute(path)));
        Ok(Typed { expr: local, kind: Kind::Class(class) })
    }

    /// A value whose `BeginInit` runs as soon as it is created (an object
    /// that is usable during its initialisation: the consumer attaches it
    /// before it is populated).
    fn value_with_begin_init(&mut self, node: &Rc<dyn IXamlAstNode>, n: &Rc<XamlValueNodeWithBeginInit>) -> EmitResult<Typed<'a>> {
        let value = n.base.value();
        let type_ = value.type_().get_clr_type().map_err(|e| failed(node, e))?;
        let created = self.value(&value.as_node())?;
        if self.supports_initialize(&type_) {
            self.styled_class(node, &created)?;
            self.line(format!("{}.begin_init();", created.expr));
        }
        Ok(created)
    }

    /// The initialisation of a compiler local: the value, kept in a Rust
    /// local the reads of the compiler local name. The interpreter converts
    /// the value to the type of the local, which for an object of a class is
    /// the object itself.
    fn local_initialization(
        &mut self,
        node: &Rc<dyn IXamlAstNode>,
        n: &Rc<XamlAstLocalInitializationNodeEmitter>,
    ) -> EmitResult<Typed<'a>> {
        let local = n.local();
        let value = self.value(&n.base.value().as_node())?;
        let Kind::Class(class) = value.kind else {
            return Err(unsupported(node, "a compiler local that does not hold an object of the object model"));
        };
        let local_class = self
            .types
            .class_of(&*local.type_)
            .ok_or_else(|| unsupported(node, format!("a compiler local of type {}", local.type_.full_name())))?;
        if !local_class.is_assignable_from(class) {
            return Err(unsupported(node, format!("a compiler local of type {}", local.type_.full_name())));
        }
        self.compiler_locals.insert(node_address(&local), (value.expr.clone(), value.kind));
        Ok(value)
    }

    /// A list from text (`"*,Auto"` for the column definitions of a grid):
    /// the list, its capacity, then each element added in order, as the
    /// interpreter's `list_constant` builds it.
    fn list_constant(&mut self, node: &Rc<dyn IXamlAstNode>, n: &Rc<FerroXamlIlFerroListConstantAstNode>) -> EmitResult<Typed<'a>> {
        let list_type = IXamlAstValueNode::type_(&**n).get_clr_type().map_err(|e| failed(node, e))?;
        let constructor = n.constructor().clone();
        let is_declared = self.types.constructor(constructor.as_ref()).is_some_and(|c| c.declared.is_some());
        let list = match is_declared {
            true => self.constructor_call(node, &constructor, &[])?,
            false => self.default_object(node, &list_type, &constructor)?,
        };
        // The list is created once (`newobj`, then `dup` for each call): it is held in a local
        // that the capacity, every `Add` and the consumer use.
        let list = self.bind(&list, &snake_case(&list_type.name()));
        let set_capacity = self.types.method(n.list_set_capacity_method().as_ref())
            .ok_or_else(|| unsupported(node, "the capacity setter is not a method of the run-time type system"))?;
        let capacity = i32::try_from(n.values().len()).unwrap_or(i32::MAX);
        let call = self.declared_call(node, &set_capacity, &[Typed { expr: list.expr.clone(), kind: list.kind }, self.exact(Known::I32, format!("{capacity}_i32"))])?;
        self.line(format!("{call};"));
        let add = self.types.method(n.list_add_method().as_ref())
            .ok_or_else(|| unsupported(node, "the adder is not a method of the run-time type system"))?;
        for value in n.values() {
            let element = self.value(&value.as_node())?;
            let call = self.declared_call(node, &add, &[Typed { expr: list.expr.clone(), kind: list.kind }, element])?;
            self.line(format!("{call};"));
        }
        Ok(list)
    }

    /// A compile-time constant: what `constant_value` loads for it.
    fn constant(&mut self, node: &Rc<dyn IXamlAstNode>, type_: &Rc<dyn IXamlType>, constant: &XamlValue) -> EmitResult<Typed<'a>> {
        if let XamlValue::String(text) = constant {
            return Ok(self.exact(Known::String, format!("::std::string::String::from({})", rust_string_literal(text))));
        }
        if matches!(constant, XamlValue::Null) {
            return Ok(Typed { expr: "::core::option::Option::None".to_string(), kind: Kind::Null });
        }
        let (integer, float) =
            numeric_constant(constant).ok_or_else(|| unsupported(node, format!("the constant {constant:?}")))?;
        if type_.is_enum() {
            let value = i64::try_from(integer)
                .map_err(|_| unsupported(node, format!("{integer} is not a value of {}", type_.full_name())))?;
            return self.enum_member(node, type_, value);
        }
        let out_of_range = || unsupported(node, format!("{integer} is out of the range of {}", type_.full_name()));
        macro_rules! integer {
            ($type_:ty, $known:ident, $suffix:literal) => {
                Ok(self.exact(Known::$known, format!("{}{}", <$type_>::try_from(integer).map_err(|_| out_of_range())?, $suffix)))
            };
        }
        if type_.namespace().as_deref() == Some("System") {
            match type_.name().as_str() {
                "Boolean" => return Ok(self.exact(Known::Bool, format!("{}", integer != 0))),
                "Char" => {
                    let character = u32::try_from(integer).ok().and_then(char::from_u32).ok_or_else(out_of_range)?;
                    return Ok(self.exact(Known::Char, format!("{character:?}")));
                }
                "SByte" => return integer!(i8, I8, "_i8"),
                "Byte" => return integer!(u8, U8, "_u8"),
                "Int16" => return integer!(i16, I16, "_i16"),
                "UInt16" => return integer!(u16, U16, "_u16"),
                "Int32" => return integer!(i32, I32, "_i32"),
                "UInt32" => return integer!(u32, U32, "_u32"),
                "Int64" => return integer!(i64, I64, "_i64"),
                "UInt64" => return integer!(u64, U64, "_u64"),
                "Single" => return Ok(self.exact(Known::F32, f32_literal(float as f32))),
                "Double" => return Ok(self.exact(Known::F64, f64_literal(float))),
                _ => {}
            }
        }
        // The constant is typed as something else (`System.Object`): its own kind decides.
        Ok(match constant {
            XamlValue::Boolean(v) => self.exact(Known::Bool, format!("{v}")),
            XamlValue::Char(v) => self.exact(Known::Char, format!("{v:?}")),
            XamlValue::SByte(v) => self.exact(Known::I8, format!("{v}_i8")),
            XamlValue::Byte(v) => self.exact(Known::U8, format!("{v}_u8")),
            XamlValue::Int16(v) => self.exact(Known::I16, format!("{v}_i16")),
            XamlValue::UInt16(v) => self.exact(Known::U16, format!("{v}_u16")),
            XamlValue::Int32(v) => self.exact(Known::I32, format!("{v}_i32")),
            XamlValue::UInt32(v) => self.exact(Known::U32, format!("{v}_u32")),
            XamlValue::Int64(v) => self.exact(Known::I64, format!("{v}_i64")),
            XamlValue::UInt64(v) => self.exact(Known::U64, format!("{v}_u64")),
            XamlValue::Single(v) => self.exact(Known::F32, f32_literal(*v)),
            XamlValue::Double(v) => self.exact(Known::F64, f64_literal(*v)),
            _ => return Err(unsupported(node, format!("the constant {constant:?} as a value of {}", type_.full_name()))),
        })
    }

    /// The member of a plain enumeration with the numeric value `value`, as
    /// its Rust variant.
    fn enum_member(&mut self, node: &Rc<dyn IXamlAstNode>, type_: &Rc<dyn IXamlType>, value: i64) -> EmitResult<Typed<'a>> {
        let markup = self
            .types
            .markup_of(&**type_)
            .ok_or_else(|| unsupported(node, format!("{} has no metadata", type_.full_name())))?;
        if markup.is_flags() {
            return self.flags_value(node, markup, value);
        }
        // Open enums opt in explicitly. Never infer a Rust constructor or
        // reinterpret a closed Rust enum from an integer. Flags keep their
        // separate composition/validation path above.
        if let Some(factory) = markup.enum_i32_factory() {
            let value = i32::try_from(value)
                .map_err(|_| unsupported(node, format!("{value} is out of the i32 range of {}", type_.full_name())))?;
            let path = markup.rust_path()
                .ok_or_else(|| unsupported(node, format!("no public Rust path is recorded for {}", markup.full_name())))?;
            let id = markup.handle().ok_or_else(|| unsupported(node, "the enumeration has no value type"))?;
            return Ok(Typed { expr: format!("{}::{factory}({value}_i32)", absolute(path)), kind: Kind::Exact { id, nullable: markup.nullable() } });
        }
        let members = markup.enum_members();
        if let Some(variant) = members.iter().find(|member| member.value == value).and_then(|member| member.rust_variant) {
            return self.enum_variant(node, markup, variant);
        }
        if let Some(factory) = markup.enum_i32_factory() {
            let number=i32::try_from(value).map_err(|_|unsupported(node,format!("{value} is outside the Int32 range of {}",type_.full_name())))?;
            let path=markup.rust_path().ok_or_else(||unsupported(node,format!("no public Rust path is recorded for {}",markup.full_name())))?;
            let id=markup.handle().ok_or_else(||unsupported(node,"the enumeration has no value type"))?;
            return Ok(Typed{expr:format!("{}::{factory}({number}_i32)",absolute(path)),kind:Kind::Exact{id,nullable:markup.nullable()}});
        }
        Err(unsupported(node,format!("{value} is not a member of {}",type_.full_name())))
    }

    fn enum_variant(&mut self, node: &Rc<dyn IXamlAstNode>, markup: &'a dyn EmitMarkup, variant: &str) -> EmitResult<Typed<'a>> {
        let path = markup
            .rust_path()
            .ok_or_else(|| unsupported(node, format!("no public Rust path is recorded for {}", markup.full_name())))?;
        let id = markup.handle().ok_or_else(|| unsupported(node, "the enumeration has no value type"))?;
        let nullable = markup.nullable();
        Ok(Typed { expr: format!("{}::{variant}", absolute(path)), kind: Kind::Exact { id, nullable } })
    }

    /// A value of a set of flags from its integer value: the typed function
    /// the declaration generates (`__markup_flags`), for a value the members
    /// of the flags make up (as the metadata of the flags converts it).
    fn flags_value(&mut self, node: &Rc<dyn IXamlAstNode>, markup: &'a dyn EmitMarkup, value: i64) -> EmitResult<Typed<'a>> {
        if !markup.flags_compose(value) {
            return Err(unsupported(node, format!("{value} is not made of members of {}", markup.full_name())));
        }
        let path = markup
            .rust_path()
            .ok_or_else(|| unsupported(node, format!("no public Rust path is recorded for {}", markup.full_name())))?;
        let id = markup.handle().ok_or_else(|| unsupported(node, "the flags have no value type"))?;
        let nullable = markup.nullable();
        Ok(Typed { expr: format!("{}::__markup_flags({value}_i64)", absolute(path)), kind: Kind::Exact { id, nullable } })
    }

    /// `{x:Static Type.Member}` naming a member of an enumeration, a static
    /// property or field.
    fn static_member(&mut self, node: &Rc<dyn IXamlAstNode>, n: &Rc<XamlStaticExtensionNode>) -> EmitResult<Typed<'a>> {
        let member = n.resolve_member(true).map_err(|e| failed(node, e))?;
        let field = match member {
            Some(XamlStaticMember::Field(field)) => field,
            Some(XamlStaticMember::Property(property)) => {
                // The static getter, called through its typed function.
                let getter = property
                    .getter()
                    .ok_or_else(|| unsupported(node, format!("{}: a static property without a getter", property.name())))?;
                let getter = self.types.method(getter.as_ref())
                    .ok_or_else(|| unsupported(node, "a getter that is not a method of the run-time type system"))?;
                let call = self.declared_call(node, &getter, &[])?;
                let returned = self.declared_return(node, &getter)?;
                let local = self.local_named("value");
                self.line(format!("let {local} = {call};"));
                return Ok(Typed { expr: local, kind: self.kind_of(returned) });
            }
            None => return Err(unsupported(node, "a static member that does not resolve")),
        };
        let Some(runtime) = self.types.field(field.as_ref()) else {
            return Err(unsupported(node, "a field that is not a field of the run-time type system"));
        };
        if runtime.ferro_property().is_some() {
            return self.property_field(node, &field);
        }
        if let FieldValue::Declared { name, emit, type_ } = &runtime.value {
            // A field of metadata, read through its typed function.
            let emit = emit.as_ref().ok_or_else(|| unsupported(node, format!("{name}: the declaration has no typed function")))?;
            let declaring = runtime
                .declaring_type
                .clone()
                .ok_or_else(|| unsupported(node, format!("{name}: the declaring type is gone")))?;
            let owner = self.type_path(node, &declaring)?;
            let local = self.local_named("value");
            let call = format!("{owner}::{}()", emit.function);
            let kind = self.kind_of(*type_);
            if self.documents.backend.uses_construction_programs() {
                if let Some(result) = self.construction_type(kind) {
                    let register = if result.1 { format!("rt::ConstructionRegister::Object({call}.upcast())") }
                        else { format!("rt::ConstructionRegister::Value(Box::new({call}))") };
                    self.record_resolved_call(&call, construction::ResolvedCall {
                        kind: construction::CallKind::Member, inputs: Vec::new(), result: Some(result),
                        import: format!("Call(|_| Ok(Some({register})))"), line: 0, column: 0,
                    });
                }
            }
            self.line(format!("let {local} = {call};"));
            return Ok(Typed { expr: local, kind });
        }
        if !matches!(runtime.value, FieldValue::EnumMember) {
            return Err(unsupported(node, "a static field that is not an enumeration member"));
        }
        let declaring_type = field.declaring_type();
        let markup = self
            .types
            .markup_of(&*declaring_type)
            .ok_or_else(|| unsupported(node, format!("{} has no metadata", declaring_type.full_name())))?;
        let name = field.name();
        let members = markup.enum_members();
        if markup.is_flags() {
            let member = members
                .iter()
                .find(|member| member.name == name)
                .ok_or_else(|| unsupported(node, format!("{name} is not a member of {}", declaring_type.full_name())))?;
            return self.flags_value(node, markup, member.value);
        }
        let variant = members
            .iter()
            .find(|member| member.name == name)
            .and_then(|member| member.rust_variant)
            .ok_or_else(|| unsupported(node, format!("{name} is not a member of {}", declaring_type.full_name())))?;
        self.enum_variant(node, markup, variant)
    }

    /// A call of a declared constructor through the typed function the
    /// declaration generated for it, with the arguments stated as the
    /// declared parameter types. An object of a class is kept in a local.
    fn constructor_call(
        &mut self,
        node: &Rc<dyn IXamlAstNode>,
        constructor: &Rc<dyn IXamlConstructor>,
        arguments: &[Typed<'a>],
    ) -> EmitResult<Typed<'a>> {
        let runtime = self
            .types
            .constructor(constructor.as_ref())
            .ok_or_else(|| unsupported(node, "a constructor that is not one of the run-time type system"))?;
        let declaring = runtime
            .declaring_type
            .clone()
            .ok_or_else(|| unsupported(node, "the declaring type of the constructor is gone"))?;
        let declared = runtime
            .declared
            .clone()
            .ok_or_else(|| unsupported(node, format!("a constructor of {} that metadata does not declare", declaring.full_name())))?;
        let emit = declared
            .ok_or_else(|| unsupported(node, format!("the constructor of {} has no typed function", declaring.full_name())))?;
        let owner = self.type_path(node, &declaring)?;
        if runtime.parameter_handles.len() != arguments.len() {
            return Err(unsupported(node, "the constructor doesn't take the arguments of the node"));
        }
        let mut texts = Vec::with_capacity(arguments.len());
        for (index, (argument, handle)) in arguments.iter().zip(&runtime.parameter_handles).enumerate() {
            let handle = handle.ok_or_else(|| unsupported(node, format!("argument {index} of the constructor has no Rust type")))?;
            self.position.set((node.line(), node.position()));
            let argument_node = node.cast::<XamlAstNewClrObjectNode>()
                .and_then(|n| n.arguments.borrow().get(index).cloned())
                .map(|n| n.as_node());
            let text = if let Some(cast_node) = argument_node.filter(|n| self.is_cast_result(n)) {
                // The cast was already evaluated and checked once. Recover the
                // declared Rust parameter, exactly as an untyped setter does.
                untyped_argument(&argument.expr, &format!("{}.ctor", declaring.full_name()), index, &cast_node)
            } else {
                self.coerce(argument, handle.id()).ok_or_else(|| {
                    unsupported(node, format!("argument {index} of the constructor cannot be stated as `{}`", handle.name()))
                })?
            };
            texts.push(text);
        }
        let value = self
            .types
            .metadata_of(&*declaring)
            .and_then(|markup| markup.value())
            .ok_or_else(|| unsupported(node, format!("the value type of {} is not known", declaring.full_name())))?;
        let call = invoked(format!("{owner}::{}({})", emit.function, texts.join(", ")), emit.fallible, node);
        let kind = self.kind_of(value);
        if self.documents.backend.uses_construction_programs() {
            if let Some(result) = self.construction_type(kind) {
                let mut inputs = Vec::new();
                if let Some(args) = texts.iter().map(|text| construction::closed_value(text, &mut inputs)).collect::<Option<Vec<_>>>() {
                    let mut build = format!("{owner}::{}({})", emit.function, args.join(", "));
                    if emit.fallible { build = format!("rt::invoked({build}, args.line, args.column)?"); }
                    let result_value = if result.1 { format!("rt::ConstructionRegister::Object({build}.upcast())") }
                        else { format!("rt::ConstructionRegister::Value(Box::new({build}))") };
                    let param = if inputs.is_empty() && !emit.fallible { "_" } else { "args" };
                    self.record_resolved_call(&call, construction::ResolvedCall {
                        kind: construction::CallKind::Member, inputs, result: Some(result),
                        import: format!("Call(|{param}| Ok(Some({result_value})))"),
                        line: if emit.fallible { node.line() } else { 0 },
                        column: if emit.fallible { node.position() } else { 0 },
                    });
                }
            }
        }
        if let Kind::Class(class) = kind {
            let local = self.local_for(class);
            self.marker(node, class.name());
            self.line(format!("let {local} = {call};"));
            return Ok(Typed { expr: local, kind });
        }
        Ok(Typed { expr: call, kind })
    }

    /// The expression as a value of exactly the Rust type `target` (the
    /// value type of a registered property), with the conversion the
    /// run-time loader applies to the argument of the property's setter
    /// (`to_exact`). `None`: it cannot be stated.
    fn coerce(&self, value: &Typed<'a>, target: TypeKey<'a>) -> Option<String> {
        // A negative time span literal is not stated as a duration at all, nor a relative URI
        // literal as a URL, nor a culture literal that is no locale as a locale, not even by the
        // cast at run time that would refuse it: it is an error of the document.
        if self.refused_literal(value, target).is_some() {
            return None;
        }
        self.coerce_time_span_literal(value, target)
            .or_else(|| self.coerce_static(value, target))
            .or_else(|| self.coerce_runtime_list(value, target))
            .or_else(|| self.coerce_registered(value, target))
    }

    /// Whether `target` is `Duration` (`false`) or its nullable form (`true`).
    fn duration_target(&self, target: TypeKey<'a>) -> Option<bool> {
        if target == self.types.known(Known::Duration) {
            Some(false)
        } else if target == self.types.option_of_known(Known::Duration) {
            Some(true)
        } else {
            None
        }
    }

    /// A time span literal ([`time_span_literal`]) as the `Duration` (or the nullable form)
    /// a member declares: `rt::duration` of the local, a conversion that cannot fail, since
    /// the compiler checked that the literal is not negative. A negative literal is no
    /// duration (decision O2 of docs/idiomatic-rust-signatures.md): `None`, and
    /// [`Self::refused_time_span_literal`] says why.
    fn coerce_time_span_literal(&self, value: &Typed<'a>, target: TypeKey<'a>) -> Option<String> {
        let nullable = self.duration_target(target)?;
        let ticks = *self.time_span_literals.get(&value.expr)?;
        if ticks < 0 {
            return None;
        }
        let duration = format!("rt::duration({})", value.expr);
        Some(match nullable {
            true => format!("::core::option::Option::Some({duration})"),
            false => duration,
        })
    }

    /// Why `value` cannot be the `Duration` (or the nullable form) `target`: a negative time
    /// span literal. The error of the document, which the run-time loader reports as the
    /// error of the cast when it loads the document.
    fn refused_time_span_literal(&self, value: &Typed<'a>, target: TypeKey<'a>) -> Option<String> {
        self.duration_target(target)?;
        let ticks = *self.time_span_literals.get(&value.expr)?;
        (ticks < 0).then(|| {
            format!(
                "the time span {} is negative, and a `Duration` cannot be negative",
                ferroui_base::animation::SignedDuration::from_ticks(ticks)
            )
        })
    }

    /// Whether `target` is `Url` (`true`) or `UriRef` (`false`), or the nullable form of one.
    fn uri_target(&self, target: TypeKey<'a>) -> Option<bool> {
        if target == self.types.known(Known::Url) || target == self.types.option_of_known(Known::Url) {
            Some(true)
        } else if target == self.types.known(Known::UriRef) || target == self.types.option_of_known(Known::UriRef) {
            Some(false)
        } else {
            None
        }
    }

    /// Why the URI literal `value` ([`uri_literal`]) cannot be the `UriRef` or `Url` (or the
    /// nullable form) `target`: a text the URL parser rejects is neither, and a relative
    /// reference is not a URL (C5 of #423). The error of the document, which the run-time
    /// loader reports as the error of the cast when it loads the document. A literal that
    /// is one is passed through the cast of the untyped value conversions (`rt::cast`).
    fn refused_uri_literal(&self, value: &Typed<'a>, target: TypeKey<'a>) -> Option<String> {
        let url = self.uri_target(target)?;
        let text = self.uri_literals.get(&value.expr)?;
        match ferroui_base::utilities::UriRef::parse(text) {
            Err(error) => Some(format!("the URI {text} is not a valid URL ({error})")),
            Ok(reference) if url && reference.is_relative() => {
                Some(format!("the URI {text} is relative, and a `Url` cannot be relative"))
            }
            Ok(_) => None,
        }
    }

    /// Why `value` cannot be the `Locale` (or the nullable form) `target`: a culture literal
    /// ([`culture_literal`]) that is not an IETF language tag, which is parsed into a locale
    /// (a text that is no BCP-47 tag, such as `zh-CHT` or `x-private`; C5 of #423). The error
    /// of the document, which the run-time loader reports as the error of the conversion when
    /// it loads the document. A literal that is a locale is stated through the cast of the
    /// untyped value conversions, which cannot refuse it.
    fn refused_locale_literal(&self, value: &Typed<'a>, target: TypeKey<'a>) -> Option<String> {
        if target != self.types.known(Known::Locale) && target != self.types.option_of_known(Known::Locale) {
            return None;
        }
        let text = self.culture_literals.get(&value.expr)?;
        ferroui_base::data::CultureInfoIetfLanguageTagConverter::convert_to_locale(text).err().map(|error| error.to_string())
    }

    /// Why the literal `value` cannot be `target`: a negative time span for a `Duration`
    /// ([`Self::refused_time_span_literal`]), a relative URI for a `Url` or a URI that is no
    /// URL ([`Self::refused_uri_literal`]), or a culture text that is no BCP-47 tag for a `Locale`
    /// ([`Self::refused_locale_literal`]).
    fn refused_literal(&self, value: &Typed<'a>, target: TypeKey<'a>) -> Option<String> {
        self.refused_time_span_literal(value, target)
            .or_else(|| self.refused_uri_literal(value, target))
            .or_else(|| self.refused_locale_literal(value, target))
    }

    /// A list of the runtime library created in markup as the collection handle a member
    /// declares (the items source of an items control): the shared list of its items
    /// through the cast the crate of the handle registers for it, as the run-time loader
    /// passes the list (`RuntimeList::to_declared`); `rt::list_cast`, where
    /// `ValueTypes::is_assignable` proves the cast exists.
    fn coerce_runtime_list(&self, value: &Typed<'a>, target: TypeKey<'a>) -> Option<String> {
        let Kind::Exact { id, .. } = value.kind else { return None };
        if id != self.types.known(Known::RuntimeList) || !is_identifier(&value.expr) {
            return None;
        }
        self.types
            .is_assignable(self.types.known(Known::ListItems), target)
            .then(|| format!("rt::list_cast(&{}, {}, {})?", value.expr, self.position.get().0, self.position.get().1))
    }

    /// A conversion through the assignability casts of the untyped value
    /// conversions (an interface handle, a registered cast), where
    /// `ValueTypes::is_assignable` proves it exists: `rt::cast(value)`, which
    /// performs the very cast of the run-time loader.
    fn coerce_registered(&self, value: &Typed<'a>, target: TypeKey<'a>) -> Option<String> {
        let (from, expr) = match value.kind {
            Kind::Exact { id, .. } => (id, owned(&value.expr)),
            Kind::Class(class) => (class.handle()?, format!("{}.clone()", value.expr)),
            // A class named with `x:Type` as another handle of `System.Type` that a crate declares
            // with a cast from the class reference (the `PageType` of a frame, B3 of #612): the
            // cast of the run-time loader (`RuntimeTypeValue::to_handle`). Such a handle creates
            // the class from its runtime type, which names no constructor without the tables of
            // types, so the class reference of a class with a default constructor registers it
            // (`TypeInfo::register_constructor`): the document names the class, and only the
            // constructors of the classes it names are linked.
            Kind::SystemType { class: Some(class), .. }
                if self.types.markup_by_handle(target).is_some_and(|markup| markup.full_name() == "System.Type") =>
            {
                let path = absolute(class.rust_path()?);
                let class_reference = if class.has_default_constructor() {
                    format!("::ferroui_base::TypeInfo::register_constructor::<{path}>()")
                } else {
                    format!("<{path} as ::ferroui_base::StaticType>::TYPE")
                };
                (self.types.known(Known::Class), class_reference)
            }
            Kind::Null | Kind::SystemType { .. } => return None,
        };
        self.types
            .is_assignable(from, target)
            .then(|| format!("rt::cast({expr}, {}, {})?", self.position.get().0, self.position.get().1))
    }

    /// A value of the type with markup metadata `from` as the handle of a contract
    /// (`Rc<dyn Trait>`, or its nullable form) that the declaration of `from` (or of one of
    /// its base types) lists among its interfaces or names as a base: an unsizing coercion
    /// rustc checks.
    fn coerce_to_contract(&self, from: TypeKey<'a>, owned: &str, target: TypeKey<'a>) -> Option<String> {
        let source = self.types.markup_by_handle(from)?;
        let contract = self.types.markup_by_handle(target)?;
        let handle = contract.handle()?;
        let nullable = match target {
            _ if target == handle => false,
            _ if contract.handles().get(1).is_some_and(|second| *second == target) => true,
            _ => return None,
        };
        // Metadata carriers can describe another crate's interface, and value
        // class views can expose a real model through registered casts. Neither
        // is a Rust Rc unsizing coercion to the carrier trait. Use the same
        // registered conversion as the runtime loader for those representations.
        let shared_source = (source.handle() == Some(from) && source.handle_is_shared())
            || (source.value() == Some(from) && source.value_is_shared());
        if !shared_source || !contract.handle_is_own_trait() {
            return None;
        }
        let path = absolute(contract.rust_path()?);
        let mut current = Some(source);
        let mut declared = false;
        while let Some(type_) = current {
            declared |= type_.interfaces().iter().any(|interface| *interface == handle);
            // A contract the declaration names as its base (`Setter` of `SetterBase`).
            declared |= !type_.same(source) && type_.same(contract);
            current = type_.base_type();
        }
        if !declared {
            return None;
        }
        // A cast, not an expected type: an expected type would choose the `Clone`
        // implementation of the contract handle for a cloned local.
        // Unparenthesised: a coerced value is an argument or an initializer; a borrow of it
        // adds the parentheses (`borrowed`).
        let coerced = format!("{owned} as ::std::rc::Rc<dyn {path}>");
        Some(if nullable { format!("::core::option::Option::Some({coerced})") } else { coerced })
    }

    fn coerce_static(&self, value: &Typed<'a>, target: TypeKey<'a>) -> Option<String> {
        let object = self.types.known(Known::Object);
        match value.kind {
            Kind::Exact { id, nullable } => {
                let owned = owned(&value.expr);
                if target == id {
                    Some(owned)
                } else if nullable == Some(target) {
                    Some(format!("::core::option::Option::Some({owned})"))
                } else if target == object {
                    // Text of the markup: one shared function makes the string and the object.
                    Some(match string_literal_of(&owned) {
                        Some(literal) => format!("rt::string_object({literal})"),
                        None => format!("rt::to_object({owned})"),
                    })
                } else {
                    self.coerce_to_contract(id, &owned, target)
                }
            }
            Kind::Class(class) => {
                if target == object {
                    return Some(format!("rt::to_object(::core::clone::Clone::clone(&{}))", value.expr));
                }
                let (declared, nullable) = self.types.class_by_handle(target)?;
                if !declared.is_assignable_from(class) {
                    return None;
                }
                let handle = if declared.same(class) {
                    format!("::core::clone::Clone::clone(&{})", value.expr)
                } else {
                    format!("::core::clone::Clone::clone(&{}).upcast::<{}>()", value.expr, absolute(declared.rust_path()?))
                };
                Some(if nullable { format!("::core::option::Option::Some({handle})") } else { handle })
            }
            Kind::SystemType { class, markup, primitive } => system_type_as(self.types, class, markup, primitive, target),
            Kind::Null => {
                let is_nullable_class = self.types.class_by_handle(target).is_some_and(|(_, nullable)| nullable);
                // The null of a nullable form (`Option<T>`): what the untyped value conversions
                // convert null to, a value of exactly the target type.
                let is_nullable_form = || self.types.null_converts_to(target);
                (is_nullable_class || target == object || target == self.types.known(Known::OptionString) || is_nullable_form())
                    .then(|| "::core::option::Option::None".to_string())
            }
        }
    }

    // --- manipulations ------------------------------------------------------

    fn manipulation(&mut self, node: &Rc<dyn IXamlAstNode>, target: &Typed<'a>) -> EmitResult<()> {
        let scope = self.enter_namespace_scope(node);
        let result = self.manipulation_scoped(node, target);
        self.leave_namespace_scope(scope);
        result
    }
    /// A manipulation, inside the tests of the conditions that guard it. A group is tested as
    /// a whole: an element built top-down is assigned and then initialised by two of its
    /// members, through a local the first one declares.
    fn manipulation_scoped(&mut self, node: &Rc<dyn IXamlAstNode>, target: &Typed<'a>) -> EmitResult<()> {
        let guards = self.enter_load_conditions(node);
        let result = self.manipulation_guarded(node, target);
        self.leave_load_conditions(guards);
        result
    }
    fn manipulation_guarded(&mut self, node: &Rc<dyn IXamlAstNode>, target: &Typed<'a>) -> EmitResult<()> {
        if let Some(n) = node.cast::<XamlObjectInitializationNode>() {
            return self.object_initialization(node, &n, target);
        }
        if let Some(n) = node.cast::<XamlManipulationGroupNode>() {
            let children = n.children.borrow().clone();
            let mut index = 0;
            while index < children.len() {
                let first = children[index].as_node();
                let scope = self.enter_namespace_scope(&first);
                let mut end = index + 1;
                if scope.is_some() {
                    // Group transforms flatten imported dictionaries into adjacent member
                    // assignments. Keep their lexical provider installed for the whole run;
                    // a different or unspecified scope ends the run and restores the parent.
                    while end < children.len() && children[end].namespace_scope()
                        .is_some_and(|scope| scope.aliases() == &self.namespace_aliases)
                    {
                        end += 1;
                    }
                }
                let result = children[index..end].iter()
                    .try_for_each(|child| self.manipulation_scoped(&child.as_node(), target));
                self.leave_namespace_scope(scope);
                result?;
                index = end;
            }
            return Ok(());
        }
        if let Some(n) = node.cast::<XamlPropertyAssignmentNode>() {
            self.assignments.push(n.clone());
            // The key a merged theme dictionary assigns again is an entry of its unit (#853).
            let unit = self.theme_key_reassignment(node, &n, target);
            if let Some(unit) = unit {
                self.lines.push(theme_units::begin_marker(unit));
            }
            let result = self.property_assignment(node, &n, target);
            if unit.is_some() {
                self.lines.push(format!("    {}", theme_units::END_MARKER));
            }
            self.assignments.pop();
            return result;
        }
        if node.is::<HandleRootObjectScopeNode>() {
            return self.root_object_scope(node, target);
        }
        if node.is::<XamlNoReturnMethodCallNode>() {
            let (call, _) = self.method_call(node, Some(target))?;
            self.line(format!("{call};"));
            return Ok(());
        }
        if let Some(n) = node.cast::<XamlAstManipulationImperativeNode>() {
            // The value this node is "supposed" to manipulate is discarded.
            let imperative = n.imperative().as_node();
            let Some(manipulation) = imperative.cast::<XamlAstImperativeValueManipulation>() else {
                return Err(unsupported(&imperative, "no emitter for this imperative node"));
            };
            let start = self.lines.len();
            let value = self.value(&manipulation.value().as_node())?;
            self.manipulation(&manipulation.manipulation().as_node(), &value)?;
            on_demand::add_initialization(&mut self.additions, &self.lines, start, &value.expr);
            return Ok(());
        }
        if let Some(n) = node.cast::<FerroNameScopeRegistrationXamlIlNode>() {
            return self.name_scope_registration(node, &n, target);
        }
        if let Some(n) = node.cast::<EnsureCapacityNode>() {
            return self.ensure_capacity(node, &n, target);
        }
        if let Some(n) = node.cast::<DevelopmentKeyNode>() {
            self.line(format!("if rt::development_keys_enabled() {{ rt::set_development_key(&rt::boxed(::core::clone::Clone::clone(&{})), {}); }}", target.expr, rust_string_literal(&n.key)));
            return Ok(());
        }
        if let Some(n) = node.cast::<XamlSourceInfoValueManipulation>() {
            // `XamlSourceInfo.SetXamlSourceInfo(target, new XamlSourceInfo(line, position, document))`.
            let info = self.source_info(node, node.line(), node.position(), n.document.as_deref(), n.source_stamp())?;
            let setter = self.types.method(n.types.xaml_source_info_setter.as_ref())
                .ok_or_else(|| unsupported(node, "SetXamlSourceInfo is not a method of the run-time type system"))?;
            let call = self.declared_call(node, &setter, &[Typed { expr: target.expr.clone(), kind: target.kind }, info])?;
            self.line(format!("{call};"));
            return Ok(());
        }
        Err(unsupported(node, "no emitter for this manipulation node"))
    }

    /// `new XamlSourceInfo(line, position, document)` (the source information of the
    /// node at `line`, `position` of the document named `document`).
    fn source_info(&mut self, node: &Rc<dyn IXamlAstNode>, line: i32, position: i32, document: Option<&str>, stamp: Option<&XamlSourceStamp>) -> EmitResult<Typed<'a>> {
        let types = self.configuration.try_get_ferro_types().map_err(|e| failed(node, e))?;
        let document = match document {
            Some(document) => {
                let path = rust_string_literal(document);
                let path = if stamp.is_some() && !std::path::Path::new(document).has_root() {
                    format!("::core::concat!(::core::env!(\"CARGO_MANIFEST_DIR\"), \"/\", {path})")
                } else {
                    path
                };
                format!("::core::option::Option::Some(::std::string::String::from({path}))")
            }
            None => "::core::option::Option::None".to_string(),
        };
        let arguments = [
            self.exact(Known::I32, format!("{line}_i32")),
            self.exact(Known::I32, format!("{position}_i32")),
            Typed { expr: document, kind: Kind::Exact { id: self.types.known(Known::OptionString), nullable: None } },
        ];
        let mut info = self.constructor_call(node, &types.xaml_source_info_constructor, &arguments)?;
        if let Some(stamp) = stamp {
            let revision = stamp.revision;
            info.expr = format!("{}.with_source_revision({revision}_u64)", info.expr);
            if let Some(uri) = &stamp.loader_uri {
                info.expr = format!("{}.with_loader_uri({})", info.expr, rust_string_literal(uri));
            }
        }
        Ok(self.bind(&info, "source_info"))
    }

    fn styled_class(&self, node: &Rc<dyn IXamlAstNode>, target: &Typed<'a>) -> EmitResult<&'a dyn EmitClass> {
        match target.kind {
            Kind::Class(class) if self.types.is_styled_element(class) => Ok(class),
            _ => Err(unsupported(node, "the target is not a styled element")),
        }
    }

    /// Whether `BeginInit` / `EndInit` are called on a value of the type:
    /// the type is assignable to the initialisation contract of the
    /// language.
    fn supports_initialize(&self, type_: &Rc<dyn IXamlType>) -> bool {
        self.configuration
            .type_mappings
            .support_initialize
            .as_ref()
            .is_some_and(|support_initialize| support_initialize.is_assignable_from(&**type_))
    }

    /// `BeginInit`, the manipulation (with the object on the parent stack of
    /// the context while it runs, if the language keeps a parent stack, the
    /// object is not a value and a node below needs the stack), `EndInit`.
    fn object_initialization(
        &mut self,
        node: &Rc<dyn IXamlAstNode>,
        init: &Rc<XamlObjectInitializationNode>,
        target: &Typed<'a>,
    ) -> EmitResult<()> {
        let type_ = init.type_.borrow().clone();
        let supports_initialize = self.supports_initialize(&type_);
        if supports_initialize {
            // The contract is the one of the styled element; nothing else implements it by a known path.
            self.styled_class(node, target)?;
            if !init.skip_begin_init.get() {
                self.line(format!("{}.begin_init();", target.expr));
            }
        }
        let push_parent = FRAMEWORK_CONTEXT.parent_stack_provider
            && !type_.is_value_type()
            && self.parent_stack_nodes.contains(&node_address(node));
        if push_parent {
            self.uses_context = true;
            if supports_initialize && self.shares_element_statements(target) {
                // A styled element: the clone, the box and the call are one function for each
                // class of element.
                self.line(format!("rt::push_parent(&context, &{});", target.expr));
            } else {
                self.push_parent_statement(target);
            }
        }
        let outer = std::mem::take(&mut self.additions);
        let result = self.manipulation(&init.manipulation().as_node(), target);
        let additions = std::mem::replace(&mut self.additions, outer);
        result?;
        self.leave_content(node, target, &additions)?;
        if supports_initialize && self.shares_element_statements(target) {
            // The end of the initialisation of a styled element (after it leaves the parent
            // stack): one function for every element, with the error path of the member.
            self.line(match push_parent {
                true => format!("rt::pop_parent_end_init(&context, &{}, {}, {})?;", target.expr, node.line(), node.position()),
                false => format!("rt::end_init(&{}, {}, {})?;", target.expr, node.line(), node.position()),
            });
            return Ok(());
        }
        if push_parent {
            self.line("context.pop_parent();".to_string());
        }
        if supports_initialize {
            // The interpreter calls `EndInit` as a member of the contract: its failure is the
            // exception that wraps the exception of the member.
            self.line(format!("{};", invoked(format!("{}.try_end_init()", target.expr), true, node)));
        }
        Ok(())
    }

    /// The class that declares the property of `assignment`, if what the assignment adds to it can wait for the first
    /// reader of the property: an element, added by content that is built on demand itself to an object that is not
    /// initialised as a whole.
    fn content_can_wait(&self, assignment: &XamlPropertyAssignmentNode, target: &Typed<'a>) -> Option<String> {
        if self.deferred_depth == 0 || self.documents.backend.uses_construction_programs() || !is_identifier(&target.expr) {
            return None;
        }
        let Kind::Class(_) = target.kind else { return None };
        let property = &assignment.property;
        if !on_demand::can_wait(property) || self.supports_initialize(&property.declaring_type()) {
            return None;
        }
        let added = assignment.values.borrow().last()?.type_().get_clr_type().ok()?;
        if !self.types.class_of(&*added).is_some_and(|class| self.types.is_styled_element(class)) {
            return None;
        }
        Some(absolute(self.types.class_of(&*property.declaring_type())?.rust_path()?))
    }

    /// Leaves the elements the last statements for `target` add to a property whose content can wait to the first
    /// reader of the property (docs/xaml-themes.md, 2.7): the statements become a function of their own, and
    /// `rt::content_on_demand` gives it to the object, with the static resources it names, which are looked up
    /// where the content is declared. Statements that ask the place for more stay as they are ([`on_demand`]).
    fn leave_content(&mut self, node: &Rc<dyn IXamlAstNode>, target: &Typed<'a>, additions: &[on_demand::Addition]) -> EmitResult<()> {
        let start = on_demand::start_of_last(additions, self.lines.len());
        let (Some(last), Kind::Class(class)) = (additions.last().filter(|last| last.lines.end == self.lines.len()), target.kind) else {
            return Ok(());
        };
        let extensions = (
            self.types.framework_path(FrameworkType::StaticResourceExtension),
            self.types.framework_path(FrameworkType::DynamicResourceExtension),
        );
        let (Some(static_resource), Some(dynamic_resource), Some(path)) = (extensions.0, extensions.1, class.rust_path()) else {
            return Ok(());
        };
        let extensions = on_demand::Extensions { static_resource, dynamic_resource };
        let (before, added) = self.lines.split_at(start);
        let Some(resources) = on_demand::static_resources(before, added, &target.expr, &extensions) else {
            return Ok(());
        };
        let statements = self.lines.split_off(start);
        let function = self.content_function(node, &target.expr, &absolute(path), statements);
        self.uses_context = true;
        self.line(format!(
            "rt::content_on_demand(&context, {}.upcast_ref::<{}>(), &[{}], {function}, {}, {})?;",
            target.expr,
            last.class,
            resources.join(", "),
            node.line(),
            node.position()
        ));
        Ok(())
    }

    /// Writes the function that adds the content `statements` add to the object in the local `owner`, of the class at
    /// `path`, and returns its name.
    fn content_function(&mut self, node: &Rc<dyn IXamlAstNode>, owner: &str, path: &str, statements: Vec<String>) -> String {
        let function = format!("{}_content_{}", self.function_name, self.content_functions.len());
        let document = self.document_name.replace('`', "'").replace(['\r', '\n'], " ");
        let aliases = self.namespace_aliases.clone();
        let (document_info, _) = self.deferred_document(&aliases);
        let statements = theme_styles::dynamic_resource_runs(&mut self.theme_styles, statements);
        let statements = template_values(described_bindings(shared_static_resource_values(self.types, statements)));
        let static_resource = self.types.framework_path(FrameworkType::StaticResourceExtension).unwrap_or_default();
        let (statements, resources) = on_demand::with_held_resources(statements, &static_resource);
        let mut text = format!(
            "/// Adds the content of the object at `{document}({},{})` when somebody first reads it.\n#[optimize(size)]\nfn {function}(\n",
            node.line(),
            node.position()
        );
        text.push_str("    service_provider: &::std::rc::Rc<dyn ::ferroui_base::metadata::IServiceProvider>,\n");
        text.push_str(&format!("    {resources}: &rt::HeldResources,\n"));
        text.push_str(
            ") -> ::core::result::Result<::ferroui_base::metadata::MarkupValue, ::ferroui_markup_xaml::XamlLoadError> {\n",
        );
        text.push_str(&format!("    let context = rt::deferred_context(service_provider, &{document_info});\n"));
        text.push_str(&format!("    let {owner} = rt::content_owner::<{path}>(service_provider);\n"));
        text.push_str(&format!("    context.push_parent(rt::to_value({owner}.clone()));\n"));
        for line in statements {
            text.push_str(&line);
            text.push('\n');
        }
        text.push_str("    ::core::result::Result::Ok(::core::option::Option::None)\n}\n");
        self.content_functions.push(text);
        function
    }

    /// The document of a function that builds deferred content declared where `aliases` are the XML namespaces: the
    /// expression of its `rt::DocumentInfo`, and the table of the namespaces if it is not the one of the document.
    /// Content of a unit with reflection-binding paths builds with the unit's table (#612, root D).
    fn deferred_document(&mut self, aliases: &HashMap<String, String>) -> (String, Option<String>) {
        let table = (*aliases != self.root_namespace_aliases || self.entry_path_types.is_some()).then(|| self.scoped_namespace_table(aliases));
        let document = match &table {
            Some(table) => format!("rt::DocumentInfo {{ base_uri: {}.base_uri, namespaces: {table} }}", self.document),
            None => self.document.clone(),
        };
        (document, table)
    }

    /// Whether the statements of a styled element `target` that are the same at every element
    /// (the parent stack, the intermediate root, the end of the initialisation, the name) are
    /// written as calls of the shared helpers of `rt`: the target is a local, and the
    /// operations are not encoded as construction programs, whose encoder reads the statements
    /// they stand for.
    fn shares_element_statements(&self, target: &Typed<'a>) -> bool {
        is_identifier(&target.expr)
            && !self.documents.backend.uses_construction_programs()
            && matches!(target.kind, Kind::Class(class) if self.types.is_styled_element(class))
    }

    /// `context.push_parent(rt::to_value(target.clone()))`, with the resolved call of the
    /// construction programs when they encode it.
    fn push_parent_statement(&mut self, target: &Typed<'a>) {
        let statement = format!("context.push_parent(rt::to_value({}.clone()))", target.expr);
        if self.documents.backend.uses_construction_programs() && is_identifier(&target.expr) {
            if let Some((ty, false)) = self.construction_type(target.kind) {
                self.record_resolved_call(&statement, construction::ResolvedCall {
                    kind: construction::CallKind::ContextMember,
                    inputs: vec![construction::CallInput::Register(target.expr.clone(), false)],
                    import: format!("Call(|args| {{ let parent = args.value::<{ty}>()?.clone(); args.context()?.push_parent(rt::to_value(parent)); Ok(None) }})"),
                    result: None, line: 0, column: 0,
                });
            }
        }
        self.line(format!("{statement};"));
    }

    /// A property assignment, with the setter the interpreter's plan
    /// decides: one setter is always used; of several, the first that takes
    /// the run-time value of the last value is ([`Self::dynamic_assignment`]).
    fn property_assignment(
        &mut self,
        node: &Rc<dyn IXamlAstNode>,
        assignment: &Rc<XamlPropertyAssignmentNode>,
        target: &Typed<'a>,
    ) -> EmitResult<()> {
        let property_name = assignment.property.name();
        let (setters, value_types) = plan_setters(node, assignment).map_err(|e| failed(node, e))?;
        let setter = match setters.as_slice() {
            [setter] => setter.clone(),
            _ => return self.dynamic_assignment(node, assignment, &setters, &value_types, target),
        };
        if let Some(adder) = setter.as_any().downcast_ref::<AdderSetter>() {
            let start = self.lines.len();
            self.adder_assignment(node, assignment, adder, target)?;
            if let Some(class) = self.content_can_wait(assignment, target) {
                self.additions.push(on_demand::Addition { lines: start..self.lines.len(), class });
            }
            return Ok(());
        }
        if let Some(adder) = setter.as_any().downcast_ref::<ResourceAdderSetter>() {
            // An entry a merge inlined from a document of a unit of the theme (#568) is written
            // between the markers of its unit.
            let unit = match self.deferred_depth {
                0 if self.load_conditions.is_empty() => self.documents.units().and_then(|units| units.unit_of(node)),
                _ => None,
            };
            if let Some(unit) = unit {
                self.lines.push(theme_units::begin_marker(unit));
            }
            // The reflection-binding paths of the unit resolve through a table of the unit's own
            // (#612, root D), pushed around the entry and given to its deferred content.
            let unit_types = unit.and_then(|unit| self.unit_path_types.get(&unit)).filter(|types| !types.is_empty()).cloned();
            let outer_types = match unit_types {
                Some(types) => Some(std::mem::replace(&mut self.entry_path_types, Some(types))),
                None => None,
            };
            let guard = outer_types.as_ref().map(|_| {
                let aliases = self.namespace_aliases.clone();
                let table = self.scoped_namespace_table(&aliases);
                let guard = self.local_named("unit_namespace_scope");
                self.uses_context = true;
                self.line(format!("let {guard} = rt::push_namespace_scope(&context, {table});"));
                guard
            });
            let result = self.resource_assignment(node, assignment, adder, target);
            if let Some(guard) = guard {
                self.line(format!("::core::mem::drop({guard});"));
            }
            if let Some(outer) = outer_types {
                self.entry_path_types = outer;
            }
            if unit.is_some() {
                self.lines.push(format!("    {}", theme_units::END_MARKER));
            }
            return result;
        }
        // The value of an unset-value assignment is not evaluated at all.
        if setter.as_any().is::<UnsetValueSetter>() {
            self.marker(node, &format!("{property_name} (unset)"));
            let statement = self.setter_statement(node, assignment, &setter, target, &SetterValues::None, None)?;
            self.line(statement);
            return Ok(());
        }
        if let Some(event) = subscribed_event(&setter) {
            return self.event_assignment(node, assignment, &event, target);
        }
        if let Some(class) = setter.as_any().downcast_ref::<ClassValueSetter>() {
            return self.class_value_assignment(node, assignment, class, target);
        }
        if let Some(class) = setter.as_any().downcast_ref::<ClassBindingSetter>() {
            return self.class_binding_assignment(node, assignment, class, target);
        }
        if let Some(runtime) = self.direct_setter(&setter) {
            if runtime.declared().is_some() {
                return self.declared_setter_assignment(node, assignment, &runtime, target);
            }
            let is_list = matches!(target.kind, Kind::Exact { id, .. } if id == self.types.known(Known::RuntimeList));
            if is_list && !runtime.is_static && runtime.name == "Add" {
                return self.runtime_list_add(node, assignment, &runtime, target);
            }
        }
        let values = assignment.values.borrow().clone();
        // `(priority, value)`: a binding with a priority does not evaluate the priority at all;
        // a value with a priority evaluates the value, then the priority.
        if let [priority_node, value_node] = values.as_slice() {
            let value_node = value_node.as_node();
            let priority_node = priority_node.as_node();
            let with_priority = setter.as_any().is::<SetValueWithPrioritySetter>();
            if !with_priority && !setter.as_any().is::<BindingWithPrioritySetter>() {
                return Err(unsupported(node, format!("{property_name}: an assignment with 2 values")));
            }
            self.setter_statement(node, assignment, &setter, target, &SetterValues::Checked, Some(""))?;
            self.marker(node, &property_name);
            let value = self.value(&value_node)?;
            let priority = match with_priority {
                true => Some(self.priority_value(&priority_node)?),
                false => None,
            };
            let statement = self.setter_statement(
                node,
                assignment,
                &setter,
                target,
                &SetterValues::Typed(&value, &value_node),
                priority.as_deref(),
            )?;
            self.setter_line(statement);
            return Ok(());
        }
        let [value_node] = values.as_slice() else {
            return Err(unsupported(node, format!("{property_name}: an assignment with {} values", values.len())));
        };
        let value_node = value_node.as_node();
        // What is not supported is known before anything is written.
        self.setter_statement(node, assignment, &setter, target, &SetterValues::Checked, None)?;
        self.marker(node, &property_name);
        let value = self.value(&value_node)?;
        let statement = match self.is_cast_result(&value_node) {
            // The result of a checked cast is held untyped: the setter converts it to the
            // type it declares, as the run-time loader converts the argument of the setter.
            true => self.setter_statement(node, assignment, &setter, target, &SetterValues::Untyped(&value.expr, &value_node), None)?,
            false => self.setter_statement(node, assignment, &setter, target, &SetterValues::Typed(&value, &value_node), None)?,
        };
        self.setter_line(statement);
        Ok(())
    }

    /// Writes the statement of a property assignment after the statements of its value: as one
    /// call of a shared helper of `rt` when the value and the statement are a binding of
    /// `{DynamicResource}` or `{TemplateBinding}` (`fused_dynamic_resource_bind`,
    /// `fused_template_binding_bind`), which replaces the two statements of the value too.
    fn setter_line(&mut self, statement: String) {
        let fused = fused_dynamic_resource_bind(self.types, &self.lines, &statement)
            .or_else(|| fused_template_binding_bind(self.types, &self.lines, &statement, false))
            .map(|fused| (2, fused))
            .or_else(|| {
                // The construction programs encode the statements of the extension themselves.
                (!self.documents.backend.uses_construction_programs())
                    .then(|| fused_compiled_binding_bind(&self.lines, &statement))
                    .flatten()
                    .map(|fused| (4, fused))
            });
        match fused {
            Some((replaced, fused)) => {
                self.lines.truncate(self.lines.len() - replaced);
                self.line(fused);
            }
            None => self.line(statement),
        }
    }

    /// Whether the value of `node` is the result of a checked cast, held untyped in a
    /// local ([`Self::runtime_cast`]).
    fn is_cast_result(&self, node: &Rc<dyn IXamlAstNode>) -> bool {
        match node.cast::<XamlAstNeedsParentStackValueNode>() {
            Some(inner) => inner.base.value().as_node().is::<XamlAstRuntimeCastNode>(),
            None => node.is::<XamlAstRuntimeCastNode>(),
        }
    }

    /// The one value of the assignment of a class (`Classes.name="{Binding ..}"`,
    /// `Classes.name="True"`).
    fn class_value(&mut self, node: &Rc<dyn IXamlAstNode>, assignment: &XamlPropertyAssignmentNode) -> EmitResult<Typed<'a>> {
        let mut values = self.assignment_values(node, assignment)?;
        match (values.pop(), values.is_empty()) {
            (Some(value), true) => Ok(value),
            _ => Err(unsupported(node, format!("{}: the assignment of a class with more than one value", assignment.property.name()))),
        }
    }

    /// `target.Classes.Set(className, value)` (`ClassValueSetter`): the collection read with
    /// the getter of `StyledElement.Classes`, then `Classes.Set(string, bool)`, as the
    /// interpreter calls the two methods.
    fn class_value_assignment(
        &mut self,
        node: &Rc<dyn IXamlAstNode>,
        assignment: &Rc<XamlPropertyAssignmentNode>,
        setter: &ClassValueSetter,
        target: &Typed<'a>,
    ) -> EmitResult<()> {
        let property_name = assignment.property.name();
        let getter = setter
            .types
            .styled_element_classes_property
            .getter()
            .and_then(|getter| self.types.method(getter.as_ref()))
            .ok_or_else(|| unsupported(node, format!("{property_name}: StyledElement.Classes has no getter the type system declares")))?;
        let set = setter.classes_set_method().map_err(|e| failed(node, e))?;
        let set = self
            .types
            .method(set.as_ref())
            .ok_or_else(|| unsupported(node, format!("{property_name}: Classes.Set is not a method the type system declares")))?;
        let classes_type = self.declared_return(node, &getter)?;
        self.marker(node, &property_name);
        let value = self.class_value(node, assignment)?;
        let value = self.bind(&value, "value");
        let read = self.declared_call(node, &getter, &[Typed { expr: target.expr.clone(), kind: target.kind }])?;
        let classes = self.local_named("classes");
        self.line(format!("let {classes} = {read};"));
        let classes = Typed { expr: classes, kind: self.kind_of(classes_type) };
        let name = self.exact(Known::String, format!("::std::string::String::from({})", rust_string_literal(&setter.class_name)));
        let call = self.declared_call(node, &set, &[classes, name, value])?;
        self.line(format!("{call};"));
        Ok(())
    }

    /// `StyledElementExtensions.BindClass(target, className, binding, null)`
    /// (`ClassBindingSetter`): the typed function of the declared method; what it returns
    /// (the subscription) is dropped, as the interpreter drops it.
    fn class_binding_assignment(
        &mut self,
        node: &Rc<dyn IXamlAstNode>,
        assignment: &Rc<XamlPropertyAssignmentNode>,
        setter: &ClassBindingSetter,
        target: &Typed<'a>,
    ) -> EmitResult<()> {
        let property_name = assignment.property.name();
        let bind = self
            .types
            .method(setter.types.classes_bind_method.as_ref())
            .ok_or_else(|| unsupported(node, format!("{property_name}: StyledElementExtensions.BindClass is not a method the type system declares")))?;
        self.marker(node, &property_name);
        let binding = self.class_value(node, assignment)?;
        let name = self.exact(Known::String, format!("::std::string::String::from({})", rust_string_literal(&setter.class_name)));
        let anchor = Typed { expr: "::core::option::Option::None".to_string(), kind: Kind::Null };
        let call = self.declared_call(node, &bind, &[Typed { expr: target.expr.clone(), kind: target.kind }, name, binding, anchor])?;
        self.line(format!("let _ = {call};"));
        Ok(())
    }

    /// The priority of an assignment with a priority, held in a local.
    fn priority_value(&mut self, node: &Rc<dyn IXamlAstNode>) -> EmitResult<String> {
        let priority = self.value(node)?;
        let text = self
            .coerce(&priority, self.types.known(Known::BindingPriority))
            .ok_or_else(|| unsupported(node, "a priority that is not a binding priority"))?;
        let local = self.local_named("priority");
        self.line(format!("let {local} = {text};"));
        Ok(local)
    }

    /// The statement a property setter performs with the value (`values`):
    /// `target.set_value(definition, value)` for the accessor the type system
    /// builds for a registered property, a call of the typed function of a
    /// declared setter, `rt::bind` for a binding setter, `rt::unset_value`
    /// for an unset-value setter.
    fn setter_statement(
        &self,
        node: &Rc<dyn IXamlAstNode>,
        assignment: &XamlPropertyAssignmentNode,
        setter: &Rc<dyn IXamlPropertySetter>,
        target: &Typed<'a>,
        values: &SetterValues<'_, 'a>,
        priority: Option<&str>,
    ) -> EmitResult<String> {
        let property_name = assignment.property.name();
        // The setters of registered properties act on the property store of an object.
        let object_target = || match target.kind {
            Kind::Class(_) => Ok(()),
            _ => Err(unsupported(node, format!("{property_name}: the target is not an object of the object model"))),
        };
        let any = setter.as_any();
        if let Some(unset) = any.downcast_ref::<UnsetValueSetter>() {
            object_target()?;
            let definition = self.registered_definition(node, &property_name, &unset.ferro_property())?;
            return Ok(format!("rt::unset_value({}.upcast_ref::<::ferroui_base::FerroObject>(), {definition});", target.expr));
        }
        let binding_field = match (any.downcast_ref::<BindingSetter>(), any.downcast_ref::<BindingWithPrioritySetter>()) {
            (Some(binding), _) => Some(binding.ferro_property()),
            // The priority is discarded: a binding decides its own priority.
            (None, Some(binding)) => Some(binding.ferro_property()),
            (None, None) => None,
        };
        if let Some(set) = any.downcast_ref::<SetValueWithPrioritySetter>() {
            object_target()?;
            let field = set.ferro_property();
            let definition = self.registered_definition(node, &property_name, &field)?;
            let property = self.types.field(field.as_ref()).and_then(|field| field.ferro_property())
                .ok_or_else(|| unsupported(node, format!("{property_name}: not a registered property")))?;
            if property.is_direct() {
                return Err(unsupported(node, format!("{property_name}: a direct property set with a priority")));
            }
            let value = match values {
                SetterValues::Typed(value, value_node) => self.coerce(value, property.property_type()).ok_or_else(|| {
                    let refused = self.refused_literal(value, property.property_type());
                    unsupported(
                        value_node,
                        format!(
                            "{property_name}: {}",
                            refused.unwrap_or_else(|| format!("the value cannot be stated as `{}`", property.property_type_name()))
                        ),
                    )
                })?,
                SetterValues::Untyped(local, value_node) => {
                    untyped_argument(local, &format!("{}.{}", property.owner_name(), property.name()), 1, value_node)
                }
                SetterValues::Checked => return Ok(String::new()),
                SetterValues::None => return Err(unsupported(node, format!("{property_name}: a setter without its value"))),
            };
            let priority = priority.ok_or_else(|| unsupported(node, format!("{property_name}: a priority setter without a priority")))?;
            return Ok(format!("{}.set_value_with_priority({definition}, {value}, {priority});", target.expr));
        }
        if let Some(binding_field) = binding_field {
            object_target()?;
            let definition = self.registered_definition(node, &property_name, &binding_field)?;
            let (value, line, position) = match values {
                SetterValues::Typed(value, value_node) => {
                    let expr = match value.kind {
                        Kind::Class(_) => format!("{}.clone()", value.expr),
                        Kind::SystemType { .. } => self
                            .coerce(value, self.types.known(Known::Object))
                            .ok_or_else(|| unsupported(value_node, "a type without a run-time representation"))?,
                        _ => value.expr.clone(),
                    };
                    (expr, value_node.line(), value_node.position())
                }
                SetterValues::Untyped(local, value_node) => (format!("{local}.clone()"), value_node.line(), value_node.position()),
                SetterValues::Checked | SetterValues::None => (String::new(), 0, 0),
            };
            return Ok(format!(
                "rt::bind({}.upcast_ref::<::ferroui_base::FerroObject>(), {definition}, {value}, {line}, {position})?;",
                target.expr
            ));
        }
        if let Some(event) = any.downcast_ref::<XBindEventSetter>() {
            // An `{x:Bind}` of an event (step X4 of docs/porting/x-bind.md): the provided binding
            // subscribes its handler while the bindings of its root are initialized.
            let (value, line, position) = match values {
                SetterValues::Typed(value, value_node) => {
                    let expr = match value.kind {
                        Kind::Class(_) => format!("{}.clone()", value.expr),
                        _ => value.expr.clone(),
                    };
                    (expr, value_node.line(), value_node.position())
                }
                SetterValues::Untyped(local, value_node) => (format!("{local}.clone()"), value_node.line(), value_node.position()),
                SetterValues::Checked => return Ok(String::new()),
                SetterValues::None => return Err(unsupported(node, format!("{property_name}: a setter without its value"))),
            };
            return match &event.event {
                XBindEventKind::Routed { event_field } => {
                    object_target()?;
                    let routed = self.routed_event(node, &property_name, event_field)?;
                    Ok(format!("rt::x_bind_routed_event(&{}, &{routed}, {value}, {line}, {position})?;", target.expr))
                }
                XBindEventKind::Plain { declaring_type } => {
                    let markup = self.markup_expr(node, declaring_type)?;
                    let instance = match target.kind {
                        Kind::Class(_) => format!("rt::to_value({}.clone())", target.expr),
                        Kind::Exact { .. } => format!("rt::to_value({})", owned(&target.expr)),
                        Kind::Null | Kind::SystemType { .. } => {
                            return Err(unsupported(node, format!("{property_name}: the target of the event is not an object")));
                        }
                    };
                    Ok(format!(
                        "rt::x_bind_event({markup}, {}, {instance}, {value}, {line}, {position})?;",
                        rust_string_literal(&event.name)
                    ))
                }
            };
        }
        if let Some(add) = any.downcast_ref::<XamlDirectCallAddHandler>() {
            // `target.AddHandler(EventField, handler, RoutingStrategies.Direct | RoutingStrategies.Bubble, false)`.
            object_target()?;
            let event = self.routed_event(node, &property_name, &add.event_field)?;
            let handler = match values {
                SetterValues::Typed(value, value_node) => self.coerce(value, self.types.known(Known::Delegate)).ok_or_else(|| {
                    unsupported(value_node, format!("{property_name}: the handler is not the delegate of a method"))
                })?,
                // The interpreter passes the untyped value to `AddHandler`, which takes a delegate
                // or fails; the plan of an assignment of a method name leaves one setter.
                SetterValues::Untyped(_, value_node) => {
                    return Err(unsupported(value_node, format!("{property_name}: a handler chosen at run time")));
                }
                SetterValues::Checked => return Ok(String::new()),
                SetterValues::None => return Err(unsupported(node, format!("{property_name}: a setter without its value"))),
            };
            let statement = format!("rt::add_handler_with_context(&context, &{}, &{event}, {handler})", target.expr);
            if self.documents.backend.uses_construction_programs() && is_identifier(&target.expr)
                && (handler.starts_with("rt::method_delegate(&context, ") || handler.starts_with("rt::static_method_delegate("))
            {
                if let Some((ty, true)) = self.construction_type(target.kind) {
                    // method_delegate captures the document root weakly through its original
                    // context. Its resolved method and event are the native part of this import.
                    let call = format!("let target = args.object::<{ty}>()?; let context = args.context()?; rt::add_handler_with_context(context, &target, &{event}, {}); Ok(None)",
                        handler.replacen("rt::method_delegate(&context, ", "rt::method_delegate(context, ", 1));
                    self.record_resolved_call(&statement, construction::ResolvedCall {
                        kind: construction::CallKind::ContextMember,
                        inputs: vec![construction::CallInput::Register(target.expr.clone(), true)],
                        import: format!("Call(|args| {{ {call} }})"),
                        result: None, line: 0, column: 0,
                    });
                }
            }
            return Ok(format!("{statement};"));
        }
        if let Some(adder) = any.downcast_ref::<AdderSetter>() {
            return self.adder_statement(node, assignment, adder, target, values);
        }
        let runtime = self
            .direct_setter(setter)
            .ok_or_else(|| unsupported(node, format!("{property_name}: not a plain property setter")))?;
        if runtime.declared().is_some() {
            // A declared setter in a choice at run time: the value converted to the declared type.
            let mut arguments = vec![Typed { expr: target.expr.clone(), kind: target.kind }];
            match values {
                SetterValues::Untyped(local, value_node) => {
                    let handle = runtime
                        .parameter_handles
                        .last()
                        .copied()
                        .flatten()
                        .ok_or_else(|| unsupported(node, format!("{property_name}: a parameter without a Rust type")))?;
                    let member = self.member_name(&runtime);
                    arguments.push(Typed {
                        expr: untyped_argument(local, &member, runtime.parameters.len() - 1, value_node),
                        kind: Kind::Exact { id: handle.id(), nullable: None },
                    });
                }
                SetterValues::Typed(value, _) => arguments.push(Typed { expr: value.expr.clone(), kind: value.kind }),
                SetterValues::Checked => return Ok(String::new()),
                SetterValues::None => return Err(unsupported(node, format!("{property_name}: a setter without its value"))),
            }
            return Ok(format!("{};", self.declared_call(node, &runtime, &arguments)?));
        }
        object_target()?;
        let (property, definition) = self.registered_accessor(node, assignment, &runtime)?;
        let value = match values {
            SetterValues::Typed(value, value_node) => self.coerce(value, property.property_type()).ok_or_else(|| {
                let refused = self.refused_literal(value, property.property_type());
                unsupported(
                    value_node,
                    format!(
                        "{property_name}: {}",
                        refused.unwrap_or_else(|| format!("the value cannot be stated as `{}`", property.property_type_name()))
                    ),
                )
            })?,
            SetterValues::Untyped(local, value_node) => untyped_argument(local, &self.member_name(&runtime), 0, value_node),
            SetterValues::Checked => return Ok(String::new()),
            SetterValues::None => return Err(unsupported(node, format!("{property_name}: a setter without its value"))),
        };
        let call = if property.is_direct() { "set_direct_value" } else { "set_value" };
        let statement = format!("{}.{call}({definition}, {value})", target.expr);
        if let SetterValues::Typed(source, _) = values {
            self.record_register_setter(target, source, property.property_type(), &value, call, &definition, &statement);
        } else if let SetterValues::Untyped(source, value_node) = values {
            if self.documents.backend.uses_construction_programs() && is_identifier(&target.expr) && is_identifier(source) {
                // The cast/overload produced a MarkupValue. Keep the setter's original
                // exact argument conversion, including its member name and value position.
                let member = rust_string_literal(&self.member_name(&runtime));
                self.record_resolved_call(&statement, construction::ResolvedCall {
                    kind: construction::CallKind::RegisterSetter,
                    inputs: vec![construction::CallInput::Register(target.expr.clone(), true),
                                 construction::CallInput::Register((*source).to_owned(), false)],
                    import: format!("RegisterSetter(|target, input, line, column| {{ let value = input.value::<::ferroui_base::metadata::MarkupValue>()?.clone(); target.{call}({definition}, rt::exact(value, {member}, 0, line, column)?); Ok(()) }})"),
                    result: None, line: value_node.line(), column: value_node.position(),
                });
            }
        }
        Ok(format!("{statement};"))
    }

    fn record_register_setter(&self, target: &Typed<'a>, source: &Typed<'a>, property_type: TypeKey<'a>,
        value: &str, method: &str, definition: &str, statement: &str) {
        if !self.documents.backend.uses_construction_programs() || !is_identifier(&target.expr)
            || !is_identifier(&source.expr) || matches!(source.expr.as_str(), "true" | "false") {
            return;
        }
        let Some((ty, object)) = self.construction_type(source.kind) else { return };
        // A compiler local can have extra facts about a literal. Only share conversions
        // whose expression is identical when resolved on an ordinary named operand.
        let operand = "__ferroui_value_operand";
        let Some(rhs) = self.coerce(&Typed { expr: operand.to_owned(), kind: source.kind }, property_type) else { return };
        if !rhs.contains(operand) || rhs.replace(operand, &source.expr) != value {
            return;
        }
        let (line, column) = self.position.get();
        let position = format!(", {line}, {column})?");
        let positioned = rhs.contains(&position);
        let rhs = rhs.replace(&position, ", line, column)?").replace(operand, "(*source)");
        let read = if object { "object_ref" } else { "value" };
        let coordinates = if positioned { "line, column" } else { "_, _" };
        self.record_resolved_call(statement, construction::ResolvedCall {
            kind: construction::CallKind::RegisterSetter,
            inputs: vec![construction::CallInput::Register(target.expr.clone(), true),
                         construction::CallInput::Register(source.expr.clone(), object)],
            import: format!("RegisterSetter(|target, input, {coordinates}| {{ let source = input.{read}::<{ty}>()?; target.{method}({definition}, {rhs}); Ok(()) }})"),
            result: None, line: if positioned { line } else { 0 }, column: if positioned { column } else { 0 },
        });
    }

    /// The adder of a collection property as one of the setters of a choice at run time
    /// (a value in property element syntax, `<Button.Theme><StaticResource ../></Button.Theme>`,
    /// may be the value of the property or an item of the collection the property holds):
    /// `getter(target).Add(value)`, the collection read when the setter is chosen and the
    /// value converted to the type the adder declares, as the interpreter calls the two
    /// methods (`call_standard_setter`). The assignment of a single adder is
    /// [`Self::adder_assignment`], which reads the collection before the values.
    fn adder_statement(
        &self,
        node: &Rc<dyn IXamlAstNode>,
        assignment: &XamlPropertyAssignmentNode,
        adder: &AdderSetter,
        target: &Typed<'a>,
        values: &SetterValues<'_, 'a>,
    ) -> EmitResult<String> {
        let property_name = assignment.property.name();
        let getter = self.types.method(adder.getter().as_ref())
            .ok_or_else(|| unsupported(node, format!("{property_name}: the getter is not a method of the run-time type system")))?;
        let add = self.types.method(adder.adder().as_ref())
            .ok_or_else(|| unsupported(node, format!("{property_name}: the adder is not a method of the run-time type system")))?;
        let (call, collection_type) = match getter.declared() {
            Some(_) => {
                let collection_type = self.declared_return(node, &getter)?;
                (self.declared_call(node, &getter, std::slice::from_ref(target))?, collection_type)
            }
            None => self.registered_getter(node, assignment, &getter, target)?,
        };
        let collection = Typed { expr: call, kind: self.kind_of(collection_type) };
        let handle = add
            .parameter_handles
            .last()
            .copied()
            .flatten()
            .ok_or_else(|| unsupported(node, format!("{property_name}: the adder has a parameter without a Rust type")))?;
        let value = match values {
            SetterValues::Untyped(local, value_node) => untyped_argument(local, &self.member_name(&add), add.parameters.len().saturating_sub(1), value_node),
            // Only whether the statement can be written: the value stands for one of the declared type.
            SetterValues::Checked => "value".to_string(),
            SetterValues::Typed(_, value_node) => {
                return Err(unsupported(value_node, format!("{property_name}: the adder of a collection in a choice at run time, with a typed value")));
            }
            SetterValues::None => return Err(unsupported(node, format!("{property_name}: a setter without its value"))),
        };
        let value = Typed { expr: value, kind: Kind::Exact { id: handle.id(), nullable: None } };
        let statement = format!("{};", self.declared_call(node, &add, &[collection, value])?);
        Ok(match values {
            SetterValues::Checked => String::new(),
            _ => statement,
        })
    }

    /// The routed event the static field `field` holds (`Button.ClickEvent`): the typed
    /// function of the declared field, which yields the typed handle of the event. The
    /// interpreter reads the same field and attaches the handler to the event behind the
    /// handle.
    fn routed_event(&self, node: &Rc<dyn IXamlAstNode>, property_name: &str, field: &Rc<dyn IXamlField>) -> EmitResult<String> {
        let runtime = self.types.field(field.as_ref()).ok_or_else(|| {
            unsupported(node, format!("{property_name}: the field of the routed event is not a field of the type system of the host"))
        })?;
        let FieldValue::Declared { name, emit, .. } = &runtime.value else {
            return Err(unsupported(node, format!("{property_name}: the field of the routed event is not a declared field")));
        };
        let emit = emit.as_ref().ok_or_else(|| unsupported(node, format!("{name}: the declaration has no typed function")))?;
        if emit.fallible {
            return Err(unsupported(node, format!("{name}: a routed event read through a fallible member")));
        }
        let declaring = runtime.declaring_type.clone().ok_or_else(|| unsupported(node, format!("{name}: the declaring type is gone")))?;
        let owner = self.type_path(node, &declaring)?;
        Ok(format!("{owner}::{}()", emit.function))
    }

    /// The delegate of a method of the root object named in markup
    /// (`XamlLoadMethodDelegateNode`: `new TDelegate(root, &Method)`), which the transform
    /// found by name among the methods of the root class and checked against the `Invoke`
    /// of the delegate type (the parameters exactly, or wider ones): `rt::method_delegate`
    /// over the root object of the context, with the typed function of the declared method
    /// called with the instance and the arguments in the types it declares. The delegate
    /// holds its instance weakly and reports a failure to the dispatcher, as the interpreter's does.
    fn method_delegate(&mut self, node: &Rc<dyn IXamlAstNode>, delegate: &Rc<XamlLoadMethodDelegateNode>) -> EmitResult<Typed<'a>> {
        let name = delegate.method.name();
        if !delegate.base.value().as_node().is::<XamlRootObjectNode>() {
            return Err(unsupported(node, format!("{name}: a delegate over another object than the root object")));
        }
        let method = self
            .types
            .method(delegate.method.as_ref())
            .ok_or_else(|| unsupported(node, format!("{name}: the method is not a method of the type system of the host")))?;
        let declared = method
            .declared()
            .filter(|declared| declared.kind == DeclaredKind::Method)
            .ok_or_else(|| unsupported(node, format!("{name}: the method is not a method markup metadata declares")))?;
        let emit = declared.emit().ok_or_else(|| unsupported(node, format!("{name}: the declaration has no typed function")))?;
        // The run-time loader hands a class a method returns to the caller in a form of its
        // own, which generated code does not have.
        let returns_type = declared
            .returns
            .is_some_and(|returned| returned == self.types.known(Known::Class) || returned == self.types.known(Known::OptionClass));
        if returns_type {
            return Err(unsupported(node, format!("{name}: a method that returns a type")));
        }
        let owner = self.owner_path(node, &method)?;
        let count = method.parameters.len();
        let mut arguments: Vec<&str> = Vec::with_capacity(count + 1);
        if !method.is_static {
            arguments.push("this");
        }
        arguments.extend(std::iter::repeat_n("arguments.next()?", count));
        let call = format!("{owner}::{}({})", emit.function, arguments.join(", "));
        let call = if emit.fallible { format!("{call}?") } else { call };
        let body = match declared.returns {
            Some(_) => format!("::core::result::Result::Ok(rt::delegate_result({call}))"),
            None => format!("{{ {call}; ::core::result::Result::Ok(::core::option::Option::None) }}"),
        };
        let parameter = if count == 0 { "_arguments" } else { "arguments" };
        let expr = match method.is_static {
            true => format!("rt::static_method_delegate({count}, |{parameter}| {body})"),
            false => {
                self.uses_context = true;
                format!("rt::method_delegate(&context, {count}, |this, {parameter}| {body})")
            }
        };
        Ok(self.exact(Known::Delegate, expr))
    }

    /// The subscription of an event that is not a routed event (`target.Event += handler`,
    /// the direct call of `add_Event`): metadata declares the subscription as a callable
    /// without a typed function, so it is invoked by the name of the event through the
    /// metadata of the declaring type, the very subscription the interpreter invokes
    /// (`rt::add_event_handler`; xaml.md 9.5.3, form C).
    fn event_assignment(
        &mut self,
        node: &Rc<dyn IXamlAstNode>,
        assignment: &Rc<XamlPropertyAssignmentNode>,
        event: &SubscribedEvent,
        target: &Typed<'a>,
    ) -> EmitResult<()> {
        let property_name = assignment.property.name();
        let values = assignment.values.borrow().clone();
        let [value_node] = values.as_slice() else {
            return Err(unsupported(node, format!("{property_name}: a subscription with {} values", values.len())));
        };
        let value_node = value_node.as_node();
        let markup = self.markup_expr(node, &event.declaring)?;
        let instance = if event.is_static { "None".to_string() } else { match target.kind {
            Kind::Class(_) => format!("rt::to_value({}.clone())", target.expr),
            Kind::Exact { .. } => format!("rt::to_value({})", owned(&target.expr)),
            Kind::Null | Kind::SystemType { .. } => {
                return Err(unsupported(node, format!("{property_name}: the target of the subscription is not an object")));
            }
        }};
        self.marker(node, &property_name);
        // Only a handler of an event with a remover needs the descriptor of its method: the
        // remover compares it with a delegate of the same method and target. Every other
        // handler keeps the direct typed call.
        let value = match value_node.cast::<XamlLoadMethodDelegateNode>().filter(|_| event.paired) {
            Some(delegate) => self.removable_method_delegate(&value_node, &delegate)?,
            None => self.value(&value_node)?,
        };
        let handler = self
            .coerce(&value, self.types.known(Known::Delegate))
            .ok_or_else(|| unsupported(&value_node, format!("{property_name}: the handler is not the delegate of a method")))?;
        self.line(format!(
            "rt::add_event_handler({markup}, {}, {instance}, {handler}, {}, {})?;",
            rust_string_literal(&event.name),
            node.line(),
            node.position()
        ));
        Ok(())
    }

    /// The delegate of a named handler of an event with a remover: it carries the descriptor
    /// of the declared method, so that the remover finds it, and keeps a failure of the method
    /// for the invocation that raises the event.
    fn removable_method_delegate(
        &mut self,
        node: &Rc<dyn IXamlAstNode>,
        delegate: &Rc<XamlLoadMethodDelegateNode>,
    ) -> EmitResult<Typed<'a>> {
        let name = delegate.method.name();
        if !delegate.base.value().as_node().is::<XamlRootObjectNode>() {
            return Err(unsupported(node, format!("{name}: a delegate over another object than the root object")));
        }
        if delegate.method.is_generic_method() { return Err(unsupported(node, "a generic named handler")); }
        let returns = self.types.method(&*delegate.method).and_then(|method| method.declared().and_then(|d| d.returns));
        if returns.is_some_and(|returned| returned == self.types.known(Known::Class) || returned == self.types.known(Known::OptionClass)) {
            return Err(unsupported(node, format!("{name}: a method that returns a type")));
        }
        let declaring = delegate.method.declaring_type();
        let ordinal = declaring.methods().into_iter().filter(|m| m.name() == name)
            .position(|m| m.equals(&*delegate.method)).ok_or_else(|| unsupported(node, "the named handler's declared overload is absent"))?;
        let markup = self.markup_expr(node, &declaring)?;
        self.uses_context = true;
        let expr = format!("rt::declared_method_handler(&context, {markup}, {}, {ordinal}, ({}, {}))?", rust_string_literal(&name), node.line(), node.position());
        Ok(self.exact(Known::Delegate, expr))
    }

    /// `Type.Member`, as the loader names a member in an argument error.
    fn member_name(&self, method: &MethodInfo<'a>) -> String {
        match &method.declaring_type {
            Some(declaring) => format!("{}.{}", declaring.full_name(), method.name),
            None => method.name.clone(),
        }
    }

    /// The definition of the registered property in the static field
    /// `field` of a custom setter.
    fn registered_definition(&self, node: &Rc<dyn IXamlAstNode>, property_name: &str, field: &Rc<dyn IXamlField>) -> EmitResult<String> {
        let property = self.types.field(field.as_ref()).and_then(|field| field.ferro_property())
            .ok_or_else(|| unsupported(node, format!("{property_name}: not a registered property")))?;
        let declaring_type = field.declaring_type();
        self.types.property_definition(property, self.types.class_of(&*declaring_type))
            .map_err(|reason| unsupported(node, format!("{property_name}: {reason}")))
    }

    /// The registered property `runtime` is the accessor of (the setter the
    /// type system builds for it, `set_value_untyped(property, value,
    /// LocalValue)`, not a declared one), with the expression of its
    /// definition.
    fn registered_accessor(
        &self,
        node: &Rc<dyn IXamlAstNode>,
        assignment: &XamlPropertyAssignmentNode,
        runtime: &MethodInfo<'a>,
    ) -> EmitResult<(&'a dyn EmitProperty, String)> {
        let property_name = assignment.property.name();
        let field = XamlIlFerroPropertyHelper::try_get_ferro_property_field(&assignment.property)
            .ok_or_else(|| unsupported(node, format!("{property_name}: not a registered property")))?;
        let property = self.types.field(field.as_ref()).and_then(|field| field.ferro_property())
            .ok_or_else(|| unsupported(node, format!("{property_name}: not a registered property")))?;
        let expected_name = match runtime.is_static {
            true => format!("Set{}", property.name()),
            false => format!("set_{}", property.name()),
        };
        let expected_parameters = if runtime.is_static { 2 } else { 1 };
        let declares = runtime.declaring_type.as_ref().is_some_and(|declaring| declaring.equals(&*field.declaring_type()));
        let is_plain_accessor = runtime.built
            && runtime.name == expected_name
            && runtime.parameters.len() == expected_parameters
            && declares;
        if !is_plain_accessor {
            return Err(unsupported(node, format!("{property_name}: the setter is a declared member")));
        }
        if property.is_read_only() {
            return Err(unsupported(node, format!("{property_name}: a read-only property")));
        }
        let declaring_type = field.declaring_type();
        let definition = self.types.property_definition(property, self.types.class_of(&*declaring_type))
            .map_err(|reason| unsupported(node, format!("{property_name}: {reason}")))?;
        Ok((property, definition))
    }

    /// An assignment whose setter is chosen at run time (the dynamic setter
    /// of the interpreter's `property_assignment`): the value in its untyped
    /// form, then each setter in order of the plan, taken if the value is an
    /// instance of its parameter type (not checked where the static type of
    /// the value proves it; a non-null value where the setter refuses null),
    /// then the first setter that allows null for a null value, else the
    /// loader's error.
    fn dynamic_assignment(
        &mut self,
        node: &Rc<dyn IXamlAstNode>,
        assignment: &Rc<XamlPropertyAssignmentNode>,
        setters: &[Rc<dyn IXamlPropertySetter>],
        value_types: &[Rc<dyn IXamlType>],
        target: &Typed<'a>,
    ) -> EmitResult<()> {
        let property_name = assignment.property.name();
        let values = assignment.values.borrow().clone();
        // One value, or a priority and a value (the setters with a priority).
        let (priority_node, value_node, dynamic_type) = match (values.as_slice(), value_types) {
            ([value_node], [dynamic_type]) => (None, value_node.as_node(), dynamic_type.clone()),
            ([priority_node, value_node], [_, dynamic_type]) => {
                (Some(priority_node.as_node()), value_node.as_node(), dynamic_type.clone())
            }
            _ => {
                return Err(unsupported(
                    node,
                    format!("{property_name}: a choice at run time among setters of {} values", values.len()),
                ));
            }
        };
        let dynamic_type = &dynamic_type;
        // The branches, decided before anything is written.
        let mut branches: Vec<(Option<setter_choice::Predicate>, Rc<dyn IXamlPropertySetter>)> = Vec::with_capacity(setters.len());
        let mut first_allowing_null: Option<Rc<dyn IXamlPropertySetter>> = None;
        for setter in setters {
            let allows_null = setter.binder_parameters().allow_runtime_null.get();
            if allows_null && first_allowing_null.is_none() {
                first_allowing_null = Some(setter.clone());
            }
            let parameter = setter
                .parameters()
                .last()
                .cloned()
                .ok_or_else(|| unsupported(node, format!("{property_name}: a setter without a value parameter")))?;
            let condition = if !parameter.is_assignable_from(&**dynamic_type) {
                let checked = match parameter.is_nullable() {
                    true => parameter.generic_arguments().into_iter().next().unwrap_or_else(|| parameter.clone()),
                    false => parameter.clone(),
                };
                Some(setter_choice::Predicate::Instance(self.handle_expr(node, &checked)?))
            } else if !allows_null {
                Some(setter_choice::Predicate::NonNull)
            } else {
                None
            };
            let checked_priority = priority_node.as_ref().map(|_| "");
            self.setter_statement(node, assignment, setter, target, &SetterValues::Checked, checked_priority)?;
            branches.push((condition, setter.clone()));
        }
        self.marker(node, &format!("{property_name} (setter chosen at run time)"));
        // Every value is evaluated, in order, before the choice.
        let priority = match &priority_node {
            Some(priority_node) => Some(self.priority_value(priority_node)?),
            None => None,
        };
        let value_start = self.lines.len();
        let value = self.value(&value_node)?;
        self.position.set((node.line(), node.position()));
        // A freshly constructed default TemplateBinding provides itself as a non-null binding, and so does a DynamicResource.
        // Only eliminate an ordered overload choice when that fact proves its very first branch.
        // Priority has already been evaluated in source order; this binding setter discards it.
        if let Some((_, first)) = branches.first().filter(|(condition, first)| {
            self.lines.len() == value_start + 2
                && matches!(condition, Some(setter_choice::Predicate::NonNull))
                && (first.as_any().is::<BindingSetter>() || first.as_any().is::<BindingWithPrioritySetter>())
        }) {
            let bind = self.setter_statement(node, assignment, first, target, &SetterValues::Typed(&value, &value_node), priority.as_deref())?;
            let written = &self.lines[value_start..];
            // The other backends find the template bindings in the whole body (`theme_styles::resolve_template_bindings`).
            let template_binding =
                || fused_template_binding_bind(self.types, written, &bind, true).filter(|_| self.documents.backend.uses_construction_programs());
            if let Some(fused) = fused_dynamic_resource_bind(self.types, written, &bind).or_else(template_binding) {
                self.lines.truncate(value_start);
                self.line(fused);
                return Ok(());
            }
        }
        let local = self.local_named("value");
        let untyped = match value.kind {
            Kind::SystemType { .. } => {
                return Err(unsupported(&value_node, format!("{property_name}: a type value in a choice of the setter at run time")));
            }
            Kind::Null => "::core::option::Option::None".to_string(),
            Kind::Class(_) => format!("rt::to_value({}.clone())", value.expr),
            Kind::Exact { .. } => format!("rt::to_value({})", value.expr),
        };
        self.line(format!("let {local}: ::ferroui_base::metadata::MarkupValue = {untyped};"));
        let mut lines: Vec<String> = Vec::new();
        let mut closed = false;
        for (index, (condition, setter)) in branches.iter().enumerate() {
            let statement = self.setter_statement(node, assignment, setter, target, &SetterValues::Untyped(&local, &value_node), priority.as_deref())?;
            match (condition, index) {
                (Some(condition), 0) => lines.push(format!("if {} {{", condition.native(&local))),
                (Some(condition), _) => lines.push(format!("}} else if {} {{", condition.native(&local))),
                (None, 0) => lines.push("{".to_string()),
                (None, _) => lines.push("} else {".to_string()),
            }
            lines.push(format!("    {statement}"));
            if condition.is_none() {
                closed = true;
                break;
            }
        }
        if !closed {
            if let Some(setter) = &first_allowing_null {
                let statement = self.setter_statement(node, assignment, setter, target, &SetterValues::Untyped(&local, &value_node), priority.as_deref())?;
                lines.push(format!("}} else if {local}.is_none() {{"));
                lines.push(format!("    {statement}"));
            }
            lines.push("} else {".to_string());
            lines.push(format!(
                "    return ::core::result::Result::Err(rt::no_setter({}, &{local}, {}, {}));",
                rust_string_literal(&property_name),
                node.line(),
                node.position()
            ));
        }
        lines.push("}".to_string());
        // The choice of a `{StaticResource}` value as one call of the shared helper (#568, step 5).
        if let Some(call) = theme_styles::resource_choice(&local, &lines) {
            self.line(call);
            return Ok(());
        }
        if self.documents.backend.uses_construction_programs()
            && self.emit_setter_choice(node, assignment, target, &value_node, &local, priority.as_deref(), &branches, first_allowing_null.as_ref())? {
            return Ok(());
        }
        for line in lines {
            self.line(line);
        }
        Ok(())
    }

    /// The expression of the canonical handle of a type (`rt::class_handle`
    /// of a class, `rt::markup_handle` of a markup type), for a run-time
    /// type check.
    fn handle_expr(&self, node: &Rc<dyn IXamlAstNode>, type_: &Rc<dyn IXamlType>) -> EmitResult<String> {
        if !self.types.is_own(&**type_) {
            return Err(unsupported(node, format!("{} is not a type of the run-time type system", type_.get_fqn())));
        }
        let handle = self.types.handle_of(&**type_).ok_or_else(|| unsupported(node, format!("{} has no handle", type_.full_name())))?;
        if let Some(primitive) = self.types.primitive_type_name(handle.id()) {
            return Ok(format!("::ferroui_base::data::core::ValueType::of::<{primitive}>()"));
        }
        if let Some(class) = self.types.class_of(&**type_) {
            let path = class
                .rust_path()
                .ok_or_else(|| unsupported(node, format!("no public Rust path is recorded for {}", type_.full_name())))?;
            if class.handle() != Some(handle.id()) {
                return Err(unsupported(node, format!("the handle of {} is not the handle of its class", type_.full_name())));
            }
            return Ok(format!("rt::class_handle(<{} as ::ferroui_base::StaticType>::TYPE)", absolute(path)));
        }
        // An element reference (`Option<ElementRef<Control>>`): named by its class.
        if let Some((class, nullable)) = self.types.element_ref_class(handle.id()) {
            let path = class
                .rust_path()
                .ok_or_else(|| unsupported(node, format!("no public Rust path is recorded for {}", class.full_name())))?;
            let element_ref = format!("::ferroui_base::ElementRef<{}>", absolute(path));
            return Ok(match nullable {
                true => format!("::ferroui_base::data::core::ValueType::of::<::core::option::Option<{element_ref}>>()"),
                false => format!("::ferroui_base::data::core::ValueType::of::<{element_ref}>()"),
            });
        }
        let markup = self.types.metadata_of(&**type_).ok_or_else(|| unsupported(node, format!("{} has no metadata", type_.full_name())))?;
        if markup.handles().first().copied() != Some(handle.id()) {
            return Err(unsupported(node, format!("the handle of {} is not the first handle of its metadata", type_.full_name())));
        }
        let path = markup
            .rust_path()
            .ok_or_else(|| unsupported(node, format!("no public Rust path is recorded for {}", type_.full_name())))?;
        let qualified = match markup.rust_path_is_trait() {
            true => format!("dyn {}", absolute(path)),
            false => absolute(path),
        };
        Ok(format!("rt::markup_handle(<{qualified} as ::ferroui_base::metadata::MarkupTyped>::MARKUP)"))
    }

    /// `dictionary.Add(key, value)` of a resource (`ResourceAdderSetter`):
    /// the dictionary (the getter called on the target, or the target
    /// itself), then the key and the value, then the call of the adder.
    fn resource_assignment(
        &mut self,
        node: &Rc<dyn IXamlAstNode>,
        assignment: &Rc<XamlPropertyAssignmentNode>,
        setter: &ResourceAdderSetter,
        target: &Typed<'a>,
    ) -> EmitResult<()> {
        let property_name = assignment.property.name();
        let adder = self.types.method(setter.adder.as_ref())
            .ok_or_else(|| unsupported(node, format!("{property_name}: the adder is not a method of the run-time type system")))?;
        let values = assignment.values.borrow().clone();
        let [key_node, value_node] = values.as_slice() else {
            return Err(unsupported(node, format!("{property_name}: a resource with {} values", values.len())));
        };
        self.marker(node, &format!("{property_name} (resource)"));
        let dictionary = match &setter.getter {
            Some(getter) => {
                let getter = self.types.method(getter.as_ref())
                    .ok_or_else(|| unsupported(node, format!("{property_name}: the getter is not a method of the run-time type system")))?;
                let (call, dictionary_type) = match getter.declared() {
                    Some(_) => (self.declared_call(node, &getter, std::slice::from_ref(target))?, self.declared_return(node, &getter)?),
                    None => self.registered_getter(node, assignment, &getter, target)?,
                };
                let local = self.local_named("dictionary");
                self.line(format!("let {local} = {call};"));
                Typed { expr: local, kind: self.kind_of(dictionary_type) }
            }
            None => Typed { expr: target.expr.clone(), kind: target.kind },
        };
        let key = self.value(&key_node.as_node())?;
        let value = self.value(&value_node.as_node())?;
        if !setter.emit_source_info {
            let local = value.expr.clone();
            let call = self.declared_call(node, &adder, &[dictionary, key, value])?;
            if let Some(fused) = self.lines.last().and_then(|last| fused_deferred_resource_add(self.types, last, &local, &call)) {
                self.lines.pop();
                self.record_deferred_row(&fused);
                self.line(fused);
                return Ok(());
            }
            self.record_value_row(&call);
            self.line(format!("{call};"));
            return Ok(());
        }
        // `XamlSourceInfo.SetXamlSourceInfo(dictionary, key, new XamlSourceInfo(..))` after the
        // add, with the same dictionary and key.
        let dictionary = self.bind(&dictionary, "dictionary");
        let key = self.bind(&key, "key");
        let call = self.declared_call(node, &adder, &[
            Typed { expr: dictionary.expr.clone(), kind: dictionary.kind },
            Typed { expr: key.expr.clone(), kind: key.kind },
            value,
        ])?;
        self.line(format!("{call};"));
        let info = self.source_info(node, setter.line, setter.position, setter.document.as_deref(), None)?;
        let dictionary_setter = self.types.method(setter.types.xaml_source_info_dictionary_setter.as_ref())
            .ok_or_else(|| unsupported(node, "SetXamlSourceInfo is not a method of the run-time type system"))?;
        let call = self.declared_call(node, &dictionary_setter, &[dictionary, key, info])?;
        self.line(format!("{call};"));
        Ok(())
    }

    /// Records the fused addition `statement` of a deferred resource as a row statement when
    /// its build function is in one of the shapes of the rows ([`theme_rows`]).
    fn record_deferred_row(&mut self, statement: &str) {
        let Some(addition) = theme_rows::deferred_addition(statement) else { return };
        let Some((slot, row)) = self.deferred_rows.get(addition.build) else { return };
        let entry = theme_rows::deferred_row_statement(&addition, row, *slot);
        self.row_statements.insert(statement.to_string(), entry);
    }

    /// Records `call`, the addition of a plain value to a dictionary, as a row statement when
    /// the value has a literal form of the rows and the dictionary is a local that holds a
    /// `ResourceDictionary` ([`theme_rows::value_row_statement`]).
    fn record_value_row(&mut self, call: &str) {
        let Some(paths) = &self.row_paths else { return };
        let previous = self.lines.last().map(String::as_str);
        let Some(entry) = theme_rows::value_row_statement(paths, call, previous) else { return };
        let Some(dictionary_type) = self.types.framework_path(FrameworkType::ResourceDictionary) else { return };
        if self.local_types.get(&entry.dictionary) != Some(&format!("::ferroui_base::Ref<{}>", absolute(&dictionary_type))) {
            return;
        }
        self.row_statements.insert(format!("{call};"), entry);
    }

    /// `lines`, a complete body, with the runs of row statements written as row tables
    /// ([`theme_rows::row_runs`]); the build functions of the deferred rows of those runs are
    /// no longer emitted.
    fn apply_row_runs(&mut self, lines: Vec<String>, mut record: impl FnMut(&str, theme_rows::RowKind)) -> Vec<String> {
        let prefix = self.function_name.to_uppercase();
        let mut next = self.row_tables.len();
        let (lines, runs) = theme_rows::row_runs_with_backend(lines, &self.row_statements, &self.document, || {
            let name = format!("{prefix}_ROWS_{next}");
            next += 1;
            name
        }, self.documents.backend.uses_theme_programs());
        let document_text = self.document_name.replace('`', "'").replace(['\r', '\n'], " ");
        for (name, run) in runs {
            record(&name, run.kind);
            for slot in &run.slots {
                self.deferred_functions[*slot].clear();
            }
            self.row_tables.push((name, document_text.clone(), run));
        }
        lines
    }

    /// Deferred content (`XamlDeferredContentNode`): the build function as a
    /// function of its own (`<function>_deferred_<n>`, written after the
    /// function of the document) that creates its own context (chained to
    /// the service provider it is called with, the root object of that
    /// provider as its root) and builds the value anew, given with the
    /// context of the declaration to the deferred content customisation of
    /// the language (`DeferredTransformationFactoryV3<T>`, `rt::defer`).
    fn deferred_content(&mut self, node: &Rc<dyn IXamlAstNode>, deferred: &Rc<XamlDeferredContentNode>) -> EmitResult<Typed<'a>> {
        let customization = deferred
            .deferred_content_customization()
            .ok_or_else(|| unsupported(node, "deferred content without the customisation of the language"))?;
        if customization.name() != "DeferredTransformationFactoryV3" {
            return Err(unsupported(node, format!("the deferred content customisation {}", customization.name())));
        }
        // The handle of the type argument; the "any value" type without one (or for `object`).
        let object = "::ferroui_base::data::core::ValueType::object()".to_string();
        let result_type = match deferred.deferred_content_customization_type_parameter() {
            Some(type_) => match self.types.handle_of(&**type_) {
                Some(handle) if handle.is_object() => object,
                Some(_) => self.handle_expr(node, type_)?,
                None => object,
            },
            None => object,
        };
        // The body: a function of its own (the interpreter evaluates it with a new evaluation).
        let slot = self.deferred_functions.len();
        let function = format!("{}_deferred_{slot}", self.function_name);
        self.deferred_functions.push(String::new());
        let outer_lines = std::mem::take(&mut self.lines);
        let outer_assignments = std::mem::take(&mut self.assignments);
        // The locals of the function are numbered from zero, independently of the function
        // around it.
        let outer_names = std::mem::take(&mut self.local_names);
        // The same local identifier can represent a different class or overload in a
        // nested factory. Keep the register and call metadata with its declaring body.
        let outer_metadata = self.documents.backend.uses_construction_programs().then(|| (
            std::mem::take(&mut self.local_types),
            std::mem::take(self.resolved_calls.get_mut()),
        ));
        let outer_uses = (std::mem::take(&mut self.uses_context), std::mem::take(&mut self.uses_name_scope));
        let declaration_aliases = node.namespace_scope().map(|scope| scope.aliases().clone())
            .unwrap_or_else(|| self.namespace_aliases.clone());
        let outer_aliases = std::mem::replace(&mut self.namespace_aliases, declaration_aliases.clone());
        self.deferred_depth += 1;
        let body = self.deferred_body(deferred);
        self.deferred_depth -= 1;
        self.namespace_aliases = outer_aliases;
        let body_lines = std::mem::replace(&mut self.lines, outer_lines);
        self.assignments = outer_assignments;
        self.local_names = outer_names;
        let factory_metadata = outer_metadata.map(|(types, calls)| (
            std::mem::replace(&mut self.local_types, types),
            std::mem::replace(self.resolved_calls.get_mut(), calls),
        ));
        let (uses_context, uses_name_scope) = (self.uses_context || self.uses_name_scope, self.uses_name_scope);
        (self.uses_context, self.uses_name_scope) = outer_uses;
        let returned = body?;
        let body_lines = self.apply_row_runs(body_lines, |_, _| {});
        // Runs of template bindings on one object, as tables (#568, step 5), after the template
        // bindings whose setter is chosen at run time are resolved (#854, off by default). The
        // typed backend encodes those choices itself, so the native forms are left to it.
        let body_lines = if self.documents.backend.uses_construction_programs() {
            body_lines
        } else {
            let template_binding = self.types.framework_path(FrameworkType::TemplateBinding).map(|path| absolute(&path));
            let body_lines = theme_styles::resolve_template_bindings(body_lines, template_binding.as_deref());
            let body_lines = theme_styles::template_binding_runs(&mut self.theme_styles, body_lines);
            // And runs of dynamic resources on one object (#568).
            theme_styles::dynamic_resource_runs(&mut self.theme_styles, body_lines)
        };

        let document = self.document_name.replace('`', "'").replace(['\r', '\n'], " ");
        let context_name = if uses_context { "context" } else { "_context" };
        let mut text = String::new();
        text.push_str(&format!(
            "/// Builds the deferred content at `{document}({},{})` (a template or a deferred resource).\n",
            node.line(),
            node.position()
        ));
        text.push_str("#[optimize(size)]\n");
        text.push_str(&format!("fn {function}(\n"));
        text.push_str("    service_provider: &::std::rc::Rc<dyn ::ferroui_base::metadata::IServiceProvider>,\n");
        text.push_str(
            ") -> ::core::result::Result<::ferroui_base::metadata::MarkupValue, ::ferroui_markup_xaml::XamlLoadError> {\n",
        );
        let (document_info, scoped_table) = self.deferred_document(&declaration_aliases);
        // Content in one of the shapes of the rows of theme resources: its addition to a
        // dictionary can be written as a row, and then this function is not emitted.
        if let Some(paths) = self.row_paths.as_ref().filter(|_| !uses_name_scope) {
            if let Some(row) = theme_rows::deferred_row(paths, &body_lines, &returned, scoped_table.as_deref()) {
                self.deferred_rows.insert(function.clone(), (slot, row));
            }
        }
        // The shared helper accepts the declaration's DocumentInfo as well as the root's.
        // Retain the fused resource fast path when a dictionary imports another lexical scope.
        let fused = fused_static_resource_content(self.types, &body_lines, &returned, &document_info);
        // A control theme whose members a table holds is built from its table (#568, step 5).
        let theme = match uses_name_scope {
            true => None,
            false => self.theme_styles.parse_resolved_theme(&body_lines, &returned),
        };
        match (fused, theme) {
            (Some(fused), _) if !uses_name_scope => {
                for line in fused {
                    text.push_str(&line);
                    text.push('\n');
                }
            }
            (_, Some(theme)) => {
                let call = if self.documents.backend.uses_theme_programs() {
                    theme_styles::control_theme_program(&mut self.theme_styles, &function, &theme, &self.documents.bytecode_image)
                } else {
                    theme_styles::control_theme_table(&mut self.theme_styles, &function, &theme)
                };
                text.push_str(&format!("    let context = rt::deferred_context(service_provider, &{document_info});\n"));
                if let Some(marker) = body_lines.first().filter(|line| line.trim_start().starts_with("//")) {
                    text.push_str(marker);
                    text.push('\n');
                }
                text.push_str(&format!("    {call}\n"));
            }
            _ => {
                text.push_str(&format!("    let {context_name} = rt::deferred_context(service_provider, &{document_info});\n"));
                if uses_name_scope {
                    text.push_str("    let name_scope = context.name_scope_field();\n");
                }
                let body_lines = match factory_metadata {
                    Some((types, calls)) => construction::lower(&body_lines, &types, &calls, &returned, &self.documents.bytecode_image),
                    None => template_values(described_bindings(shared_static_resource_values(self.types, body_lines))),
                };
                for line in body_lines {
                    text.push_str(&line);
                    text.push('\n');
                }
                text.push_str(&format!("    ::core::result::Result::Ok({returned})\n"));
            }
        }
        text.push_str("}\n");
        self.deferred_functions[slot] = text;

        // The context of the declaration is given to the customisation.
        self.uses_context = true;
        let local = self.local_named("deferred");
        self.line(format!(
            "let {local} = rt::defer({result_type}, &context, {function}, {}, {})?;",
            node.line(),
            node.position()
        ));
        Ok(Typed { expr: local, kind: Kind::Exact { id: self.types.known(Known::DeferredContent), nullable: None } })
    }

    /// The statements of the body of deferred content and the value it
    /// returns (the value as an object, as the interpreter evaluates it).
    fn deferred_body(&mut self, deferred: &XamlDeferredContentNode) -> EmitResult<String> {
        let value_node = deferred.value().as_node();
        let value = self.value(&value_node)?;
        Ok(match value.kind {
            Kind::Null => "::core::option::Option::None".to_string(),
            Kind::Class(_) => format!("rt::to_value({}.clone())", value.expr),
            Kind::Exact { .. } => format!("rt::to_value({})", value.expr),
            Kind::SystemType { .. } => {
                return Err(unsupported(&value_node, "deferred content that is a type"));
            }
        })
    }

    /// The value of the static field holding the definition of a registered
    /// property: the definition, as `&'static FerroProperty` (`rt::property`).
    fn property_field(&mut self, node: &Rc<dyn IXamlAstNode>, field: &Rc<dyn IXamlField>) -> EmitResult<Typed<'a>> {
        let definition = self.registered_definition(node, &field.name(), field)?;
        // `Option<&'static FerroProperty>` (`Setter.Property`) takes it as `Some(..)`, the
        // nullable wrapping the untyped value conversions perform.
        Ok(self.exact(Known::Property, format!("rt::property({definition})")))
    }

    /// `EnsureCapacityNode`: the resources (the getter called on the target,
    /// or the target), and if they are a resource dictionary, its capacity
    /// raised to its count plus the number of resources the document adds.
    fn ensure_capacity(&mut self, node: &Rc<dyn IXamlAstNode>, ensure: &EnsureCapacityNode, target: &Typed<'a>) -> EmitResult<()> {
        let types = self.configuration.try_get_ferro_types().map_err(|e| failed(node, e))?;
        let get_count = self.types.method(types.resource_dictionary_get_count.as_ref())
            .ok_or_else(|| unsupported(node, "ResourceDictionary.get_Count is not a method of the run-time type system"))?;
        let ensure_method = self.types.method(types.resource_dictionary_ensure_capacity.as_ref())
            .ok_or_else(|| unsupported(node, "ResourceDictionary.EnsureCapacity is not a method of the run-time type system"))?;
        let getter = ensure.resources_getter.as_ref().map(|getter| {
            let method = self.types.method(getter.as_ref())
                .ok_or_else(|| unsupported(node, "the getter of the resources is not a method of the run-time type system"))?;
            if method.declared().is_none() {
                return Err(unsupported(node, "the getter of the resources is not a declared member"));
            }
            Ok(method)
        }).transpose()?;
        let resource_value = |receiver: &Typed<'a>| -> EmitResult<String> {
            let value = match &getter {
                Some(method) => Typed {
                    expr: self.declared_call(node, method, std::slice::from_ref(receiver))?,
                    kind: self.kind_of(self.declared_return(node, method)?),
                },
                None => Typed { expr: receiver.expr.clone(), kind: receiver.kind },
            };
            match value.kind {
                Kind::Class(_) => Ok(format!("rt::to_value({}.clone())", value.expr)),
                Kind::Exact { .. } => Ok(format!("rt::to_value({})", value.expr)),
                _ => Err(unsupported(node, "resources that are not an object")),
            }
        };
        let untyped = resource_value(target)?;
        // The register reader loans exact values. Keep ownership-taking non-object receivers
        // on their original path; the normal class receiver always carries an identity handle.
        let import = if self.documents.backend.uses_construction_programs() && is_identifier(&target.expr) {
            match self.construction_type(target.kind) {
                Some((ty, true)) => Some((ty, resource_value(&Typed { expr: "receiver".to_owned(), kind: target.kind })?)),
                _ => None,
            }
        } else {
            None
        };
        let dictionary_type = &types.resource_dictionary;
        let handle = self.handle_expr(node, dictionary_type)?;
        let this = get_count
            .declaring_type
            .as_ref()
            .and_then(|declaring| self.types.metadata_of(&**declaring))
            .and_then(|markup| markup.this())
            .ok_or_else(|| unsupported(node, "the instance type of ResourceDictionary is not known"))?;
        let local = self.local_named("resources");
        let count_local = self.local_named("count");
        let literal = format!("{}_i32", ensure.capacity);
        let (resources, count_name, additional) = if import.is_some() {
            ("resources", "count", "additional")
        } else {
            (local.as_str(), count_local.as_str(), literal.as_str())
        };
        // The dictionary as the instance of each call, with the loader's error naming the method.
        let instance = |member: String| Typed {
            expr: format!("rt::exact({resources}.clone(), {}, 0, {}, {})?", rust_string_literal(&member), node.line(), node.position()),
            kind: Kind::Exact { id: this, nullable: None },
        };
        let count = self.declared_call(node, &get_count, &[instance(self.member_name(&get_count))])?;
        let capacity = Typed {
            expr: format!("{count_name}.wrapping_add({additional})"),
            kind: Kind::Exact { id: self.types.known(Known::I32), nullable: None },
        };
        let ensure_call = self.declared_call(node, &ensure_method, &[instance(self.member_name(&ensure_method)), capacity])?;
        if let Some((ty, import_value)) = import {
            // Both the inline fallback and the typed import retain the original MarkupValue
            // until the surrounding scope exits, including a non-dictionary getter result.
            let markup = "::ferroui_base::metadata::MarkupValue";
            let body = |value: &str| format!(
                "{{ let resources: {markup} = {value}; if rt::is_instance(&resources, {handle}) {{ let count: i32 = {count}; {ensure_call}; }} resources }}"
            );
            let expression = format!("{{ let additional = {literal}; {} }}", body(&untyped));
            let import = format!("let receiver = args.object_ref::<{ty}>()?; let additional = args.int()?; let value = {import_value}; let resources = {};", body("value"));
            // Keep member/coercion positions and their original evaluation order. The adapter
            // takes the source position and signed count from the instruction at each use.
            let position = format!(", {}, {})?", node.line(), node.position());
            let import = import.replace(&position, ", args.line, args.column)?");
            self.record_resolved_call(&expression, construction::ResolvedCall {
                kind: construction::CallKind::Member,
                inputs: vec![construction::CallInput::Register(target.expr.clone(), true), construction::CallInput::Int(ensure.capacity)],
                import: format!("Call(|args| {{ {import} Ok(Some(rt::ConstructionRegister::Value(Box::new(resources)))) }})"),
                result: Some((markup.to_owned(), false)),
                line: node.line(), column: node.position(),
            });
            self.line(format!("let {local} = {expression};"));
            return Ok(());
        }
        self.line(format!("let {local}: ::ferroui_base::metadata::MarkupValue = {untyped};"));
        self.line(format!("if rt::is_instance(&{local}, {handle}) {{"));
        self.line(format!("    let {count_local}: i32 = {count};"));
        self.line(format!("    {ensure_call};"));
        self.line("}".to_string());
        Ok(())
    }

    /// The description of a plain property (`XamlIlClrPropertyInfoEmitter`)
    /// as a value: `rt::clr_property_info` over the declaration of its
    /// accessors.
    fn clr_property_info(&self, node: &Rc<dyn IXamlAstNode>, property: &Rc<dyn IXamlProperty>) -> EmitResult<String> {
        let (markup, rest, index) = self.property_info_parts(node, property)?;
        let arguments = format!("{markup}, {rest}");
        // `Setter.Value`, the target property of every markup extension that gives a setter its
        // value: the same description, without its arguments at every use.
        if arguments == SETTER_VALUE_PROPERTY_INFO_ARGUMENTS {
            return Ok("rt::setter_value_property()".to_string());
        }
        // A member of a binding as the target of a nested markup extension (#603).
        if let Some(helper) = binding_target_property(&arguments) {
            return Ok(helper.to_string());
        }
        // The declared property resolved at compile time (#603), with the option on.
        if let Some(index) = index {
            return Ok(format!("rt::boxed(rt::declared_clr_property_info({markup}, {index}, {rest}))"));
        }
        Ok(format!("rt::boxed(rt::clr_property_info({arguments}))"))
    }

    /// The arguments that describe a plain property to the run-time helpers, in parts: the
    /// metadata that declares its accessors; its name, whether it is static, the handle of its
    /// type, and whether its getter returns the shared boolean boxes; and, with the option of
    /// compile-time declared properties on (#603, [`set_compile_time_declared_properties`]), the
    /// position of the property in its declaration when the type system knows it.
    fn property_info_parts(
        &self,
        node: &Rc<dyn IXamlAstNode>,
        property: &Rc<dyn IXamlProperty>,
    ) -> EmitResult<(String, String, Option<usize>)> {
        let name = property.name();
        let accessor = property
            .getter()
            .or_else(|| property.setter())
            .ok_or_else(|| unsupported(node, format!("{name}: a property without accessors")))?;
        let runtime = self.types.method(accessor.as_ref())
            .ok_or_else(|| unsupported(node, format!("{name}: an accessor that is not a method of the run-time type system")))?;
        let is_declared = runtime.declared().is_some_and(|declared| declared.kind.is_accessor());
        if !is_declared {
            return Err(unsupported(node, format!("{name}: the accessors of the property are not declared")));
        }
        let declaring = runtime
            .declaring_type
            .clone()
            .ok_or_else(|| unsupported(node, format!("{name}: the declaring type is gone")))?;
        let markup = self.markup_expr(node, &declaring)?;
        let property_type = property.property_type();
        let handle = match self.types.handle_of(&*property_type) {
            Some(handle) if !handle.is_object() => match self.handle_expr(node, &property_type) {
                Ok(expr) => expr,
                // A type generated code cannot name (a Rust type no metadata declares, a
                // nullable form or a stream of the runtime library, a type without a
                // public path). Its handle is the Rust type the declaration of the
                // property states for the getter, when the two are the same type: the
                // run-time library reads it from the declaration.
                Err(error) => {
                    let declared = runtime.declared().filter(|_| property.getter().is_some()).and_then(|declared| declared.returns);
                    if declared != Some(handle.id()) {
                        return Err(error);
                    }
                    format!("rt::declared_property_type({markup}, {}, {})", rust_string_literal(&name), runtime.is_static)
                }
            },
            _ => "::ferroui_base::data::core::ValueType::object()".to_string(),
        };
        let cached_boxed_boolean = property.getter().is_some_and(|getter| getter.return_type().is("System", "Boolean"));
        let index = match compile_time_declared_properties() {
            true => {
                let metadata = self.types.metadata_of(&*declaring);
                metadata.and_then(|metadata| metadata.property_index(&name, runtime.is_static))
            }
            false => None,
        };
        let rest = format!("{}, {}, {handle}, {cached_boxed_boolean}", rust_string_literal(&name), runtime.is_static);
        Ok((markup, rest, index))
    }

    /// The builder call of an indexer of a binding path (`XamlIlClrIndexerPathElementNode`):
    /// `builder.Property(indexer info, accessor factory)`, for an indexer with one 32-bit
    /// integer argument that markup metadata declares. The run-time library builds the
    /// description of the indexer from the declaration and takes the accessor factory the
    /// node chooses (`rt::path_indexer`). An indexer with other arguments is refused.
    fn path_indexer(&mut self, node: &Rc<dyn IXamlAstNode>, element: &XamlIlClrIndexerPathElementNode) -> EmitResult<String> {
        let [value] = element.values.as_slice() else {
            return Err(unsupported(node, "a binding path with an indexer that does not take one argument"));
        };
        let value_node = value.clone().as_node();
        // A text key (`Map['key']` of `{x:Bind}`): the indexer with one text argument.
        let key = match (value_node.cast::<XamlAstTextNode>(), value_node.cast::<XamlConstantNode>()) {
            (Some(text), _) => Some(text.text()),
            (None, Some(constant)) => match &constant.constant {
                XamlValue::String(text) => Some(text.clone()),
                _ => None,
            },
            (None, None) => None,
        };
        if let Some(key) = key {
            let declaring = self.indexer_declaring_type(node, element)?;
            let markup = self.markup_expr(node, &declaring)?;
            return Ok(format!("rt::path_key_indexer(&builder, {markup}, {})", rust_string_literal(&key)));
        }
        let constant = value_node
            .cast::<XamlConstantNode>()
            .ok_or_else(|| unsupported(node, "a binding path with an indexer whose argument is not a constant"))?;
        let argument_type = IXamlAstValueNode::type_(&*constant).get_clr_type().map_err(|e| failed(node, e))?;
        if !argument_type.is("System", "Int32") {
            return Err(unsupported(node, "a binding path with an indexer whose argument is not a 32-bit integer"));
        }
        let (integer, _) = numeric_constant(&constant.constant)
            .ok_or_else(|| unsupported(node, format!("the constant {:?}", constant.constant)))?;
        let index = i32::try_from(integer).map_err(|_| unsupported(node, format!("{integer} is out of the range of a 32-bit integer")))?;
        let declaring = self.indexer_declaring_type(node, element)?;
        let markup = self.markup_expr(node, &declaring)?;
        Ok(format!("rt::path_indexer(&builder, {markup}, {index}_i32, {})", element.is_notifying_collection))
    }

    /// The type that declares the accessors of an indexer.
    fn indexer_declaring_type(&self, node: &Rc<dyn IXamlAstNode>, element: &XamlIlClrIndexerPathElementNode) -> EmitResult<Rc<dyn IXamlType>> {
        let accessor = element
            .property
            .getter()
            .or_else(|| element.property.setter())
            .ok_or_else(|| unsupported(node, "an indexer without accessors"))?;
        let runtime = self
            .types
            .method(accessor.as_ref())
            .ok_or_else(|| unsupported(node, "an indexer whose accessor is not a method of the run-time type system"))?;
        runtime.declaring_type.clone().ok_or_else(|| unsupported(node, "an indexer whose declaring type is gone"))
    }

    /// A compiled binding path (`XamlIlBindingPathNode`): a builder, the
    /// builder call of each transform element and then of each element, as
    /// the interpreter's `binding_path::evaluate` makes them, then `build()`.
    fn binding_path(&mut self, node: &Rc<dyn IXamlAstNode>, path: &Rc<XamlIlBindingPathNode>) -> EmitResult<Typed<'a>> {
        path.try_enable_typed_emission();
        let transform_elements = path.transform_elements.borrow().clone();
        let elements = path.elements.borrow().clone();
        let mut calls = Vec::with_capacity(transform_elements.len() + elements.len());
        for element in transform_elements.iter().chain(elements.iter()) {
            calls.push(self.path_element(node, element)?);
        }
        let local = self.local_named("path");
        if self.documents.backend.uses_construction_programs() {
            let mut program = binding_program::Program::default();
            for (element, call) in transform_elements.iter().chain(elements.iter()).zip(&calls) {
                program.step(element, call);
            }
            let (expression, operation) = program.build(&program.program(&self.documents.bytecode_image), node.line(), node.position());
            self.resolved_calls.borrow_mut().insert(expression.clone(), Some(operation));
            self.line(format!("let {local} = {expression};"));
            return Ok(Typed { expr: format!("{local}.clone()"), kind: self.kind_of(self.types.known(Known::CompiledBindingPath)) });
        }
        self.line(format!("let {local} = {{"));
        self.line("    let builder = ::ferroui_base::data::CompiledBindingPathBuilder::new();".to_string());
        for call in calls {
            self.line(format!("    let builder = {call};"));
        }
        self.line("    builder.build()".to_string());
        self.line("};".to_string());
        Ok(self.exact(Known::CompiledBindingPath, format!("{local}.clone()")))
    }

    /// A container query (`XamlIlQueryNode`): the query before it, then the builder of the
    /// styling system the node calls (`StyleQueries::*`), as the interpreter's `query`
    /// builds it. Returns the local holding the query, `None` for the start of a chain.
    fn query(&mut self, node: &Rc<dyn IXamlAstNode>) -> EmitResult<Option<String>> {
        const QUERIES: &str = "::ferroui_base::styling::StyleQueries";
        const OPERATOR: &str = "::ferroui_base::styling::StyleQueryComparisonOperator";
        if node.is::<XamlIlQueryInitialNode>() {
            return Ok(None);
        }
        let previous = |emitter: &mut Self, previous: &Option<Rc<dyn XamlIlQueryNode>>| -> EmitResult<String> {
            Ok(match previous {
                Some(previous) => match emitter.query(&previous.clone().as_node())? {
                    Some(local) => format!("::core::option::Option::Some({local})"),
                    None => "::core::option::Option::None".to_string(),
                },
                None => "::core::option::Option::None".to_string(),
            })
        };
        let members = match (node.cast::<XamlIlOrQueryNode>(), node.cast::<XamlIlAndQueryNode>()) {
            (Some(or), _) => Some((or.queries(), "or")),
            (None, Some(and)) => Some((and.queries(), "and")),
            (None, None) => None,
        };
        let call = if let Some(n) = node.cast::<XamlIlWidthQuery>() {
            let previous = previous(self, &n.base.previous)?;
            format!("{QUERIES}::width({previous}, {OPERATOR}::{:?}, {})", n.operator, f64_literal(n.value))
        } else if let Some(n) = node.cast::<XamlIlHeightQuery>() {
            let previous = previous(self, &n.base.previous)?;
            format!("{QUERIES}::height({previous}, {OPERATOR}::{:?}, {})", n.operator, f64_literal(n.value))
        } else if let Some((members, builder)) = members {
            match members.as_slice() {
                [] => return Err(unsupported(node, "a query list without members")),
                [only] => return self.query(&only.clone().as_node()),
                _ => {
                    let mut list = Vec::with_capacity(members.len());
                    for member in &members {
                        list.push(
                            self.query(&member.clone().as_node())?
                                .ok_or_else(|| unsupported(node, "a member of a query list that is empty"))?,
                        );
                    }
                    format!("{QUERIES}::{builder}([{}])", list.join(", "))
                }
            }
        } else {
            // The query nodes the transformer declares and never creates (a type, a name,
            // a combinator): the interpreter calls their builders through the type system.
            return Err(unsupported(node, "no emitter for this query node"));
        };
        let local = self.local_named("query");
        self.line(format!("let {local} = {call};"));
        Ok(Some(local))
    }




    /// The element of a binding path for a plain instance property through the typed functions
    /// its declaration generated (#1492): `rt::typed_path_property` over `__markup_get_<Name>`
    /// (and `__markup_set_<Name>`), which names neither the metadata of the declaring type nor
    /// the property for a search at run time. A path that is this single property (`typed`)
    /// takes the typed element first, as `rt::path_property` does: the generated code selects it
    /// with the probe of the declaration's own hook (`metadata::typed_path`). `None` (the
    /// element by name) for a static property and a getter or setter without a typed function or
    /// with one that can fail.
    fn typed_path_property(
        &self,
        node: &Rc<dyn IXamlAstNode>,
        element: &XamlIlClrPropertyPathElementNode,
    ) -> EmitResult<Option<String>> {
        if !typed_path_properties() {
            return Ok(None);
        }
        let property = &element.property;
        let name = property.name();
        let Some(getter) = property.getter() else { return Ok(None) };
        let Some(runtime) = self.types.method(getter.as_ref()) else { return Ok(None) };
        if runtime.is_static {
            return Ok(None);
        }
        let typed_function = |method: &MethodInfo<'_>, kind: DeclaredKind| {
            method
                .declared()
                .filter(|declared| declared.kind == kind)
                .and_then(|declared| declared.emit())
                .filter(|emit| !emit.fallible)
                .map(|emit| emit.function.clone())
        };
        let Some(get) = typed_function(&runtime, DeclaredKind::Getter) else { return Ok(None) };
        let set = match property.setter() {
            None => None,
            Some(setter) => {
                let setter = self.types.method(setter.as_ref());
                match setter.as_ref().and_then(|setter| typed_function(setter, DeclaredKind::Setter)) {
                    Some(set) => Some(set),
                    None => return Ok(None),
                }
            }
        };
        // A path that is this single property selects its typed element with the probe of
        // `metadata::typed_path`, as the hook the declaration macro generates does: the probe
        // makes the same choice from the instance and property types (a typed element for a
        // shared `Rc<S>` instance, none for a value type, a contract or a class of the object
        // model), and a setter that can fail, which has no hook, is not written here.
        let typed = element.emit_typed.get();
        let Ok(owner) = self.owner_path(node, &runtime) else { return Ok(None) };
        // The type `rt::path_property` is given; `None` where it is the Rust type the
        // declaration states for the getter, which the run-time library takes from the function.
        let property_type = property.property_type();
        let property_type = match self.types.handle_of(&*property_type) {
            Some(handle) if !handle.is_object() => match self.handle_expr(node, &property_type) {
                Ok(expr) => format!("::core::option::Option::Some({expr})"),
                Err(error) => {
                    let declared = runtime.declared().and_then(|declared| declared.returns);
                    if declared != Some(handle.id()) {
                        return Err(error);
                    }
                    "::core::option::Option::None".to_string()
                }
            },
            _ => "::core::option::Option::Some(::ferroui_base::data::core::ValueType::object())".to_string(),
        };
        let cached_boxed_boolean = getter.return_type().is("System", "Boolean");
        let get = format!("{owner}::{get}");
        let set = match set {
            Some(set) => format!("::core::option::Option::Some({owner}::{set})"),
            None => "::core::option::Option::None".to_string(),
        };
        let name = rust_string_literal(&name);
        let accepts_null = element.accepts_null;
        let untyped =
            format!("rt::typed_path_property(&builder, {name}, {property_type}, {cached_boxed_boolean}, {accepts_null}, {get}, {set})");
        if !typed {
            return Ok(Some(untyped));
        }
        // The probe is called through `&&` on purpose (autoref specialization picks the typed
        // trait the getter's type implements). It is bound first: written inline, `(&&probe)`
        // reads to clippy as a needless borrow in the crates that compile the generated code.
        Ok(Some(format!(
            "{{ #[allow(unused_imports)] use ::ferroui_base::metadata::typed_path::{{TypedPathFallback as _, TypedPathNotifying as _, TypedPathShared as _}}; \
             let (probe, get, set) = rt::typed_path_parts({get}, {set}); \
             let probe = &&probe; \
             match probe.typed_path_element(&builder, {accepts_null}, {name}, get, set) {{ \
             ::core::option::Option::Some(builder) => builder, ::core::option::Option::None => {untyped} }} }}"
        )))
    }

    /// The builder call of one element of a binding path (`builder` is the
    /// builder so far).
    fn path_element(&mut self, node: &Rc<dyn IXamlAstNode>, element: &XamlIlBindingPathElementNode) -> EmitResult<String> {
        let types = self.types;
        let class_of = |type_: &Rc<dyn IXamlType>| -> EmitResult<String> {
            let class = types
                .class_of(&**type_)
                .ok_or_else(|| unsupported(node, format!("{} is not a class of the object model: it cannot be an ancestor type", type_.get_full_name())))?;
            let path = class
                .rust_path()
                .ok_or_else(|| unsupported(node, format!("no public Rust path is recorded for {}", class.full_name())))?;
            Ok(format!("<{} as ::ferroui_base::StaticType>::TYPE", absolute(path)))
        };
        let level_of = |level: i32| -> EmitResult<usize> {
            usize::try_from(level).map_err(|_| unsupported(node, "a negative ancestor level"))
        };
        Ok(match element {
            XamlIlBindingPathElementNode::Not(_) => "builder.not()".to_string(),
            XamlIlBindingPathElementNode::StreamObservable(_) => "builder.stream_observable()".to_string(),
            XamlIlBindingPathElementNode::StreamTask(_) => "builder.stream_task()".to_string(),
            XamlIlBindingPathElementNode::SelfElement(_) => "builder.self_()".to_string(),
            XamlIlBindingPathElementNode::FindAncestor(e) => {
                format!("builder.ancestor(::core::option::Option::Some({}), {})", class_of(&e.type_)?, level_of(e.level)?)
            }
            XamlIlBindingPathElementNode::FindVisualAncestor(e) => {
                format!("builder.visual_ancestor(::core::option::Option::Some({}), {})", class_of(&e.type_)?, level_of(e.level)?)
            }
            XamlIlBindingPathElementNode::ElementName(e) => {
                self.uses_name_scope = true;
                format!(
                    "builder.element_name(rt::path_name_scope(name_scope.as_ref(), {}, {})?, {})",
                    node.line(),
                    node.position(),
                    rust_string_literal(&e.name)
                )
            }
            XamlIlBindingPathElementNode::TemplatedParent(_) => "builder.templated_parent()".to_string(),
            XamlIlBindingPathElementNode::FerroProperty(e) => {
                let definition = self.registered_definition(node, &e.field.name(), &e.field)?;
                match e.accepts_null {
                    true => format!("builder.ferro_property_with(rt::property({definition}), true)"),
                    false => format!("builder.ferro_property(rt::property({definition}))"),
                }
            }
            XamlIlBindingPathElementNode::ClrProperty(e) => match self.typed_path_property(node, e)? {
                Some(typed) => typed,
                None => match self.property_info_parts(node, &e.property)? {
                    // The declared property resolved at compile time (#603), with the option on.
                    (markup, rest, Some(index)) => format!(
                        "rt::declared_path_property(&builder, {markup}, {index}, {rest}, {}, {})",
                        e.accepts_null,
                        e.emit_typed.get()
                    ),
                    (markup, rest, None) => {
                        format!("rt::path_property(&builder, {markup}, {rest}, {}, {})", e.accepts_null, e.emit_typed.get())
                    }
                },
            },
            XamlIlBindingPathElementNode::ArrayIndexer(e) => {
                let indices: Vec<String> = e.values.iter().map(|value| format!("{value}_i32")).collect();
                format!("builder.array_element(&[{}])", indices.join(", "))
            }
            XamlIlBindingPathElementNode::TypeCast(e) => {
                if !self.types.is_own(&*e.type_) {
                    return Err(unsupported(node, format!("{} is not a type of the run-time type system", e.type_.get_full_name())));
                }
                match self.types.class_of(&*e.type_) {
                    Some(_) => format!(
                        "builder.type_cast_value(::ferroui_base::data::core::expression_nodes::CastTarget::Class({}))",
                        class_of(&e.type_)?
                    ),
                    None => format!(
                        "builder.type_cast_value(::ferroui_base::data::core::expression_nodes::CastTarget::Value({}))",
                        self.handle_expr(node, &e.type_)?
                    ),
                }
            }
            XamlIlBindingPathElementNode::ClrIndexer(e) => self.path_indexer(node, e)?,
            XamlIlBindingPathElementNode::ClrMethod(e) => {
                if e.method.is_generic_method() { return Err(unsupported(node, "a generic method binding")); }
                let declaring = e.method.declaring_type();
                let name = e.method.name();
                let ordinal = declaring.methods().into_iter().filter(|m| m.name() == name)
                    .position(|m| m.equals(&*e.method)).ok_or_else(|| unsupported(node, "the method binding's declared overload is absent"))?;
                let markup = self.markup_expr(node, &declaring)?;
                format!("rt::path_method(&builder, {markup}, {}, {ordinal}, {}, ({}, {}))?", rust_string_literal(&name), e.accepts_null, node.line(), node.position())
            },
            XamlIlBindingPathElementNode::ClrMethodAsCommand(e) => self.path_command(node, e)?,
            XamlIlBindingPathElementNode::XBindFunction(e) => self.path_function(node, e)?,
            XamlIlBindingPathElementNode::XBindEventHandler(e) => self.path_event_handler(node, e)?,
        })
    }

    /// The closure over the typed function of a declared method that the helpers of a
    /// function of `{x:Bind}` take (`|this, arguments| ...`, `|arguments| ...` for a static
    /// method): the instance, then the arguments read from the ones the path passes, in the
    /// types the method declares, and what the method returns (`yields`), or nothing (a
    /// `BindBack`). Returns the closure and the method.
    fn function_method(&self, node: &Rc<dyn IXamlAstNode>, method: &Rc<dyn IXamlMethod>, yields: bool) -> EmitResult<(String, MethodInfo<'a>)> {
        let name = method.name();
        let runtime = self
            .types
            .method(method.as_ref())
            .ok_or_else(|| unsupported(node, format!("{name}: the function is not a method of the type system of the host")))?;
        let declared = runtime
            .declared()
            .filter(|declared| declared.kind == DeclaredKind::Method)
            .ok_or_else(|| unsupported(node, format!("{name}: the function is not a method markup metadata declares")))?;
        let emit = declared.emit().ok_or_else(|| unsupported(node, format!("{name}: the declaration has no typed function")))?;
        let owner = self.owner_path(node, &runtime)?;
        let count = runtime.parameters.len();
        let mut arguments: Vec<&str> = Vec::with_capacity(count + 1);
        if !runtime.is_static {
            arguments.push("this");
        }
        arguments.extend(std::iter::repeat_n("arguments.next()?", count));
        let call = format!("{owner}::{}({})", emit.function, arguments.join(", "));
        let call = if emit.fallible { format!("{call}?") } else { call };
        let body = match (yields, declared.returns) {
            (true, Some(_)) => format!("::core::result::Result::Ok(rt::delegate_result({call}))"),
            (true, None) => return Err(unsupported(node, format!("{name}: a function that returns nothing"))),
            (false, Some(_)) => format!("{{ let _ = {call}; ::core::result::Result::Ok(::core::option::Option::None) }}"),
            (false, None) => format!("{{ {call}; ::core::result::Result::Ok(::core::option::Option::None) }}"),
        };
        let parameter = if count == 0 { "_arguments" } else { "arguments" };
        let closure = match runtime.is_static {
            true => format!("|{parameter}| {body}"),
            false => format!("|this, {parameter}| {body}"),
        };
        Ok((closure, runtime))
    }

    /// The value of a literal argument of a function of `{x:Bind}`, boxed as the type of its
    /// parameter, as the interpreter boxes it.
    fn function_literal(literal: &XBindLiteral) -> String {
        match literal {
            XBindLiteral::Null => "::core::option::Option::None".to_string(),
            XBindLiteral::Boolean(value) => format!("rt::boxed({value})"),
            XBindLiteral::Int32(value) => format!("rt::boxed({value}_i32)"),
            XBindLiteral::Int64(value) => format!("rt::boxed({value}_i64)"),
            XBindLiteral::Single(value) => format!("rt::boxed({})", f32_literal(*value)),
            XBindLiteral::Double(value) => format!("rt::boxed({})", f64_literal(*value)),
            XBindLiteral::String(value) => {
                format!("rt::boxed(::std::string::String::from({}))", rust_string_literal(value))
            }
        }
    }

    /// A function of `{x:Bind}` (`XBindFunctionPathElementNode`), the element the interpreter
    /// builds (`builder.function(...)`): `rt::path_function` (`rt::path_static_function`) over
    /// the typed function of the declared method, with the metadata of its declaring type; each
    /// argument a path written before the path of the binding, or a literal. A `TwoWay`
    /// binding through it adds its `BindBack` (`rt::path_bind_back`,
    /// `rt::path_static_bind_back`).
    fn path_function(&mut self, node: &Rc<dyn IXamlAstNode>, function: &XBindFunctionPathElementNode) -> EmitResult<String> {
        let name = function.method.name();
        let (closure, method) = self.function_method(node, &function.method, true)?;
        let declaring = method
            .declaring_type
            .clone()
            .ok_or_else(|| unsupported(node, format!("{name}: the declaring type is gone")))?;
        let markup = self.markup_expr(node, &declaring)?;
        let mut arguments = Vec::with_capacity(function.arguments.len());
        for argument in &function.arguments {
            arguments.push(match argument {
                XBindFunctionArgument::Path(path) => {
                    let path = self.binding_path(node, path)?;
                    format!("::ferroui_base::data::PathFunctionArgument::Path({})", path.expr)
                }
                XBindFunctionArgument::Literal(literal) => {
                    format!("::ferroui_base::data::PathFunctionArgument::Value({})", Self::function_literal(literal))
                }
            });
        }
        let arguments = format!("::std::vec![{}]", arguments.join(", "));
        let helper = if method.is_static { "rt::path_static_function" } else { "rt::path_function" };
        let call = format!("{helper}(&builder, {markup}, {}, {arguments}, {closure})", rust_string_literal(&name));
        let Some(bind_back) = function.bind_back.borrow().clone() else {
            return Ok(call);
        };
        let bind_back_name = bind_back.method.name();
        let (closure, method) = self.function_method(node, &bind_back.method, false)?;
        let declaring = method
            .declaring_type
            .clone()
            .ok_or_else(|| unsupported(node, format!("{bind_back_name}: the declaring type is gone")))?;
        let markup = self.markup_expr(node, &declaring)?;
        let value_type = self.handle_expr(node, &bind_back.value_type)?;
        let name = rust_string_literal(&bind_back_name);
        let bind_back_call = match method.is_static {
            true => format!("rt::path_static_bind_back(&builder, {markup}, {name}, {value_type}, {closure})"),
            false => {
                let owner = match &bind_back.owner {
                    Some(path) => format!("::core::option::Option::Some({})", self.binding_path(node, path)?.expr),
                    None => "::core::option::Option::None".to_string(),
                };
                format!("rt::path_bind_back(&builder, {markup}, {name}, {owner}, {value_type}, {closure})")
            }
        };
        Ok(format!("{{ let builder = {call}; {bind_back_call} }}"))
    }

    /// The method an event binding of `{x:Bind}` calls (`XBindEventHandlerPathElementNode`), the
    /// element the interpreter builds (`builder.event_handler(...)`): `rt::path_event_handler`
    /// (`rt::path_static_event_handler`) over the typed function of the declared method, which
    /// reads the arguments of the event it declares (none for a method without parameters).
    fn path_event_handler(&mut self, node: &Rc<dyn IXamlAstNode>, handler: &XBindEventHandlerPathElementNode) -> EmitResult<String> {
        let name = handler.method.name();
        let (closure, method) = self.function_method(node, &handler.method, false)?;
        let declaring = method
            .declaring_type
            .clone()
            .ok_or_else(|| unsupported(node, format!("{name}: the declaring type is gone")))?;
        let markup = self.markup_expr(node, &declaring)?;
        let helper = if method.is_static { "rt::path_static_event_handler" } else { "rt::path_event_handler" };
        Ok(format!("{helper}(&builder, {markup}, {}, {closure})", rust_string_literal(&name)))
    }

    /// The call of the typed function of a method of the owner of a command, as the body
    /// of the closure `rt::path_command` takes: the owner, then the arguments read from the
    /// ones the command passes, in the types the method declares. Returns the closure and
    /// the method.
    fn command_method(&self, node: &Rc<dyn IXamlAstNode>, method: &Rc<dyn IXamlMethod>, yields: bool) -> EmitResult<(String, MethodInfo<'a>)> {
        let name = method.name();
        let runtime = self
            .types
            .method(method.as_ref())
            .ok_or_else(|| unsupported(node, format!("{name}: the method of a command is not a method of the type system of the host")))?;
        if runtime.is_static {
            return Err(unsupported(node, format!("{name}: a static method as a command")));
        }
        let declared = runtime
            .declared()
            .filter(|declared| declared.kind == DeclaredKind::Method)
            .ok_or_else(|| unsupported(node, format!("{name}: the method of a command is not a method markup metadata declares")))?;
        let emit = declared.emit().ok_or_else(|| unsupported(node, format!("{name}: the declaration has no typed function")))?;
        let owner = self.owner_path(node, &runtime)?;
        let count = runtime.parameters.len();
        let mut arguments: Vec<&str> = Vec::with_capacity(count + 1);
        arguments.push("this");
        arguments.extend(std::iter::repeat_n("arguments.next()?", count));
        let call = format!("{owner}::{}({})", emit.function, arguments.join(", "));
        let call = if emit.fallible { format!("{call}?") } else { call };
        let body = match (yields, declared.returns) {
            (true, Some(_)) => format!("::core::result::Result::Ok(rt::delegate_result({call}))"),
            (true, None) => return Err(unsupported(node, format!("{name}: a can-execute method that returns nothing"))),
            // What the method of a command returns is dropped.
            (false, Some(_)) => format!("{{ let _ = {call}; ::core::result::Result::Ok(::core::option::Option::None) }}"),
            (false, None) => format!("{{ {call}; ::core::result::Result::Ok(::core::option::Option::None) }}"),
        };
        let parameter = if count == 0 { "_arguments" } else { "arguments" };
        Ok((format!("|this, {parameter}| {body}"), runtime))
    }

    /// A method used as a command, the last element of a path bound to a command property
    /// (`XamlIlClrMethodAsCommandPathElementNode`:
    /// `builder.Command(name, execute, canExecute, dependsOnProperties)`): the element the
    /// interpreter builds (`rt::path_command`), over the typed functions of the execute
    /// method and of the can-execute method, with the metadata of the declaring type of
    /// the execute method, which states how the owner notifies of changes.
    fn path_command(&mut self, node: &Rc<dyn IXamlAstNode>, command: &XamlIlClrMethodAsCommandPathElementNode) -> EmitResult<String> {
        let name = command.execute_method.name();
        let (execute, method) = self.command_method(node, &command.execute_method, false)?;
        let parameter_is_value_type = match method.parameters.as_slice() {
            [] => false,
            [parameter] => parameter.is_value_type(),
            _ => return Err(unsupported(node, format!("{name}: a method with more than one parameter as a command"))),
        };
        let declaring = method
            .declaring_type
            .clone()
            .ok_or_else(|| unsupported(node, format!("{name}: the declaring type is gone")))?;
        let markup = self.markup_expr(node, &declaring)?;
        let head = format!(
            "&builder, {markup}, {}, {}, {parameter_is_value_type}, {execute}",
            rust_string_literal(&name),
            !method.parameters.is_empty()
        );
        let Some(can_execute) = &command.can_execute_method else {
            return Ok(format!("rt::path_command({head})"));
        };
        let (can_execute, can_execute_method) = self.command_method(node, can_execute, true)?;
        if can_execute_method.parameters.len() != 1 {
            return Err(unsupported(node, format!("{name}: a can-execute method that does not take the command parameter")));
        }
        let depends_on: Vec<String> = command.depends_on_properties.iter().map(|property| rust_string_literal(property)).collect();
        Ok(format!("rt::path_command_with_can_execute({head}, {can_execute}, &[{}])", depends_on.join(", ")))
    }

    /// The expression of the metadata of a type: `<T as MarkupTyped>::MARKUP`
    /// of a markup type, `rt::class_markup` of a class.
    fn markup_expr(&self, node: &Rc<dyn IXamlAstNode>, runtime: &Rc<dyn IXamlType>) -> EmitResult<String> {
        let markup = self.types.metadata_of(&**runtime).ok_or_else(|| unsupported(node, format!("{} has no metadata", runtime.full_name())))?;
        if let Some(class) = self.types.class_of(&**runtime) {
            let path = class
                .rust_path()
                .ok_or_else(|| unsupported(node, format!("no public Rust path is recorded for {}", runtime.full_name())))?;
            return Ok(format!("rt::class_markup(<{} as ::ferroui_base::StaticType>::TYPE)", absolute(path)));
        }
        let path = markup
            .rust_path()
            .ok_or_else(|| unsupported(node, format!("no public Rust path is recorded for {}", runtime.full_name())))?;
        let qualified = match markup.rust_path_is_trait() {
            true => format!("dyn {}", absolute(path)),
            false => absolute(path),
        };
        Ok(format!("<{qualified} as ::ferroui_base::metadata::MarkupTyped>::MARKUP"))
    }

    /// A markup extension (`XamlMarkupExtensionNode`): the extension object,
    /// then its `ProvideValue` through the typed function of the declared
    /// method, given the context as the service provider if it takes one.
    /// While it runs, the provide-value target property of the context is
    /// the property of the innermost assignment (a registered property's
    /// definition, else its name), as the interpreter sets it.
    fn markup_extension(&mut self, node: &Rc<dyn IXamlAstNode>, extension: &Rc<XamlMarkupExtensionNode>) -> EmitResult<Typed<'a>> {
        if let Some(options) = extension.provide_value.as_any().downcast_ref::<OptionsMarkupExtensionMethod>() {
            return self.options_markup_extension(node, extension, options);
        }
        let method = self.types.method(extension.provide_value.as_ref())
            .ok_or_else(|| unsupported(node, "ProvideValue is not a method of the run-time type system"))?;
        let parameters = method.parameter_handles.clone();
        let needs_context = !parameters.is_empty();
        let property = self.assignments.last().map(|assignment| assignment.property.clone());
        let provide_value_target = needs_context && FRAMEWORK_CONTEXT.provide_value_target && property.is_some();

        let value_node = extension.value().as_node();
        let value = self.value(&value_node)?;
        // The extension is held in a local: the context is set between creating and calling it.
        let value = match value.kind {
            Kind::Class(_) => value,
            _ if is_identifier(&value.expr) => value,
            _ => {
                let local = self.local_named("extension");
                self.line(format!("let {local} = {};", value.expr));
                Typed { expr: local, kind: value.kind }
            }
        };
        let mut arguments = vec![value];
        if let Some(parameter) = parameters.first() {
            let parameter = parameter.ok_or_else(|| unsupported(node, "ProvideValue takes a parameter without a Rust type"))?;
            let provider = self.types.known(Known::ServiceProvider);
            let nullable = self.types.known(Known::OptionServiceProvider);
            if parameter.id() != provider && parameter.id() != nullable {
                return Err(unsupported(node, "ProvideValue takes a parameter that is not the service provider"));
            }
            self.uses_context = true;
            arguments.push(Typed {
                expr: "rt::service_provider(&context)".to_string(),
                kind: Kind::Exact { id: provider, nullable: Some(nullable) },
            });
        }
        let descriptor = match (provide_value_target, &property) {
            (true, Some(property)) => Some(self.target_property_descriptor(node, property)?),
            _ => None,
        };
        let (function, texts, fallible) = self.declared_call_parts(node, &method, &arguments)?;
        let returned = self.declared_return(node, &method)?;
        let local = self.local_named("provided");
        match descriptor {
            // The extension is a local borrowed as it is and the service provider is the
            // context: `rt::provide_value` sets the target property, calls ProvideValue and
            // clears the target property, in that order (a failed ProvideValue leaves it set, as
            // the statements it stands for do).
            Some(descriptor)
                if texts.len() == 2 && is_plain_borrow(&texts[0]) && texts[1] == "rt::service_provider(&context)" =>
            {
                self.uses_context = true;
                let extension = &texts[0];
                let call = match fallible {
                    true => format!(
                        "rt::provide_value_invoked(&context, {descriptor}, {extension}, {function}, {}, {})?",
                        node.line(),
                        node.position()
                    ),
                    false => format!("rt::provide_value(&context, {descriptor}, {extension}, {function})"),
                };
                if self.documents.backend.uses_construction_programs() {
                    let receiver = &arguments[0];
                    if extension.strip_prefix('&') == Some(receiver.expr.as_str()) && is_identifier(&receiver.expr) {
                        if let (Some((ty, object)), Some(result)) =
                            (self.construction_type(receiver.kind), self.construction_type(self.kind_of(returned)))
                        {
                            let read = if object { format!("&args.object::<{ty}>()?") } else { format!("args.value::<{ty}>()?") };
                            let invoke = if fallible {
                                format!("rt::provide_value_invoked(args.context()?, {descriptor}, {read}, {function}, args.line, args.column)?")
                            } else {
                                format!("rt::provide_value(args.context()?, {descriptor}, {read}, {function})")
                            };
                            let wrap = if result.1 { "rt::ConstructionRegister::Object(value.upcast())" }
                                else { "rt::ConstructionRegister::Value(Box::new(value))" };
                            self.record_resolved_call(&call, construction::ResolvedCall {
                                kind: construction::CallKind::ContextMember,
                                inputs: vec![construction::CallInput::Register(receiver.expr.clone(), object)],
                                import: format!("Call(|args| {{ let value = {invoke}; Ok(Some({wrap})) }})"),
                                result: Some(result),
                                line: if fallible { node.line() } else { 0 },
                                column: if fallible { node.position() } else { 0 },
                            });
                        }
                    }
                }
                self.line(format!("let {local} = {call};"));
            }
            descriptor => {
                let cleared = descriptor.is_some();
                if let Some(descriptor) = descriptor {
                    self.uses_context = true;
                    self.emit_target_property(descriptor);
                }
                let call = invoked(format!("{function}({})", texts.join(", ")), fallible, node);
                if self.documents.backend.uses_construction_programs() {
                    self.record_construction_call(node, &method, &arguments, &call);
                }
                self.line(format!("let {local} = {call};"));
                if cleared {
                    self.line("context.set_target_property(::core::option::Option::None);".to_string());
                }
            }
        }
        Ok(Typed { expr: local, kind: self.kind_of(returned) })
    }

    /// `context.ProvideTargetProperty = <descriptor>` for the property of
    /// the innermost assignment ([`Self::target_property_descriptor`]).
    fn set_target_property(&mut self, node: &Rc<dyn IXamlAstNode>, property: &Rc<xamlx::ast::XamlAstClrProperty>) -> EmitResult<()> {
        let descriptor = self.target_property_descriptor(node, property)?;
        self.uses_context = true;
        self.emit_target_property(descriptor);
        Ok(())
    }

    fn emit_target_property(&mut self, descriptor: String) {
        let call = format!("context.set_target_property({descriptor})");
        if self.documents.backend.uses_construction_programs() {
            self.record_resolved_call(&call, construction::ResolvedCall {
                kind: construction::CallKind::TargetProperty,
                inputs: Vec::new(), result: None,
                import: format!("TargetProperty(|| {descriptor})"), line: 0, column: 0,
            });
        }
        self.line(format!("{call};"));
    }

    /// The provide-value target property for the property of the innermost
    /// assignment: a registered property's definition, a plain property's
    /// description, else its name.
    fn target_property_descriptor(&self, node: &Rc<dyn IXamlAstNode>, property: &Rc<xamlx::ast::XamlAstClrProperty>) -> EmitResult<String> {
        Ok(match XamlIlFerroPropertyHelper::try_get_provide_value_target(property) {
            Some(XamlIlProvideValueTargetProperty::FerroProperty(field)) => {
                let registered = self.types.field(field.as_ref()).and_then(|field| field.ferro_property())
                    .ok_or_else(|| unsupported(node, format!("{}: not a registered property", property.name())))?;
                let declaring_type = field.declaring_type();
                let definition = self.types.property_definition(registered, self.types.class_of(&*declaring_type))
                    .map_err(|reason| unsupported(node, format!("{}: {reason}", property.name())))?;
                format!("rt::property_value({definition})")
            }
            Some(XamlIlProvideValueTargetProperty::ClrProperty(clr)) => self.clr_property_info(node, &clr)?,
            None => format!("rt::boxed(::std::string::String::from({}))", rust_string_literal(&property.name())),
        })
    }

    /// A markup extension with options (`OnPlatform`, `OnFormFactor`: the
    /// `OptionsMarkupExtensionMethod` of the transform): the extension
    /// object, then the branches in order, each option evaluated and its
    /// condition called only when the branches before it did not hold, the
    /// value of the first that holds converted to the return type, else the
    /// default node (or the null of a reference type), as the interpreter's
    /// `options_markup_extension` does.
    fn options_markup_extension(
        &mut self,
        node: &Rc<dyn IXamlAstNode>,
        extension: &Rc<XamlMarkupExtensionNode>,
        options: &OptionsMarkupExtensionMethod,
    ) -> EmitResult<Typed<'a>> {
        let needs_context = !options.parameters().is_empty();
        let property = self.assignments.last().map(|assignment| assignment.property.clone());
        let provide_value_target = needs_context && FRAMEWORK_CONTEXT.provide_value_target && property.is_some();
        let value_node = extension.value().as_node();
        let instance = self.value(&value_node)?;
        let instance = match instance.kind {
            Kind::Class(_) => instance,
            _ => {
                // Created as the run-time loader creates it; the branches may not use it.
                let local = self.local_named("_extension");
                self.line(format!("let {local} = {};", instance.expr));
                Typed { expr: format!("{local}.clone()"), kind: instance.kind }
            }
        };
        if let (true, Some(property)) = (provide_value_target, &property) {
            self.set_target_property(node, property)?;
        }
        let return_type = options.return_type();
        let return_handle = self
            .types
            .handle_of(&*return_type)
            .ok_or_else(|| unsupported(node, format!("the return type {} has no handle", return_type.get_fqn())))?;
        let local = self.local_named("provided");
        let label = format!("'{local}");
        self.line(format!("let {local} = {label}: {{"));
        let container = &options.extension_node_container;
        for branch in container.branches() {
            let condition = self.types.method(branch.condition_method.as_ref())
                .ok_or_else(|| unsupported(node, "the condition of an option is not a method of the run-time type system"))?;
            let branch_node: Rc<dyn IXamlAstNode> = branch.clone();
            let mut arguments = Vec::with_capacity(3);
            if !condition.is_static {
                arguments.push(Typed { expr: instance.expr.clone(), kind: instance.kind });
            }
            if branch.has_context() {
                self.uses_context = true;
                arguments.push(self.service_provider_argument());
            }
            let option = self.indented_by(1, |emitter| emitter.value(&branch.option().as_node()))?;
            arguments.push(option);
            let call = self.declared_call(&branch_node, &condition, &arguments)?;
            self.line(format!("    if {call} {{"));
            let value_node = branch.value().as_node();
            let value = self.indented_by(2, |emitter| emitter.value(&value_node))?;
            let converted = self.coerce(&value, return_handle.id()).ok_or_else(|| {
                unsupported(&value_node, format!("an option value that cannot be stated as {}", return_type.get_fqn()))
            })?;
            self.line(format!("        break {label} {converted};"));
            self.line("    }".to_string());
        }
        let default = match container.default_node() {
            Some(default_node) => {
                let default_node = default_node.as_node();
                let value = self.indented_by(1, |emitter| emitter.value(&default_node))?;
                self.coerce(&value, return_handle.id()).ok_or_else(|| {
                    unsupported(&default_node, format!("a default value that cannot be stated as {}", return_type.get_fqn()))
                })?
            }
            None if !return_type.is_value_type() || return_type.is_nullable() => self
                .coerce(&Typed { expr: "::core::option::Option::None".to_string(), kind: Kind::Null }, return_handle.id())
                .ok_or_else(|| unsupported(node, format!("the null of {}", return_type.get_fqn())))?,
            // `default(T)` of a value type, as the interpreter states it (`default_value`): the
            // constant 0 of an enumeration or of a primitive type.
            None if return_type.is_enum() || return_type.namespace().as_deref() == Some("System") => {
                let zero = self.constant(node, &return_type, &XamlValue::Int32(0))?;
                self.coerce(&zero, return_handle.id())
                    .ok_or_else(|| unsupported(node, format!("the default value of {}", return_type.get_fqn())))?
            }
            None => return Err(unsupported(node, format!("the default value of {}", return_type.get_fqn()))),
        };
        self.line(format!("    {default}"));
        self.line("};".to_string());
        if provide_value_target {
            self.line("context.set_target_property(::core::option::Option::None);".to_string());
        }
        Ok(Typed { expr: format!("{local}.clone()"), kind: self.kind_of(return_handle.id()) })
    }

    /// Runs `emit`, indenting the statements it writes by `levels`.
    fn indented_by<T>(&mut self, levels: usize, emit: impl FnOnce(&mut Self) -> EmitResult<T>) -> EmitResult<T> {
        let start = self.lines.len();
        let value = emit(self)?;
        let pad = "    ".repeat(levels);
        for line in &mut self.lines[start..] {
            line.insert_str(0, &pad);
        }
        Ok(value)
    }

    /// The kind of a value of the Rust type `id` held in a local: an object
    /// of a class, or a value of exactly that type (with the nullable form
    /// of a value type with metadata).
    fn kind_of(&self, id: TypeKey<'a>) -> Kind<'a> {
        if let Some((class, false)) = self.types.class_by_handle(id) {
            return Kind::Class(class);
        }
        let nullable = self.types.markup_by_handle(id).and_then(|markup| markup.nullable());
        Kind::Exact { id, nullable }
    }

    /// A method call node (`XamlStaticOrTargetedReturnMethodCallNode`, or
    /// `XamlNoReturnMethodCallNode` on `target`): the arguments in order,
    /// then the call of the declared member. Returns the call and the Rust
    /// type it yields.
    fn method_call(&mut self, node: &Rc<dyn IXamlAstNode>, target: Option<&Typed<'a>>) -> EmitResult<(String, Option<TypeKey<'a>>)> {
        let call = node.as_method_call_base_node().ok_or_else(|| unsupported(node, "not a method call"))?;
        let wrapped = call.method.borrow().clone();
        let method = wrapped
            .as_any()
            .downcast_ref::<XamlWrappedMethod>()
            .map(|wrapped| wrapped.method().clone())
            .ok_or_else(|| unsupported(node, "a method call with argument casts"))?;
        if let Some((function, handle)) = self.documents.get(&method) {
            // `Build(serviceProvider)` of another document of the group: its function.
            let (function, handle) = (function.clone(), *handle);
            let values = call.arguments.borrow().clone();
            let [service_provider] = values.as_slice() else {
                return Err(unsupported(node, "a call of the build method of a document without its service provider"));
            };
            let service_provider = self.value(&service_provider.as_node())?;
            let service_provider = self
                .coerce(&service_provider, self.types.known(Known::OptionServiceProvider))
                .ok_or_else(|| unsupported(node, "the service provider of a build method that is not one"))?;
            let handle = handle.ok_or_else(|| unsupported(node, "the root of the document has no handle"))?;
            return Ok((format!("{function}({service_provider})?"), Some(handle)));
        }
        if let Some(compiled) = method.as_any().downcast_ref::<CompiledDocumentBuildMethod>() {
            // `Build:<path>(serviceProvider)` of a compiled document of another crate: its
            // build function there.
            let return_type = compiled.return_type();
            let handle = match self.types.class_of(&*return_type) {
                Some(class) => class.handle(),
                None => self.types.metadata_of(&*return_type).and_then(|markup| markup.value()),
            }.ok_or_else(|| unsupported(node, "the compiled document root has no declared value type"))?;
            let values = call.arguments.borrow().clone();
            let [service_provider] = values.as_slice() else {
                return Err(unsupported(node, "a call of the build method of a document without its service provider"));
            };
            let service_provider = self.value(&service_provider.as_node())?;
            let service_provider = self
                .coerce(&service_provider, self.types.known(Known::OptionServiceProvider))
                .ok_or_else(|| unsupported(node, "the service provider of a build method that is not one"))?;
            return Ok((format!("{}({service_provider})?", compiled.rust_path()), Some(handle)));
        }
        let runtime = self.types.method(method.as_ref())
            .ok_or_else(|| unsupported(node, "a method that is not a method of the run-time type system"))?;
        // Deviation (DEVIATIONS.md, Build integration of markup): upstream parses path data
        // when the document is loaded (`StreamGeometry.Parse`); here it is parsed now (#603) and
        // the geometry is built from the commands the parser records.
        if target.is_none() {
            if let Some(commands) = path_data_literal(&method, &call.arguments.borrow()) {
                let owner = self.owner_path(node, &runtime)?;
                let returned = self.declared_return(node, &runtime)?;
                let native = native_path_commands(&commands);
                let expression = format!("{{ const COMMANDS: &[::ferroui_base::media::PathCommand] = &[{native}]; {owner}::from_commands(COMMANDS) }}");
                if self.documents.backend.uses_construction_programs() {
                    if let Some((ty, true)) = self.construction_type(self.kind_of(returned)) {
                        self.record_resolved_call(&expression, construction::ResolvedCall {
                            kind: construction::CallKind::ObjectLiteral(ferroui_markup::path_opcodes::encode(&commands)),
                            inputs: vec![], import: "ObjectLiteral(rt::compiled_path_geometry)".into(),
                            result: Some((ty, true)), line: 0, column: 0,
                        });
                    }
                }
                return Ok((expression, Some(returned)));
            }
        }
        let mut arguments = Vec::new();
        if let Some(target) = target {
            arguments.push(Typed { expr: target.expr.clone(), kind: target.kind });
        }
        let values = call.arguments.borrow().clone();
        for value in &values {
            arguments.push(self.value(&value.as_node())?);
        }
        let text = self.declared_call(node, &runtime, &arguments)?;
        let returned = match target {
            Some(_) => None,
            None => Some(self.declared_return(node, &runtime)?),
        };
        Ok((text, returned))
    }

    /// A method call that yields a value, kept in a local.
    fn method_call_value(&mut self, node: &Rc<dyn IXamlAstNode>) -> EmitResult<Typed<'a>> {
        let (call, returned) = self.method_call(node, None)?;
        let returned = returned.ok_or_else(|| unsupported(node, "a method call that yields nothing"))?;
        let local = self.local_named("value");
        self.line(format!("let {local} = {call};"));
        // A time span literal is remembered with its ticks: a member that declares a
        // `Duration` takes it only when it is not negative.
        if let Some(ticks) = time_span_literal(node) {
            self.time_span_literals.insert(local.clone(), ticks);
        }
        // A culture literal is remembered with its text: a member that declares a `Locale`
        // takes it only when it is a BCP-47 tag.
        if let Some(text) = culture_literal(node) {
            self.culture_literals.insert(local.clone(), text);
        }
        Ok(Typed { expr: local, kind: self.kind_of(returned) })
    }

    /// The values of a property assignment, evaluated in order.
    fn assignment_values(&mut self, node: &Rc<dyn IXamlAstNode>, assignment: &XamlPropertyAssignmentNode) -> EmitResult<Vec<Typed<'a>>> {
        let values = assignment.values.borrow().clone();
        if values.is_empty() {
            return Err(unsupported(node, "an assignment without values"));
        }
        let mut typed = Vec::with_capacity(values.len());
        for value in &values {
            typed.push(self.value(&value.as_node())?);
        }
        Ok(typed)
    }

    /// An assignment through a declared accessor: the setter of a plain
    /// property (`this.Name = value`) or a static accessor of an attached
    /// property (`Owner.SetName(target, value)`), called with the target
    /// followed by the values, as the interpreter calls the method of the
    /// setter.
    fn declared_setter_assignment(
        &mut self,
        node: &Rc<dyn IXamlAstNode>,
        assignment: &Rc<XamlPropertyAssignmentNode>,
        method: &MethodInfo<'a>,
        target: &Typed<'a>,
    ) -> EmitResult<()> {
        let property_name = assignment.property.name();
        self.marker(node, &property_name);
        let start = self.lines.len();
        let mut arguments = vec![Typed { expr: target.expr.clone(), kind: target.kind }];
        arguments.extend(self.assignment_values(node, assignment)?);
        // The last value is converted to the parameter type of the setter, as the
        // interpreter evaluates it: a value of type `object` with the checked cast.
        let values = assignment.values.borrow().clone();
        if let (Some(last), Some(value_node), Some(parameter), Some(Some(handle))) = (
            arguments.last_mut(),
            values.last(),
            method.parameters.last(),
            method.parameter_handles.last(),
        ) {
            if let Some(checked) = self.checked_cast(&value_node.as_node(), last, parameter, *handle, method)? {
                *last = checked;
            }
        }
        // `Setter.Value`: the value converted to the type of the setter's property, as the
        // run-time loader converts it before it calls the setter.
        if self.member_name(&method) == "FerroUI.Styling.Setter.set_Value" {
            let object = self.types.known(Known::Object);
            if let (Some(last), Some(value_node)) = (arguments.last_mut(), values.last()) {
                let untyped = self.coerce(last, object).ok_or_else(|| {
                    unsupported(&value_node.as_node(), format!("{property_name}: the value cannot be stated as an object"))
                })?;
                *last = Typed {
                    expr: format!("rt::setter_value(&{}, {untyped})", target.expr),
                    kind: Kind::Exact { id: object, nullable: None },
                };
            }
        }
        let call = self.declared_call(node, &method, &arguments)?;
        if self.member_name(&method) == "FerroUI.Styling.StyleBase.Add" {
            if let Some(fused) = fused_setter_add(self.types, &self.lines[start..], &call) {
                self.lines.truncate(start);
                self.lines.extend(fused);
                return Ok(());
            }
        }
        self.line(format!("{call};"));
        Ok(())
    }

    /// A value of type `object` where a reference type `parameter` (held in
    /// `handle`) is expected: the checked cast of the interpreter's
    /// conversion (`rt::cast_checked`: the value if it is an instance of the
    /// type, else the loader's error), then the value as the declared type
    /// of the argument of `method`. `None` if no cast is needed.
    fn checked_cast(
        &self,
        node: &Rc<dyn IXamlAstNode>,
        value: &Typed<'a>,
        parameter: &Rc<dyn IXamlType>,
        handle: Handle<'a>,
        method: &MethodInfo<'a>,
    ) -> EmitResult<Option<Typed<'a>>> {
        let object = self.types.known(Known::Object);
        let Kind::Exact { id, .. } = value.kind else { return Ok(None) };
        if id != object || handle.is_object() || parameter.is_value_type() {
            return Ok(None);
        }
        let type_handle = self.handle_expr(node, parameter)?;
        let member = self.member_name(method);
        let index = method.parameters.len() - 1;
        Ok(Some(Typed {
            expr: format!(
                "rt::exact(rt::cast_checked({}, {type_handle}, {}, {}, {})?, {}, {index}, {}, {})?",
                value.expr,
                rust_string_literal(&parameter.full_name()),
                node.line(),
                node.position(),
                rust_string_literal(&member),
                node.line(),
                node.position()
            ),
            kind: Kind::Exact { id: handle.id(), nullable: None },
        }))
    }

    /// An assignment through the adder of a collection property: the
    /// collection is read with the getter first, then the values are
    /// evaluated and added (`AdderSetter`).
    fn adder_assignment(
        &mut self,
        node: &Rc<dyn IXamlAstNode>,
        assignment: &Rc<XamlPropertyAssignmentNode>,
        adder: &AdderSetter,
        target: &Typed<'a>,
    ) -> EmitResult<()> {
        let property_name = assignment.property.name();
        let getter = self.types.method(adder.getter().as_ref())
            .ok_or_else(|| unsupported(node, format!("{property_name}: the getter is not a method of the run-time type system")))?;
        let add = self.types.method(adder.adder().as_ref())
            .ok_or_else(|| unsupported(node, format!("{property_name}: the adder is not a method of the run-time type system")))?;
        self.marker(node, &property_name);
        let (call, collection_type) = match getter.declared() {
            Some(_) => {
                let collection_type = self.declared_return(node, &getter)?;
                (self.declared_call(node, &getter, std::slice::from_ref(target))?, collection_type)
            }
            None => self.registered_getter(node, assignment, &getter, target)?,
        };
        let local = self.local_named(&format!("{}_collection", snake_case(&property_name)));
        self.line(format!("let {local} = {call};"));
        let collection = Typed { expr: local, kind: self.kind_of(collection_type) };
        let mut arguments = vec![collection];
        arguments.extend(self.assignment_values(node, assignment)?);
        // The adder receives the same checked object-to-reference conversion as
        // a declared setter. An extension's result is known only when loaded;
        // preserve the interpreter's type failure and the value's source position.
        let values = assignment.values.borrow().clone();
        if let (Some(last), Some(value_node), Some(parameter), Some(Some(handle))) = (
            arguments.last_mut(),
            values.last(),
            add.parameters.last(),
            add.parameter_handles.last(),
        ) {
            if let Some(checked) = self.checked_cast(&value_node.as_node(), last, parameter, *handle, &add)? {
                *last = checked;
            }
        }
        let call = self.declared_call(node, &add, &arguments)?;
        self.line(format!("{call};"));
        Ok(())
    }

    /// The read of a registered property through the getter the type system
    /// projects for it (`get_value_untyped(property)` in the interpreter):
    /// `target.get_value(..)`, or `target.get_direct_value(..)` for a direct
    /// property. Returns the call and the value type of the property.
    fn registered_getter(
        &self,
        node: &Rc<dyn IXamlAstNode>,
        assignment: &XamlPropertyAssignmentNode,
        getter: &MethodInfo<'a>,
        target: &Typed<'a>,
    ) -> EmitResult<(String, TypeKey<'a>)> {
        let property_name = assignment.property.name();
        let field = XamlIlFerroPropertyHelper::try_get_ferro_property_field(&assignment.property)
            .ok_or_else(|| unsupported(node, format!("{property_name}: the getter is neither declared nor registered")))?;
        let property = self.types.field(field.as_ref()).and_then(|field| field.ferro_property())
            .ok_or_else(|| unsupported(node, format!("{property_name}: not a registered property")))?;
        let is_plain_getter = getter.built
            && !getter.is_static
            && getter.name == format!("get_{}", property.name())
            && getter.parameters.is_empty();
        if !is_plain_getter || !matches!(target.kind, Kind::Class(_)) {
            return Err(unsupported(node, format!("{property_name}: the getter is not the accessor of the registered property")));
        }
        let declaring_type = field.declaring_type();
        let definition = self.types.property_definition(property, self.types.class_of(&*declaring_type))
            .map_err(|reason| unsupported(node, format!("{property_name}: {reason}")))?;
        let getter = if property.is_direct() { "get_direct_value" } else { "get_value" };
        let expression = format!("{}.{getter}({definition})", target.expr);
        let result = property.property_type();
        if self.documents.backend.uses_construction_programs() && is_identifier(&target.expr) {
            if let Some((ty, object)) = self.construction_type(self.kind_of(result)) {
                let value = if object {
                    "rt::ConstructionRegister::Object(value.upcast())"
                } else {
                    "rt::ConstructionRegister::Value(Box::new(value))"
                };
                let import = format!("Call(|args| {{ let target = args.object::<::ferroui_base::FerroObject>()?; let value = target.{getter}({definition}); Ok(Some({value})) }})");
                self.record_resolved_call(&expression, construction::ResolvedCall {
                    kind: construction::CallKind::Member,
                    inputs: vec![construction::CallInput::Register(target.expr.clone(), true)],
                    import, result: Some((ty, object)), line: 0, column: 0,
                });
            }
        }
        Ok((expression, result))
    }

    /// The Rust type a declared getter or method returns.
    fn declared_return(&self, node: &Rc<dyn IXamlAstNode>, method: &MethodInfo<'a>) -> EmitResult<TypeKey<'a>> {
        method
            .declared()
            .and_then(|declared| declared.returns)
            .ok_or_else(|| unsupported(node, format!("{}: the member returns no declared value", method.name)))
    }

    /// The instance of a member that takes `&This` (`target`), by reference and without a
    /// copy where the Rust types allow it: a local of the declared type itself; an object
    /// as a handle of the declaring base class (`Ref::upcast_ref`); a value whose
    /// declaration names the declared type as its base, by deref coercion
    /// (`&RowDefinitions` as `&FerroList<Ref<RowDefinition>>`).
    fn receiver(&self, argument: &Typed<'a>, target: TypeKey<'a>) -> Option<String> {
        if !is_identifier(&argument.expr) {
            return None;
        }
        match argument.kind {
            Kind::Class(class) => {
                let (declared, false) = self.types.class_by_handle(target)? else { return None };
                if declared.same(class) {
                    return Some(format!("&{}", argument.expr));
                }
                declared.is_assignable_from(class).then(|| {
                    declared.rust_path().map(|path| format!("{}.upcast_ref::<{}>()", argument.expr, absolute(path)))
                })?
            }
            Kind::Exact { id, .. } => {
                if id == target {
                    return Some(format!("&{}", argument.expr));
                }
                let mut current = self.types.markup_by_handle(id)?.base_type();
                while let Some(type_) = current {
                    if type_.handle() == Some(target) {
                        // A shared handle of the base (`Rc<ReflectionBinding>`) is not reached by
                        // deref coercion from the handle of the derived value
                        // (`Rc<ReflectionBindingExtension>` dereferences to the base itself): the
                        // caller converts it at run time.
                        if type_.handle_is_shared() {
                            return None;
                        }
                        // The declaration names the base; that the Rust type of the value
                        // dereferences to the Rust type of the base is a fact a crate
                        // registers for the pair (`RowDefinitions` does, `Points` holds its
                        // list and does not). Without it the caller converts the instance
                        // at run time, which is always valid.
                        if !self.types.dereferences(id, target) {
                            return None;
                        }
                        return Some(format!("&{}", argument.expr));
                    }
                    current = type_.base_type();
                }
                None
            }
            Kind::Null | Kind::SystemType { .. } => None,
        }
    }

    /// The instance of an instance member, from a value of another Rust
    /// type: borrowed from the nullable form of the declared type (a
    /// nullable collection read from a property, `rt::instance`), else
    /// converted at run time as the run-time loader converts it
    /// (`rt::argument`); either with the loader's error for a value that
    /// does not convert. `None` for an argument that is not the instance.
    fn instance_argument(
        &self,
        node: &Rc<dyn IXamlAstNode>,
        method: &MethodInfo<'a>,
        index: usize,
        argument: &Typed<'a>,
        parameter: TypeKey<'a>,
    ) -> Option<String> {
        let Kind::Exact { id, .. } = argument.kind else { return None };
        if index != 0 || method.is_static {
            return None;
        }
        let declaring = method.declaring_type.as_ref()?;
        let member = format!("{}.{}", declaring.full_name(), method.name);
        if self.types.nullable_inner(id) == Some(parameter) {
            return Some(format!(
                "rt::instance(&{}, {}, {}, {})?",
                argument.expr,
                rust_string_literal(&member),
                node.line(),
                node.position()
            ));
        }
        Some(format!(
            "rt::argument({}.clone(), {}, 0, {}, {})?",
            argument.expr,
            rust_string_literal(&member),
            node.line(),
            node.position()
        ))
    }

    /// The path the associated functions of the declaring type of `method`
    /// are called by.
    fn owner_path(&self, node: &Rc<dyn IXamlAstNode>, method: &MethodInfo<'a>) -> EmitResult<String> {
        let declaring = method
            .declaring_type
            .as_ref()
            .ok_or_else(|| unsupported(node, format!("{}: the declaring type is gone", method.name)))?;
        self.type_path(node, declaring)
    }

    /// The path the associated functions of a type are called by: the
    /// public path of the class or the markup type (`<dyn ::path::Trait>` for
    /// a contract).
    fn type_path(&self, node: &Rc<dyn IXamlAstNode>, runtime: &Rc<dyn IXamlType>) -> EmitResult<String> {
        if let Some(class) = self.types.class_of(&**runtime) {
            return class
                .rust_path()
                .map(absolute)
                .ok_or_else(|| unsupported(node, format!("no public Rust path is recorded for {}", runtime.full_name())));
        }
        let markup = self
            .types
            .metadata_of(&**runtime)
            .ok_or_else(|| unsupported(node, format!("{} has no metadata", runtime.full_name())))?;
        let path = markup
            .rust_path()
            .ok_or_else(|| unsupported(node, format!("no public Rust path is recorded for {}", runtime.full_name())))?;
        // A generic instantiation is qualified (`<::path::List<T>>::f`).
        Ok(match (markup.rust_path_is_trait(), path.contains('<')) {
            (true, _) => format!("<dyn {}>", absolute(path)),
            (false, true) => format!("<{}>", absolute(path)),
            (false, false) => absolute(path),
        })
    }

    /// A call of the typed function of the declared member `method`
    /// ([`DeclaredMember`]) with `arguments` (the instance first for an
    /// instance member), each stated as the Rust type the member declares,
    /// with the failure of a fallible member as a load error at `node`.
    fn declared_call(&self, node: &Rc<dyn IXamlAstNode>, method: &MethodInfo<'a>, arguments: &[Typed<'a>]) -> EmitResult<String> {
        let (function, texts, fallible) = self.declared_call_parts(node, &method, arguments)?;
        let expression = invoked(format!("{function}({})", texts.join(", ")), fallible, node);
        if self.documents.backend.uses_construction_programs() {
            self.record_construction_call(node, method, arguments, &expression);
        }
        Ok(expression)
    }

    /// The native register representation supplied by the compiler host. A class register
    /// preserves the FerroObject handle. A value register preserves the declared Rust type.
    fn construction_type(&self, kind: Kind<'a>) -> Option<(String, bool)> {
        match kind {
            Kind::Class(class) => Some((absolute(class.rust_path()?), true)),
            Kind::Exact { id, .. } => {
                let ty = if id == self.types.known(Known::Object) {
                    "::ferroui_base::metadata::MarkupValue".to_string()
                } else if id == self.types.known(Known::RuntimeList) {
                    "rt::RuntimeList".to_string()
                } else if let Some(primitive) = self.types.primitive_type_name(id) {
                    primitive.to_string()
                } else {
                    let markup = self.types.markup_by_handle(id)?;
                    if markup.value() == Some(id) {
                        markup.value_rust_type()?
                    } else if markup.is_optional_value(id) {
                        format!("::core::option::Option<{}>", markup.value_rust_type()?)
                    } else {
                        return None;
                    }
                };
                Some((ty, false))
            }
            _ => None,
        }
    }

    /// Reuse the resolved receiver conversion, overload and typed call ABI with register
    /// operands. The visitor still evaluates argument expressions in their XAML order.
    fn record_construction_call(&self, node: &Rc<dyn IXamlAstNode>, method: &MethodInfo<'a>, arguments: &[Typed<'a>], expression: &str) {
        use construction::CallInput;
        let mut inputs = Vec::new();
        let mut normalized = Vec::new();
        let mut reads = String::new();
        let mut register = Vec::new();
        for (i, arg) in arguments.iter().enumerate() {
            let expr = arg.expr.as_str();
            let name = expr.strip_suffix(".clone()").unwrap_or(expr);
            if is_identifier(name) && !matches!(name, "false" | "true") {
                let Some((ty, object)) = self.construction_type(arg.kind) else { return };
                let read = if object { "object" } else { "value" };
                let local = format!("operand_{i}");
                reads.push_str(&format!("let {local} = args.{read}::<{ty}>()?; "));
                inputs.push(CallInput::Register(name.to_string(), object));
                register.push(Some(object));
                normalized.push(Typed { expr: local, kind: arg.kind });
            } else {
                // Convert literals in their original expression, including the already
                // resolved constructor overload and any coercion the host selected.
                register.push(None);
                normalized.push(Typed { expr: arg.expr.clone(), kind: arg.kind });
            }
        }
        let Some(declared) = method.declared() else { return };
        let result = match declared.returns {
            Some(id) => match self.construction_type(self.kind_of(id)) {
                Some(ty) => Some(ty),
                None => return,
            },
            None => None,
        };
        let Ok((function, texts, fallible)) = self.declared_call_parts(node, method, &normalized) else { return };
        let literal_pos = format!(", {}, {})?", node.line(), node.position());
        let mut needs_context = false;
        let Some(texts) = texts.into_iter().enumerate().map(|(i, text)| {
            let text = text.replace(&literal_pos, ", args.line, args.column)?");
            let source = &arguments[i].expr;
            if matches!(source.as_str(), "rt::service_provider(&context)" | "rt::type_descriptor_context(&context)") {
                // Both services come from the initiating document's context, including
                // its base URI and its namespace scope at this point in execution.
                if &text != source && text != format!("::core::option::Option::Some({source})") {
                    return None;
                }
                needs_context = true;
                return Some(text.replace("(&context)", "(args.context()?)"));
            }
            match register[i] {
                Some(false) => Some(text.replace(&format!("operand_{i}"), &format!("(*operand_{i})"))),
                Some(true) => Some(text),
                None => construction::closed_value(&text, &mut inputs),
            }
        }).collect::<Option<Vec<_>>>() else { return };
        let mut call = format!("{function}({})", texts.join(", "));
        if fallible { call = format!("rt::invoked({call}, args.line, args.column)?"); }
        let body = match &result {
            Some((_, true)) => format!("Ok(Some(rt::ConstructionRegister::Object({call}.upcast())))"),
            Some((_, false)) => format!("Ok(Some(rt::ConstructionRegister::Value(Box::new({call}))))"),
            None => format!("{call}; Ok(None)"),
        };
        // Infallible getters on the same object can occur at different source positions.
        // Their adapter and arguments are identical, so retain one resolved operation.
        let positioned = body.contains("args.line");
        let args = if inputs.is_empty() && !positioned && !needs_context { "_" } else { "args" };
        let import = construction::ResolvedCall {
            kind: if needs_context { construction::CallKind::ContextMember } else { construction::CallKind::Member },
            inputs,
            import: format!("Call(|{args}| {{ {reads}{body} }})"),
            result,
            line: if positioned { node.line() } else { 0 },
            column: if positioned { node.position() } else { 0 },
        };
        self.record_resolved_call(expression, import);
    }

    fn record_resolved_call(&self, expression: &str, import: construction::ResolvedCall) {
        self.resolved_calls.borrow_mut().entry(expression.to_string()).and_modify(|old| {
            if old.as_ref() != Some(&import) { *old = None }
        }).or_insert(Some(import));
    }

    /// The parts of [`Self::declared_call`]: the path of the typed function,
    /// the argument texts and whether the member is fallible.
    fn declared_call_parts(
        &self,
        node: &Rc<dyn IXamlAstNode>,
        method: &MethodInfo<'a>,
        arguments: &[Typed<'a>],
    ) -> EmitResult<(String, Vec<String>, bool)> {
        self.position.set((node.line(), node.position()));
        let name = &method.name;
        let declared = method.declared().ok_or_else(|| unsupported(node, format!("{name}: not a declared member")))?;
        let emit = declared.emit().ok_or_else(|| unsupported(node, format!("{name}: the declaration has no typed function")))?;
        let owner = self.owner_path(node, &method)?;
        let mut parameters: Vec<TypeKey<'a>> = Vec::with_capacity(arguments.len());
        if !method.is_static {
            let this = method
                .declaring_type
                .as_ref()
                .and_then(|declaring| self.types.metadata_of(&**declaring))
                .and_then(|markup| markup.this())
                .ok_or_else(|| unsupported(node, format!("{name}: the instance type of the declaration is not known")))?;
            parameters.push(this);
        }
        for handle in &method.parameter_handles {
            let handle = handle.ok_or_else(|| unsupported(node, format!("{name}: a parameter without a Rust type")))?;
            parameters.push(handle.id());
        }
        if parameters.len() != arguments.len() {
            return Err(unsupported(node, format!("{name}: {} arguments for {} parameters", arguments.len(), parameters.len())));
        }
        let mut texts = Vec::with_capacity(arguments.len());
        for (index, (argument, parameter)) in arguments.iter().zip(&parameters).enumerate() {
            if index == 0 && !method.is_static {
                if let Some(receiver) = self.receiver(argument, *parameter) {
                    texts.push(receiver);
                    continue;
                }
            }
            let text = match self.coerce(argument, *parameter) {
                Some(text) => text,
                None => self.instance_argument(node, &method, index, argument, *parameter).ok_or_else(|| {
                    let reason = match self.refused_literal(argument, *parameter) {
                        Some(refused) => format!(": {refused}"),
                        None => " cannot be stated as the declared type".to_string(),
                    };
                    unsupported(node, format!("{name}: argument {index}{reason}"))
                })?,
            };
            // The instance is passed by reference: a local of exactly the declared type as it is.
            let is_instance = index == 0 && !method.is_static;
            texts.push(match (is_instance, text.strip_suffix(".clone()")) {
                // Already a borrow of the instance.
                (true, _) if text.starts_with("rt::instance(") => text,
                (true, Some(local)) if local == argument.expr => format!("&{local}"),
                (true, _) if text == argument.expr => format!("&{text}"),
                (true, _) => borrowed(&text),
                (false, _) => text,
            });
        }
        Ok((format!("{owner}::{}", emit.function), texts, emit.fallible))
    }

    /// `if (root is StyledElement s) NameScope.SetNameScope(s, scope); scope.Complete();`.
    fn root_object_scope(&mut self, node: &Rc<dyn IXamlAstNode>, target: &Typed<'a>) -> EmitResult<()> {
        // Only styled roots attach the scope; plain roots complete it too.
        let styled = match target.kind {
            Kind::Class(class) => self.types.is_styled_element(class),
            Kind::Exact { .. } => false,
            _ => return Err(unsupported(node, "the root object is not an object")),
        };
        let root = match styled {
            true => format!("::core::option::Option::Some(&{})", target.expr),
            false => "::core::option::Option::None".to_string(),
        };
        self.uses_name_scope = true;
        self.line(format!(
            "rt::complete_root_name_scope({root}, name_scope.as_ref(), {}, {})?;",
            node.line(),
            node.position()
        ));
        Ok(())
    }

    /// `context.FerroNameScope.Register(name, target)` with a name from text.
    fn name_scope_registration(
        &mut self,
        node: &Rc<dyn IXamlAstNode>,
        registration: &Rc<FerroNameScopeRegistrationXamlIlNode>,
        target: &Typed<'a>,
    ) -> EmitResult<()> {
        if !matches!(target.kind, Kind::Class(_) | Kind::Exact { .. }) {
            return Err(unsupported(node, "the target is not an object"));
        }
        let name = registration
            .name()
            .cast::<XamlAstTextNode>()
            .ok_or_else(|| unsupported(node, "a name that is not text"))?
            .text();
        self.uses_name_scope = true;
        let literal = rust_string_literal(&name);
        // The name of a styled element, set just before (`Name`, or `x:Name` that sets it): the
        // two statements are one call of the shared helper, which sets it and registers it.
        let set_name = format!(
            "    {}.set_direct_value(::ferroui_base::StyledElement::name_property(), \
             ::core::option::Option::Some(::std::string::String::from({literal})));",
            target.expr
        );
        if self.shares_element_statements(target) && self.lines.last() == Some(&set_name) {
            self.lines.pop();
            self.line(format!(
                "rt::name_element(name_scope.as_ref(), &{0}, &{0}, {literal}, {1}, {2})?;",
                target.expr,
                node.line(),
                node.position()
            ));
            return Ok(());
        }
        self.line(format!(
            "rt::register_name_value(name_scope.as_ref(), {}, ::std::rc::Rc::new(::core::clone::Clone::clone(&{})), {}, {})?;",
            literal,
            target.expr,
            node.line(),
            node.position()
        ));
        Ok(())
    }
}

/// Writes the Rust function that builds the document with the transformed
/// root node `root`: the counterpart of the `Build` method
/// (`Interpreter::build` followed by `Interpreter::populate`).
///
/// ```ignore
/// pub fn <function_name>(
///     service_provider: Option<::std::rc::Rc<dyn ::ferroui_base::metadata::IServiceProvider>>,
/// ) -> Result<::ferroui_base::Ref<RootClass>, ::ferroui_markup_xaml::XamlLoadError>
/// ```
///
/// `namespaces` names the constant (an `rt::XmlNamespaceTable`) that holds
/// the namespace information of the document
/// ([`TransformedDocument::namespaces`](super::transform::TransformedDocument)); the
/// caller writes it. `base_uri` is the base URI of the document.
/// `service_provider` is the parent service provider of the context (the
/// caller passes `XamlIlRuntimeHelpers::create_root_service_provider_v3(..)`,
/// as the run-time loader does). The function refers to the helpers of
/// compiled markup as `rt` (`use ::ferroui_markup_xaml::xaml_il::runtime::compiled as rt;`
/// in the including module). `document_name` goes into the header comment
/// and the position markers. `Err` means the document is not eligible;
/// nothing is written for it.
pub fn emit_document(
    types: &dyn EmitTypes,
    root: &Rc<dyn IXamlAstNode>,
    configuration: &TransformerConfiguration,
    base_uri: Option<&str>,
    namespaces: &str,
    function_name: &str,
    document_name: &str,
) -> Result<String, UnsupportedNode> {
    emit_function(types, root, configuration, base_uri, namespaces, function_name, document_name, &DocumentFunctions::default(), None)
}

/// The full names of the types whose objects are reflection bindings: a path of one of them
/// names its types by text, which the type resolver of the document resolves at run time.
const REFLECTION_BINDING_TYPES: [&str; 2] =
    ["FerroUI.Markup.Xaml.MarkupExtensions.ReflectionBindingExtension", "FerroUI.Data.ReflectionBinding"];

/// The types the reflection-binding paths of the document of `root` name, as the type
/// resolver of a compiled document resolves them at run time (`XamlTypeResolver` of the
/// runtime helpers): the prefix of a name by the namespace declarations in scope at the
/// binding, then the first entry of the prefix with an assembly that declares a type of
/// the name. A path is the text of the first constructor argument of a reflection binding or
/// the text assigned to its `Path`. Only a class of the object model with a public Rust path
/// is kept, as the function that yields it as a cast target; a name that resolves to
/// anything else, or to nothing, is left to the tables of types the resolver falls back to.
/// The types are in the order the paths name them, each once.
pub(crate) fn reflection_path_types(
    types: &dyn EmitTypes,
    configuration: &TransformerConfiguration,
    root: &Rc<dyn IXamlAstNode>,
) -> Vec<PathType> {
    reflection_path_types_by_unit(types, configuration, root, None).0
}

/// The types the reflection-binding paths of `root` name ([`reflection_path_types`]), split by
/// the unit of the theme each path is in (#612, root D): the paths outside every unit, and the
/// paths of each unit by its index. Without `units` every path is outside the units.
///
/// The table of the document carries only the first list and each unit pushes a table with its
/// own, so a unit the application trims takes the classes its paths name with it: a table of
/// the document names its types through functions, and every unit's code reaches it.
pub(crate) fn reflection_path_types_by_unit(
    types: &dyn EmitTypes,
    configuration: &TransformerConfiguration,
    root: &Rc<dyn IXamlAstNode>,
    units: Option<&theme_units::UnitEmission>,
) -> (Vec<PathType>, HashMap<u32, Vec<PathType>>) {
    let reflection_types: Vec<Rc<dyn IXamlType>> =
        REFLECTION_BINDING_TYPES.iter().filter_map(|name| configuration.type_system.find_type(name)).collect();
    if reflection_types.is_empty() {
        return (Vec::new(), HashMap::new());
    }
    let root_scope = root
        .namespace_scope()
        .or_else(|| root.as_value_with_manipulation_node().and_then(|group| group.value().as_node().namespace_scope()));
    let mut paths = ReflectionPaths {
        types,
        configuration,
        reflection_types,
        root_scope,
        scopes: Vec::new(),
        objects: Vec::new(),
        units,
        unit_stack: Vec::new(),
        found: Vec::new(),
        by_unit: HashMap::new(),
    };
    // The collection never fails a document: a node it cannot read is skipped.
    let _ = visit_node(root, &mut paths);
    (paths.found, paths.by_unit)
}

/// The visitor of [`reflection_path_types`]: for every node on the path from the root, the
/// namespace scope it carries and whether it is an object of a reflection binding.
struct ReflectionPaths<'t> {
    types: &'t dyn EmitTypes,
    configuration: &'t TransformerConfiguration,
    reflection_types: Vec<Rc<dyn IXamlType>>,
    root_scope: Option<std::sync::Arc<xamlx::ast::XamlNamespaceScope>>,
    scopes: Vec<Option<std::sync::Arc<xamlx::ast::XamlNamespaceScope>>>,
    objects: Vec<Option<bool>>,
    /// The units of the theme, when the document is partitioned into them, and the unit of each
    /// node on the path from the root (an entry a merge inlined names its unit, its descendants
    /// inherit it).
    units: Option<&'t theme_units::UnitEmission>,
    unit_stack: Vec<Option<u32>>,
    /// The types of the paths outside every unit, and of the paths of each unit.
    found: Vec<PathType>,
    by_unit: HashMap<u32, Vec<PathType>>,
}

impl ReflectionPaths<'_> {
    fn is_reflection_binding(&self, type_: &dyn IXamlType) -> bool {
        self.reflection_types.iter().any(|reflection| reflection.is_assignable_from(type_))
    }

    /// The namespace declarations in scope at `node`.
    fn aliases_at(&self, node: &Rc<dyn IXamlAstNode>) -> HashMap<String, String> {
        node.namespace_scope()
            .or_else(|| self.scopes.iter().rev().find_map(Clone::clone))
            .or_else(|| self.root_scope.clone())
            .map(|scope| scope.aliases().clone())
            .unwrap_or_default()
    }

    /// The unit `node` belongs to: its own, as an entry a merge inlined, or its parent's.
    fn unit_of(&self, node: &Rc<dyn IXamlAstNode>) -> Option<u32> {
        self.units
            .and_then(|units| units.unit_of(node))
            .or_else(|| self.unit_stack.last().copied().flatten())
    }

    /// The types named by the path `text`, resolved with `aliases`, recorded for `unit`.
    fn collect(&mut self, text: &str, aliases: &HashMap<String, String>, unit: Option<u32>) {
        use ferroui_base::data::core::parsers::{BindingExpressionGrammar, Node};
        let Ok((nodes, _)) = BindingExpressionGrammar::parse(text) else {
            return;
        };
        for node in nodes {
            let (prefix, name) = match node {
                Node::AttachedPropertyName { namespace, type_name, .. } => (namespace, type_name),
                Node::Ancestor { namespace, type_name: Some(type_name), .. } => (namespace.unwrap_or_default(), type_name),
                Node::TypeCast { namespace, type_name } => (namespace, type_name),
                _ => continue,
            };
            if let Some(path_type) = self.resolve(aliases, &prefix, &name) {
                let found = match unit {
                    Some(unit) => self.by_unit.entry(unit).or_default(),
                    None => &mut self.found,
                };
                if !found.contains(&path_type) {
                    found.push(path_type);
                }
            }
        }
    }

    /// `prefix:name` as the class it names, through the first entry of the prefix with an
    /// assembly that declares a type of the name.
    fn resolve(&self, aliases: &HashMap<String, String>, prefix: &str, name: &str) -> Option<PathType> {
        let xmlns = aliases.get(prefix)?;
        let resolved = xamlx::transform::NamespaceInfoHelper::try_resolve(self.configuration, Some(xmlns.as_str()))?;
        for info in resolved {
            let assembly = info.assembly_name.clone().or_else(|| info.assembly.as_ref().map(|assembly| assembly.name())).unwrap_or_default();
            if assembly.is_empty() {
                continue;
            }
            let full_name = format!("{}.{name}", info.clr_namespace);
            let found = match &info.assembly {
                Some(declaring) => declaring.find_type(&full_name),
                None => self.configuration.type_system.find_type_in_assembly(&full_name, &assembly),
            };
            let Some(found) = found else {
                continue;
            };
            let path = self.types.class_of(&*found)?.rust_path()?;
            return Some(PathType {
                clr_namespace: info.clr_namespace,
                assembly,
                name: name.to_string(),
                target: format!(
                    "|| ::ferroui_base::data::core::expression_nodes::CastTarget::Class(<{} as ::ferroui_base::StaticType>::TYPE)",
                    absolute(path)
                ),
            });
        }
        None
    }
}

/// The text `node` is: a text node, or a constant of text.
fn text_of(node: &Rc<dyn IXamlAstNode>) -> Option<String> {
    if let Some(text) = node.cast::<XamlAstTextNode>() {
        return Some(text.text());
    }
    match &node.cast::<XamlConstantNode>()?.constant {
        XamlValue::String(text) => Some(text.clone()),
        _ => None,
    }
}

impl IXamlAstVisitor for ReflectionPaths<'_> {
    fn visit(&mut self, node: Rc<dyn IXamlAstNode>) -> XamlResult<Rc<dyn IXamlAstNode>> {
        if let Some(object) = node.cast::<XamlAstNewClrObjectNode>() {
            let created = object.type_.borrow().get_clr_type().ok();
            if created.is_some_and(|created| self.is_reflection_binding(&*created)) {
                let first = object.arguments.borrow().first().and_then(|argument| text_of(&argument.as_node()));
                if let Some(text) = first {
                    let aliases = self.aliases_at(&node);
                    let unit = self.unit_of(&node);
                    self.collect(&text, &aliases, unit);
                }
            }
        } else if let Some(assignment) = node.cast::<XamlPropertyAssignmentNode>() {
            let in_binding = self.objects.iter().rev().find_map(|object| *object) == Some(true)
                || self.is_reflection_binding(&**assignment.property.declaring_type.borrow());
            if in_binding && assignment.property.name() == "Path" {
                let values = assignment.values.borrow().clone();
                for value in values {
                    if let Some(text) = text_of(&value.as_node()) {
                        let aliases = self.aliases_at(&node);
                        let unit = self.unit_of(&node);
                        self.collect(&text, &aliases, unit);
                    }
                }
            }
        }
        Ok(node)
    }

    fn push(&mut self, node: Rc<dyn IXamlAstNode>) {
        let unit = self.unit_of(&node);
        self.unit_stack.push(unit);
        self.scopes.push(node.namespace_scope());
        let object = node.as_value_with_manipulation_node().map(|group| {
            group.value().type_().get_clr_type().is_ok_and(|created| self.is_reflection_binding(&*created))
        });
        self.objects.push(object);
    }

    fn pop(&mut self) {
        self.unit_stack.pop();
        self.scopes.pop();
        self.objects.pop();
    }
}

/// The actual constructed handle of a root, including a plain model reference.
pub(crate) fn root_value_handle_of<'a>(types: &'a dyn EmitTypes, root: &Rc<dyn IXamlAstNode>) -> Option<TypeKey<'a>> {
    let group = root.as_value_with_manipulation_node()?;
    let type_ = group.value().type_().get_clr_type().ok()?;
    match types.class_of(&*type_) {
        Some(class) => class.handle(),
        None => types.metadata_of(&*type_).and_then(|markup| markup.value()),
    }
}

/// The generated functions of the other documents of a group, by the
/// address of their `Build` method: what a call of the method (a style or
/// resource include the group transformers linked) calls.
#[derive(Default)]
pub struct DocumentFunctions<'a> {
    pub(super) backend: super::XamlBackend,
    pub(super) bytecode_image: BytecodeImage,
    builds: HashMap<usize, (String, Option<TypeKey<'a>>)>,
    /// The functions the emitted documents call, in the order of the calls.
    called: std::cell::RefCell<Vec<String>>,
    /// The units of the theme the documents are partitioned into (#568), when they have them.
    units: Option<theme_units::UnitEmission>,
}

impl<'a> DocumentFunctions<'a> {
    /// Records the actual constructed value of another document's Build method.
    pub(crate) fn insert_value(&mut self, build: &Rc<dyn IXamlMethod>, function_name: &str, handle: TypeKey<'a>) {
        self.builds.insert(node_address(build), (function_name.to_string(), Some(handle)));
    }

    fn get(&self, method: &Rc<dyn IXamlMethod>) -> Option<&(String, Option<TypeKey<'a>>)> {
        let found = self.builds.get(&node_address(method))?;
        let mut called = self.called.borrow_mut();
        if !called.contains(&found.0) {
            called.push(found.0.clone());
        }
        Some(found)
    }

    /// The functions the documents emitted so far call.
    pub fn called(&self) -> Vec<String> {
        self.called.borrow().clone()
    }

    /// Partitions the documents emitted from now on into the units `units` (#568).
    pub(crate) fn set_units(&mut self, units: theme_units::UnitEmission) {
        self.units = Some(units);
    }

    /// The units of the documents, if they are partitioned.
    pub(crate) fn units(&self) -> Option<&theme_units::UnitEmission> {
        self.units.as_ref()
    }
}

/// [`emit_document`] for a document of a group: calls of the build methods
/// of the other documents call their functions (`documents`); with
/// `populate` (the class of the root instance, for a document with
/// `x:Class`) the function populates an existing root instead of building
/// one:
///
/// ```ignore
/// pub fn <function_name>(
///     service_provider: Option<::std::rc::Rc<dyn ::ferroui_base::metadata::IServiceProvider>>,
///     root: &::ferroui_base::Ref<RootClass>,
/// ) -> Result<(), ::ferroui_markup_xaml::XamlLoadError>
/// ```
#[allow(clippy::too_many_arguments)]
pub fn emit_function<'a>(
    types: &'a dyn EmitTypes,
    root: &Rc<dyn IXamlAstNode>,
    configuration: &'a TransformerConfiguration,
    base_uri: Option<&str>,
    namespaces: &str,
    function_name: &'a str,
    document_name: &'a str,
    documents: &'a DocumentFunctions<'a>,
    populate: Option<&'a dyn EmitClass>,
) -> Result<String, UnsupportedNode> {
    if context_definition(configuration) != FRAMEWORK_CONTEXT {
        return Err(unsupported(root, "the language does not define the context of the framework language"));
    }
    let base_uri = match base_uri {
        Some(uri) => format!("::core::option::Option::Some({})", rust_string_literal(uri)),
        None => "::core::option::Option::None".to_string(),
    };
    let document_constant = format!("{}_DOCUMENT", function_name.to_uppercase());
    let mut parent_stack = ParentStackNodes { nodes: HashSet::new(), parents: Vec::new() };
    visit_node(root, &mut parent_stack).map_err(|e| failed(root, e))?;
    let group = root
        .as_value_with_manipulation_node()
        .ok_or_else(|| unsupported(root, "the root is not a value with a manipulation"))?;
    let manipulation = group.manipulation().ok_or_else(|| unsupported(root, "the root has no manipulation"))?;
    let root_value = group.value().as_node();
    // The root object, or the root object with its source information (`CreateSourceInfo`).
    let created_by_constructor = root_value.is::<XamlAstNewClrObjectNode>()
        || root_value.as_value_with_manipulation_node().is_some_and(|value| {
            value.value().as_node().is::<XamlAstNewClrObjectNode>()
                && value.manipulation().is_some_and(|m| m.as_node().is::<XamlSourceInfoValueManipulation>())
        });
    if !created_by_constructor {
        return Err(unsupported(&root_value, "the root object is not created with a constructor"));
    }

    // The paths of each unit go into tables of their own (#612, root D).
    let unit_path_types = reflection_path_types_by_unit(types, configuration, root, documents.units());
    let mut emitter = Emitter {
        types,
        configuration,
        document_name,
        lines: Vec::new(),
        local_names: HashMap::new(),
        compiler_locals: HashMap::new(),
        parent_stack_nodes: parent_stack.nodes,
        document: document_constant.clone(),
        uses_context: false,
        uses_name_scope: false,
        assignments: Vec::new(),
        position: std::cell::Cell::new((0, 0)),
        documents,
        function_name,
        deferred_functions: Vec::new(),
        content_functions: Vec::new(),
        additions: Vec::new(),
        local_types: HashMap::new(),
        namespace_aliases: root.namespace_scope().or_else(|| root_value.namespace_scope()).map(|scope| scope.aliases().clone()).unwrap_or_default(),
        root_namespace_aliases: root.namespace_scope().or_else(|| root_value.namespace_scope()).map(|scope| scope.aliases().clone()).unwrap_or_default(),
        namespace_tables: Vec::new(),
        path_types: unit_path_types.0,
        unit_path_types: unit_path_types.1,
        entry_path_types: None,
        time_span_literals: HashMap::new(),
        uri_literals: HashMap::new(),
        culture_literals: HashMap::new(),
        row_paths: theme_rows::RowPaths::of(types),
        deferred_rows: HashMap::new(),
        row_statements: HashMap::new(),
        resolved_calls: Default::default(),
        row_tables: Vec::new(),
        deferred_depth: 0,
        keyed_theme_dictionaries: HashSet::new(),
        load_conditions: Vec::new(),
        theme_styles: theme_styles::StylePool::new(function_name, &document_name.replace('`', "'").replace(['\r', '\n'], " ")),
    };
    // `Build`: the root object, then `Populate` with a context of its own (its name
    // scope field is filled from the parent service provider) whose root object is
    // the root. `Populate` alone acts on the given root.
    let mut created = match populate {
        Some(class) => {
            emitter.line("let root = root.clone();".to_string());
            Typed { expr: "root".to_string(), kind: Kind::Class(class) }
        }
        None => emitter.value(&root_value)?,
    };
    // A plain constructor can be an expression rather than a local. The
    // context, assignments, scope and returned object must all use ONE instance.
    if !is_identifier(&created.expr) {
        let local = emitter.local_named("root");
        emitter.line(format!("let {local} = {};", created.expr));
        created.expr = local;
    }
    let root_type = match created.kind {
        Kind::Class(class) => format!("::ferroui_base::Ref<{}>", absolute(class.rust_path()
            .ok_or_else(|| unsupported(&root_value, "no public Rust path is recorded for the root class"))?)),
        Kind::Exact { id, .. } => types.markup_by_handle(id)
            .filter(|markup| markup.value() == Some(id))
            .and_then(|markup| markup.value_rust_type())
            .ok_or_else(|| unsupported(&root_value, "no exact public Rust value type is recorded for the root"))?,
        _ => return Err(unsupported(&root_value, "the root object is not an object")),
    };
    emitter.line(format!(
        "let context = rt::populate_context(service_provider, &{document_constant}, rt::to_value({}.clone()));",
        created.expr
    ));
    emitter.line("let name_scope = context.name_scope_field();".to_string());
    emitter.manipulation(&manipulation.as_node(), &created)?;
    match populate {
        Some(_) => emitter.line("::core::result::Result::Ok(())".to_string()),
        None => emitter.line(format!("::core::result::Result::Ok({})", created.expr)),
    }

    let mut source = String::new();
    let document_text = document_name.replace('`', "'").replace(['\r', '\n'], " ");
    for table in &emitter.namespace_tables {
        source.push_str(&format!("/// A lexical XML namespace scope used by `{document_text}`.\n"));
        source.push_str(&format!("const {}: rt::XmlNamespaceTable = {};\n\n", table.name, table.source));
    }
    source.push_str(&format!("/// The base URI and the XML namespaces of `{document_text}`.\n"));
    source.push_str(&format!(
        "static {document_constant}: rt::DocumentInfo = rt::DocumentInfo {{ base_uri: {base_uri}, namespaces: {namespaces} }};\n"
    ));
    source.push('\n');
    source.push_str(&format!("/// Generated from `{document_text}`.\n"));
    source.push_str("#[optimize(size)]\n");
    source.push_str(&format!("pub fn {function_name}(\n"));
    source.push_str("    service_provider: ::core::option::Option<::std::rc::Rc<dyn ::ferroui_base::metadata::IServiceProvider>>,\n");
    match populate {
        Some(_) => {
            source.push_str(&format!("    root: &{root_type},\n"));
            source.push_str(") -> ::core::result::Result<(), ::ferroui_markup_xaml::XamlLoadError> {\n");
        }
        None => source.push_str(&format!(
            ") -> ::core::result::Result<{root_type}, ::ferroui_markup_xaml::XamlLoadError> {{\n"
        )),
    }
    let mut local_types = std::mem::take(&mut emitter.local_types);
    local_types.insert("context".to_string(), "::std::rc::Rc<::ferroui_markup_xaml::xaml_il::runtime::XamlIlContext>".to_string());
    local_types.insert(
        "name_scope".to_string(),
        "::core::option::Option<::std::rc::Rc<dyn ::ferroui_base::controls::INameScope>>".to_string(),
    );
    local_types.insert("root".to_string(), root_type.clone());
    local_types.insert(created.expr.clone(), root_type);
    let lines = std::mem::take(&mut emitter.lines);
    let schedule_units = documents.units().is_some() && documents.backend.uses_construction_programs();
    let mut rows = HashMap::new();
    let lines = emitter.apply_row_runs(lines, |name, kind| {
        if schedule_units { rows.insert(name.to_owned(), kind); }
    });
    // The entries of the units of a theme, taken out into the functions of their runs (#568).
    let (lines, unit_runs) = match (documents.units(), types.framework_path(FrameworkType::ResourceDictionary)) {
        (Some(units), Some(dictionary)) => theme_units::extract_runs(
            function_name,
            &document_text,
            lines,
            &local_types,
            &format!("::ferroui_base::Ref<{}>", absolute(&dictionary)),
            units,
            schedule_units.then_some(theme_units::Schedule { image: &documents.bytecode_image, document: &document_constant, rows: &rows }),
        ),
        // Without the units there are no markers, and without the path of the dictionary they
        // are dropped.
        _ => (lines.into_iter().filter(|line| theme_units::unit_marker(line).is_none()).collect(), Vec::new()),
    };
    let calls = emitter.resolved_calls.borrow();
    let whole = if documents.backend.uses_construction_programs() && populate.is_some() {
        construction::document(&lines, &local_types, &calls, &documents.bytecode_image, &document_constant)
    } else { None };
    let (body, parts) = match whole {
        Some(body) => (body, Vec::new()),
        None => split_into_parts_with_backend(function_name, &document_text, &lines, &local_types, documents.backend.uses_construction_programs().then_some((&*calls, &documents.bytecode_image))),
    };
    for line in &body {
        source.push_str(line);
        source.push('\n');
    }
    source.push_str("}\n");
    for part in &parts {
        source.push('\n');
        source.push_str(part);
    }
    for run in &unit_runs {
        source.push('\n');
        source.push_str(run);
    }
    // The row tables, the packed tables of a unit with the pool of the unit (#855).
    let prefix = emitter.function_name.to_uppercase();
    for table in theme_rows::row_tables_in(&prefix, &emitter.row_tables, &emitter.documents.bytecode_image) {
        source.push('\n');
        source.push_str(&table);
    }
    // The tables of control themes and template bindings and the items they share.
    for item in &emitter.theme_styles.items {
        source.push('\n');
        source.push_str(item);
    }
    // The build functions of deferred rows were cleared: their rows build them.
    let deferred = emitter.deferred_functions.iter().filter(|function| !function.is_empty());
    for function in deferred.chain(&emitter.content_functions) {
        source.push('\n');
        source.push_str(function);
    }
    emitter.theme_styles.finish_selector_programs(&mut source, &documents.bytecode_image);
    Ok(source)
}

/// A function body with more top-level statements than this is split into
/// parts ([`split_into_parts`]).
const SPLIT_THRESHOLD: usize = 1024;

/// The largest number of top-level statements of a part of a split function.
const PART_STATEMENTS: usize = 256;

/// A top-level statement of a function body: its lines (the position markers
/// before it included), the local it declares (`let name`) with the type the
/// `let` states, and the identifiers it names outside string literals and
/// comments, in the order they first appear (the order of the parameters of a
/// part, so the output does not depend on hashing).
struct Statement<'a> {
    lines: &'a [String],
    declares: Option<(String, Option<String>)>,
    names: Vec<String>,
}

/// The top-level statements of `lines` (the lines of a function body, each
/// indented by four spaces): a statement ends where its braces are balanced
/// at the end of a line that is not a comment.
fn statements(lines: &[String]) -> Vec<Statement<'_>> {
    let mut statements = Vec::new();
    let mut start = 0;
    let mut depth: i64 = 0;
    for (index, line) in lines.iter().enumerate() {
        let text = line.trim_start();
        if text.starts_with("//") {
            continue;
        }
        depth += brace_balance(text);
        if depth == 0 {
            let lines = &lines[start..=index];
            let declares = lines.iter().map(|line| line.trim_start()).find(|line| !line.starts_with("//")).and_then(declared_local);
            let mut names: Vec<String> = Vec::new();
            for line in lines.iter().map(|line| line.trim_start()).filter(|line| !line.starts_with("//")) {
                for name in identifiers(line) {
                    if !names.contains(&name) {
                        names.push(name);
                    }
                }
            }
            statements.push(Statement { lines, declares, names });
            start = index + 1;
        }
    }
    if start < lines.len() {
        statements.push(Statement { lines: &lines[start..], declares: None, names: Vec::new() });
    }
    statements
}

/// Length (in `char`s) of a Rust character literal starting at `chars[i] == '\''`,
/// or `None` when `'` introduces a lifetime (`'a`, `'static`).
pub(super) fn rust_char_literal_len(chars: &[char], i: usize) -> Option<usize> {
    if chars.get(i) != Some(&'\'') {
        return None;
    }
    match chars.get(i + 1) {
        Some(&'\\') => match chars.get(i + 2) {
            Some(&'u') if chars.get(i + 3) == Some(&'{') => {
                let mut j = i + 4;
                while j < chars.len() && (chars[j].is_ascii_hexdigit() || chars[j] == '_') {
                    j += 1;
                }
                if j > i + 4 && chars.get(j) == Some(&'}') && chars.get(j + 1) == Some(&'\'') {
                    Some(j + 2 - i)
                } else {
                    None
                }
            }
            Some(&'x') => {
                if chars.get(i + 3).is_some_and(char::is_ascii_hexdigit)
                    && chars.get(i + 4).is_some_and(char::is_ascii_hexdigit)
                    && chars.get(i + 5) == Some(&'\'')
                {
                    Some(6)
                } else {
                    None
                }
            }
            Some(_) if chars.get(i + 3) == Some(&'\'') => Some(4),
            _ => None,
        },
        Some(&c) if c != '\'' && c != '\n' && c != '\r' && chars.get(i + 2) == Some(&'\'') => Some(3),
        _ => None,
    }
}

/// The opening braces of a line of Rust minus its closing braces, outside
/// string and character literals.
fn brace_balance(text: &str) -> i64 {
    let chars: Vec<char> = text.chars().collect();
    let mut balance = 0;
    let mut in_string = false;
    let mut escaped = false;
    let mut i = 0;
    while i < chars.len() {
        let character = chars[i];
        if in_string {
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == '"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if character == '\'' {
            if let Some(len) = rust_char_literal_len(&chars, i) {
                i += len;
                continue;
            }
        }
        match character {
            '"' => in_string = true,
            '{' => balance += 1,
            '}' => balance -= 1,
            _ => {}
        }
        i += 1;
    }
    balance
}

#[cfg(test)]
pub(crate) fn brace_balance_for_test(text: &str) -> i64 {
    brace_balance(text)
}

#[cfg(test)]
pub(crate) fn without_strings_for_test(text: &str) -> String {
    theme_styles::without_strings(text)
}

/// `let name = ..` or `let name: Type = ..`: the name, and the type if the
/// `let` states it.
fn declared_local(text: &str) -> Option<(String, Option<String>)> {
    let rest = text.strip_prefix("let ")?;
    let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(rest.len());
    let (name, rest) = rest.split_at(end);
    if !is_identifier(name) {
        return None;
    }
    let stated = rest.strip_prefix(": ").and_then(|rest| rest.split_once(" = ")).map(|(type_, _)| type_.to_string());
    Some((name.to_string(), stated))
}

/// The identifiers a line of Rust names as locals: words outside string
/// and character literals that are not a segment of a path or a field or
/// method name (preceded by `::` or `.`).
fn identifiers(text: &str) -> Vec<String> {
    let mut chars: Vec<char> = text.chars().collect();
    chars.push(' ');
    let mut found = Vec::new();
    let mut in_string = false;
    let mut escaped = false;
    let mut word = String::new();
    let mut before_word = ' ';
    let mut previous = ' ';
    let mut i = 0;
    while i < chars.len() {
        let character = chars[i];
        if in_string {
            match character {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => in_string = false,
                _ => {}
            }
            previous = character;
            i += 1;
            continue;
        }
        if character == '\'' {
            if let Some(len) = rust_char_literal_len(&chars, i) {
                if !word.is_empty() && before_word != ':' && before_word != '.' && before_word != '\'' {
                    found.push(std::mem::take(&mut word));
                }
                word.clear();
                previous = '\'';
                i += len;
                continue;
            }
        }
        if character.is_ascii_alphanumeric() || character == '_' {
            if word.is_empty() {
                before_word = previous;
            }
            word.push(character);
        } else {
            if !word.is_empty() && before_word != ':' && before_word != '.' && before_word != '\'' {
                found.push(std::mem::take(&mut word));
            }
            word.clear();
            if character == '"' {
                in_string = true;
            }
        }
        previous = character;
        i += 1;
    }
    found
}

/// The body of a function (`lines`) with more than [`SPLIT_THRESHOLD`]
/// top-level statements split into parts of at most [`PART_STATEMENTS`]:
/// each part is a function `<function_name>_part_<n>` of its own, called
/// where its statements were, with the locals of the body it uses passed
/// to it (cloned handles). The statements run in the same order and fail
/// with the same errors; only what is a local of which function changes.
/// A statement stays in the body when it names a local whose Rust type is
/// not known (`local_types`, or stated by its `let`); a part never declares
/// a local that a later statement uses. Returns the body and the parts.
#[cfg(test)]
fn split_into_parts(
    function_name: &str,
    document_text: &str,
    lines: &[String],
    local_types: &HashMap<String, String>,
) -> (Vec<String>, Vec<String>) {
    split_into_parts_with_backend(function_name, document_text, lines, local_types, None)
}

fn split_into_parts_with_backend(
    function_name: &str,
    document_text: &str,
    lines: &[String],
    local_types: &HashMap<String, String>,
    calls: Option<(&construction::Calls, &BytecodeImage)>,
) -> (Vec<String>, Vec<String>) {
    let statements = statements(lines);
    if statements.len() <= SPLIT_THRESHOLD {
        return (calls.map_or_else(|| lines.to_vec(), |(calls, image)| construction::lower(lines, local_types, calls, "", image)), Vec::new());
    }
    // The last statement that names each local declared at the top level.
    let mut last_use: HashMap<&str, usize> = HashMap::new();
    for (index, statement) in statements.iter().enumerate() {
        for name in &statement.names {
            last_use.insert(name.as_str(), index);
        }
    }
    let mut types: HashMap<String, String> = local_types.clone();
    let mut declared: HashSet<String> = ["context", "name_scope", "root"].iter().map(|name| name.to_string()).collect();
    let mut body = Vec::new();
    let mut parts = Vec::new();
    let mut index = 0;
    // The last statement (the result) always stays in the body.
    let end = statements.len() - 1;
    while index < end {
        // The longest run from `index` that declares nothing used after it and names only
        // locals of known type.
        let mut best = None;
        let mut escapes = 0;
        let mut captured: Vec<String> = Vec::new();
        let mut run_captured: Vec<String> = Vec::new();
        let mut inner: HashSet<&str> = HashSet::new();
        for last in index..end.min(index + PART_STATEMENTS) {
            let statement = &statements[last];
            let mut capturable = true;
            for name in &statement.names {
                if inner.contains(name.as_str()) || !declared.contains(name) {
                    continue;
                }
                match types.contains_key(name) {
                    true if !captured.contains(name) => captured.push(name.clone()),
                    true => {}
                    false => capturable = false,
                }
            }
            if !capturable {
                break;
            }
            if let Some((name, _)) = &statement.declares {
                inner.insert(name.as_str());
                escapes = escapes.max(last_use.get(name.as_str()).copied().unwrap_or(last));
            }
            if escapes <= last {
                best = Some(last);
                run_captured = captured.clone();
            }
        }
        let Some(last) = best.filter(|last| last - index + 1 >= PART_STATEMENTS / 4) else {
            let statement = &statements[index];
            if let Some((name, stated)) = &statement.declares {
                declared.insert(name.clone());
                if let Some(stated) = stated {
                    types.insert(name.clone(), stated.clone());
                }
            }
            body.extend(statement.lines.iter().cloned());
            index += 1;
            continue;
        };
        let part_name = format!("{function_name}_part_{}", parts.len());
        let mut part = String::new();
        part.push_str(&format!("/// Part {} of `{function_name}` (`{document_text}`).\n", parts.len()));
        part.push_str("#[optimize(size)]\n");
        part.push_str(&format!("fn {part_name}(\n"));
        for name in &run_captured {
            part.push_str(&format!("    {name}: {},\n", types[name]));
        }
        part.push_str(") -> ::core::result::Result<(), ::ferroui_markup_xaml::XamlLoadError> {\n");
        let part_lines = statements[index..=last].iter().flat_map(|s| s.lines.iter().cloned()).collect::<Vec<_>>();
        let part_lines = if let Some((calls, image)) = calls { construction::lower(&part_lines, &types, calls, "", image) } else { part_lines };
        for line in part_lines {
            part.push_str(&line);
            part.push('\n');
        }
        part.push_str("    ::core::result::Result::Ok(())\n");
        part.push_str("}\n");
        let arguments: Vec<String> = run_captured.iter().map(|name| format!("{name}.clone()")).collect();
        body.push(format!("    {part_name}({})?;", arguments.join(", ")));
        parts.push(part);
        index = last + 1;
    }
    body.extend(statements[end..].iter().flat_map(|statement| statement.lines.iter().cloned()));
    let body = if let Some((calls, image)) = calls { construction::lower(&body, &types, calls, "", image) } else { body };
    (body, parts)
}

#[cfg(test)]
mod tests {
    #[cfg(feature = "loader")]
    #[test]
    fn relative_font_keeps_the_document_base_uri_in_the_setter_import() {
        use crate::rust_emitter::{compile_documents_with, with_xaml_backend, EmitterHost, TransformOptions};
        use crate::rust_emitter::XamlBackend;
        ferroui_markup_xaml::register_types();
        let host = EmitterHost::runtime(&[]).unwrap();
        let xaml = r#"<TextBlock xmlns="https://github.com/ferroui" FontFamily="/Assets/Fonts/font.ttf#Example" />"#;
        let emit = |backend| {
            let options = TransformOptions::default();
            with_xaml_backend(backend, &Default::default(), || {
                compile_documents_with(&host, &[("Views/font.xaml", xaml)], Some("ferres://Example/"), &options)
            })
            .pop().unwrap().source.unwrap()
        };
        assert!(emit(XamlBackend::Native).contains("FontFamily::__markup_new_1(context.base_uri()"));
        let typed = emit(XamlBackend::Bytecode);
        assert!(typed.contains("FontFamily::__markup_new_1(args.context()?.base_uri()"));
        assert!(typed.contains("/Assets/Fonts/font.ttf#Example"));
    }

    #[cfg(feature = "loader")]
    #[test]
    fn converted_image_uses_document_context_checked_cast_and_original_setter() {
        use crate::rust_emitter::{compile_documents_with, with_xaml_backend, EmitterHost, TransformOptions};
        use crate::rust_emitter::XamlBackend;
        ferroui_markup_xaml::register_types();
        let host = EmitterHost::runtime(&[]).unwrap();
        let source = r#"<Image xmlns="https://github.com/ferroui" Source="/Assets/example.png" />"#;
        let emit = |backend| {
            let options = TransformOptions::default();
            with_xaml_backend(backend, &Default::default(), || {
                compile_documents_with(&host, &[("image.xaml", source)], Some("ferres://Example/"), &options)
            })
            .pop().unwrap().source.unwrap()
        };
        let native = emit(XamlBackend::Native);
        assert!(native.contains("rt::type_descriptor_context(&context)"));
        assert!(native.contains("rt::cast_checked("));
        let typed = emit(XamlBackend::Bytecode);
        assert!(typed.contains("rt::type_descriptor_context(args.context()?)"));
        assert!(typed.contains("rt::cast_checked(value,"));
        assert!(typed.contains("rt::exact(value, \"FerroUI.Controls.Image.set_Source\", 0, line, column)?"));
        assert!(!typed.lines().any(|line| line.trim_start().starts_with("let cast_")));
    }

    #[cfg(feature = "loader")]
    #[test]
    fn resource_capacity_retains_the_result_of_the_resolved_resource_access() {
        use crate::rust_emitter::{compile_documents_with, with_xaml_backend, EmitterHost, TransformOptions};
        use crate::rust_emitter::XamlBackend;
        ferroui_markup_xaml::register_types();
        let host = EmitterHost::runtime(&[]).unwrap();
        for (root, property) in [("ResourceDictionary", None), ("Border", Some("Border.Resources"))] {
            let entries = r#"<x:String x:Key="one">One</x:String><x:String x:Key="two">Two</x:String>"#;
            let entries = property.map_or_else(|| entries.to_owned(), |p| format!("<{p}>{entries}</{p}>"));
            let text = format!(r#"<{root} xmlns="https://github.com/ferroui" xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml">{entries}</{root}>"#);
            let emit = |backend| {
                let options = TransformOptions::default();
                with_xaml_backend(backend, &Default::default(), || {
                    compile_documents_with(&host, &[("capacity.xaml", &text)], Some("ferres://Example/"), &options)
                })
                .pop().unwrap().source.unwrap()
            };
            let native = emit(XamlBackend::Native);
            assert!(native.contains("wrapping_add(2_i32)"));
            let compiled = emit(XamlBackend::Bytecode);
            let adapter = compiled.lines().find(|line| line.contains("wrapping_add(additional)")).unwrap();
            assert!(adapter.contains("rt::ConstructionImport::Call("));
            assert!(adapter.contains("rt::is_instance(&resources,"));
            assert!(adapter.contains("ResourceDictionary.get_Count\", 0, args.line, args.column"));
            assert!(adapter.contains("ResourceDictionary.EnsureCapacity\", 0, args.line, args.column"));
            assert!(adapter.contains("Box::new(resources)"));
            if property.is_some() {
                assert!(adapter.contains("StyledElement::__markup_get_Resources(receiver.upcast_ref"));
            } else {
                assert!(adapter.contains("rt::to_value(receiver.clone())"));
            }
        }
    }

    #[cfg(feature = "loader")]
    #[test]
    fn proven_default_template_binding_skips_only_its_nonnull_binding_choice() {
        use crate::rust_emitter::{compile_documents_with, with_xaml_backend, EmitterHost, TransformOptions};
        use crate::rust_emitter::XamlBackend;
        ferroui_markup_xaml::register_types();
        let host = EmitterHost::runtime(&[]).unwrap();
        let emit = |binding: &str, backend| {
            let text = format!(r#"<ControlTemplate xmlns="https://github.com/ferroui" TargetType="Button">
                <ContentPresenter Content="{{TemplateBinding {binding}}}" />
            </ControlTemplate>"#);
            let options = TransformOptions::default();
            with_xaml_backend(backend, &Default::default(), || {
                compile_documents_with(&host, &[("template.xaml", &text)], Some("ferres://Example/"), &options)
            })
            .pop().unwrap().source.unwrap()
        };
        let native = super::theme_styles::with_resolved_template_bindings(false, || emit("Content", XamlBackend::Native));
        assert!(native.contains("__markup_ProvideValue_0"));
        assert!(native.contains(".is_some()"));
        // Written as the binding it always is (#854).
        let resolved = emit("Content", XamlBackend::Native);
        assert!(resolved.contains("rt::bind_template_binding("));
        assert!(!resolved.contains("__markup_ProvideValue_0"));
        let optimized = emit("Content", XamlBackend::Bytecode);
        assert!(!optimized.contains("__markup_ProvideValue_0"));
        assert!(!optimized.contains("::markup::TemplateBinding"));
        assert!(!optimized.contains(" = rt::to_value(provided_"));
        let configured = emit("Content, Mode=TwoWay", XamlBackend::Bytecode);
        assert!(configured.contains("__markup_ProvideValue_0"));
        assert!(configured.contains("rt::ConstructionImport::MoveToMarkup("));
        assert!(configured.contains("rt::TypedSetterChoice {"));
    }

    use super::*;

    #[test]
    fn a_binding_nobody_else_names_is_described_in_the_binding_it_provides() {
        const EXTENSION: &str = COMPILED_BINDING_EXTENSION;
        let provide = |local: &str| {
            format!(
                "    let provided_{local} = {EXTENSION}::__markup_ProvideValue_0(&{local}, \
                 ::core::option::Option::Some(rt::service_provider(&context)));"
            )
        };
        let set = |local: &str, member: &str, value: &str| {
            format!("    {COMPILED_BINDING}::__markup_set_{member}(&rt::cast(::core::clone::Clone::clone(&{local}), 56, 26)?, {value});")
        };
        let property = "    context.set_target_property(rt::multi_binding_bindings_property());".to_string();
        let clear = format!("    {CLEAR_TARGET_PROPERTY}");
        let body = |more: &[String]| {
            let mut lines = vec![
                format!("    let a = {EXTENSION}::__markup_new_0();"),
                "    // Theme.xaml(56,26) a".to_string(),
                "    let path_0 = {".to_string(),
                "        builder.build()".to_string(),
                "    };".to_string(),
                set("a", "Path", "::core::option::Option::Some(path_0.clone())"),
                set("a", "Mode", "::ferroui_base::data::BindingMode::OneWay"),
                property.clone(),
                provide("a"),
                clear.clone(),
                "    bindings.add(provided_a.clone());".to_string(),
                format!("    let b = {EXTENSION}::__markup_new_1(path_1.clone());"),
                provide("b"),
            ];
            lines.extend_from_slice(more);
            lines
        };
        let described = described_bindings(body(&[]));
        assert_eq!(described, [
            "    let a = ::ferroui_base::data::CompiledBinding::__markup_new_0();",
            "    // Theme.xaml(56,26) a",
            "    let path_0 = {",
            "        builder.build()",
            "    };",
            "    ::ferroui_base::data::CompiledBinding::__markup_set_Path(&a, ::core::option::Option::Some(path_0.clone()));",
            "    ::ferroui_base::data::CompiledBinding::__markup_set_Mode(&a, ::ferroui_base::data::BindingMode::OneWay);",
            "    let provided_a = rt::provided_binding(&context, &a);",
            "    bindings.add(provided_a.clone());",
            "    let b = ::ferroui_base::data::CompiledBinding::__markup_new_1(path_1.clone());",
            "    let provided_b = rt::provided_binding(&context, &b);",
        ]);
        // Somebody else has the extension, or it is asked twice: its statements stay, those of the other binding do not.
        for other in ["    context.push_parent(rt::to_value(a.clone()));".to_string(), provide("a"), set("a", "Delay", "3_i32")] {
            let lines = body(&[other.clone()]);
            let kept = described_bindings(lines.clone());
            assert_eq!(kept[..11], lines[..11], "{other}");
            assert_eq!(kept[12], "    let provided_b = rt::provided_binding(&context, &b);");
        }
        // The property is cleared without having been set here.
        let mut lines = body(&[]);
        lines.remove(7);
        assert_eq!(described_bindings(lines.clone())[..10], lines[..10]);
    }

    #[test]
    fn class_names_become_local_names() {
        assert_eq!(snake_case("Border"), "border");
        assert_eq!(snake_case("StackPanel"), "stack_panel");
        assert_eq!(snake_case("UIElement"), "ui_element");
        assert_eq!(snake_case("FerroList`1"), "ferro_list_1");
    }

    #[test]
    fn numbers_are_typed_literals() {
        assert_eq!(f64_literal(100.0), "100.0_f64");
        assert_eq!(f64_literal(-0.5), "-0.5_f64");
        assert_eq!(f64_literal(1e300), "1e300_f64");
        assert_eq!(f64_literal(f64::NAN), "::core::primitive::f64::NAN");
        assert_eq!(f64_literal(f64::INFINITY), "::core::primitive::f64::INFINITY");
        assert_eq!(f64_literal(f64::NEG_INFINITY), "::core::primitive::f64::NEG_INFINITY");
        assert_eq!(f32_literal(0.25), "0.25_f32");
        assert_eq!(f32_literal(f32::NEG_INFINITY), "::core::primitive::f32::NEG_INFINITY");
    }

    fn body(statements: &[String]) -> Vec<String> {
        statements.iter().flat_map(|statement| statement.lines().map(|line| format!("    {line}")).collect::<Vec<_>>()).collect()
    }

    fn known_types() -> HashMap<String, String> {
        HashMap::from([
            ("context".to_string(), "Context".to_string()),
            ("dictionary_0".to_string(), "Dictionary".to_string()),
        ])
    }

    #[test]
    fn a_small_body_is_not_split() {
        let lines = body(&["let dictionary_0 = Dictionary::new();".to_string(), "Ok(())".to_string()]);
        let (split, parts) = split_into_parts("build_x", "x.xaml", &lines, &known_types());
        assert_eq!(split, lines);
        assert!(parts.is_empty());
    }

    #[test]
    fn a_large_body_is_split_into_parts_in_order() {
        let mut statements = vec!["let dictionary_0 = Dictionary::new();".to_string()];
        for index in 0..SPLIT_THRESHOLD {
            statements.push(format!("// x.xaml({index},1) Content (resource)\nlet deferred_{index} = rt::defer(&context, {index})?;"));
            statements.push(format!("add(&dictionary_0, \"{{key {index}}}\", deferred_{index}.clone());"));
        }
        statements.push("::core::result::Result::Ok(dictionary_0)".to_string());
        let lines = body(&statements);
        let (split, parts) = split_into_parts("build_x", "x.xaml", &lines, &known_types());
        assert_eq!(parts.len(), (2 * SPLIT_THRESHOLD).div_ceil(PART_STATEMENTS));
        assert_eq!(split.first().map(String::as_str), Some("    let dictionary_0 = Dictionary::new();"));
        assert_eq!(split.last().map(String::as_str), Some("    ::core::result::Result::Ok(dictionary_0)"));
        for (index, call) in split[1..split.len() - 1].iter().enumerate() {
            assert_eq!(call, &format!("    build_x_part_{index}(context.clone(), dictionary_0.clone())?;"));
        }
        assert!(parts[0].starts_with("/// Part 0 of `build_x` (`x.xaml`).\n#[optimize(size)]\nfn build_x_part_0(\n    context: Context,\n    dictionary_0: Dictionary,\n)"));
        // Every statement is in exactly one part, in the order of the body; a declaration and its use stay together.
        let joined: String = parts.concat();
        let mut position = 0;
        for line in &lines[1..lines.len() - 1] {
            position += joined[position..].find(line.as_str()).expect("the statement is in a part");
        }
        for part in &parts {
            assert_eq!(part.matches("let deferred_").count(), part.matches("add(&dictionary_0").count());
        }
    }

    #[test]
    fn a_coalesced_namespace_guard_survives_split_function_calls() {
        let mut operations = vec![
            "let namespace_scope_0 = rt::push_namespace_scope(&context, TABLE);".to_string(),
        ];
        for index in 0..=SPLIT_THRESHOLD {
            operations.push(format!("touch(&context, {index});"));
        }
        operations.push("::core::mem::drop(namespace_scope_0);".to_string());
        operations.push("Ok(())".to_string());
        let (split, parts) = split_into_parts("build_x", "x.xaml", &body(&operations), &known_types());
        assert!(!parts.is_empty());
        assert!(split.first().unwrap().contains("let namespace_scope_0"));
        assert!(split[split.len() - 2].contains("drop(namespace_scope_0)"));
        assert!(parts.iter().all(|part| !part.contains("namespace_scope_0")));
        assert_eq!(split.join("\n").matches("touch(&context,").count()
            + parts.concat().matches("touch(&context,").count(), SPLIT_THRESHOLD + 1);
    }

    #[test]
    fn a_statement_that_names_a_local_of_unknown_type_stays_in_the_body() {
        let mut statements = vec!["let value_0 = make();".to_string()];
        for index in 0..=SPLIT_THRESHOLD {
            statements.push(format!("use_value(&value_0, {index});"));
        }
        statements.push("Ok(())".to_string());
        let lines = body(&statements);
        let (split, parts) = split_into_parts("build_x", "x.xaml", &lines, &known_types());
        assert!(parts.is_empty());
        assert_eq!(split, lines);
    }

    #[test]
    fn a_local_used_after_a_run_is_declared_in_the_body() {
        // `let late` is used by the last statement: no part may declare it.
        let mut statements = vec!["let late = Dictionary::new();".to_string()];
        for index in 0..=SPLIT_THRESHOLD {
            statements.push(format!("touch(&context, {index});"));
        }
        statements.push("Ok(late)".to_string());
        let lines = body(&statements);
        let (split, parts) = split_into_parts("build_x", "x.xaml", &lines, &known_types());
        assert!(!parts.is_empty());
        assert_eq!(split.first().map(String::as_str), Some("    let late = Dictionary::new();"));
        assert!(parts.iter().all(|part| !part.contains("let late")));
    }

    #[test]
    fn the_parameters_of_a_part_follow_the_order_the_locals_first_appear() {
        // Each statement names both captured locals; hashing must not decide their order.
        for (first, second) in [("dictionary_0", "context"), ("context", "dictionary_0")] {
            let mut statements = vec!["let dictionary_0 = Dictionary::new();".to_string()];
            for index in 0..=SPLIT_THRESHOLD {
                statements.push(format!("touch(&{first}, &{second}, {index});"));
            }
            statements.push("Ok(dictionary_0)".to_string());
            let lines = body(&statements);
            let (_, parts) = split_into_parts("build_x", "x.xaml", &lines, &known_types());
            assert!(!parts.is_empty());
            let expected = format!("fn build_x_part_0(\n    {first}: ");
            assert!(parts[0].contains(&expected), "{}", parts[0]);
            let second_parameter = format!("    {second}: ");
            assert!(parts[0].find(&expected).unwrap() < parts[0].find(&second_parameter).unwrap());
        }
    }

    #[test]
    fn identifiers_skip_strings_paths_fields_and_labels() {
        assert_eq!(
            identifiers("let a = ::x::b(&c.d, \"e \\\" f\", 'g: { h });"),
            vec!["let", "a", "c", "h"]
        );
        assert_eq!(brace_balance("if a { \"}\" "), 1);
        assert_eq!(declared_local("let value_0: ::x::T = f();"), Some(("value_0".to_string(), Some("::x::T".to_string()))));
    }

    /// #568: the statements every styled element of a template repeats (the intermediate root,
    /// the parent stack, the end of the initialisation, the name), a `{CompiledBinding}` bound
    /// to a property and the value of a `{StaticResource}` are calls of the shared helpers of
    /// `rt` in the native output; the construction programs of the bytecode backend keep the
    /// statements they encode.
    #[cfg(feature = "loader")]
    #[test]
    fn styled_elements_of_a_template_share_their_repeated_statements() {
        use crate::rust_emitter::XamlBackend;
        use crate::rust_emitter::{compile_documents_with, with_xaml_backend, EmitterHost, TransformOptions};
        ferroui_markup_xaml::register_types();
        let host = EmitterHost::runtime(&[]).unwrap();
        let xaml = r#"<ControlTemplate xmlns="https://github.com/ferroui"
                xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml" TargetType="Button">
            <StackPanel x:Name="PART_Root">
                <Border Width="{CompiledBinding $parent[Button].Width}" />
                <TextBlock Name="PART_Text" Background="{DynamicResource ExampleBrush}" />
                <TextBlock Text="plain" Foreground="{StaticResource ExampleBrush}" />
                <Border />
            </StackPanel>
        </ControlTemplate>"#;
        let emit = |backend| {
            let options = TransformOptions::default();
            with_xaml_backend(backend, &Default::default(), || {
                compile_documents_with(&host, &[("template.xaml", xaml)], Some("ferres://Example/"), &options)
            })
            .pop()
            .unwrap()
            .source
            .unwrap()
        };
        let native = emit(XamlBackend::Native);
        for shared in [
            "rt::set_intermediate_root(&context, &stack_panel_0);",
            "rt::push_parent(&context, &stack_panel_0);",
            "rt::name_element(name_scope.as_ref(), &stack_panel_0, &stack_panel_0, \"PART_Root\", ",
            "rt::name_element(name_scope.as_ref(), &text_block_0, &text_block_0, \"PART_Text\", ",
            "rt::pop_parent_end_init(&context, &stack_panel_0, ",
            "rt::end_init(&border_1, ",
            "rt::bind_compiled_binding(&context, border_0.upcast_ref::<::ferroui_base::FerroObject>(), ",
            "rt::static_resource_value(&context, ",
            "_property(), \"ExampleBrush\", ",
        ] {
            assert!(native.contains(shared), "{shared} in\n{native}");
        }
        // The control template itself is no styled element: only its content shares them.
        let content = native.split("fn build_template_xaml_deferred_0(").nth(1).expect("the content of the template");
        for inline in [
            "context.set_intermediate_root_object(",
            "push_parent(rt::to_value(",
            "context.pop_parent();",
            "try_end_init()",
            "rt::register_name_value(",
            "StyledElement::name_property()",
            "CompiledBindingExtension::__markup_ProvideValue_0",
            "StaticResourceExtension::__markup_new_1(",
        ] {
            assert!(!content.contains(inline), "{inline} in\n{content}");
        }
        let typed = emit(XamlBackend::Bytecode);
        let helpers = [
            "rt::set_intermediate_root(",
            "rt::push_parent(",
            "rt::name_element(",
            "rt::pop_parent_end_init(",
            "rt::end_init(",
            "rt::bind_compiled_binding(",
            "rt::static_resource_value(",
        ];
        for shared in helpers {
            assert!(!typed.contains(shared), "{shared} in\n{typed}");
        }
    }
}
