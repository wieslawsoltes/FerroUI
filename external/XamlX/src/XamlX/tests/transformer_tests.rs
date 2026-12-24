//! AST level tests of the transformers, run on the fake type system. They cover the behavior
//! the upstream suite verifies by running the generated code (type and property resolution,
//! intrinsics, converters, content properties, diagnostics).

use std::rc::Rc;

use crate::ast::*;
use crate::diagnostics::{throw_exception_if_any_error, XamlDiagnosticSeverity};
use crate::exceptions::XamlError;

use super::helpers::dump;
use super::test_xaml_language::{TestHost, TestHostOptions};
use super::whitespace_tests::{assignments, property_values};

const X: &str = "xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml'";

fn root(xaml: &str) -> Rc<dyn IXamlAstNode> {
    TestHost::new().transform_root(xaml)
}

fn root_type_name(node: &Rc<dyn IXamlAstNode>) -> String {
    node.cast::<dyn IXamlAstValueNode>()
        .expect("value node")
        .type_()
        .get_clr_type()
        .expect("clr type")
        .full_name()
}

/// The dump of the single value assigned to `property`.
fn assigned(node: &Rc<dyn IXamlAstNode>, property: &str) -> String {
    let values = property_values(node, property);
    assert_eq!(values.len(), 1, "{}", dump(node));
    dump(&values[0].as_node())
}

fn intrinsics(attributes: &str) -> Rc<dyn IXamlAstNode> {
    root(&format!(
        "<IntrinsicsTestsClass xmlns='test' {X} {attributes}/>"
    ))
}

#[test]
fn types_are_resolved_through_xmlns_definitions_and_clr_namespaces() {
    for xmlns in [
        "test",
        "clr-namespace:XamlParserTests",
        "clr-namespace:XamlParserTests;assembly=XamlParserTests",
        "using:XamlParserTests",
    ] {
        let node = root(&format!("<Control xmlns='{xmlns}'/>"));
        assert_eq!(
            dump(&node),
            "(Constructable clr!!XamlParserTests.Control args=[] children=[])"
        );
    }

    // The System namespace is reachable through the XAML namespace
    let node = root(&format!(
        "<ContentControl xmlns='test' {X}><x:String>abc</x:String></ContentControl>"
    ));
    assert_eq!(
        assigned(&node, "Content"),
        "(Text \"abc\" preserve=false type=clr!!System.String)"
    );
}

/// A host where the XML namespace `shared` maps to a namespace in each of two assemblies, and
/// both have a class `Widget`.
fn host_with_a_shared_name(setup: impl FnOnce(&mut crate::transform::XamlLanguageTypeMappings)) -> TestHost {
    let options = TestHostOptions { errors_are_fatal: false, custom_value_converter: None };
    TestHost::with_setup(options, |ts, mappings| {
        let attribute = ts.get("XamlParserTests.XmlnsDefinitionAttribute");
        for namespace in ["First", "Second"] {
            let assembly = ts.define_assembly(namespace);
            assembly.define_class(namespace, "Widget").add_constructor(vec![]);
            assembly.add_attribute(crate::testing::FakeCustomAttribute::new(
                attribute.clone(),
                vec![
                    crate::type_system::XamlValue::String("shared".to_string()),
                    crate::type_system::XamlValue::String(namespace.to_string()),
                ],
            ));
        }
        setup(mappings);
    })
}

#[test]
fn without_the_check_the_first_assembly_takes_a_shared_name_and_nothing_is_said() {
    let host = host_with_a_shared_name(|_| {});
    let node = host.transform_root("<Widget xmlns='shared'/>");
    assert_eq!(root_type_name(&node), "First.Widget");
    assert!(host.errors().is_empty());
}

#[test]
fn a_name_two_namespaces_share_is_an_error_that_names_both_types() {
    let host = host_with_a_shared_name(|mappings| mappings.unambiguous_xml_namespaces.push("shared".to_string()));
    host.transform("<ContentControl xmlns='test' xmlns:s='shared'>\n  <s:Widget/>\n</ContentControl>")
        .expect("non-fatal");
    let errors = host.errors();
    assert_eq!(errors.len(), 1, "{:?}", errors.iter().map(|error| &error.title).collect::<Vec<_>>());
    for part in ["Widget", "shared", "First.Widget (assembly First)", "Second.Widget (assembly Second)"] {
        assert!(errors[0].title.contains(part), "{part} in {}", errors[0].title);
    }
}

#[test]
fn a_prefix_for_one_namespace_settles_a_shared_name() {
    let host = host_with_a_shared_name(|mappings| mappings.unambiguous_xml_namespaces.push("shared".to_string()));
    let node = host.transform_root("<Widget xmlns='using:Second'/>");
    assert_eq!(root_type_name(&node), "Second.Widget");
    assert!(host.errors().is_empty());
}

#[test]
fn a_name_only_one_namespace_has_is_not_ambiguous() {
    let host = host_with_a_shared_name(|mappings| mappings.unambiguous_xml_namespaces.push("test".to_string()));
    let node = host.transform_root("<Control xmlns='test'/>");
    assert_eq!(root_type_name(&node), "XamlParserTests.Control");
    assert!(host.errors().is_empty());
}

/// A host where the XML namespaces `new` and `old` map to one namespace with the class `Renamed`,
/// and `old` keeps the name `Former` for it.
fn host_with_a_renamed_type() -> TestHost {
    let options = TestHostOptions { errors_are_fatal: false, custom_value_converter: None };
    TestHost::with_setup(options, |ts, _| {
        let attribute = ts.get("XamlParserTests.XmlnsDefinitionAttribute");
        let assembly = ts.define_assembly("Library");
        assembly.define_class("Library", "Renamed").add_constructor(vec![]);
        for xmlns in ["new", "old"] {
            assembly.add_attribute(crate::testing::FakeCustomAttribute::new(
                attribute.clone(),
                vec![
                    crate::type_system::XamlValue::String(xmlns.to_string()),
                    crate::type_system::XamlValue::String("Library".to_string()),
                ],
            ));
        }
        assembly.add_xmlns_type_alias("old", "Former", "Renamed");
    })
}

#[test]
fn an_xml_namespace_keeps_the_old_name_of_a_renamed_type() {
    for xaml in ["<Former xmlns='old'/>", "<Renamed xmlns='old'/>", "<Renamed xmlns='new'/>"] {
        let host = host_with_a_renamed_type();
        let node = host.transform_root(xaml);
        assert_eq!(root_type_name(&node), "Library.Renamed", "{xaml}");
        assert!(host.errors().is_empty(), "{xaml}");
    }
}

