//! Themes, resources and styles at run time (#2075, docs/c-abi.md, section 24).
//!
//! - **Theme variants**: the requested variant of the application or of a theme variant root (a
//!   window, a `ThemeVariantScope`), and the accent colour of the Fluent theme.
//! - **Resources**: values in resource dictionaries (the application's, an element's, a dictionary
//!   object), merged and theme dictionaries, and the lookup of a resource for an element in the
//!   theme variant it is in, as custom drawing reads its colours.
//! - **Style classes** and pseudo-classes of an element.
//! - **Styles** added at run time: styles loaded from markup ([`ferro_markup_load`](crate::ferro_markup_load))
//!   and added to the application or an element.
//! - **Change notifications** for what custom drawing reads: the theme variant of an element and
//!   its resources.
//!
//! The target `0` is the application. UI thread only.

use crate::error::{guard, status, status_or_value, Error, Result};
use crate::{handles, thread};
use crate::{
    FerroEventFn, FerroHandle, FerroStatus, FERRO_INVALID_ARGUMENT, FERRO_INVALID_STATE, FERRO_NOT_FOUND,
    FERRO_NOT_SUPPORTED, FERRO_NULL_POINTER, FERRO_TYPE_MISMATCH,
};
use ferroui_base::controls::{IResourceProvider, ResourceDictionary, ResourceKey, ResourceProvider};
use ferroui_base::data::core::ValueTypes;
use ferroui_base::media::{Color, SolidColorBrush};
use ferroui_base::reactive::Disposable;
use ferroui_base::styling::{IStyle, StyleBase, Styles, ThemeVariant};
use ferroui_base::{BoxedValue, FerroObject, Ref, StyledElement, Upcast};
use ferroui_controls::Application;
use std::cell::RefCell;
use std::ffi::c_char;
use std::rc::Rc;

/// A string argument.
unsafe fn text<'a>(text: *const c_char, length: i64) -> Result<&'a str> {
    // SAFETY: the caller passes a string as `ferro_set_str` takes it.
    unsafe { crate::strings::borrowed(text, length) }
}

fn application() -> Result<Ref<Application>> {
    Application::current().ok_or_else(|| {
        Error::new(FERRO_INVALID_STATE, "there is no application: target 0 needs ferro_app_run or the host-driven mode")
    })
}

fn element(handle: FerroHandle) -> Result<Ref<StyledElement>> {
    let object = handles::get(handle)?;
    object.cast::<StyledElement>().ok_or_else(|| {
        Error::new(FERRO_TYPE_MISMATCH, format!("a {} is not a styled element", object.get_type().name()))
    })
}

// ---- theme variants ----------------------------------------------------------------------------

/// The variant a name stands for: `None` for `Default` (follow the parent, at the root the
/// platform).
fn variant_of(name: &str) -> Result<Option<ThemeVariant>> {
    Ok(match name {
        "Default" => None,
        "Light" => Some(ThemeVariant::light()),
        "Dark" => Some(ThemeVariant::dark()),
        "HighContrast" => Some(
            ThemeVariant::high_contrast_variant()
                .ok_or_else(|| Error::new(FERRO_NOT_SUPPORTED, "the theme in use has no high contrast variant"))?,
        ),
        "" => return Err(Error::new(FERRO_INVALID_ARGUMENT, "the variant has no name")),
        // A variant of the application's own theme dictionaries.
        custom => Some(ThemeVariant::new(custom.to_owned(), None)),
    })
}

