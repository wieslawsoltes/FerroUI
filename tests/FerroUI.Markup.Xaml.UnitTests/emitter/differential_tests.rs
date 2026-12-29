//! The differential harness of the Rust emitter: every document of the
//! corpus is built by the run-time loader (the interpreter) and by the
//! generated function of `generated.rs`, and the two object trees are
//! compared through a canonical dump.
//!
//! The generated functions are compiled with this crate (rustc checks every
//! emitted call); `generated_output_is_up_to_date` keeps the checked-in file
//! equal to what the emitter writes today. See the module documentation for
//! why the file is checked in and how to regenerate it.

use std::rc::Rc;

use ferroui_base::controls::{INameScope, NameScope};
use ferroui_base::data::core::ValueTypes;
use ferroui_base::diagnostics::FerroObjectDiagnosticExtensions as _;
use ferroui_base::metadata::{IServiceProvider, MarkupType};
use ferroui_base::{BoxedValue, FerroObject, FerroProperty, FerroPropertyRegistry, Ref, StyledElement};
use ferroui_markup_xaml::xaml_il::runtime::compiled::CompiledLoadError;
use ferroui_markup_xaml::xaml_il::runtime::XamlIlRuntimeHelpers;
use ferroui_markup_xaml::{RuntimeXamlLoaderConfiguration, XamlLoadError};
use ferroui_markup_xaml_loader::runtime::framework::XamlMemberError;
use ferroui_markup_xaml_loader::rust_emitter::{generate_file, GeneratedFile};
use xamlx::exceptions::XamlError;

use super::corpus::{BASE_URI_DOCUMENTS, DOCUMENTS, EXPECTED_ELIGIBLE, EXPECTED_NOT_ELIGIBLE, FAILING_RESOURCE_DOCUMENTS};
use super::generated;
use crate::support::app::xaml_test_base;
use crate::support::loader::{describe, try_load, try_load_with};

/// The path of the checked-in output of the emitter.
const GENERATED_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/emitter/generated.rs");

/// The path of the checked-in position map of `generated.rs` (docs/porting/xaml.md, 9.3.6).
const POSITION_MAP_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/emitter/generated.map.json");

/// The marker of a value the dump cannot read (a failed getter, a collection the harness
/// cannot enumerate). A dump that holds it never compares as equal, even to an equal dump:
/// what the marker hides may differ.
const UNREADABLE: &str = "<unreadable: ";

#[test]
fn scoped_reflection_bindings_keep_their_namespace_in_immediate_and_deferred_generated_content() {
    use ferroui_controls::{Button, StackPanel, TextBlock};
    let _app = xaml_test_base();
    let name = "scoped_namespace_bindings.xaml";
    let source = DOCUMENTS.iter().find(|document| document.0 == name).unwrap().1;
    let read = |value: BoxedValue| {
        let panel = ValueTypes::as_object(&*value).and_then(|object| object.cast::<StackPanel>()).unwrap();
        let children = panel.children().to_vec();
        let first = children[0].cast::<TextBlock>().unwrap();
        let second = children[1].cast::<TextBlock>().unwrap();
        let button = children[2].cast::<Button>().unwrap();
        let built = button.template().unwrap()
            .build(button.upcast_ref::<ferroui_controls::primitives::TemplatedControl>()).unwrap();
        let (content, _) = built.deconstruct();
        let deferred = content.cast::<TextBlock>().unwrap();
        (first.text(), second.text(), deferred.text())
    };
    let interpreted = read(try_load(source).expect("scoped reflection binding loads"));
    let emitted = read(build_generated(name).expect("scoped binding was emitted").expect("generated binding builds"));
    assert_eq!(interpreted, (Some("7".into()), Some("9".into()), Some("11".into())));
    assert_eq!(emitted, interpreted);
}

#[test]
fn identical_lexical_scopes_share_guards_and_deferred_namespace_tables() {
    let _app = xaml_test_base();
    let document = DOCUMENTS.iter().find(|document| document.0 == "scoped_namespace_bindings.xaml").unwrap();
    let generated = generate_file(
        generated::ASSEMBLY_NAME, generated::ROOT_URI, &[*document],
        &RuntimeXamlLoaderConfiguration::new(), &[],
    );
    assert!(generated.documents.iter().all(|(_, error)| error.is_none()), "{:?}", generated.documents);
    let source = generated.source;
    assert_eq!(source.matches("rt::push_namespace_scope(").count(), 2,
        "adjacent bindings share one guard, and the separately scoped template uses another");
    assert_eq!(source.matches("const BUILD_SCOPED_NAMESPACE_BINDINGS_XAML_XML_NAMESPACES_0:").count(), 1);
    assert!(!source.contains("BUILD_SCOPED_NAMESPACE_BINDINGS_XAML_XML_NAMESPACES_1"));
    assert!(source.contains("namespaces: BUILD_SCOPED_NAMESPACE_BINDINGS_XAML_XML_NAMESPACES_0"),
        "the deferred factory uses the same interned lexical table after its declaring guard ends");
}

/// Not from upstream (#566): the type a reflection-binding path names is resolved by the
/// compiler and written into the entry of the namespace table it is found through, so that the
/// type resolver of the document finds it without the process-wide tables of types. The other
/// entries of the table name no type.
#[test]
fn a_reflection_binding_path_names_its_type_in_the_matching_namespace_entry() {
    let _app = xaml_test_base();
    let document = (
        "reflection_path_type.xaml",
        "<StackPanel xmlns='https://github.com/ferroui'><TextBlock Text='{ReflectionBinding $parent[TextBox].Text}'/></StackPanel>",
    );
    let generated = generate_file(generated::ASSEMBLY_NAME, generated::ROOT_URI, &[document], &RuntimeXamlLoaderConfiguration::new(), &[]);
    assert!(generated.documents.iter().all(|(_, error)| error.is_none()), "{:?}", generated.documents);
    let source = generated.source;
    let typed = "(\"FerroUI.Controls\", \"FerroUI.Controls\", &[(\"TextBox\", || ::ferroui_base::data::core::expression_nodes::CastTarget::Class(<::ferroui_controls::TextBox as ::ferroui_base::StaticType>::TYPE))])";
    assert_eq!(source.matches(typed).count(), 1, "{source}");
    assert_eq!(source.matches("(\"TextBox\", ||").count(), 1, "{source}");
    // The other namespaces of an assembly are one reference to it, which the type resolver
    // expands from the registered metadata.
    assert!(source.contains("(\"https://github.com/ferroui\", \"FerroUI.Base\", &[])"), "{source}");
    assert!(!source.contains("(\"FerroUI.Controls\", \"FerroUI.Base\", &[])"), "{source}");
}

/// Not from upstream (#603): a binding whose path the compiler resolves (the templated parent
/// of a template and a registered property of its target type) is a compiled path of typed
/// elements: no description of a plain property looked up by name (`rt::clr_property_info`), no
/// path parsed at run time. The same binding as a reflection binding takes its relative source
/// through the provide-value target property, `ReflectionBinding.RelativeSource`.
#[test]
fn a_resolvable_binding_path_emits_no_clr_property_info() {
    let _app = xaml_test_base();
    let document = (
        "resolvable_binding_path.xaml",
        "<Border xmlns='https://github.com/ferroui' xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml'><Border.Resources><ControlTemplate x:Key='Template' TargetType='Button'>\
         <Border Background='{Binding Background, RelativeSource={RelativeSource TemplatedParent}}'/>\
         </ControlTemplate></Border.Resources></Border>",
    );
    let emitted = |compiled: bool| {
        let mut configuration = RuntimeXamlLoaderConfiguration::new();
        configuration.use_compiled_bindings_by_default = compiled;
        let generated = generate_file(generated::ASSEMBLY_NAME, generated::ROOT_URI, &[document], &configuration, &[]);
        assert!(generated.documents.iter().all(|(_, error)| error.is_none()), "{:?}", generated.documents);
        generated.source
    };
    let compiled = emitted(true);
    assert!(compiled.contains("builder.templated_parent()"), "{compiled}");
    assert!(compiled.contains("builder.ferro_property(rt::property("), "{compiled}");
    assert!(!compiled.contains("rt::clr_property_info("), "{compiled}");
    assert!(!compiled.contains("ReflectionBinding"), "{compiled}");
    let reflection = emitted(false);
    assert!(reflection.contains("rt::reflection_binding_relative_source_property()"), "{reflection}");
    assert!(!reflection.contains("rt::clr_property_info("), "{reflection}");
}

/// Not from upstream (#603): path data is parsed when the markup is compiled. The geometry is
/// built from a constant table of the commands the parser records, so the text is not parsed
/// when the document is loaded; text the parser refuses is still parsed at load, which reports
/// the error as the load error it is.
#[test]
fn path_data_is_parsed_when_the_markup_is_compiled() {
    let _app = xaml_test_base();
    let emitted = |data: &str| {
        let xaml = format!("<Path xmlns='https://github.com/ferroui' Data='{data}'/>");
        let document = ("path_data.xaml", xaml.as_str());
        let generated = generate_file(generated::ASSEMBLY_NAME, generated::ROOT_URI, &[document], &RuntimeXamlLoaderConfiguration::new(), &[]);
        assert!(generated.documents.iter().all(|(_, error)| error.is_none()), "{:?}", generated.documents);
        generated.source
    };
    let compiled = emitted("F1 M 0,0 L 10,10 A 5,5 0 1 0 20,0 Z");
    assert!(compiled.contains("const COMMANDS: &[::ferroui_base::media::PathCommand] = &["), "{compiled}");
    assert!(compiled.contains("::ferroui_base::media::PathCommand::SetFillRule(::ferroui_base::media::FillRule::NonZero)"), "{compiled}");
    assert!(compiled.contains("::ferroui_base::media::PathCommand::BeginFigure(::ferroui_base::Point::new(0.0_f64, 0.0_f64), true)"), "{compiled}");
    assert!(compiled.contains("::ferroui_base::media::PathCommand::LineTo(::ferroui_base::Point::new(10.0_f64, 10.0_f64), true)"), "{compiled}");
    assert!(compiled.contains("::ferroui_base::media::SweepDirection::CounterClockwise"), "{compiled}");
    assert!(compiled.contains("::ferroui_base::media::PathCommand::EndFigure(true)"), "{compiled}");
    assert!(compiled.contains("::from_commands(COMMANDS)"), "{compiled}");
    assert!(!compiled.contains("__markup_parse"), "{compiled}");
    let refused = emitted("M 0,0 X 10");
    assert!(refused.contains("Geometry::__markup_parse("), "{refused}");
}

