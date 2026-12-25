//! Tests of the tables of control themes ([`super`]). Not tests of upstream: each interpreter is
//! compared with the statements of generated code it replaces (the factories, selector chains,
//! setter choices and template bindings the emitter wrote before #568, step 5), written out here
//! as the emitter wrote them.

use super::*;
use crate::xaml_il::runtime::compiled::{
    add_dynamic_resource_setter_with_parent, add_setter, add_setter_value_with_parent, populate_context, DocumentInfo, XmlNamespaceTable,
};
use ferroui_base::controls::ResourceDictionary;
use ferroui_base::data::core::ValueTypes;
use ferroui_base::media::{Color, SolidColorBrush};
use ferroui_base::metadata::IServiceProvider;
use ferroui_base::styling::testing::made_styles;
use ferroui_base::styling::SetterValue;
use ferroui_base::ObjectType;
use ferroui_controls::primitives::TemplatedControl;
use ferroui_controls::{Border, Button};
use std::cell::RefCell;

const NAMESPACES: XmlNamespaceTable =
    &[("", &[("FerroUI.Controls", "FerroUI.Controls", &[]), ("FerroUI.Media", "FerroUI.Base", &[])]), ("x", &[])];

static DOCUMENT: DocumentInfo = DocumentInfo { base_uri: Some("ferres://tests/Controls.xaml"), namespaces: NAMESPACES };

/// The context of a build of a control theme: the context of the document with a dictionary as
/// its root and on its parent stack, which holds the resources the tables name.
fn context() -> Rc<XamlIlContext> {
    context_with(&ResourceDictionary::new())
}

fn context_with(dictionary: &Ref<ResourceDictionary>) -> Rc<XamlIlContext> {
    crate::register_types();
    let context = populate_context(None, &DOCUMENT, to_value(dictionary.clone()));
    context.push_parent(to_value(dictionary.clone()));
    dictionary.add("Accent", Some(Rc::new(Color::from_uint32(0xFF33_6699)) as BoxedValue));
    context
}

fn at_position(error: &XamlLoadError, line: i32, position: i32) -> bool {
    error.message().ends_with(&format!("Line {line}, position {position}. (line {line} position {position})"))
}

fn background() -> &'static FerroProperty {
    TemplatedControl::background_property()
}

fn padding() -> &'static FerroProperty {
    TemplatedControl::padding_property()
}

fn template_property() -> &'static FerroProperty {
    TemplatedControl::template_property()
}

fn border_background() -> &'static FerroProperty {
    Border::background_property()
}

// --- selectors ----------------------------------------------------------------------------

fn button_type() -> &'static TypeInfo {
    <Button as StaticType>::TYPE
}

static CHAIN: &[SelectorStep] = &[
    SelectorStep::Nesting,
    SelectorStep::Class(":pointerover"),
    SelectorStep::Template,
    SelectorStep::OfType(<Border as ObjectType>::IDENTITY),
    SelectorStep::Name("PART_Border"),
];

#[test]
fn a_chain_builds_the_selector_of_the_statements_it_replaces() {
    let selector = build_selector(CHAIN).expect("a selector");
    // The statements the emitter wrote for the chain.
    let selector_0 = Selectors::nesting(None);
    let selector_1 = Selectors::class(Some(selector_0), ":pointerover");
    let selector_2 = Selectors::template(Some(selector_1));
    let selector_3 = Selectors::of_type_info(Some(selector_2), <Border as StaticType>::TYPE);
    let selector_4 = Selectors::name(Some(selector_3), "PART_Border");
    assert_eq!(selector.to_string(), selector_4.to_string());
    assert!(build_selector(&[]).is_none());
}

fn enabled() -> BoxedValue {
    Rc::new(true)
}

fn is_enabled() -> &'static FerroProperty {
    ferroui_base::input::InputElement::is_enabled_property()
}

static NOT: &[SelectorStep] = &[SelectorStep::Nesting, SelectorStep::Not { argument: &[SelectorStep::Class(":pressed")] }];

static OR: &[SelectorStep] = &[
    SelectorStep::Or {
        alternatives: &[&[SelectorStep::Nesting, SelectorStep::Class(":pressed")], &[SelectorStep::Nesting, SelectorStep::Class(":checked")]],
    },
    SelectorStep::Descendant,
    SelectorStep::Is(<Border as ObjectType>::IDENTITY),
];

static EQUALS: &[SelectorStep] = &[
    SelectorStep::Nesting,
    SelectorStep::PropertyEquals { property: is_enabled, value: enabled },
    SelectorStep::Child,
    SelectorStep::NthChild(2, 1),
    SelectorStep::NthLastChild(-1, 3),
];

