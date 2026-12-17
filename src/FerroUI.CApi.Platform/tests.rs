//! Hand-written mapping-shape tests for Wave 4 (#2102) platform services and target-gated
//! backend C ABI areas:
//! - Pay-for-use default feature isolation (`default = []`).
//! - Media source ID allocation and opaque error handles (`media`).
//! - Value struct constructor & method roundtrip, UTF-8 validation, and two-call string getter
//!   (`designer-core`).
//! - Target-gated platform structs and enums (`native`, `metal` on Apple/macOS).

#[test]
fn platform_crate_compiles_with_pay_for_use_features() {
    assert_eq!(ferroui_capi::shim::FERRO_OK, 0);
}

#[cfg(all(feature = "media", feature = "designer-core"))]
mod platform_shape_tests {
    use ferroui_capi::shim::{FerroHandle, FERRO_OK};
    use ferroui_capi_base::ferro_opaque_release;
    use std::sync::mpsc::{channel, Sender};
    use std::sync::{LazyLock, Mutex};

    type Job = Box<dyn FnOnce() + Send>;

    static UI: LazyLock<Mutex<Sender<Job>>> = LazyLock::new(|| {
        let (sender, receiver) = channel::<Job>();
        std::thread::Builder::new()
            .name("ferroui-capi-platform-ui".into())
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
    fn media_source_id_monotonic_and_error_handle_lifecycle() {
        on_ui(|| {
            let mut id1 = 0u64;
            let mut id2 = 0u64;
            assert_eq!(
                unsafe { crate::media::ferro_media_allocate_source_id(&mut id1) },
                FERRO_OK
            );
            assert_eq!(
                unsafe { crate::media::ferro_media_allocate_source_id(&mut id2) },
                FERRO_OK
            );
            assert!(id2 > id1);

            let mut cancelled: FerroHandle = 0;
            assert_eq!(
                unsafe { crate::media::ferro_media_error_cancelled(&mut cancelled) },
                FERRO_OK
            );
            assert_ne!(cancelled, 0);
            assert_eq!(ferro_opaque_release(cancelled), FERRO_OK);
        });
    }

    #[test]
    fn designer_core_value_struct_utf8_and_validation_roundtrip() {
        on_ui(|| {
            // Two-call UTF-8 constant string retrieval.
            let mut len = 0i64;
            let _ = unsafe {
                crate::designer_core::ferro_designer_core_design_namespace(
                    std::ptr::null_mut(),
                    0,
                    &mut len,
                )
            };
            assert!(len > 0);
            let mut buf = vec![0u8; (len as usize) + 1];
            assert_eq!(
                unsafe {
                    crate::designer_core::ferro_designer_core_design_namespace(
                        buf.as_mut_ptr().cast(),
                        buf.len() as i64,
                        &mut len,
                    )
                },
                FERRO_OK
            );

            // Value struct constructor + method call across FFI.
            let mut span = crate::designer_core::FerroDesignerCoreSourceSpan { start: 0, end: 0 };
            assert_eq!(
                unsafe { crate::designer_core::ferro_source_span_new(10, 42, &mut span) },
                FERRO_OK
            );
            assert_eq!(span.start, 10);
            assert_eq!(span.end, 42);
            let mut span_len = 0i64;
            assert_eq!(
                unsafe { crate::designer_core::ferro_source_span_len(&span, &mut span_len) },
                FERRO_OK
            );
            assert_eq!(span_len, 32);

            // UTF-8 name validation returns OK on valid identifier, negative status on invalid.
            let good = b"MainWindow";
            assert_eq!(
                unsafe {
                    crate::designer_core::ferro_designer_core_validate_name(
                        good.as_ptr().cast(),
                        good.len() as i64,
                    )
                },
                FERRO_OK
            );
            let bad = b" leading-space ";
            assert!(
                unsafe {
                    crate::designer_core::ferro_designer_core_validate_name(
                        bad.as_ptr().cast(),
                        bad.len() as i64,
                    )
                } < 0
            );
        });
    }

    #[cfg(all(target_os = "macos", feature = "native"))]
    #[test]
    fn macos_native_enum_conversion_is_fail_closed() {
        assert!(crate::native::enums::ferro_native_rendering_mode_from(1).is_ok());
        assert!(crate::native::enums::ferro_native_rendering_mode_from(999).is_err());
    }
}
