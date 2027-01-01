//! Tests of the dynamic resource expression, through the bindings that
//! create it.

use super::*;
use crate::test_support::boxed;
use ferroui_base::controls::{ResourceDictionary, ResourceHostRef, ResourceKey};
use ferroui_base::data::BindingPriority;
use ferroui_base::media::{Colors, SolidColorBrush};
use ferroui_base::styling::ThemeVariant;
use ferroui_base::{FerroProperty, Ref};
use ferroui_controls::{Border, Control};
use std::rc::Rc;

fn key(text: &str) -> ResourceKey {
    text.into()
}

fn tag_text(control: &Control) -> Option<String> {
    control.tag().and_then(|v| v.downcast_ref::<String>().cloned())
}

#[test]
fn describes_itself_by_its_key() {
    use ferroui_base::data::core::UntypedBindingExpression;

    let expression = DynamicResourceExpression::new(key("Accent"), None, None, BindingPriority::Template);
    assert_eq!(expression.description(), "DynamicResource Accent");
    assert_eq!(expression.base().default_priority(), BindingPriority::Template);
    assert!(!expression.base().is_running());
    assert!(expression.resource_key() == &key("Accent"));
}

#[test]
fn publishes_the_resource_of_the_target_and_follows_its_changes() {
    let border = Border::new();
    let property: &'static FerroProperty = Control::tag_property();
    // Nothing is published before the expression is attached and started.
    let unattached = DynamicResourceExpression::new(key("text"), None, None, BindingPriority::LocalValue);
    border.resources().add("text", Some(boxed("first".to_string())));
    assert_eq!(tag_text(&border), None);
    drop(unattached);

    let expression = DynamicResourceExpression::new(key("text"), None, None, BindingPriority::LocalValue);
    let instance = border.bind_binding(property, &ExpressionBinding(expression));
    assert_eq!(tag_text(&border).as_deref(), Some("first"));

    border.resources().set("text", Some(boxed("second".to_string())));
    assert_eq!(tag_text(&border).as_deref(), Some("second"));

    // A removed resource is no value: the property falls back to its default.
    border.resources().remove(&key("text"));
    assert_eq!(tag_text(&border), None);
    border.resources().add("text", Some(boxed("third".to_string())));
    assert_eq!(tag_text(&border).as_deref(), Some("third"));

    instance.dispose();
    border.resources().set("text", Some(boxed("ignored".to_string())));
    assert_eq!(tag_text(&border), None);
}

/// A binding that instantiates one prepared expression.
struct ExpressionBinding(Rc<DynamicResourceExpression>);

impl ferroui_base::data::BindingBase for ExpressionBinding {
    fn create_instance(
        &self,
        _target: &ferroui_base::FerroObject,
        _target_property: Option<&'static FerroProperty>,
        _anchor: Option<&Ref<ferroui_base::FerroObject>>,
    ) -> Rc<dyn ferroui_base::data::BindingExpressionBase> {
        self.0.clone()
    }
}

#[test]
fn a_provider_anchor_follows_its_owner() {
    // The anchor is a dictionary that is not hosted yet.
    let dictionary = ResourceDictionary::new();
    let provider: Rc<dyn ferroui_base::controls::IResourceProvider> = dictionary.clone().into();
    let brush = SolidColorBrush::new();
    let default = brush.color();
    let property: &'static FerroProperty = SolidColorBrush::color_property();

    let expression = DynamicResourceExpression::new(
        key("accent"),
        Some(DynamicResourceAnchor::Provider(provider)),
        None,
        BindingPriority::LocalValue,
    );
    let instance = brush.bind_binding(property, &ExpressionBinding(expression));
    assert_eq!(brush.color(), default);

    // When the dictionary gets an owner, the resources of the owner are used.
    let host = Border::new();
    host.resources().add("accent", Some(boxed(Colors::RED)));
    let owner: ResourceHostRef = host.clone().into();
    dictionary.add_owner(&owner);
    assert_eq!(brush.color(), Colors::RED);

    host.resources().set("accent", Some(boxed(Colors::BLUE)));
    assert_eq!(brush.color(), Colors::BLUE);

    // Without an owner there is no value again.
    dictionary.remove_owner(&owner);
    assert_eq!(brush.color(), default);
    host.resources().set("accent", Some(boxed(Colors::RED)));
    assert_eq!(brush.color(), default);

    instance.dispose();
}