#[test]
fn not_or_and_property_steps_build_their_arguments_in_order() {
    let not = Selectors::not(Some(Selectors::nesting(None)), Selectors::class(None, ":pressed"));
    assert_eq!(build_selector(NOT).expect("a selector").to_string(), not.to_string());
    let or = Selectors::or([
        Selectors::class(Some(Selectors::nesting(None)), ":pressed"),
        Selectors::class(Some(Selectors::nesting(None)), ":checked"),
    ]);
    let or = Selectors::is_type_info(Some(Selectors::descendant(Some(or))), <Border as StaticType>::TYPE);
    assert_eq!(build_selector(OR).expect("a selector").to_string(), or.to_string());
    let equals = Selectors::property_equals_untyped(
        Some(Selectors::nesting(None)),
        ferroui_base::input::InputElement::is_enabled_property(),
        Rc::new(true),
    );
    let equals = Selectors::nth_last_child(Some(Selectors::nth_child(Some(Selectors::child(Some(equals))), 2, 1)), -1, 3);
    assert_eq!(build_selector(EQUALS).expect("a selector").to_string(), equals.to_string());
}

// --- control themes -----------------------------------------------------------------------

fn alignment() -> MarkupValue {
    to_object(ferroui_base::layout::HorizontalAlignment::Left)
}

fn computed(context: &Rc<XamlIlContext>) -> Result<MarkupValue, XamlLoadError> {
    let _ = context;
    Ok(to_object(Thickness::__markup_new_3(1.0, 2.0, 3.0, 4.0)))
}

fn template_content(_service_provider: &Rc<dyn IServiceProvider>) -> Result<MarkupValue, XamlLoadError> {
    Ok(None)
}

fn horizontal_alignment() -> &'static FerroProperty {
    ferroui_base::layout::Layoutable::horizontal_alignment_property()
}

static THEME: ControlThemeTable = ControlThemeTable {
    parent: true,
    members: &[
        StyleMember::TargetType(<Button as StaticType>::TYPE),
        StyleMember::Setter(ThemeSetter { property: background, form: SetterForm::Plain, value: ThemeValue::Dynamic("Accent") }),
        StyleMember::Setter(ThemeSetter { property: horizontal_alignment, form: SetterForm::Plain, value: ThemeValue::Expression(alignment) }),
        StyleMember::Setter(ThemeSetter { property: padding, form: SetterForm::Created, value: ThemeValue::Computed(computed) }),
        StyleMember::Setter(ThemeSetter {
            property: template_property,
            form: SetterForm::Parented,
            value: ThemeValue::Template(ThemeTemplate {
                target_type: Some(<Button as StaticType>::TYPE),
                content_type: <ferroui_controls::Control as StaticType>::TYPE,
                build: template_content,
                parent: true,
                line: 9,
                position: 10,
            }),
        }),
        StyleMember::Style {
            parent: true,
            selector: Some(CHAIN),
            members: &[
                StyleMember::Setter(ThemeSetter { property: border_background, form: SetterForm::Parented, value: ThemeValue::Static {
                    key: "Accent",
                    line: 12,
                    position: 20,
                } }),
                StyleMember::Style {
                    parent: false,
                    selector: Some(NOT),
                    members: &[StyleMember::Setter(ThemeSetter { property: padding, form: SetterForm::Plain, value: ThemeValue::Double(2.0) })],
                    line: 13,
                    position: 8,
                },
            ],
            line: 11,
            position: 6,
        },
    ],
};

fn theme_of(value: &MarkupValue) -> Ref<ControlTheme> {
    let value = value.as_ref().expect("a control theme");
    ValueTypes::as_object(&**value).and_then(|object| object.cast::<ControlTheme>()).expect("a control theme")
}

fn setter_properties(style: &Ref<StyleBase>) -> Vec<String> {
    style
        .setters()
        .to_vec()
        .iter()
        .map(|setter| {
            let setter = setter.as_any().and_then(|any| any.downcast_ref::<Setter>()).expect("a setter");
            setter.property().map(|property| property.name().to_string()).unwrap_or_default()
        })
        .collect()
}

fn nested_style(style: &Ref<StyleBase>, index: usize) -> Ref<Style> {
    let child = style.children().get(index);
    child.as_object().and_then(|object| object.to_ref().cast::<Style>()).expect("a nested style")
}

#[test]
fn a_table_builds_the_theme_its_factory_built() {
    let context = context();
    let value = build_control_theme(&context, &THEME).expect("the theme is built");
    let theme = theme_of(&value);
    assert_eq!(theme.target_type().map(TypeInfo::name), Some(button_type().name()));
    assert_eq!(setter_properties(theme.upcast_ref::<StyleBase>()), ["Background", "HorizontalAlignment", "Padding", "Template"]);
    assert_eq!(theme.children().count(), 1);
    let style = nested_style(theme.upcast_ref::<StyleBase>(), 0);
    assert_eq!(style.selector().map(|selector| selector.to_string()), build_selector(CHAIN).map(|selector| selector.to_string()));
    assert_eq!(setter_properties(style.upcast_ref::<StyleBase>()), ["Background"]);
    let inner = nested_style(style.upcast_ref::<StyleBase>(), 0);
    assert_eq!(setter_properties(inner.upcast_ref::<StyleBase>()), ["Padding"]);
    // The theme, the template and the setters were popped: the dictionary is the parent again.
    assert_eq!(context.parents_stack().len(), 1);
}

