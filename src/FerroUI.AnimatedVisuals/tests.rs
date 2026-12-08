//! Tests of the Lottie runtime with small documents written for them: loading, timing, markers,
//! evaluation of each kind of layer and shape, drawing through the drawing context, malformed
//! input, and the player.

use crate::evaluate::{evaluate, Node, Paint, Segment};
use crate::model::Composition;
use crate::*;
use ferroui_base::media::{DrawingContext, PlatformDrawingContext};
use ferroui_base::rendering::testing::{DrawingLog, MockDrawingContextImpl, MockPlatformRenderInterface};
use ferroui_base::{Rect, Size};
use std::time::Duration;

/// A 100 by 50 composition of 60 frames at 30 frames a second: one shape layer with a rectangle
/// that moves from x 10 to x 90 over the frames 0 to 60, filled red over a blue stroke, with a
/// marker.
const MOVING_RECT: &str = r#"{
  "v": "5.7.0", "fr": 30, "ip": 0, "op": 60, "w": 100, "h": 50,
  "markers": [{"cm": "middle", "tm": 30, "dr": 0}],
  "layers": [{
    "ty": 4, "ind": 1, "ip": 0, "op": 60, "st": 0,
    "ks": {
      "p": {"a": 1, "k": [
        {"t": 0, "s": [10, 25], "o": {"x": [0], "y": [0]}, "i": {"x": [1], "y": [1]}},
        {"t": 60, "s": [90, 25]}
      ]},
      "a": {"a": 0, "k": [0, 0]}, "s": {"a": 0, "k": [100, 100]}, "r": {"a": 0, "k": 0}, "o": {"a": 0, "k": 100}
    },
    "shapes": [
      {"ty": "gr", "it": [
        {"ty": "rc", "p": {"a": 0, "k": [0, 0]}, "s": {"a": 0, "k": [20, 10]}, "r": {"a": 0, "k": 0}},
        {"ty": "fl", "c": {"a": 0, "k": [1, 0, 0, 1]}, "o": {"a": 0, "k": 100}},
        {"ty": "st", "c": {"a": 0, "k": [0, 0, 1, 1]}, "o": {"a": 0, "k": 100},
         "w": {"a": 0, "k": 2}, "lc": 2, "lj": 2},
        {"ty": "tr", "p": {"a": 0, "k": [0, 0]}, "a": {"a": 0, "k": [0, 0]},
         "s": {"a": 0, "k": [100, 100]}, "r": {"a": 0, "k": 0}, "o": {"a": 0, "k": 100}}
      ]}
    ]
  }]
}"#;

fn record(source: &LottieVisualSource, progress: f64, destination: Rect) -> DrawingLog {
    // The geometry of the shapes is created through the platform render interface.
    let (scope, _render_interface) = MockPlatformRenderInterface::install();
    let log = DrawingLog::new();
    let mut platform_impl = MockDrawingContextImpl::new(log.clone());
    let mut core = PlatformDrawingContext::borrowed(&mut platform_impl);
    let mut context = DrawingContext::new(&mut core);
    source.draw_frame(&mut context, progress, destination);
    context.dispose();
    scope.dispose();
    log
}