/// Requests the theme variant `variant` (UTF-8, `length` bytes, negative for NUL-terminated):
/// `Default` (the platform's, or the parent's), `Light`, `Dark`, `HighContrast` (where the theme in
/// use has one, else [`FERRO_NOT_SUPPORTED`]) or the key of a variant of the application's theme
/// dictionaries. `target` is `0` for the application, or a theme variant root, where the variant
/// takes effect for what it holds: a window, a `ThemeVariantScope` ([`FERRO_NOT_FOUND`] for an
/// object without the property). UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_theme_set_variant(
    target: FerroHandle,
    variant: *const c_char,
    length: i64,
) -> FerroStatus {
    status(|| {
        // SAFETY: the caller passes a string as `ferro_set_str` takes it.
        let name = unsafe { text(variant, length) }?;
        thread::check()?;
        if target == 0 && matches!(name, "Blood" | "BloodDark" | "BloodLight") {
            let app = application()?;
            #[cfg(feature = "blood-theme")]
            {
                let chosen = if name == "BloodLight" { ThemeVariant::light() } else { ThemeVariant::dark() };
                ferroui_themes_blood::install_blood_theme(&app, chosen);
                return Ok(());
            }
            #[cfg(not(feature = "blood-theme"))]
            {
                let _ = app;
                return Err(Error::new(
                    FERRO_NOT_SUPPORTED,
                    "the library has no Blood theme (enable feature `blood-theme` of ferroui-capi)",
                ));
            }
        }
        let variant = variant_of(name)?;
        if target == 0 {
            application()?.set_requested_theme_variant(variant);
            return Ok(());
        }
        let object = handles::get(target)?;
        let property = ThemeVariant::requested_theme_variant_property();
        if !ferroui_base::FerroPropertyRegistry::instance().is_registered_for(&object, property.as_property()) {
            return Err(Error::new(
                FERRO_NOT_FOUND,
                format!("a {} has no requested theme variant", object.get_type().name()),
            ));
        }
        object.set_value(property, variant);
        Ok(())
    })
}

ferroui_base::ferro_thread_local! {
    /// The text the last `ferro_theme_variant` returned, with its NUL.
    static VARIANT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// The theme variant `target` is in (`0`: the application): `Light`, `Dark`, or the key of
/// another variant. NUL-terminated, owned by the library until the next `ferro_theme_variant` on
/// the thread. Never `NULL`: an empty string on a failure, which is recorded. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_theme_variant(target: FerroHandle) -> *const c_char {
    static EMPTY: &[u8] = b"\0";
    guard(EMPTY.as_ptr().cast(), || {
        let read = thread::check().and_then(|()| {
            let variant = match target {
                0 => application()?.actual_theme_variant(),
                target => element(target)?.get_value(ThemeVariant::actual_theme_variant_property()),
            };
            Ok(variant.map(|variant| variant.to_string()).unwrap_or_else(|| "Default".to_owned()))
        });
        match read {
            Ok(name) => VARIANT.with_borrow_mut(|kept| {
                kept.clear();
                kept.extend_from_slice(name.split('\0').next().unwrap_or_default().as_bytes());
                kept.push(0);
                kept.as_ptr().cast()
            }),
            Err(error) => {
                error.record();
                EMPTY.as_ptr().cast()
            }
        }
    })
}

/// Sets the accent colour of the Fluent theme of the application to `argb` (`0xAARRGGBB`; its
/// lighter and darker shades follow), for the light and the dark variant; a negative value gives
/// the accent back to the platform. [`FERRO_NOT_SUPPORTED`] where the application has no Fluent
/// theme (a library without the desktop platform). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_theme_set_accent(argb: i64) -> FerroStatus {
    status(|| {
        thread::check()?;
        let color =
            match argb {
                ..0 => None,
                argb => Some(Color::from_uint32(u32::try_from(argb).map_err(|_| {
                    Error::new(FERRO_INVALID_ARGUMENT, format!("{argb:#x} is not a colour 0xAARRGGBB"))
                })?)),
            };
        let application = application()?;
        set_accent(&application, color)
    })
}

fn set_accent(application: &Application, color: Option<Color>) -> Result<()> {
    #[cfg(feature = "blood-theme")]
    if let Some(theme) = application
        .styles()
        .snapshot()
        .iter()
        .find_map(|style| style.as_object().and_then(|object| object.to_ref().cast::<ferroui_themes_blood::BloodTheme>()))
    {
        theme.set_accent_color(color);
        return Ok(());
    }
    #[cfg(feature = "desktop")]
    {
        use ferroui_themes_fluent::{ColorPaletteResources, FluentTheme};
        let theme = application
            .styles()
            .snapshot()
            .iter()
            .find_map(|style| style.as_object().and_then(|object| object.to_ref().cast::<FluentTheme>()))
            .ok_or_else(|| Error::new(FERRO_NOT_SUPPORTED, "the application has no Fluent theme"))?;
        let palettes = theme.palettes();
        for variant in [ThemeVariant::light(), ThemeVariant::dark()] {
            let palette = match palettes.try_get_value(&variant) {
                Some(palette) => palette,
                None => {
                    let palette = ColorPaletteResources::new();
                    palettes.add(variant, palette.clone());
                    palette
                }
            };
            // The default colour is "no accent of the palette": the platform's is used.
            palette.set_accent(color.unwrap_or_default());
        }
        Ok(())
    }
    #[cfg(not(feature = "desktop"))]
    {
        let _ = (application, color);
        Err(Error::new(FERRO_NOT_SUPPORTED, "the library has no Fluent theme (the feature `desktop` of ferroui-capi)"))
    }
}