/// The statements the emitter wrote for `BasedOn="{StaticResource Missing}"` at (3, 40).
fn generated_based_on(context: &Rc<XamlIlContext>, theme: &Ref<ControlTheme>) -> Result<(), XamlLoadError> {
    let static_resource_extension_0 = StaticResourceExtension::__markup_new_1(string_object("Missing"));
    let provided_0 = provide_value_invoked(
        context,
        boxed(clr_property_info(
            class_markup(<ControlTheme as StaticType>::TYPE),
            "BasedOn",
            false,
            class_handle(<ControlTheme as StaticType>::TYPE),
            false,
        )),
        &static_resource_extension_0,
        StaticResourceExtension::__markup_ProvideValue_0,
        3,
        40,
    )?;
    ControlTheme::__markup_set_BasedOn(
        theme,
        exact(
            cast_checked(provided_0, class_handle(<ControlTheme as StaticType>::TYPE), "FerroUI.Styling.ControlTheme", 3, 40)?,
            "FerroUI.Styling.ControlTheme.set_BasedOn",
            0,
            3,
            40,
        )?,
    );
    Ok(())
}

#[test]
fn a_failed_member_is_the_error_of_its_statements() {
    static MISSING: ControlThemeTable = ControlThemeTable {
        parent: true,
        members: &[
            StyleMember::TargetType(<Button as StaticType>::TYPE),
            StyleMember::BasedOn { key: ThemeKey::Text("Missing"), line: 3, position: 40 },
        ],
    };
    let error = build_control_theme(&context(), &MISSING).err().expect("the resource is missing");
    let expected = generated_based_on(&context(), &ControlTheme::new()).err().expect("the resource is missing");
    assert_eq!(error.message(), expected.message());
    assert!(at_position(&error, 3, 40), "{}", error.message());
}

#[test]
fn a_missing_static_resource_of_a_setter_is_the_error_at_its_position() {
    static STATIC: ControlThemeTable = ControlThemeTable {
        parent: false,
        members: &[StyleMember::Setter(ThemeSetter {
            property: background,
            form: SetterForm::Created,
            value: ThemeValue::Static { key: "Missing", line: 5, position: 7 },
        })],
    };
    let error = build_control_theme(&context(), &STATIC).err().expect("the resource is missing");
    assert!(at_position(&error, 5, 7), "{}", error.message());
}

fn width() -> &'static FerroProperty {
    ferroui_base::layout::Layoutable::width_property()
}

fn height() -> &'static FerroProperty {
    ferroui_base::layout::Layoutable::height_property()
}

const fn number(property: PropertyFn, value: ThemeValue) -> StyleMember {
    StyleMember::Setter(ThemeSetter { property, form: SetterForm::Created, value })
}

/// A theme of a button: its own width, and nested styles for a class, for a class nobody has and for another type.
static DATA: ControlThemeTable = ControlThemeTable {
    parent: true,
    members: &[
        StyleMember::TargetType(<Button as StaticType>::TYPE),
        number(width, ThemeValue::Double(10.0)),
        nested(&[SelectorStep::Nesting, SelectorStep::Class("wide")], &[
            number(width, ThemeValue::Double(20.0)),
            nested(&[SelectorStep::Nesting, SelectorStep::Class("high")], &[number(height, ThemeValue::Double(30.0))]),
        ]),
        nested(
            &[SelectorStep::Nesting, SelectorStep::Template, SelectorStep::OfType(<Border as ObjectType>::IDENTITY)],
            &[number(width, ThemeValue::Double(40.0))],
        ),
    ],
};

const fn nested(selector: &'static [SelectorStep], members: &'static [StyleMember]) -> StyleMember {
    StyleMember::Style { parent: true, selector: Some(selector), members, line: 1, position: 1 }
}

fn data_theme() -> Ref<ControlTheme> {
    theme_of(&build_control_theme(&context(), &DATA).expect("the theme is built"))
}

fn styled_button(theme: &Ref<ControlTheme>, classes: &[&str]) -> Ref<Button> {
    let button = Button::new();
    classes.iter().for_each(|class| button.classes().add(class));
    button.set_theme(theme.clone());
    button.apply_styling();
    button
}

