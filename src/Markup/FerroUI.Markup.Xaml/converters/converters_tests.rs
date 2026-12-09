//! Tests of the type converters. Ports of the parts of the upstream
//! converter tests that do not load markup
//! (`Converters/PointsListTypeConverterTests.cs`,
//! `Converters/FerroPropertyConverterTest.cs`), and direct tests.

use super::*;
use crate::templates::ControlTemplate;
use crate::test_support::{boxed, TestAssetLoader, TestServiceProvider};
use crate::xaml_il::runtime::IFerroXamlIlParentStackProvider;
use crate::{register_types, IXamlTypeResolver, XamlLoadError};
use ferroui_base::animation::SignedDuration;
use ferroui_base::data::converters::IValueConverter;
use ferroui_base::data::core::expression_nodes::CastTarget;
use ferroui_base::data::core::ValueType;
use ferroui_base::media::{Brushes, Color, Colors, FontFamily, IBrush, SolidColorBrush};
use ferroui_base::metadata::{from_markup_value, into_markup_value, service, IServiceProvider, MarkupTyped};
use ferroui_base::styling::{Selectors, Style};
use ferroui_base::utilities::Uri;
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_properties, ferro_static_type, instantiate, AttachedProperty, BoxedValue,
    FerroObjectImpl, FerroProperty, Point, Ref, StaticType, StyledElement, StyledElementImpl, StyledProperty, TypeInfo,
};
use ferroui_controls::Button;
use std::any::{Any, TypeId};
use std::rc::Rc;

fn convert(converter: &dyn TypeConverter, text: &str) -> Result<Option<BoxedValue>, XamlLoadError> {
    converter.convert_from(None, None, Some(&boxed(text.to_string())))
}

fn context(provider: Rc<TestServiceProvider>) -> Rc<dyn ITypeDescriptorContext> {
    ServiceProviderTypeDescriptorContext::new(provider.sp())
}

// --- The contract ----------------------------------------------------------

struct Plain;

impl TypeConverter for Plain {}

#[test]
fn the_base_converter_converts_from_nothing_and_to_text() {
    let converter = Plain;
    assert!(!converter.can_convert_from(None, ValueType::of::<String>()));
    let error = converter.convert_from(None, None, Some(&boxed(1i32))).unwrap_err();
    assert_eq!(error.message(), "TypeConverter cannot convert from i32.");
    assert_eq!(converter.convert_from(None, None, None).unwrap_err().message(), "TypeConverter cannot convert from (null).");

    assert!(converter.can_convert_to(None, ValueType::of::<String>()));
    assert!(!converter.can_convert_to(None, ValueType::of::<i32>()));
    let text = converter.convert_to(None, None, Some(&boxed("x".to_string())), ValueType::of::<String>()).unwrap();
    assert_eq!(text.unwrap().downcast_ref::<String>().unwrap(), "x");
    assert!(converter.convert_to(None, None, Some(&boxed(1i32)), ValueType::of::<i32>()).is_err());
}

#[test]
fn every_text_converter_converts_from_text_only() {
    let converters: Vec<Rc<dyn TypeConverter>> = vec![
        BitmapTypeConverter::new(),
        FerroPropertyTypeConverter::new(),
        FerroUriTypeConverter::new(),
        FontFamilyTypeConverter::new(),
        IconTypeConverter::new(),
        PointsListTypeConverter::new(),
        TimeSpanTypeConverter::new(),
    ];
    for converter in converters {
        assert!(converter.can_convert_from(None, ValueType::of::<String>()));
        assert!(!converter.can_convert_from(None, ValueType::of::<i32>()));
    }
}

// --- PointsListTypeConverter ----------------------------------------------

#[test]
fn points_list_type_converter_should_parse() {
    for input in ["1,2 3,4", "1 2 3 4", "1 2,3 4", "1,2,3,4"] {
        let conv = PointsListTypeConverter::new();
        let points = convert(&*conv, input).unwrap().unwrap();
        let points = points.downcast_ref::<Vec<Point>>().unwrap();
        assert_eq!(points.len(), 2, "{input}");
        assert_eq!(points[0], Point::new(1.0, 2.0));
        assert_eq!(points[1], Point::new(3.0, 4.0));
    }
}