// ---- resources ---------------------------------------------------------------------------------

/// The resource dictionary of `target`: the application's (`0`), a dictionary object, the
/// resources of a style or of a styled element.
fn dictionary(target: FerroHandle) -> Result<Ref<ResourceDictionary>> {
    if target == 0 {
        return Ok(application()?.resources());
    }
    let object = handles::get(target)?;
    if let Some(dictionary) = object.cast::<ResourceDictionary>() {
        return Ok(dictionary);
    }
    if let Some(style) = object.cast::<StyleBase>() {
        return Ok(style.resources());
    }
    if let Some(styles) = object.cast::<Styles>() {
        return Ok(styles.resources());
    }
    if let Some(element) = object.cast::<StyledElement>() {
        return Ok(element.resources());
    }
    Err(Error::new(FERRO_TYPE_MISMATCH, format!("a {} has no resources", object.get_type().name())))
}

/// A resource key: a string key of `length` bytes (negative for NUL-terminated).
unsafe fn key<'a>(key: *const c_char, length: i64) -> Result<&'a str> {
    // SAFETY: the caller passes a string as `ferro_set_str` takes it.
    let key = unsafe { text(key, length) }?;
    if key.is_empty() {
        return Err(Error::new(FERRO_INVALID_ARGUMENT, "the key is empty"));
    }
    Ok(key)
}

fn set_resource(target: FerroHandle, key: &str, value: BoxedValue) -> Result<()> {
    thread::check()?;
    dictionary(target)?.set(key, Some(value));
    Ok(())
}

/// Sets the resource `key` (UTF-8, `length` bytes, negative for NUL-terminated) of `target` (`0`:
/// the application; a resource dictionary, a style or a styled element) to the colour `argb`
/// (`0xAARRGGBB`). Elements that use the resource follow. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_resource_set_color(
    target: FerroHandle,
    key: *const c_char,
    length: i64,
    argb: i64,
) -> FerroStatus {
    status(|| {
        // SAFETY: the caller passes a string as `ferro_set_str` takes it.
        let key = unsafe { self::key(key, length) }?;
        let argb = u32::try_from(argb)
            .map_err(|_| Error::new(FERRO_INVALID_ARGUMENT, format!("{argb:#x} is not a colour 0xAARRGGBB")))?;
        set_resource(target, key, Rc::new(Color::from_uint32(argb)))
    })
}

/// Sets the resource `key` of `target` to the number `value` (a `double`). UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_resource_set_f64(
    target: FerroHandle,
    key: *const c_char,
    length: i64,
    value: f64,
) -> FerroStatus {
    status(|| {
        // SAFETY: the caller passes a string as `ferro_set_str` takes it.
        let key = unsafe { self::key(key, length) }?;
        set_resource(target, key, Rc::new(value))
    })
}

/// Sets the resource `key` of `target` to the text `value` (UTF-8, `value_length` bytes, negative
/// for NUL-terminated). UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_resource_set_str(
    target: FerroHandle,
    key: *const c_char,
    length: i64,
    value: *const c_char,
    value_length: i64,
) -> FerroStatus {
    status(|| {
        // SAFETY: the caller passes strings as `ferro_set_str` takes them.
        let (key, value) = unsafe { (self::key(key, length)?, text(value, value_length)?) };
        set_resource(target, key, Rc::new(value.to_owned()))
    })
}