#[test]
fn scoped_resource_alias_keeps_the_fused_factory_and_its_declaration_table() {
    let _app = xaml_test_base();
    let document = DOCUMENTS.iter().find(|document| document.0 == "static_resource_local.xaml").unwrap();
    let generated = generate_file(
        generated::ASSEMBLY_NAME, generated::ROOT_URI, &[*document],
        &RuntimeXamlLoaderConfiguration::new(), &[],
    );
    assert!(generated.documents.iter().all(|(_, error)| error.is_none()), "{:?}", generated.documents);
    assert!(generated.source.contains(
        "rt::static_resource_content(service_provider, &rt::DocumentInfo { base_uri: BUILD_STATIC_RESOURCE_LOCAL_XAML_DOCUMENT.base_uri, namespaces: BUILD_STATIC_RESOURCE_LOCAL_XAML_XML_NAMESPACES_0 }, \"Accent\""
    ), "the fused resource factory must retain its scoped namespace provider");
}

/// Not from upstream (C5 of #423, decision O2 of docs/idiomatic-rust-signatures.md): the
/// compiled form of the test of `xaml::ferro_intrinsics_tests`. A time span literal for a
/// property that declares a `Duration` (`AcrylicBrush.TintTransitionDuration`) is set as the
/// duration of the same value (`rt::duration`, which the compiler writes only for a literal
/// that is not negative); the run-time loader sets the same value.
#[test]
fn a_time_span_literal_sets_a_duration_property() {
    let _app = xaml_test_base();
    let document = ("acrylic_brush_duration.xaml", "<AcrylicBrush xmlns='https://github.com/ferroui' TintTransitionDuration='0:0:1.5'/>");
    let generated = generate_file(generated::ASSEMBLY_NAME, generated::ROOT_URI, &[document], &RuntimeXamlLoaderConfiguration::new(), &[]);
    assert!(generated.documents.iter().all(|(_, error)| error.is_none()), "{:?}", generated.documents);
    assert!(
        generated.source.contains("SignedDuration::__markup_FromTicks_0(15000000_i64);")
            && generated.source.contains("tint_transition_duration_property(), rt::duration(value_0));"),
        "{}",
        generated.source
    );

    let loaded = try_load(document.1).expect("the brush loads");
    let brush = ValueTypes::as_object(&*loaded).and_then(|object| object.cast::<ferroui_base::media::AcrylicBrush>()).expect("a brush");
    assert_eq!(brush.tint_transition_duration(), std::time::Duration::from_millis(1500));
}

/// Not from upstream (C5 of #423, decision O2): a negative time span literal for a property
/// that declares a `Duration` is an error of the compiler, which names the property and the
/// time span, and a load error of the run-time loader.
#[test]
fn a_negative_time_span_literal_for_a_duration_property_is_an_error() {
    let _app = xaml_test_base();
    let document = ("acrylic_brush_negative_duration.xaml", "<AcrylicBrush xmlns='https://github.com/ferroui' TintTransitionDuration='-0:0:1'/>");
    let generated = generate_file(generated::ASSEMBLY_NAME, generated::ROOT_URI, &[document], &RuntimeXamlLoaderConfiguration::new(), &[]);
    let reason = generated.documents.iter().find_map(|(_, error)| error.clone()).expect("the document is refused");
    assert!(
        reason.contains("TintTransitionDuration: the time span -00:00:01 is negative, and a `Duration` cannot be negative"),
        "{reason}"
    );
    assert!(!generated.source.contains("tint_transition_duration_property()"), "{}", generated.source);

    let error = match try_load(document.1) {
        Ok(_) => panic!("a negative time span is not a duration"),
        Err(error) => error,
    };
    let described = describe(&error);
    assert!(described.contains("The TimeSpan -00:00:01 is negative and cannot be converted to a Duration."), "{described}");
}

/// Not from upstream (C5 of #423, step T3, decision O2): the compiled form of
/// `xaml::ferro_intrinsics_tests::a_negative_time_span_literal_for_a_timer_property_of_the_controls_is_an_error`.
/// The timer properties of the controls declare a `Duration`: the compiler sets a literal that
/// is not negative with `rt::duration` and refuses a negative one, naming the property.
#[test]
fn a_negative_time_span_literal_for_a_timer_property_of_the_controls_is_an_error() {
    let _app = xaml_test_base();
    let documents = [
        ("CaretBlinkInterval", "<TextBox xmlns='https://github.com/ferroui' CaretBlinkInterval='{}'/>"),
        ("CaretBlinkInterval", "<TextPresenter xmlns='https://github.com/ferroui' CaretBlinkInterval='{}'/>"),
        ("CaretBlinkInterval", "<RichEditBox xmlns='https://github.com/ferroui' CaretBlinkInterval='{}'/>"),
        ("HideDelay", "<ScrollBar xmlns='https://github.com/ferroui' HideDelay='{}'/>"),
        ("ShowDelay", "<ScrollBar xmlns='https://github.com/ferroui' ShowDelay='{}'/>"),
        ("MinimumPopulateDelay", "<AutoCompleteBox xmlns='https://github.com/ferroui' MinimumPopulateDelay='{}'/>"),
    ];
    for (property, document) in documents {
        let positive = document.replace("{}", "0:0:0.5");
        let generated = generate_file(
            generated::ASSEMBLY_NAME,
            generated::ROOT_URI,
            &[("control_timer_duration.xaml", positive.as_str())],
            &RuntimeXamlLoaderConfiguration::new(),
            &[],
        );
        assert!(generated.documents.iter().all(|(_, error)| error.is_none()), "{property}: {:?}", generated.documents);
        assert!(generated.source.contains("rt::duration(value_"), "{property}: {}", generated.source);

        let negative = document.replace("{}", "-0:0:1");
        let generated = generate_file(
            generated::ASSEMBLY_NAME,
            generated::ROOT_URI,
            &[("control_timer_negative_duration.xaml", negative.as_str())],
            &RuntimeXamlLoaderConfiguration::new(),
            &[],
        );
        let reason = generated.documents.iter().find_map(|(_, error)| error.clone()).expect("the document is refused");
        assert!(
            reason.contains(&format!("{property}: the time span -00:00:01 is negative, and a `Duration` cannot be negative")),
            "{reason}"
        );
    }
}

/// A `Linked` (`support::emitter`) with the attributes `attributes`.
fn linked(attributes: &str) -> String {
    format!(
        "<t:Linked xmlns='https://github.com/ferroui' xmlns:t='clr-namespace:FerroUI.Markup.Xaml.UnitTests;assembly=FerroUI.Markup.Xaml.UnitTests' {attributes}/>"
    )
}

/// Not from upstream (C5 of #423, section 3.5 of docs/idiomatic-rust-signatures.md): the
/// compiled form of `xaml::ferro_intrinsics_tests::a_uri_literal_sets_a_uri_ref_and_a_url_property`.
/// A URI literal for a property that declares a `UriRef` or a `url::Url` is passed through the
/// cast of the untyped value conversions (`rt::cast`), which the compiler writes only for a
/// literal that is one; the run-time loader sets the same values.
#[test]
fn a_uri_literal_sets_a_uri_ref_and_a_url_property() {
    use crate::support::emitter::Linked;
    use ferroui_base::utilities::UriRef;

    let _app = xaml_test_base();
    let document = linked("Source='Values.xaml' Address='https://ferroui.net/a'");
    let generated = generate_file(
        generated::ASSEMBLY_NAME,
        generated::ROOT_URI,
        &[("linked_uris.xaml", document.as_str())],
        &RuntimeXamlLoaderConfiguration::new(),
        &[],
    );
    assert!(generated.documents.iter().all(|(_, error)| error.is_none()), "{:?}", generated.documents);
    for accessor in ["source_property(), rt::cast(", "address_property(), rt::cast("] {
        assert!(generated.source.contains(accessor), "{accessor}: {}", generated.source);
    }

    let loaded = try_load(&document).expect("the control loads");
    let target = ValueTypes::as_object(&*loaded).and_then(|object| object.cast::<Linked>()).expect("a linked control");
    assert_eq!(target.source(), Some(UriRef::Relative("Values.xaml".into())));
    assert_eq!(target.address().as_ref().map(url::Url::as_str), Some("https://ferroui.net/a"));
}

/// Not from upstream (C5 of #423): a relative URI literal for a property that declares a
/// `url::Url` is an error of the compiler, which names the property and the URI, and a load
/// error of the run-time loader; so is a text the URL parser rejects, for a `UriRef` too.
#[test]
fn a_relative_uri_literal_for_a_url_property_is_an_error() {
    let _app = xaml_test_base();
    for (attributes, refused, loaded) in [
        (
            "Address='Values.xaml'",
            "Address: the URI Values.xaml is relative, and a `Url` cannot be relative",
            "The URI Values.xaml is relative and cannot be converted to a Url.",
        ),
        (
            "Source='http://host:99999/'",
            "Source: the URI http://host:99999/ is not a valid URL (invalid port number)",
            "The URI http://host:99999/ is not a valid Url: invalid port number.",
        ),
    ] {
        let document = linked(attributes);
        let generated = generate_file(
            generated::ASSEMBLY_NAME,
            generated::ROOT_URI,
            &[("linked_relative_url.xaml", document.as_str())],
            &RuntimeXamlLoaderConfiguration::new(),
            &[],
        );
        let reason = generated.documents.iter().find_map(|(_, error)| error.clone()).expect("the document is refused");
        assert!(reason.contains(refused), "{reason}");

        let error = match try_load(&document) {
            Ok(_) => panic!("{attributes}: the URI is refused"),
            Err(error) => error,
        };
        let described = describe(&error);
        assert!(described.contains(loaded), "{described}");
    }
}