#[test]
fn points_list_type_converter_rejects_malformed_lists() {
    let conv = PointsListTypeConverter::new();
    assert!(convert(&*conv, "").unwrap().unwrap().downcast_ref::<Vec<Point>>().unwrap().is_empty());
    assert_eq!(convert(&*conv, "1,2,3").unwrap_err().message(), "Invalid PointsList.");
    assert!(convert(&*conv, "1,a").is_err());
    assert!(conv.convert_from(None, None, Some(&boxed(5i32))).is_err());
    assert!(PointsListTypeConverter::parse("1 2").unwrap() == vec![Point::new(1.0, 2.0)]);
}

// --- TimeSpanTypeConverter ------------------------------------------------

#[test]
fn time_span_type_converter_accepts_seconds_and_time_spans() {
    let conv = TimeSpanTypeConverter::new();
    let value = |text: &str| *convert(&*conv, text).unwrap().unwrap().downcast_ref::<SignedDuration>().unwrap();
    assert_eq!(value("0.25"), SignedDuration::from_seconds(0.25));
    assert_eq!(value("2"), SignedDuration::from_seconds(2.0));
    assert_eq!(value("0:0:1.5"), SignedDuration::from_seconds(1.5));
    assert_eq!(value("00:01:00"), SignedDuration::from_seconds(60.0));
    assert!(convert(&*conv, "abc").is_err());
    assert!(convert(&*conv, "1:xx").is_err());
}

/// Not from upstream (C5 of #423): a time span converts to the other Rust form of a time
/// span, `Duration`, unless it is negative (decision O2 of docs/idiomatic-rust-signatures.md).
#[test]
fn time_span_type_converter_converts_to_a_duration() {
    use std::time::Duration;

    register_types();
    let conv = TimeSpanTypeConverter::new();
    let duration = ValueType::of::<Duration>();
    let nullable = ValueType::of::<Option<Duration>>();
    assert!(conv.can_convert_to(None, duration) && conv.can_convert_to(None, nullable));
    assert!(conv.can_convert_to(None, ValueType::of::<String>()));
    assert!(!conv.can_convert_to(None, ValueType::of::<i32>()));

    let to = |value: BoxedValue, destination: ValueType| conv.convert_to(None, None, Some(&value), destination);
    let value = |converted: Result<Option<BoxedValue>, XamlLoadError>| *converted.unwrap().unwrap().downcast_ref::<Duration>().unwrap();
    assert_eq!(value(to(boxed(SignedDuration::from_seconds(1.5)), duration)), Duration::from_millis(1500));
    assert_eq!(value(to(boxed("0:0:2".to_string()), duration)), Duration::from_secs(2));
    assert_eq!(value(to(boxed("0.25".to_string()), duration)), Duration::from_millis(250));
    assert_eq!(value(to(boxed(Duration::from_secs(3)), duration)), Duration::from_secs(3));
    let some = to(boxed(SignedDuration::from_seconds(4.0)), nullable).unwrap().unwrap();
    assert_eq!(some.downcast_ref::<Option<Duration>>(), Some(&Some(Duration::from_secs(4))));
    let none = conv.convert_to(None, None, None, nullable).unwrap().unwrap();
    assert_eq!(none.downcast_ref::<Option<Duration>>(), Some(&None));

    // A negative time span is not a duration: an error, never zero.
    let error = to(boxed(SignedDuration::from_seconds(-1.0)), duration).unwrap_err();
    assert_eq!(error.message(), "The TimeSpan -00:00:01 is negative and cannot be converted to a Duration.");
    assert!(to(boxed("-0:0:1".to_string()), nullable).is_err());
    assert!(to(boxed("abc".to_string()), duration).is_err());
    assert!(to(boxed(1i32), duration).is_err());

    // To text, as every converter.
    let text = to(boxed(SignedDuration::from_seconds(1.0)), ValueType::of::<String>()).unwrap().unwrap();
    assert_eq!(text.downcast_ref::<String>().map(String::as_str), Some("00:00:01"));
}

// --- FerroUriTypeConverter ------------------------------------------------

#[test]
fn uri_type_converter_keeps_rooted_paths_relative() {
    let conv = FerroUriTypeConverter::new();
    let value = |text: &str| convert(&*conv, text).unwrap().unwrap().downcast_ref::<Uri>().unwrap().clone();

    assert!(!value("/Assets/icon.png").is_absolute_uri());
    assert_eq!(value("/Assets/icon.png").original_string(), "/Assets/icon.png");
    assert!(!value("Assets/icon.png").is_absolute_uri());
    assert!(value("ferres://app/Assets/icon.png").is_absolute_uri());
    assert_eq!(value("ferres://app/Assets/icon.png").scheme(), "ferres");

    // Anything that is not text converts to null.
    assert_eq!(conv.convert_from(None, None, Some(&boxed(1i32))), Ok(None));
    assert_eq!(conv.convert_from(None, None, None), Ok(None));
    // A scheme without a rest is not a URI.
    assert_eq!(convert(&*conv, "http:").unwrap_err().message(), "Unable to parse URI: http:");
}