/// Sets the resource `key` of `target` to the object `object` (a brush, a style, a control theme,
/// any object of the UI thread); the dictionary holds it. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_resource_set_handle(
    target: FerroHandle,
    key: *const c_char,
    length: i64,
    object: FerroHandle,
) -> FerroStatus {
    status(|| {
        // SAFETY: the caller passes a string as `ferro_set_str` takes it.
        let key = unsafe { self::key(key, length) }?;
        let object = handles::get(object)?;
        set_resource(target, key, Rc::new(object))
    })
}

/// Removes the resource `key` from `target`; [`FERRO_NOT_FOUND`] when it has none. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_resource_remove(target: FerroHandle, key: *const c_char, length: i64) -> FerroStatus {
    status(|| {
        // SAFETY: the caller passes a string as `ferro_set_str` takes it.
        let key = ResourceKey::from(unsafe { self::key(key, length) }?);
        thread::check()?;
        if dictionary(target)?.remove(&key) {
            Ok(())
        } else {
            Err(Error::new(FERRO_NOT_FOUND, format!("there is no resource {}", key.as_str().unwrap_or_default())))
        }
    })
}

/// The resource dictionary object `dictionary` as a provider of resources.
fn provider(dictionary: FerroHandle) -> Result<Rc<dyn IResourceProvider>> {
    let object = handles::get(dictionary)?;
    let provider = object.cast::<ResourceProvider>().ok_or_else(|| {
        Error::new(FERRO_TYPE_MISMATCH, format!("a {} is not a resource dictionary", object.get_type().name()))
    })?;
    Ok(Rc::<dyn IResourceProvider>::from(provider))
}

/// Merges the resource dictionary `dictionary` (an object: made with `ferro_create`, or loaded
/// from markup) into the resources of `target` (`0`: the application): its resources are found as
/// the target's, after the target's own. With a variant (UTF-8, `variant_length` bytes; `NULL`
/// with `0` for none) it is the theme dictionary of that variant (`Light`, `Dark`, the key of a
/// custom variant), used only while the variant is in effect. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_resources_add_dictionary(
    target: FerroHandle,
    dictionary: FerroHandle,
    variant: *const c_char,
    variant_length: i64,
) -> FerroStatus {
    status(|| {
        // SAFETY: the caller passes a string as `ferro_set_str` takes it.
        let variant = unsafe { text(variant, variant_length) }?;
        thread::check()?;
        let target = self::dictionary(target)?;
        if variant.is_empty() {
            target.add_merged_dictionary(provider(dictionary)?);
            return Ok(());
        }
        let variant = variant_of(variant)?
            .ok_or_else(|| Error::new(FERRO_INVALID_ARGUMENT, "a theme dictionary has a variant other than Default"))?;
        let object = handles::get(dictionary)?;
        let theme_dictionary = object
            .cast::<ResourceDictionary>()
            .ok_or_else(|| Error::new(FERRO_TYPE_MISMATCH, "a theme dictionary is a resource dictionary"))?;
        target.set_theme_dictionary(variant, theme_dictionary);
        Ok(())
    })
}

/// Takes the merged dictionary `dictionary` (or, with a variant, the theme dictionary of that
/// variant) out of the resources of `target`; [`FERRO_NOT_FOUND`] when it is not there. UI thread
/// only.
#[no_mangle]
pub unsafe extern "C" fn ferro_resources_remove_dictionary(
    target: FerroHandle,
    dictionary: FerroHandle,
    variant: *const c_char,
    variant_length: i64,
) -> FerroStatus {
    status(|| {
        // SAFETY: the caller passes a string as `ferro_set_str` takes it.
        let variant = unsafe { text(variant, variant_length) }?;
        thread::check()?;
        let target = self::dictionary(target)?;
        let removed = if variant.is_empty() {
            let provider = provider(dictionary)?;
            let address = provider.as_object().map(|object| object as *const FerroObject);
            let found = target
                .merged_dictionaries()
                .to_vec()
                .into_iter()
                .find(|merged| merged.as_object().map(|object| object as *const FerroObject) == address);
            found.is_some_and(|found| target.remove_merged_dictionary(&found))
        } else {
            let variant = variant_of(variant)?.ok_or_else(|| {
                Error::new(FERRO_INVALID_ARGUMENT, "a theme dictionary has a variant other than Default")
            })?;
            target.remove_theme_dictionary(&variant)
        };
        if removed {
            Ok(())
        } else {
            Err(Error::new(FERRO_NOT_FOUND, "the dictionary is not in the resources of the target"))
        }
    })
}