#[test]
fn the_old_name_of_a_type_is_only_in_the_xml_namespace_that_keeps_it() {
    let host = host_with_a_renamed_type();
    host.transform("<ContentControl xmlns='test' xmlns:n='new'>\n  <n:Former/>\n</ContentControl>")
        .expect("non-fatal");
    assert_eq!(host.errors().len(), 1);
    assert!(host.errors()[0].title.contains("Unable to resolve type Former"));
}

#[test]
fn an_alias_is_read_from_the_metadata_of_an_assembly() {
    use crate::type_system::XmlnsTypeAlias;
    let alias = XmlnsTypeAlias::from_metadata("FerroXmlnsTypeAlias https://example.org/a Chart", "LiveChart");
    assert_eq!(
        alias,
        Some(XmlnsTypeAlias {
            xml_namespace: "https://example.org/a".to_string(),
            name: "Chart".to_string(),
            type_name: "LiveChart".to_string(),
        })
    );
    assert_eq!(XmlnsTypeAlias::from_metadata("FerroXamlCreateSourceInfo", "true"), None);
    assert_eq!(XmlnsTypeAlias::from_metadata("FerroXmlnsTypeAliasOther a b", "c"), None);
    assert_eq!(XmlnsTypeAlias::from_metadata("FerroXmlnsTypeAlias noname", "c"), None);
}

#[test]
fn the_language_can_say_where_an_unresolved_type_is() {
    let options = TestHostOptions { errors_are_fatal: false, custom_value_converter: None };
    let host = TestHost::with_setup(options, |_, mappings| {
        mappings.unresolved_type_hint = Some(Rc::new(|xmlns, name| {
            (xmlns == "test" && name == "Missing").then(|| "It is in the crate `elsewhere`.".to_string())
        }));
    });
    host.transform("<ContentControl xmlns='test'>\n  <Missing/>\n  <Other/>\n</ContentControl>")
        .expect("non-fatal");
    let errors = host.errors();
    assert_eq!(errors.len(), 2);
    assert!(errors[0].title.contains("Unable to resolve type Missing from namespace test. It is in"));
    assert!(!errors[1].title.contains("elsewhere"));
}

#[test]
fn unresolved_types_are_reported() {
    let host = TestHost::new();
    let doc = host
        .transform("<ContentControl xmlns='test'>\n  <Missing/>\n</ContentControl>")
        .expect("non-fatal");
    let errors = host.errors();
    assert_eq!(errors.len(), 1);
    assert_eq!(
        errors[0].title,
        "Unable to resolve type Missing from namespace test Line 2, position 4."
    );
    assert_eq!(
        (errors[0].line_number, errors[0].line_position),
        (Some(2), Some(4))
    );
    assert_eq!(errors[0].severity, XamlDiagnosticSeverity::Error);
    // The failed type reference is replaced with the unknown pseudo type; a value of that type is
    // not assigned (and not reported again), and compilation goes on.
    assert_eq!(
        dump(&doc.root().expect("root")),
        "(Constructable clr!!XamlParserTests.ContentControl args=[] children=[(Group [])])"
    );

    let fatal = TestHost::with_options(TestHostOptions {
        errors_are_fatal: true,
        custom_value_converter: None,
    });
    match fatal.transform("<ContentControl xmlns='test'>\n  <Missing/>\n</ContentControl>") {
        Err(XamlError::Transform(e)) => {
            assert_eq!(
                e.title,
                "Unable to resolve type Missing from namespace test"
            );
            assert_eq!((e.line_number, e.line_position), (2, 4));
        }
        other => panic!(
            "Expected a transform exception, got {:?}",
            other.map(|_| ())
        ),
    }
}

#[test]
fn generic_types_are_resolved_from_type_arguments() {
    let node = root(&format!(
        "<GenericClass xmlns='test' {X} x:TypeArguments='x:Int32' Value='5'/>"
    ));
    assert_eq!(
        root_type_name(&node),
        "XamlParserTests.GenericClass`1[System.Int32]"
    );
    assert_eq!(assigned(&node, "Value"), "(Const clr!!System.Int32 5i32)");

    let node = root(&format!(
        "<GenericClass xmlns='test' {X} xmlns:scg='clr-namespace:System.Collections.Generic;assembly=System.Runtime' \
         x:TypeArguments='scg:List(Control)'/>"
    ));
    assert_eq!(
        root_type_name(&node),
        "XamlParserTests.GenericClass`1[System.Collections.Generic.List`1[XamlParserTests.Control]]"
    );
}

#[test]
fn attribute_values_are_converted_to_the_property_type() {
    let node = intrinsics(
        "IntProperty='5' NullableIntProperty='7' DoubleProperty='1.5' BoolProperty='True' EnumProperty='B' \
         FlagsProperty='One, Four' ObjectProperty='text' TypeProperty='Control'",
    );
    assert_eq!(
        assigned(&node, "IntProperty"),
        "(Const clr!!System.Int32 5i32)"
    );
    assert_eq!(
        assigned(&node, "NullableIntProperty"),
        "(Const clr!!System.Int32 7i32)"
    );
    assert_eq!(
        assigned(&node, "DoubleProperty"),
        "(Const clr!!System.Double 1.5f64)"
    );
    assert_eq!(
        assigned(&node, "BoolProperty"),
        "(Const clr!!System.Boolean true)"
    );
    assert_eq!(
        assigned(&node, "EnumProperty"),
        "(Const clr!!XamlParserTests.TestEnum 2i32)"
    );
    assert_eq!(
        assigned(&node, "FlagsProperty"),
        "(Const clr!!XamlParserTests.FlagsEnum 5i32)"
    );
    assert_eq!(
        assigned(&node, "ObjectProperty"),
        "(Text \"text\" preserve=true type=clr!!System.String)"
    );
    assert_eq!(
        assigned(&node, "TypeProperty"),
        "(TypeExt clr!!XamlParserTests.Control)"
    );
}

