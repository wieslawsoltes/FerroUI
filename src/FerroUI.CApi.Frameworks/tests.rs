//! Hand-written mapping-shape tests for Wave 3 (#2101) framework C ABI areas:
//! - Pay-for-use default feature isolation.
//! - Opaque handles, callbacks with user-data + release function, and disposal (`reactive`).
//! - Opaque collections, mutators, and two-call handle slices (`dependency-injection`).
//! - Optional value structs, two-call sequences, zero-copy `FerroSlice` views, and
//!   length-checked fixed-size byte arrays (`fonts-web-core`).
//! - Two-call UTF-8 string getters and pure scalar/UTF-8 helpers (`dialogs`, `themes-fluent`,
//!   `markup-syntax`, `protranslate-core`).

#[test]
fn frameworks_crate_compiles_with_pay_for_use_features() {
    assert_eq!(ferroui_capi::shim::FERRO_OK, 0);
}

#[cfg(all(
    feature = "reactive",
    feature = "dependency-injection",
    feature = "fonts-web-core",
    feature = "dialogs",
    feature = "themes-fluent",
    feature = "markup-syntax",
    feature = "protranslate-core"
))]
mod framework_shape_tests {
    use ferroui_capi::shim::{FerroHandle, FERRO_INVALID_ARGUMENT, FERRO_OK};
    use ferroui_capi_base::{ferro_opaque_release, ferro_slice_release, FerroSlice};
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc::{channel, Sender};
    use std::sync::{LazyLock, Mutex};

    type Job = Box<dyn FnOnce() + Send>;

    static UI: LazyLock<Mutex<Sender<Job>>> = LazyLock::new(|| {
        let (sender, receiver) = channel::<Job>();
        std::thread::Builder::new()
            .name("ferroui-capi-frameworks-ui".into())
            .spawn(move || {
                assert_eq!(ferroui_capi::ferro_init(), FERRO_OK);
                for job in receiver {
                    job();
                }
            })
            .expect("ui thread starts");
        Mutex::new(sender)
    });

