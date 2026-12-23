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
    use ferroui_headless::{
        FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions, FerroTestApplicationAttribute,
        FerroTestAssembly, FerroTestIsolationAttribute, FerroTestIsolationLevel,
        HeadlessUnitTestSession,
    };
    use ferroui_vello::VelloApplicationExtensions;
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