/// Not from upstream (C5 of #423, docs/idiomatic-rust-signatures.md section 3.4): the
/// compiled form of the test of `xaml::ferro_intrinsics_tests`. A culture literal for a
/// property that declares a `Locale` (`RichTextBlock.Language`) is the culture of the text
/// cast to its locale; the run-time loader sets the same value.
#[test]
fn a_language_literal_sets_a_locale_property() {
    let _app = xaml_test_base();
    let document = ("rich_text_block_language.xaml", "<RichTextBlock xmlns='https://github.com/ferroui' Language='ja-JP'/>");
    let generated = generate_file(generated::ASSEMBLY_NAME, generated::ROOT_URI, &[document], &RuntimeXamlLoaderConfiguration::new(), &[]);
    assert!(generated.documents.iter().all(|(_, error)| error.is_none()), "{:?}", generated.documents);
    assert!(generated.source.contains("language_property(), rt::cast("), "{}", generated.source);

    let loaded = try_load(document.1).expect("the text block loads");
    let block = ValueTypes::as_object(&*loaded).and_then(|object| object.cast::<ferroui_controls::RichTextBlock>()).expect("a text block");
    assert_eq!(block.language(), ferroui_base::utilities::locale!("ja-JP"));
}

/// Not from upstream (C5 of #423): a culture literal that is no BCP-47 tag (`x-private`, a
/// private name, or `zh-CHT`, an old name), which no locale can be parsed from (L2), for a
/// property that declares a `Locale` is an error of the compiler, which names the property and
/// the tag, and a load error of the run-time loader, both with the error of the converter of
/// an IETF tag.
#[test]
fn an_invalid_language_tag_for_a_locale_property_is_an_error() {
    let _app = xaml_test_base();
    for (tag, compiled, loaded) in [
        (
            "x-private",
            "Language: Culture IETF Name x-private is not a recognized IETF name.",
            "Culture IETF Name x-private is not a recognized IETF name.",
        ),
        ("zh-CHT", "Language: Culture IETF Name zh-CHT is not a recognized IETF name.", "Culture IETF Name zh-CHT is not a recognized IETF name."),
    ] {
        let xaml = format!("<RichTextBlock xmlns='https://github.com/ferroui' Language='{tag}'/>");
        let document = ("rich_text_block_invalid_language.xaml", xaml.as_str());
        let generated = generate_file(generated::ASSEMBLY_NAME, generated::ROOT_URI, &[document], &RuntimeXamlLoaderConfiguration::new(), &[]);
        let reason = generated.documents.iter().find_map(|(_, error)| error.clone()).expect("the document is refused");
        assert!(reason.contains(compiled), "{reason}");
        assert!(!generated.source.contains("language_property()"), "{}", generated.source);

        let error = match try_load(&xaml) {
            Ok(_) => panic!("the tag {tag} is not a locale"),
            Err(error) => error,
        };
        let described = describe(&error);
        assert!(described.contains(loaded), "{described}");
    }
}

/// A value the dump cannot read, in display form: [`UNREADABLE`] and why.
fn unreadable(why: impl std::fmt::Display) -> String {
    format!("{UNREADABLE}{why}>")
}

/// What the emitter writes for the corpus today.
fn generate() -> GeneratedFile {
    generate_file(generated::ASSEMBLY_NAME, generated::ROOT_URI, DOCUMENTS, &RuntimeXamlLoaderConfiguration::new(), &[])
}

/// A value in display form: in its untyped form (the contents of a nullable,
/// `null` for none), an object of the object model as its class, a type
/// reference as `typeof(<name>)`.
fn display(value: &BoxedValue) -> String {
    let Some(value) = ferroui_markup_xaml::xaml_il::runtime::compiled::to_untyped(value.clone()) else {
        return "null".to_string();
    };
    if let Some(class) = value.downcast_ref::<&'static ferroui_base::TypeInfo>() {
        return format!("typeof({})", class.full_name());
    }
    if let Some(handle) = value.downcast_ref::<ferroui_base::data::core::ValueType>() {
        return format!("typeof({})", handle.name());
    }
    if let Some(template) = value.downcast_ref::<Rc<dyn ferroui_controls::templates::IControlTemplate>>() {
        return display_control_template(template);
    }
    if let Some(transitions) = value.downcast_ref::<ferroui_base::animation::Transitions>() {
        let items: Vec<String> = transitions.to_vec().iter().map(|transition| transition.debug_display()).collect();
        return format!("[{}]", items.join(", "));
    }
    match ValueTypes::as_object(&*value) {
        Some(inner) => match inner.cast::<ferroui_base::styling::ControlTheme>() {
            Some(theme) => display_control_theme(&theme),
            None => format!("<{}>", inner.get_type().full_name()),
        },
        None => display_enum(&value)
            .or_else(|| display_declared(&value))
            .unwrap_or_else(|| ValueTypes::to_display_string(Some(&value))),
    }
}

/// A value of an enumeration (or a set of flags) in display form: the
/// integer value whose metadata conversion gives an equal value, among the
/// members and their combinations.
fn display_enum(value: &BoxedValue) -> Option<String> {
    use ferroui_base::metadata::{MarkupType, MarkupTypeKind};
    let markup = MarkupType::find_by_handle(value.value_type_id())?;
    if markup.kind != MarkupTypeKind::Enum {
        return None;
    }
    markup.enum_values?;
    let members: Vec<i64> = markup.enum_members.iter().map(|member| member.value).collect();
    let mut candidates: Vec<i64> = members.clone();
    if markup.is_flags && members.len() <= 16 {
        for mask in 0u32..(1 << members.len()) {
            let combined = (0..members.len()).filter(|bit| mask & (1 << bit) != 0).fold(0i64, |acc, bit| acc | members[bit]);
            candidates.push(combined);
        }
    }
    candidates
        .into_iter()
        .find(|candidate| markup.enum_from_value(*candidate).is_some_and(|converted| converted.any_value_eq(&**value)))
        .map(|found| format!("{}({found})", markup.name))
}

/// A value of a plain (non-object) reference type with metadata in display
/// form: its type and the values of its declared properties, by name, each
/// in plain display form (one level).
fn display_declared(value: &BoxedValue) -> Option<String> {
    use ferroui_base::metadata::{MarkupType, MarkupTypeKind};
    let markup = MarkupType::find_by_handle(value.value_type_id())?;
    if markup.kind != MarkupTypeKind::Class || markup.properties.is_empty() {
        return None;
    }
    let mut properties: Vec<String> = Vec::new();
    for property in markup.properties {
        let Some(get) = property.get else { continue };
        let shown = match get(&[Some(value.clone())]) {
            Ok(Some(read)) => match ValueTypes::as_object(&*read) {
                Some(object) => format!("<{}>", object.get_type().full_name()),
                None => display_enum(&read).unwrap_or_else(|| ValueTypes::to_display_string(Some(&read))),
            },
            Ok(None) => "null".to_string(),
            Err(error) => unreadable(format_args!("error {error}")),
        };
        properties.push(format!("{}={shown}", property.name));
    }
    properties.sort();
    Some(format!("{} {{{}}}", markup.full_name(), properties.join(", ")))
}

/// A control template in display form: the tree it builds for a new
/// templated control (the dump of the result, its lines joined), with the
/// names its name scope finds.
fn display_control_template(template: &Rc<dyn ferroui_controls::templates::IControlTemplate>) -> String {
    let owner = ferroui_controls::ContentControl::new().upcast::<ferroui_controls::primitives::TemplatedControl>();
    let Some(result) = template.build(&owner) else { return "<template building nothing>".to_string() };
    let (control, scope) = result.deconstruct();
    let mut output = String::new();
    dump(&control.upcast::<FerroObject>(), Some(&scope.0), 0, &mut output);
    let lines: Vec<&str> = output.lines().map(str::trim).collect();
    format!("<template {}>", lines.join(" | "))
}

/// A control theme in display form: its target type, the target type of
/// the theme it is based on, and its setters (property and value).
fn display_control_theme(theme: &Ref<ferroui_base::styling::ControlTheme>) -> String {
    let type_name = |class: Option<&'static ferroui_base::TypeInfo>| class.map(|class| class.full_name()).unwrap_or_default();
    let setters = display_setters(&theme.setters().to_vec());
    format!(
        "<ControlTheme {} based on {} [{}]>",
        type_name(theme.target_type()),
        theme.based_on().map(|based_on| type_name(based_on.target_type())).unwrap_or_else(|| "nothing".to_string()),
        setters
    )
}

/// The setters of a style or control theme in display form: property and
/// value, a template built.
fn display_setters(setters: &[Rc<dyn ferroui_base::styling::SetterBase>]) -> String {
    use ferroui_base::styling::{Setter, SetterValue};
    let mut shown = Vec::new();
    for setter in setters {
        let text = match setter.as_any().and_then(|any| any.downcast_ref::<Setter>()) {
            Some(setter) => {
                let property = setter.property().map(|property| property.name().to_string()).unwrap_or_default();
                let value = match setter.value() {
                    None => "null".to_string(),
                    Some(SetterValue::Value(value)) => display(&value),
                    Some(SetterValue::Binding(_)) => unreadable("an observable setter value"),
                    Some(SetterValue::BindingBase(binding)) => {
                        use ferroui_markup_xaml::markup_extensions::DynamicResourceExtension;
                        match binding.as_any().and_then(|any| any.downcast_ref::<DynamicResourceExtension>()) {
                            Some(dynamic) => match dynamic.resource_key() {
                                Some(key) => format!("{{DynamicResource {}}}", display(&key)),
                                None => "{DynamicResource}".to_string(),
                            },
                            None => unreadable("a binding setter value"),
                        }
                    }
                    Some(SetterValue::Template(_)) => unreadable("a template setter value"),
                };
                format!("{property}={value}")
            }
            None => unreadable("a setter that is not a Setter"),
        };
        shown.push(text);
    }
    shown.join(", ")
}