/// Finds the resource `key` for `element` (`0`: the application) in the theme variant it is in:
/// the element's resources, its ancestors', the application's and the theme's.
fn find(element: FerroHandle, key: &str) -> Result<BoxedValue> {
    thread::check()?;
    let key = ResourceKey::from(key);
    let found = match element {
        0 => {
            let application = application()?;
            application.try_get_resource(&key, application.actual_theme_variant().as_ref())
        }
        element => {
            let element = self::element(element)?;
            let theme = element.get_value(ThemeVariant::actual_theme_variant_property());
            element.try_find_resource(&key, theme.as_ref())
        }
    };
    found.flatten().ok_or_else(|| {
        Error::new(FERRO_NOT_FOUND, format!("there is no resource {}", key.as_str().unwrap_or_default()))
    })
}

/// The colour of a resource value: a colour, or the colour of a solid colour brush.
fn color_of(value: &BoxedValue) -> Option<Color> {
    if let Some(color) = value.downcast_ref::<Color>() {
        return Some(*color);
    }
    if let Some(brush) = value.downcast_ref::<Rc<dyn ferroui_base::media::IBrush>>() {
        return brush.as_solid_color_brush().map(|brush| brush.color());
    }
    ValueTypes::as_object(&**value).and_then(|object| object.cast::<SolidColorBrush>()).map(|brush| brush.color())
}

fn number_of(value: &BoxedValue) -> Option<f64> {
    value
        .downcast_ref::<f64>()
        .copied()
        .or_else(|| value.downcast_ref::<f32>().map(|value| f64::from(*value)))
        .or_else(|| value.downcast_ref::<i32>().map(|value| f64::from(*value)))
        .or_else(|| value.downcast_ref::<i64>().map(|value| *value as f64))
}

fn out<T>(pointer: *mut T) -> Result<*mut T> {
    if pointer.is_null() {
        Err(Error::new(FERRO_NULL_POINTER, "the result pointer is NULL"))
    } else {
        Ok(pointer)
    }
}

/// Finds the resource `key` (UTF-8, `length` bytes, negative for NUL-terminated) for `element`
/// (`0`: the application) in the theme variant it is in, and writes it as a colour `0xAARRGGBB` to
/// `*argb`: a colour, or the colour of a solid colour brush. [`FERRO_NOT_FOUND`] when there is no
/// such resource, [`FERRO_TYPE_MISMATCH`] when it is not a colour. For custom drawing: read it again
/// when [`ferro_theme_on_changed`] reports a change. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_resource_find_color(
    element: FerroHandle,
    key: *const c_char,
    length: i64,
    argb: *mut i64,
) -> FerroStatus {
    status(|| {
        let argb = out(argb)?;
        // SAFETY: the caller passes a string as `ferro_set_str` takes it.
        let value = find(element, unsafe { self::key(key, length) }?)?;
        let color = color_of(&value).ok_or_else(|| Error::new(FERRO_TYPE_MISMATCH, "the resource is not a colour"))?;
        // SAFETY: the caller passes a pointer to an `int64_t`.
        unsafe { argb.write(i64::from(color.to_uint32())) };
        Ok(())
    })
}

/// Finds the resource `key` for `element` as [`ferro_resource_find_color`] does, and writes it as a
/// number to `*value`. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_resource_find_f64(
    element: FerroHandle,
    key: *const c_char,
    length: i64,
    value: *mut f64,
) -> FerroStatus {
    status(|| {
        let value = out(value)?;
        // SAFETY: the caller passes a string as `ferro_set_str` takes it.
        let found = find(element, unsafe { self::key(key, length) }?)?;
        let number =
            number_of(&found).ok_or_else(|| Error::new(FERRO_TYPE_MISMATCH, "the resource is not a number"))?;
        // SAFETY: the caller passes a pointer to a `double`.
        unsafe { value.write(number) };
        Ok(())
    })
}