/// Not from upstream (C5 of #423): a URI converts to the other Rust forms of a URI, `UriRef`
/// and `url::Url`; a relative reference is not a `Url` (section 3.5 of
/// docs/idiomatic-rust-signatures.md).
#[test]
fn uri_type_converter_converts_to_a_uri_ref_and_a_url() {
    use ferroui_base::utilities::{UriKind, UriRef};
    use url::Url;

    register_types();
    let conv = FerroUriTypeConverter::new();
    let (reference, url) = (ValueType::of::<UriRef>(), ValueType::of::<Url>());
    let (nullable_reference, nullable_url) = (ValueType::of::<Option<UriRef>>(), ValueType::of::<Option<Url>>());
    for destination in [reference, url, nullable_reference, nullable_url, ValueType::of::<String>()] {
        assert!(conv.can_convert_to(None, destination), "{destination}");
    }
    assert!(!conv.can_convert_to(None, ValueType::of::<i32>()));

    let to = |value: BoxedValue, destination: ValueType| conv.convert_to(None, None, Some(&value), destination);
    let as_reference = |converted: Result<Option<BoxedValue>, XamlLoadError>| {
        converted.unwrap().unwrap().downcast_ref::<UriRef>().cloned().unwrap()
    };
    let as_url = |converted: Result<Option<BoxedValue>, XamlLoadError>| {
        converted.unwrap().unwrap().downcast_ref::<Url>().map(|url| url.as_str().to_string()).unwrap()
    };

    // Text and a `Uri` convert to the reference of the same text, with the rule of markup.
    assert_eq!(as_reference(to(boxed("/Assets/icon.png".to_string()), reference)), UriRef::Relative("/Assets/icon.png".into()));
    assert_eq!(as_reference(to(boxed("Values.xaml".to_string()), reference)), UriRef::Relative("Values.xaml".into()));
    let resource = UriRef::parse("ferres://app/Assets/icon.png").unwrap();
    assert_eq!(as_reference(to(boxed("ferres://app/Assets/icon.png".to_string()), reference)), resource);
    let uri = Uri::new("ferres://app/Assets/icon.png", UriKind::Absolute).unwrap();
    assert_eq!(as_reference(to(boxed(uri.clone()), reference)), resource);
    assert_eq!(as_reference(to(boxed(resource.clone()), reference)), resource);

    // An absolute one converts to its URL; a relative one is not a URL.
    assert_eq!(as_url(to(boxed("ferres://app/Assets/icon.png".to_string()), url)), "ferres://app/Assets/icon.png");
    assert_eq!(as_url(to(boxed(uri), url)), "ferres://app/Assets/icon.png");
    assert_eq!(as_url(to(boxed(Url::parse("fonts:SystemFonts").unwrap()), url)), "fonts:SystemFonts");
    let error = to(boxed("/Assets/icon.png".to_string()), url).unwrap_err();
    assert_eq!(error.message(), "The URI /Assets/icon.png is relative and cannot be converted to a Url.");
    assert!(to(boxed(UriRef::Relative("Values.xaml".into())), nullable_url).is_err());
    let error = to(boxed("http://host:99999/".to_string()), reference).unwrap_err();
    assert_eq!(error.message(), "The URI http://host:99999/ is not a valid Url: invalid port number.");
    assert!(to(boxed("http:".to_string()), reference).is_err());
    assert!(to(boxed(1i32), url).is_err());

    // The nullable forms, and null.
    let some = to(boxed("Values.xaml".to_string()), nullable_reference).unwrap().unwrap();
    assert_eq!(some.downcast_ref::<Option<UriRef>>(), Some(&Some(UriRef::Relative("Values.xaml".into()))));
    let some = to(boxed("fonts:SystemFonts".to_string()), nullable_url).unwrap().unwrap();
    assert_eq!(some.downcast_ref::<Option<Url>>(), Some(&Some(Url::parse("fonts:SystemFonts").unwrap())));
    let none = conv.convert_to(None, None, None, nullable_url).unwrap().unwrap();
    assert_eq!(none.downcast_ref::<Option<Url>>(), Some(&None));
    let none = conv.convert_to(None, None, None, nullable_reference).unwrap().unwrap();
    assert_eq!(none.downcast_ref::<Option<UriRef>>(), Some(&None));
    assert!(conv.convert_to(None, None, None, reference).is_err());

    // To text, as every converter.
    let text = to(boxed(resource), ValueType::of::<String>()).unwrap().unwrap();
    assert_eq!(text.downcast_ref::<String>().map(String::as_str), Some("ferres://app/Assets/icon.png"));
}