/// The styles of an element in display form: each style's selector and
/// setters, its nested styles after it.
fn display_styles(styles: &Ref<ferroui_base::styling::Styles>, output: &mut String, pad: &str) {
    for index in 0..styles.count() {
        let style = styles.get(index);
        let Some(object) = style.as_object() else {
            output.push_str(&format!("{pad}  style <not an object>\n"));
            continue;
        };
        match object.to_ref().cast::<ferroui_base::styling::Style>() {
            Some(style) => {
                let selector = style.selector().map(|selector| selector.to_string()).unwrap_or_else(|| "none".to_string());
                output.push_str(&format!("{pad}  style {selector} [{}]\n", display_setters(&style.setters().to_vec())));
                for child in style.children().snapshot().iter() {
                    if let Some(child) = child.as_object().and_then(|object| object.to_ref().cast::<ferroui_base::styling::Style>()) {
                        let selector = child.selector().map(|selector| selector.to_string()).unwrap_or_else(|| "none".to_string());
                        output.push_str(&format!("{pad}    nested style {selector} [{}]\n", display_setters(&child.setters().to_vec())));
                    }
                }
            }
            None => output.push_str(&format!("{pad}  style <{}>\n", object.get_type().full_name())),
        }
    }
}

/// The canonical dump of an object tree: the full name of the class and,
/// for a styled element, whether it is initialised; every registered
/// property (of the class, and attached) that is set, with the priority of
/// its value, and every direct property of the class; every plain property
/// the markup metadata of the class and its base classes declares with a
/// getter, read through that getter; all of them sorted, with the value in
/// display form (an object value is shown as its class) and, for a
/// collection, its items, an object item dumped recursively; for a named
/// element, whether the name scope of the root finds it under its name; the
/// resources of the element (its own dictionary: key and value, a deferred
/// value built); for an element with a name scope of its own, whether that
/// scope is completed; then the logical children of a styled element,
/// recursively.
fn dump(object: &Ref<FerroObject>, root_scope: Option<&Rc<dyn INameScope>>, indent: usize, output: &mut String) {
    let pad = "  ".repeat(indent);
    let class = object.get_type();
    let styled = object.cast::<StyledElement>();
    let initialized = match &styled {
        Some(styled) if styled.is_initialized() => " (initialized)",
        Some(_) => " (not initialized)",
        None => "",
    };
    output.push_str(&format!("{pad}{}{initialized}\n", class.full_name()));

    let registry = FerroPropertyRegistry::instance();
    let mut properties: Vec<&'static FerroProperty> = Vec::new();
    let registered = registry.get_registered(class);
    let attached = registry.get_registered_attached(class);
    for property in registered.iter().chain(attached.iter()) {
        if !property.is_direct() && !properties.iter().any(|known| std::ptr::eq(*known, *property)) {
            properties.push(*property);
        }
    }
    let mut lines: Vec<String> = Vec::new();
    for property in properties {
        if !object.is_set(property) {
            continue;
        }
        let priority = object.get_diagnostic(property).priority();
        let value = display_value(&object.get_value_untyped(property), indent + 1);
        lines.push(format!("{pad}  {}.{} = {value} ({priority:?})\n", property.owner_type().name(), property.name()));
    }
    for property in registry.get_registered_direct(class).iter() {
        let value = display_value(&object.get_value_untyped(property), indent + 1);
        lines.push(format!("{pad}  direct {}.{} = {value}\n", property.owner_type().name(), property.name()));
    }
    let mut current = Some(class);
    while let Some(type_) = current {
        for property in type_.markup().map(|markup| markup.properties).unwrap_or_default() {
            let Some(get) = property.get else { continue };
            let value = match get(&[Some(Rc::new(object.clone()) as BoxedValue)]) {
                Ok(value) => match value {
                    Some(value) => display_value(&value, indent + 1),
                    None => "null".to_string(),
                },
                Err(error) => unreadable(format_args!("error {error}")),
            };
            lines.push(format!("{pad}  plain {}.{} = {value}\n", type_.name(), property.name));
        }
        current = type_.base_type();
    }
    lines.sort();
    for line in &lines {
        output.push_str(line);
    }

    // A resource dictionary that is not an element: its resources, as for an element.
    if let Some(dictionary) = object.cast::<ferroui_base::controls::ResourceDictionary>() {
        let mut keys = dictionary.keys();
        keys.sort_by_key(|key| key.to_string());
        for key in keys {
            let value = dictionary.try_get_resource(&key, None).flatten();
            let value = value.as_ref().map(display).unwrap_or_else(|| "null".to_string());
            output.push_str(&format!("{pad}  resource {key} = {value}\n"));
        }
    }
    if let Some(styled) = &styled {
        if let Some(name) = styled.name() {
            let found = root_scope
                .and_then(|scope| scope.find(&name))
                .is_some_and(|found| std::ptr::eq(&*found, &**object));
            output.push_str(&format!("{pad}  named '{name}', found in the scope of the root: {found}\n"));
        }
        // The resources of the element itself, by key, each value as the element finds it
        // (deferred content built).
        if styled.has_resources() {
            let resources = styled.resources();
            let mut keys = resources.keys();
            keys.sort_by_key(|key| key.to_string());
            for key in keys {
                let value = styled.try_get_resource(&key, None).flatten();
                let value = value.as_ref().map(display).unwrap_or_else(|| "null".to_string());
                output.push_str(&format!("{pad}  resource {key} = {value}\n"));
            }
        }
        if styled.is_styles_initialized() {
            display_styles(&styled.styles(), output, &pad);
        }
        if let Some(scope) = NameScope::get_name_scope(styled) {
            output.push_str(&format!("{pad}  has a name scope, completed: {}\n", scope.0.is_completed()));
        }
        for child in styled.logical_children().to_vec() {
            dump(&child.upcast::<FerroObject>(), root_scope, indent + 1, output);
        }
    }
}

/// A value in display form ([`display`]) and, when it is a collection, its items: an
/// object item dumped recursively at `indent`, any other item in display form.
fn display_value(value: &BoxedValue, indent: usize) -> String {
    let shown = display(value);
    let Some(items) = collection_items(value) else {
        return shown;
    };
    let items = match items {
        Ok(items) => items,
        Err(error) => return format!("{shown} {}", unreadable(error)),
    };
    let pad = "  ".repeat(indent + 1);
    let mut text = format!("{shown} with {} items", items.len());
    for item in items {
        match item.as_ref().and_then(|item| ValueTypes::as_object(&**item)) {
            Some(object) if indent < 8 => {
                let mut inner = String::new();
                dump(&object, None, indent + 1, &mut inner);
                text.push('\n');
                text.push_str(inner.trim_end_matches('\n'));
            }
            _ => text.push_str(&format!("\n{pad}{}", item.as_ref().map(display).unwrap_or_else(|| "null".to_string()))),
        }
    }
    text
}

/// Whether the type with markup metadata `markup`, or one of its base types, declares
/// an `Add` method: the collections markup adds items to.
fn declares_add(markup: Option<&'static MarkupType>) -> bool {
    let mut current = markup;
    while let Some(type_) = current {
        if type_.methods.iter().any(|method| method.name == "Add") {
            return true;
        }
        current = type_.base_type();
    }
    false
}

/// The items of `value` when it is a collection markup adds to (its type declares `Add`):
/// `Some(Ok(items))`, or `Some(Err(..))` for a collection this harness cannot enumerate,
/// so that a difference in the contents of such a collection can never compare as equal.
/// `None` for any other value.
fn collection_items(value: &BoxedValue) -> Option<Result<Vec<Option<BoxedValue>>, String>> {
    use ferroui_base::animation::Transitions;
    use ferroui_base::collections::{FerroDictionary, FerroList};
    use ferroui_base::controls::{Classes, IResourceDictionary, IResourceProvider, IThemeVariantProvider};
    use ferroui_base::input::gesture_recognizers::{GestureRecognizer, GestureRecognizerCollection};
    use ferroui_base::input::KeyBinding;
    use ferroui_base::styling::ThemeVariant;
    use ferroui_base::styling::Styles;
    use ferroui_controls::documents::{Inline, InlineCollection};
    use ferroui_controls::templates::{DataTemplates, IDataTemplate};
    use ferroui_controls::{ColumnDefinition, ColumnDefinitions, Control, Controls, ItemCollection, RowDefinition, RowDefinitions};

    // A nullable collection: its contents (`null` is not a collection). The nullable form is
    // removed before the type is asked whether it declares `Add`, so a collection held in an
    // `Option` of its type is enumerated like any other.
    let value = ferroui_markup_xaml::xaml_il::runtime::compiled::to_untyped(value.clone())?;
    let markup = match ValueTypes::as_object(&*value) {
        Some(object) => object.get_type().markup(),
        None => MarkupType::find_by_handle(value.value_type_id()),
    };
    if !declares_add(markup) {
        return None;
    }
    fn objects<T: ferroui_base::ObjectType>(items: Vec<Ref<T>>) -> Vec<Option<BoxedValue>> {
        items.into_iter().map(|item| Some(Rc::new(item.upcast::<FerroObject>()) as BoxedValue)).collect()
    }
    /// A resource provider as an item: the object it is (dumped recursively).
    fn provider(provider: &dyn IResourceProvider) -> Result<Option<BoxedValue>, String> {
        match provider.as_object() {
            Some(object) => Ok(Some(Rc::new(object.to_ref()) as BoxedValue)),
            None => Err("a resource provider that is not an object".to_string()),
        }
    }
    let any = &*value;
    if let Some(list) = any.downcast_ref::<Controls>() {
        return Some(Ok(objects(list.to_vec())));
    }
    if let Some(list) = any.downcast_ref::<FerroList<Ref<Control>>>() {
        return Some(Ok(objects(list.to_vec())));
    }
    if let Some(list) = any.downcast_ref::<RowDefinitions>() {
        return Some(Ok(objects::<RowDefinition>(list.to_vec())));
    }
    if let Some(list) = any.downcast_ref::<ColumnDefinitions>() {
        return Some(Ok(objects::<ColumnDefinition>(list.to_vec())));
    }
    if let Some(list) = any.downcast_ref::<InlineCollection>() {
        return Some(Ok(objects::<Inline>(list.to_vec())));
    }
    if let Some(list) = any.downcast_ref::<FerroList<Ref<Inline>>>() {
        return Some(Ok(objects(list.to_vec())));
    }
    if let Some(list) = any.downcast_ref::<ItemCollection>() {
        return Some(Ok(list.to_vec()));
    }
    if let Some(classes) = any.downcast_ref::<Classes>() {
        return Some(Ok((0..classes.count()).map(|index| Some(Rc::new(classes.get(index)) as BoxedValue)).collect()));
    }
    if let Some(templates) = any.downcast_ref::<DataTemplates>() {
        let items: Vec<Rc<dyn IDataTemplate>> = templates.to_vec();
        return Some(Ok(items.into_iter().map(|item| Some(Rc::new(item) as BoxedValue)).collect()));
    }
    if let Some(points) = any.downcast_ref::<ferroui_base::media::Points>() {
        return Some(Ok(points.list().to_vec().into_iter().map(|point| Some(Rc::new(point) as BoxedValue)).collect()));
    }
    if let Some(ticks) = any.downcast_ref::<ferroui_controls::TickList>() {
        return Some(Ok(ticks.list().to_vec().into_iter().map(|tick| Some(Rc::new(tick) as BoxedValue)).collect()));
    }
    if let Some(list) = any.downcast_ref::<GestureRecognizerCollection>() {
        return Some(Ok(objects::<GestureRecognizer>(list.to_vec())));
    }
    if let Some(list) = any.downcast_ref::<FerroList<Ref<KeyBinding>>>() {
        return Some(Ok(objects(list.to_vec())));
    }
    if let Some(transitions) = any.downcast_ref::<Transitions>() {
        let items = transitions.to_vec().iter().map(|transition| Some(Rc::new(transition.debug_display()) as BoxedValue)).collect();
        return Some(Ok(items));
    }
    if let Some(list) = any.downcast_ref::<FerroList<Rc<dyn IResourceProvider>>>() {
        return Some(list.to_vec().iter().map(|item| provider(&**item)).collect());
    }
    if let Some(dictionaries) = any.downcast_ref::<FerroDictionary<ThemeVariant, Rc<dyn IThemeVariantProvider>>>() {
        // Each theme variant (by name) followed by its provider.
        let mut entries = dictionaries.to_vec();
        entries.sort_by_key(|(variant, _)| variant.to_string());
        let mut items = Vec::new();
        for (variant, dictionary) in entries {
            items.push(Some(Rc::new(format!("theme variant {variant}")) as BoxedValue));
            match provider(&*dictionary) {
                Ok(item) => items.push(item),
                Err(error) => return Some(Err(error)),
            }
        }
        return Some(Ok(items));
    }
    if ValueTypes::as_object(any).is_some_and(|object| object.cast::<ferroui_base::controls::ResourceDictionary>().is_some()) {
        // A resource dictionary: the dictionary itself, dumped as an object.
        return Some(Ok(vec![Some(value.clone())]));
    }
    if let Some(dictionary) = any.downcast_ref::<Rc<dyn IResourceDictionary>>() {
        // The dictionary itself, dumped as an object (its resources, merged and theme dictionaries).
        return Some(provider(&**dictionary).map(|item| vec![item]));
    }
    if let Some(styles) = ValueTypes::as_object(any).and_then(|object| object.cast::<Styles>()) {
        return Some(Ok((0..styles.count()).map(|index| Some(Rc::new(styles.get(index)) as BoxedValue)).collect()));
    }
    if let Some(style) = ValueTypes::as_object(any).and_then(|object| object.cast::<ferroui_base::styling::StyleBase>()) {
        // A style or a control theme as the value of a property (`Theme`): its display form
        // has its setters; its items are its child styles, dumped as objects.
        let children = style.children().snapshot();
        return Some(
            children
                .iter()
                .map(|child| match child.as_object() {
                    Some(object) => Ok(Some(Rc::new(object.to_ref()) as BoxedValue)),
                    None => Err("a child style that is not an object".to_string()),
                })
                .collect(),
        );
    }
    Some(Err(format!("a collection of type {} the harness cannot enumerate", any.type_name())))
}