/// Finds the resource `key` for `element` as [`ferro_resource_find_color`] does, and writes the
/// handle of the object it is (a brush, a style) to `*object`, with one reference counted.
/// [`FERRO_TYPE_MISMATCH`] for a value that is not an object. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_resource_find_handle(
    element: FerroHandle,
    key: *const c_char,
    length: i64,
    object: *mut FerroHandle,
) -> FerroStatus {
    status(|| {
        let object = out(object)?;
        // SAFETY: the caller passes a string as `ferro_set_str` takes it.
        let found = find(element, unsafe { self::key(key, length) }?)?;
        let found = ValueTypes::as_object(&*found)
            .ok_or_else(|| Error::new(FERRO_TYPE_MISMATCH, "the resource is a value, not an object"))?;
        let handle = handles::insert(found)?;
        // SAFETY: the caller passes a pointer to a `FerroHandle`.
        unsafe { object.write(handle) };
        Ok(())
    })
}

/// Calls `function(token, sender, arg)` on the UI thread when what custom drawing reads for
/// `element` (`0`: the application) changes: `arg` is `1` when the theme variant it is in changed,
/// `2` when its resources or an ancestor's changed. The sender is the element's handle, borrowed
/// for the call (`0` for the application). Returns a subscription ID for
/// [`ferro_unsubscribe`](crate::ferro_unsubscribe), or a negative status. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_theme_on_changed(element: FerroHandle, function: FerroEventFn, token: i64) -> i64 {
    status_or_value(|| {
        thread::check()?;
        let function = function.ok_or_else(|| Error::new(FERRO_NULL_POINTER, "the function is NULL"))?;
        let (variant, resources) = match element {
            0 => {
                let application = application()?;
                let variant = application.actual_theme_variant_changed(move || {
                    // SAFETY: the caller gave a function of the `FerroEventFn` signature.
                    unsafe { function(token, 0, 1) };
                });
                let resources = application.resources_changed(move |_| {
                    // SAFETY: as above.
                    unsafe { function(token, 0, 2) };
                });
                (variant, resources)
            }
            handle => {
                let element = self::element(handle)?;
                let weak = element.downgrade();
                let variant = element.actual_theme_variant_changed(move || {
                    if let Some(element) = weak.upgrade() {
                        call(function, token, &element, 1);
                    }
                });
                let weak = element.downgrade();
                let resources = element.resources_changed(move |_| {
                    if let Some(element) = weak.upgrade() {
                        call(function, token, &element, 2);
                    }
                });
                (variant, resources)
            }
        };
        let both = RefCell::new(Some((variant, resources)));
        Ok(crate::events::track(Disposable::create(move || drop(both.borrow_mut().take()))))
    })
}

/// Calls a handler with the handle of `element`: the one it has, else one made for the call.
fn call(function: unsafe extern "C" fn(i64, FerroHandle, i64) -> i64, token: i64, element: &StyledElement, arg: i64) {
    let object: &FerroObject = element.upcast();
    let address = handles::address(object);
    if let Some(handle) = handles::find(address) {
        // SAFETY: the caller gave a function of the `FerroEventFn` signature.
        unsafe { function(token, handle, arg) };
        return;
    }
    if let Ok(handle) = handles::insert(object.to_ref()) {
        // SAFETY: as above.
        unsafe { function(token, handle, arg) };
        let _ = handles::release(handle);
    }
}

// ---- style classes and styles ------------------------------------------------------------------

/// A class name: not empty, without white space.
unsafe fn class_name<'a>(name: *const c_char, length: i64) -> Result<&'a str> {
    // SAFETY: the caller passes a string as `ferro_set_str` takes it.
    let name = unsafe { text(name, length) }?;
    if name.is_empty() || name.chars().any(char::is_whitespace) {
        return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("'{name}' is not a class name")));
    }
    Ok(name)
}

/// Adds the style class `name` (UTF-8, `length` bytes, negative for NUL-terminated) to `element`:
/// styles with the selector `.name` apply to it. A name that starts with `:` is a pseudo-class,
/// which [`ferro_pseudo_class_set`] sets. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_style_class_add(element: FerroHandle, name: *const c_char, length: i64) -> FerroStatus {
    status(|| {
        // SAFETY: the caller passes a string as `ferro_set_str` takes it.
        let name = unsafe { class_name(name, length) }?;
        if name.starts_with(':') {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, "a pseudo-class is set with ferro_pseudo_class_set"));
        }
        thread::check()?;
        self::element(element)?.classes().add(name);
        Ok(())
    })
}