#[test]
fn a_nested_style_becomes_an_object_when_it_matches_an_element_or_is_read() {
    let theme = data_theme();
    assert_eq!(made_styles(&theme), 0);
    let button = styled_button(&theme, &["wide", "high"]);
    assert_eq!((button.width(), button.height()), (20.0, 30.0));
    // The one for a border in the template matches no button.
    assert_eq!(made_styles(&theme), 2);
    assert_eq!(theme.children().count(), 2);
    let wide = nested_style(theme.upcast_ref(), 0);
    let high = nested_style(wide.upcast_ref(), 0);
    assert_eq!(made_styles(&theme), 3);
    // Whoever reads them again finds the same ones, and their setters.
    assert!(wide.ptr_eq(&nested_style(theme.upcast_ref(), 0)));
    assert!(high.ptr_eq(&nested_style(wide.upcast_ref(), 0)));
    assert!(high.parent().is_some_and(|parent| parent.ptr_eq(&wide)));
    assert!(std::ptr::eq(&*wide.setters().get(0), &*wide.setters().get(0)));
    assert_eq!(high.selector().map(|selector| selector.to_string()).as_deref(), Some("^.high"));
    // The rules are still those that were made before.
    let other = styled_button(&theme, &["wide"]);
    assert!(other.width() == 20.0 && other.height().is_nan());
}

#[test]
fn a_change_of_a_theme_that_was_data_reaches_the_elements_that_are_styled_next() {
    let theme = data_theme();
    assert_eq!(styled_button(&theme, &["wide"]).width(), 20.0);
    let wide = nested_style(theme.upcast_ref(), 0);
    let setter = wide.setters().get(0);
    let setter = setter.as_any().and_then(|setter| setter.downcast_ref::<Setter>()).expect("a setter");
    setter.set_value(Some(SetterValue::Value(Rc::new(25.0))));
    assert_eq!(styled_button(&theme, &["wide"]).width(), 25.0);
    wide.set_selector(Some(Selectors::class(Some(Selectors::nesting(None)), "broad")));
    assert_eq!(styled_button(&theme, &["wide"]).width(), 10.0);
    assert_eq!(styled_button(&theme, &["broad"]).width(), 25.0);
    theme.children().clear();
    assert_eq!(styled_button(&theme, &["broad"]).width(), 10.0);
    theme.clear_setters();
    assert!(styled_button(&theme, &["broad"]).width().is_nan());
}

#[test]
fn a_theme_of_data_keeps_its_styles_when_it_gets_a_source_of_setters() {
    let theme = data_theme();
    theme.set_setters_source(Rc::new(|style| style.add_setter(Setter::new_untyped(height(), Rc::new(50.0)))));
    let button = styled_button(&theme, &["wide"]);
    assert_eq!((button.width(), button.height()), (20.0, 50.0));
    assert_eq!((theme.setters().count(), theme.children().count()), (2, 2));
}

#[test]
fn a_theme_of_data_is_based_on_one_of_objects_and_the_other_way_round() {
    let objects = ControlTheme::for_type::<Button>();
    objects.add_setter(Setter::new_untyped(height(), Rc::new(50.0)));
    objects.add_setter(Setter::new_untyped(width(), Rc::new(60.0)));
    let theme = data_theme();
    theme.set_based_on(Some(objects.clone()));
    let button = styled_button(&theme, &[]);
    assert_eq!((button.width(), button.height()), (10.0, 50.0));
    let above = ControlTheme::for_type::<Button>();
    above.add_setter(Setter::new_untyped(height(), Rc::new(70.0)));
    above.set_based_on(Some(data_theme()));
    let button = styled_button(&above, &["wide"]);
    assert_eq!((button.width(), button.height()), (20.0, 70.0));
}

#[test]
fn a_static_resource_is_the_one_from_when_the_theme_was_built() {
    static THEME: ControlThemeTable = ControlThemeTable {
        parent: true,
        members: &[
            StyleMember::TargetType(<Button as StaticType>::TYPE),
            nested(&[SelectorStep::Nesting, SelectorStep::Class("wide")], &[
                number(height, ThemeValue::Double(5.0)),
                number(width, ThemeValue::Static { key: "Width", line: 7, position: 9 }),
            ]),
        ],
    };
    for is_replaced in [true, false] {
        let dictionary = ResourceDictionary::new();
        dictionary.add("Width", Some(Rc::new(12.0) as BoxedValue));
        let theme = theme_of(&build_control_theme(&context_with(&dictionary), &THEME).expect("the theme is built"));
        dictionary.remove(&"Width".into());
        if is_replaced {
            dictionary.add("Width", Some(Rc::new(13.0) as BoxedValue));
        }
        let button = styled_button(&theme, &["wide"]);
        assert_eq!((button.width(), button.height()), (12.0, 5.0));
        assert_eq!(setter_properties(nested_style(theme.upcast_ref(), 0).upcast_ref()), ["Height", "Width"]);
    }
    // Without it the theme is not built, whether or not an element would ask.
    let error = build_control_theme(&context(), &THEME).err().expect("the resource is missing");
    assert!(at_position(&error, 7, 9), "{}", error.message());
}

// --- the setter of a resource value -------------------------------------------------------

const COLOR_CHOICE: ResourceChoice = ResourceChoice {
    name: "Color",
    member: "FerroUI.Media.SolidColorBrush.set_Color",
    index: 0,
    unset: true,
    instance: ValueHandle::Markup(<Color as MarkupTyped>::MARKUP),
    null: false,
    line: 21,
    position: 60,
};