pub(super) fn dump_root(root: &BoxedValue) -> String {
    let mut output = String::new();
    match ValueTypes::as_object(&**root) {
        Some(object) => {
            let scope = object.cast::<StyledElement>().and_then(|styled| NameScope::get_name_scope(&styled)).map(|scope| scope.0);
            dump(&object, scope.as_ref(), 0, &mut output);
        }
        None => output.push_str("<the root is not an object of the object model>\n"),
    }
    output
}

/// The first line the two dumps differ in.
fn first_difference(interpreted: &str, generated: &str) -> String {
    let mut left = interpreted.lines();
    let mut right = generated.lines();
    let mut line = 1;
    loop {
        match (left.next(), right.next()) {
            (None, None) => return "no difference".to_string(),
            (a, b) if a == b => line += 1,
            (a, b) => {
                return format!(
                    "line {line}: interpreter `{}`, generated `{}`",
                    a.unwrap_or("<end>"),
                    b.unwrap_or("<end>")
                )
            }
        }
    }
}

/// The comparison of two dumps: `Ok` when they are equal and neither holds a value the dump
/// cannot read ([`UNREADABLE`]), else what differs.
fn compare(interpreted: &str, generated: &str) -> Result<(), String> {
    let unread = [interpreted, generated].into_iter().find_map(|dump| dump.lines().find(|line| line.contains(UNREADABLE)));
    match unread {
        Some(line) => Err(format!("a value the dump cannot read: `{line}`")),
        None if interpreted == generated => Ok(()),
        None => Err(first_difference(interpreted, generated)),
    }
}

/// The type name of the exception a failed load reports: the type of the error of the
/// compiler the run-time loader wraps (`XamlError::type_name`, a failed member being a
/// `TargetInvocationException` that wraps a [`XamlMemberError`]), or the type a step of
/// generated code names ([`CompiledLoadError`]). `None` for an error without either.
fn exception_type(error: &XamlLoadError) -> Option<&'static str> {
    let inner = error.inner_exception()?;
    if let Some(error) = inner.downcast_ref::<XamlError>() {
        return Some(error.type_name());
    }
    if inner.downcast_ref::<XamlMemberError>().is_some() {
        return Some("TargetInvocationException");
    }
    inner.downcast_ref::<CompiledLoadError>().map(CompiledLoadError::type_name)
}

/// A failed load as the harness compares it: the exception type and the message, which
/// carries the position.
fn failure(error: &XamlLoadError) -> String {
    format!("<error {}: {}>\n", exception_type(error).unwrap_or("<no exception type>"), error.message())
}

pub(super) fn build_generated(name: &str) -> Option<Result<BoxedValue, XamlLoadError>> {
    let (_, build) = generated::DOCUMENTS.iter().find(|(document, _)| *document == name)?;
    // What the run-time loader gives `Build`: a root service provider with a fresh name scope.
    let provider: Rc<dyn IServiceProvider> = XamlIlRuntimeHelpers::create_root_service_provider_v3(None);
    Some(build(Some(provider)))
}

#[test]
fn generated_output_is_up_to_date() {
    let _base = xaml_test_base();
    let file = generate();
    let checked_in = include_str!("generated.rs");
    if file.source != checked_in {
        panic!(
            "emitter/generated.rs is not what the emitter writes for the corpus ({}).\n\
             Regenerate it:\n  cargo test -p ferroui-markup-xaml-tests --lib \
             emitter::differential_tests::regenerate_emitter_output -- --ignored --exact",
            first_difference(checked_in, &file.source)
        );
    }
    let map = include_str!("generated.map.json");
    assert!(
        file.position_map == map,
        "emitter/generated.map.json is not the position map of the emitter's output ({}); regenerate it as above",
        first_difference(map, &file.position_map)
    );
}

/// Rewrites `emitter/generated.rs` with the emitter's output for the corpus.
#[test]
#[ignore = "writes emitter/generated.rs; run it to regenerate the checked-in output"]
fn regenerate_emitter_output() {
    let _base = xaml_test_base();
    let file = generate();
    for (name, reason) in &file.documents {
        match reason {
            None => println!("eligible      {name}"),
            Some(reason) => println!("not eligible  {name}: {reason}"),
        }
    }
    std::fs::write(GENERATED_PATH, file.source).expect("emitter/generated.rs can be written");
    std::fs::write(POSITION_MAP_PATH, file.position_map).expect("emitter/generated.map.json can be written");
}

/// Not from upstream. The emitter's output depends only on the documents and
/// the declarations, never on what ran earlier on the thread: the corpus
/// compiled on a fresh thread is the corpus compiled on a thread that first
/// initialised every registered type (in reverse order of registration),
/// loaded every document through the run-time loader and compiled the
/// corpus once already.
#[test]
fn output_does_not_depend_on_what_ran_before() {
    let fresh = std::thread::spawn(|| {
        let _base = xaml_test_base();
        generate().source
    })
    .join()
    .expect("the fresh thread compiles the corpus");
    let after = std::thread::spawn(|| {
        let _base = xaml_test_base();
        for type_ in ferroui_base::TypeInfo::registered_types().into_iter().rev() {
            type_.ensure_class_init();
        }
        for (name, xaml) in DOCUMENTS {
            // Loaded with the services they need, in a test of their own.
            if !BASE_URI_DOCUMENTS.contains(name) {
                let _ = try_load(xaml);
            }
        }
        let _ = generate();
        generate().source
    })
    .join()
    .expect("the second thread compiles the corpus");
    assert!(fresh == after, "the output differs: {}", first_difference(&fresh, &after));
    assert_eq!(fresh, include_str!("generated.rs"));
}

#[test]
fn eligibility_of_the_corpus_is_as_expected() {
    let _base = xaml_test_base();
    let file = generate();
    let mut wrong = Vec::new();
    let mut eligible = 0;
    for (name, reason) in &file.documents {
        match reason {
            None => {
                eligible += 1;
                println!("eligible      {name}");
                if EXPECTED_NOT_ELIGIBLE.contains(&name.as_str()) {
                    wrong.push(format!("{name} is eligible but must not be"));
                }
            }
            Some(reason) => {
                println!("not eligible  {name}: {reason}");
                if EXPECTED_ELIGIBLE.contains(&name.as_str()) {
                    wrong.push(format!("{name} must be eligible: {reason}"));
                }
            }
        }
    }
    println!("{eligible} of {} documents are eligible", file.documents.len());
    assert!(wrong.is_empty(), "eligibility differs from the corpus:\n{}", wrong.join("\n"));
}

