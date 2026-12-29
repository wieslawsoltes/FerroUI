//! Main-thread AppKit protocol tests of text input commits and the content hints of R12
//! (`docs/porting/winui-rich-text.md`). Uses the actual view of a FerroUI window,
//! not a second text field or a synthetic options object. No keyboard event is
//! sent outside this process and no native prediction service is enabled.
//!
//! Only a client of the exact-edit connection (RichEditBox) sets a hint; a TextBox
//! keeps upstream's no-op `SetOptions` (decision D5), and focusing one clears the
//! hint a RichEditBox left.

#[cfg(not(target_os = "macos"))]
fn main() {
    println!("text_input_options: macOS only, skipped");
}

#[cfg(target_os = "macos")]
fn main() {
    macos::run();
}

#[cfg(target_os = "macos")]
mod common;

#[cfg(target_os = "macos")]
mod macos {
    use super::common::FerroNativePlatformExtensions;
    use ferroui_base::data::TemplateBinding;
    use ferroui_base::input::text_input::{TextInputContentType, TextInputOptions};
    use ferroui_base::input::{InputElement, InputScope, InputScopeNameValue};
    use ferroui_base::interactivity::RoutingStrategies;
    use ferroui_base::platform::IMacOSTopLevelPlatformHandle;
    use ferroui_base::threading::Dispatcher;
    use ferroui_controls::presenters::ContentPresenter;
    use ferroui_controls::templates::{FuncControlTemplate, FuncTemplateNameScopeExtensions};
    use ferroui_controls::presenters::TextPresenter;
    use ferroui_controls::{
        AppBuilder, Application, Border, Button, ContentControl, Control, RichEditBox, StackPanel,
        TextBox, Window,
    };
    use ferroui_platform_integration::HarfBuzzApplicationExtensions;
    use ferroui_native::{
        FerroNativePlatformOptions, FerroNativeRenderingMode,
        MacOSTopLevelHandle,
    };
    use ferroui_platform_integration::SkiaApplicationExtensions;
    use std::cell::RefCell;
    use std::ffi::{c_char, c_void, CStr};
    use std::rc::Rc;

    type Id = *mut c_void;
    type Sel = *mut c_void;

    #[repr(C)]
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct Range {
        location: usize,
        length: usize,
    }

    const NO_REPLACEMENT: Range = Range {
        location: isize::MAX as usize,
        length: 0,
    };

