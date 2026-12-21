//! Hand-written mapping-shape tests for Wave 2 control crates (#2100):
//! - Columnar bulk memory-sharing shapes (100k-row SoA ingestion, UTF-8 arena offsets, zero-copy
//!   borrowed views with generation monotonicity, dirty ranges two-call protocol, fail-closed release).
//! - Wave 2 control classes, enums, value structs, and opaque handles across opt-in features.

#[cfg(feature = "columnar")]
mod columnar_tests {
    use crate::columnar::*;
    use ferroui_capi::FERRO_BAD_HANDLE;
    use ferroui_capi::shim::{
        FerroHandle, FERRO_BUFFER_TOO_SMALL, FERRO_INVALID_ARGUMENT, FERRO_OK,
        FERRO_TYPE_MISMATCH,
    };
    use ferroui_capi_base::{ferro_opaque_release, ferro_opaque_retain};

    #[test]
    fn columnar_bulk_100k_rows_and_zero_copy_views() {
        let kinds = [
            FERRO_COLUMNAR_KIND_I64,
            FERRO_COLUMNAR_KIND_F64,
            FERRO_COLUMNAR_KIND_BOOL,
            FERRO_COLUMNAR_KIND_UTF8,
        ];
        let mut handle: FerroHandle = 0;
        assert_eq!(
            unsafe { ferro_columnar_table_new(kinds.as_ptr(), kinds.len() as i64, &mut handle) },
            FERRO_OK
        );
        assert_ne!(handle, 0);

        let mut cols = 0i64;
        assert_eq!(
            unsafe { ferro_columnar_table_column_count(handle, &mut cols) },
            FERRO_OK
        );
        assert_eq!(cols, 4);

        let mut gen0 = 0u64;
        assert_eq!(
            unsafe { ferro_columnar_table_generation(handle, &mut gen0) },
            FERRO_OK
        );
        assert_eq!(gen0, 1);

        // Bulk ingest 100,000 rows in one FFI call per column.
        let n = 100_000usize;
        let ids: Vec<i64> = (0..n as i64).collect();
        let vals: Vec<f64> = (0..n).map(|i| (i as f64) * 0.25).collect();
        let flags: Vec<bool> = (0..n).map(|i| i % 2 == 0).collect();

        assert_eq!(
            unsafe { ferro_columnar_table_set_i64_column(handle, 0, ids.as_ptr(), n as i64) },
            FERRO_OK
        );
        assert_eq!(
            unsafe { ferro_columnar_table_set_f64_column(handle, 1, vals.as_ptr(), n as i64) },
            FERRO_OK
        );
        assert_eq!(
            unsafe { ferro_columnar_table_set_bool_column(handle, 2, flags.as_ptr(), n as i64) },
            FERRO_OK
        );

        let utf8 = b"alphaBetaGamma";
        let offsets = [0i64, 5, 9, 14];
        assert_eq!(
            unsafe {
                ferro_columnar_table_set_utf8_column(
                    handle,
                    3,
                    utf8.as_ptr().cast(),
                    utf8.len() as i64,
                    offsets.as_ptr(),
                    offsets.len() as i64,
                )
            },
            FERRO_OK
        );

        let mut rows = 0i64;
        assert_eq!(
            unsafe { ferro_columnar_table_row_count(handle, &mut rows) },
            FERRO_OK
        );
        assert_eq!(rows, n as i64);

        // Zero-copy borrowed views reflect exact data and current generation.
        let mut view_f64 = FerroColumnarView {
            data: std::ptr::null(),
            count: 0,
            stride: 0,
            generation: 0,
        };
        assert_eq!(
            unsafe { ferro_columnar_table_view_f64_column(handle, 1, &mut view_f64) },
            FERRO_OK
        );
        assert_eq!(view_f64.count, n as i64);
        assert_eq!(view_f64.stride, 8);
        assert_eq!(view_f64.generation, 5);
        assert!(!view_f64.data.is_null());
        let borrowed =
            unsafe { std::slice::from_raw_parts(view_f64.data.cast::<f64>(), n) };
        assert_eq!(borrowed[0], 0.0);
        assert_eq!(borrowed[n - 1], ((n - 1) as f64) * 0.25);

        // Two-call dirty range query + clear.
        let mut range_count = 0i64;
        assert_eq!(
            unsafe {
                ferro_columnar_table_dirty_ranges(handle, std::ptr::null_mut(), 0, &mut range_count)
            },
            FERRO_BUFFER_TOO_SMALL
        );
        assert_eq!(range_count, 2); // [0, 100000) and [0, 3)
        let mut ranges = vec![
            FerroColumnarRange { start: -1, count: -1 };
            range_count as usize
        ];
        assert_eq!(
            unsafe {
                ferro_columnar_table_dirty_ranges(
                    handle,
                    ranges.as_mut_ptr(),
                    ranges.len() as i64,
                    &mut range_count,
                )
            },
            FERRO_OK
        );
        assert_eq!(ranges[0], FerroColumnarRange { start: 0, count: n as i64 });
        assert_eq!(ranges[1], FerroColumnarRange { start: 0, count: 3 });

        assert_eq!(ferro_columnar_table_clear_dirty_ranges(handle), FERRO_OK);
        assert_eq!(
            unsafe {
                ferro_columnar_table_dirty_ranges(handle, std::ptr::null_mut(), 0, &mut range_count)
            },
            FERRO_OK
        );
        assert_eq!(range_count, 0);

        // Type mismatch & bad UTF-8 offsets fail cleanly without mutating state.
        assert_eq!(
            unsafe { ferro_columnar_table_set_f64_column(handle, 0, vals.as_ptr(), 1) },
            FERRO_TYPE_MISMATCH
        );
        let bad_offsets = [0i64, 10, 5];
        assert_eq!(
            unsafe {
                ferro_columnar_table_set_utf8_column(
                    handle,
                    3,
                    utf8.as_ptr().cast(),
                    utf8.len() as i64,
                    bad_offsets.as_ptr(),
                    bad_offsets.len() as i64,
                )
            },
            FERRO_INVALID_ARGUMENT
        );

        // Retain/release ref-counting and fail-closed retired handle.
        assert_eq!(ferro_opaque_retain(handle), FERRO_OK);
        assert_eq!(ferro_opaque_release(handle), FERRO_OK);
        assert_eq!(
            unsafe { ferro_columnar_table_row_count(handle, &mut rows) },
            FERRO_OK
        );
        assert_eq!(ferro_opaque_release(handle), FERRO_OK);
        assert_eq!(
            unsafe { ferro_columnar_table_row_count(handle, &mut rows) },
            FERRO_BAD_HANDLE
        );
    }
}