#[test]
fn parse_methods_and_type_converters_are_used() {
    let node =
        intrinsics("ParseableProperty='p' CultureParseableProperty='c' ConvertedProperty='v'");
    assert_eq!(
        assigned(&node, "ParseableProperty"),
        "(XamlStaticOrTargetedReturnMethodCallNode ParseableStruct.Parse [(Text \"p\" preserve=true type=clr!!System.String)])"
    );
    assert_eq!(
        assigned(&node, "CultureParseableProperty"),
        "(XamlStaticOrTargetedReturnMethodCallNode CultureParseableStruct.Parse [(Text \"c\" preserve=true type=clr!!System.String), \
         (XamlStaticOrTargetedReturnMethodCallNode CultureInfo.get_InvariantCulture [])])"
    );
    assert_eq!(
        assigned(&node, "ConvertedProperty"),
        "(XamlAstNeedsParentStackValueNode (Cast clr!!XamlParserTests.ConvertedClass \
         (XamlStaticOrTargetedReturnMethodCallNode TypeConverter.ConvertFrom [\
         (New clr!!XamlParserTests.ConvertedClassConverter args=[]), \
         (ContextLocal clr!!System.ComponentModel.ITypeDescriptorContext), \
         (XamlStaticOrTargetedReturnMethodCallNode CultureInfo.get_InvariantCulture []), \
         (Text \"v\" preserve=true type=clr!!System.String)])))"
    );
    let value = property_values(&node, "ConvertedProperty").remove(0);
    assert!(value
        .as_needs_parent_stack()
        .is_some_and(|n| n.needs_parent_stack()));
}

#[test]
fn conversion_failures_are_reported_with_line_info() {
    let host = TestHost::new();
    host.transform("<IntrinsicsTestsClass xmlns='test'\n   IntProperty='abc'/>")
        .expect("non-fatal");
    let errors = host.errors();
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert_eq!(
        errors[0].title,
        "The input string 'abc' was not in a correct format. Line 2, position 4."
    );
    assert!(matches!(errors[0].to_exception(), XamlError::Parse(_)));

    let host = TestHost::new();
    host.transform("<IntrinsicsTestsClass xmlns='test'><IntrinsicsTestsClass.IntProperty><Control/></IntrinsicsTestsClass.IntProperty></IntrinsicsTestsClass>")
        .expect("non-fatal");
    let errors = host.errors();
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(
        errors[0].title.starts_with(
            "Unable to find suitable setter or adder for property IntProperty of type XamlParserTests:XamlParserTests.IntrinsicsTestsClass \
             for argument XamlParserTests:XamlParserTests.Control, available setter parameter lists are:\nSystem.Int32"
        ),
        "{}",
        errors[0].title
    );
    assert!(matches!(errors[0].to_exception(), XamlError::Load(_)));
}

#[test]
fn custom_value_converter_is_consulted_first() {
    let host = TestHost::with_options(TestHostOptions {
        errors_are_fatal: false,
        custom_value_converter: Some(Rc::new(|_context, node, _attributes, type_| {
            if type_.name() != "Int32" {
                return Ok(None);
            }
            let Some(text) = node.cast::<XamlAstTextNode>() else {
                return Ok(None);
            };
            let value = text.text().len() as i32;
            Ok(Some(XamlConstantNode::new(
                &**node,
                type_.clone(),
                crate::type_system::XamlValue::Int32(value),
            )?))
        })),
    });
    let node = host.transform_root(
        "<IntrinsicsTestsClass xmlns='test' IntProperty='four' DoubleProperty='2'/>",
    );
    assert_eq!(
        assigned(&node, "IntProperty"),
        "(Const clr!!System.Int32 4i32)"
    );
    assert_eq!(
        assigned(&node, "DoubleProperty"),
        "(Const clr!!System.Double 2f64)"
    );
}

#[test]
fn null_and_boolean_intrinsics() {
    let node = intrinsics("ObjectProperty='{x:Null}' BoolProperty='{x:True}'");
    assert_eq!(assigned(&node, "ObjectProperty"), "(Null)");
    assert_eq!(
        assigned(&node, "BoolProperty"),
        "(Const clr!!System.Boolean true)"
    );

    let node = root(&format!(
        "<IntrinsicsTestsClass xmlns='test' {X}><IntrinsicsTestsClass.ObjectProperty><x:False/></IntrinsicsTestsClass.ObjectProperty></IntrinsicsTestsClass>"
    ));
    assert_eq!(
        assigned(&node, "ObjectProperty"),
        "(Const clr!!System.Boolean false)"
    );

    // x:Null can't be assigned to a value type
    let host = TestHost::new();
    host.transform(&format!(
        "<IntrinsicsTestsClass xmlns='test' {X} IntProperty='{{x:Null}}'/>"
    ))
    .expect("non-fatal");
    assert_eq!(host.errors().len(), 1);
    assert!(host.errors()[0]
        .title
        .contains("Unable to find suitable setter or adder for property IntProperty"));
}

#[test]
fn type_extension_resolves_types() {
    for (expected, type_ext) in [
        ("XamlParserTests.Control", "{x:Type Control}"),
        ("XamlParserTests.Control", "{x:Type TypeName=Control}"),
        ("System.String", "{x:Type x:String}"),
        (
            "System.Collections.Generic.List`1[System.Int32]",
            "{x:Type scg:List, x:TypeArguments=x:Int32}",
        ),
    ] {
        let node = intrinsics(&format!(
            "xmlns:scg='clr-namespace:System.Collections.Generic;assembly=System.Runtime' TypeProperty='{type_ext}'"
        ));
        assert_eq!(
            assigned(&node, "TypeProperty"),
            format!("(TypeExt clr!!{expected})"),
            "{type_ext}"
        );
    }
}

#[test]
fn type_extensions_and_converters_resolve_shadowed_namespaces_without_sibling_leaks() {
    let tree = root(&format!("<DictionaryHost xmlns='test' {X} xmlns:t='test'><IntrinsicsTestsClass xmlns:t='using:System' x:Key='first' TypeProperty='{{x:Type t:String}}'/><IntrinsicsTestsClass x:Key='second' TypeProperty='t:Control'/></DictionaryHost>"));
    let values = assignments(&tree);
    let first = values[0].values.borrow()[1].as_node();
    let second = values[1].values.borrow()[1].as_node();
    assert_eq!(
        assigned(&first, "TypeProperty"),
        "(TypeExt clr!!System.String)"
    );
    assert_eq!(
        assigned(&second, "TypeProperty"),
        "(TypeExt clr!!XamlParserTests.Control)"
    );
    assert_eq!(
        first.namespace_scope().unwrap().lookup("t"),
        Some("using:System")
    );
    assert_eq!(second.namespace_scope().unwrap().lookup("t"), Some("test"));
}