#[test]
fn the_theme_variant_of_a_theme_dictionary_overrides_the_one_of_the_host() {
    let themed = ResourceDictionary::new();
    themed.add_theme_dictionary(ThemeVariant::dark(), dictionary_with("accent", "dark"));
    themed.add_theme_dictionary(ThemeVariant::light(), dictionary_with("accent", "light"));
    let host = Border::new();
    host.resources().add_merged_dictionary(themed);

    let anchor = ResourceDictionary::new();
    let provider: Rc<dyn ferroui_base::controls::IResourceProvider> = anchor.clone().into();
    let owner: ResourceHostRef = host.clone().into();
    anchor.add_owner(&owner);

    for (variant, expected) in [(ThemeVariant::dark(), "dark"), (ThemeVariant::light(), "light")] {
        let target = Border::new();
        let property: &'static FerroProperty = Control::tag_property();
        // The target is an element without the resource; the anchor is used
        // only when the target is no resource host, so bind an object.
        let _ = (&target, property);
        let holder = Holder::new();
        let expression = DynamicResourceExpression::new(
            key("accent"),
            Some(DynamicResourceAnchor::Provider(provider.clone())),
            Some(variant),
            BindingPriority::LocalValue,
        );
        let instance = holder.bind_binding(Holder::text_property().as_property(), &ExpressionBinding(expression));
        assert_eq!(holder.text(), expected);
        instance.dispose();
    }
}

fn dictionary_with(key: &str, value: &str) -> Ref<ResourceDictionary> {
    let dictionary = ResourceDictionary::new();
    dictionary.add(key, Some(boxed(value.to_string())));
    dictionary
}

/// An object of the class model that hosts no resources.
#[repr(C)]
struct Holder {
    base: ferroui_base::FerroObject,
}

use ferroui_base::FerroObject;
ferroui_base::ferro_class!(Holder: FerroObject);
ferroui_base::ferro_impl_classes!(Holder: ferroui_base::FerroObjectImpl);

ferroui_base::ferro_properties! {
    impl Holder {
        fn text_property() -> ferroui_base::StyledProperty<String> {
            FerroProperty::register::<Holder, _>("Text", String::new())
        }
    }
}

impl Holder {
    fn new() -> Ref<Self> {
        ferroui_base::instantiate(Self { base: ferroui_base::FerroObject::construct() })
    }

    fn text(&self) -> String {
        self.get_value(Self::text_property())
    }
}

#[test]
fn an_element_or_host_anchor_is_the_resource_host() {
    let host = Border::new();
    host.resources().add("text", Some(boxed("from element".to_string())));

    let holder = Holder::new();
    let expression = DynamicResourceExpression::new(
        key("text"),
        Some(DynamicResourceAnchor::Element(host.clone().upcast())),
        None,
        BindingPriority::LocalValue,
    );
    let instance = holder.bind_binding(Holder::text_property().as_property(), &ExpressionBinding(expression));
    assert_eq!(holder.text(), "from element");
    instance.dispose();

    let holder = Holder::new();
    let expression = DynamicResourceExpression::new(
        key("text"),
        Some(DynamicResourceAnchor::Host(host.clone().into())),
        None,
        BindingPriority::LocalValue,
    );
    let _instance = holder.bind_binding(Holder::text_property().as_property(), &ExpressionBinding(expression));
    assert_eq!(holder.text(), "from element");
    host.resources().set("text", Some(boxed("changed".to_string())));
    assert_eq!(holder.text(), "changed");

    // A resource of another type than the property is not a value for it.
    host.resources().set("text", Some(boxed(Colors::RED)));
    assert_eq!(holder.text(), "");
}

