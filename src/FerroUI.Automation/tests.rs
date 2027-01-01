use crate::annotation::{Annotation, ImageBuffer, Rgba};
use crate::protocol::{GamepadButton, PointF, RectF};
use crate::report::{ArtifactRef, CaseReport, CaseStatus, StepRecord, TestReport};
use crate::script::{ScriptAction, ScriptSuite};
use crate::selector::{by, Selector};
use crate::video::{VideoFormat, VideoRecorder};

#[test]
fn selector_builder_and_parser_roundtrip() {
    let parsed = Selector::parse("#SearchBox & visible & enabled").expect("parse conjunction");
    assert_eq!(
        parsed,
        by::id("SearchBox").and(by::visible()).and(by::enabled())
    );

    let descendant = Selector::parse("#Panel >> role=CheckBox[1]").expect("parse descendant");
    assert_eq!(
        descendant,
        by::role("CheckBox").nth(1).within(by::id("Panel"))
    );

    let text = Selector::parse("contains=\"Standard Button\"").expect("parse contains");
    assert_eq!(text, by::text_contains("Standard Button"));
}

#[test]
fn fauto_script_parses_all_input_modalities_and_formats() {
    let source = r#"
// Full multi-input automation script
suite "Multi-Input Verification"
var target = "Buttons"

step "Search and click"
  click #SearchBox
  type "${target}" into #SearchBox
  press Enter
  wait visible contains="Standard" timeout 3s
  expect exists role=Button
  annotate #SearchBox "Search box" color=blue
  screenshot "search.png"

step "Touch, Pen and Gamepad"
  video start "demo.apng"
  touch tap 120 240
  touch swipe 100 300 100 100 8
  touch pinch 200 200 30 90 6
  pen stroke 50 50 180 120 0.8 15 -10
  gamepad dpad_down
  gamepad a
  remote back
  video frame 250 "After inputs"
  video stop
  audit true
"#;

    let suite = ScriptSuite::parse(source).expect("parse .fauto");
    assert_eq!(suite.name, "Multi-Input Verification");
    assert_eq!(suite.steps.len(), 2);
    assert_eq!(suite.steps[0].actions.len(), 7);
    assert_eq!(suite.steps[1].actions.len(), 11);

    assert!(matches!(
        &suite.steps[0].actions[1],
        ScriptAction::TypeText { text, .. } if text == "Buttons"
    ));
    assert!(matches!(
        &suite.steps[1].actions[5],
        ScriptAction::Gamepad { button: GamepadButton::DpadDown, remote: false }
    ));
    assert!(matches!(
        &suite.steps[1].actions[7],
        ScriptAction::Gamepad { button: GamepadButton::Back, remote: true }
    ));

    let formatted = suite.to_fauto();
    let reparsed = ScriptSuite::parse(&formatted).expect("reparse formatted .fauto");
    assert_eq!(reparsed.steps.len(), suite.steps.len());

    let json = serde_json::to_string_pretty(&suite).expect("serialize script JSON");
    let from_json = ScriptSuite::parse(&json).expect("parse script JSON");
    assert_eq!(from_json, suite);
}

#[test]
fn rgba_annotator_png_roundtrip_and_pixel_diff() {
    let base = ImageBuffer::solid(320, 200, Rgba::rgb(240, 244, 248));
    let mut annotated = base.clone();
    annotated.apply_annotations(
        &[
            Annotation::Spotlight {
                rect: RectF::new(40.0, 40.0, 120.0, 60.0),
                label: Some("Primary Button".to_owned()),
                color: Rgba::BLUE,
            },
            Annotation::Ripple {
                point: PointF::new(100.0, 70.0),
                label: Some("Click".to_owned()),
                color: Rgba::RED,
                radius: 14.0,
            },
            Annotation::Arrow {
                from: PointF::new(100.0, 70.0),
                to: PointF::new(240.0, 140.0),
                label: Some("Drag".to_owned()),
                color: Rgba::GREEN,
            },
            Annotation::Path {
                points: vec![
                    PointF::new(20.0, 150.0),
                    PointF::new(80.0, 170.0),
                    PointF::new(140.0, 160.0),
                ],
                color: Rgba::PURPLE,
            },
            Annotation::Banner {
                text: "FERROUI AUTOMATION".to_owned(),
                bottom: true,
                background: Rgba::BLACK,
                foreground: Rgba::WHITE,
            },
        ],
        1.0,
    );

    assert!(annotated.sampled_distinct_colors() >= 4);
    let png_bytes = annotated.to_png().expect("encode PNG");
    let decoded = ImageBuffer::from_png(&png_bytes).expect("decode PNG");
    assert_eq!(decoded, annotated);

    let cropped = decoded.crop(RectF::new(40.0, 40.0, 120.0, 60.0));
    assert_eq!(cropped.width, 120);
    assert_eq!(cropped.height, 60);

    let (diff, diff_img) = base.diff(&annotated, 2).expect("pixel diff");
    assert!(diff.differing_pixels > 1000);
    assert!(diff.diff_ratio > 0.05);
    assert!(diff.diff_bounds.is_some());
    assert_eq!(diff_img.width, 320);
}