#[test]
fn both_back_ends_build_equal_object_trees() {
    let _base = xaml_test_base();
    let (mut matches, mut mismatches, mut not_eligible) = (0, Vec::new(), 0);
    for (name, xaml) in DOCUMENTS {
        // Compared with the base URI of the document, or resource by resource, in tests of their own.
        if BASE_URI_DOCUMENTS.contains(name) || FAILING_RESOURCE_DOCUMENTS.contains(name) {
            continue;
        }
        let Some(built) = build_generated(name) else {
            not_eligible += 1;
            println!("not eligible  {name}");
            continue;
        };
        // A failed load is compared by its exception type and its message, which carries
        // the position.
        let interpreted = match try_load(xaml) {
            Ok(root) => dump_root(&root),
            Err(error) => failure(&error),
        };
        let generated = match built {
            Ok(root) => dump_root(&root),
            Err(error) => failure(&error),
        };
        // `FERROUI_EMITTER_DUMP=<name>` prints the dump of a document (diagnostic).
        if std::env::var("FERROUI_EMITTER_DUMP").is_ok_and(|dumped| dumped == *name) {
            println!("--- {name}, interpreter\n{interpreted}--- {name}, generated\n{generated}");
        }
        if let Err(difference) = compare(&interpreted, &generated) {
            println!("MISMATCH      {name}: {difference}");
            mismatches.push(format!("{name}: {difference}\n--- interpreter\n{interpreted}--- generated\n{generated}"));
        } else {
            matches += 1;
            println!("match         {name}");
        }
    }
    println!("{matches} match, {} mismatch, {not_eligible} not eligible", mismatches.len());
    assert!(mismatches.is_empty(), "the back ends differ:\n{}", mismatches.join("\n"));
    assert!(matches > 0 || generated::DOCUMENTS.is_empty(), "no document was compared");
}

/// Not from upstream. A document whose values depend on its base URI is the same tree, or
/// the same failure, when the run-time loader is given the URI generated code states for
/// the document: a type converter gets the base URI through the context of both back ends.
#[test]
fn documents_that_read_their_base_uri_build_equal_object_trees() {
    let _application = crate::support::app::unit_test_application(ferroui_controls::testing::TestServices::mock_threading_interface());
    let mut dumps = Vec::new();
    for name in BASE_URI_DOCUMENTS {
        let (_, xaml) = DOCUMENTS.iter().find(|(document, _)| document == name).unwrap_or_else(|| panic!("{name} is not a document of the corpus"));
        let uri = format!("{}{name}", generated::ROOT_URI);
        let base_uri = ferroui_base::utilities::UriRef::parse_absolute(&uri).expect("the URI of the document");
        let interpreted = match try_load_with(xaml, None, None, Some(base_uri), false) {
            Ok(root) => dump_root(&root),
            Err(error) => failure(&error),
        };
        let generated = match build_generated(name).unwrap_or_else(|| panic!("{name} is not eligible")) {
            Ok(root) => dump_root(&root),
            Err(error) => failure(&error),
        };
        if let Err(difference) = compare(&interpreted, &generated) {
            panic!("{name}: {difference}\n--- interpreter\n{interpreted}--- generated\n{generated}");
        }
        dumps.push((*name, uri, generated));
    }
    // The converter of the corpus was given the URI of its document, and the converter of
    // bitmaps looked for the asset below the root of that URI.
    let (_, _, caption) = dumps.iter().find(|(name, _, _)| *name == "type_converter_base_uri.xaml").expect("the document of the caption");
    assert!(caption.to_lowercase().contains("/emitter/type_converter_base_uri.xaml/name"), "{caption}");
    for (name, _, dump) in dumps.iter().filter(|(name, _, _)| name.starts_with("image_")) {
        assert!(dump.starts_with("<error ") && dump.contains("/Assets/missing.png"), "{name}: {dump}");
    }
}

/// Not from upstream. The converter of the corpus converts with the context of the
/// document: the parents of the value, null for no value, and the property holds the
/// caption the text was converted to.
#[test]
fn a_text_is_converted_by_the_type_converter_of_its_property() {
    use crate::support::emitter::Captioned;
    let _base = xaml_test_base();
    let root = build_generated("type_converter.xaml").expect("the document is eligible").expect("the document is built");
    let dump = dump_root(&root);
    for expected in ["Text=plain", "@parent"] {
        assert!(dump.contains(expected), "{expected} is not in\n{dump}");
    }
    let panel = ValueTypes::as_object(&*root).and_then(|object| object.cast::<ferroui_controls::StackPanel>()).expect("the root is a panel");
    let captions: Vec<Option<String>> = panel
        .get_visual_descendants()
        .into_iter()
        .filter_map(|visual| visual.cast::<Captioned>())
        .map(|captioned| captioned.caption().map(|caption| caption.text()))
        .collect();
    assert_eq!(captions.len(), 3);
    assert_eq!(captions[0].as_deref(), Some("plain"));
    assert!(captions[1].as_deref().is_some_and(|caption| caption.ends_with("@parent") && !caption.starts_with('(')), "{captions:?}");
    assert_eq!(captions[2], None);
}

/// Not from upstream. Compiled bindings to plain properties whose types generated code
/// cannot name (a Rust type no metadata declares, the nullable form of a number) deliver
/// the values of the data context, in both back ends: the type of such a property is read
/// from its declaration (`rt::declared_property_type`).
#[test]
fn compiled_bindings_read_properties_of_types_generated_code_cannot_name() {
    use crate::support::emitter::{Row, Stamp};
    let _base = xaml_test_base();
    let name = "compiled_binding_unnamed_types.xaml";
    let (_, xaml) = DOCUMENTS.iter().find(|(document, _)| *document == name).expect("a corpus document");
    let tags = |root: BoxedValue| -> (Vec<Option<Stamp>>, Vec<Option<i32>>) {
        let panel = ValueTypes::as_object(&*root).and_then(|object| object.cast::<ferroui_controls::StackPanel>()).expect("the root is a panel");
        panel.set_data_context(Some(Row::new("first") as BoxedValue));
        let tags: Vec<Option<BoxedValue>> =
            panel.get_visual_descendants().into_iter().filter_map(|visual| visual.cast::<ferroui_controls::Border>()).map(|border| border.tag()).collect();
        let untyped = |tag: &Option<BoxedValue>| tag.clone().and_then(ferroui_markup_xaml::xaml_il::runtime::compiled::to_untyped);
        (
            tags.iter().map(|tag| untyped(tag).and_then(|tag| tag.downcast_ref::<Stamp>().copied())).collect(),
            tags.iter().map(|tag| untyped(tag).and_then(|tag| tag.downcast_ref::<i32>().copied())).collect(),
        )
    };
    let generated = tags(build_generated(name).expect("the document is eligible").expect("the document is built"));
    let interpreted = tags(try_load(xaml).expect("the run-time loader loads the document"));
    assert_eq!(generated.0, [Some(Stamp(5)), None]);
    assert_eq!(generated.1, [None, Some(5)]);
    assert_eq!(generated, interpreted);
}

/// Not from upstream. A list of the runtime library created in markup (`List<T>`,
/// `ArrayList`) is the list the run-time loader creates, in both back ends: an items
/// control receives the shared list of its items through its collection handle (null, a
/// text, a value of an enumeration and a control in its untyped form), and an untyped
/// target (`Tag`) receives the list itself, which names its element type.
#[test]
fn a_list_created_in_markup_is_the_list_of_the_run_time_loader() {
    use ferroui_base::media::Stretch;
    use ferroui_controls::{Border, ComboBox, Control, ItemsControl, StackPanel};
    use ferroui_markup_xaml::xaml_il::runtime::RuntimeList;

    let _base = xaml_test_base();
    let name = "runtime_lists.xaml";
    let (_, xaml) = DOCUMENTS.iter().find(|(document, _)| *document == name).expect("a corpus document");
    let describe_item = |item: &Option<BoxedValue>| -> String {
        let Some(item) = item else { return "null".to_string() };
        if let Some(text) = item.downcast_ref::<String>() {
            return format!("text {text}");
        }
        if let Some(stretch) = item.downcast_ref::<Stretch>() {
            return format!("stretch {stretch:?}");
        }
        match item.downcast_ref::<Ref<Control>>() {
            Some(control) => format!("control {}", control.get_type().name()),
            None => format!("a value of {}", item.type_name()),
        }
    };
    let lists = |root: BoxedValue| -> Vec<String> {
        let panel = ValueTypes::as_object(&*root).and_then(|object| object.cast::<StackPanel>()).expect("the root is a panel");
        let mut lists = Vec::new();
        for child in panel.children().to_vec() {
            let source = match (child.cast::<ComboBox>(), child.cast::<ItemsControl>()) {
                (Some(combo_box), _) => combo_box.items_source(),
                (None, Some(items_control)) => items_control.items_source(),
                (None, None) => None,
            };
            if let Some(source) = source {
                let items: Vec<String> = (0..source.count()).map(|index| describe_item(&source.get_at(index))).collect();
                lists.push(format!("items [{}]", items.join(", ")));
            }
            if let Some(tag) = child.cast::<Border>().and_then(|border| border.tag()) {
                let list = tag.downcast_ref::<RuntimeList>().expect("the tag is the list");
                let items: Vec<String> = (0..list.count()).map(|index| describe_item(&list.get(index))).collect();
                lists.push(format!("{list:?} [{}]", items.join(", ")));
            }
        }
        lists
    };
    let generated = lists(build_generated(name).expect("the document is eligible").expect("the document is built"));
    let interpreted = lists(try_load(xaml).expect("the run-time loader loads the document"));
    assert_eq!(
        generated,
        [
            "items [stretch Uniform, stretch Fill]",
            "items [null, text Hello, stretch None, control Border]",
            "ArrayList[1] [text tagged]",
            "List<FerroUI.Controls.Dock>[0] []",
        ]
    );
    assert_eq!(generated, interpreted);
}