/// An expression follows a styled element with `resources_changed` (and `actual_theme_variant_changed`
/// when the resolved key varies by theme), adding and removing handlers itself: none is left when it
/// stops, in whatever order the expressions of an element stop, or when it is released while it runs.
#[test]
fn an_expression_takes_its_handlers_out_of_the_element_it_follows() {
    let border = Border::new();
    let light = ResourceDictionary::new();
    light.add("text", Some(boxed("first".to_string())));
    light.add("width", Some(boxed(12.0_f64)));
    border.resources().add_theme_dictionary(ThemeVariant::default(), light.clone());
    border.resources().add("flat", Some(boxed("static".to_string())));
    let before = border.resource_handler_counts();
    let after = |expressions: usize| (before.0 + expressions, before.1 + expressions);

    // The element is the target.
    let bind = |resource: &str, property: &'static FerroProperty| {
        let expression = DynamicResourceExpression::new(key(resource), None, None, BindingPriority::LocalValue);
        border.bind_binding(property, &ExpressionBinding(expression))
    };
    let tag = bind("text", Control::tag_property());
    assert_eq!(border.resource_handler_counts(), after(1));
    let width = bind("width", ferroui_base::layout::Layoutable::width_property().as_property());
    assert_eq!(border.resource_handler_counts(), after(2));
    assert_eq!(border.width(), 12.0);
    tag.dispose();
    assert_eq!(border.resource_handler_counts(), after(1));
    // The one that is left still follows the element.
    light.set("text", Some(boxed("second".to_string())));
    light.set("width", Some(boxed(24.0_f64)));
    assert_eq!(border.width(), 24.0);
    assert_eq!(tag_text(&border), None);
    width.dispose();
    assert_eq!(border.resource_handler_counts(), before);
    // Stopped twice is stopped.
    width.dispose();
    assert_eq!(border.resource_handler_counts(), before);

    // A theme-invariant flat resource registers only `resources_changed`, skipping `actual_theme_variant_changed`.
    let flat = bind("flat", Control::tag_property());
    assert_eq!(border.resource_handler_counts(), (before.0 + 1, before.1));
    flat.dispose();
    assert_eq!(border.resource_handler_counts(), before);

    // The element is the anchor of an expression of another object, which is released while the expression
    // runs.
    let holder = Holder::new();
    let expression = DynamicResourceExpression::new(
        key("text"),
        Some(DynamicResourceAnchor::Element(border.clone().upcast())),
        None,
        BindingPriority::LocalValue,
    );
    let weak = Rc::downgrade(&expression);
    drop(holder.bind_binding(Holder::text_property().as_property(), &ExpressionBinding(expression)));
    assert_eq!(holder.text(), "second");
    assert_eq!(border.resource_handler_counts(), after(1));
    drop(holder);
    assert!(weak.upgrade().is_none());
    assert_eq!(border.resource_handler_counts(), before);

    // An element that is gone before its expression stops has nothing to take a handler out of.
    let host = Border::new();
    host.resources().add("text", Some(boxed("of the host".to_string())));
    let holder = Holder::new();
    let expression = DynamicResourceExpression::new(
        key("text"),
        Some(DynamicResourceAnchor::Element(host.clone().upcast())),
        None,
        BindingPriority::LocalValue,
    );
    let instance = holder.bind_binding(Holder::text_property().as_property(), &ExpressionBinding(expression));
    assert_eq!(holder.text(), "of the host");
    drop(host);
    instance.dispose();
}

// --- `{DynamicResource Key}` on a brush-typed property, applied as the
// --- compiler's binding setter applies it: `target.Bind(property, binding)`.

mod brush_property {
    use super::*;
    use crate::markup_extensions::DynamicResourceExtension;
    use crate::test_support::TestServiceProvider;
    use ferroui_base::data::BindingExpressionBase;
    use ferroui_base::media::{Brushes, Color, IBrush};
    use ferroui_base::BoxedValue;

    fn background_color(border: &Border) -> Option<Color> {
        border.background().map(|brush| brush.as_solid_color_brush().expect("a solid color brush").color())
    }

    /// Provides the extension for `Background` of `border` (target and
    /// parent stack as the compiler passes them) and binds the result.
    fn bind_background(border: &Ref<Border>, key: &str, parents: Vec<BoxedValue>) -> Rc<dyn BindingExpressionBase> {
        let property: &'static FerroProperty = Border::background_property();
        let mut stack = parents;
        stack.push(boxed(border.clone()));
        let sp = TestServiceProvider::new()
            .with_parents(stack)
            .with_target(Some(boxed(border.clone())), Some(boxed(property)))
            .sp();
        let binding = DynamicResourceExtension::with_resource_key(Some(boxed(key.to_string()))).provide_value(&sp);
        border.bind_binding(property, &binding)
    }

