//! Compiled markup through the ABI (#2114): `ferro_compiled_load` creates a compiled document by URI
//! and gives its named elements. The test registers a compiled loader of its own, as the library of
//! an application registers the one its build generates.

use super::support::*;
use crate::*;
use ferroui_base::controls::{NameScope, NameScopeRef};
use ferroui_base::platform::{register_assets, IAssetLoader, StandardAssetLoader};
use ferroui_base::{BoxedValue, FerroLocator, FerroObject, Ref};
use ferroui_controls::{StackPanel, TextBlock};
use ferroui_markup_xaml::{FerroXamlLoader, XamlLoadError};
use std::ffi::c_char;
use std::rc::Rc;

/// The compiled loader of the assembly `CApiTests`: one document with a named text block.
fn try_load(
    _service_provider: Option<&Rc<dyn ferroui_base::metadata::IServiceProvider>>,
    uri: &str,
) -> Result<Option<BoxedValue>, XamlLoadError> {
    if !uri.eq_ignore_ascii_case("ferres://CApiTests/Main.xaml") {
        return Ok(None);
    }
    let panel = StackPanel::new();
    let title = TextBlock::new();
    title.set_text(Some("compiled"));
    panel.children().add(&title);
    let scope = NameScopeRef(Rc::new(NameScope::new()));
    scope.0.register("Title", title.upcast::<FerroObject>());
    NameScope::set_name_scope(&panel, Some(scope));
    let root: Ref<FerroObject> = panel.upcast();
    Ok(Some(Rc::new(root)))
}

fn set_up() {
    // A loader of the platform for the assembly of the test: the one bound may be the wrapper of
    // another test, made before any loader of the platform was there.
    let loader: Rc<dyn IAssetLoader> = Rc::new(StandardAssetLoader::new(None));
    FerroLocator::current_mutable().bind::<dyn IAssetLoader>().to_constant(loader);
    register_assets("CApiTests", &[]);
    FerroXamlLoader::register_compiled_xaml("CApiTests", try_load);
}

#[test]
fn a_compiled_document_is_created_with_its_named_elements() {
    let _assets = cross_thread_posts();
    // What the UI thread saw is compared on the thread of the test, where a failure is reported.
    let (root, elements, error, text, root_type, bare) = ui(|| {
        set_up();
        let names: [*const c_char; 3] = [c"Title".as_ptr(), c"Missing".as_ptr(), std::ptr::null()];
        let mut elements = [7u64; 3];
        // SAFETY: a literal URI, three names and three elements.
        let root = unsafe {
            ferro_compiled_load(c"ferres://CApiTests/Main.xaml".as_ptr(), -1, names.as_ptr(), 3, elements.as_mut_ptr())
        };
        let error = last_error();
        let text = if elements[0] != 0 && elements[0] != 7 { get_str(elements[0], "Text").ok() } else { None };
        let root_type = if root != 0 { ferro_type_of(root) } else { 0 };
        for handle in [elements[0], root] {
            if handle != 0 && handle != 7 {
                ferro_release(handle);
            }
        }
        // Without names.
        // SAFETY: a literal URI and no names.
        let bare = unsafe {
            ferro_compiled_load(c"ferres://CApiTests/Main.xaml".as_ptr(), -1, std::ptr::null(), 0, std::ptr::null_mut())
        };
        if bare != 0 {
            ferro_release(bare);
        }
        (root, elements, error, text, root_type, bare)
    });
    assert_ne!(root, 0, "{error}");
    assert_ne!(elements[0], 0, "the element named Title");
    assert_eq!(text.as_deref(), Some("compiled"));
    assert_eq!(elements[1], 0, "no element has the name");
    assert_eq!(elements[2], 0, "a NULL name");
    assert_eq!(root_type, ui(|| type_id("StackPanel")));
    assert_ne!(bare, 0);
}

#[test]
fn a_document_that_is_not_compiled_is_refused() {
    let _assets = cross_thread_posts();
    ui(|| {
        set_up();
        // SAFETY: literal URIs; a count without arrays is refused.
        unsafe {
            let missing = ferro_compiled_load(
                c"ferres://CApiTests/Other.xaml".as_ptr(),
                -1,
                std::ptr::null(),
                0,
                std::ptr::null_mut(),
            );
            assert_eq!(missing, 0);
            assert_eq!(ferro_last_error_code(), FERRO_INVALID_VALUE);
            let relative = ferro_compiled_load(c"Main.xaml".as_ptr(), -1, std::ptr::null(), 0, std::ptr::null_mut());
            assert_eq!(relative, 0);
            assert_eq!(ferro_last_error_code(), FERRO_INVALID_ARGUMENT);
            let arrays = ferro_compiled_load(
                c"ferres://CApiTests/Main.xaml".as_ptr(),
                -1,
                std::ptr::null(),
                1,
                std::ptr::null_mut(),
            );
            assert_eq!(arrays, 0);
            assert_eq!(ferro_last_error_code(), FERRO_NULL_POINTER);
        }
    });
}