/// Not from upstream. A method named by a compiled binding of a command property is a
/// command, in both back ends: executing it calls the method of the data context (without
/// a parameter, with the command parameter as the type the method declares, and with the
/// parameter untyped), its can-execute method decides whether it can execute, the property
/// that method depends on re-queries it, and a method of a named element is called on the
/// element.
#[test]
fn a_method_is_a_command_in_both_back_ends() {
    use crate::support::emitter::Desk;
    use ferroui_controls::{Button, StackPanel, TextBox};

    let _base = xaml_test_base();
    let name = "method_command.xaml";
    let (_, xaml) = DOCUMENTS.iter().find(|(document, _)| *document == name).expect("a corpus document");
    let run = |root: BoxedValue| -> Vec<String> {
        let panel = ValueTypes::as_object(&*root).and_then(|object| object.cast::<StackPanel>()).expect("the root is a panel");
        let desk = Desk::new();
        panel.set_data_context(Some(desk.clone() as BoxedValue));
        let children = panel.children().to_vec();
        let buttons: Vec<Ref<Button>> = children.iter().filter_map(|child| child.cast::<Button>()).collect();
        let text_box = children.iter().find_map(|child| child.cast::<TextBox>()).expect("the text box");
        let mut seen = Vec::new();
        let commands: Vec<_> = buttons.iter().map(|button| button.command().expect("the button has its command")).collect();
        // The state of the command with a can-execute method follows the property it depends on.
        let queried = Rc::new(std::cell::Cell::new(0));
        let subscription = commands[2].can_execute_changed(Rc::new({
            let queried = queried.clone();
            move || queried.set(queried.get() + 1)
        }));
        seen.push(format!("can fire {}", commands[2].can_execute(None)));
        desk.set_armed(true);
        ferroui_base::threading::Dispatcher::ui_thread().run_jobs(None);
        seen.push(format!("can fire {} after {} changes", commands[2].can_execute(None), queried.get()));
        subscription.dispose();
        for (button, command) in buttons.iter().zip(&commands).take(3) {
            let parameter = button.command_parameter();
            seen.push(format!("can execute {}", command.can_execute(parameter.as_ref())));
            command.execute(parameter.as_ref());
        }
        seen.extend(desk.calls());
        seen.push(format!("selection {}..{}", text_box.selection_start(), text_box.selection_end()));
        commands[3].execute(None);
        seen.push(format!("selection {}..{}", text_box.selection_start(), text_box.selection_end()));
        seen
    };
    let generated = run(build_generated(name).expect("the document is eligible").expect("the document is built"));
    let interpreted = run(try_load(xaml).expect("the run-time loader loads the document"));
    assert_eq!(generated, interpreted);
    assert_eq!(
        generated,
        [
            "can fire false",
            "can fire true after 1 changes",
            "can execute true",
            "can execute true",
            "can execute true",
            "Save",
            "Rename draft",
            "Fire now",
            "selection 0..0",
            "selection 0..8",
        ]
    );
}

/// Not from upstream (#1393). A `DataTemplateSelector` subclass declared as a resource of a
/// document selects the template of data content and of items, in both back ends: by item for
/// the presenter and the items control whose selector has no container template, by container
/// for the content control and the items control whose selector has one. The selector is asked
/// with the presenter, the content control and the container of the item.
#[test]
fn a_template_selector_selects_by_item_and_by_container_in_both_back_ends() {
    use crate::support::emitter::PickSelector;
    use ferroui_base::controls::ResourceKey;
    use ferroui_controls::presenters::ContentPresenter;
    use ferroui_controls::{ContentControl, ItemsControl, ItemsSource, StackPanel};

    let _base = xaml_test_base();
    let name = "template_selectors.xaml";
    let (_, xaml) = DOCUMENTS.iter().find(|(document, _)| *document == name).expect("a corpus document");
    let run = |root: BoxedValue| -> Vec<String> {
        let panel = ValueTypes::as_object(&*root).and_then(|object| object.cast::<StackPanel>()).expect("the root is a panel");
        let children = panel.children().to_vec();
        let built = |presenter: &Ref<ContentPresenter>| {
            presenter.update_child();
            presenter.child().map_or("nothing".to_string(), |child| child.get_type().name().to_string())
        };
        let mut seen = Vec::new();
        let presenter = children[0].cast::<ContentPresenter>().expect("the presenter");
        seen.push(format!("presenter {}", built(&presenter)));
        let content = children[1].cast::<ContentControl>().expect("the content control");
        content.apply_template();
        seen.push(format!("content {}", built(&content.presenter().expect("the presenter of the template"))));
        for (index, child) in children[2..].iter().enumerate() {
            let items = child.cast::<ItemsControl>().expect("an items control");
            items.set_items_source(Some(ItemsSource::from_strs(["item"])));
            items.apply_template();
            items.presenter().expect("the items presenter of the template").apply_template();
            let container = items
                .container_from_index(0)
                .and_then(|container| container.cast::<ContentPresenter>())
                .expect("the container of the item");
            seen.push(format!("items {index} {}", built(&container)));
        }
        for key in ["ByItem", "ByContainer"] {
            let resource = panel.try_get_resource(&ResourceKey::from(key), None).flatten().expect("the selector");
            let selector = ValueTypes::as_object(&*resource)
                .and_then(|object| object.cast::<PickSelector>())
                .expect("the resource is the selector");
            seen.push(format!("{key} asked with {}", selector.containers().join(", ")));
        }
        seen
    };
    let generated = run(build_generated(name).expect("the document is eligible").expect("the document is built"));
    let interpreted = run(try_load(xaml).expect("the run-time loader loads the document"));
    assert_eq!(generated, interpreted);
    assert_eq!(
        generated,
        [
            "presenter Canvas",
            "content Border",
            "items 0 Canvas",
            "items 1 Border",
            "ByItem asked with ContentPresenter, ContentPresenter",
            "ByContainer asked with ContentControl, ContentPresenter",
        ]
    );
}

/// Not from upstream. The container queries of a document are the queries the run-time
/// loader builds, in both back ends: a width, the upstream reading of `and` with an
/// alternative after it, and two alternatives, each with the name of its container.
#[test]
fn container_queries_are_built_by_both_back_ends() {
    use ferroui_base::styling::ContainerQuery;
    use ferroui_controls::StackPanel;

    let _base = xaml_test_base();
    let name = "container_query.xaml";
    let (_, xaml) = DOCUMENTS.iter().find(|(document, _)| *document == name).expect("a corpus document");
    let queries = |root: BoxedValue| -> Vec<String> {
        let panel = ValueTypes::as_object(&*root).and_then(|object| object.cast::<StackPanel>()).expect("the root is a panel");
        let styles = panel.styles();
        (0..styles.count())
            .map(|index| {
                let style = styles.get(index);
                let query = style.as_object().and_then(|object| object.to_ref().cast::<ContainerQuery>()).expect("a container query");
                format!("{} {}", query.name().unwrap_or_default(), query.query().map(|query| query.to_string()).unwrap_or_default())
            })
            .collect()
    };
    let generated = queries(build_generated(name).expect("the document is eligible").expect("the document is built"));
    let interpreted = queries(try_load(xaml).expect("the run-time loader loads the document"));
    assert_eq!(generated.len(), 3);
    assert!(generated.iter().all(|query| query.starts_with("Host ") && query.len() > "Host ".len()), "{generated:?}");
    assert_ne!(generated[0], generated[1]);
    assert_ne!(generated[1], generated[2]);
    assert_eq!(generated, interpreted);
}

/// Not from upstream. A static resource written as an element in property element syntax
/// (`<Button.Theme><StaticResource ResourceKey='Plain'/></Button.Theme>`) is the value of
/// the property, in both back ends: the setter is chosen by what the extension provides
/// (among them the adders of the collection the property may hold), and a control theme
/// and a brush are assigned.
#[test]
fn a_static_resource_in_element_syntax_is_the_value_of_its_property() {
    use ferroui_base::media::Colors;
    use ferroui_controls::{Border, Button, StackPanel};

    let _base = xaml_test_base();
    let name = "static_resource_element.xaml";
    let (_, xaml) = DOCUMENTS.iter().find(|(document, _)| *document == name).expect("a corpus document");
    let values = |root: BoxedValue| -> (Option<String>, usize, bool) {
        let panel = ValueTypes::as_object(&*root).and_then(|object| object.cast::<StackPanel>()).expect("the root is a panel");
        let children = panel.children().to_vec();
        let button = children.iter().find_map(|child| child.cast::<Button>()).expect("the button");
        let border = children.iter().find_map(|child| child.cast::<Border>()).expect("the border");
        let theme = button.theme().expect("the button has its theme");
        let is_blue = border.background().is_some_and(|brush| brush.as_solid_color_brush().is_some_and(|brush| brush.color() == Colors::BLUE));
        (theme.target_type().map(|class| class.full_name()), theme.setters().count(), is_blue)
    };
    let generated = values(build_generated(name).expect("the document is eligible").expect("the document is built"));
    let interpreted = values(try_load(xaml).expect("the run-time loader loads the document"));
    assert_eq!(generated, (Some("FerroUI.Controls.Button".to_string()), 1, true));
    assert_eq!(generated, interpreted);
}

/// Not from upstream. Two dumps that hold a value the dump cannot read never compare as
/// equal, even when the text is the same: what the marker hides may differ.
#[test]
fn a_value_the_dump_cannot_read_fails_the_comparison() {
    let read = "FerroUI.Controls.Border\n  plain Border.Child = null\n";
    assert_eq!(compare(read, read), Ok(()));
    let unread = format!("FerroUI.Controls.Border\n  plain Border.Child = {}\n", unreadable("error"));
    assert!(compare(&unread, &unread).is_err());
    assert!(compare(read, &unread).is_err());
    assert!(compare(&unread, read).is_err());
}

/// Not from upstream. A failed build of generated code reports the exception type the
/// run-time loader reports, not only its message: a duplicate name is the
/// `ArgumentException` of the name scope in both back ends.
#[test]
fn a_failed_build_reports_the_exception_type_of_the_run_time_loader() {
    let _base = xaml_test_base();
    let name = "duplicate_name.xaml";
    let (_, xaml) = DOCUMENTS.iter().find(|(document, _)| *document == name).expect("a corpus document");
    let interpreted = try_load(xaml).err().expect("the run-time loader fails");
    let generated = build_generated(name).expect("the document is generated").err().expect("the generated build fails");
    assert_eq!(exception_type(&interpreted), Some("ArgumentException"));
    assert_eq!(exception_type(&generated), Some("ArgumentException"));
    assert_eq!(failure(&generated), failure(&interpreted));
}

/// Both back ends' failure of the corpus document `name`, which must fail.
fn failures_of(name: &str) -> (XamlLoadError, XamlLoadError) {
    let (_, xaml) = DOCUMENTS.iter().find(|(document, _)| *document == name).expect("a corpus document");
    let interpreted = try_load(xaml).err().expect("the run-time loader fails");
    let generated = build_generated(name).expect("the document is generated").err().expect("the generated build fails");
    (interpreted, generated)
}