// --- FontFamilyTypeConverter ----------------------------------------------

#[test]
fn font_family_type_converter_parses_with_the_base_uri_of_the_context() {
    let conv = FontFamilyTypeConverter::new();
    let family = convert(&*conv, "Courier New").unwrap().unwrap();
    assert_eq!(family.downcast_ref::<FontFamily>().unwrap().name(), "Courier New");

    let with_context = context(TestServiceProvider::new().with_base_uri("ferres://app/Views/Main.xaml"));
    let family = conv.convert_from(Some(&with_context), None, Some(&boxed("Arial".to_string()))).unwrap().unwrap();
    assert_eq!(family.downcast_ref::<FontFamily>().unwrap().name(), "Arial");

    assert!(conv.convert_from(None, None, Some(&boxed(1i32))).is_err());
}

// --- ColorToBrushConverter ------------------------------------------------

#[test]
fn color_to_brush_converter_converts_a_color_for_a_brush_target() {
    let brush_type = Some(ValueType::of::<Rc<dyn IBrush>>());
    let color = Some(boxed(Colors::RED));

    let brush = ColorToBrushConverter::convert_to(color.clone(), brush_type);
    let brush = from_markup_value::<Rc<dyn IBrush>>(&brush).unwrap();
    assert_eq!(brush.as_solid_color_brush().unwrap().color(), Colors::RED);
    // The nullable brush type is the type of brush properties.
    let brush = ColorToBrushConverter::convert_to(color.clone(), Some(ValueType::of::<Option<Rc<dyn IBrush>>>()));
    assert!(brush.unwrap().is::<Rc<dyn IBrush>>());

    // Everything else is returned unchanged.
    assert!(ColorToBrushConverter::convert_to(color.clone(), Some(ValueType::of::<Color>())).unwrap().is::<Color>());
    assert!(ColorToBrushConverter::convert_to(color.clone(), None).unwrap().is::<Color>());
    assert!(ColorToBrushConverter::convert_to(Some(boxed(1i32)), brush_type).unwrap().is::<i32>());
    assert!(ColorToBrushConverter::convert_to(None, brush_type).is_none());
}

#[test]
fn color_to_brush_converter_converts_a_solid_color_brush_back() {
    let color_type = Some(ValueType::of::<Color>());
    let immutable: Rc<dyn IBrush> = Brushes::red();
    let back = ColorToBrushConverter::convert_back_to(Some(boxed(immutable.clone())), color_type);
    assert_eq!(back.unwrap().downcast_ref::<Color>(), Some(&Colors::RED));

    // A brush object is a solid color brush too.
    let object = SolidColorBrush::with_color(Colors::BLUE);
    let back = ColorToBrushConverter::convert_back_to(Some(boxed(object)), color_type);
    assert_eq!(back.unwrap().downcast_ref::<Color>(), Some(&Colors::BLUE));

    // Everything else is returned unchanged.
    let unchanged = ColorToBrushConverter::convert_back_to(Some(boxed(immutable)), Some(ValueType::of::<String>()));
    assert!(unchanged.unwrap().is::<Rc<dyn IBrush>>());
    assert!(ColorToBrushConverter::convert_back_to(Some(boxed(1i32)), color_type).unwrap().is::<i32>());
}

#[test]
fn color_to_brush_converter_is_a_value_converter() {
    register_types();
    let converter = ColorToBrushConverter::new();
    let converted = converter.convert(Some(&boxed(Colors::RED)), ValueType::of::<Rc<dyn IBrush>>(), None, &ferroui_base::utilities::CultureInfo::invariant_culture()).unwrap();
    assert!(converted.unwrap().is::<Rc<dyn IBrush>>());
    let back = converter.convert_back(converted_brush().as_ref(), ValueType::of::<Color>(), None, &ferroui_base::utilities::CultureInfo::invariant_culture()).unwrap();
    assert!(back.unwrap().is::<Color>());

    let markup = <ColorToBrushConverter as MarkupTyped>::MARKUP;
    assert!((markup.constructors[0].invoke)(&[]).unwrap().is_some());
    let convert = markup.find_methods("Convert").next().unwrap();
    assert!(convert.is_static);
    let result = (convert.invoke)(&[into_markup_value(Colors::RED), into_markup_value(ValueType::of::<Rc<dyn IBrush>>())]);
    assert!(result.unwrap().unwrap().is::<Rc<dyn IBrush>>());
    assert!(markup.find_methods("ConvertBack").next().is_some());
}