    #[test]
    fn a_brush_object_resource_reaches_the_property() {
        let border = Border::new();
        let brush = SolidColorBrush::with_color(Colors::RED);
        border.resources().add("brush", Some(boxed(brush.clone())));

        let _expression = bind_background(&border, "brush", vec![]);
        assert_eq!(background_color(&border), Some(Colors::RED));
        // It is the resource itself, not a copy: a change of the brush shows.
        brush.set_color(Colors::BLUE);
        assert_eq!(background_color(&border), Some(Colors::BLUE));
    }

    #[test]
    fn brush_resources_of_every_boxing_form_reach_the_property() {
        let immutable: Rc<dyn IBrush> = Brushes::red();
        let resources: Vec<(&str, BoxedValue)> = vec![
            ("object handle", boxed(SolidColorBrush::with_color(Colors::RED))),
            ("contract handle", boxed(immutable.clone())),
            // What markup creates for `<SolidColorBrush>#..</SolidColorBrush>`: the handle of
            // the concrete immutable brush, which is a brush only through its registered cast.
            ("concrete immutable brush handle", boxed(Brushes::red())),
            ("nullable concrete immutable brush handle", boxed(Some(Brushes::red()))),
            ("nullable contract handle", boxed(Some(immutable))),
            ("color", boxed(Colors::RED)),
        ];
        for (form, resource) in resources {
            let border = Border::new();
            border.resources().add("brush", Some(resource));
            let _expression = bind_background(&border, "brush", vec![]);
            assert_eq!(background_color(&border), Some(Colors::RED), "{form}");
        }
    }

    #[test]
    fn a_resource_added_after_the_binding_reaches_the_property() {
        let border = Border::new();
        let _expression = bind_background(&border, "brush", vec![]);
        assert_eq!(background_color(&border), None);

        border.resources().add("brush", Some(boxed(SolidColorBrush::with_color(Colors::RED))));
        assert_eq!(background_color(&border), Some(Colors::RED));

        border.resources().set("brush", Some(boxed(SolidColorBrush::with_color(Colors::BLUE))));
        assert_eq!(background_color(&border), Some(Colors::BLUE));
    }

    #[test]
    fn a_removed_resource_clears_the_property() {
        let border = Border::new();
        border.resources().add("brush", Some(boxed(SolidColorBrush::with_color(Colors::RED))));
        let expression = bind_background(&border, "brush", vec![]);
        assert_eq!(background_color(&border), Some(Colors::RED));

        border.resources().remove(&key("brush"));
        assert_eq!(background_color(&border), None);

        // After the binding is disposed nothing arrives any more.
        expression.dispose();
        border.resources().add("brush", Some(boxed(SolidColorBrush::with_color(Colors::RED))));
        assert_eq!(background_color(&border), None);
    }

    #[test]
    fn a_resource_of_a_parent_reaches_the_property() {
        let parent = Border::new();
        parent.resources().add("brush", Some(boxed(SolidColorBrush::with_color(Colors::RED))));
        let border = Border::new();
        parent.set_child(&border);

        let _expression = bind_background(&border, "brush", vec![boxed(parent.clone())]);
        assert_eq!(background_color(&border), Some(Colors::RED));
    }

    #[test]
    fn a_resource_of_the_application_reaches_a_non_element_target_through_the_anchor() {
        let application = ferroui_controls::Application::new();
        application.resources().add("accent", Some(boxed(Colors::RED)));

        // The target is a brush (it hosts no resources): the nearest resource
        // host above the place the resource is used is the application.
        let brush = SolidColorBrush::new();
        let property: &'static FerroProperty = SolidColorBrush::color_property();
        let sp = TestServiceProvider::new()
            .with_parents(vec![boxed(application.clone())])
            .with_target(Some(boxed(brush.clone())), Some(boxed(property)))
            .sp();
        let binding = DynamicResourceExtension::with_resource_key(Some(boxed("accent".to_string()))).provide_value(&sp);
        let _expression = brush.bind_binding(property, &binding);
        assert_eq!(brush.color(), Colors::RED);

        application.resources().set("accent", Some(boxed(Colors::BLUE)));
        assert_eq!(brush.color(), Colors::BLUE);
    }