#[test]
fn intrinsic_arguments_and_property_elements_resolve_their_own_scope() {
    let tree = root(&format!("<IntrinsicsTestsClass xmlns='test' {X} xmlns:t='using:System'><IntrinsicsTestsClass.IntProperty xmlns:t='test'><x:Static Member='t:IntrinsicsTestsClass.ConstField'/></IntrinsicsTestsClass.IntProperty><IntrinsicsTestsClass.TypeProperty xmlns:t='test'><x:Type TypeName='t:Control'/></IntrinsicsTestsClass.TypeProperty></IntrinsicsTestsClass>"));
    assert_eq!(
        assigned(&tree, "IntProperty"),
        "(Static clr!!XamlParserTests.IntrinsicsTestsClass.ConstField)"
    );
    assert_eq!(
        assigned(&tree, "TypeProperty"),
        "(TypeExt clr!!XamlParserTests.Control)"
    );
}

#[test]
fn static_extension_resolves_members() {
    let node = intrinsics("ObjectProperty='{x:Static IntrinsicsTestsClass.StaticProp}'");
    assert_eq!(
        assigned(&node, "ObjectProperty"),
        "(Static clr!!XamlParserTests.IntrinsicsTestsClass.StaticProp)"
    );
    let value = property_values(&node, "ObjectProperty").remove(0);
    assert_eq!(
        value.type_().get_clr_type().expect("clr type").full_name(),
        "System.String"
    );

    let node = intrinsics("IntProperty='{x:Static Member=IntrinsicsTestsClass.ConstField}' EnumProperty='{x:Static TestEnum.B}'");
    let value = property_values(&node, "IntProperty").remove(0);
    assert_eq!(
        value.type_().get_clr_type().expect("clr type").full_name(),
        "System.Int32"
    );
    let value = property_values(&node, "EnumProperty").remove(0);
    let static_node = value
        .cast::<XamlStaticExtensionNode>()
        .expect("static extension");
    match static_node.resolve_member(true).expect("resolved") {
        Some(XamlStaticMember::Field(field)) => {
            assert_eq!(
                field.get_literal_value().expect("literal"),
                crate::type_system::XamlValue::Int32(2)
            )
        }
        _ => panic!("Expected a field"),
    }
}

#[test]
fn static_extension_reports_errors() {
    let host = TestHost::new();
    host.transform(&format!(
        "
<IntrinsicsTestsClass 
    xmlns='test' 
    {X}
    xmlns:scg='clr-namespace:System.Collections.Generic'
>
    <IntrinsicsTestsClass.ObjectProperty><x:Static Member='IntrinsicsTestsClass.StaticPropDoesntExist1'/></IntrinsicsTestsClass.ObjectProperty>
    <IntrinsicsTestsClass.BoolProperty><x:Static Member='IntrinsicsTestsClass.StaticPropDoesntExist2'/></IntrinsicsTestsClass.BoolProperty>
</IntrinsicsTestsClass>"
    ))
    .expect("errors are collected");

    let result = throw_exception_if_any_error(&host.diagnostics.borrow());
    match result {
        Err(XamlError::Aggregate(inner)) => {
            assert_eq!(inner.len(), 2);
            assert!(
                inner[0].message().contains("StaticPropDoesntExist1"),
                "{}",
                inner[0]
            );
            assert!(
                inner[1].message().contains("StaticPropDoesntExist2"),
                "{}",
                inner[1]
            );
            assert!(inner.iter().all(|e| matches!(e, XamlError::Transform(_))));
        }
        other => panic!("Expected an aggregate exception, got {other:?}"),
    }
}

#[test]
fn markup_extensions_are_wrapped() {
    let node = intrinsics("ObjectProperty='{Test 5, Prop=x}'");
    assert_eq!(
        assigned(&node, "ObjectProperty"),
        "(MarkupExt ProvideValue(1) (Constructable clr!!XamlParserTests.TestExtension{ME} \
         args=[(Text \"5\" preserve=true type=clr!!System.String)] \
         children=[(Assign TestExtension.Prop [setter(Object)] [(Text \"x\" preserve=true type=clr!!System.String)])]))"
    );
    let value = property_values(&node, "ObjectProperty").remove(0);
    assert!(value
        .as_needs_parent_stack()
        .is_some_and(|n| n.needs_parent_stack()));

    // The typed, parameterless ProvideValue is preferred
    let node = intrinsics("IntProperty='{Typed}'");
    assert_eq!(
        assigned(&node, "IntProperty"),
        "(MarkupExt ProvideValue(0) (Constructable clr!!XamlParserTests.TypedExtension{ME} args=[] children=[]))"
    );
    let value = property_values(&node, "IntProperty").remove(0);
    assert!(value
        .as_needs_parent_stack()
        .is_some_and(|n| !n.needs_parent_stack()));

    let host = TestHost::new();
    host.transform("<IntrinsicsTestsClass xmlns='test' ObjectProperty='{Broken}'/>")
        .expect("non-fatal");
    assert_eq!(
        host.errors()[0].title,
        "XamlParserTests:XamlParserTests.BrokenExtension was resolved as markup extension, \
         but doesn't have a matching ProvideValue/ProvideTypedValue method Line 1, position 36."
    );
}

#[test]
fn attached_properties_and_events_are_resolved() {
    let node = root("<Control xmlns='test' AttachedProps.Foo='x' StrProp='y'/>");
    assert_eq!(
        dump(&node),
        "(Constructable clr!!XamlParserTests.Control args=[] children=[\
         (Assign AttachedProps.Foo [setter(String)] [(Text \"x\" preserve=true type=clr!!System.String)]), \
         (Assign Control.StrProp [setter(String)] [(Text \"y\" preserve=true type=clr!!System.String)])])"
    );
    let attached = &assignments(&node)[0];
    assert!(attached
        .property
        .getter()
        .is_some_and(|g| g.name() == "GetFoo"));
    assert_eq!(
        attached.possible_setters.borrow()[0]
            .target_type()
            .full_name(),
        "XamlParserTests.Control"
    );

    let node = intrinsics("Click='OnClick'");
    assert_eq!(
        dump(&node),
        "(Constructable clr!!XamlParserTests.IntrinsicsTestsClass args=[] children=[\
         (Assign IntrinsicsTestsClass.Click [setter(Action)] [(LoadMethodDelegate OnClick (XamlRootObjectNode))])])"
    );

    let host = TestHost::new();
    host.transform("<Control xmlns='test' Nope='1'/>")
        .expect("non-fatal");
    assert_eq!(
        host.errors()[0].title,
        "Unable to resolve suitable regular or attached property Nope on type XamlParserTests:XamlParserTests.Control \
         Line 1, position 2."
    );
}