#[cfg(all(feature = "charts", feature = "media3d", feature = "edit-core"))]
mod wave2_ui_shape_tests {
    use ferroui_capi::shim::{FerroHandle, FERRO_OK};
    use std::sync::mpsc::{channel, Sender};
    use std::sync::{LazyLock, Mutex};

    type Job = Box<dyn FnOnce() + Send>;

    static UI: LazyLock<Mutex<Sender<Job>>> = LazyLock::new(|| {
        let (sender, receiver) = channel::<Job>();
        std::thread::Builder::new()
            .name("ferroui-capi-controls-extra-ui".into())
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
    fn wave2_control_object_const_and_struct_roundtrip() {
        on_ui(|| {
            // Class registration, construction, property getter/setter on a Wave 2 control crate.
            assert_eq!(crate::charts::ferro_charts_register_types(), FERRO_OK);
            let mut axis: FerroHandle = 0;
            assert_eq!(unsafe { crate::charts::ferro_axis_new(&mut axis) }, FERRO_OK);
            assert_ne!(axis, 0);
            assert_eq!(
                crate::charts::ferro_axis_set_is_visible(axis, false),
                FERRO_OK
            );
            let mut visible = true;
            assert_eq!(
                unsafe { crate::charts::ferro_axis_is_visible(axis, &mut visible) },
                FERRO_OK
            );
            assert!(!visible);
            assert_eq!(ferroui_capi::ferro_release(axis), FERRO_OK);

            // Constant getter across C ABI string two-call shape.
            let mut len = 0i64;
            let _ = unsafe {
                crate::charts::ferro_charts_charts_xml_namespace(
                    std::ptr::null_mut(),
                    0,
                    &mut len,
                )
            };
            assert!(len > 0);
            let mut buf = vec![0u8; (len as usize) + 1];
            assert_eq!(
                unsafe {
                    crate::charts::ferro_charts_charts_xml_namespace(
                        buf.as_mut_ptr().cast(),
                        buf.len() as i64,
                        &mut len,
                    )
                },
                FERRO_OK
            );

            // C struct mirror roundtrip for Wave 2 value structs.
            let seg = crate::edit_core::FerroEditCoreSimpleSegment {
                offset: 12,
                length: 34,
            };
            let rust_seg = seg.into_rust().ok().expect("segment into_rust");
            assert_eq!(
                crate::edit_core::FerroEditCoreSimpleSegment::from_rust(&rust_seg),
                seg
            );
            assert_eq!(crate::media3d::ferro_media3d_register_types(), FERRO_OK);
        });
    }
}