fn group_translation(nodes: &[Node]) -> (f64, f64) {
    match &nodes[0] {
        Node::Group { transform, .. } => (transform.m31, transform.m32),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_document_has_its_size_duration_and_markers() {
    let source = LottieVisualSource::from_json(MOVING_RECT).unwrap();
    assert_eq!(source.size(), Size::new(100.0, 50.0));
    assert_eq!(source.duration(), Duration::from_secs(2));
    assert_eq!(source.frame_rate(), 30.0);
    assert_eq!(source.markers(), vec![("middle".to_string(), 0.5)]);
    assert_eq!(source.lottie_markers()[0].start_frame, 30.0);
}

#[test]
fn keyframes_move_the_layer_over_its_frames() {
    let composition = Composition::parse(MOVING_RECT).unwrap();
    assert_eq!(
        group_translation(&evaluate(&composition, 0.0)),
        (10.0, 25.0)
    );
    assert_eq!(
        group_translation(&evaluate(&composition, 30.0)),
        (50.0, 25.0)
    );
    assert_eq!(
        group_translation(&evaluate(&composition, 60.0 - 1e-9))
            .0
            .round(),
        90.0
    );
}

#[test]
fn a_fill_and_a_stroke_paint_the_geometry_before_them_with_the_first_on_top() {
    let composition = Composition::parse(MOVING_RECT).unwrap();
    let nodes = evaluate(&composition, 0.0);
    let Node::Group { children, .. } = &nodes[0] else {
        panic!()
    };
    let Node::Group { children, .. } = &children[0] else {
        panic!("{children:?}")
    };
    // The stroke is listed after the fill, so it draws first and the fill draws over it.
    assert!(matches!(children[0], Node::Stroke { .. }), "{children:?}");
    let Node::Fill { paths, paint, .. } = &children[1] else {
        panic!("{children:?}")
    };
    assert_eq!(
        paint,
        &Paint::Solid {
            color: [1.0, 0.0, 0.0, 1.0],
            opacity: 1.0
        }
    );
    assert_eq!(paths[0].segments[0], Segment::Move([10.0, -5.0]));
}

#[test]
fn a_frame_is_drawn_as_geometry_under_the_placement_and_pops_its_states() {
    let source = LottieVisualSource::from_json(MOVING_RECT).unwrap();
    let log = record(&source, 0.5, Rect::new(0.0, 0.0, 200.0, 100.0));
    let entries = log.entries();
    assert_eq!(
        log.count("DrawGeometry"),
        2,
        "the stroke and the fill: {entries:?}"
    );
    assert_eq!(log.count("DrawBitmap"), 0, "{entries:?}");
    assert_eq!(log.count("PushClip"), log.count("PopClip"), "{entries:?}");
    assert_eq!(source.paint_count(0.5), 2);
}

#[test]
fn layers_outside_their_frames_and_hidden_layers_draw_nothing() {
    let late = MOVING_RECT.replace(
        r#""ip": 0, "op": 60, "st": 0"#,
        r#""ip": 30, "op": 60, "st": 0"#,
    );
    let source = LottieVisualSource::from_json(&late).unwrap();
    assert_eq!(source.paint_count(0.25), 0);
    assert_eq!(source.paint_count(0.75), 2);
    let hidden = MOVING_RECT.replace(r#""ty": 4, "ind": 1"#, r#""ty": 4, "ind": 1, "hd": true"#);
    assert_eq!(
        LottieVisualSource::from_json(&hidden)
            .unwrap()
            .paint_count(0.5),
        0
    );
}

#[test]
fn trim_paths_shorten_the_geometry_of_a_stroke() {
    let trimmed = MOVING_RECT.replace(
        r#"{"ty": "fl", "#,
        r#"{"ty": "tm", "s": {"a": 0, "k": 0}, "e": {"a": 0, "k": 50}, "o": {"a": 0, "k": 0}, "m": 1}, {"ty": "fl", "#,
    );
    let composition = Composition::parse(&trimmed).unwrap();
    let nodes = evaluate(&composition, 0.0);
    let Node::Group { children, .. } = &nodes[0] else {
        panic!()
    };
    let Node::Group { children, .. } = &children[0] else {
        panic!()
    };
    let Node::Stroke { paths, .. } = &children[0] else {
        panic!("{children:?}")
    };
    // Half of the 60-unit outline of the 20 by 10 rectangle, as line segments.
    let length: f64 = paths[0]
        .segments
        .windows(2)
        .filter_map(|w| match (w[0], w[1]) {
            (Segment::Move(a) | Segment::Line(a), Segment::Line(b)) => {
                Some(((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt())
            }
            _ => None,
        })
        .sum();
    assert!((length - 30.0).abs() < 1e-6, "{length}");
}

#[test]
fn precompositions_masks_and_solids_are_evaluated() {
    let document = r##"{
      "fr": 25, "ip": 0, "op": 50, "w": 64, "h": 64,
      "assets": [{"id": "comp_0", "layers": [
        {"ty": 1, "ind": 1, "ip": 0, "op": 50, "sc": "#00ff00", "sw": 32, "sh": 32,
         "ks": {"o": {"a": 0, "k": 100}}}
      ]}],
      "layers": [
        {"ty": 0, "ind": 1, "refId": "comp_0", "ip": 0, "op": 50, "w": 64, "h": 64,
         "ks": {"o": {"a": 0, "k": 50}},
         "hasMask": true,
         "masksProperties": [{"mode": "a", "inv": false, "o": {"a": 0, "k": 100},
           "pt": {"a": 0, "k": {"c": true, "v": [[0,0],[16,0],[16,16],[0,16]],
             "i": [[0,0],[0,0],[0,0],[0,0]], "o": [[0,0],[0,0],[0,0],[0,0]]}}}]}
      ]
    }"##;
    let composition = Composition::parse(document).unwrap();
    let nodes = evaluate(&composition, 10.0);
    let Node::Group {
        opacity,
        clips,
        children,
        ..
    } = &nodes[0]
    else {
        panic!("{nodes:?}")
    };
    assert_eq!(*opacity, 0.5);
    // The mask and the bounds of the precomposition.
    assert_eq!(clips.len(), 2);
    let Node::Group { children, .. } = &children[0] else {
        panic!("{children:?}")
    };
    assert!(
        matches!(&children[0], Node::Fill { paint: Paint::Solid { color, .. }, .. } if *color == [0.0, 1.0, 0.0, 1.0])
    );
}

#[test]
fn malformed_documents_fail_without_a_panic() {
    for text in [
        "",
        "[]",
        "{}",
        r#"{"w": 10, "h": 10, "fr": 30, "ip": 0, "op": 0}"#,
        r#"{"w": 10, "h": 10, "fr": 0, "ip": 0, "op": 10}"#,
        concat!(
            r#"{"w": 10, "h": 10, "fr": 30, "ip": 0, "op": 10,"#,
            r#" "layers": [{"ty": 4, "shapes": [{"ty": "fl", "c": {"a": 1, "k": 5}}]}]}"#
        ),
        "{\"w\": 10",
    ] {
        let source = LottieVisualSource::new();
        assert!(source.set_json(text).is_err(), "{text}");
        assert!(!source.is_loaded());
        assert!(source.error().is_some());
        assert_eq!(source.size(), Size::default());
    }
}

#[test]
fn a_failed_load_raises_the_invalidated_event_and_keeps_its_error() {
    use std::cell::Cell;
    use std::rc::Rc;
    let source = LottieVisualSource::from_json(MOVING_RECT).unwrap();
    let raised = Rc::new(Cell::new(0));
    let counter = raised.clone();
    let token = source.animated_visual_invalidated(Rc::new(move || counter.set(counter.get() + 1)));
    assert!(source.set_json("{").is_err());
    assert_eq!(raised.get(), 1);
    assert!(source.set_json(MOVING_RECT).is_ok());
    assert_eq!(raised.get(), 2);
    source.remove_animated_visual_invalidated(token);
    let _ = source.set_json("{");
    assert_eq!(raised.get(), 2);
}

#[test]
fn the_player_plays_pauses_resumes_seeks_and_stops() {
    use ferroui_controls::testing::{TestServices, UnitTestApplication};
    let _app = UnitTestApplication::start(TestServices::styled_window());
    register_types();
    let player = AnimatedVisualPlayer::new();
    player.set_auto_play(false);
    let source: std::rc::Rc<dyn IAnimatedVisualSource> =
        LottieVisualSource::from_json(MOVING_RECT).unwrap();
    player.set_source(Some(source));
    assert_eq!(player.duration(), Duration::from_secs(2));
    assert!(!player.is_playing());
    let play = player.play_async(0.25, 0.75, false);
    assert!(player.is_playing());
    assert!(player.progress() >= 0.25);
    player.pause();
    assert!(player.is_paused());
    let paused = player.progress();
    assert_eq!(player.progress(), paused);
    player.resume();
    assert!(!player.is_paused());
    // SetProgress shows the frame and ends the play (WinUI).
    player.set_progress(0.6);
    assert_eq!(player.progress(), 0.6);
    assert!(!player.is_playing());
    assert!(play.is_completed(), "setting the progress ends the play");
    // Stop shows the start of the play and ends it.
    let play = player.play_async(0.25, 0.75, false);
    player.stop();
    assert!(!player.is_playing());
    assert_eq!(player.progress(), 0.25);
    assert!(play.is_completed(), "stopping ends the play");
    // A new play ends the one before it.
    let first = player.play_async(0.0, 1.0, true);
    let second = player.play_async(0.0, 1.0, true);
    assert!(first.is_completed() && !second.is_completed());
}

#[test]
fn a_document_is_compiled_once_into_composition_visuals() {
    let fixture = crate::visual_tests::Fixture::new();
    let source = LottieVisualSource::from_json(MOVING_RECT).unwrap();
    let visual = source.try_create_animated_visual(fixture.compositor()).expect("a compiled visual");
    assert_eq!(visual.size(), Size::new(100.0, 50.0));
    assert_eq!(visual.duration(), Duration::from_secs(2));
    // The root, the segment, the layer and its group, and the shape visuals of the fill and the
    // stroke: built once, the move is an animation of the layer's offset.
    let root = visual.root_visual();
    assert!(crate::visual_tests::count_visuals(&root) >= 5, "{}", crate::visual_tests::count_visuals(&root));
    fixture.services.run_jobs();
    // A source that failed to load has no visual.
    let broken = LottieVisualSource::new();
    let _ = broken.set_json("{");
    assert!(broken.try_create_animated_visual(fixture.compositor()).is_none());
}