/// Removes the style class `name` from `element`; [`FERRO_NOT_FOUND`] when it does not have it. UI
/// thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_style_class_remove(
    element: FerroHandle,
    name: *const c_char,
    length: i64,
) -> FerroStatus {
    status(|| {
        // SAFETY: the caller passes a string as `ferro_set_str` takes it.
        let name = unsafe { class_name(name, length) }?;
        thread::check()?;
        if self::element(element)?.classes().remove(name) {
            Ok(())
        } else {
            Err(Error::new(FERRO_NOT_FOUND, format!("the element has no class {name}")))
        }
    })
}

/// Whether `element` has the style class or pseudo-class `name`; `false` on a failure, which is
/// recorded. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_style_class_has(element: FerroHandle, name: *const c_char, length: i64) -> bool {
    guard(false, || {
        // SAFETY: the caller passes a string as `ferro_set_str` takes it.
        let found = unsafe { class_name(name, length) }
            .and_then(|name| thread::check().and_then(|()| Ok(self::element(element)?.classes().contains(name))));
        found.unwrap_or_else(|error| {
            error.record();
            false
        })
    })
}

/// Sets (`value` true) or clears the pseudo-class `name` (with its `:`, such as `:recording`) of
/// `element`: what a control written in C sets for its states, which styles select with
/// `:recording`. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_pseudo_class_set(
    element: FerroHandle,
    name: *const c_char,
    length: i64,
    value: bool,
) -> FerroStatus {
    status(|| {
        // SAFETY: the caller passes a string as `ferro_set_str` takes it.
        let name = unsafe { class_name(name, length) }?;
        if !name.starts_with(':') || name.len() == 1 {
            return Err(Error::new(
                FERRO_INVALID_ARGUMENT,
                format!("'{name}' is not a pseudo-class: it starts with ':'"),
            ));
        }
        thread::check()?;
        self::element(element)?.set_pseudo_class(name, value);
        Ok(())
    })
}

/// The styles of `target` (`0`: the application) and `styles` as a style.
fn styles_and_style(target: FerroHandle, styles: FerroHandle) -> Result<(Ref<Styles>, Rc<dyn IStyle>)> {
    thread::check()?;
    let object = handles::get(styles)?;
    let style: Rc<dyn IStyle> = if let Some(styles) = object.cast::<Styles>() {
        styles.into()
    } else if let Some(style) = object.cast::<StyleBase>() {
        style.into()
    } else {
        return Err(Error::new(FERRO_TYPE_MISMATCH, format!("a {} is not a style", object.get_type().name())));
    };
    let target = match target {
        0 => application()?.styles(),
        target => element(target)?.styles(),
    };
    Ok((target, style))
}

/// Adds `styles` (a `Styles` or a `Style` object: loaded from markup with
/// [`ferro_markup_load`](crate::ferro_markup_load), or made with `ferro_create`) to the styles of
/// `target` (`0`: the application, a styled element): they apply at once to the target and what it
/// holds. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_styles_add(target: FerroHandle, styles: FerroHandle) -> FerroStatus {
    status(|| {
        let (target, style) = styles_and_style(target, styles)?;
        target.add(style);
        Ok(())
    })
}

/// Takes `styles` out of the styles of `target` (`0`: the application); [`FERRO_NOT_FOUND`] when it
/// is not there. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_styles_remove(target: FerroHandle, styles: FerroHandle) -> FerroStatus {
    status(|| {
        let (target, style) = styles_and_style(target, styles)?;
        let address = style.as_object().map(|object| object as *const FerroObject);
        let found = target
            .snapshot()
            .iter()
            .find(|candidate| candidate.as_object().map(|object| object as *const FerroObject) == address)
            .cloned();
        match found {
            Some(found) if target.remove(found.clone()) => Ok(()),
            _ => Err(Error::new(FERRO_NOT_FOUND, "the styles are not in the styles of the target")),
        }
    })
}