fn converted_brush() -> Option<BoxedValue> {
    let brush: Rc<dyn IBrush> = Brushes::red();
    Some(boxed(brush))
}

// --- Bitmap and icon converters --------------------------------------------

#[test]
fn bitmap_and_icon_converters_report_assets_that_do_not_exist() {
    let scope = TestAssetLoader::new().install();
    let with_context = context(TestServiceProvider::new().with_base_uri("ferres://app/Views/Main.xaml"));

    let bitmap = BitmapTypeConverter::new();
    let error = bitmap.convert_from(Some(&with_context), None, Some(&boxed("/Assets/missing.png".to_string()))).unwrap_err();
    assert!(error.message().contains("could not be found"), "{}", error.message());
    assert!(bitmap.convert_from(None, None, Some(&boxed(1i32))).is_err());

    let icon = IconTypeConverter::new();
    let error = icon.convert_from(Some(&with_context), None, Some(&boxed("missing.ico".to_string()))).unwrap_err();
    assert!(error.message().contains("could not be found"), "{}", error.message());
    // Neither text nor a bitmap.
    let error = icon.convert_from(None, None, Some(&boxed(1i32))).unwrap_err();
    assert_eq!(error.message(), "Specified method is not supported.");
    scope.dispose();
}

/// An icon loader whose icons never decode, as a backend that does not read their format.
struct UndecodableIconLoader;

impl ferroui_controls::platform::IPlatformIconLoader for UndecodableIconLoader {
    fn load_icon_from_file(&self, _file_name: &str) -> std::io::Result<Rc<dyn ferroui_controls::platform::IWindowIconImpl>> {
        Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "not an icon this backend decodes"))
    }

    fn load_icon_from_stream(&self, _stream: &mut dyn std::io::Read) -> std::io::Result<Rc<dyn ferroui_controls::platform::IWindowIconImpl>> {
        Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "not an icon this backend decodes"))
    }

    fn load_icon_from_bitmap(&self, _bitmap: std::sync::Arc<ferroui_base::platform::SharedBitmapImpl>) -> Rc<dyn ferroui_controls::platform::IWindowIconImpl> {
        unreachable!("the converters load icons from text")
    }
}

#[test]
fn bitmaps_and_icons_whose_bytes_do_not_decode_convert_to_null() {
    use ferroui_base::platform::IPlatformRenderInterface;
    use ferroui_base::rendering::testing::{DrawingLog, MockPlatformRenderInterface};
    use ferroui_base::{FerroLocator, LocatorExtensions};

    let assets = TestAssetLoader::new();
    assets.add("ferres://app/Assets/icon.ico", "not an image");
    let scope = assets.install();
    // The mock render interface decodes no bitmap (`Unsupported`), the icon loader no icon
    // (`InvalidData`): both are decode failures, logged, and the property keeps no image.
    let render: Rc<dyn IPlatformRenderInterface> = MockPlatformRenderInterface::new(DrawingLog::new());
    FerroLocator::current_mutable().bind::<dyn IPlatformRenderInterface>().to_constant(render);
    let icons: Rc<dyn ferroui_controls::platform::IPlatformIconLoader> = Rc::new(UndecodableIconLoader);
    FerroLocator::current_mutable().bind::<dyn ferroui_controls::platform::IPlatformIconLoader>().to_constant(icons);
    let with_context = context(TestServiceProvider::new().with_base_uri("ferres://app/App.xaml"));
    let source = Some(boxed("/Assets/icon.ico".to_string()));

    let bitmap = BitmapTypeConverter::new().convert_from(Some(&with_context), None, source.as_ref());
    assert!(matches!(bitmap, Ok(None)), "a bitmap that does not decode is null");
    let icon = IconTypeConverter::new().convert_from(Some(&with_context), None, source.as_ref());
    assert!(matches!(icon, Ok(None)), "an icon that does not decode is null");
    // An asset that cannot be read is still an error.
    let missing = Some(boxed("/Assets/missing.ico".to_string()));
    assert!(IconTypeConverter::new().convert_from(Some(&with_context), None, missing.as_ref()).is_err());
    scope.dispose();
}