#[test]
fn a_resource_value_is_assigned_through_the_setter_generated_code_chose() {
    crate::register_types();
    let brush = SolidColorBrush::new();
    let target = brush.upcast_ref::<FerroObject>();
    let color = Color::from_uint32(0xFF10_2030);
    assign_resource_value(target, SolidColorBrush::color_property(), to_object(color), &COLOR_CHOICE, None).expect("a colour");
    assert_eq!(brush.color(), color);
    // The unset marker clears the colour.
    assign_resource_value(target, SolidColorBrush::color_property(), to_object(UnsetValueType), &COLOR_CHOICE, None)
        .expect("the unset marker");
    assert!(!brush.is_set(SolidColorBrush::color_property()));
}

#[test]
fn a_value_no_setter_takes_is_the_error_of_no_setter() {
    crate::register_types();
    let brush = SolidColorBrush::new();
    let target = brush.upcast_ref::<FerroObject>();
    let text = string_object("not a colour");
    let error = assign_resource_value(target, SolidColorBrush::color_property(), text.clone(), &COLOR_CHOICE, None)
        .expect_err("a text is no colour");
    assert_eq!(error.message(), no_setter("Color", &text, 21, 60).message());
    // Null is taken only by a setter that allows it.
    let error = assign_resource_value(target, SolidColorBrush::color_property(), None, &COLOR_CHOICE, None).expect_err("null");
    assert_eq!(error.message(), no_setter("Color", &None, 21, 60).message());
}

// --- template bindings --------------------------------------------------------------------

ferroui_base::ferro_thread_local! {
    static READ: RefCell<Vec<&'static str>> = RefCell::new(Vec::new());
}

fn read(name: &'static str) {
    READ.with(|read| read.borrow_mut().push(name));
}

fn target_background() -> &'static FerroProperty {
    read("target background");
    Border::background_property()
}

fn source_background() -> &'static FerroProperty {
    read("source background");
    TemplatedControl::background_property()
}

fn target_padding() -> &'static FerroProperty {
    read("target padding");
    ferroui_controls::Decorator::padding_property()
}

fn source_padding() -> &'static FerroProperty {
    read("source padding");
    TemplatedControl::padding_property()
}

#[test]
fn template_bindings_are_bound_in_order() {
    crate::register_types();
    static ROWS: &[TemplateBindingRow] = &[
        TemplateBindingRow { target: target_background, source: source_background, line: 3, position: 9 },
        TemplateBindingRow { target: target_padding, source: source_padding, line: 4, position: 9 },
    ];
    READ.with(|read| read.borrow_mut().clear());
    let border = Border::new();
    bind_template_bindings(border.upcast_ref::<FerroObject>(), ROWS).expect("the bindings are bound");
    assert_eq!(
        READ.with(|read| read.borrow().clone()),
        ["target background", "source background", "target padding", "source padding"]
    );
}

fn candidate_width() -> &'static FerroProperty {
    ferroui_base::layout::Layoutable::width_property()
}

#[test]
fn generated_type_candidates_keep_template_activators_and_selector_replacement() {
    use ferroui_base::styling::IStyle;
    static MISS: &[SelectorStep] =
        &[SelectorStep::Nesting, SelectorStep::Template, SelectorStep::OfType(<Button as ObjectType>::IDENTITY)];
    static HIT: &[SelectorStep] = &[
        SelectorStep::Nesting,
        SelectorStep::Template,
        SelectorStep::OfType(<Border as ObjectType>::IDENTITY),
        SelectorStep::Class(":active"),
    ];
    let rule = |selector| StyleMember::Style { parent: false, selector: Some(selector), members: &[
        StyleMember::Setter(ThemeSetter { property: candidate_width, form: SetterForm::Plain, value: ThemeValue::Double(42.0) }),
    ], line: 1, position: 1 };
    let mut members = vec![StyleMember::TargetType(Button::TYPE)];
    members.extend((0..8).map(|_| rule(MISS)));
    members.push(rule(HIT));
    let table = Box::leak(Box::new(ControlThemeTable { parent: false, members: Box::leak(members.into_boxed_slice()) }));
    let theme = theme_of(&build_control_theme(&context(), table).unwrap());
    let handle: Rc<dyn IStyle> = theme.clone().into();
    let target = Border::new();
    assert_eq!(handle.children_for_target(&target).count(), 1);
    let last = nested_style(theme.upcast_ref::<StyleBase>(), 8);
    let original = last.selector();
    Style::__markup_set_Selector(&last, build_selector(MISS));
    // Replacing a generated selector deoptimizes its cached exclusions.
    let button = Button::new();
    assert_eq!(handle.children_for_target(&button).count(), 9);
    Style::__markup_set_Selector(&last, original);
    last.enable_selector_index();
    assert_eq!(handle.children_for_target(&button).count(), 8);
    assert_eq!(handle.children_for_target(&target).count(), 1);
    let parent = Button::new();
    parent.set_theme(theme);
    target.set_templated_parent(parent.clone());
    target.apply_styling();
    // An absent pseudo-class still installs an activator; both state changes
    // must be observed by the original selector after candidate filtering.
    assert!(target.width().is_nan());
    target.pseudo_classes().add_pseudo(":active");
    assert_eq!(target.width(), 42.0);
    assert!(last.selector().unwrap().match_(&target, last.parent().as_deref(), false).is_match());
    target.pseudo_classes().remove_pseudo(":active");
    assert!(target.width().is_nan());
    assert!(!last.selector().unwrap().match_(&target, last.parent().as_deref(), false).is_match());
}