#[test]
fn compiler_should_support_content_attribute() {
    let node = root(&format!(
        "<SimpleClassWithContentAttribute xmlns='test'  {X}>123</SimpleClassWithContentAttribute>"
    ));
    assert_eq!(
        assigned(&node, "Text"),
        "(Text \"123\" preserve=false type=clr!!System.String)"
    );
}

#[test]
fn compiler_should_support_content_attribute_override() {
    let node =
        root(&format!("<SubClassWithContentAttributeOverride xmlns='test'  {X}>123</SubClassWithContentAttributeOverride>"));
    assert!(property_values(&node, "Text").is_empty());
    assert_eq!(
        assigned(&node, "OtherText"),
        "(Text \"123\" preserve=false type=clr!!System.String)"
    );
}

#[test]
fn compiler_should_fail_to_build_xaml_when_multiple_content_attributes_defined() {
    let host = TestHost::new();
    host.transform("\n<SimpleClassWithTwoContentAttributes xmlns='test'>123</SimpleClassWithTwoContentAttributes>")
        .expect("errors are collected");
    let result = throw_exception_if_any_error(&host.diagnostics.borrow());
    match result {
        Err(XamlError::Transform(e)) => {
            assert_eq!(
                e.title,
                "Internal compiler error: Content attribute is declared on multiple properties of \
                 XamlParserTests:XamlParserTests.SimpleClassWithTwoContentAttributes (ResolveContentPropertyTransformer)"
            );
            assert_eq!((e.line_number, e.line_position), (2, 2));
            assert!(matches!(
                e.inner_exception.as_deref(),
                Some(XamlError::TypeSystem(_))
            ));
        }
        other => panic!("Expected a transform exception, got {other:?}"),
    }
}

#[test]
fn collections_get_add_method_setters() {
    let node = root("<ListHost xmlns='test'><Control/><Control/></ListHost>");
    let list = assignments(&node);
    assert_eq!(list.len(), 2);
    assert_eq!(
        dump(&list[0].as_node()),
        "(Assign ListHost.Content [setter(Control) setter(Control)] [(Constructable clr!!XamlParserTests.Control args=[] children=[])])"
    );
    assert!(list[0]
        .possible_setters
        .borrow()
        .iter()
        .all(|s| s.binder_parameters().allow_multiple.get()));

    // IAddChild<T> and IAddChild
    let node = root("<AddChildHost xmlns='test'><Control/></AddChildHost>");
    assert_eq!(
        dump(&assignments(&node)[0].as_node()),
        "(Assign AddChildHost.Content [setter(Control) setter(Object)] [(Constructable clr!!XamlParserTests.Control args=[] children=[])])"
    );

    let host = TestHost::new();
    host.transform("<Control xmlns='test'><Control/></Control>")
        .expect("non-fatal");
    assert_eq!(
        host.errors()[0].title,
        "No Content property or any Add methods found for type XamlParserTests:XamlParserTests.Control Line 1, position 24."
    );
}

#[test]
fn dictionary_content_uses_x_key() {
    let node = root(&format!("<DictionaryHost xmlns='test' {X}><Control x:Key='a'/><x:String x:Key='b'>text</x:String></DictionaryHost>"));
    let items = assignments(&node);
    assert_eq!(items.len(), 2);
    assert_eq!(
        dump(&items[0].as_node()),
        "(Assign DictionaryHost.Items [adder(String,Object)] [(Text \"a\" preserve=true type=clr!!System.String), \
         (Constructable clr!!XamlParserTests.Control args=[] children=[])])"
    );
    assert_eq!(
        dump(&items[1].as_node()),
        "(Assign DictionaryHost.Items [adder(String,Object)] [(Text \"b\" preserve=true type=clr!!System.String), \
         (XamlValueWithManipulationNode (Text \"text\" preserve=false type=clr!!System.String) (Group []))])"
    );

    // A value without a key can't be added to a dictionary
    let host = TestHost::new();
    host.transform("<DictionaryHost xmlns='test'><Control/></DictionaryHost>")
        .expect("non-fatal");
    assert!(host.errors()[0]
        .title
        .starts_with("Unable to find suitable setter or adder for property Items"));
}

#[test]
fn constructor_arguments_are_converted() {
    let node = root(&format!(
        "<ContentControl xmlns='test' {X}><CtorClass><x:Arguments><x:Int32>5</x:Int32> <x:String>abc</x:String></x:Arguments></CtorClass></ContentControl>"
    ));
    assert_eq!(
        assigned(&node, "Content"),
        "(Constructable clr!!XamlParserTests.CtorClass args=[(Const clr!!System.Int32 5i32), \
         (Text \"abc\" preserve=false type=clr!!System.String)] children=[])"
    );

    // String arguments are converted to the parameter types
    let node = root(&format!(
        "<ContentControl xmlns='test' {X}><CtorClass><x:Arguments><x:String>7</x:String><x:String>abc</x:String></x:Arguments></CtorClass></ContentControl>"
    ));
    assert!(
        assigned(&node, "Content").contains("args=[(Const clr!!System.Int32 7i32), (Text \"abc\"")
    );

    // A nested object needs a matching constructor
    let host = TestHost::new();
    host.transform("<ContentControl xmlns='test'><CtorClass/></ContentControl>")
        .expect("non-fatal");
    assert_eq!(
        host.errors()[0].title,
        "Unable to find public constructor for type XamlParserTests:XamlParserTests.CtorClass() Line 1, position 31."
    );
    assert!(matches!(
        host.errors()[0].to_exception(),
        XamlError::Load(_)
    ));

    // The root object doesn't: it is usually populated rather than constructed
    let node = root("<CtorClass xmlns='test'/>");
    assert_eq!(
        dump(&node),
        "(Constructable clr!!XamlParserTests.CtorClass args=[] children=[])"
    );

    let host = TestHost::new();
    host.transform(&format!(
        "<CtorClass xmlns='test' {X}><x:Arguments><x:Int32>1</x:Int32></x:Arguments><x:Arguments><x:Int32>2</x:Int32></x:Arguments></CtorClass>"
    ))
    .expect("non-fatal");
    assert!(host.errors().iter().any(|e| e
        .title
        .starts_with("x:Arguments directive is specified more than once")));
}