/// Not from upstream. An error below the first line of a document carries its line in
/// both back ends: the second `x:Name='same'` is on line 4.
#[test]
fn a_failure_below_the_first_line_reports_its_line() {
    let _base = xaml_test_base();
    let (interpreted, generated) = failures_of("multiline_duplicate_name.xaml");
    assert_eq!(failure(&generated), failure(&interpreted));
    assert!(generated.message().contains("Line 4, position"), "{}", generated.message());
    assert!(generated.message().ends_with(")") && generated.message().contains("(line 4 position"), "{}", generated.message());
}

/// Not from upstream. A control whose `EndInit` fails fails the build where the
/// run-time loader fails, as the exception that wraps the failure of the member, at the
/// position of the control (line 3).
#[test]
fn a_failed_end_init_is_the_error_of_the_run_time_loader() {
    let _base = xaml_test_base();
    let (interpreted, generated) = failures_of("end_init_failure.xaml");
    assert_eq!(exception_type(&generated), Some("TargetInvocationException"));
    assert_eq!(failure(&generated), failure(&interpreted));
    assert!(
        generated.message().starts_with("Duplicate setter encountered for property 'Tag' in 'FailingEndInit'."),
        "{}",
        generated.message()
    );
    assert!(generated.message().contains("(line 3 position"), "{}", generated.message());
}

#[test]
fn compiled_documents_are_registered_by_uri() {
    use ferroui_base::platform::{AssetAssembly, IAssetLoader, StandardAssetLoader};
    use ferroui_base::utilities::UriRef;
    use ferroui_base::FerroLocator;
    use ferroui_markup_xaml::FerroXamlLoader;

    let _base = xaml_test_base();
    let Some((name, _)) = generated::DOCUMENTS.first() else {
        panic!("generated.rs holds no document");
    };
    let uri = format!("{}{name}", generated::ROOT_URI);

    // The loader of the assembly finds the document by its URI, whatever its case, and
    // nothing else.
    let direct = generated::try_load(None, &uri.to_uppercase().replace("FERRES://", "ferres://"));
    assert!(matches!(direct, Ok(Some(_))), "{uri} is not found by the generated loader");
    assert!(matches!(generated::try_load(None, &format!("{}missing.xaml", generated::ROOT_URI)), Ok(None)));
    assert!(matches!(generated::try_load(None, "ferres://Other.Assembly/border_empty.xaml"), Ok(None)));

    // Through the loader of the runtime library: it asks the asset loader which assembly
    // the URI belongs to, and that assembly's registered loader for the document.
    let _locator_scope = FerroLocator::enter_scope();
    FerroLocator::current_mutable()
        .bind::<dyn IAssetLoader>()
        .to_constant(Rc::new(StandardAssetLoader::new(Some(&AssetAssembly::new(generated::ASSEMBLY_NAME)))));
    let _registry = compiled_xaml_registry();
    generated::register_compiled_xaml();
    let parsed = UriRef::parse(&uri).expect("an absolute URI");
    let loaded = FerroXamlLoader::try_load_with_service_provider(None, &parsed, None);
    ferroui_markup_xaml::FerroXamlLoader::unregister_compiled_xaml(generated::ASSEMBLY_NAME);
    match loaded {
        Ok(root) => {
            let expected = build_generated(name).expect("the document is generated").expect("it builds");
            assert_eq!(dump_root(&root), dump_root(&expected));
        }
        Err(error) => panic!("{uri} did not load through FerroXamlLoader: {}", describe(&error)),
    }
}

/// Not from upstream. A compiled document that fails to build is an error of the load
/// through the compiled loader, as it is through the run-time loader: the same exception
/// type and message, and no panic.
#[test]
fn a_compiled_document_that_fails_to_build_fails_the_load() {
    use ferroui_base::platform::{AssetAssembly, IAssetLoader, StandardAssetLoader};
    use ferroui_base::utilities::UriRef;
    use ferroui_base::FerroLocator;
    use ferroui_markup_xaml::FerroXamlLoader;

    let _base = xaml_test_base();
    let name = "duplicate_name.xaml";
    let (_, xaml) = DOCUMENTS.iter().find(|(document, _)| *document == name).expect("a corpus document");
    let interpreted = try_load(xaml).err().expect("the run-time loader fails");
    let uri = format!("{}{name}", generated::ROOT_URI);

    let direct = generated::try_load(None, &uri).err().expect("the generated loader fails");
    assert_eq!(failure(&direct), failure(&interpreted));

    let _locator_scope = FerroLocator::enter_scope();
    FerroLocator::current_mutable()
        .bind::<dyn IAssetLoader>()
        .to_constant(Rc::new(StandardAssetLoader::new(Some(&AssetAssembly::new(generated::ASSEMBLY_NAME)))));
    let _registry = compiled_xaml_registry();
    generated::register_compiled_xaml();
    let parsed = UriRef::parse(&uri).expect("an absolute URI");
    let loaded = FerroXamlLoader::try_load_with_service_provider(None, &parsed, None);
    FerroXamlLoader::unregister_compiled_xaml(generated::ASSEMBLY_NAME);
    let error = loaded.err().expect("the load through FerroXamlLoader fails");
    assert_eq!(failure(&error), failure(&interpreted));
}

/// Prints the transformed tree the emitter walks for the corpus document named by the
/// environment variable `FERROUI_EMITTER_DOCUMENT`: a diagnostic for a document that is
/// not eligible.
///
/// ```text
/// FERROUI_EMITTER_DOCUMENT=border_child.xaml cargo test -p ferroui-markup-xaml-tests --lib \
///     emitter::differential_tests::print_transformed_tree -- --ignored --exact --nocapture
/// ```
#[test]
#[ignore = "a diagnostic: prints the transformed tree of one corpus document"]
fn print_transformed_tree() {
    let _base = xaml_test_base();
    let Ok(name) = std::env::var("FERROUI_EMITTER_DOCUMENT") else {
        println!("FERROUI_EMITTER_DOCUMENT names no document");
        return;
    };
    let Some((_, xaml)) = DOCUMENTS.iter().find(|(document, _)| *document == name) else {
        println!("{name} is not a document of the corpus");
        return;
    };
    match ferroui_markup_xaml_loader::rust_emitter::transformed_tree(&name, xaml, &RuntimeXamlLoaderConfiguration::new()) {
        Ok(tree) => println!("{tree}"),
        Err(error) => println!("{name} does not transform: {error}"),
    }
}

/// Not from upstream. A list built from text (`RowDefinitions='Auto,*'`) is created once:
/// its capacity, every `Add` and the property setter receive the same list, so the compiled
/// grid has the definitions the text states, as the run-time loader's has.
#[test]
fn a_list_built_from_text_is_one_list() {
    use ferroui_controls::Grid;

    let _base = xaml_test_base();
    let built = build_generated("grid_definitions_text.xaml").expect("the document is generated").expect("it builds");
    let grid = ValueTypes::as_object(&*built).and_then(|object| object.cast::<Grid>()).expect("the root is a grid");
    assert_eq!(grid.row_definitions().count(), 2);
    assert_eq!(grid.column_definitions().count(), 3);
}

/// Not from upstream. The position map leads from a generated line back to the XAML node it
/// was emitted for: the line that creates the `TextBlock` of `multiline_document.xaml` (on
/// line 5 of the document) is in a range of that document's line 5.
#[test]
fn the_position_map_leads_back_to_the_document() {
    let source = include_str!("generated.rs");
    let map = include_str!("generated.map.json");
    let (index, _) = source
        .lines()
        .enumerate()
        .skip_while(|(_, line)| !line.starts_with("pub fn build_multiline_document_xaml("))
        .find(|(_, line)| line.contains("::ferroui_controls::TextBlock::new()"))
        .expect("the generated build function of multiline_document.xaml creates a TextBlock");
    let number = index + 1;
    let entry = map
        .lines()
        .filter(|line| line.contains("\"document\": \"multiline_document.xaml\""))
        .find(|line| {
            let range = line.split("[").nth(1).and_then(|rest| rest.split(']').next()).unwrap_or_default();
            let (first, last) = range.split_once(", ").unwrap_or_default();
            first.parse::<usize>().is_ok_and(|first| first <= number) && last.parse::<usize>().is_ok_and(|last| number <= last)
        })
        .expect("the line is in a range of the map");
    assert!(entry.contains("\"line\": 5,"), "{entry}");
}

/// Serializes the tests that register the compiled documents of the test assembly: the registry of
/// `FerroXamlLoader` is shared by the process, and a test that unregisters the assembly while
/// another loads through it made the load fail with "could not be found".
fn compiled_xaml_registry() -> std::sync::MutexGuard<'static, ()> {
    static REGISTRY: std::sync::Mutex<()> = std::sync::Mutex::new(());
    REGISTRY.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// An extension result added through a declared typed Add retains the resource,
/// rather than constructing a duplicate child. Each load still owns its own tree.
#[test]
fn shared_resource_collection_arguments_retain_identity_in_both_back_ends() {
    use ferroui_controls::{Border, StackPanel};
    let _base = xaml_test_base();
    let name = "static_resource_collection.xaml";
    let (_, xaml) = DOCUMENTS.iter().find(|(document, _)| *document == name).unwrap();
    let mut previous = None;
    for root in [
        build_generated(name).unwrap().unwrap(), try_load(xaml).unwrap(),
        build_generated(name).unwrap().unwrap(), try_load(xaml).unwrap(),
    ] {
        let panel = ValueTypes::as_object(&*root).unwrap().cast::<StackPanel>().unwrap();
        let resource = panel.resources().try_get_resource(&"Shared".into(), None).flatten().unwrap();
        let border = ValueTypes::as_object(&*resource).unwrap().cast::<Border>().unwrap();
        assert_eq!(panel.children().count(), 1);
        assert!(panel.children().get(0).ptr_eq(&border));
        border.set_width(31.0);
        assert_eq!(panel.children().get(0).width(), 31.0);
        if let Some(previous) = previous.replace(border) {
            assert!(!panel.children().get(0).ptr_eq(&previous));
        }
    }
}
