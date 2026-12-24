//! The C header is generated from the sources of the crate, never written by hand: this test
//! writes it with cbindgen and compares it with `include/ferroui.h`. With
//! `FERROUI_CAPI_WRITE_HEADER=1` it writes the file instead, and with `FERROUI_CAPI_HEADER_OUT=<path>`
//! it also writes the generated header to `path`.

use std::path::Path;

fn generated() -> String {
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let config = cbindgen::Config::from_file(crate_dir.join("cbindgen.toml")).expect("cbindgen.toml");
    let bindings = cbindgen::Builder::new()
        .with_config(config)
        .with_src(crate_dir.join("lib.rs"))
        .generate()
        .expect("cbindgen reads the sources");
    let mut header = Vec::new();
    bindings.write(&mut header);
    String::from_utf8(header).expect("UTF-8")
}

#[test]
fn the_header_is_up_to_date() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("include").join("ferroui.h");
    let header = generated();
    if std::env::var_os("FERROUI_CAPI_WRITE_HEADER").is_some() {
        std::fs::write(&path, &header).expect("the header is written");
        return;
    }
    // A build machine that builds a commit for another writes the header where that one reads it.
    if let Some(out) = std::env::var_os("FERROUI_CAPI_HEADER_OUT") {
        std::fs::write(out, &header).expect("the header is written to FERROUI_CAPI_HEADER_OUT");
    }
    let current = std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
    assert!(
        current == header,
        "include/ferroui.h is not the header of the sources: write it again with \
         FERROUI_CAPI_WRITE_HEADER=1 cargo test -p ferroui-capi --lib header\n{}",
        changed_lines(&current, &header)
    );
}

/// The lines that differ between the file and the generated header, by line number (at most
/// 200), so that a run without the write (CI) says what changed.
fn changed_lines(current: &str, generated: &str) -> String {
    use std::fmt::Write as _;
    let (current, generated): (Vec<&str>, Vec<&str>) = (current.lines().collect(), generated.lines().collect());
    let mut report = String::new();
    for index in 0..current.len().max(generated.len()) {
        let (was, now) = (current.get(index), generated.get(index));
        if was != now {
            let _ = writeln!(report, "line {}:\n  - {}\n  + {}", index + 1, was.unwrap_or(&""), now.unwrap_or(&""));
            if report.lines().count() >= 600 {
                break;
            }
        }
    }
    report
}

#[test]
fn the_header_declares_every_export() {
    let header = generated();
    for name in [
        "ferro_abi_version",
        "ferro_init",
        "ferro_last_error",
        "ferro_type_id",
        "ferro_property_id",
        "ferro_event_id",
        "ferro_create",
        "ferro_release",
        "ferro_set_str",
        "ferro_set_f64",
        "ferro_set_i64",
        "ferro_set_bool",
        "ferro_set_handle",
        "ferro_get_str",
        "ferro_add_child",
        "ferro_subscribe",
        "ferro_post",
        "ferro_app_run",
        "ferro_show",
        "ferro_get_f64_or",
        "ferro_get_i64_or",
        "ferro_get_bool_or",
        "ferro_timer_start",
        "ferro_timer_stop",
        "ferro_event_x",
        "ferro_event_y",
        "ferro_event_button",
        "ferro_event_key",
        "ferro_focus",
        "ferro_api_fingerprint",
        "ferro_frame_open",
        "ferro_frame_commit",
        "ferro_frame_commit_bytes",
        "ferro_frame_dispatcher",
        "ferro_app_init_hosted",
        "ferro_app_pump",
        "ferro_app_next_wake",
        "ferro_app_set_wake",
        "ferro_app_wait_handle",
        "ferro_app_loop_kind",
        "ferro_view_create",
        "ferro_view_native_handle",
        "ferro_view_set_bounds",
        "ferro_view_close",
        "ferro_operation_status",
        "ferro_operation_on_complete",
        "ferro_operation_release",
        "ferro_set_values",
        "ferro_get_values",
        "ferro_subscribe_values",
        "ferro_get_api",
        "ferro_api_features",
        "ferro_release_any",
        "ferro_weak_new",
        "ferro_wrapper_set",
        "ferro_asset_scheme",
        "ferro_app_frame",
        "ferro_compiled_load",
    ] {
        assert!(header.contains(&format!("{name}(")), "the header declares {name}");
    }
    for name in [
        "typedef uint64_t FerroHandle;",
        "typedef int32_t FerroStatus;",
        "#define FERRO_WRONG_THREAD -7",
        "#define FERRO_PENDING 1",
        "} FerroValueData;",
        "} FerroApi;",
    ] {
        assert!(header.contains(name), "the header has {name}");
    }
}