    #[test]
    fn a_theme_variant_change_selects_the_resource_of_the_new_variant() {
        let border = Border::new();
        let themed = ResourceDictionary::new();
        let dark = ResourceDictionary::new();
        dark.add("brush", Some(boxed(SolidColorBrush::with_color(Colors::BLUE))));
        let light = ResourceDictionary::new();
        light.add("brush", Some(boxed(SolidColorBrush::with_color(Colors::RED))));
        themed.add_theme_dictionary(ThemeVariant::dark(), dark);
        themed.add_theme_dictionary(ThemeVariant::light(), light);
        border.resources().add_merged_dictionary(themed);

        border.set_value(ThemeVariant::requested_theme_variant_property(), Some(ThemeVariant::light()));
        let _expression = bind_background(&border, "brush", vec![]);
        assert_eq!(background_color(&border), Some(Colors::RED));

        border.set_value(ThemeVariant::requested_theme_variant_property(), Some(ThemeVariant::dark()));
        assert_eq!(background_color(&border), Some(Colors::BLUE));

        border.set_value(ThemeVariant::requested_theme_variant_property(), Some(ThemeVariant::light()));
        assert_eq!(background_color(&border), Some(Colors::RED));
    }
}

// --- an element attached to a tree: its dynamic resources look up once ----

mod attachment {
    use super::*;
    use ferroui_base::diagnostics::perf_counters::{self, PerfCounter as C};
    use ferroui_base::{StyledElement, StyledElementImpl};

    /// A styled element that is the root of a logical tree.
    #[repr(C)]
    struct Root {
        base: StyledElement,
    }

    ferroui_base::ferro_class!(Root: StyledElement);
    ferroui_base::ferro_impl_classes!(Root: ferroui_base::FerroObjectImpl);

    #[ferroui_base::ferro_override]
    impl StyledElementImpl for Root {
        fn is_logical_root(_this: &Self) -> bool {
            true
        }
    }

    impl Root {
        fn new() -> Ref<Self> {
            ferroui_base::instantiate(Self { base: StyledElement::construct() })
        }
    }

    /// A group of four borders whose tags are the dynamic resource `text`,
    /// started while the group is in no tree.
    fn group() -> (Ref<Border>, Vec<Ref<Border>>) {
        let group = Border::new();
        let borders: Vec<_> = (0..4)
            .map(|_| {
                let border = Border::new();
                group.logical_children().add(border.clone().upcast());
                let expression = DynamicResourceExpression::new(key("text"), None, None, BindingPriority::LocalValue);
                let _ = border.bind_binding(Control::tag_property(), &ExpressionBinding(expression));
                assert_eq!(tag_text(&border), None);
                border
            })
            .collect();
        (group, borders)
    }

    fn tags(borders: &[Ref<Border>]) -> Vec<Option<String>> {
        borders.iter().map(|border| tag_text(border)).collect()
    }

    fn all(text: Option<&str>) -> Vec<Option<String>> {
        vec![text.map(str::to_string); 4]
    }

    #[test]
    fn the_attachment_of_a_subtree_looks_each_resource_up_once() {
        let root = Root::new();
        root.resources().add("text", Some(boxed("root".to_string())));
        let (group, borders) = group();

        let before = perf_counters::snapshot();
        root.logical_children().add(group.clone().upcast());
        let counted = perf_counters::snapshot().since(&before);
        assert_eq!(tags(&borders), all(Some("root")));
        if perf_counters::ENABLED {
            assert_eq!(counted.get(C::DynamicResourceLookups), 4);
            assert_eq!(counted.get(C::DynamicResourceNotificationsSeen), 0);
        }

        // A change of the resources after the attachment is newer.
        root.resources().set("text", Some(boxed("changed".to_string())));
        assert_eq!(tags(&borders), all(Some("changed")));

        // Out of the tree the resource of the root is not visible.
        root.logical_children().remove(&group.clone().upcast());
        assert_eq!(tags(&borders), all(None));
    }

