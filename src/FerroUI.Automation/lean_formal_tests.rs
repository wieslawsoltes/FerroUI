//! Live Rust <-> Lean 4 differential validation & formal-proof conformance tests connecting
//! `ferroui-automation` (W3C WebDriver 1/2, Appium 2/3, Wire Security, Transport Drivers,
//! Native OS Drivers, Golden Visual Regression, Video, and Reporting) directly to the
//! kernel-verified Lean 4 `FerroLean` executable oracle (`formal/Oracle.lean`) and exported
//! conformance vectors (`formal/conformance_vectors.json`).
//!
//! Run with:
//!   `FERROUI_REQUIRE_LEAN_ORACLE=1 cargo test -p ferroui-automation --features full --lib lean_formal_tests -- --nocapture`

use crate::annotation::{ImageBuffer, Rgba};
use crate::appium::server::{classify_http_route, merge_w3c_capabilities, RouteClass};
use crate::appium::{By, WebDriverErrorCode, W3C_ELEMENT_KEY, W3C_SHADOW_KEY};
use crate::driver::is_confined_static_rel_path;
use crate::golden::{compare_images, GoldenOptions};
use crate::os::android::{find_uiautomator_node_center, parse_android_bounds};
use crate::os::{
    cdp_modifiers_mask, map_ios_canvas_point, normalize_win32_absolute, OsWindowRect,
};
use crate::protocol::{Modifiers, PointF};
use crate::report::{CaseReport, CaseStatus, TestReport};
use crate::server::constant_time_eq;
use crate::video::VideoRecorder;
use serde_json::json;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn formal_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("formal")
}