    #[link(name = "objc")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> Id;
        fn objc_getProtocol(name: *const c_char) -> Id;
        fn sel_registerName(name: *const c_char) -> Sel;
        fn objc_msgSend();
        fn objc_autoreleasePoolPush() -> Id;
        fn objc_autoreleasePoolPop(pool: Id);
        fn dlsym(handle: Id, name: *const c_char) -> Id;
    }

    // Each helper uses the exact C ABI of the named Objective-C selector.
    // All receivers and returned objects live in run()'s autorelease pool.
    fn send_id(object: Id, selector: &CStr) -> Id {
        unsafe {
            let send: unsafe extern "C" fn(Id, Sel) -> Id =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            send(object, sel_registerName(selector.as_ptr()))
        }
    }

    fn send_range(object: Id, selector: &CStr) -> Range {
        unsafe {
            let send: unsafe extern "C" fn(Id, Sel) -> Range =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            send(object, sel_registerName(selector.as_ptr()))
        }
    }

    fn send_void(object: Id, selector: &CStr) {
        unsafe {
            let send: unsafe extern "C" fn(Id, Sel) =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            send(object, sel_registerName(selector.as_ptr()));
        }
    }

    fn conforms(object: Id, protocol: &CStr) -> bool {
        unsafe {
            let protocol = objc_getProtocol(protocol.as_ptr());
            if protocol.is_null() {
                return false;
            }
            let send: unsafe extern "C" fn(Id, Sel, Id) -> bool =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            send(
                object,
                sel_registerName(c"conformsToProtocol:".as_ptr()),
                protocol,
            )
        }
    }

    /// Public NSString globals may be absent on a supported pre-14 system.
    /// Resolving them at runtime tests that version's documented fallback.
    fn content_constant(name: &CStr) -> Id {
        unsafe {
            let symbol = dlsym(-2_isize as Id, name.as_ptr()); // Darwin RTLD_DEFAULT
            if symbol.is_null() {
                std::ptr::null_mut()
            } else {
                *symbol.cast::<Id>()
            }
        }
    }

    fn assert_content(view: Id, name: Option<&CStr>) {
        let actual = send_id(view, c"contentType");
        let expected = name.map_or(std::ptr::null_mut(), content_constant);
        if expected.is_null() {
            assert!(actual.is_null(), "native semantic hint: {name:?}");
        } else {
            assert!(!actual.is_null(), "native semantic hint: {name:?}");
            // NSString copy semantics do not require pointer identity.
            let equal = unsafe {
                let send: unsafe extern "C" fn(Id, Sel, Id) -> bool =
                    std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                send(
                    actual,
                    sel_registerName(c"isEqualToString:".as_ptr()),
                    expected,
                )
            };
            assert!(equal, "native semantic hint: {name:?}");
        }
    }

    fn native_string(text: &CStr) -> Id {
        unsafe {
            let string: unsafe extern "C" fn(Id, Sel, *const c_char) -> Id =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            string(
                objc_getClass(c"NSString".as_ptr()),
                sel_registerName(c"stringWithUTF8String:".as_ptr()),
                text.as_ptr(),
            )
        }
    }

    fn set_marked_text(view: Id) {
        unsafe {
            let mark: unsafe extern "C" fn(Id, Sel, Id, Range, Range) =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            mark(
                view,
                sel_registerName(c"setMarkedText:selectedRange:replacementRange:".as_ptr()),
                native_string(c"preview"),
                Range {
                    location: 7,
                    length: 0,
                },
                NO_REPLACEMENT,
            );
        }
    }

    fn insert_text(view: Id, text: &CStr) {
        unsafe {
            let insert: unsafe extern "C" fn(Id, Sel, Id, Range) =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            insert(
                view,
                sel_registerName(c"insertText:replacementRange:".as_ptr()),
                native_string(text),
                NO_REPLACEMENT,
            );
        }
    }

    fn check_view() {
        let _builder = AppBuilder::configure::<Application>()
            .use_harfbuzz()
            .use_ferro_native()
            .use_skia()
            .with(Rc::new(FerroNativePlatformOptions {
                rendering_mode: vec![FerroNativeRenderingMode::Software],
                ..Default::default()
            }))
            .setup_without_starting();
        let owner = RichEditBox::new();
        owner.set_template(Some(FuncControlTemplate::for_type::<RichEditBox>(
            |_, scope| {
                let host = Border::new();
                host.set_name(Some("ContentElement".to_owned()));
                host.register_in_name_scope(&**scope).upcast()
            },
        )));
        owner.set_height(80.0);
        owner.set_text("abcd").unwrap();
        owner.set_is_text_prediction_enabled(true);
        let other = Button::new();
        other.set_focusable(true);
        other.set_height(24.0);
        let text_box = TextBox::new();
        text_box.set_template(Some(FuncControlTemplate::for_type::<TextBox>(|_, scope| {
            let presenter = TextPresenter::new();
            presenter.set_name(Some("PART_TextPresenter".to_owned()));
            let text = TextBox::text_property().as_property();
            presenter.bind_binding(TextPresenter::text_property().as_property(), &TemplateBinding::new(text));
            presenter.register_in_name_scope(&**scope).upcast()
        })));
        text_box.set_height(24.0);
        text_box.set_text(Some("legacy"));
        let panel = StackPanel::new();
        panel.children().add(owner.clone());
        panel.children().add(other.clone());
        panel.children().add(text_box.clone());
        let window = Window::new();
        window.set_template(Some(FuncControlTemplate::for_type::<Window>(|_, scope| {
            let presenter = ContentPresenter::new();
            presenter.set_name(Some("PART_ContentPresenter".to_owned()));
            let content = ContentControl::content_property().as_property();
            presenter.bind_binding(content, &TemplateBinding::new(content));
            presenter.register_in_name_scope(&**scope).upcast()
        })));
        window.set_width(300.0);
        window.set_height(180.0);
        window.set_content(Some(Control::boxed(panel)));
        window.show();
        Dispatcher::ui_thread().run_jobs(None);
        assert!(owner.focus());
        let handle = window.try_get_platform_handle().unwrap();
        let handle = handle
            .as_any()
            .downcast_ref::<MacOSTopLevelHandle>()
            .unwrap();
        let view = handle.ns_view() as Id;
        assert!(conforms(view, c"NSTextInputClient"));
        // This protocol exists on macOS 11+, including both current CI hosts.
        if !unsafe { objc_getProtocol(c"NSTextContent".as_ptr()) }.is_null() {
            assert!(conforms(view, c"NSTextContent"));
        }

        let supported = [
            (InputScopeNameValue::Url, c"NSTextContentTypeURL"),
            (
                InputScopeNameValue::EmailSmtpAddress,
                c"NSTextContentTypeEmailAddress",
            ),
            (
                InputScopeNameValue::EmailNameOrAddress,
                c"NSTextContentTypeEmailAddress",
            ),
            (
                InputScopeNameValue::PersonalFullName,
                c"NSTextContentTypeName",
            ),
            (
                InputScopeNameValue::TelephoneNumber,
                c"NSTextContentTypeTelephoneNumber",
            ),
        ];
        for name in InputScopeNameValue::ALL {
            owner.set_input_scope(Some(InputScope::with_name_value(name)));
            assert_content(
                view,
                supported
                    .iter()
                    .find(|(key, _)| *key == name)
                    .map(|(_, value)| *value),
            );
        }

        let scope = InputScope::with_name_value(InputScopeNameValue::EmailSmtpAddress);
        owner.set_input_scope(Some(scope.clone()));
        scope
            .names()
            .get(0)
            .set_name_value(InputScopeNameValue::PersonalFullName);
        assert_content(view, Some(c"NSTextContentTypeName"));
        owner.select(1, 3);
        owner.editor().clear_history();
        set_marked_text(view);
        assert!(owner.editor().is_composing());
        let preview = owner.rich_document().snapshot();
        let marked = send_range(view, c"markedRange");
        assert_eq!(marked.length, 7);
        let context = send_id(view, c"inputContext");
        assert!(!context.is_null());
        owner.set_input_scope(Some(InputScope::with_name_value(InputScopeNameValue::Url)));
        assert_content(view, Some(c"NSTextContentTypeURL"));
        assert_eq!(send_range(view, c"markedRange"), marked);
        assert_eq!(send_id(view, c"inputContext"), context);
        assert_eq!(owner.rich_document().snapshot(), preview);
        assert!(!owner.can_undo());

        TextInputOptions::set_is_sensitive(&owner, true);
        assert_content(view, None);
        assert_eq!(send_range(view, c"markedRange"), marked);
        TextInputOptions::set_is_sensitive(&owner, false);
        assert_content(view, Some(c"NSTextContentTypeURL"));
        TextInputOptions::set_content_type(&owner, TextInputContentType::Password);
        assert_content(view, None);
        TextInputOptions::set_content_type(&owner, TextInputContentType::Normal);
        assert_content(view, Some(c"NSTextContentTypeURL"));
        owner.set_is_text_prediction_enabled(false);
        assert_content(view, None);
        owner.set_is_text_prediction_enabled(true);
        assert_content(view, Some(c"NSTextContentTypeURL"));
        send_void(view, c"unmarkText");
        assert!(!owner.editor().is_composing());

        assert!(other.focus());
        assert_content(view, None);
        owner.set_input_scope(Some(InputScope::with_name_value(
            InputScopeNameValue::TelephoneNumber,
        )));
        assert_content(view, None);
        assert!(owner.focus());
        assert_content(view, Some(c"NSTextContentTypeTelephoneNumber"));

        // A connection client without a scope: its content type decides.
        owner.set_input_scope(None::<ferroui_base::Ref<InputScope>>);
        TextInputOptions::set_content_type(&owner, TextInputContentType::Email);
        assert_content(view, Some(c"NSTextContentTypeEmailAddress"));

        // A TextBox (legacy client, D5): upstream's SetOptions is a no-op. Focusing it
        // clears the hint the RichEditBox left, and its own content type sets none.
        for content_type in [
            TextInputContentType::Email,
            TextInputContentType::Url,
            TextInputContentType::Name,
        ] {
            TextInputOptions::set_content_type(&text_box, content_type);
            assert!(text_box.focus());
            assert_content(view, None);
            assert!(owner.focus());
            assert_content(view, Some(c"NSTextContentTypeEmailAddress"));
        }
        // The TextBox is the client of the view (its preedit reaches it) and still has no hint.
        assert!(text_box.focus());
        text_box.set_caret_index(6);
        set_marked_text(view);
        assert!(text_box.is_composing_text());
        assert_content(view, None);
        send_void(view, c"unmarkText");
        assert!(!text_box.is_composing_text());

        let commits = Rc::new(RefCell::new(Vec::new()));
        let recorded = commits.clone();
        let _handler = text_box.add_disposable_handler_with(
            &InputElement::text_input_event(),
            move |_, event| {
                recorded.borrow_mut().push((event.text.clone(), event.is_from_input_method()));
            },
            RoutingStrategies::BUBBLE,
            true,
        );
        insert_text(view, c"{");
        // The view tags an input method's commit with the `text-editor` feature only; without
        // it every commit is a plain text input event, as on main.
        assert_eq!(&*commits.borrow(), &[(Some("{".to_owned()), cfg!(feature = "text-editor"))]);
        assert_eq!(text_box.text().as_deref(), Some("legacy{"));

        window.close();
        Dispatcher::ui_thread().run_jobs(None);
        println!("text_input_options: content hints, focus, preedit and delayed commit checks passed");
    }

    pub fn run() {
        // SAFETY: this dedicated harness runs AppKit on the main thread; the
        // pool encloses every Objective-C value used by the test.
        let pool = unsafe { objc_autoreleasePoolPush() };
        check_view();
        unsafe { objc_autoreleasePoolPop(pool) };
    }
}