#[test]
fn known_directives_become_directive_nodes() {
    let host = TestHost::new();
    host.configuration
        .known_directives
        .borrow_mut()
        .push(("test".to_string(), "MyDirective".to_string()));
    let node = host.transform_root("<ContentControl xmlns='test'><MyDirective/></ContentControl>");
    assert_eq!(
        dump(&node),
        "(Constructable clr!!XamlParserTests.ContentControl args=[] children=[(Directive test:MyDirective [])])"
    );
}

fn verify_diagnostic(host: &TestHost, title: &str, code: &str, severity: XamlDiagnosticSeverity) {
    let diagnostics = host.diagnostics.borrow();
    assert!(
        diagnostics
            .iter()
            .any(|d| d.title == title && d.code == code && d.severity == severity),
        "Missing diagnostic '{title}' in {:#?}",
        diagnostics
            .iter()
            .map(|d| (&d.title, &d.code, d.severity))
            .collect::<Vec<_>>()
    );
}

#[test]
fn obsolete_is_reported() {
    let host = TestHost::new();
    host.transform(&format!(
        "
<ObsoleteClass 
    xmlns='test' 
    {X}
>
    <ObsoleteClass.ObjectProperty><x:Static Member='ObsoleteClass.StaticProp'/></ObsoleteClass.ObjectProperty>
</ObsoleteClass>"
    ))
    .expect("transform");

    verify_diagnostic(
        &host,
        "'ObsoleteClass' is obsolete: ObsoleteClass is obsolete",
        "Obsolete",
        XamlDiagnosticSeverity::Warning,
    );
    verify_diagnostic(
        &host,
        "'ObsoleteClass.ObjectProperty' is obsolete: ObjectProperty is obsolete",
        "Obsolete",
        XamlDiagnosticSeverity::Warning,
    );
    verify_diagnostic(
        &host,
        "'ObsoleteClass.StaticProp' is obsolete: StaticProp is obsolete",
        "Obsolete",
        XamlDiagnosticSeverity::Error,
    );
    let diagnostics = host.diagnostics.borrow();
    assert_eq!(diagnostics.len(), 3);
    assert_eq!(
        (diagnostics[0].line_number, diagnostics[0].line_position),
        (Some(2), Some(2))
    );
}

#[test]
fn experimental_is_reported() {
    let host = TestHost::new();
    host.transform(&format!(
        "
<ExperimentalClass 
    xmlns='test' 
    {X}
>
    <ExperimentalClass.ObjectProperty><x:Static Member='ExperimentalClass.StaticProp'/></ExperimentalClass.ObjectProperty>
</ExperimentalClass>"
    ))
    .expect("transform");

    for member in [
        "ExperimentalClass",
        "ExperimentalClass.ObjectProperty",
        "ExperimentalClass.StaticProp",
    ] {
        verify_diagnostic(
            &host,
            &format!("'{member}' is for evaluation purposes only and is subject to change or removal in future updates."),
            "FOO123",
            XamlDiagnosticSeverity::Warning,
        );
    }
}

#[test]
fn experimental_with_message_is_reported() {
    let host = TestHost::new();
    host.transform(&format!(
        "
<ExperimentalWithMessageClass 
    xmlns='test' 
    {X}
>
    <ExperimentalWithMessageClass.ObjectProperty><x:Static Member='ExperimentalWithMessageClass.StaticProp'/></ExperimentalWithMessageClass.ObjectProperty>
</ExperimentalWithMessageClass>"
    ))
    .expect("transform");

    for (member, message) in [
        (
            "ExperimentalWithMessageClass",
            "ExperimentalClass is experimental",
        ),
        (
            "ExperimentalWithMessageClass.ObjectProperty",
            "ObjectProperty is experimental",
        ),
        (
            "ExperimentalWithMessageClass.StaticProp",
            "StaticProp is experimental",
        ),
    ] {
        verify_diagnostic(
            &host,
            &format!("'{member}' is for evaluation purposes only and is subject to change or removal in future updates: '{message}'."),
            "FOO123",
            XamlDiagnosticSeverity::Warning,
        );
    }
}

#[test]
fn failed_nodes_are_replaced_with_skip_nodes() {
    let host = TestHost::new();
    let doc = host
        .transform("<ContentControl xmlns='test'>\n <ContentControl.Content>\n  <Control Nope='1' StrProp='ok'/>\n </ContentControl.Content>\n</ContentControl>")
        .expect("non-fatal");
    assert_eq!(host.errors().len(), 1);
    // The unresolved property becomes a property of the unknown pseudo type and its assignment is dropped,
    // the rest of the document is transformed as usual.
    let root = doc.root().expect("root");
    assert_eq!(
        dump(&root),
        "(Constructable clr!!XamlParserTests.ContentControl args=[] children=[\
         (Assign ContentControl.Content [setter(Object)] [(Constructable clr!!XamlParserTests.Control args=[] children=[\
         (Group []), (Assign Control.StrProp [setter(String)] [(Text \"ok\" preserve=true type=clr!!System.String)])])]), \
         (Group [])])"
    );

    // An internal failure replaces the node with a skip node
    let host = TestHost::new();
    let doc = host
        .transform("<ContentControl xmlns='test'><SimpleClassWithTwoContentAttributes>1</SimpleClassWithTwoContentAttributes></ContentControl>")
        .expect("non-fatal");
    assert_eq!(host.errors().len(), 1);
    let root = doc.root().expect("root");
    let skipped = property_values(&root, "Content");
    assert!(skipped.is_empty(), "{}", dump(&root));
    assert!(dump(&root).contains("Group []"), "{}", dump(&root));
}

#[test]
fn imperative_transformers_build_initialization_nodes() {
    let host = TestHost::new();
    let doc = host
        .transform_imperative(
            "<ContentControl xmlns='test' StrProp='s'><Control/></ContentControl>",
        )
        .expect("transform");
    host.assert_no_errors();
    assert_eq!(
        dump(&doc.root().expect("root")),
        "(XamlValueWithManipulationNode (New clr!!XamlParserTests.ContentControl args=[]) \
         (Init ContentControl skipBeginInit=false (Group [\
         (Assign Control.StrProp [setter(String)] [(Text \"s\" preserve=true type=clr!!System.String)]), \
         (Assign ContentControl.Content [setter(Object)] [\
         (XamlValueWithManipulationNode (New clr!!XamlParserTests.Control args=[]) (Init Control skipBeginInit=false (Group [])))])])))"
    );
}