    fn on_ui<R: Send + 'static>(work: impl FnOnce() -> R + Send + 'static) -> R {
        let (sender, receiver) = channel();
        let job: Job = Box::new(move || {
            let _ = sender.send(std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)));
        });
        UI.lock()
            .unwrap_or_else(|error| error.into_inner())
            .send(job)
            .expect("ui thread runs");
        match receiver.recv().expect("ui thread answers") {
            Ok(result) => result,
            Err(panic) => std::panic::resume_unwind(panic),
        }
    }

    #[test]
    fn reactive_async_lock_callback_and_release_roundtrip() {
        static INVOKED: AtomicUsize = AtomicUsize::new(0);
        static RELEASED: AtomicUsize = AtomicUsize::new(0);

        unsafe extern "C" fn on_wait(user_data: *mut c_void) {
            assert!(!user_data.is_null());
            INVOKED.fetch_add(1, Ordering::SeqCst);
        }

        unsafe extern "C" fn on_release(user_data: *mut c_void) {
            assert!(!user_data.is_null());
            RELEASED.fetch_add(1, Ordering::SeqCst);
        }

        on_ui(|| {
            INVOKED.store(0, Ordering::SeqCst);
            RELEASED.store(0, Ordering::SeqCst);

            let mut lock: FerroHandle = 0;
            assert_eq!(
                unsafe { crate::reactive::ferro_async_lock_new(&mut lock) },
                FERRO_OK
            );
            assert_ne!(lock, 0);

            let mut marker = 42u32;
            let user_data = std::ptr::addr_of_mut!(marker).cast::<c_void>();
            assert_eq!(
                unsafe {
                    crate::reactive::ferro_async_lock_wait(
                        lock,
                        Some(on_wait),
                        user_data,
                        Some(on_release),
                    )
                },
                FERRO_OK
            );
            assert_eq!(INVOKED.load(Ordering::SeqCst), 1);
            assert_eq!(RELEASED.load(Ordering::SeqCst), 1);

            assert_eq!(crate::reactive::ferro_async_lock_dispose(lock), FERRO_OK);
            assert_eq!(ferro_opaque_release(lock), FERRO_OK);
        });
    }

    #[test]
    fn dependency_injection_collection_and_two_call_slice_roundtrip() {
        on_ui(|| {
            let mut services: FerroHandle = 0;
            assert_eq!(
                unsafe { crate::dependency_injection::ferro_service_collection_new(&mut services) },
                FERRO_OK
            );
            assert_ne!(services, 0);

            let mut empty = false;
            assert_eq!(
                unsafe {
                    crate::dependency_injection::ferro_service_collection_is_empty(
                        services, &mut empty,
                    )
                },
                FERRO_OK
            );
            assert!(empty);

            let mut read_only = true;
            assert_eq!(
                unsafe {
                    crate::dependency_injection::ferro_service_collection_is_read_only(
                        services,
                        &mut read_only,
                    )
                },
                FERRO_OK
            );
            assert!(!read_only);

            assert_eq!(
                crate::dependency_injection::ferro_service_collection_make_read_only(services),
                FERRO_OK
            );
            assert_eq!(
                unsafe {
                    crate::dependency_injection::ferro_service_collection_is_read_only(
                        services,
                        &mut read_only,
                    )
                },
                FERRO_OK
            );
            assert!(read_only);

            let mut len = -1i64;
            assert_eq!(
                unsafe {
                    crate::dependency_injection::ferro_service_collection_len(services, &mut len)
                },
                FERRO_OK
            );
            assert_eq!(len, 0);

            let mut count = -1i64;
            assert_eq!(
                unsafe {
                    crate::dependency_injection::ferro_service_collection_descriptors(
                        services,
                        std::ptr::null_mut(),
                        0,
                        &mut count,
                    )
                },
                FERRO_OK
            );
            assert_eq!(count, 0);

            assert_eq!(ferro_opaque_release(services), FERRO_OK);
        });
    }

    #[test]
    fn fonts_web_core_optional_struct_zero_copy_view_and_fixed_array_check() {
        on_ui(|| {
            // Optional value struct out: present case ("400 700") and absent case ("invalid").
            let weight_text = b"400 700";
            let mut range = crate::fonts_web_core::FerroFontsWebCoreFontWeightRange {
                start: 0.0,
                end: 0.0,
            };
            let mut present = false;
            assert_eq!(
                unsafe {
                    crate::fonts_web_core::ferro_fonts_web_core_parse_font_weight(
                        weight_text.as_ptr().cast(),
                        weight_text.len() as i64,
                        &mut range,
                        &mut present,
                    )
                },
                FERRO_OK
            );
            assert!(present);
            assert_eq!(range.start, 400.0);
            assert_eq!(range.end, 700.0);

            let auto_weight = b"auto";
            assert_eq!(
                unsafe {
                    crate::fonts_web_core::ferro_fonts_web_core_parse_font_weight(
                        auto_weight.as_ptr().cast(),
                        auto_weight.len() as i64,
                        &mut range,
                        &mut present,
                    )
                },
                FERRO_OK
            );
            assert!(!present);

            let bad_weight = b"not-a-weight";
            assert!(
                unsafe {
                    crate::fonts_web_core::ferro_fonts_web_core_parse_font_weight(
                        bad_weight.as_ptr().cast(),
                        bad_weight.len() as i64,
                        &mut range,
                        &mut present,
                    )
                } < 0
            );

            // Two-call sequence + zero-copy FerroSlice view roundtrip.
            let features = b"\"liga\" 1, \"kern\" 0";
            let mut count = 0i64;
            let _ = unsafe {
                crate::fonts_web_core::ferro_fonts_web_core_parse_feature_settings(
                    features.as_ptr().cast(),
                    features.len() as i64,
                    std::ptr::null_mut(),
                    0,
                    &mut count,
                )
            };
            assert_eq!(count, 2);

            let mut items = vec![
                crate::fonts_web_core::FerroFontsWebCoreFontFeatureSetting {
                    tag: [0; 4],
                    value: 0,
                };
                2
            ];
            assert_eq!(
                unsafe {
                    crate::fonts_web_core::ferro_fonts_web_core_parse_feature_settings(
                        features.as_ptr().cast(),
                        features.len() as i64,
                        items.as_mut_ptr(),
                        items.len() as i64,
                        &mut count,
                    )
                },
                FERRO_OK
            );
            assert_eq!(items[0].tag, *b"liga");
            assert_eq!(items[0].value, 1);
            assert_eq!(items[1].tag, *b"kern");
            assert_eq!(items[1].value, 0);

            let mut view = FerroSlice {
                data: std::ptr::null(),
                count: 0,
                item_size: 0,
                token: 0,
            };
            assert_eq!(
                unsafe {
                    crate::fonts_web_core::ferro_fonts_web_core_parse_feature_settings_view(
                        features.as_ptr().cast(),
                        features.len() as i64,
                        &mut view,
                    )
                },
                FERRO_OK
            );
            assert_eq!(view.count, 2);
            assert_ne!(view.token, 0);
            assert_eq!(ferro_slice_release(view.token), FERRO_OK);

            // Length-checked fixed byte array parameter rejects mismatched length fail-closed.
            let short_tag = b"IFT";
            let mut out_handle: FerroHandle = 0;
            assert_eq!(
                unsafe {
                    crate::fonts_web_core::ferro_fonts_web_core_parse_patch_map(
                        short_tag.as_ptr(),
                        short_tag.len() as i64,
                        std::ptr::null(),
                        0,
                        &mut out_handle,
                    )
                },
                FERRO_INVALID_ARGUMENT
            );
            assert_eq!(out_handle, 0);
        });
    }

    #[test]
    fn dialogs_themes_markup_and_protranslate_shapes() {
        on_ui(|| {
            // Two-call UTF-8 string output from dialogs and fluent themes.
            let mut len = 0i64;
            let _ = unsafe {
                crate::dialogs::ferro_about_ferro_dialog_version(
                    std::ptr::null_mut(),
                    0,
                    &mut len,
                )
            };
            assert!(len > 0);
            let mut buf = vec![0u8; (len as usize) + 1];
            assert_eq!(
                unsafe {
                    crate::dialogs::ferro_about_ferro_dialog_version(
                        buf.as_mut_ptr().cast(),
                        buf.len() as i64,
                        &mut len,
                    )
                },
                FERRO_OK
            );

            let mut accent_len = 0i64;
            let _ = unsafe {
                crate::themes_fluent::ferro_system_accent_colors_accent_key(
                    std::ptr::null_mut(),
                    0,
                    &mut accent_len,
                )
            };
            assert!(accent_len > 0);

            // Pure scalar / UTF-8 input helpers in markup-syntax and protranslate-core.
            let mut is_digit = false;
            assert_eq!(
                unsafe {
                    crate::markup_syntax::ferro_markup_syntax_is_digit('7' as u32, &mut is_digit)
                },
                FERRO_OK
            );
            assert!(is_digit);

            let mut is_letter = false;
            assert_eq!(
                unsafe {
                    crate::markup_syntax::ferro_markup_syntax_is_letter('F' as u32, &mut is_letter)
                },
                FERRO_OK
            );
            assert!(is_letter);

            let fmt = b"Hello {0}, you have {1} messages";
            let mut arg_count = 0i64;
            assert_eq!(
                unsafe {
                    crate::protranslate_core::ferro_protranslate_core_required_argument_count(
                        fmt.as_ptr().cast(),
                        fmt.len() as i64,
                        &mut arg_count,
                    )
                },
                FERRO_OK
            );
            assert_eq!(arg_count, 2);
        });
    }
}