mod bytecode {
    use super::*;
    use ferroui_markup::style_opcodes::{member as m, selector as s, value as v, VERSION};

    // Same declarations, imports and source positions as THEME above. This also exercises
    // the compact stream's negative position deltas on the way out of two nested styles.
    static PROGRAM: TypedStyleProgram = TypedStyleProgram::new(
        &[
            VERSION, 1, m::TARGET, 0,
            m::SET, 0, v::DYNAMIC, 0,
            m::SET, 1, v::EXPRESSION, 0,
            m::SET_CREATED, 2, v::COMPUTED, 0,
            m::SET_PARENTED, 3, v::TEMPLATE, 3, 0, 1, 0, 18, 20,
            m::STYLE_PARENTED, 1, s::NESTING, s::CLASS, 1, s::TEMPLATE, s::OF_TYPE, 0, s::NAME, 2, s::END,
            m::SET_PARENTED, 4, v::STATIC, 0, 6, 20,
            m::STYLE, 1, s::NESTING, s::PUSH, s::CLASS, 3, s::NOT, s::END,
            m::SET, 2, v::DOUBLE, 34, m::END_STYLE, 2, 23, m::END_STYLE, 3, 3,
        ],
        TypedStyleImports {
            strings: &["Accent", ":pointerover", "PART_Border", ":pressed"],
            types: &[<Button as StaticType>::TYPE, <ferroui_controls::Control as StaticType>::TYPE],
            identities: &[<Border as ObjectType>::IDENTITY],
            properties: &[background, horizontal_alignment, padding, template_property, border_background],
            expressions: &[alignment],
            computed: &[computed],
            templates: &[template_content],
            ..TypedStyleImports::EMPTY
        },
    );

    fn tree(style: &Ref<StyleBase>, output: &mut Vec<String>) {
        output.push(format!("{:?}", setter_properties(style)));
        for i in 0..style.children().count() {
            let nested = nested_style(style, i);
            output.push(nested.selector().map_or_else(String::new, |s| s.to_string()));
            tree(nested.upcast_ref(), output);
        }
    }

    #[test]
    fn program_builds_the_same_tree_and_balances_parents_on_every_build() {
        let native = theme_of(&build_control_theme(&context(), &THEME).unwrap());
        let mut expected = Vec::new();
        tree(native.upcast_ref(), &mut expected);
        for _ in 0..2 {
            let context = context();
            let built = theme_of(&PROGRAM.build(&context).unwrap());
            assert_eq!(built.target_type().map(TypeInfo::name), native.target_type().map(TypeInfo::name));
            let mut found = Vec::new();
            tree(built.upcast_ref(), &mut found);
            assert_eq!(found, expected);
            assert_eq!(context.parents_stack().len(), 1);
        }
    }

    #[test]
    fn alternative_property_and_nth_selectors_preserve_argument_order() {
        let program = TypedStyleProgram::new(&[
            VERSION, 0,
            m::STYLE, 1,
            s::PUSH, s::NESTING, s::CLASS, 0,
            s::PUSH, s::NESTING, s::CLASS, 1,
            s::OR, 2, s::TEMPLATE, s::OF_TYPE, 0, s::DESCENDANT, s::IS, 0, s::END, m::END_STYLE, 1, 1,
            m::STYLE, 1, s::NESTING, s::EQUALS, 0, 0, s::TEMPLATE, s::OF_TYPE, 0, s::CHILD, s::NTH, 4, 2,
            s::NTH_LAST, 1, 6, s::END, m::END_STYLE, 1, 1,
        ], TypedStyleImports {
            strings: &[":pressed", ":checked"], identities: &[<Border as ObjectType>::IDENTITY],
            properties: &[is_enabled], selector_values: &[enabled], ..TypedStyleImports::EMPTY
        });
        let built = theme_of(&program.build(&context()).unwrap());
        for (i, (steps, split)) in [(OR, 1), (EQUALS, 2)].into_iter().enumerate() {
            let before = build_selector(&steps[..split]);
            let template = Selectors::template(before);
            let border = Selectors::of_type_identity(Some(template), <Border as ObjectType>::IDENTITY);
            let expected = steps[split..].iter().fold(Some(border), selector_step).unwrap();
            assert_eq!(nested_style(built.upcast_ref(), i).selector().unwrap().to_string(), expected.to_string());
        }
    }

