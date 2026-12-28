//! What a static resource of compiled markup finds in the objects around it (docs/xaml-themes.md, 2.7), beside what the
//! extension finds with the services of the same place, which asks every parent. Not from upstream.

use crate::support::app::styled_window_application;
use ferroui_base::controls::{ResourceDictionary, ResourceKey, ResourceProvider, ResourceProviderImpl, ResourceValue};
use ferroui_base::media::{Colors, IBrush};
use ferroui_base::metadata::{IServiceProvider, MarkupValue};
use ferroui_base::styling::{Style, Styles, ThemeVariant};
use ferroui_base::{ferro_class, ferro_class_info, ferro_impl_classes, instantiate, BoxedValue, FerroObject, FerroObjectImpl, Ref, UnsetValueType};
use ferroui_controls::{Application, Border, Window};
use ferroui_markup_xaml::markup_extensions::StaticResourceExtension;
use ferroui_markup_xaml::xaml_il::runtime::compiled as rt;
use ferroui_markup_xaml::xaml_il::runtime::XamlIlContext;
use ferroui_markup_xaml::XamlLoadError;
use std::any::{Any, TypeId};
use std::rc::Rc;

/// The services of a context, for who is not told that they are those of one.
struct Services(Rc<XamlIlContext>);

impl IServiceProvider for Services {
    fn get_service(&self, service_type: TypeId) -> Option<Rc<dyn Any>> {
        self.0.get_service(service_type)
    }
}

/// A provider of an application that says it has no resources, and answers.
#[repr(C)]
pub struct Answers {
    base: ResourceProvider,
}

ferro_class!(Answers: ResourceProvider);
ferro_impl_classes!(Answers: FerroObjectImpl);
ferro_class_info!(Answers { new: Answers::new });

impl Answers {
    pub fn new() -> Ref<Self> {
        instantiate(Self { base: ResourceProvider::construct() })
    }
}

impl ResourceProviderImpl for Answers {
    fn has_resources(_this: &Self) -> bool {
        false
    }

    fn try_get_resource(_this: &Self, key: &ResourceKey, _theme: Option<&ThemeVariant>) -> Option<ResourceValue> {
        (key.as_str() == Some("Tone")).then(red)
    }
}

fn red() -> ResourceValue {
    Some(Rc::new(Colors::RED) as BoxedValue)
}

/// The color of the brush that was found, "unset" where the element looks once more when it is initialized, or the text of the error.
fn said(found: Result<MarkupValue, XamlLoadError>) -> String {
    match found {
        Ok(value) => {
            let value = value.expect("a value");
            if value.is::<UnsetValueType>() {
                return "unset".to_string();
            }
            let brush = value.downcast_ref::<Rc<dyn IBrush>>().expect("a brush");
            brush.as_solid_color_brush().expect("a solid color brush").color().to_string()
        }
        Err(error) => error.message().to_string(),
    }
}

/// `{StaticResource Tone}` for the background of an element in `parent`: as compiled markup looks it up, and with the services.
fn found_in(parent: &Ref<FerroObject>) -> [String; 2] {
    let background = Border::background_property().as_property();
    let context = rt::create_context(None, None, &[]);
    rt::push_parent(&context, parent);
    rt::push_parent(&context, &Border::new());
    let direct = rt::static_resource_value(&context, background, "Tone", 5, 7);
    context.set_target_property(rt::property_value(background));
    let services: Rc<dyn IServiceProvider> = Rc::new(Services(context.clone()));
    let provided = StaticResourceExtension::__markup_new_1(rt::string_object("Tone")).provide_value(&services);
    [said(direct), said(rt::invoked(provided, 5, 7).map(rt::to_value))]
}

/// An element that has neither a dictionary nor styles is not asked for a resource. Every other parent is, also one that says
/// it has no resources: the styles of an element say so when their dictionary has nothing of its own and merges another one.
#[test]
fn a_static_resource_is_found_in_every_parent_that_answers() {
    let _app = styled_window_application();
    let own = || {
        let dictionary = ResourceDictionary::new();
        dictionary.add("Tone", red());
        dictionary
    };
    let merges = || {
        let dictionary = ResourceDictionary::new();
        dictionary.merged_dictionaries().add(own().into());
        dictionary
    };
    let answers = || {
        let dictionary = ResourceDictionary::new();
        dictionary.merged_dictionaries().add(Answers::new().into());
        dictionary
    };
    let of_styles = |dictionary: Ref<ResourceDictionary>| {
        let border = Border::new();
        border.styles().set_resources(dictionary);
        border.upcast::<FerroObject>()
    };
    let of_a_style = |dictionary: Ref<ResourceDictionary>| {
        let (border, style) = (Border::new(), Style::new());
        style.set_resources(dictionary);
        border.styles().add(&style);
        border.upcast::<FerroObject>()
    };
    let of_an_element = |dictionary: Ref<ResourceDictionary>| {
        let border = Border::new();
        border.set_resources(dictionary);
        border.upcast::<FerroObject>()
    };
    let window = |dictionary: Ref<ResourceDictionary>| {
        let window = Window::new();
        window.styles().set_resources(dictionary);
        window.upcast::<FerroObject>()
    };
    let styles = |dictionary: Ref<ResourceDictionary>| {
        let styles = Styles::new();
        styles.set_resources(dictionary);
        styles.upcast::<FerroObject>()
    };
    let style = |dictionary: Ref<ResourceDictionary>| {
        let style = Style::new();
        style.set_resources(dictionary);
        style.upcast::<FerroObject>()
    };
    let application = |dictionary: Ref<ResourceDictionary>| {
        let application = Application::current().expect("the application");
        application.set_resources(dictionary);
        application.upcast::<FerroObject>()
    };
    let parents: [(&str, &dyn Fn(Ref<ResourceDictionary>) -> Ref<FerroObject>); 8] = [
        ("an element", &of_an_element),
        ("the styles of an element", &of_styles),
        ("a style of an element", &of_a_style),
        ("the styles of a window", &window),
        ("styles", &styles),
        ("a style", &style),
        ("the application", &application),
        ("a dictionary", &|dictionary| dictionary.upcast::<FerroObject>()),
    ];
    let red = Colors::RED.to_string();
    for (parent, with) in parents {
        for (has, dictionary) in [("a resource", own()), ("a dictionary that is merged", merges()), ("a provider that answers itself", answers())] {
            assert_eq!(found_in(&with(dictionary)), [red.as_str(), red.as_str()], "{parent} with {has}");
        }
    }
    assert_eq!(found_in(&Border::new().upcast::<FerroObject>()), ["unset", "unset"]);
}