#[test]
fn top_down_initialization_defers_the_initializer() {
    let host = TestHost::new();
    let doc = host
        .transform_imperative("<TopDownParent xmlns='test'><TopDownParent.Child><TopDownChild StrProp='x'/></TopDownParent.Child></TopDownParent>")
        .expect("transform");
    host.assert_no_errors();
    assert_eq!(
        dump(&doc.root().expect("root")),
        "(XamlValueWithManipulationNode (New clr!!XamlParserTests.TopDownParent args=[]) \
         (Init TopDownParent skipBeginInit=false (Group [\
         (Assign TopDownParent.Child [setter(TopDownChild)] [(XamlValueNodeWithBeginInit (LocalInit (New clr!!XamlParserTests.TopDownChild args=[])))]), \
         (ManipulationImperative (ImperativeValueManipulation (Local TopDownChild) \
         (Init TopDownChild skipBeginInit=true \
         (Assign TopDownChild.StrProp [setter(String)] [(Text \"x\" preserve=true type=clr!!System.String)]))))])))"
    );
}

#[test]
fn deferred_content_is_wrapped() {
    let host = TestHost::new();
    let doc = host
        .transform_imperative("<DeferredHost xmlns='test'><DeferredHost.Template><Control/></DeferredHost.Template></DeferredHost>")
        .expect("transform");
    host.assert_no_errors();
    let root = doc.root().expect("root");
    assert_eq!(
        dump(&root),
        "(XamlValueWithManipulationNode (New clr!!XamlParserTests.DeferredHost args=[]) \
         (Init DeferredHost skipBeginInit=false \
         (Assign DeferredHost.Template [setter(Object)] [(Deferred (XamlValueWithManipulationNode \
         (DeferredRoot (New clr!!XamlParserTests.Control args=[])) (Init Control skipBeginInit=false (Group []))))])))"
    );

    struct FindDeferred(Option<Rc<XamlDeferredContentNode>>);
    impl IXamlAstVisitor for FindDeferred {
        fn visit(&mut self, node: Rc<dyn IXamlAstNode>) -> crate::XamlResult<Rc<dyn IXamlAstNode>> {
            if let Some(deferred) = node.cast::<XamlDeferredContentNode>() {
                self.0 = Some(deferred);
            }
            Ok(node)
        }
        fn push(&mut self, _node: Rc<dyn IXamlAstNode>) {}
        fn pop(&mut self) {}
    }
    let mut finder = FindDeferred(None);
    visit_node(&root, &mut finder).expect("visit");
    let deferred = finder.0.expect("deferred content node");
    assert_eq!(
        deferred
            .type_()
            .get_clr_type()
            .expect("clr type")
            .full_name(),
        "System.Func`2[System.IServiceProvider,System.Object]"
    );
    assert!(deferred
        .func_type()
        .equals(&*deferred.type_().get_clr_type().expect("clr type")));
}

#[test]
fn visitors_replace_children_in_place_and_track_parents() {
    // A node shared between two parents is visited (and replaced) through each parent.
    let li = XamlLineInfo::new(1, 1);
    let shared: Rc<dyn IXamlAstValueNode> = XamlAstTextNode::new(&li, "shared", false);
    let type_ = XamlAstXmlTypeReference::new(&li, Some("ns"), "T");
    let parent = XamlAstObjectNode::new(&li, type_.clone());
    parent.arguments.borrow_mut().push(shared.clone());
    parent.children.borrow_mut().push(shared.as_node());

    struct Replacer {
        depth: usize,
        max_depth: usize,
        seen: Vec<String>,
    }
    impl IXamlAstVisitor for Replacer {
        fn visit(&mut self, node: Rc<dyn IXamlAstNode>) -> crate::XamlResult<Rc<dyn IXamlAstNode>> {
            self.seen.push(node.type_name().to_string());
            if let Some(text) = node.cast::<XamlAstTextNode>() {
                if text.text() == "shared" {
                    return Ok(XamlAstTextNode::new(&*text, "replaced", false));
                }
            }
            Ok(node)
        }
        fn push(&mut self, _node: Rc<dyn IXamlAstNode>) {
            self.depth += 1;
            self.max_depth = self.max_depth.max(self.depth);
        }
        fn pop(&mut self) {
            self.depth -= 1;
        }
    }

    let mut replacer = Replacer {
        depth: 0,
        max_depth: 0,
        seen: Vec::new(),
    };
    let visited = visit_node(&parent.as_node(), &mut replacer).expect("visit");
    assert!(visited.same_node(&parent));
    assert_eq!(replacer.depth, 0);
    assert_eq!(replacer.max_depth, 3);
    assert_eq!(
        replacer.seen,
        vec![
            "XamlAstObjectNode",
            "XamlAstXmlTypeReference",
            "XamlAstTextNode",
            "XamlAstXmlTypeReference",
            "XamlAstTextNode",
            "XamlAstXmlTypeReference"
        ]
    );
    let argument = parent.arguments.borrow()[0].clone();
    let child = parent.children.borrow()[0].clone();
    assert!(
        !argument.same_node(&shared) && !child.same_node(&shared) && !argument.same_node(&child)
    );
    assert_eq!(
        argument.cast::<XamlAstTextNode>().expect("text").text(),
        "replaced"
    );
    assert_eq!(
        shared.cast::<XamlAstTextNode>().expect("text").text(),
        "shared"
    );

    // A visitor returning a node of the wrong kind is an invalid cast, not a panic.
    struct WrongKind;
    impl IXamlAstVisitor for WrongKind {
        fn visit(&mut self, node: Rc<dyn IXamlAstNode>) -> crate::XamlResult<Rc<dyn IXamlAstNode>> {
            if node
                .cast::<XamlAstXmlTypeReference>()
                .is_some_and(|t| t.name() == "T")
            {
                return Ok(XamlAstTextNode::new(&*node, "not a type", false));
            }
            Ok(node)
        }
        fn push(&mut self, _node: Rc<dyn IXamlAstNode>) {}
        fn pop(&mut self) {}
    }
    match visit_node(&parent.as_node(), &mut WrongKind) {
        Err(XamlError::Internal(e)) => {
            assert_eq!(e.type_name, "InvalidCastException");
            assert_eq!(
                e.message,
                "Unable to cast object of type 'XamlAstTextNode' to type 'IXamlAstTypeReference'."
            );
        }
        other => panic!("Expected an invalid cast, got {:?}", other.map(|_| ())),
    }
}

// Upstream XamlX: inline generic arguments and nullable indicators in x:Type and x:Static.
const SCG: &str = "xmlns:scg='clr-namespace:System.Collections.Generic;assembly=System.Runtime' \
                   xmlns:sys='clr-namespace:System;assembly=System.Runtime'";