    #[test]
    fn compiled_errors_keep_the_native_source_location_and_parent_stack() {
        let program = TypedStyleProgram::new(&[VERSION, 1, m::BASE_TEXT, 0, 6, 80],
            TypedStyleImports { strings: &["Missing"], ..TypedStyleImports::EMPTY });
        let ctx = context();
        let error = program.build(&ctx).err().unwrap();
        let original = generated_based_on(&context(), &ControlTheme::new()).unwrap_err();
        assert_eq!(error.message(), original.message());
        assert!(at_position(&error, 3, 40));
        assert_eq!(ctx.parents_stack().len(), 2);

        let program = TypedStyleProgram::new(&[VERSION, 0, m::SET_CREATED, 0, v::STATIC, 0, 10, 14],
            TypedStyleImports { strings: &["Missing"], properties: &[background], ..TypedStyleImports::EMPTY });
        assert!(at_position(&program.build(&context()).err().unwrap(), 5, 7));
    }

    #[test]
    fn invalid_streams_report_structural_errors_without_running_setters() {
        for code in [
            &[0, 1][..], &[VERSION, 1, m::TARGET, 0], &[VERSION, 1, m::SET, 0, 254],
            &[VERSION, 1, m::SET, 0, v::NULL, 254],
            &[VERSION, 1, m::END_STYLE, 0, 0], &[VERSION, 1, m::STYLE, 1, s::NOT],
            &[VERSION, 1, m::STYLE, 1, s::OR, 1], &[VERSION, 1, m::STYLE, 1, s::PUSH, s::END],
            &[VERSION, 1, m::STYLE, 1, s::OR, 0, s::END, m::END_STYLE, 0, 0],
            &[VERSION, 1, m::STYLE, 1, s::PUSH, s::PUSH, s::NESTING, s::OR, 2, s::END, m::END_STYLE, 0, 0],
            &[VERSION, 1, m::STYLE, 1, s::CHILD, s::END, m::END_STYLE, 0, 0],
            &[VERSION, 1, m::STYLE, 0, m::TARGET, 0], &[VERSION, 1, m::STYLE, 1],
            &[VERSION, 1, m::SET, 0, v::TEMPLATE, 9], &[VERSION, 1, m::SET, 0, v::DOUBLE, 255],
        ] {
            let program = TypedStyleProgram::new(code, TypedStyleImports {
                properties: &[padding], ..TypedStyleImports::EMPTY
            });
            let ctx = context();
            let error = program.build(&ctx).err().unwrap();
            assert!(error.message().contains("Invalid compiled XAML control theme"), "{}", error.message());
            assert_eq!(ctx.parents_stack().len(), 1);
        }
    }
}

#[test]
fn construction_static_resource_uses_the_registered_setter_and_its_source_position() {
    use crate::xaml_il::runtime::compiled::{ConstructionImport as Import, ConstructionImports, ConstructionInput, ConstructionProgram};
    use ferroui_markup::construction_opcodes as op;
    static PROGRAM: ConstructionProgram = ConstructionProgram {
        code: &[op::STATIC_RESOURCE, 0, 0, 0, 1, 21, 60],
        imports: &ConstructionImports { strings: &["Accent"], operations: &[
            Import::Property(|| SolidColorBrush::color_property()),
            Import::ResourceSetter(|target, value, line, position| {
                assert_eq!((line, position), (21, 60));
                assign_resource_value(target, SolidColorBrush::color_property(), value, &ResourceChoice { line, position, ..COLOR_CHOICE }, None)
            }),
        ] },
    };
    let context = context();
    let brush = SolidColorBrush::new();
    let input = [ConstructionInput::Object(brush.upcast_ref::<FerroObject>())];
    PROGRAM.apply(&input, None, Some(&context)).unwrap();
    assert_eq!(brush.color(), Color::from_uint32(0xFF33_6699));
    let dictionary = ResourceDictionary::new();
    dictionary.add("Accent", Some(Rc::new(String::from("not a colour")) as BoxedValue));
    context.push_parent(to_value(dictionary));
    let error = PROGRAM.apply(&input, None, Some(&context)).unwrap_err();
    assert_eq!(error.message(), no_setter("Color", &to_object(String::from("not a colour")), 21, 60).message());
}

#[test]
fn page_style_program_preserves_literal_and_dynamic_setter_order() {
    use crate::xaml_il::runtime::compiled::{ConstructionImport as Import, ConstructionImports, ConstructionInput, ConstructionProgram};
    use ferroui_markup::construction_opcodes as op;
    static PROGRAM: ConstructionProgram = ConstructionProgram {
        code: &[op::ADD_STYLE_LITERAL, 0, 0, 1, 1, 1, op::ADD_STYLE_DYNAMIC, 0, 2, 0],
        imports: &ConstructionImports { strings: &["Accent"], operations: &[
            Import::Property(|| ferroui_base::Visual::is_visible_property()),
            Import::LiteralValue(|args| Ok(to_object(args.boolean()?))),
            Import::Property(background),
        ] },
    };
    let actual = Style::new();
    let expected = Style::new();
    let context = context();
    PROGRAM.apply(&[ConstructionInput::Object(actual.upcast_ref::<FerroObject>())], None, Some(&context)).unwrap();
    let base = expected.upcast_ref::<StyleBase>();
    add_setter(base, ferroui_base::Visual::is_visible_property(), to_object(true));
    add_dynamic_resource_setter_with_parent(&context, base, background(), "Accent");
    assert_eq!(setter_properties(actual.upcast_ref::<StyleBase>()), setter_properties(base));
}