#[test]
fn web_urls_convert_to_bitmap_images_that_load_when_shown() {
    use super::bitmap_type_converter::is_web_url;
    use ferroui_base::media::imaging::BitmapImage;
    use ferroui_base::media::IImage;

    assert!(is_web_url("https://example.com/photo.jpg"));
    assert!(is_web_url("HTTP://example.com/a.png"));
    assert!(!is_web_url("/Assets/a.png"));
    assert!(!is_web_url("ferres://app/a.png"));
    assert!(!is_web_url("http:"));

    // The conversion of text to an `IImage` is registered by the class of the controls that
    // show images; it gives the bitmap image. No asset loader and no render interface are needed:
    // nothing is read until the image is shown.
    BitmapImage::register_value_conversions();
    let converted = BitmapTypeConverter::new()
        .convert_from(None, None, Some(&boxed("https://example.com/photo.jpg".to_string())))
        .unwrap()
        .expect("an image");
    let image = converted.downcast_ref::<Rc<dyn IImage>>().expect("an image source");
    let bitmap_image = image.as_any().downcast_ref::<BitmapImage>().expect("a bitmap image");
    assert_eq!(bitmap_image.uri_source().unwrap().absolute_uri(), "https://example.com/photo.jpg");
    assert!(!bitmap_image.is_loading());
    assert!(image.reports_load());
}

#[test]
fn asset_uris_keep_rooted_paths_relative_and_recognise_files() {
    use super::bitmap_type_converter::{asset_uri, local_file_path};

    assert!(asset_uri("/Assets/a.png").unwrap().is_relative());
    assert!(local_file_path(&asset_uri("/Assets/a.png").unwrap()).is_none());
    assert!(local_file_path(&asset_uri("ferres://app/a.png").unwrap()).is_none());
    assert_eq!(local_file_path(&asset_uri("file:///tmp/my%20icon.png").unwrap()).unwrap(), "/tmp/my icon.png");
}

// --- FerroPropertyTypeConverter -------------------------------------------

#[repr(C)]
struct Class1 {
    base: StyledElement,
}

ferro_class!(Class1: StyledElement);
ferro_impl_classes!(Class1: FerroObjectImpl, StyledElementImpl);

ferro_properties! {
    impl Class1 {
        fn foo_property() -> StyledProperty<String> {
            FerroProperty::register::<Class1, _>("Foo", String::new())
        }
    }
}

impl Class1 {
    fn new() -> Ref<Self> {
        instantiate(Self { base: StyledElement::construct() })
    }
}

struct AttachedOwner;

ferro_static_type!(AttachedOwner);

ferro_properties! {
    impl AttachedOwner {
        fn attached_property() -> AttachedProperty<String> {
            FerroProperty::register_attached::<AttachedOwner, Class1, _>("Attached", String::new())
        }
    }
}

struct TestTypeResolver;

impl IXamlTypeResolver for TestTypeResolver {
    fn resolve(&self, qualified_type_name: &str) -> Result<CastTarget, XamlLoadError> {
        match qualified_type_name {
            "Class1" => Ok(CastTarget::Class(<Class1 as StaticType>::TYPE)),
            "AttachedOwner" => Ok(CastTarget::Class(<AttachedOwner as StaticType>::TYPE)),
            "local:Class1" => Ok(CastTarget::Class(<Class1 as StaticType>::TYPE)),
            "Number" => Ok(CastTarget::Value(ValueType::of::<i32>())),
            other => Err(XamlLoadError::with_message(format!("Unable to resolve type {other}"))),
        }
    }
}

/// A context with a type resolver and a parent stack that only enumerates,
/// as the upstream test mocks them.
struct TestContext {
    parents: Vec<BoxedValue>,
}

struct Parents(Vec<BoxedValue>);

impl IFerroXamlIlParentStackProvider for Parents {
    fn parents(&self) -> Vec<BoxedValue> {
        self.0.clone()
    }
}

impl IServiceProvider for TestContext {
    fn get_service(&self, service_type: TypeId) -> Option<Rc<dyn Any>> {
        service(service_type, || -> Rc<dyn IXamlTypeResolver> { Rc::new(TestTypeResolver) }).or_else(|| {
            service(service_type, || -> Rc<dyn IFerroXamlIlParentStackProvider> { Rc::new(Parents(self.parents.clone())) })
        })
    }
}

impl ITypeDescriptorContext for TestContext {}