#[test]
fn type_extension_resolves_inline_generic_and_nullable_types() {
    for (expected, type_ext) in [
        (
            "System.Collections.Generic.Dictionary`2[System.String,System.String]",
            "{x:Type 'scg:Dictionary(x:String, x:String)'}",
        ),
        (
            "System.Collections.Generic.Dictionary`2[System.String,System.Collections.Generic.List`1[System.Int32]]",
            "{x:Type TypeName='scg:Dictionary(x:String, scg:List(x:Int32))'}",
        ),
        ("System.Nullable`1[System.Int32]", "{x:Type x:Int32?}"),
        ("System.Nullable`1[System.Int32]", "{x:Type 'sys:Nullable(x:Int32)'}"),
        ("System.String", "{x:Type x:String?}"),
        ("System.Collections.Generic.List`1[System.Nullable`1[System.Int32]]", "{x:Type 'scg:List(x:Int32?)'}"),
    ] {
        let node = intrinsics(&format!("{SCG} TypeProperty=\"{type_ext}\""));
        assert_eq!(assigned(&node, "TypeProperty"), format!("(TypeExt clr!!{expected})"), "{type_ext}");
    }
}

fn fatal_error(attributes: &str) -> String {
    let fatal = TestHost::with_options(TestHostOptions { errors_are_fatal: true, custom_value_converter: None });
    match fatal.transform(&format!("<IntrinsicsTestsClass xmlns='test' {X} {SCG} {attributes}/>")) {
        Err(XamlError::Transform(e)) => e.title,
        other => panic!("expected a transform error for {attributes}, got {:?}", other.map(|_| ())),
    }
}

#[test]
fn type_extension_reports_malformed_inline_generics() {
    let mixed = fatal_error(
        "TypeProperty=\"{x:Type TypeName='scg:Dictionary(x:String, x:String)', x:TypeArguments='x:String, x:String'}\"",
    );
    assert!(mixed.contains("both inline and in x:TypeArguments"), "{mixed}");
    let unbalanced = fatal_error("TypeProperty=\"{x:Type TypeName='scg:List(x:String'}\"");
    assert!(unbalanced.contains("Unable to parse x:Type") && unbalanced.contains("Unmatched '('"), "{unbalanced}");
    let twice = fatal_error("TypeProperty=\"{x:Type x:Int32??}\"");
    assert!(twice.contains("multiple nullable indicators"), "{twice}");
    let reference = fatal_error("TypeProperty=\"{x:Type 'sys:Nullable(x:String)'}\"");
    assert!(reference.contains("must be a non-nullable value type"), "{reference}");
}

#[test]
fn nullable_indicators_follow_a_generic_type() {
    use crate::parsers::CommaSeparatedParenthesesTreeParser;
    let tree = CommaSeparatedParenthesesTreeParser::parse("scg:KeyValuePair(x:Int32?, x:String?)?").unwrap();
    assert_eq!(tree.len(), 1);
    assert_eq!(tree[0].value.as_deref(), Some("scg:KeyValuePair?"));
    assert_eq!(tree[0].children.len(), 2);
    assert!(CommaSeparatedParenthesesTreeParser::parse("a(b").is_err());
    assert!(CommaSeparatedParenthesesTreeParser::parse("a(b)c").is_err());
}

// Focused host-independent constructor resource regression: ProvideValue is
// statically object; the actual interface cast must occur at runtime.
#[test]
fn constructor_object_markup_extension_to_reference_parameter_is_runtime_cast() {
    let host = TestHost::new();
    let node = host.transform(&format!("<ContentControl xmlns='test' {X}><EnumerableCtorClass><x:Arguments><TestExtension/></x:Arguments></EnumerableCtorClass></ContentControl>")).expect("transform");
    assert!(
        host.errors().is_empty(),
        "{:?}",
        host.errors().iter().map(|e| &e.title).collect::<Vec<_>>()
    );
    let content = assigned(&node.root().expect("root"), "Content");
    assert!(
        content.contains("(Cast clr!!System.Collections.IEnumerable (MarkupExt ProvideValue"),
        "{content}"
    );
}
#[test]
fn constructor_object_markup_extension_does_not_implicitly_unbox_value_parameter() {
    let host = TestHost::new();
    host.transform(&format!("<ContentControl xmlns='test' {X}><CtorClass><x:Arguments><TestExtension/><x:String>abc</x:String></x:Arguments></CtorClass></ContentControl>")).expect("non-fatal");
    assert!(host.errors().iter().any(|e|e.title.contains("Unable to convert System.Runtime:System.Object to System.Runtime:System.Int32 for constructor")), "{:?}", host.errors().iter().map(|e| &e.title).collect::<Vec<_>>());
}

#[test]
fn value_constructor_capability_is_opt_in_and_preserves_converted_arguments() {
    let markup = format!(
        "<ValueCtorStruct xmlns='test' {X}><x:Arguments><x:Int32>5</x:Int32><x:String>abc</x:String></x:Arguments></ValueCtorStruct>"
    );
    let generic = TestHost::new();
    generic.transform(&markup).expect("non-fatal");
    assert!(generic.errors().iter().any(|e| {
        e.title
            .contains("Value types can only be loaded via converters")
    }));
    let host = TestHost::new();
    host.configuration.add_extra(Rc::new(
        crate::transform::transformers::XamlValueTypeConstruction,
    ));
    let document = host.transform(&markup).expect("transform");
    assert!(
        host.errors().is_empty(),
        "{:?}",
        host.errors().iter().map(|e| &e.title).collect::<Vec<_>>()
    );
    let text = dump(&document.root().unwrap());
    assert!(
        text.contains("Constructable clr!!XamlParserTests.ValueCtorStruct"),
        "{text}"
    );
    assert!(text.contains("5i32") && text.contains("abc"), "{text}");
}
#[test]
fn value_root_constructor_requires_matching_arity_even_when_population_is_possible_for_classes() {
    let host = TestHost::new();
    host.configuration.add_extra(Rc::new(
        crate::transform::transformers::XamlValueTypeConstruction,
    ));
    host.transform(&format!("<ValueCtorStruct xmlns='test' {X}><x:Arguments><x:Int32>5</x:Int32></x:Arguments></ValueCtorStruct>")).expect("non-fatal");
    assert!(
        host.errors()
            .iter()
            .any(|e| e.title.contains("Unable to find public constructor")),
        "{:?}",
        host.errors().iter().map(|e| &e.title).collect::<Vec<_>>()
    );
}