    #[test]
    fn a_resource_looked_up_for_the_inherited_theme_variant_is_not_looked_up_again() {
        let root = Root::new();
        let themed = ResourceDictionary::new();
        themed.add_theme_dictionary(ThemeVariant::dark(), dictionary_with("text", "dark"));
        themed.add_theme_dictionary(ThemeVariant::light(), dictionary_with("text", "light"));
        root.resources().add_merged_dictionary(themed);
        root.set_value(ThemeVariant::requested_theme_variant_property(), Some(ThemeVariant::dark()));
        let (group, borders) = group();

        // The theme variant the borders inherit when the group is attached
        // looks the resources up; the notification of the attachment, made
        // before, does not look them up again.
        let before = perf_counters::snapshot();
        root.logical_children().add(group.clone().upcast());
        let counted = perf_counters::snapshot().since(&before);
        assert_eq!(tags(&borders), all(Some("dark")));
        if perf_counters::ENABLED {
            assert_eq!(counted.get(C::DynamicResourceLookups), 4);
            assert_eq!(counted.get(C::DynamicResourceNotificationsSeen), 4);
        }

        root.set_value(ThemeVariant::requested_theme_variant_property(), Some(ThemeVariant::light()));
        assert_eq!(tags(&borders), all(Some("light")));

        root.logical_children().remove(&group.clone().upcast());
        assert_eq!(tags(&borders), all(None));
    }

    /// A resource that comes to depend on the theme while an element has it (DEVIATIONS.md, Styling): a setter keeps the place at which it began to give its
    /// value, and an expression, which listens to the theme from then on, is told after the others.
    #[test]
    fn a_setter_whose_resource_comes_to_depend_on_the_theme_keeps_its_place() {
        use crate::markup_extensions::DynamicResourceExtension;
        use ferroui_base::layout::Layoutable;
        use ferroui_base::styling::{Selectors, Setter, Style};
        use std::cell::RefCell;

        let properties: [&'static FerroProperty; 2] = [Layoutable::min_width_property().as_property(), Layoutable::min_height_property().as_property()];
        let told_of_the_theme = |by_setters: bool| {
            let root = Root::new();
            root.set_value(ThemeVariant::requested_theme_variant_property(), Some(ThemeVariant::dark()));
            let (dark, light) = (ResourceDictionary::new(), ResourceDictionary::new());
            dark.add_value("second", 2.0_f64);
            light.add_value("second", 4.0_f64);
            root.resources().add_theme_dictionary(ThemeVariant::dark(), dark.clone());
            root.resources().add_theme_dictionary(ThemeVariant::light(), light.clone());
            root.resources().add_value("first", 1.0_f64);

            let border = Border::new();
            let bindings = ["first", "second"].map(|name| DynamicResourceExtension::with_resource_key(Some(boxed(name.to_string()))));
            if by_setters {
                let style = Style::with_selector(Selectors::of_type::<Border>());
                properties.into_iter().zip(bindings).for_each(|(property, binding)| style.add_setter(Setter::new_binding_base(property, binding)));
                root.styles().add(&style);
            } else {
                properties.into_iter().zip(&bindings).for_each(|(property, binding)| drop(border.bind_binding(property, &**binding)));
            }
            root.logical_children().add(border.clone().upcast());
            border.apply_styling();
            let sizes = || (border.min_width(), border.min_height());
            assert_eq!(sizes(), (1.0, 2.0));

            let told: Rc<RefCell<Vec<usize>>> = Rc::default();
            let _listeners = [0, 1].map(|at| {
                let told = told.clone();
                border.property_changed_for(properties[at].id(), move |_| told.borrow_mut().push(at))
            });
            // From here on the theme dictionaries have the first one too.
            dark.add_value("first", 5.0_f64);
            light.add_value("first", 6.0_f64);
            assert!(root.resources().remove(&key("first")));
            assert_eq!((sizes(), told.take()), ((5.0, 2.0), vec![0]));
            root.set_value(ThemeVariant::requested_theme_variant_property(), Some(ThemeVariant::light()));
            assert_eq!(sizes(), (6.0, 4.0));
            told.take()
        };
        assert_eq!((told_of_the_theme(true), told_of_the_theme(false)), (vec![0, 1], vec![1, 0]));
    }
}