fn create_context(style: Option<Ref<Style>>) -> Rc<dyn ITypeDescriptorContext> {
    // Ensure properties are registered.
    let _ = Class1::new();
    <AttachedOwner as StaticType>::TYPE.ensure_class_init();
    Rc::new(TestContext { parents: style.into_iter().map(boxed).collect() })
}

fn class1_style() -> Ref<Style> {
    let style = Style::new();
    style.set_selector(Some(Selectors::of_type::<Class1>()));
    style
}

fn convert_property(context: &Rc<dyn ITypeDescriptorContext>, text: &str) -> Result<&'static FerroProperty, XamlLoadError> {
    let target = FerroPropertyTypeConverter::new();
    let result = target.convert_from(Some(context), None, Some(&boxed(text.to_string())))?;
    Ok(*result.unwrap().downcast_ref::<&'static FerroProperty>().unwrap())
}

fn foo() -> &'static FerroProperty {
    Class1::foo_property()
}

fn attached() -> &'static FerroProperty {
    AttachedOwner::attached_property()
}

#[test]
fn convert_from_finds_fully_qualified_property() {
    let context = create_context(Some(class1_style()));
    assert!(convert_property(&context, "Class1.Foo").unwrap() == foo());
}

#[test]
fn convert_from_uses_selector_target_type() {
    let context = create_context(Some(class1_style()));
    assert!(convert_property(&context, "Foo").unwrap() == foo());
}

#[test]
fn convert_from_finds_attached_property() {
    let context = create_context(Some(class1_style()));
    assert!(convert_property(&context, "AttachedOwner.Attached").unwrap() == attached());
}

#[test]
fn convert_from_finds_attached_property_with_parentheses() {
    let context = create_context(Some(class1_style()));
    assert!(convert_property(&context, "(AttachedOwner.Attached)").unwrap() == attached());
}

#[test]
fn convert_from_throws_for_nonexistent_property() {
    let context = create_context(Some(class1_style()));
    let ex = convert_property(&context, "Nonexistent").unwrap_err();
    assert_eq!(ex.message(), "Could not find property 'Class1.Nonexistent'.");
}

#[test]
fn convert_from_throws_for_nonexistent_attached_property() {
    let context = create_context(Some(class1_style()));
    let ex = convert_property(&context, "AttachedOwner.NonExistent").unwrap_err();
    assert_eq!(ex.message(), "Could not find property 'AttachedOwner.NonExistent'.");
}

#[test]
fn convert_from_resolves_the_owner_with_its_namespace_prefix() {
    let context = create_context(None);
    assert!(convert_property(&context, "local:Class1.Foo").unwrap() == foo());
    // An owner that cannot be resolved is the error of the resolver.
    assert_eq!(convert_property(&context, "x:Missing.Foo").unwrap_err().message(), "Unable to resolve type x:Missing");
    // An owner that is not a class has no registered properties.
    assert_eq!(convert_property(&context, "Number.Foo").unwrap_err().message(), "Could not find type 'Number'.");
}

#[test]
fn convert_from_without_a_style_looks_on_the_control_class() {
    let context = create_context(None);
    assert!(convert_property(&context, "Tag").unwrap() == ferroui_controls::Control::tag_property().as_property());
    assert_eq!(convert_property(&context, "Foo").unwrap_err().message(), "Could not find property 'Control.Foo'.");
}

#[test]
fn convert_from_prefers_the_target_type_of_the_nearest_control_template() {
    let template = ControlTemplate::new();
    template.set_target_type(Some(<Button as StaticType>::TYPE));
    let template: BoxedValue = template;
    let context: Rc<dyn ITypeDescriptorContext> =
        Rc::new(TestContext { parents: vec![boxed(class1_style()), template] });
    let _ = Class1::new();
    let _ = Button::new();

    let property = convert_property(&context, "IsDefault").unwrap();
    assert_eq!(property.name(), "IsDefault");
    assert_eq!(convert_property(&context, "Foo").unwrap_err().message(), "Could not find property 'Button.Foo'.");
}

#[test]
fn convert_from_reports_malformed_text_and_a_missing_context() {
    let context = create_context(None);
    assert_eq!(convert_property(&context, "Foo%").unwrap_err().message(), "Unexpected '%'.");
    assert_eq!(convert_property(&context, "").unwrap_err().message(), "Expected property name.");

    // Without a context an owner cannot be resolved.
    let target = FerroPropertyTypeConverter::new();
    let error = target.convert_from(None, None, Some(&boxed("local:Class1.Foo".to_string()))).unwrap_err();
    assert_eq!(error.message(), "Could not find type 'local:Class1'.");
    // Without an owner the control class is used.
    assert!(target.convert_from(None, None, Some(&boxed("Tag".to_string()))).unwrap().is_some());
    assert!(target.convert_from(None, None, Some(&boxed(1i32))).is_err());
}