#[test]
fn video_recorder_encodes_lossless_apng_and_frame_sequence() {
    let mut rec = VideoRecorder::new("Unit Test Video");
    let f1 = ImageBuffer::solid(160, 120, Rgba::rgb(30, 40, 60));
    let f2 = ImageBuffer::solid(160, 120, Rgba::rgb(50, 90, 140));
    // Also test automatic letterboxing when a frame has different dimensions.
    let f3 = ImageBuffer::solid(120, 90, Rgba::rgb(20, 120, 80));

    rec.push_frame(
        f1,
        150,
        Some("Step 1".to_owned()),
        &[Annotation::Ripple {
            point: PointF::new(80.0, 60.0),
            label: None,
            color: Rgba::GREEN,
            radius: 10.0,
        }],
        1.0,
    );
    rec.push_frame(f2, 200, Some("Step 2".to_owned()), &[], 1.0);
    rec.push_frame(f3, 250, Some("Resized".to_owned()), &[], 1.0);

    assert_eq!(rec.frame_count(), 3);
    let apng = rec.encode_apng().expect("encode APNG");
    // Valid PNG signature + acTL chunk marker for animated PNG.
    assert_eq!(&apng[0..8], b"\x89PNG\r\n\x1a\n");
    assert!(apng.windows(4).any(|w| w == b"acTL"));
    assert!(apng.windows(4).any(|w| w == b"fcTL"));

    let tmp = std::env::temp_dir().join(format!("ferroui-auto-vid-{}", std::process::id()));
    let art = rec
        .save(tmp.join("clip.apng"), VideoFormat::Apng)
        .expect("save APNG");
    assert_eq!(art.frame_count, 3);
    assert_eq!(art.total_duration_ms, 600);
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn html_json_and_junit_reports_generate_cleanly() {
    let mut report = TestReport::new("ControlCatalog Suite", "macos", "headless");
    report.push(CaseReport {
        name: "ButtonsPage".to_owned(),
        category: "Basic Input".to_owned(),
        status: CaseStatus::Passed,
        duration_ms: 42,
        error: None,
        distinct_colors: Some(18),
        steps: vec![StepRecord {
            name: "Click Standard Button".to_owned(),
            duration_ms: 12,
            ok: true,
            detail: None,
        }],
        artifacts: vec![ArtifactRef {
            kind: "screenshot".to_owned(),
            label: "buttons.png".to_owned(),
            path: "buttons.png".to_owned(),
        }],
        findings: Vec::new(),
    });
    report.push(CaseReport {
        name: "SampleFailure".to_owned(),
        category: "Text".to_owned(),
        status: CaseStatus::Failed,
        duration_ms: 15,
        error: Some("expected text 'Hello'".to_owned()),
        distinct_colors: Some(4),
        steps: Vec::new(),
        artifacts: Vec::new(),
        findings: Vec::new(),
    });

    assert_eq!(report.passed_count(), 1);
    assert_eq!(report.failed_count(), 1);

    let tmp = std::env::temp_dir().join(format!("ferroui-auto-rep-{}", std::process::id()));
    report.write_json(tmp.join("report.json")).expect("json");
    report.write_junit_xml(tmp.join("junit.xml")).expect("junit");
    report.write_html(tmp.join("report.html")).expect("html");

    let html = std::fs::read_to_string(tmp.join("report.html")).expect("read html");
    assert!(html.contains("ControlCatalog Suite"));
    assert!(html.contains("ButtonsPage"));
    assert!(html.contains("SampleFailure"));
    let junit = std::fs::read_to_string(tmp.join("junit.xml")).expect("read junit");
    assert!(junit.contains("failures=\"1\""));
    let _ = std::fs::remove_dir_all(&tmp);
}

#[cfg(all(feature = "headless", not(target_arch = "wasm32")))]
#[test]
fn live_headless_session_drives_controls_inputs_annotations_and_video() {
    use crate::headless::HeadlessDriver;
    use crate::session::Session;
    use ferroui_base::threading::CancellationToken;
    use ferroui_base::{BoxedValue, Ref};
    use ferroui_controls::primitives::RangeBase;
    use ferroui_controls::{
        AppBuilder, Application, Button, CheckBox, Control, Slider, StackPanel, TextBlock, TextBox,
        Window,
    };
    use ferroui_platform_integration::headless::{
        FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions, FerroTestApplicationAttribute,
        FerroTestAssembly, FerroTestIsolationAttribute, FerroTestIsolationLevel,
        HeadlessUnitTestSession,
    };
    use ferroui_platform_integration::VelloApplicationExtensions;
    use ferroui_themes_simple::SimpleTheme;
    use std::cell::Cell;
    use std::rc::Rc;

    static ASSEMBLY: FerroTestAssembly = FerroTestAssembly {
        name: "ferroui_automation_unit_tests",
        test_application: Some(FerroTestApplicationAttribute::new(|| {
            AppBuilder::configure::<Application>()
                .use_headless(FerroHeadlessPlatformOptions {
                    use_headless_drawing: false,
                    ..Default::default()
                })
                .use_vello()
                .after_setup(|builder| {
                    if let Some(app) = builder.instance() {
                        app.styles().add(SimpleTheme::new().as_style());
                    }
                })
        })),
        test_isolation: Some(FerroTestIsolationAttribute::new(
            FerroTestIsolationLevel::PerTest,
        )),
    };

    let test_session = HeadlessUnitTestSession::get_or_start_for_assembly(Some(&ASSEMBLY));
    test_session
        .dispatch(
            || {
        let clicks = Rc::new(Cell::new(0u32));
        let root = StackPanel::new();
        root.set_spacing(8.0);

        let status = TextBlock::new();
        status.set_name(Some("StatusText".to_owned()));
        status.set_text(Some("Clicks: 0"));

        let btn = Button::new();
        btn.set_name(Some("ActionBtn".to_owned()));
        btn.set_content(Some(Rc::new("Click Me".to_owned()) as BoxedValue));
        {
            let clicks = clicks.clone();
            let status = status.clone();
            btn.click(move |_, _| {
                let n = clicks.get() + 1;
                clicks.set(n);
                status.set_text(Some(&format!("Clicks: {n}")));
            });
        }

        let cb = CheckBox::new();
        cb.set_name(Some("AgreeCheck".to_owned()));
        cb.set_content(Some(Rc::new("Agree".to_owned()) as BoxedValue));

        let tb = TextBox::new();
        tb.set_name(Some("NameInput".to_owned()));

        let pw = TextBox::new();
        pw.set_name(Some("PasswordInput".to_owned()));
        pw.set_password_char('*');
        pw.set_reveal_password(true);
        pw.set_text(Some("SuperSecret123"));

        let slider = Slider::new();
        slider.set_name(Some("VolumeSlider".to_owned()));
        slider.set_minimum(0.0);
        slider.set_maximum(100.0);
        slider.set_value(RangeBase::value_property(), 25.0);

        for c in [
            status.clone().upcast::<Control>(),
            btn.clone().upcast::<Control>(),
            cb.clone().upcast::<Control>(),
            tb.clone().upcast::<Control>(),
            pw.clone().upcast::<Control>(),
            slider.clone().upcast::<Control>(),
        ] {
            root.children().add(c);
        }

        let window: Ref<Window> = Window::new();
        window.set_title(Some("Automation Test Window".to_owned()));
        window.set_width(480.0);
        window.set_height(360.0);
        window.set_content(Some(Control::boxed(root)));
        window.show();

        let driver = HeadlessDriver::for_root(&window);
        driver.pump_frames(3);
        let mut session = Session::new(driver);

        session.ping().expect("ping");
        let wins = session.windows().expect("windows");
        assert!(!wins.is_empty());

        session.start_video("Headless Live Test");
        // Click button and verify counter updates
        session.find(by::id("ActionBtn")).click().expect("click button");
        session
            .find(by::id("StatusText"))
            .expect()
            .has_text("Clicks: 1")
            .expect("status updated");
        session
            .find(by::id("ActionBtn"))
            .annotate("Clicked!", Rgba::GREEN)
            .expect("annotate");
        session
            .capture_video_frame("Button clicked", 200)
            .expect("video frame 1");

        // Toggle checkbox via automation pattern
        session.find(by::id("AgreeCheck")).toggle().expect("toggle checkbox");
        session
            .find(by::id("AgreeCheck"))
            .expect()
            .is_checked(true)
            .expect("checkbox checked");

        // Type into TextBox
        session
            .find(by::id("NameInput"))
            .type_text("FerroUI")
            .expect("type text");
        session
            .find(by::id("NameInput"))
            .expect()
            .has_text("FerroUI")
            .expect("textbox has text");

        // P1-3: Password redaction across element info, properties, SetProperty, and CSS/text queries
        let pw_info = session
            .find_all(&by::id("PasswordInput"))
            .expect("pw find")
            .into_iter()
            .next()
            .expect("pw element");
        assert!(pw_info.is_password);
        assert_eq!(pw_info.text.as_deref().unwrap_or(""), "", "password text leaked: {:?}", pw_info.text);
        assert!(pw_info.value.is_none(), "password value leaked: {:?}", pw_info.value);
        let pw_text_prop = session
            .command(crate::protocol::Command::GetProperty {
                node_id: pw_info.node_id,
                name: "Text".to_owned(),
            })
            .expect("get pw Text prop");
        assert_ne!(pw_text_prop.as_str(), Some("SuperSecret123"));
        let pw_props = session
            .command(crate::protocol::Command::GetProperties {
                node_id: pw_info.node_id,
            })
            .expect("get pw props");
        assert!(!pw_props.to_string().contains("SuperSecret123"));
        assert!(
            session
                .command(crate::protocol::Command::SetProperty {
                    node_id: pw_info.node_id,
                    name: "PasswordChar".to_owned(),
                    value: None,
                })
                .is_err(),
            "clearing PasswordChar must be blocked"
        );
        let oracle_text = session
            .find_all(&by::text("SuperSecret123"))
            .expect("text oracle query");
        assert!(oracle_text.is_empty());
        let oracle_css = session
            .find_all(&Selector::Css {
                value: "TextBox[Text=SuperSecret123]".to_owned(),
            })
            .expect("css oracle query");
        assert!(oracle_css.is_empty());

        // Set slider via range value pattern
        session
            .find(by::id("VolumeSlider"))
            .set_range_value(75.0)
            .expect("set slider");
        session
            .find(by::id("VolumeSlider"))
            .expect()
            .has_range_value(75.0, 0.5)
            .expect("slider value 75");

        // Exercise touch, pen, and gamepad inputs cleanly without panic
        session
            .touch()
            .tap(PointF::new(100.0, 100.0))
            .pinch(PointF::new(150.0, 150.0), 20.0, 60.0, 4)
            .perform()
            .expect("touch");
        session
            .pen()
            .tilt(12.0, -8.0)
            .twist(30.0)
            .stroke_line(PointF::new(20.0, 20.0), PointF::new(120.0, 80.0), 0.7, 5)
            .perform()
            .expect("pen");
        session
            .gamepad()
            .dpad_down()
            .a()
            .perform()
            .expect("gamepad");

        // Verify screenshot is non-blank and APNG encodes cleanly
        let shot = session.screenshot_annotated().expect("screenshot");
        assert!(shot.sampled_distinct_colors() >= 3);
        session
            .capture_video_frame("All inputs done", 250)
            .expect("video frame 2");

        let audit = session.visual_audit().expect("visual audit");
        assert!(audit.inspected_nodes >= 5);

        // Playwright-grade waits: wait_idle, wait_until, wait_stable, wait_enabled, wait_text_contains
        session
            .wait_idle(
                2,
                std::time::Duration::from_millis(30),
                std::time::Duration::from_secs(2),
            )
            .expect("wait_idle");
        let stable_btn = session
            .find(by::id("ActionBtn"))
            .wait_stable(std::time::Duration::from_secs(2))
            .expect("wait_stable");
        assert!(!stable_btn.bounds.is_empty());
        let enabled_btn = session
            .find(by::id("ActionBtn"))
            .wait_enabled(std::time::Duration::from_secs(2))
            .expect("wait_enabled");
        assert!(enabled_btn.enabled);
        let status_hit = session
            .find(by::id("StatusText"))
            .wait_text_contains("Clicks: 1", std::time::Duration::from_secs(2))
            .expect("wait_text_contains");
        assert_eq!(status_hit.text.as_deref(), Some("Clicks: 1"));
        let reached = session
            .wait_until(std::time::Duration::from_secs(2), |s| {
                let el = s.find(by::id("StatusText")).resolve()?;
                Ok(if el.text.as_deref() == Some("Clicks: 1") {
                    Some(42u32)
                } else {
                    None
                })
            })
            .expect("wait_until");
        assert_eq!(reached, 42);

        let tmp = std::env::temp_dir().join(format!("ferroui-auto-live-{}", std::process::id()));
        let vid = session
            .save_video(tmp.join("live.apng"), VideoFormat::Apng)
            .expect("save live apng");
        assert_eq!(vid.frame_count, 2);
        let _ = std::fs::remove_dir_all(&tmp);

        window.close();
            },
            CancellationToken::none(),
        )
        .wait()
        .expect("headless dispatch");
}

#[cfg(feature = "golden")]
#[test]
fn golden_engine_yiq_aa_ssim_masks_manifest_and_workbench() {
    use crate::golden::{
        approve_from_results, compare_images, prune_orphaned_baselines, verify_manifest,
        GoldenMode, GoldenOptions, GoldenStatus, GoldenSuite,
    };

    let mut base = ImageBuffer::solid(96, 64, Rgba::new(240, 244, 248, 255));
    base.fill_rect(RectF::new(12.0, 12.0, 40.0, 24.0), Rgba::new(20, 90, 220, 255));

    // Identical images -> SSIM == 1.0, diff == 0
    let same = compare_images(&base, &base, &GoldenOptions::default());
    assert!(same.passed);
    assert_eq!(same.diff_pixels, 0);
    assert!((same.ssim - 1.0).abs() < 1e-6);

    // Regression inside a masked region -> ignored cleanly, passes!
    let mut masked_change = base.clone();
    masked_change.fill_rect(RectF::new(70.0, 40.0, 16.0, 16.0), Rgba::RED);
    let masked_opts = GoldenOptions::default().mask(RectF::new(68.0, 38.0, 20.0, 20.0), "clock");
    let masked_cmp = compare_images(&base, &masked_change, &masked_opts);
    assert!(masked_cmp.passed);
    assert_eq!(masked_cmp.diff_pixels, 0);
    assert!(masked_cmp.masked_pixels >= 256);

    // Unmasked visual regression -> caught with red diff & lower SSIM!
    let failed_cmp = compare_images(&base, &masked_change, &GoldenOptions::default());
    assert!(!failed_cmp.passed);
    assert_eq!(failed_cmp.diff_pixels, 256);
    assert!(failed_cmp.ssim < 0.99);
    assert_eq!(failed_cmp.side_by_side_image.width, 96 * 3 + 16);

    // Full GoldenSuite lifecycle: UpdateMissing -> Verify pass -> Verify fail -> Approve -> Manifest -> Prune
    let root = std::env::temp_dir().join(format!("ferroui-golden-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let baselines = root.join("baselines");
    let out = root.join("out");

    // 1. Create baseline
    let mut s1 = GoldenSuite::new(&baselines, &out, "test-plat", GoldenMode::UpdateMissing);
    let r1 = s1
        .assert_image("hero_card", &base, Some(GoldenOptions::default().theme("light")))
        .expect("create baseline");
    assert_eq!(r1.status, GoldenStatus::Created);
    s1.finish().expect("finish create");
    assert!(verify_manifest(&baselines).expect("manifest").is_empty());

    // 2. Verify pass
    let mut s2 = GoldenSuite::new(&baselines, &out, "test-plat", GoldenMode::Verify);
    let r2 = s2
        .assert_image("hero_card", &base, Some(GoldenOptions::default().theme("light")))
        .expect("verify pass");
    assert_eq!(r2.status, GoldenStatus::Passed);

    // 3. Verify fail on regression + generate 4-mode HTML Review Workbench & CI Markdown
    let mut s3 = GoldenSuite::new(&baselines, &out, "test-plat", GoldenMode::Verify);
    assert!(s3
        .assert_image(
            "hero_card",
            &masked_change,
            Some(GoldenOptions::default().theme("light"))
        )
        .is_err());
    let rep = s3.finish().expect("finish fail");
    assert_eq!(rep.failed_count(), 1);
    assert!(out.join("golden_report.html").exists());
    assert!(out.join("golden_summary.md").exists());
    assert!(out.join("golden_junit.xml").exists());
    let junit_xml = std::fs::read_to_string(out.join("golden_junit.xml")).unwrap();
    assert!(
        junit_xml.contains("<testsuite")
            && junit_xml.contains("failures=\"1\"")
            && junit_xml.contains("hero_card")
    );
    let html = std::fs::read_to_string(out.join("golden_report.html")).unwrap();
    assert!(html.contains("Wipe Slider") && html.contains("Onion-Skin") && html.contains("Blink Compare"));

    // 4. Approve actual via CLI/library helper & verify manifest + orphan pruning
    let approved = approve_from_results(&out.join("golden_results.json"), &baselines, Some("hero_card"))
        .expect("approve");
    assert_eq!(approved, 1);
    assert!(verify_manifest(&baselines).expect("manifest after approve").is_empty());

    std::fs::write(baselines.join("test-plat/stale_orphan.png"), base.to_png().unwrap()).unwrap();
    let orphans = prune_orphaned_baselines(&baselines, &out.join("golden_results.json"), false)
        .expect("prune");
    assert_eq!(orphans, vec!["test-plat/stale_orphan.png".to_owned()]);
    assert!(!baselines.join("test-plat/stale_orphan.png").exists());

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn xpath_and_mobile_locators_evaluate_all_axes_and_predicates() {
    use crate::protocol::{ElementInfo, TreeNode};
    use crate::xpath::{
        eval_android_uiautomator, eval_ios_class_chain, eval_ios_predicate, eval_xpath,
    };

    let make_el = |id: u64, ty: &str, name: &str, text: &str, checked: Option<bool>| ElementInfo {
        node_id: id,
        window_id: 1,
        type_name: ty.to_owned(),
        name: Some(name.to_owned()),
        automation_id: Some(name.to_owned()),
        automation_name: Some(text.to_owned()),
        role: Some(ty.to_owned()),
        text: Some(text.to_owned()),
        classes: vec!["accent".to_owned()],
        bounds: RectF::new(10.0, 20.0, 120.0, 32.0),
        visible: true,
        enabled: true,
        focused: false,
        checked,
        selected: None,
        expanded: None,
        value: None,
        range_value: None,
        hittable: true,
        hit_point: None,
        is_password: false,
        child_count: 0,
    };

    let tree = vec![TreeNode {
        info: make_el(1, "MainWindow", "Root", "Gallery", None),
        children: vec![
            TreeNode {
                info: make_el(2, "Button", "DemoButton", "Standard button", None),
                children: vec![],
            },
            TreeNode {
                info: make_el(3, "CheckBox", "AgreeCheck", "Accept terms", Some(true)),
                children: vec![],
            },
        ],
    }];

    assert_eq!(
        eval_xpath(&tree, "//Button[@id='DemoButton']").unwrap()[0].node_id,
        2
    );
    assert_eq!(
        eval_xpath(&tree, "//*[contains(@text, 'Accept') and @checked='true']").unwrap()[0].node_id,
        3
    );
    assert_eq!(
        eval_xpath(&tree, "//Button[1]/following-sibling::CheckBox").unwrap()[0].node_id,
        3
    );
    assert_eq!(
        eval_android_uiautomator(
            &tree,
            "new UiSelector().className(\"android.widget.Button\").textContains(\"Standard\")"
        )
        .unwrap()[0]
            .node_id,
        2
    );
    assert_eq!(
        eval_ios_predicate(&tree, "type == 'XCUIElementTypeCheckBox' AND checked == 1").unwrap()[0]
            .node_id,
        3
    );
    assert_eq!(
        eval_ios_class_chain(&tree, "**/XCUIElementTypeButton[`label CONTAINS 'Standard'`][1]")
            .unwrap()[0]
            .node_id,
        2
    );
}

#[cfg(all(feature = "appium", feature = "headless", feature = "server"))]
#[test]
fn appium_w3c_webdriver_http_server_full_parity_roundtrip() {
    use crate::appium::{
        ActionChains, AppiumDriver, AppiumServer, By, Capabilities, Keys, PointerInput,
        ScreenRecordingOptions, Timeouts,
    };
    use crate::headless::HeadlessDriver;
    use ferroui_base::threading::CancellationToken;
    use ferroui_base::{BoxedValue, Ref};
    use ferroui_controls::{
        AppBuilder, Application, Button, CheckBox, Control, StackPanel, TextBlock, TextBox, Window,
    };
    use ferroui_platform_integration::headless::{
        FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions,
        FerroTestApplicationAttribute, FerroTestAssembly, FerroTestIsolationAttribute,
        FerroTestIsolationLevel, HeadlessUnitTestSession,
    };
    use ferroui_themes_simple::SimpleTheme;
    use ferroui_platform_integration::VelloApplicationExtensions;
    use std::cell::Cell;
    use std::rc::Rc;

    static APPIUM_ASSEMBLY: FerroTestAssembly = FerroTestAssembly {
        name: "ferroui_automation_appium_test",
        test_application: Some(FerroTestApplicationAttribute::new(|| {
            AppBuilder::configure::<Application>()
                .use_headless(FerroHeadlessPlatformOptions {
                    use_headless_drawing: false,
                    ..Default::default()
                })
                .use_vello()
                .after_setup(|builder| {
                    if let Some(app) = builder.instance() {
                        app.styles().add(SimpleTheme::new().as_style());
                    }
                })
        })),
        test_isolation: Some(FerroTestIsolationAttribute::new(
            FerroTestIsolationLevel::PerTest,
        )),
    };

    let test_session = HeadlessUnitTestSession::get_or_start_for_assembly(Some(&APPIUM_ASSEMBLY));
    test_session
        .dispatch(
            || {
                let window = Window::new();
                window.set_title(Some("Appium Parity Window".to_owned()));
                window.set_width(640.0);
                window.set_height(480.0);

                let panel = StackPanel::new();
                panel.set_spacing(10.0);

                let status = TextBlock::new();
                status.set_name(Some("StatusLabel".to_owned()));
                status.set_text(Some("Count: 0"));

                let btn = Button::new();
                btn.set_name(Some("GoButton".to_owned()));
                btn.set_content(Some(Rc::new("Increment".to_owned()) as BoxedValue));
                let clicks = Rc::new(Cell::new(0u32));
                {
                    let status = status.clone();
                    let clicks = clicks.clone();
                    btn.click(move |_, _| {
                        let next = clicks.get() + 1;
                        clicks.set(next);
                        status.set_text(Some(&format!("Count: {next}")));
                    });
                }

                let check = CheckBox::new();
                check.set_name(Some("OptIn".to_owned()));
                check.set_content(Some(Rc::new("Enable Appium".to_owned()) as BoxedValue));

                let input = TextBox::new();
                input.set_name(Some("SearchInput".to_owned()));

                let disabled_btn = Button::new();
                disabled_btn.set_name(Some("DisabledBtn".to_owned()));
                disabled_btn.set_content(Some(Rc::new("Locked".to_owned()) as BoxedValue));
                disabled_btn.set_is_enabled(false);

                for c in [
                    status.upcast::<Control>(),
                    btn.upcast::<Control>(),
                    check.upcast::<Control>(),
                    input.upcast::<Control>(),
                    disabled_btn.upcast::<Control>(),
                ] {
                    panel.children().add(c);
                }
                let panel_for_stale = panel.clone();
                window.set_content(Some(Control::boxed(panel)));
                window.show();

                // Start in-process Appium/W3C WebDriver HTTP server backed by live HeadlessDriver!
                // Wait: HeadlessDriver is !Send (runs on UI thread), so test BOTH:
                // 1) Direct AppiumDriver::from_driver (100% same AppiumDispatcher), AND
                // 2) Real loopback HTTP AppiumServer -> TcpDriver -> AutomationServer!
                let hd = HeadlessDriver::for_root(&window).with_auto_pump_frames(2);
                hd.pump_frames(3);
                let direct = AppiumDriver::from_driver(
                    hd,
                    Capabilities::new()
                        .platform_name("headless")
                        .automation_name("FerroUI"),
                )
                .expect("direct AppiumDriver");

                assert!(direct.status().unwrap().ready);
                assert_eq!(direct.title().unwrap(), "Appium Parity Window");

                // Page source XML (Appium Inspector enriched attributes)
                let xml = direct.page_source().unwrap();
                assert!(xml.contains("<AppiumAUT>") && xml.contains("GoButton"));
                assert!(
                    xml.contains("index=")
                        && xml.contains("class=")
                        && xml.contains("clickable=")
                        && xml.contains("checkable=")
                        && xml.contains("focusable=")
                        && xml.contains("accessible="),
                    "Appium Inspector XML missing enriched attributes: {xml}"
                );

                // snapshotMaxDepth setting honored on GET /source
                direct
                    .update_settings(serde_json::json!({ "snapshotMaxDepth": 2 }))
                    .unwrap();
                let shallow_xml = direct.page_source().unwrap();
                assert!(shallow_xml.len() < xml.len());
                direct
                    .update_settings(serde_json::json!({ "snapshotMaxDepth": 64 }))
                    .unwrap();

                // All locator strategies: id, accessibility id, xpath, css, android uiautomator, ios predicate, ios class chain
                let go_by_xpath = direct
                    .find_element(By::xpath("//Button[@id='GoButton']"))
                    .expect("xpath");
                assert!(go_by_xpath.is_displayed().unwrap());
                assert!(go_by_xpath.is_enabled().unwrap());
                assert_eq!(go_by_xpath.tag_name().unwrap(), "Button");
                go_by_xpath.click().unwrap();

                let go_by_uia = direct
                    .find_element(By::android_uiautomator(
                        "new UiSelector().resourceId(\"GoButton\")",
                    ))
                    .expect("android uiautomator");
                go_by_uia.click().unwrap();

                let status_el = direct
                    .find_element(By::accessibility_id("StatusLabel"))
                    .expect("accessibility id");
                assert_eq!(status_el.text().unwrap(), "Count: 2");

                let check_el = direct
                    .find_element(By::ios_predicate("name == 'OptIn'"))
                    .expect("ios predicate");
                assert!(!check_el.is_selected().unwrap());
                check_el.click().unwrap();
                assert!(check_el.is_selected().unwrap());

                // TextBox send_keys (with W3C PUA keys) + clear + element screenshot
                let input_el = direct
                    .find_element(By::css("#SearchInput"))
                    .expect("css selector");
                input_el
                    .send_keys(&format!("Hello{}!", Keys::SPACE))
                    .unwrap();
                assert_eq!(input_el.text().unwrap(), "Hello !");
                let elem_png = input_el.screenshot_png().unwrap();
                assert!(elem_png.starts_with(b"\x89PNG"));
                input_el.clear().unwrap();
                assert_eq!(input_el.text().unwrap(), "");

                // Screen recording (lossless APNG) + clipboard + timeouts + W3C Actions (mouse + pen + multi-touch)
                direct
                    .start_recording_screen(ScreenRecordingOptions::default())
                    .unwrap();
                direct.set_clipboard("FerroUI Appium").unwrap();
                assert_eq!(direct.get_clipboard().unwrap(), "FerroUI Appium");
                direct
                    .set_timeouts(Timeouts {
                        implicit: 500,
                        page_load: 15_000,
                        script: Some(10_000),
                    })
                    .unwrap();
                assert_eq!(direct.get_timeouts().unwrap().implicit, 500);

                let rect = go_by_xpath.rect().unwrap();
                let chains = ActionChains::new()
                    .move_to_location(rect.x + rect.width * 0.5, rect.y + rect.height * 0.5)
                    .click()
                    .add_sequence(
                        PointerInput::pen("stylus")
                            .move_pen(20.0, 20.0, 0, crate::appium::Origin::Viewport, 0.7, 10.0, -5.0, 15.0)
                            .down_pen(0, 0.7, 10.0, -5.0, 15.0)
                            .move_pen(80.0, 40.0, 0, crate::appium::Origin::Viewport, 0.8, 12.0, -4.0, 20.0)
                            .up(0)
                            .build(),
                    );
                direct.perform_action_chains(chains).unwrap();
                assert_eq!(status_el.text().unwrap(), "Count: 3");

                let video_bytes = direct.stop_recording_screen().unwrap();
                assert!(video_bytes.starts_with(b"\x89PNG"));

                // W3C element location/size, ARIA attributes, ElementNotInteractable, NoSuchAlert,
                // release_actions, device lock/state/time, wait_until, mobile:* extensions, StaleElementReference!
                let (lx, _ly) = go_by_xpath.location().unwrap();
                let (sw, sh) = go_by_xpath.size().unwrap();
                assert!(sw > 0.0 && sh > 0.0 && lx >= 0.0);
                assert_eq!(go_by_xpath.attribute("clickable").unwrap().as_deref(), Some("true"));
                assert_eq!(go_by_xpath.attribute("aria-disabled").unwrap().as_deref(), Some("false"));

                let disabled_el = direct
                    .find_element(By::accessibility_id("DisabledBtn"))
                    .expect("find disabled button");
                let disabled_click_err = disabled_el
                    .click()
                    .expect_err("clicking disabled button must return ElementNotInteractable");
                assert!(
                    disabled_click_err
                        .to_string()
                        .to_ascii_lowercase()
                        .contains("not interactable"),
                    "unexpected error: {disabled_click_err}"
                );

                // Strict W3C NoSuchAlert when no dialog/alert is open
                let alert_err = direct
                    .dismiss_alert()
                    .expect_err("dismiss_alert with no dialog must fail with no such alert");
                assert!(
                    alert_err.to_string().to_ascii_lowercase().contains("no such alert"),
                    "unexpected alert error: {alert_err}"
                );

                // W3C DELETE /actions releases held keyboard/pointer inputs
                direct
                    .perform_action_chains(ActionChains::new().key_down(Keys::SHIFT))
                    .unwrap();
                direct.release_actions().unwrap();

                // Appium device lock/unlock, app_state, system_time, wait_until & mobile:* suite
                assert!(!direct.is_locked().unwrap());
                direct.lock().unwrap();
                assert!(direct.is_locked().unwrap());
                direct.unlock().unwrap();
                assert!(!direct.is_locked().unwrap());
                assert_eq!(direct.app_state("org.ferroui.test").unwrap(), 4);
                assert!(!direct.system_time().unwrap().is_empty());

                let screen_info = direct
                    .execute_script("mobile: deviceScreenInfo", vec![])
                    .unwrap();
                assert!(screen_info["width"].as_f64().unwrap_or(0.0) > 0.0);
                let active_app = direct
                    .execute_script("mobile: activeAppInfo", vec![])
                    .unwrap();
                assert!(active_app.get("bundleId").is_some() && active_app.get("pid").is_some());
                let wins_list = direct
                    .execute_script("mobile: listWindows", vec![])
                    .unwrap();
                assert!(!wins_list.as_array().unwrap().is_empty());
                let _ = direct
                    .execute_script(
                        "mobile: swipeGesture",
                        vec![serde_json::json!({
                            "left": 20.0, "top": 20.0, "width": 200.0, "height": 200.0,
                            "direction": "up", "percent": 0.4
                        })],
                    )
                    .unwrap();
                let _ = direct
                    .execute_script(
                        "mobile: longClickGesture",
                        vec![serde_json::json!({ "elementId": go_by_xpath.id(), "duration": 60 })],
                    )
                    .unwrap();

                let waited = direct
                    .wait_until(
                        std::time::Duration::from_secs(1),
                        std::time::Duration::from_millis(25),
                        |d| {
                            let txt = d.find_element(By::accessibility_id("StatusLabel"))?.text()?;
                            Ok(if txt.starts_with("Count:") { Some(txt) } else { None })
                        },
                    )
                    .unwrap();
                assert!(waited.starts_with("Count:"));

                // StaleElementReference: remove DisabledBtn from the live visual tree -> is_stale() == true!
                let removed = panel_for_stale.children().count();
                if removed > 0 {
                    panel_for_stale.children().remove_at(removed - 1);
                }
                let _ = direct.page_source(); // force frame/tree refresh
                assert!(
                    disabled_el.is_stale(),
                    "removed element must report stale element reference"
                );

                // Verify real HTTP/1.1 AppiumServer: strict Host/Origin enforcement, no wildcard CORS, & chunked POST!
                let http_server = AppiumServer::start(0).expect("start AppiumServer");
                let addr = http_server.local_addr();
                let mut conn = std::net::TcpStream::connect(addr).unwrap();
                std::io::Write::write_all(
                    &mut conn,
                    format!("GET /status HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n")
                        .as_bytes(),
                )
                .unwrap();
                let mut resp = String::new();
                std::io::Read::read_to_string(&mut conn, &mut resp).unwrap();
                assert!(
                    resp.contains("200 OK")
                        && resp.contains("\"ready\":true")
                        && !resp.contains("Access-Control-Allow-Origin: *"),
                    "unexpected GET /status response: {resp}"
                );

                // Cross-origin & DNS-rebinding Host/Origin must be rejected with 403 Forbidden
                let mut evil_origin = std::net::TcpStream::connect(addr).unwrap();
                std::io::Write::write_all(
                    &mut evil_origin,
                    format!("GET /status HTTP/1.1\r\nHost: {addr}\r\nOrigin: https://evil.example.com\r\nConnection: close\r\n\r\n")
                        .as_bytes(),
                )
                .unwrap();
                let mut evil_resp = String::new();
                std::io::Read::read_to_string(&mut evil_origin, &mut evil_resp).unwrap();
                assert!(evil_resp.contains("403 Forbidden"), "cross-origin not blocked: {evil_resp}");

                let mut evil_host = std::net::TcpStream::connect(addr).unwrap();
                std::io::Write::write_all(
                    &mut evil_host,
                    b"GET /status HTTP/1.1\r\nHost: evil.example.com\r\nConnection: close\r\n\r\n",
                )
                .unwrap();
                let mut evil_host_resp = String::new();
                std::io::Read::read_to_string(&mut evil_host, &mut evil_host_resp).unwrap();
                assert!(evil_host_resp.contains("403 Forbidden"), "evil Host not blocked: {evil_host_resp}");

                // Same-origin OPTIONS preflight -> 204 No Content with exact Origin reflection (never `*`)
                let mut opt_conn = std::net::TcpStream::connect(addr).unwrap();
                std::io::Write::write_all(
                    &mut opt_conn,
                    format!("OPTIONS /session HTTP/1.1\r\nHost: {addr}\r\nOrigin: http://{addr}\r\nConnection: close\r\n\r\n")
                        .as_bytes(),
                )
                .unwrap();
                let mut opt_resp = String::new();
                std::io::Read::read_to_string(&mut opt_conn, &mut opt_resp).unwrap();
                assert!(
                    opt_resp.contains("204 No Content")
                        && opt_resp.contains(&format!("Access-Control-Allow-Origin: http://{addr}"))
                        && opt_resp.contains("Access-Control-Allow-Methods:"),
                    "unexpected OPTIONS response: {opt_resp}"
                );

                // HTTP/1.1 Transfer-Encoding: chunked request decoding
                let mut chunk_conn = std::net::TcpStream::connect(addr).unwrap();
                std::io::Write::write_all(
                    &mut chunk_conn,
                    format!("POST /session/nonexistent/timeouts HTTP/1.1\r\nHost: {addr}\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n10\r\n{{\"implicit\":100}}\r\n0\r\n\r\n")
                        .as_bytes(),
                )
                .unwrap();
                let mut chunk_resp = String::new();
                std::io::Read::read_to_string(&mut chunk_conn, &mut chunk_resp).unwrap();
                assert!(
                    chunk_resp.contains("404") && chunk_resp.contains("invalid session id"),
                    "unexpected chunked response: {chunk_resp}"
                );

                // Malformed chunked hex & conflicting TE+CL must be rejected with 400 Bad Request
                let mut bad_chunk = std::net::TcpStream::connect(addr).unwrap();
                std::io::Write::write_all(
                    &mut bad_chunk,
                    format!("POST /session HTTP/1.1\r\nHost: {addr}\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\nZZZ\r\n\r\n")
                        .as_bytes(),
                )
                .unwrap();
                let mut bad_chunk_resp = String::new();
                std::io::Read::read_to_string(&mut bad_chunk, &mut bad_chunk_resp).unwrap();
                assert!(bad_chunk_resp.contains("400 Bad Request"), "invalid chunk hex not rejected: {bad_chunk_resp}");

                let mut te_cl = std::net::TcpStream::connect(addr).unwrap();
                std::io::Write::write_all(
                    &mut te_cl,
                    format!("POST /session HTTP/1.1\r\nHost: {addr}\r\nTransfer-Encoding: chunked\r\nContent-Length: 5\r\nConnection: close\r\n\r\n0\r\n\r\n")
                        .as_bytes(),
                )
                .unwrap();
                let mut te_cl_resp = String::new();
                std::io::Read::read_to_string(&mut te_cl, &mut te_cl_resp).unwrap();
                assert!(te_cl_resp.contains("400 Bad Request"), "TE+CL not rejected: {te_cl_resp}");

                let status_url = http_server.base_url();
                let _ = status_url;

                direct.quit().unwrap();
                let _ = Ref::clone(&window);
                window.close();
            },
            CancellationToken::none(),
        )
        .wait()
        .expect("appium headless dispatch");
}

#[cfg(feature = "os")]
#[test]
fn os_key_chord_parser_and_capabilities_types() {
    use crate::os::{parse_key_chord, OsCapabilities, OsScreenInfo};
    use crate::protocol::Modifiers;

    let (key, mods) = parse_key_chord("Ctrl+Shift+Alt+K");
    assert_eq!(key, "K");
    assert!(mods.ctrl && mods.shift && mods.alt && !mods.meta);

    let (cmd_key, cmd_mods) = parse_key_chord("Cmd+C");
    assert_eq!(cmd_key, "C");
    assert!(cmd_mods.meta && !cmd_mods.ctrl);

    let (single, none) = parse_key_chord("F5");
    assert_eq!(single, "F5");
    assert_eq!(none, Modifiers::NONE);

    let caps = OsCapabilities::default();
    assert!(!caps.multi_touch);
    let scr = OsScreenInfo {
        width: 1920,
        height: 1080,
        scale: 2.0,
        orientation: "landscape".to_owned(),
    };
    assert_eq!(scr.width, 1920);
    assert_eq!(scr.scale, 2.0);
}

#[test]
fn css_attribute_and_compound_selectors_parse_for_selenium_and_wdio() {
    assert_eq!(
        Selector::parse(r#"[id="SubmitBtn"]"#).unwrap(),
        by::id("SubmitBtn")
    );
    assert_eq!(
        Selector::parse(r#"[data-testid="SubmitBtn"]"#).unwrap(),
        by::id("SubmitBtn")
    );
    assert_eq!(
        Selector::parse(r#"[aria-label="Save"]"#).unwrap(),
        by::text("Save")
    );
    assert_eq!(
        Selector::parse(r#"[aria-label*="Sav"]"#).unwrap(),
        Selector::Attr {
            name: "aria-label".to_owned(),
            attr_op: crate::selector::AttrMatchOp::Contains,
            value: Some("Sav".to_owned()),
            case_insensitive: false,
        }
    );
    assert_eq!(
        Selector::parse(r#"[role="button"]"#).unwrap(),
        by::role("button")
    );
    assert_eq!(
        Selector::parse(r#"Button[data-testid="OkBtn"]"#).unwrap(),
        by::control_type("Button").and(by::id("OkBtn"))
    );
    assert_eq!(
        Selector::parse("Button#OkBtn.accent").unwrap(),
        by::control_type("Button")
            .and(by::id("OkBtn"))
            .and(by::class("accent"))
    );
    assert_eq!(
        Selector::parse("[disabled]").unwrap(),
        Selector::Enabled { value: false }
    );
    assert_eq!(
        Selector::parse(r#"[checked="true"]"#).unwrap(),
        Selector::Checked { value: true }
    );
}

#[cfg(all(feature = "appium", not(target_arch = "wasm32")))]
#[test]
fn w3c_webdriver_bidi_standalone_and_hybrid_websocket_roundtrip() {
    use crate::appium::{AppiumServer, Capabilities, DriverFactory};
    use crate::driver::AutomationDriver;
    use crate::protocol::{Command, ElementInfo, PointF, RectF, ScreenshotPayload, WindowInfo};
    use base64::Engine;
    use serde_json::{json, Value};
    use std::sync::{Arc, Mutex};
    use tungstenite::Message;

    struct MockDriver {
        actions_log: Arc<Mutex<Vec<String>>>,
    }

    impl AutomationDriver for MockDriver {
        fn driver_name(&self) -> &str {
            "mock-bidi"
        }

        fn send(&mut self, command: Command) -> crate::Result<Value> {
            match command {
                Command::Ping => Ok(json!({ "pong": true })),
                Command::ListWindows => Ok(serde_json::to_value(vec![WindowInfo {
                    node_id: 10,
                    type_name: "Window".to_owned(),
                    title: Some("BiDi Showcase".to_owned()),
                    name: Some("MainWindow".to_owned()),
                    bounds: RectF::new(0.0, 0.0, 800.0, 600.0),
                    scale: 1.0,
                    is_active: true,
                    is_visible: true,
                    state: None,
                    pid: Some(1234),
                    screen_origin: Some(PointF::new(0.0, 0.0)),
                    is_popup: false,
                }])?),
                Command::Find { .. } => Ok(serde_json::to_value(vec![ElementInfo {
                    node_id: 42,
                    window_id: 10,
                    type_name: "Button".to_owned(),
                    name: Some("GoBtn".to_owned()),
                    automation_id: Some("go-button".to_owned()),
                    automation_name: Some("Go".to_owned()),
                    role: Some("Button".to_owned()),
                    text: Some("Go".to_owned()),
                    classes: vec!["primary".to_owned()],
                    bounds: RectF::new(20.0, 30.0, 120.0, 40.0),
                    visible: true,
                    enabled: true,
                    focused: false,
                    checked: None,
                    selected: None,
                    expanded: None,
                    value: None,
                    range_value: None,
                    hittable: true,
                    hit_point: Some(PointF::new(80.0, 50.0)),
                    is_password: false,
                    child_count: 0,
                }])?),
                Command::GetElement { node_id } => Ok(serde_json::to_value(ElementInfo {
                    node_id,
                    window_id: 10,
                    type_name: "Button".to_owned(),
                    name: Some("GoBtn".to_owned()),
                    automation_id: Some("go-button".to_owned()),
                    automation_name: Some("Go".to_owned()),
                    role: Some("Button".to_owned()),
                    text: Some("Go".to_owned()),
                    classes: vec!["primary".to_owned()],
                    bounds: RectF::new(20.0, 30.0, 120.0, 40.0),
                    visible: true,
                    enabled: true,
                    focused: false,
                    checked: None,
                    selected: None,
                    expanded: None,
                    value: None,
                    range_value: None,
                    hittable: true,
                    hit_point: Some(PointF::new(80.0, 50.0)),
                    is_password: false,
                    child_count: 0,
                })?),
                Command::Screenshot { .. } => {
                    let img = ImageBuffer::solid(200, 120, Rgba::rgb(20, 40, 80));
                    let png = img.to_png()?;
                    Ok(serde_json::to_value(ScreenshotPayload {
                        width: 200,
                        height: 120,
                        scale: 1.0,
                        png_base64: base64::engine::general_purpose::STANDARD.encode(png),
                    })?)
                }
                Command::DispatchInput { .. } => {
                    self.actions_log.lock().unwrap().push("input".to_owned());
                    Ok(json!({ "dispatched": true }))
                }
                Command::InvokeAction { name, args } => {
                    self.actions_log.lock().unwrap().push(format!("action:{name}"));
                    Ok(json!({ "ok": true, "echo": args }))
                }
                Command::GetLogs { .. } => Ok(json!([])),
                Command::PumpFrame { .. } => Ok(json!({ "pumped": true })),
                _ => Ok(json!({})),
            }
        }
    }

    let log = Arc::new(Mutex::new(Vec::<String>::new()));
    let log_factory = log.clone();
    let factory: DriverFactory = Arc::new(move |_caps| {
        Ok(Box::new(MockDriver {
            actions_log: log_factory.clone(),
        }))
    });
    let server = AppiumServer::start_with_factory(0, factory).expect("start BiDi server");

    // 1. Standalone BiDi WebSocket session on ws://127.0.0.1:<port>/session
    let (mut ws, _) = tungstenite::connect(server.bidi_ws_url()).expect("connect BiDi WS");
    let send_bidi = |ws: &mut tungstenite::WebSocket<_>, id: u64, method: &str, params: Value| -> Value {
        let req = json!({ "id": id, "method": method, "params": params });
        ws.send(Message::Text(req.to_string().into())).unwrap();
        loop {
            match ws.read().unwrap() {
                Message::Text(txt) => {
                    let val: Value = serde_json::from_str(&txt).unwrap();
                    if val.get("id").and_then(Value::as_u64) == Some(id) {
                        return val;
                    }
                }
                _ => continue,
            }
        }
    };

    let st = send_bidi(&mut ws, 1, "session.status", json!({}));
    assert_eq!(st["type"], "success");
    assert_eq!(st["result"]["ready"], true);

    let created = send_bidi(&mut ws, 2, "session.new", json!({ "capabilities": { "alwaysMatch": {} } }));
    assert_eq!(created["type"], "success");
    assert!(created["result"]["capabilities"]["webSocketUrl"].as_str().unwrap().starts_with("ws://"));

    let tree = send_bidi(&mut ws, 3, "browsingContext.getTree", json!({}));
    assert_eq!(tree["result"]["contexts"][0]["context"], "10");

    let located = send_bidi(
        &mut ws,
        4,
        "browsingContext.locateNodes",
        json!({
            "context": "10",
            "locator": { "type": "accessibility", "value": { "role": "button", "name": "Go" } }
        }),
    );
    assert_eq!(located["result"]["nodes"][0]["sharedId"], "42");

    let shot = send_bidi(
        &mut ws,
        5,
        "browsingContext.captureScreenshot",
        json!({
            "context": "10",
            "clip": { "type": "box", "x": 10.0, "y": 10.0, "width": 50.0, "height": 30.0 }
        }),
    );
    let png_bytes = base64::engine::general_purpose::STANDARD
        .decode(shot["result"]["data"].as_str().unwrap())
        .unwrap();
    let decoded_shot = ImageBuffer::from_png(&png_bytes).unwrap();
    assert_eq!(decoded_shot.width, 50);
    assert_eq!(decoded_shot.height, 30);

    // BiDi input.performActions with element sharedId origin normalization
    let act = send_bidi(
        &mut ws,
        6,
        "input.performActions",
        json!({
            "context": "10",
            "actions": [{
                "type": "pointer",
                "id": "mouse",
                "actions": [
                    { "type": "pointerMove", "x": 0, "y": 0, "origin": { "type": "element", "element": { "sharedId": "42" } } },
                    { "type": "pointerDown", "button": 0 },
                    { "type": "pointerUp", "button": 0 }
                ]
            }]
        }),
    );
    assert_eq!(act["type"], "success");

    // Storage cookies + script.evaluate + ferroui.invokeAction
    let _ = send_bidi(
        &mut ws,
        7,
        "storage.setCookie",
        json!({ "cookie": { "name": "theme", "value": { "type": "string", "value": "dark" } } }),
    );
    let cookies = send_bidi(&mut ws, 8, "storage.getCookies", json!({}));
    assert_eq!(cookies["result"]["cookies"][0]["name"], "theme");
    assert_eq!(cookies["result"]["cookies"][0]["value"]["value"], "dark");

    let eval_title = send_bidi(
        &mut ws,
        9,
        "script.evaluate",
        json!({ "expression": "document.title", "target": { "context": "10" }, "awaitPromise": false }),
    );
    assert_eq!(eval_title["result"]["result"]["value"], "BiDi Showcase");

    let custom = send_bidi(
        &mut ws,
        10,
        "ferroui.invokeAction",
        json!({ "name": "showcase.reset", "args": { "seed": 7 } }),
    );
    assert_eq!(custom["result"]["result"]["ok"], true);

    // Subscribe to navigation lifecycle events and verify W3C BiDi ordering
    // (navigationStarted -> navigationCommitted -> load before command success).
    let sub = send_bidi(
        &mut ws,
        11,
        "session.subscribe",
        json!({
            "events": [
                "browsingContext.navigationStarted",
                "browsingContext.navigationCommitted",
                "browsingContext.load"
            ]
        }),
    );
    assert!(sub["result"]["subscription"].as_str().is_some());
    let req = json!({
        "id": 12,
        "method": "browsingContext.navigate",
        "params": { "context": "10", "url": "ferroui://page/Controls" }
    });
    ws.send(Message::Text(req.to_string().into())).unwrap();
    let mut seen_events = Vec::new();
    let nav = loop {
        match ws.read().unwrap() {
            Message::Text(txt) => {
                let val: Value = serde_json::from_str(&txt).unwrap();
                if val.get("id").and_then(Value::as_u64) == Some(12) {
                    break val;
                }
                if val["type"] == "event" {
                    if let Some(m) = val["method"].as_str() {
                        seen_events.push(m.to_owned());
                    }
                }
            }
            _ => continue,
        }
    };
    assert_eq!(nav["result"]["url"], "ferroui://page/Controls");
    assert_eq!(
        seen_events,
        vec![
            "browsingContext.navigationStarted",
            "browsingContext.navigationCommitted",
            "browsingContext.load",
        ]
    );

    let ended = send_bidi(&mut ws, 13, "session.end", json!({}));
    assert_eq!(ended["type"], "success");
    let _ = ws.close(None);

    // 2. Hybrid Classic HTTP -> BiDi WebSocket session negotiation (Selenium 4 / WebdriverIO v9)
    let caps = Capabilities::new()
        .web_socket_url(true)
        .ferroui_cdp_endpoint("ws://127.0.0.1:9222/devtools/browser");
    let new_resp = server
        .dispatcher()
        .dispatch("POST", "/session", caps.to_w3c_new_session_body());
    assert_eq!(new_resp.status, 200);
    let ws_url = new_resp.body["value"]["capabilities"]["webSocketUrl"]
        .as_str()
        .expect("hybrid webSocketUrl");
    assert_eq!(
        new_resp.body["value"]["capabilities"]["se:cdp"].as_str(),
        Some("ws://127.0.0.1:9222/devtools/browser")
    );
    let (mut hybrid_ws, _) = tungstenite::connect(ws_url).expect("connect hybrid BiDi WS");
    let h_tree = send_bidi(&mut hybrid_ws, 1, "browsingContext.getTree", json!({}));
    assert_eq!(h_tree["type"], "success");
    assert_eq!(h_tree["result"]["contexts"][0]["context"], "10");
    let _ = hybrid_ws.close(None);
    assert!(log.lock().unwrap().iter().any(|e| e == "input"));
    assert!(log.lock().unwrap().iter().any(|e| e == "action:showcase.reset"));
}

#[cfg(all(feature = "client", not(target_arch = "wasm32")))]
#[test]
fn cdp_bridge_method_routing_and_semantic_element_classification() {
    use crate::cdp_bridge::{
        classify_cdp_method, classify_semantic_element, extract_cdp_url_from_line, CdpRoute,
    };
    use serde_json::json;

    assert_eq!(
        classify_cdp_method("Input.dispatchMouseEvent", &json!({})),
        CdpRoute::FerroUiOnly
    );
    assert_eq!(
        classify_cdp_method("Page.captureScreenshot", &json!({})),
        CdpRoute::FerroUiOnly
    );
    assert_eq!(
        classify_cdp_method("FerroUI.getSnapshot", &json!({})),
        CdpRoute::FerroUiOnly
    );
    assert_eq!(
        classify_cdp_method("Page.navigate", &json!({ "url": "ferroui://page/Buttons" })),
        CdpRoute::FerroUiOnly
    );
    assert_eq!(
        classify_cdp_method("Page.reload", &json!({})),
        CdpRoute::FerroUiOnly
    );
    assert_eq!(
        classify_cdp_method("Page.navigate", &json!({ "url": "about:blank" })),
        CdpRoute::ChromiumPassthrough
    );
    assert_eq!(
        crate::cdp_bridge::CdpBridgeConfig::connect("http://127.0.0.1:9222")
            .sync_interval(std::time::Duration::from_millis(50))
            .sync_interval,
        std::time::Duration::from_millis(50)
    );
    assert_eq!(
        classify_cdp_method("Emulation.setDeviceMetricsOverride", &json!({})),
        CdpRoute::DualRoute
    );
    assert_eq!(
        classify_cdp_method("Emulation.setEmulatedMedia", &json!({})),
        CdpRoute::DualRoute
    );
    assert_eq!(
        classify_cdp_method("Runtime.callFunctionOn", &json!({})),
        CdpRoute::ChromiumSynced
    );
    assert_eq!(
        classify_cdp_method("Accessibility.getFullAXTree", &json!({})),
        CdpRoute::ChromiumSynced
    );
    assert_eq!(
        classify_cdp_method("Target.setAutoAttach", &json!({})),
        CdpRoute::ChromiumPassthrough
    );

    let btn = classify_semantic_element(&json!({ "role": "button", "controlType": "Button" }));
    assert_eq!(btn.tag, "button");
    assert!(btn.is_interactive);

    let chk = classify_semantic_element(&json!({ "role": "checkbox", "controlType": "CheckBox" }));
    assert_eq!(chk.tag, "input");
    assert_eq!(chk.input_type, Some("checkbox"));
    assert!(chk.is_atomic && chk.is_interactive);

    let pw = classify_semantic_element(
        &json!({ "role": "textbox", "controlType": "TextBox", "isPassword": true }),
    );
    assert_eq!(pw.tag, "input");
    assert_eq!(pw.input_type, Some("password"));
    assert!(pw.is_atomic);

    let area = classify_semantic_element(
        &json!({ "role": "textbox", "controlType": "TextBox", "multiline": true }),
    );
    assert_eq!(area.tag, "textarea");
    assert!(area.is_atomic);

    let sw = classify_semantic_element(&json!({ "role": "checkbox", "controlType": "ToggleSwitch" }));
    assert_eq!(sw.tag, "button");
    assert_eq!(sw.explicit_role, Some("switch"));

    let h1 = classify_semantic_element(&json!({ "role": "", "controlType": "TextBlock", "headingLevel": 1 }));
    assert_eq!(h1.tag, "h1");
    assert!(h1.is_atomic);

    assert_eq!(
        extract_cdp_url_from_line("FerroUI CDP: http://127.0.0.1:9229"),
        Some("http://127.0.0.1:9229".to_owned())
    );
    assert_eq!(
        extract_cdp_url_from_line("FERROUI_CDP_URL=http://127.0.0.1:41234/"),
        Some("http://127.0.0.1:41234".to_owned())
    );
}

#[cfg(all(feature = "client", not(target_arch = "wasm32")))]
#[test]
fn cdp_bridge_live_projection_with_headless_chrome() {
    use crate::cdp_bridge::{CdpBridgeConfig, CdpBridgeServer};
    use crate::driver::find_chrome_executable;
    use base64::Engine;
    use serde_json::{json, Value};
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use tungstenite::Message;

    if find_chrome_executable().is_none() {
        return;
    }

    // Minimal mock FerroUI DevToolsServer speaking /json/list + /devtools/page/1 WebSocket.
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock FerroUI CDP");
    let ferro_addr = listener.local_addr().unwrap();
    let stop_mock = Arc::new(AtomicBool::new(false));
    let seen_methods = Arc::new(Mutex::new(Vec::<String>::new()));
    let text_value = Arc::new(Mutex::new("Initial".to_owned()));
    let mock_png_b64 = {
        let img = ImageBuffer::solid(64, 32, Rgba::rgb(12, 120, 220));
        base64::engine::general_purpose::STANDARD.encode(img.to_png().unwrap())
    };

    let stop_bg = stop_mock.clone();
    let methods_bg = seen_methods.clone();
    let seen_patterns: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let patterns_bg = seen_patterns.clone();
    let text_bg = text_value.clone();
    let png_bg = mock_png_b64.clone();
    std::thread::spawn(move || {
        let _ = listener.set_nonblocking(true);
        while !stop_bg.load(Ordering::Acquire) {
            let Ok((stream, _)) = listener.accept() else {
                std::thread::sleep(std::time::Duration::from_millis(5));
                continue;
            };
            let _ = stream.set_nonblocking(false);
            let mut writer = stream.try_clone().unwrap();
            let mut reader = BufReader::new(stream);
            let mut head = Vec::new();
            let mut req_line = String::new();
            if reader.read_line(&mut req_line).unwrap_or(0) == 0 {
                continue;
            }
            head.extend_from_slice(req_line.as_bytes());
            let mut is_ws = false;
            loop {
                let mut h = String::new();
                if reader.read_line(&mut h).unwrap_or(0) == 0 {
                    break;
                }
                head.extend_from_slice(h.as_bytes());
                if h.trim().is_empty() {
                    break;
                }
                if h.to_ascii_lowercase().contains("upgrade: websocket") {
                    is_ws = true;
                }
            }
            if !is_ws {
                let body = json!([{
                    "id": "1",
                    "type": "page",
                    "title": "Bridge Mock Window",
                    "webSocketDebuggerUrl": format!("ws://{ferro_addr}/devtools/page/1")
                }])
                .to_string();
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = writer.write_all(resp.as_bytes());
                let _ = writer.flush();
                continue;
            }

            struct Prefix(Vec<u8>, usize, std::net::TcpStream);
            impl std::io::Read for Prefix {
                fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
                    if self.1 < self.0.len() {
                        let n = (self.0.len() - self.1).min(b.len());
                        b[..n].copy_from_slice(&self.0[self.1..self.1 + n]);
                        self.1 += n;
                        return Ok(n);
                    }
                    self.2.read(b)
                }
            }
            impl std::io::Write for Prefix {
                fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
                    self.2.write(b)
                }
                fn flush(&mut self) -> std::io::Result<()> {
                    self.2.flush()
                }
            }
            let leftover = reader.buffer().to_vec();
            head.extend_from_slice(&leftover);
            let raw_tcp = reader.into_inner();
            drop(writer);
            let Ok(mut ws) = tungstenite::accept(Prefix(head, 0, raw_tcp)) else {
                continue;
            };
            while !stop_bg.load(Ordering::Acquire) {
                let Ok(Message::Text(txt)) = ws.read() else {
                    break;
                };
                let req: Value = serde_json::from_str(&txt).unwrap();
                let id = req["id"].as_u64().unwrap_or(0);
                let method = req["method"].as_str().unwrap_or("");
                methods_bg.lock().unwrap().push(method.to_owned());
                let result = match method {
                    "FerroUI.getSnapshot" => {
                        let current_val = text_bg.lock().unwrap().clone();
                        json!({
                            "revision": 1,
                            "title": "Bridge Mock Window",
                            "width": 640.0,
                            "height": 480.0,
                            "scale": 1.0,
                            "themeVariant": "Light",
                            "nodes": [
                                {
                                    "nodeId": 2, "parentId": null, "children": [3, 4],
                                    "controlType": "Window", "role": "region",
                                    "accessibleName": "Bridge Mock Window",
                                    "bounds": { "x": 0.0, "y": 0.0, "width": 640.0, "height": 480.0 },
                                    "visible": true, "enabled": true, "focusable": false, "focused": false,
                                    "isPassword": false, "multiline": false, "readOnly": false,
                                    "isDialog": false, "isHitTestVisible": true, "opacity": 1.0, "zIndex": 0
                                },
                                {
                                    "nodeId": 3, "parentId": 2, "children": [],
                                    "controlType": "Button", "testId": "SubmitBtn", "role": "button",
                                    "accessibleName": "Submit Order", "text": "Submit Order",
                                    "bounds": { "x": 20.0, "y": 20.0, "width": 140.0, "height": 36.0 },
                                    "visible": true, "enabled": true, "focusable": true, "focused": false,
                                    "isPassword": false, "multiline": false, "readOnly": false,
                                    "isDialog": false, "isHitTestVisible": true, "opacity": 1.0, "zIndex": 0
                                },
                                {
                                    "nodeId": 4, "parentId": 2, "children": [],
                                    "controlType": "TextBox", "testId": "NameInput", "role": "textbox",
                                    "accessibleName": "Your name", "value": current_val, "placeholder": "Enter name",
                                    "bounds": { "x": 20.0, "y": 80.0, "width": 200.0, "height": 32.0 },
                                    "visible": true, "enabled": true, "focusable": true, "focused": false,
                                    "isPassword": false, "multiline": false, "readOnly": false,
                                    "isDialog": false, "isHitTestVisible": true, "opacity": 1.0, "zIndex": 0
                                }
                            ]
                        })
                    }
                    "FerroUI.invokePattern" => {
                        if let Some(pat) = req["params"]["pattern"].as_str() {
                            patterns_bg.lock().unwrap().push(pat.to_owned());
                        }
                        if let Some(v) = req["params"]["value"].as_str() {
                            *text_bg.lock().unwrap() = v.to_owned();
                        }
                        json!({ "ok": true })
                    }
                    "Page.captureScreenshot" => json!({ "data": png_bg }),
                    _ => json!({}),
                };
                let _ = ws.send(Message::Text(json!({ "id": id, "result": result }).to_string().into()));
            }
        }
    });

    let dirs_before: usize = std::fs::read_dir(std::env::temp_dir())
        .map(|it| {
            it.flatten()
                .filter(|e| {
                    e.file_name()
                        .to_string_lossy()
                        .starts_with("ferroui-cdp-bridge-")
                })
                .count()
        })
        .unwrap_or(0);

    let bridge = CdpBridgeServer::start(CdpBridgeConfig::connect(format!("http://{ferro_addr}")))
        .expect("start CdpBridgeServer");

    // Verify /json/version advertises bridge WebSocket URL and validates Host/Origin strictly
    let ver_raw = crate::driver::http_get_localhost(bridge.local_addr().port(), "/json/version")
        .expect("GET /json/version");
    let ver: Value = serde_json::from_str(&ver_raw).unwrap();
    assert!(ver["Browser"].as_str().unwrap().starts_with("FerroUI-CDP-Bridge/"));

    let raw_http = |req: &str| -> String {
        let mut s = std::net::TcpStream::connect(bridge.local_addr()).unwrap();
        s.write_all(req.as_bytes()).unwrap();
        s.flush().unwrap();
        let mut out = String::new();
        let _ = std::io::Read::read_to_string(&mut s, &mut out);
        out
    };
    let portless_host = raw_http("GET /json/version HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
    assert!(portless_host.starts_with("HTTP/1.1 200 OK"));
    assert!(
        portless_host.contains(&format!("ws://localhost:{}/devtools/browser", bridge.local_addr().port())),
        "expected bridge port preserved in webSocketDebuggerUrl, got: {portless_host}"
    );
    let dup_host = raw_http(
        "GET /json/version HTTP/1.1\r\nHost: 127.0.0.1:9222\r\nHost: evil.example\r\nConnection: close\r\n\r\n",
    );
    assert!(dup_host.starts_with("HTTP/1.1 400 Bad Request"));
    let null_origin = raw_http(
        "GET /json/version HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: null\r\nConnection: close\r\n\r\n",
    );
    assert!(null_origin.starts_with("HTTP/1.1 403 Forbidden"));
    let missing_host = raw_http("GET /json/version HTTP/1.1\r\nConnection: close\r\n\r\n");
    assert!(missing_host.starts_with("HTTP/1.1 400 Bad Request"));
    let wrong_port_host = raw_http(
        "GET /json/version HTTP/1.1\r\nHost: 127.0.0.1:1\r\nConnection: close\r\n\r\n",
    );
    assert!(wrong_port_host.starts_with("HTTP/1.1 403 Forbidden"));
    let dup_origin = raw_http(&format!(
        "GET /json/version HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nOrigin: https://evil.example\r\nOrigin: http://127.0.0.1:{}\r\nConnection: close\r\n\r\n",
        bridge.local_addr().port(),
        bridge.local_addr().port(),
    ));
    assert!(dup_origin.starts_with("HTTP/1.1 400 Bad Request"));
    let cross_port_origin = raw_http(&format!(
        "GET /json/version HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nOrigin: http://localhost:1\r\nConnection: close\r\n\r\n",
        bridge.local_addr().port(),
    ));
    assert!(cross_port_origin.starts_with("HTTP/1.1 403 Forbidden"));

    // Connect a CDP page client through the bridge and verify real Chromium V8 DOM projection + routing!
    let list_raw = crate::driver::http_get_localhost(bridge.local_addr().port(), "/json/list")
        .expect("GET /json/list");
    let list: Value = serde_json::from_str(&list_raw).unwrap();
    let page_ws_url = list[0]["webSocketDebuggerUrl"].as_str().unwrap();
    let (mut client, _) = tungstenite::connect(page_ws_url).expect("connect bridge page WS");

    let send_cdp = |ws: &mut tungstenite::WebSocket<_>, id: u64, method: &str, params: Value| -> Value {
        ws.send(Message::Text(json!({ "id": id, "method": method, "params": params }).to_string().into()))
            .unwrap();
        loop {
            if let Message::Text(t) = ws.read().unwrap() {
                let v: Value = serde_json::from_str(&t).unwrap();
                if v.get("id").and_then(Value::as_u64) == Some(id) {
                    return v;
                }
            }
        }
    };

    // 1. Real Chromium V8 evaluates DOM projected from FerroUI.getSnapshot
    let dom_check = send_cdp(
        &mut client,
        1,
        "Runtime.evaluate",
        json!({
            "expression": "(() => { const b = document.querySelector('[data-testid=\"SubmitBtn\"]'); const i = document.querySelector('[data-testid=\"NameInput\"]'); return { title: document.title, btnTag: b?.tagName, btnText: b?.textContent, inputPlaceholder: i?.placeholder, inputVal: i?.value }; })()",
            "returnByValue": true
        }),
    );
    let val = &dom_check["result"]["result"]["value"];
    assert_eq!(val["title"], "Bridge Mock Window");
    assert_eq!(val["btnTag"], "BUTTON");
    assert_eq!(val["btnText"], "Submit Order");
    assert_eq!(val["inputPlaceholder"], "Enter name");
    assert_eq!(val["inputVal"], "Initial");

    // 2. Enable Runtime to activate the zero-drain `Runtime.addBinding` (`__ferrouiAction`) push path,
    //    then perform a Playwright-style select() + DOM fill() + synthetic click() -> all sync back to FerroUI!
    let _ = send_cdp(&mut client, 2, "Runtime.enable", json!({}));
    let _ = send_cdp(
        &mut client,
        3,
        "Runtime.evaluate",
        json!({
            "expression": "(() => { const i = document.querySelector('[data-testid=\"NameInput\"]'); i.focus(); i.select(); i.value = 'Playwright'; i.dispatchEvent(new Event('input', { bubbles: true })); document.querySelector('[data-testid=\"SubmitBtn\"]').click(); })()",
            "returnByValue": true
        }),
    );
    assert_eq!(text_value.lock().unwrap().as_str(), "Playwright");
    assert!(
        seen_patterns.lock().unwrap().iter().any(|p| p == "select_all"),
        "expected input.select() to dispatch FerroUI.invokePattern(select_all)"
    );

    // 2b. Verify incremental delta sync updates projected DOM value after FerroUI mutation!
    let delta_check = send_cdp(
        &mut client,
        4,
        "Runtime.evaluate",
        json!({
            "expression": "(() => ({ hasDelta: typeof window.__ferrouiApplyDelta === 'function', val: document.querySelector('[data-testid=\"NameInput\"]')?.value }))()",
            "returnByValue": true
        }),
    );
    assert_eq!(delta_check["result"]["result"]["value"]["hasDelta"], true);
    assert_eq!(delta_check["result"]["result"]["value"]["val"], "Playwright");

    // 2c. A second client WITHOUT Runtime.enable must still flush DOM mutations via fallback queue
    //     even though window.__ferrouiAction already exists on the page!
    let (mut client2, _) = tungstenite::connect(page_ws_url).expect("connect second bridge page WS");
    let _ = send_cdp(
        &mut client2,
        1,
        "Runtime.evaluate",
        json!({
            "expression": "(() => { const i = document.querySelector('[data-testid=\"NameInput\"]'); i.value = 'SecondClient'; i.dispatchEvent(new Event('input', { bubbles: true })); })()",
            "returnByValue": true
        }),
    );
    assert_eq!(text_value.lock().unwrap().as_str(), "SecondClient");
    let _ = client2.close(None);

    // 2d. Emulation.setDeviceMetricsOverride DPR must persist across syncs until clearDeviceMetricsOverride.
    let _ = send_cdp(
        &mut client,
        7,
        "Emulation.setDeviceMetricsOverride",
        json!({ "width": 500, "height": 400, "deviceScaleFactor": 2, "mobile": false }),
    );
    let dpr_check = send_cdp(
        &mut client,
        8,
        "Runtime.evaluate",
        json!({ "expression": "window.devicePixelRatio", "returnByValue": true }),
    );
    assert_eq!(dpr_check["result"]["result"]["value"], json!(2));
    let _ = send_cdp(&mut client, 9, "Emulation.clearDeviceMetricsOverride", json!({}));

    // 2e. Non-ferroui:// Page.navigate (about:blank) must not corrupt subsequent delta syncs;
    //     projection & style must self-heal cleanly on the next Runtime.evaluate!
    let _ = send_cdp(&mut client, 10, "Page.navigate", json!({ "url": "about:blank" }));
    std::thread::sleep(std::time::Duration::from_millis(80));
    let recovered = send_cdp(
        &mut client,
        11,
        "Runtime.evaluate",
        json!({
            "expression": "(() => ({ hasBtn: Boolean(document.querySelector('[data-testid=\"SubmitBtn\"]')), hasStyle: Boolean(document.getElementById('ferroui-projection-style')) }))()",
            "returnByValue": true
        }),
    );
    assert_eq!(recovered["result"]["result"]["value"]["hasBtn"], json!(true));
    assert_eq!(recovered["result"]["result"]["value"]["hasStyle"], json!(true));

    // 3. Input.dispatchMouseEvent routes directly to FerroUI!
    let mouse = send_cdp(
        &mut client,
        5,
        "Input.dispatchMouseEvent",
        json!({ "type": "mousePressed", "x": 50, "y": 35, "button": "left", "clickCount": 1 }),
    );
    assert!(mouse.get("error").is_none());

    // 4. Page.captureScreenshot routes directly to FerroUI (returns FerroUI's exact 64x32 PNG)!
    let shot = send_cdp(&mut client, 6, "Page.captureScreenshot", json!({ "format": "png" }));
    assert_eq!(shot["result"]["data"].as_str(), Some(mock_png_b64.as_str()));

    let _ = client.close(None);
    stop_mock.store(true, Ordering::Release);
    drop(bridge);
    assert!(seen_methods.lock().unwrap().iter().any(|m| m == "Input.dispatchMouseEvent"));
    assert!(seen_methods.lock().unwrap().iter().any(|m| m == "Page.captureScreenshot"));
    assert!(seen_methods.lock().unwrap().iter().any(|m| m == "FerroUI.invokePattern"));
    let dirs_after: usize = std::fs::read_dir(std::env::temp_dir())
        .map(|it| {
            it.flatten()
                .filter(|e| {
                    e.file_name()
                        .to_string_lossy()
                        .starts_with("ferroui-cdp-bridge-")
                })
                .count()
        })
        .unwrap_or(0);
    assert!(
        dirs_after <= dirs_before,
        "expected CdpBridgeServer::drop to clean up its temp dir ({dirs_before} -> {dirs_after})"
    );
}

#[cfg(all(feature = "client", not(target_arch = "wasm32")))]
#[test]
fn cdp_bridge_round2_roles_and_security_validation() {
    use crate::cdp_bridge::{
        classify_semantic_element, is_loopback_host, is_loopback_origin, PROJECTION_RUNTIME_JS,
    };
    use serde_json::json;

    // `headingLevel: 0` must NOT project as `h1` (matches JS & Lean bounds [1, 6]).
    let non_heading = classify_semantic_element(&json!({
        "controlType": "TextBlock",
        "headingLevel": 0,
        "text": "Body copy"
    }));
    assert_eq!(non_heading.tag, "span");
    assert_eq!(non_heading.explicit_role, None);

    // Explicit `role: "heading"` without `headingLevel` defaults to `h2`
    let role_heading = classify_semantic_element(&json!({
        "controlType": "TextBlock",
        "role": "heading",
        "text": "Section Title"
    }));
    assert_eq!(role_heading.tag, "h2");
    assert!(role_heading.is_atomic);

    // Expanded WAI-ARIA roles match PROJECTION_RUNTIME_JS
    assert_eq!(
        classify_semantic_element(&json!({ "role": "toolbar" })).explicit_role,
        Some("toolbar")
    );
    assert_eq!(
        classify_semantic_element(&json!({ "role": "menuitemradio" })).explicit_role,
        Some("menuitemradio")
    );
    assert_eq!(
        classify_semantic_element(&json!({ "role": "gridcell" })).explicit_role,
        Some("gridcell")
    );
    assert_eq!(
        classify_semantic_element(&json!({ "role": "tabpanel" })).explicit_role,
        Some("tabpanel")
    );
    assert!(classify_semantic_element(&json!({ "role": "separator" })).is_atomic);
    assert_eq!(
        classify_semantic_element(&json!({ "controlType": "toggleswitch" })).explicit_role,
        Some("switch")
    );
    assert!(PROJECTION_RUNTIME_JS.contains("__ferrouiApplyDelta"));
    assert!(PROJECTION_RUNTIME_JS.contains("__ferrouiAction"));
    assert!(PROJECTION_RUNTIME_JS.contains("selectAll"));

    // Loopback Host & Origin validation rejects DNS-rebinding, userinfo, invalid ports & null Origin
    assert!(is_loopback_host("127.0.0.1:9222"));
    assert!(is_loopback_host("localhost:9222"));
    assert!(is_loopback_host("localhost"));
    assert!(is_loopback_host("[::1]:9222"));
    assert!(is_loopback_host("[::1]"));
    assert!(!is_loopback_host("evil.com:9222"));
    assert!(!is_loopback_host("127.0.0.1.evil.com"));
    assert!(!is_loopback_host("[::1]evil"));
    assert!(!is_loopback_host("localhost@evil.com"));
    assert!(!is_loopback_host("localhost:0"));
    assert!(!is_loopback_host("localhost:99999"));
    assert!(!is_loopback_host("localhost:abc"));
    assert!(!is_loopback_host("localhost:9222:80"));
    assert!(!is_loopback_host("[::1]:0"));
    assert!(!is_loopback_host("[::1]:99999"));

    assert!(is_loopback_origin("http://127.0.0.1:3000"));
    assert!(is_loopback_origin("http://localhost:8080"));
    assert!(is_loopback_origin("ws://[::1]:9222"));
    assert!(!is_loopback_origin("null"));
    assert!(!is_loopback_origin(""));
    assert!(!is_loopback_origin("http://localhost@evil.com"));
    assert!(!is_loopback_origin("http://localhost:9222/path"));
    assert!(!is_loopback_origin("https://attacker.example"));
    assert!(!is_loopback_origin("javascript:alert(1)"));
}

#[test]
fn css_combinators_pseudos_and_quoted_attributes_parse_accurately() {
    // Selector list (comma)
    let list = Selector::parse("#BtnA, #BtnB").expect("selector list");
    assert_eq!(list, by::id("BtnA").or(by::id("BtnB")));

    // Child combinator `>` and whitespace descendant combinator
    let child = Selector::parse("StackPanel > Button").expect("child combinator");
    assert_eq!(child, by::control_type("Button").child_of(by::control_type("StackPanel")));

    let desc = Selector::parse("#Panel Button.primary").expect("descendant combinator");
    assert_eq!(
        desc,
        by::control_type("Button")
            .and(by::class("primary"))
            .within(by::id("Panel"))
    );

    // Pseudo-classes & trailing qualifiers after attribute selector
    let pseudo = Selector::parse(r#"[data-testid="SaveBtn"].accent:enabled:not(:hidden)"#)
        .expect("trailing class + pseudo");
    assert_eq!(
        pseudo,
        by::id("SaveBtn")
            .and(by::class("accent"))
            .and(by::enabled())
            .and(Selector::Visible { value: false }.negate())
    );

    // Quoted strings with spaces / `=` / `,` inside attribute values must not split combinators
    let quoted = Selector::parse(r#"[aria-label="A > B, C=1"]"#).expect("quoted value");
    assert_eq!(quoted, by::text("A > B, C=1"));

    // Prefix/suffix/word attribute operators with `i` flag
    let prefix = Selector::parse(r#"[aria-label^="Save" i]"#).expect("prefix attr");
    assert_eq!(
        prefix,
        Selector::Attr {
            name: "aria-label".to_owned(),
            attr_op: crate::selector::AttrMatchOp::StartsWith,
            value: Some("Save".to_owned()),
            case_insensitive: true,
        }
    );

    // :is(...) and :contains(...)
    let is_sel = Selector::parse(":is(Button, CheckBox):disabled").expect(":is + :disabled");
    assert_eq!(
        is_sel,
        by::control_type("Button")
            .or(by::control_type("CheckBox"))
            .and(Selector::Enabled { value: false })
    );
}

#[cfg(feature = "appium")]
#[test]
fn w3c_webdriver_and_bidi_round2_spec_compliance() {
    use crate::appium::actions::shift_char;
    use crate::appium::bidi::{bidi_error, ferroui_role_to_aria, role_matches_aria, BidiErrorCode};
    use crate::appium::server::url_decode;
    use crate::appium::Timeouts;

    // UTF-8 percent-decoding (Polish / CJK / emoji bytes must not turn into Latin-1 mojibake)
    assert_eq!(url_decode("Caf%C3%A9%20%F0%9F%94%A5"), "Café 🔥");

    // Shift character mapping for W3C keyboard actions & send_keys
    assert_eq!(shift_char('a'), "A");
    assert_eq!(shift_char('1'), "!");
    assert_eq!(shift_char('/'), "?");

    // ToggleSwitch maps to WAI-ARIA `switch` even when its AutomationControlType is CheckBox
    assert_eq!(ferroui_role_to_aria("CheckBox", "ToggleSwitch"), "switch");
    assert!(role_matches_aria("CheckBox", "ToggleSwitch", "switch"));
    assert_eq!(ferroui_role_to_aria("Edit", "TextBox"), "textbox");
    // Lowercase ARIA "tab" for TabItem must stay "tab" while AutomationControlType::Tab maps to "tablist"
    assert_eq!(ferroui_role_to_aria("tab", "TabItem"), "tab");
    assert_eq!(ferroui_role_to_aria("Tab", "TabControl"), "tablist");

    // W3C WebDriver §9 defaults & nullable script timeout
    let defaults = Timeouts::default();
    assert_eq!(defaults.implicit, 0);
    assert_eq!(defaults.page_load, 300_000);
    assert_eq!(defaults.script, Some(30_000));

    // W3C WebDriver BiDi error envelope always includes `id` (null when missing)
    let err = bidi_error(None, BidiErrorCode::InvalidArgument, "bad payload");
    assert!(err.as_object().unwrap().contains_key("id"));
    assert!(err["id"].is_null());
}

#[test]
fn round3_css_selector_and_xpath_regressions() {
    use crate::protocol::{ElementInfo, PointF, RectF, TreeNode};
    use crate::selector::AttrMatchOp;
    use crate::xpath::{eval_xpath, eval_xpath_scoped};

    // CSS attribute operators, case flags, presence, escapes, and sibling combinators
    assert_eq!(
        Selector::parse(r#"[data-testid^="item-"]"#).unwrap(),
        Selector::Attr {
            name: "data-testid".to_owned(),
            attr_op: AttrMatchOp::StartsWith,
            value: Some("item-".to_owned()),
            case_insensitive: false,
        }
    );
    assert_eq!(
        Selector::parse(r#"[data-testid$="-btn" i]"#).unwrap(),
        Selector::Attr {
            name: "data-testid".to_owned(),
            attr_op: AttrMatchOp::EndsWith,
            value: Some("-btn".to_owned()),
            case_insensitive: true,
        }
    );
    assert_eq!(
        Selector::parse(r#"[class~="primary"]"#).unwrap(),
        Selector::Attr {
            name: "class".to_owned(),
            attr_op: AttrMatchOp::WordMatch,
            value: Some("primary".to_owned()),
            case_insensitive: false,
        }
    );
    assert_eq!(
        Selector::parse(r#"[aria-label|="en"]"#).unwrap(),
        Selector::Attr {
            name: "aria-label".to_owned(),
            attr_op: AttrMatchOp::DashMatch,
            value: Some("en".to_owned()),
            case_insensitive: false,
        }
    );
    assert_eq!(
        Selector::parse("[data-testid]").unwrap(),
        Selector::Attr {
            name: "data-testid".to_owned(),
            attr_op: AttrMatchOp::Exists,
            value: None,
            case_insensitive: false,
        }
    );
    assert_eq!(
        Selector::parse(r#"[disabled=""]"#).unwrap(),
        Selector::Enabled { value: false }
    );
    assert_eq!(
        Selector::parse(r#"[disabled="disabled"]"#).unwrap(),
        Selector::Enabled { value: false }
    );
    assert_eq!(
        Selector::parse(r#"#foo\:bar"#).unwrap(),
        by::id("foo:bar")
    );
    assert_eq!(
        Selector::parse("TextBlock + TextBox").unwrap(),
        by::control_type("TextBox").adjacent_after(by::control_type("TextBlock"))
    );
    assert_eq!(
        Selector::parse("TextBlock ~ Button").unwrap(),
        by::control_type("Button").sibling_after(by::control_type("TextBlock"))
    );

    // XPath `.//`, `./`, and ARIA/data-* attributes on both document and element scopes
    let mk = |id: u64, ty: &str, aid: &str, role: &str, text: &str| ElementInfo {
        node_id: id,
        window_id: 1,
        type_name: ty.to_owned(),
        name: Some(aid.to_owned()),
        automation_id: Some(aid.to_owned()),
        automation_name: Some(text.to_owned()),
        role: Some(role.to_owned()),
        text: Some(text.to_owned()),
        classes: vec!["primary".to_owned()],
        bounds: RectF::new(10.0, 10.0, 100.0, 30.0),
        visible: true,
        enabled: true,
        focused: false,
        checked: Some(true),
        selected: None,
        expanded: None,
        value: None,
        range_value: None,
        hittable: true,
        hit_point: Some(PointF::new(60.0, 25.0)),
        is_password: false,
        child_count: 0,
    };
    let tree = vec![TreeNode {
        info: mk(1, "StackPanel", "FormRoot", "region", "Form"),
        children: vec![
            TreeNode {
                info: mk(2, "Button", "SubmitBtn", "button", "Submit"),
                children: vec![],
            },
            TreeNode {
                info: mk(3, "TextBlock", "TitleHdr", "heading", "Welcome"),
                children: vec![],
            },
        ],
    }];

    // Document-scoped `.//Button` must find the Button (not empty!)
    let doc_dot = eval_xpath(&tree, ".//Button").expect("document .//Button");
    assert_eq!(doc_dot.len(), 1);
    assert_eq!(doc_dot[0].node_id, 2);

    // Element-scoped `.//StackPanel` must exclude root itself (strict descendant)
    let scoped_self = eval_xpath_scoped(&tree, ".//StackPanel", true).expect("scoped .//StackPanel");
    assert!(scoped_self.is_empty());
    let scoped_child = eval_xpath_scoped(&tree, "./Button", true).expect("scoped ./Button");
    assert_eq!(scoped_child.len(), 1);
    assert_eq!(scoped_child[0].node_id, 2);

    // `@data-testid`, `@aria-label`, `@data-ferroui-type`, lowercase `@role`, `@aria-checked`
    let by_testid = eval_xpath(&tree, "//*[@data-testid='TitleHdr' and @role='heading']")
        .expect("xpath data-testid + role");
    assert_eq!(by_testid.len(), 1);
    assert_eq!(by_testid[0].node_id, 3);
    let by_aria = eval_xpath(&tree, "//*[@aria-label='Submit' and @data-ferroui-type='Button']")
        .expect("xpath aria-label + type");
    assert_eq!(by_aria.len(), 1);
    assert_eq!(by_aria[0].node_id, 2);
}

#[cfg(all(feature = "appium", not(target_arch = "wasm32")))]
#[test]
fn round3_classic_atoms_bidi_call_function_and_server_teardown() {
    use crate::appium::bidi::BidiConnection;
    use crate::appium::{
        AppiumDispatcher, AppiumServer, Capabilities, DriverFactory, ScreenRecordingOptions,
        W3C_ELEMENT_KEY,
    };
    use crate::driver::AutomationDriver;
    use crate::protocol::{Command, ElementInfo, PointF, RectF, ScreenshotPayload, WindowInfo};
    use base64::Engine;
    use serde_json::{json, Value};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    // Appium screen recording options accept fps & videoFps aliases
    let rec_fps: ScreenRecordingOptions = serde_json::from_value(json!({ "fps": 24 })).unwrap();
    assert_eq!(rec_fps.frame_rate, Some(24));
    let rec_vfps: ScreenRecordingOptions = serde_json::from_value(json!({ "videoFps": 30 })).unwrap();
    assert_eq!(rec_vfps.frame_rate, Some(30));

    let live_drivers = Arc::new(AtomicUsize::new(0));
    struct Round3MockDriver {
        live: Arc<AtomicUsize>,
    }
    impl Drop for Round3MockDriver {
        fn drop(&mut self) {
            self.live.fetch_sub(1, Ordering::SeqCst);
        }
    }
    impl AutomationDriver for Round3MockDriver {
        fn driver_name(&self) -> &str {
            "round3-mock"
        }
        fn send(&mut self, command: Command) -> crate::Result<Value> {
            match command {
                Command::Ping => Ok(json!({ "pong": true })),
                Command::ListWindows => Ok(serde_json::to_value(vec![WindowInfo {
                    node_id: 10,
                    type_name: "Window".to_owned(),
                    title: Some("Round 3 Window".to_owned()),
                    name: Some("MainWindow".to_owned()),
                    bounds: RectF::new(0.0, 0.0, 800.0, 600.0),
                    scale: 1.0,
                    is_active: true,
                    is_visible: true,
                    state: None,
                    pid: Some(1234),
                    screen_origin: Some(PointF::new(0.0, 0.0)),
                    is_popup: false,
                }])?),
                Command::GetElement { node_id: 42 } => Ok(serde_json::to_value(ElementInfo {
                    node_id: 42,
                    window_id: 10,
                    type_name: "Button".to_owned(),
                    name: Some("GoBtn".to_owned()),
                    automation_id: Some("go-button".to_owned()),
                    automation_name: Some("Go".to_owned()),
                    role: Some("button".to_owned()),
                    text: Some("Go".to_owned()),
                    classes: vec!["primary".to_owned()],
                    bounds: RectF::new(20.0, 30.0, 120.0, 40.0),
                    visible: true,
                    enabled: true,
                    focused: false,
                    checked: None,
                    selected: None,
                    expanded: None,
                    value: None,
                    range_value: None,
                    hittable: true,
                    hit_point: Some(PointF::new(80.0, 50.0)),
                    is_password: false,
                    child_count: 0,
                })?),
                Command::GetElement { node_id } => Err(crate::AutomationError::not_found(format!(
                    "no node {node_id}"
                ))),
                Command::Find { .. } => Ok(serde_json::to_value(vec![ElementInfo {
                    node_id: 42,
                    window_id: 10,
                    type_name: "Button".to_owned(),
                    name: Some("GoBtn".to_owned()),
                    automation_id: Some("go-button".to_owned()),
                    automation_name: Some("Go".to_owned()),
                    role: Some("button".to_owned()),
                    text: Some("Go".to_owned()),
                    classes: vec!["primary".to_owned()],
                    bounds: RectF::new(20.0, 30.0, 120.0, 40.0),
                    visible: true,
                    enabled: true,
                    focused: false,
                    checked: None,
                    selected: None,
                    expanded: None,
                    value: None,
                    range_value: None,
                    hittable: true,
                    hit_point: Some(PointF::new(80.0, 50.0)),
                    is_password: false,
                    child_count: 0,
                }])?),
                Command::Screenshot { .. } => {
                    let img = ImageBuffer::solid(200, 120, Rgba::rgb(20, 40, 80));
                    let png = img.to_png()?;
                    Ok(serde_json::to_value(ScreenshotPayload {
                        width: 200,
                        height: 120,
                        scale: 1.0,
                        png_base64: base64::engine::general_purpose::STANDARD.encode(png),
                    })?)
                }
                _ => Ok(json!({})),
            }
        }
    }

    let live_clone = live_drivers.clone();
    let factory: DriverFactory = Arc::new(move |_caps| {
        live_clone.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(Round3MockDriver {
            live: live_clone.clone(),
        }))
    });
    let disp = Arc::new(AppiumDispatcher::new().with_driver_factory(factory.clone()));

    // 1. webSocketUrl: false must be stripped; non-bool must return 400 invalid argument
    let bad_bidi = disp.dispatch(
        "POST",
        "/session",
        json!({ "capabilities": { "alwaysMatch": { "webSocketUrl": "yes" } } }),
    );
    assert_eq!(bad_bidi.status, 400);
    assert_eq!(bad_bidi.body["value"]["error"], "invalid argument");

    let classic = disp.dispatch(
        "POST",
        "/session",
        json!({ "capabilities": { "alwaysMatch": { "webSocketUrl": false } } }),
    );
    assert_eq!(classic.status, 200);
    assert!(classic.body["value"]["capabilities"].get("webSocketUrl").is_none());
    let sid = classic.body["value"]["sessionId"].as_str().unwrap().to_owned();

    // 2. Selenium 4 / Robot Framework /* isDisplayed */ & /* getAttribute */ atoms + WDIO IIFE
    let el_ref = json!({ W3C_ELEMENT_KEY: "42" });
    let is_disp = disp.dispatch(
        "POST",
        &format!("/session/{sid}/execute/sync"),
        json!({
            "script": "/* isDisplayed */return (function(){return function(){}}).apply(null, arguments);",
            "args": [el_ref]
        }),
    );
    assert_eq!(is_disp.status, 200);
    assert_eq!(is_disp.body["value"], Value::Bool(true));

    let get_attr = disp.dispatch(
        "POST",
        &format!("/session/{sid}/execute/sync"),
        json!({
            "script": "/* getAttribute */return (function(){return function(){}}).apply(null, arguments);",
            "args": [el_ref, "data-testid"]
        }),
    );
    assert_eq!(get_attr.status, 200);
    assert_eq!(get_attr.body["value"], json!("go-button"));

    let wdio_rect = disp.dispatch(
        "POST",
        &format!("/session/{sid}/execute/sync"),
        json!({
            "script": "return (function(el) { return el.getBoundingClientRect(); }).apply(null, arguments);",
            "args": [el_ref]
        }),
    );
    assert_eq!(wdio_rect.status, 200);
    assert_eq!(wdio_rect.body["value"]["width"], json!(120.0));

    // Malformed POST /actions must return 400 invalid argument (not 500)
    let bad_actions = disp.dispatch(
        "POST",
        &format!("/session/{sid}/actions"),
        json!({ "actions": [{ "type": "bogus", "id": "x", "actions": [] }] }),
    );
    assert_eq!(bad_actions.status, 400);
    assert_eq!(bad_actions.body["value"]["error"], "invalid argument");

    // 3. BiDi script.callFunction: Puppeteer .isConnected guard must NOT shadow getBoundingClientRect / scrollIntoView
    let mut bidi = BidiConnection::new(Some(sid.clone()));
    let bbox_replies = bidi.handle_message(
        &disp,
        &json!({
            "id": 1,
            "method": "script.callFunction",
            "params": {
                "target": { "context": "10" },
                "functionDeclaration": "el => { if (!el.isConnected) return null; return el.getBoundingClientRect(); }",
                "arguments": [{ "sharedId": "42" }]
            }
        })
        .to_string(),
    );
    assert_eq!(bbox_replies[0]["type"], "success");
    assert_eq!(bbox_replies[0]["result"]["result"]["type"], "object");

    // Stale sharedId must return `no such node` on non-isConnected ops, `false` on pure isConnected
    let stale_bbox = bidi.handle_message(
        &disp,
        &json!({
            "id": 2,
            "method": "script.callFunction",
            "params": {
                "target": { "context": "10" },
                "functionDeclaration": "el => el.getBoundingClientRect()",
                "arguments": [{ "sharedId": "9999" }]
            }
        })
        .to_string(),
    );
    assert_eq!(stale_bbox[0]["type"], "error");
    assert_eq!(stale_bbox[0]["error"], "no such node");

    let stale_conn = bidi.handle_message(
        &disp,
        &json!({
            "id": 3,
            "method": "script.callFunction",
            "params": {
                "target": { "context": "10" },
                "functionDeclaration": "el => el.isConnected",
                "arguments": [{ "sharedId": "9999" }]
            }
        })
        .to_string(),
    );
    assert_eq!(stale_conn[0]["type"], "success");
    assert_eq!(stale_conn[0]["result"]["result"]["value"], json!(false));

    // `!el.disabled` returns true when enabled, and unknown context returns `no such frame`
    let enabled_res = bidi.handle_message(
        &disp,
        &json!({
            "id": 4,
            "method": "script.callFunction",
            "params": {
                "target": { "context": "10" },
                "functionDeclaration": "el => !el.disabled",
                "arguments": [{ "sharedId": "42" }]
            }
        })
        .to_string(),
    );
    assert_eq!(enabled_res[0]["result"]["result"]["value"], json!(true));

    let bad_ctx = bidi.handle_message(
        &disp,
        &json!({
            "id": 5,
            "method": "browsingContext.locateNodes",
            "params": { "context": "999", "locator": { "type": "css", "value": "#GoBtn" } }
        })
        .to_string(),
    );
    assert_eq!(bad_ctx[0]["type"], "error");
    assert_eq!(bad_ctx[0]["error"], "no such frame");

    // BiDi storage base64 cookie + full filter deleteCookies
    let b64_val = base64::engine::general_purpose::STANDARD.encode("secret-token");
    let set_ck = bidi.handle_message(
        &disp,
        &json!({
            "id": 6,
            "method": "storage.setCookie",
            "params": {
                "cookie": {
                    "name": "auth",
                    "value": { "type": "base64", "value": b64_val },
                    "httpOnly": true,
                    "secure": true
                }
            }
        })
        .to_string(),
    );
    assert_eq!(set_ck[0]["type"], "success");
    let get_ck = bidi.handle_message(
        &disp,
        &json!({
            "id": 7,
            "method": "storage.getCookies",
            "params": { "filter": { "httpOnly": true } }
        })
        .to_string(),
    );
    assert_eq!(get_ck[0]["result"]["cookies"][0]["value"]["value"], json!("secret-token"));
    let del_mismatch = bidi.handle_message(
        &disp,
        &json!({
            "id": 8,
            "method": "storage.deleteCookies",
            "params": { "filter": { "name": "auth", "secure": false } }
        })
        .to_string(),
    );
    assert_eq!(del_mismatch[0]["type"], "success");
    let still_there = bidi.handle_message(
        &disp,
        &json!({ "id": 9, "method": "storage.getCookies", "params": {} }).to_string(),
    );
    assert_eq!(still_there[0]["result"]["cookies"].as_array().unwrap().len(), 1);

    // 4. AppiumServer::stop must drop all active sessions and their drivers
    let server = AppiumServer::start_with_factory(0, factory).expect("start server");
    let resp = server.dispatcher().dispatch(
        "POST",
        "/session",
        Capabilities::new().to_w3c_new_session_body(),
    );
    assert_eq!(resp.status, 200);
    assert_eq!(live_drivers.load(Ordering::SeqCst), 2);
    server.stop();
    assert_eq!(live_drivers.load(Ordering::SeqCst), 1);
    disp.clear_sessions();
    assert_eq!(live_drivers.load(Ordering::SeqCst), 0);
}

#[cfg(all(feature = "appium", not(target_arch = "wasm32")))]
#[test]
fn security_hardening_rce_locked_caps_parsers_utf8_and_iife() {
    use crate::appium::bidi::BidiConnection;
    use crate::appium::{AppiumDispatcher, Capabilities};
    use crate::driver::AutomationDriver;
    use crate::protocol::{Command, ElementInfo, PointF, RectF, TreeNode, WindowInfo};
    use crate::selector::Selector;
    use crate::xpath::{eval_android_uiautomator, eval_ios_class_chain, eval_ios_predicate, eval_xpath};
    use serde_json::{json, Value};
    use std::sync::{Arc, Mutex};

    // 1. P0-1: Arbitrary binary launch is refused by default when no target is pinned.
    let unpinned = AppiumDispatcher::new();
    let rce_attempt = unpinned.dispatch(
        "POST",
        "/session",
        json!({ "capabilities": { "alwaysMatch": { "appium:app": "/bin/sh", "ferroui:options": { "args": ["-c", "id"] } } } }),
    );
    assert_ne!(rce_attempt.status, 200, "unpinned arbitrary launch must fail: {:?}", rce_attempt.body);

    // 2. P0-1: Pinned default_caps rejects overriding app/args/env/workingDir.
    let pinned = AppiumDispatcher::new().with_default_capabilities(
        Capabilities::new().ferroui_options(json!({ "app": "/trusted/app", "headless": true })),
    );
    let override_app = pinned.dispatch(
        "POST",
        "/session",
        json!({ "capabilities": { "alwaysMatch": { "appium:app": "/bin/sh" } } }),
    );
    assert_ne!(override_app.status, 200);
    assert!(override_app.body.to_string().contains("locked"));
    let override_env = pinned.dispatch(
        "POST",
        "/session",
        json!({ "capabilities": { "alwaysMatch": { "ferroui:options": { "app": "/trusted/app", "env": { "LD_PRELOAD": "/tmp/evil.so" } } } } }),
    );
    assert_ne!(override_env.status, 200);
    assert!(override_env.body.to_string().contains("locked"));

    // 3. P1-6: Selector & XPath depth/length caps and empty base `[0]` / quote-aware class chain.
    assert!(Selector::parse("[0]").is_err());
    let deep_not = format!("{}{}", "!".repeat(100), "Button");
    assert!(Selector::parse(&deep_not).is_err());
    let deep_css_not = format!("{}Button{}", ":not(".repeat(80), ")".repeat(80));
    assert!(Selector::parse(&deep_css_not).is_err());
    let deep_xpath = format!("//*[{}true(){}]", "not(".repeat(80), ")".repeat(80));
    assert!(eval_xpath(&[], &deep_xpath).is_err());
    let deep_ios = format!("{}type == 'Button'", "NOT ".repeat(80));
    let mk_el = |id: u64, ty: &str, label: &str| ElementInfo {
        node_id: id,
        window_id: 1,
        type_name: ty.to_owned(),
        name: Some(label.to_owned()),
        automation_id: Some(label.to_owned()),
        automation_name: Some(label.to_owned()),
        role: Some(ty.to_owned()),
        text: Some(label.to_owned()),
        classes: vec![],
        bounds: RectF::new(0.0, 0.0, 50.0, 20.0),
        visible: true,
        enabled: true,
        focused: false,
        checked: None,
        selected: None,
        expanded: None,
        value: None,
        range_value: None,
        hittable: true,
        hit_point: Some(PointF::new(25.0, 10.0)),
        is_password: false,
        child_count: 0,
    };
    let slash_tree = vec![TreeNode {
        info: mk_el(1, "Window", "Root"),
        children: vec![TreeNode {
            info: mk_el(2, "Button", "Save/Exit"),
            children: vec![],
        }],
    }];
    assert!(eval_ios_predicate(&slash_tree, &deep_ios).is_err());
    let chain_res = eval_ios_class_chain(&slash_tree, "**/XCUIElementTypeButton[`label == \"Save/Exit\"`]").unwrap();
    assert_eq!(chain_res.len(), 1);
    assert_eq!(chain_res[0].node_id, 2);
    let uia_res = eval_android_uiautomator(&slash_tree, "new UiSelector().foo.text(\"Save/Exit\")").unwrap();
    assert_eq!(uia_res.len(), 1);
    assert_eq!(uia_res[0].node_id, 2);

    // 4. P1-7: unwrap_classic_iife identifier boundary (`document.title` not mangled by param `t`)
    // + BiDi UTF-8 literal value assignment (`café`) + `.focus({ preventScroll: true })`.
    let last_cmd: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    struct CaptureDriver {
        last_cmd: Arc<Mutex<Option<String>>>,
    }
    impl AutomationDriver for CaptureDriver {
        fn driver_name(&self) -> &str { "capture" }
        fn send(&mut self, command: Command) -> crate::Result<Value> {
            match command {
                Command::Ping => Ok(json!({"pong": true})),
                Command::ListWindows => Ok(serde_json::to_value(vec![WindowInfo {
                    node_id: 1,
                    type_name: "Window".to_owned(),
                    title: Some("Title OK".to_owned()),
                    name: Some("W".to_owned()),
                    bounds: RectF::new(0.0, 0.0, 400.0, 300.0),
                    scale: 1.0,
                    is_active: true,
                    is_visible: true,
                    state: None,
                    pid: None,
                    screen_origin: None,
                    is_popup: false,
                }])?),
                Command::GetElement { node_id } => Ok(serde_json::to_value(ElementInfo {
                    node_id,
                    window_id: 1,
                    type_name: "TextBox".to_owned(),
                    name: Some("Edit".to_owned()),
                    automation_id: Some("Edit".to_owned()),
                    automation_name: None,
                    role: Some("textbox".to_owned()),
                    text: Some("".to_owned()),
                    classes: vec![],
                    bounds: RectF::new(0.0, 0.0, 100.0, 30.0),
                    visible: true,
                    enabled: true,
                    focused: false,
                    checked: None,
                    selected: None,
                    expanded: None,
                    value: Some("".to_owned()),
                    range_value: None,
                    hittable: true,
                    hit_point: Some(PointF::new(50.0, 15.0)),
                    is_password: true,
                    child_count: 0,
                })?),
                Command::InvokePattern { pattern: crate::protocol::AutomationPattern::SetValue { value }, .. } => {
                    *self.last_cmd.lock().unwrap() = Some(format!("set_value:{value}"));
                    Ok(json!({}))
                }
                Command::Focus { node_id } => {
                    *self.last_cmd.lock().unwrap() = Some(format!("focus:{node_id}"));
                    Ok(json!({}))
                }
                _ => Ok(json!({})),
            }
        }
    }
    let disp = AppiumDispatcher::new();
    let sid = disp.attach_driver(Box::new(CaptureDriver { last_cmd: last_cmd.clone() }), Capabilities::new());
    let iife_resp = disp.dispatch(
        "POST",
        &format!("/session/{sid}/execute/sync"),
        json!({ "script": "return (function(t) { return document.title; }).apply(null, arguments);", "args": [] }),
    );
    assert_eq!(iife_resp.status, 200, "IIFE mangled document.title: {:?}", iife_resp.body);
    assert_eq!(iife_resp.body["value"], json!("Title OK"));

    // P1-3: attribute/password reports "true" for password TextBox (`is_password: true`).
    let pw_attr = disp.dispatch("GET", &format!("/session/{sid}/element/7/attribute/password"), Value::Null);
    assert_eq!(pw_attr.status, 200);
    assert_eq!(pw_attr.body["value"], json!("true"));

    // P1-7: BiDi script.callFunction UTF-8 value assignment & `.focus({ preventScroll: true })`.
    let mut bidi = BidiConnection::new(Some(sid));
    let utf8_res = bidi.handle_message(
        &disp,
        &json!({
            "id": 1,
            "method": "script.callFunction",
            "params": {
                "functionDeclaration": "(el) => { el.value = 'café 🚀'; }",
                "target": { "context": "1" },
                "arguments": [{ "sharedId": "7" }]
            }
        }).to_string(),
    );
    assert_eq!(utf8_res[0]["type"], "success", "utf8 callFunction failed: {utf8_res:?}");
    assert_eq!(last_cmd.lock().unwrap().as_deref(), Some("set_value:café 🚀"));

    let focus_res = bidi.handle_message(
        &disp,
        &json!({
            "id": 2,
            "method": "script.callFunction",
            "params": {
                "functionDeclaration": "(el) => { el.focus({ preventScroll: true }); }",
                "target": { "context": "1" },
                "arguments": [{ "sharedId": "7" }]
            }
        }).to_string(),
    );
    assert_eq!(focus_res[0]["type"], "success", "focus({{...}}) failed: {focus_res:?}");
    assert_eq!(last_cmd.lock().unwrap().as_deref(), Some("focus:7"));
}

#[cfg(all(feature = "client", not(target_arch = "wasm32")))]
#[test]
fn cdp_bridge_security_host_origin_history_and_projection_hardening() {
    use crate::cdp_bridge::{
        classify_cdp_method, is_allowed_bridge_host, is_allowed_bridge_origin, CdpRoute,
        PROJECTION_RUNTIME_JS,
    };
    use serde_json::json;

    // P1-8: Host must be loopback on the exact bound port (or portless loopback normalized to bound port).
    assert!(is_allowed_bridge_host("127.0.0.1:9222", 9222));
    assert!(is_allowed_bridge_host("localhost:9222", 9222));
    assert!(is_allowed_bridge_host("[::1]:9222", 9222));
    assert!(is_allowed_bridge_host("localhost", 9222));
    assert!(!is_allowed_bridge_host("127.0.0.1:9223", 9222));
    assert!(!is_allowed_bridge_host("evil.com:9222", 9222));

    // P1-8: Origin must be exact same-origin loopback port or devtools:// (not arbitrary localhost port).
    assert!(is_allowed_bridge_origin("http://127.0.0.1:9222", 9222));
    assert!(is_allowed_bridge_origin("http://localhost:9222", 9222));
    assert!(is_allowed_bridge_origin("ws://[::1]:9222", 9222));
    assert!(is_allowed_bridge_origin("devtools://devtools", 9222));
    assert!(is_allowed_bridge_origin("chrome-devtools://devtools", 9222));
    assert!(!is_allowed_bridge_origin("http://127.0.0.1:3000", 9222));
    assert!(!is_allowed_bridge_origin("http://localhost:8080", 9222));
    assert!(!is_allowed_bridge_origin("https://evil.example", 9222));
    assert!(!is_allowed_bridge_origin("null", 9222));

    // P2-4: History navigation routes to FerroUI.
    assert_eq!(
        classify_cdp_method("Page.getNavigationHistory", &json!({})),
        CdpRoute::FerroUiOnly
    );
    assert_eq!(
        classify_cdp_method("Page.navigateToHistoryEntry", &json!({ "entryId": 1 })),
        CdpRoute::FerroUiOnly
    );

    // P2-4: Projection style element ID is reserved against testId collisions.
    assert!(PROJECTION_RUNTIME_JS.contains("'ferroui-projection-style'"));
}