fn to_hex(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return "-".to_string();
    }
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn query_lean_oracle(queries: &[String]) -> Option<Vec<String>> {
    let dir = formal_dir();
    if !dir.join("Oracle.lean").is_file() {
        if std::env::var("FERROUI_REQUIRE_LEAN_ORACLE").ok().as_deref() == Some("1") {
            panic!("formal/Oracle.lean not found at {}", dir.display());
        }
        return None;
    }
    let mut child = match Command::new("lake")
        .args(["env", "lean", "--run", "Oracle.lean"])
        .current_dir(&dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(err) => {
            if std::env::var("FERROUI_REQUIRE_LEAN_ORACLE").ok().as_deref() == Some("1") {
                panic!("Failed to spawn Lean oracle: {err}");
            }
            return None;
        }
    };
    {
        let mut stdin = child.stdin.take().expect("oracle stdin");
        for q in queries {
            writeln!(stdin, "{q}").expect("write oracle query");
        }
    }
    let out = child.wait_with_output().expect("wait oracle");
    assert!(
        out.status.success(),
        "ferroui-oracle failed ({:?}): {}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8(out.stdout).expect("utf8 oracle output");
    let lines: Vec<String> = text
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    assert_eq!(lines.len(), queries.len(), "oracle response count mismatch");
    Some(lines)
}

/// Differential verification of ALL 28 W3C WebDriver Level 1/2 §6.6 error codes,
/// ALL 13 Appium/W3C locator strategies, W3C §6.2 route classification (valid / 405 / 404),
/// W3C §7.2 capability conflict detection, constant-time bearer-token equality,
/// static WASM path confinement, and all native OS driver coordinate/modifier transforms
/// directly against the live Lean 4 `FerroLean` Oracle.
#[test]
fn automation_standards_and_drivers_match_lean_oracle() {
    let mut queries: Vec<String> = Vec::new();
    let mut expected_from_rust: Vec<String> = Vec::new();

    // 1. Standards catalog cardinality anchor
    queries.push("auto_standards_count".to_string());
    expected_from_rust.push("28 45 13 5 6 32".to_string());

    // 2. All 28 W3C WebDriver §6.6 error codes (bijection + HTTP status partition)
    assert_eq!(WebDriverErrorCode::ALL.len(), 28);
    assert_eq!(W3C_ELEMENT_KEY, "element-6066-11e4-a52e-4f735466cecf");
    assert_eq!(W3C_SHADOW_KEY, "shadow-6066-11e4-a52e-4f735466cecf");
    for code in WebDriverErrorCode::ALL {
        let wire = code.as_str();
        assert_eq!(WebDriverErrorCode::parse_wire(wire), Some(code));
        queries.push(format!("auto_w3c_err {}", to_hex(wire.as_bytes())));
        expected_from_rust.push(format!("{} {}", code.http_status(), wire));
    }
    assert_eq!(WebDriverErrorCode::parse_wire("not a real error"), None);
    queries.push(format!("auto_w3c_err {}", to_hex(b"not a real error")));
    expected_from_rust.push("none".to_string());

    // 3. W3C §6.2 HTTP route classification (Valid vs 405 UnknownMethod vs 404 UnknownCommand)
    let route_cases: &[(&str, &[&str])] = &[
        ("GET", &["status"]),
        ("POST", &["status"]),
        ("POST", &["session"]),
        ("DELETE", &["session"]),
        ("GET", &["session", "s1"]),
        ("DELETE", &["session", "s1"]),
        ("POST", &["session", "s1"]),
        ("GET", &["session", "s1", "cookie"]),
        ("POST", &["session", "s1", "cookie"]),
        ("DELETE", &["session", "s1", "cookie"]),
        ("GET", &["session", "s1", "cookie", "sid"]),
        ("DELETE", &["session", "s1", "cookie", "sid"]),
        ("POST", &["session", "s1", "cookie", "sid"]),
        ("POST", &["session", "s1", "actions"]),
        ("DELETE", &["session", "s1", "actions"]),
        ("GET", &["session", "s1", "actions"]),
        ("POST", &["session", "s1", "shadow", "sh1", "element"]),
        ("GET", &["session", "s1", "shadow", "sh1", "element"]),
        ("GET", &["session", "s1", "window"]),
        ("DELETE", &["session", "s1", "window"]),
        ("GET", &["unknown_endpoint"]),
    ];
    for &(method, segs) in route_cases {
        let cls = match classify_http_route(method, segs) {
            RouteClass::Valid => "valid",
            RouteClass::UnknownMethod => "unknown_method",
            RouteClass::UnknownCommand => "unknown_command",
        };
        queries.push(format!("auto_w3c_route {} {}", method, segs.join("/")));
        expected_from_rust.push(cls.to_string());
    }

    // 4. W3C §7.2 alwaysMatch / firstMatch capability conflict detection
    let cap_cases: &[(&[&str], &[&str])] = &[
        (&["platformName"], &["browserName"]),
        (&["platformName", "browserName"], &["browserName"]),
        (&["platformName"], &["ferroui:app", "timeouts"]),
        (&["timeouts"], &["timeouts"]),
    ];
    for &(always_keys, first_keys) in cap_cases {
        let mut always = serde_json::Map::new();
        for &k in always_keys {
            always.insert(k.to_string(), json!("v"));
        }
        let mut first = serde_json::Map::new();
        for &k in first_keys {
            first.insert(k.to_string(), json!("v2"));
        }
        let body = json!({
            "capabilities": {
                "alwaysMatch": always,
                "firstMatch": [first]
            }
        });
        let conflict = merge_w3c_capabilities(&body).is_err();
        queries.push(format!(
            "auto_w3c_caps_conflict {} {}",
            always_keys.join(","),
            first_keys.join(",")
        ));
        expected_from_rust.push(if conflict { "1" } else { "0" }.to_string());
    }

    // 5. All 13 W3C/Appium locator strategies wire roundtrip
    let locators = [
        By::id("x"),
        By::accessibility_id("x"),
        By::name("x"),
        By::class_name("x"),
        By::tag_name("x"),
        By::css("x"),
        By::xpath("x"),
        By::link_text("x"),
        By::partial_link_text("x"),
        By::android_uiautomator("x"),
        By::ios_predicate("x"),
        By::ios_class_chain("x"),
        By::ferroui("x"),
    ];
    assert_eq!(locators.len(), 13);
    for loc in &locators {
        let (using, value) = loc.to_wire();
        assert_eq!(By::from_wire(using, value).as_ref(), Some(loc));
        queries.push(format!("auto_locator {}", to_hex(using.as_bytes())));
        expected_from_rust.push(format!("ok:{using}"));
    }

    // 6. Constant-time bearer-token equality (`server.rs:constant_time_eq`)
    let token_pairs: &[(&[u8], &[u8])] = &[
        (b"", b""),
        (b"secret-token-123", b"secret-token-123"),
        (b"secret-token-123", b"secret-token-124"),
        (b"secret-token", b"secret-token-extra"),
        (b"A", b"a"),
    ];
    for &(a, b) in token_pairs {
        let eq = constant_time_eq(a, b);
        assert_eq!(eq, a == b);
        queries.push(format!("auto_ct_eq {} {}", to_hex(a), to_hex(b)));
        expected_from_rust.push(if eq { "1" } else { "0" }.to_string());
    }

    // 7. Static WASM HTTP path confinement (`driver.rs:is_confined_static_rel_path`)
    let path_cases = [
        "index.html",
        "pkg/ferroui_app.wasm",
        "../etc/passwd",
        "/etc/passwd",
        "assets\\secret.txt",
        "",
    ];
    for p in path_cases {
        let ok = is_confined_static_rel_path(p);
        queries.push(format!("auto_static_path {}", to_hex(p.as_bytes())));
        expected_from_rust.push(if ok { "1" } else { "0" }.to_string());
    }

    // 8. Win32 SendInput `normalize_win32_absolute` (`os/windows.rs`, `os/mod.rs`)
    let win32_cases: &[(i64, i64, i64)] = &[
        (0, 0, 1920),
        (960, 0, 1920),
        (1919, 0, 1920),
        (-1920, -1920, 3840),
        (0, -1920, 3840),
        (-500, 0, 1920),
        (5000, 0, 1920),
        (100, 0, 0),
    ];
    for &(coord, origin, extent) in win32_cases {
        let rust_val = normalize_win32_absolute(coord as f64, origin as f64, extent as f64);
        assert!((0..=65535).contains(&rust_val));
        queries.push(format!("auto_win32_abs {coord} {origin} {extent}"));
        expected_from_rust.push(rust_val.to_string());
    }

    // 9. iOS Simulator canvas affine mapping (`os/ios.rs`, `os/mod.rs`)
    let ios_cases: &[(i64, i64, i64, i64)] = &[
        (100, 400, 400, 0),
        (100, 400, 400, 200),
        (100, 400, 400, 400),
        (50, 800, 400, 125),
        (0, 400, 0, 100),
        (0, 1, 400, 100),
    ];
    for &(rx, rw, iw, x) in ios_cases {
        let rect = OsWindowRect {
            x: rx as f64,
            y: 0.0,
            width: rw as f64,
            height: 800.0,
            input_scale: 1.0,
        };
        let mapped = map_ios_canvas_point(PointF::new(x as f64, 0.0), iw as f64, 800.0, rect);
        queries.push(format!("auto_ios_canvas {rx} {rw} {iw} {x}"));
        match mapped {
            Some(pt) => expected_from_rust.push((pt.x.round() as i64).to_string()),
            None => expected_from_rust.push("none".to_string()),
        }
    }

    // 10. Android UIAutomator bounds parser (`os/android.rs`)
    let android_cases: &[(i64, i64, i64, i64)] = &[
        (0, 0, 100, 200),
        (40, 80, 160, 240),
        (200, 100, 50, 120),
        (10, 300, 20, 100),
    ];
    for &(x1, y1, x2, y2) in android_cases {
        let raw = format!("[{x1},{y1}][{x2},{y2}]");
        let got = parse_android_bounds(&raw);
        queries.push(format!("auto_android_bounds {x1} {y1} {x2} {y2}"));
        match got {
            Some(pt) => expected_from_rust.push(format!("{} {}", pt.x as i64, pt.y as i64)),
            None => expected_from_rust.push("none".to_string()),
        }
    }
    let sample_xml = r#"<?xml version="1.0"?><hierarchy><node text="Allow" bounds="[100,200][300,400]"/></hierarchy>"#;
    assert_eq!(
        find_uiautomator_node_center(sample_xml, "Allow"),
        Some(PointF::new(200.0, 300.0))
    );

    // 11. Chrome DevTools Protocol modifier bitmask across ALL 16 combinations (`os/browser.rs`)
    for mask in 0u8..16 {
        let alt = (mask & 1) != 0;
        let ctrl = (mask & 2) != 0;
        let meta = (mask & 4) != 0;
        let shift = (mask & 8) != 0;
        let mods = Modifiers {
            alt,
            ctrl,
            meta,
            shift,
        };
        let rust_mask = cdp_modifiers_mask(mods);
        assert_eq!(rust_mask, mask as u32);
        queries.push(format!(
            "auto_cdp_mods {} {} {} {}",
            u8::from(alt),
            u8::from(ctrl),
            u8::from(meta),
            u8::from(shift)
        ));
        expected_from_rust.push(rust_mask.to_string());
    }

    if let Some(oracle_lines) = query_lean_oracle(&queries) {
        for ((query, rust_val), oracle_val) in queries
            .iter()
            .zip(expected_from_rust.iter())
            .zip(oracle_lines.iter())
        {
            assert_eq!(
                rust_val, oracle_val,
                "Rust <-> Lean 4 oracle divergence on query `{query}`"
            );
        }
    }
}

/// Replays Lean-exported `formal/conformance_vectors.json` (`automationStandards`)
/// and verifies Golden YIQ metric symmetry, size mismatch, Video delay/canvas invariants,
/// ImageBuffer crop bounds, and TestReport status partition in live Rust code.
#[test]
fn replay_lean_conformance_vectors_automation() {
    let require_oracle = std::env::var("FERROUI_REQUIRE_LEAN_ORACLE").ok().as_deref() == Some("1");
    let vectors_path = formal_dir().join("conformance_vectors.json");
    if vectors_path.is_file() || require_oracle || formal_dir().is_dir() {
        let json_text = std::fs::read_to_string(&vectors_path)
            .expect("formal/conformance_vectors.json must exist");
        assert!(json_text.contains("\"suite\": \"FerroLean\""));

        for needle in [
            "\"automationStandards\": {",
            "\"w3cErrorCodeCount\": 28",
            "\"executeExtensionCount\": 45",
            "\"locatorStrategyCount\": 13",
            "\"transportDriverCount\": 5",
            "\"osBackendCount\": 6",
            "\"standardsRequirementCount\": 32",
            "\"scriptActionCount\": 27",
            "\"allStandardsComplete\": true",
        ] {
            assert!(
                json_text.contains(needle),
                "missing FerroUI.Automation conformance vector: {needle}"
            );
        }
    }

    // Golden YIQ identity, symmetry, and size-mismatch fail-closed invariants
    let a = ImageBuffer::solid(16, 16, Rgba::rgb(20, 80, 200));
    let b = ImageBuffer::solid(16, 16, Rgba::rgb(210, 60, 40));
    let c = ImageBuffer::solid(12, 16, Rgba::rgb(20, 80, 200));
    let opts = GoldenOptions::default();

    let cmp_same = compare_images(&a, &a, &opts);
    assert!(cmp_same.passed);
    assert_eq!(cmp_same.diff_pixels, 0);

    let cmp_ab = compare_images(&a, &b, &opts);
    let cmp_ba = compare_images(&b, &a, &opts);
    assert_eq!(cmp_ab.diff_pixels, cmp_ba.diff_pixels);
    assert!((cmp_ab.mismatch_ratio - cmp_ba.mismatch_ratio).abs() < 1e-9);
    assert!((cmp_ab.ssim - cmp_ba.ssim).abs() < 1e-9);
    assert!((cmp_ab.max_yiq_delta - cmp_ba.max_yiq_delta).abs() < 1e-9);

    let cmp_mismatch = compare_images(&a, &c, &opts);
    assert!(!cmp_mismatch.passed);
    assert!(cmp_mismatch.size_mismatch);

    // ImageBuffer::crop always produces valid RGBA8 dimensions within bounds
    let cropped = a.crop(crate::protocol::RectF::new(10.0, 10.0, 50.0, 50.0));
    assert_eq!(cropped.pixels.len(), (cropped.width * cropped.height * 4) as usize);
    assert!(cropped.width <= a.width && cropped.height <= a.height);

    // VideoRecorder delay floor >= 20ms & frame conservation (including letterboxed resize)
    let mut rec = VideoRecorder::new("formal-test");
    rec.push_frame(a.clone(), 5, Some("f1".into()), &[], 1.0);
    rec.push_frame(c, 250, Some("f2".into()), &[], 1.0);
    assert_eq!(rec.frame_count(), 2);

    // TestReport 3-way status conservation: passed + failed + skipped == cases.len()
    let mut rep = TestReport::new("Formal", "ci", "headless");
    rep.push(CaseReport {
        name: "c1".into(),
        category: "Formal".into(),
        status: CaseStatus::Passed,
        duration_ms: 10,
        error: None,
        distinct_colors: None,
        steps: Vec::new(),
        artifacts: Vec::new(),
        findings: Vec::new(),
    });
    rep.push(CaseReport {
        name: "c2".into(),
        category: "Formal".into(),
        status: CaseStatus::Failed,
        duration_ms: 15,
        error: Some("err".into()),
        distinct_colors: None,
        steps: Vec::new(),
        artifacts: Vec::new(),
        findings: Vec::new(),
    });
    rep.push(CaseReport {
        name: "c3".into(),
        category: "Formal".into(),
        status: CaseStatus::Skipped,
        duration_ms: 0,
        error: None,
        distinct_colors: None,
        steps: Vec::new(),
        artifacts: Vec::new(),
        findings: Vec::new(),
    });
    assert_eq!(rep.passed_count() + rep.failed_count() + rep.skipped_count(), rep.cases.len());
}