// --- Metadata --------------------------------------------------------------

#[test]
fn converters_are_constructed_and_invoked_through_their_metadata() {
    register_types();
    let sp = TestServiceProvider::new().with_base_uri("ferres://app/Main.xaml").sp();

    let markups = [
        <BitmapTypeConverter as MarkupTyped>::MARKUP,
        <FerroPropertyTypeConverter as MarkupTyped>::MARKUP,
        <FerroUriTypeConverter as MarkupTyped>::MARKUP,
        <FontFamilyTypeConverter as MarkupTyped>::MARKUP,
        <IconTypeConverter as MarkupTyped>::MARKUP,
        <PointsListTypeConverter as MarkupTyped>::MARKUP,
        <TimeSpanTypeConverter as MarkupTyped>::MARKUP,
    ];
    for markup in markups {
        assert_eq!(markup.namespace(), "FerroUI.Markup.Xaml.Converters");
        assert_eq!((markup.base.unwrap())(), ValueType::of::<Rc<dyn TypeConverter>>());
        let converter = (markup.constructors[0].invoke)(&[]).unwrap();
        let can = markup.find_methods("CanConvertFrom").next().unwrap();
        // A service provider is accepted as the context.
        let result = (can.invoke)(&[
            converter.clone(),
            into_markup_value(sp.clone()),
            into_markup_value(ValueType::of::<String>()),
        ]);
        assert_eq!(result.unwrap().unwrap().downcast_ref::<bool>(), Some(&true), "{}", markup.name);
        assert!(markup.find_methods("ConvertFrom").next().is_some());
    }

    let markup = <PointsListTypeConverter as MarkupTyped>::MARKUP;
    let converter = (markup.constructors[0].invoke)(&[]).unwrap();
    let convert_from = markup.find_methods("ConvertFrom").next().unwrap();
    let points = (convert_from.invoke)(&[converter, None, None, into_markup_value("1,2 3,4".to_string())]).unwrap();
    assert_eq!(points.unwrap().downcast_ref::<Vec<Point>>().unwrap().len(), 2);

    let markup = <FontFamilyTypeConverter as MarkupTyped>::MARKUP;
    let converter = (markup.constructors[0].invoke)(&[]).unwrap();
    let convert_from = markup.find_methods("ConvertFrom").next().unwrap();
    let family =
        (convert_from.invoke)(&[converter, into_markup_value(sp), None, into_markup_value("Arial".to_string())]).unwrap();
    assert!(family.unwrap().is::<FontFamily>());

    // The contract types carry the name of the component model.
    let contract = <dyn TypeConverter as MarkupTyped>::MARKUP;
    assert_eq!(contract.full_name(), "System.ComponentModel.TypeConverter");
    assert_eq!(<dyn ITypeDescriptorContext as MarkupTyped>::MARKUP.full_name(), "System.ComponentModel.ITypeDescriptorContext");
    let _: Option<&'static TypeInfo> = None;
}

#[test]
fn a_failing_conversion_through_metadata_is_a_failed_invocation() {
    use ferroui_base::metadata::MarkupInvokeError;

    register_types();
    let markup = <PointsListTypeConverter as MarkupTyped>::MARKUP;
    let converter = (markup.constructors[0].invoke)(&[]).unwrap();
    let convert_from = markup.find_methods("ConvertFrom").next().unwrap();
    let result = (convert_from.invoke)(&[converter, None, None, into_markup_value("1,2,3".to_string())]);
    assert_eq!(result, Err(MarkupInvokeError::Failed("Invalid PointsList.".to_string())));

    // A property converter without a type resolver in its context.
    let markup = <FerroPropertyTypeConverter as MarkupTyped>::MARKUP;
    let converter = (markup.constructors[0].invoke)(&[]).unwrap();
    let convert_from = markup.find_methods("ConvertFrom").next().unwrap();
    let sp = TestServiceProvider::new().sp();
    let result = (convert_from.invoke)(&[converter, into_markup_value(sp), None, into_markup_value("a:B.C".to_string())]);
    assert_eq!(result, Err(MarkupInvokeError::Failed("Service IXamlTypeResolver hasn't been registered".to_string())));
}