#[test]
fn page_setter_resource_evaluates_with_the_same_parent_and_source_position_as_native() {
    use crate::xaml_il::runtime::compiled::{ConstructionImport as Import, ConstructionImports, ConstructionInput, ConstructionProgram, ConstructionRegister};
    use ferroui_markup::construction_opcodes as op;

    static PROGRAM: ConstructionProgram = ConstructionProgram {
        code: &[
            op::BEGIN_PARENTED_SETTER, 0,
            op::CALL_RESULT, 1, 21, 60, 2, 1, 2, // created setter, external resource key
            op::FINISH_PARENTED_SETTER, 0, 1, 2, 3,
        ],
        imports: &ConstructionImports { strings: &[], operations: &[
            Import::Property(|| SolidColorBrush::color_property()),
            Import::Call(|args| {
                let setter = args.value::<Rc<Setter>>()?;
                let key = args.value::<&str>()?;
                let ctx = args.context()?;
                let parents = ctx.parents_stack();
                let parent = parents.last().unwrap().as_ref().unwrap().downcast_ref::<Rc<Setter>>().unwrap();
                assert!(Rc::ptr_eq(parent, setter));
                assert_eq!(setter.property().unwrap().name(), "Color");
                assert!(setter.value().is_none());
                let item = theme_value(ctx, &ThemeValue::Static { key, line: args.line, position: args.column })?;
                Ok(Some(ConstructionRegister::Value(Box::new(item))))
            }),
            Import::SetterValue(|value| Ok(value.value::<MarkupValue>()?.clone())),
        ] },
    };
    for key in ["Accent", "Missing"] {
        let actual = Style::new();
        let ctx = context();
        let outcome = PROGRAM.results(&[
            ConstructionInput::Object(actual.upcast_ref::<FerroObject>()), ConstructionInput::Value(&key),
        ], None, Some(&ctx));
        let native_ctx = context();
        let expected = Style::new();
        let setter = new_setter_with_parent(&native_ctx, SolidColorBrush::color_property());
        let native = theme_value(&native_ctx, &ThemeValue::Static { key, line: 21, position: 60 })
            .map(|item| add_setter_value_with_parent(&native_ctx, expected.upcast_ref(), &setter, item));
        assert_eq!(ctx.parents_stack().len(), native_ctx.parents_stack().len());
        assert_eq!(setter_properties(actual.upcast_ref()), setter_properties(expected.upcast_ref()));
        if key == "Missing" {
            let error = native.unwrap_err();
            let typed_error = outcome.err().expect("the missing resource must fail");
            assert_eq!(typed_error.message(), error.message());
            assert!(at_position(&typed_error, 21, 60));
        } else {
            native.unwrap();
            let mut results = outcome.unwrap();
            let created = results.reader().next_value::<Rc<Setter>>().unwrap();
            let stored = actual.upcast_ref::<StyleBase>().setters().get(0);
            assert!(std::ptr::eq(stored.as_any().unwrap().downcast_ref::<Setter>().unwrap(), &*created));
            let color = |setter: &Setter| match setter.value() {
                Some(ferroui_base::styling::SetterValue::Value(value)) => *value.downcast_ref::<Color>().unwrap(),
                _ => panic!("expected the resolved color"),
            };
            assert_eq!(color(&created), color(&setter));
        }
    }
}

/// A nested style that leaves its theme takes those nested in it along, whether an element made objects of them or not.
#[test]
fn a_nested_style_that_leaves_a_theme_of_data_and_comes_back_has_its_own_nested_styles() {
    for classes in [&["wide"][..], &["wide", "high"]] {
        let theme = data_theme();
        styled_button(&theme, classes);
        let wide = nested_style(theme.upcast_ref(), 0);
        let item = theme.children().get(0);
        assert!(theme.children().remove(item.clone()));
        assert_eq!(styled_button(&theme, &["wide", "high"]).width(), 10.0);
        // It is in no theme: a change of a style nested in it is nobody's until it is back.
        nested_style(wide.upcast_ref(), 0).set_selector(Some(Selectors::class(Some(Selectors::nesting(None)), "tall")));
        assert!(styled_button(&theme, &["wide", "high"]).height().is_nan());
        theme.children().add(item);
        let button = styled_button(&theme, &["wide", "tall"]);
        assert_eq!((button.width(), button.height()), (20.0, 30.0));
        assert!(styled_button(&theme, &["wide", "high"]).height().is_nan());
        assert!(wide.ptr_eq(&nested_style(theme.upcast_ref(), 1)));
    }
}
