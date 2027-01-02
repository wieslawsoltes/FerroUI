use super::*;
use crate::reveal::{Reveal, Side};
use ferroui_drawingml::color::DrawingColor;
use ferroui_geometry::Point;
use ferroui_openxml::schema;

/// Shape 2 has a text of two paragraphs.
struct Texts;

impl ShapeTexts for Texts {
    fn has_text(&self, shape: u32) -> bool {
        shape == 2
    }

    fn split(&self, target: &Target, by_letter: bool) -> Vec<Target> {
        let shape = target.shape().unwrap();
        let ends: &[(u32, u32)] = if by_letter { &[(0, 1), (1, 2), (3, 4), (4, 5)] } else { &[(0, 2), (3, 5)] };
        ends.iter().map(|(start, end)| Target::Characters(shape, *start, *end)).collect()
    }
}

const SHAPE: Target = Target::Shape(2);

fn base(_: &Target) -> Base {
    Base { center: Point::new(0.5, 0.4), width: 0.2, height: 0.1, rotation: 0.0 }
}

fn effect(class: EffectClass, name: &str, trigger: Trigger) -> Effect {
    let preset = Preset::all().iter().find(|preset| preset.class == class && preset.name == name).unwrap();
    preset.build(&SHAPE, None, trigger)
}

fn state(effects: &[Effect], elapsed: &[f64]) -> State {
    let timeline = Timeline::new(effects, Some(&Texts));
    timeline.at(Moment { elapsed }, &base).get(&SHAPE).cloned().unwrap_or_default()
}

fn round_trip(timing: &Timing) -> Timing {
    let element = timing.write(&Texts).unwrap();
    let issues = schema::validate(&element, 10);
    assert!(issues.is_empty(), "{issues:?}\n{}", element.to_xml());
    Timing::read(&Element::parse(&element.to_xml()).unwrap())
}

#[test]
fn every_preset_is_valid_and_comes_back() {
    for preset in Preset::all() {
        for option in preset.options {
            let effect = preset.build(&SHAPE, Some(*option), Trigger::Click);
            assert!(!effect.behaviors.is_empty(), "{}", preset.name);
            let timing = Timing { effects: vec![effect.clone()], ..Timing::default() };
            let read = round_trip(&timing);
            let [back] = &read.effects[..] else { panic!("{}", preset.name) };
            assert_eq!((back.class, back.preset, back.subtype), (preset.class, preset.id, option.subtype()));
            assert_eq!(back.behaviors.len(), effect.behaviors.len());
            for (one, two) in back.behaviors.iter().zip(effect.behaviors.iter()) {
                assert_eq!((&one.kind, one.delay, one.duration), (&two.kind, two.delay, two.duration));
                assert_ne!(one.kind, BehaviorKind::Other, "{}", preset.name);
            }
            assert!(std::ptr::eq(Preset::of(back).unwrap(), preset), "{}", preset.name);
        }
    }
}

#[test]
fn entrances_come_to_rest_and_exits_leave() {
    for preset in Preset::all() {
        for option in preset.options {
            let effects = [preset.build(&SHAPE, Some(*option), Trigger::Click)];
            let (before, after) = (state(&effects, &[]), state(&effects, &[f64::INFINITY]));
            let name = format!("{:?} {} {option:?}", preset.class, preset.name);
            match preset.class {
                // This one is seen for a moment only.
                EffectClass::Entrance if preset.name == "Flash Once" => {
                    assert!(before.is_gone() && !state(&effects, &[500.0]).is_gone() && after.is_gone(), "{name}");
                }
                EffectClass::Entrance => {
                    assert!(before.is_gone(), "{name}");
                    assert!(after.is_visible && after.reveal.is_none() && after.opacity == 1.0, "{name}: {after:?}");
                    assert!(after.offset.x.abs() + after.offset.y.abs() < 1e-9, "{name}: {after:?}");
                    assert!((after.scale.0 - 1.0).abs() + (after.scale.1 - 1.0).abs() < 1e-9, "{name}: {after:?}");
                    assert!(after.rotation.abs() < 1e-9, "{name}: {after:?}");
                }
                EffectClass::Exit => {
                    assert!(!before.is_gone(), "{name}");
                    assert!(after.is_gone(), "{name}: {after:?}");
                }
                _ => {
                    assert!(before.is_plain(), "{name}");
                    assert!(!after.is_gone(), "{name}: {after:?}");
                }
            }
        }
    }
}

#[test]
fn shapes_move_between_their_places() {
    let fly = [effect(EffectClass::Entrance, "Fly In", Trigger::Click)];
    // From below the slide: the middle starts at 1 + half of the height.
    assert!((state(&fly, &[0.0]).offset.y - (1.05 - 0.4)).abs() < 1e-9);
    assert!((state(&fly, &[250.0]).offset.y - 0.325).abs() < 1e-9);

    let spin = [effect(EffectClass::Emphasis, "Spin", Trigger::Click)];
    assert!((state(&spin, &[500.0]).rotation - 90.0).abs() < 1e-9);

    let wipe = Preset::find(EffectClass::Entrance, 22).unwrap();
    let wipe = [wipe.build(&SHAPE, Some(EffectOption::From(Side::Left)), Trigger::Click)];
    assert_eq!(state(&wipe, &[250.0]).reveal, Some((Reveal::Wipe(Side::Left), 0.5)));

    let right = [effect(EffectClass::Path, "Right", Trigger::Click)];
    assert!((state(&right, &[f64::INFINITY]).offset.x - 0.25).abs() < 1e-9);
    assert!((state(&right, &[1_000.0]).offset.x - 0.125).abs() < 1e-9);
    // It gets going slowly.
    assert!(state(&right, &[200.0]).offset.x < 0.025);

    let grow = [effect(EffectClass::Emphasis, "Grow/Shrink", Trigger::Click)];
    assert!((state(&grow, &[1_000.0]).scale.0 - 1.25).abs() < 1e-9);
}

#[test]
fn effects_start_one_after_the_other() {
    let mut effects = vec![
        effect(EffectClass::Entrance, "Fade", Trigger::After),
        effect(EffectClass::Emphasis, "Spin", Trigger::With),
        effect(EffectClass::Emphasis, "Spin", Trigger::After),
        effect(EffectClass::Exit, "Fade", Trigger::Click),
    ];
    effects[1].delay = 100.0;
    effects[2].delay = 50.0;
    let timeline = Timeline::new(&effects, None);
    assert_eq!(timeline.steps.len(), 2);
    assert!(!timeline.steps[0].starts_with_click && timeline.steps[1].starts_with_click);
    let starts: Vec<f64> = timeline.steps[0].effects.iter().map(|scheduled| scheduled.start).collect();
    assert_eq!(starts, [0.0, 100.0, 2_150.0]);
    assert_eq!(timeline.steps[0].duration, 4_150.0);
    assert!(timeline.is_running(0, 4_000.0) && !timeline.is_running(0, 4_150.0));

    let read = round_trip(&Timing { effects: effects.clone(), ..Timing::default() });
    let order: Vec<_> = read.effects.iter().map(|effect| (effect.trigger, effect.delay, effect.preset)).collect();
    let expected: Vec<_> = effects.iter().map(|effect| (effect.trigger, effect.delay, effect.preset)).collect();
    assert_eq!(order, expected);
    assert_eq!(read, round_trip(&read));
}

#[test]
fn repeated_effects_and_their_durations() {
    let mut spin = effect(EffectClass::Emphasis, "Spin", Trigger::Click);
    spin.set_duration(1_000.0);
    spin.repeat = Repeat::Times(3.0);
    assert_eq!(spin.whole_duration(1), Some(3_000.0));
    assert!((state(&[spin.clone()], &[1_250.0]).rotation - 90.0).abs() < 1e-9);
    spin.auto_reverse = true;
    assert!((state(&[spin.clone()], &[1_750.0]).rotation - 90.0).abs() < 1e-9);
    assert!(state(&[spin.clone()], &[f64::INFINITY]).rotation.abs() < 1e-9);
    spin.repeat = Repeat::Forever;
    assert_eq!(spin.whole_duration(1), None);
    let back = round_trip(&Timing { effects: vec![spin.clone()], ..Timing::default() });
    assert_eq!(back.effects[0].repeat, Repeat::Forever);
    assert!(back.effects[0].auto_reverse);
    assert_eq!(back.effects[0].duration(), 1_000.0);
}

#[test]
fn text_comes_word_by_word_and_by_paragraph() {
    let mut fade = effect(EffectClass::Entrance, "Fade", Trigger::Click);
    fade.iterate = Some(Iterate { by_letter: false, interval: 0.1, is_relative: true, is_backward: false });
    let timeline = Timeline::new(std::slice::from_ref(&fade), Some(&Texts));
    let parts: Vec<_> = timeline.steps[0].effects.iter().map(|part| (part.effect.target.clone(), part.start)).collect();
    assert_eq!(parts, [(Target::Characters(2, 0, 2), 0.0), (Target::Characters(2, 3, 5), 50.0)]);
    let back = round_trip(&Timing { effects: vec![fade.clone()], ..Timing::default() });
    assert_eq!(back.effects.len(), 1);
    assert_eq!(back.effects[0].iterate, fade.iterate);

    fade.iterate = None;
    let effects = fade.by_paragraph(&[Some(0), None, Some(1), Some(0)], 1, false);
    let found: Vec<_> = effects.iter().map(|effect| (effect.target.clone(), effect.trigger)).collect();
    let paragraph = |index| Target::Paragraphs(2, index, index);
    let expected = [(paragraph(0), Trigger::Click), (paragraph(2), Trigger::With), (paragraph(3), Trigger::Click)];
    assert_eq!(found, expected);
    let timing = Timing { effects, ..Timing::default() };
    let element = timing.write(&Texts).unwrap();
    let build = element.child_local("bldLst").unwrap().elements().next().unwrap();
    assert_eq!((build.attr("spid"), build.attr("build")), (Some("2"), Some("p")));
    assert_eq!(round_trip(&timing).effects.len(), 3);
}

#[test]
fn clicks_on_shapes_and_media_are_kept() {
    let mut timing = Timing {
        effects: vec![Effect::media(7, MediaCommand::Play, Trigger::After)],
        interactions: vec![
            Interaction::click(5, vec![effect(EffectClass::Entrance, "Zoom", Trigger::Click)]),
            Interaction {
                bookmark: Some("Bookmark 1".to_owned()),
                ..Interaction::click(7, vec![effect(EffectClass::Emphasis, "Spin", Trigger::Click)])
            },
        ],
        media: vec![MediaNode { slides: 3, repeat: Repeat::Forever, ..MediaNode::new(7, true) }],
        ..Timing::default()
    };
    let back = round_trip(&timing);
    assert_eq!(back.interactions[0].shape, 5);
    assert_eq!(back.interactions[0].effects.len(), 1);
    assert_eq!(back.interactions[0].bookmark, None);
    let bookmark = &back.interactions[1];
    assert_eq!((bookmark.shape, bookmark.bookmark.as_deref()), (7, Some("Bookmark 1")));
    assert_eq!(back.effects[0].class, EffectClass::Media);
    let media = &back.media[0];
    assert_eq!((media.shape, media.is_video, media.slides, media.repeat), (7, true, 3, Repeat::Forever));

    timing.map_shapes(&|id| id + 10);
    assert_eq!(timing.media[0].shape, 17);
    assert_eq!(timing.interactions[0].shape, 15);
    assert_eq!(timing.interactions[0].effects[0].behaviors[0].target, Target::Shape(12));
    timing.retain_shapes(&|id| id != 12);
    assert!(timing.interactions.is_empty());
    assert_eq!(timing.effects.len(), 1);
    timing.retain_shapes(&|_| false);
    assert!(timing.is_empty() && timing.write(&Texts).is_none());
}

#[test]
fn what_follows_an_effect() {
    let hide = r#"<p:set xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cBhvr><p:cTn dur="1"
        fill="hold" display="0" masterRel="nextClick" afterEffect="1"/><p:tgtEl><p:spTgt spid="2"/></p:tgtEl>
        <p:attrNameLst><p:attrName>style.visibility</p:attrName></p:attrNameLst></p:cBhvr>
        <p:to><p:strVal val="hidden"/></p:to></p:set>"#;
    let mut first = effect(EffectClass::Entrance, "Fade", Trigger::Click);
    first.afterwards = Behavior::read(&Element::parse(hide).unwrap()).into_iter().collect();
    let other = first.with_target(Target::Shape(9));
    let effects = [first, other];
    assert!(!state(&effects, &[f64::INFINITY]).is_gone());
    assert!(state(&effects, &[f64::INFINITY, 1.0]).is_gone());
}

#[test]
fn motion_paths_of_all_kinds() {
    let path = |path: &str| {
        let effects = [Effect::along_path(&SHAPE, path, Trigger::Click)];
        let state = state(&effects, &[f64::INFINITY]);
        (state.offset.x, state.offset.y)
    };
    let close = |(x, y): (f64, f64), (to_x, to_y): (f64, f64)| {
        assert!((x - to_x).abs() < 1e-9 && (y - to_y).abs() < 1e-9, "{x} {y}");
    };
    close(path("M 0 0 L 0.25 0.5 E"), (0.25, 0.5));
    close(path("M0,0L.25-.5"), (0.25, -0.5));
    close(path("m 0 0 l 0.1 0.1 l 1e-1 -2.0E-1 E"), (0.2, -0.1));
    close(path("M 0 0 C 0.1 0 0.2 0.1 0.2 0.2 L 0.4 0.2 Z"), (0.0, 0.0));
    close(path("nonsense"), (0.0, 0.0));
    close(path("M 0 0 L"), (0.0, 0.0));
}

#[test]
fn charts_and_diagrams_come_part_by_part() {
    let preset = Preset::all().iter().find(|preset| preset.class == EffectClass::Entrance).unwrap();
    let whole = preset.build(&Target::Shape(4), None, Trigger::Click);
    for (build, count) in [
        (ChartBuild::AsOne, 1),
        (ChartBuild::BySeries, 3),
        (ChartBuild::ByCategory, 4),
        (ChartBuild::ByPointInSeries, 7),
        (ChartBuild::ByPointInCategory, 7),
    ] {
        let effects = whole.by_chart_part(build, 2, 3, true);
        assert_eq!(effects.len(), count, "{build:?}");
        let timing = Timing { effects, ..Timing::default() };
        let targets = |timing: &Timing| timing.all().map(|effect| effect.target.clone()).collect::<Vec<_>>();
        assert_eq!(targets(&round_trip(&timing)), targets(&timing));
    }
    let points = ["{1}".into(), "{2}".into()];
    let timing = Timing { effects: whole.by_diagram_shape(&points), ..Timing::default() };
    assert_eq!(round_trip(&timing).effects[1].target, Target::Diagram(4, "{2}".into()));
}

#[test]
fn what_happens_after_an_effect_comes_back() {
    let mut fade = effect(EffectClass::Entrance, "Fade", Trigger::Click);
    assert_eq!(fade.after_animation(), AfterAnimation::Nothing);
    let sound =
        |name: &str| TransitionSound::Play { relationship: "rId3".to_owned(), name: name.to_owned(), is_looped: false };
    for after in [
        AfterAnimation::Color(DrawingColor::rgb(0x99_9999)),
        AfterAnimation::HideAtClick,
        AfterAnimation::Hide,
        AfterAnimation::Nothing,
    ] {
        fade.set_after_animation(&after);
        for sound in [None, Some(TransitionSound::Stop), Some(sound("chime.wav"))] {
            fade.sound = sound.clone();
            let next = effect(EffectClass::Entrance, "Wipe", Trigger::Click);
            let timing = Timing { effects: vec![fade.clone(), next], ..Timing::default() };
            let element = timing.write(&Texts).unwrap();
            // What is beside an effect starts with the node of the effect.
            let mut nodes = Vec::new();
            element.visit(&mut |element| {
                if element.local == "cTn" && element.attr("presetID").is_some() {
                    nodes.extend(element.attr("id").map(str::to_owned));
                }
                if element.local == "subTnLst" {
                    element.visit(&mut |element| {
                        if element.local == "tn" {
                            assert_eq!(element.attr("val"), nodes.last().map(String::as_str));
                        }
                    });
                }
            });
            let back = round_trip(&timing);
            assert_eq!((back.effects[0].after_animation(), &back.effects[0].sound), (after.clone(), &sound));
            assert_eq!(back.effects[1].after_animation(), AfterAnimation::Nothing);
        }
    }
}

#[test]
fn a_shape_is_dimmed_or_hidden_after_its_effect() {
    let state_after = |after: AfterAnimation, elapsed: &[f64]| {
        let mut fade = effect(EffectClass::Entrance, "Fade", Trigger::Click);
        fade.set_after_animation(&after);
        let next = Preset::find(EffectClass::Entrance, 1).unwrap().build(&Target::Shape(3), None, Trigger::Click);
        state(&[fade, next], elapsed)
    };
    let gray = AfterAnimation::Color(DrawingColor::rgb(0x99_9999));
    assert!(!state_after(gray.clone(), &[10_000.0]).is_recolored());
    assert!(state_after(gray, &[10_000.0, 10.0]).is_recolored());
    assert!(state_after(AfterAnimation::Hide, &[10_000.0]).is_gone());
    assert!(!state_after(AfterAnimation::HideAtClick, &[10_000.0]).is_gone());
    assert!(state_after(AfterAnimation::HideAtClick, &[10_000.0, 10.0]).is_gone());
}

#[test]
fn sounds_of_effects_lead_to_other_parts_when_slides_are_copied() {
    let mut timing =
        Timing { effects: vec![effect(EffectClass::Entrance, "Fade", Trigger::Click)], ..Timing::default() };
    timing.effects[0].sound =
        Some(TransitionSound::Play { relationship: "rId3".to_owned(), name: "a.wav".to_owned(), is_looped: false });
    timing.map_sounds(&mut |id| (id == "rId3").then(|| "rId8".to_owned()));
    assert!(
        matches!(&timing.effects[0].sound, Some(TransitionSound::Play { relationship, .. }) if relationship == "rId8")
    );
    timing.map_sounds(&mut |_| None);
    assert_eq!(timing.effects[0].sound, None);
}

#[test]
fn an_effect_bounces_at_its_end() {
    let mut fly = effect(EffectClass::Entrance, "Fly In", Trigger::Click);
    fly.deceleration = 0.3;
    assert!(fly.can_bounce());
    fly.set_bounce(0.5);
    assert_eq!((fly.bounce(), fly.deceleration), (0.5, 0.0));
    let duration = fly.duration();
    let at = |effects: &[Effect], part: f64| state(effects, &[duration * part]).offset;
    let flies = [fly.clone()];
    // It comes from below in the first half, goes beyond its place, and comes to rest there.
    assert!(at(&flies, 0.25).y > 0.1 && at(&flies, 0.4999).y.abs() < 0.01);
    let beyond = (50..100).map(|part| at(&flies, f64::from(part) / 100.0).y).fold(0.0, f64::min);
    assert!((-0.2..-0.005).contains(&beyond), "{beyond}");
    assert!(at(&flies, 1.0).y.abs() < 1e-9);

    let back = round_trip(&Timing { effects: vec![fly.clone()], ..Timing::default() });
    let read = &back.effects[0];
    assert_eq!((read.bounce(), read.behaviors[1].bounce, read.behaviors[0].bounce), (0.5, 0.5, 0.0));
    let xml = back.write(&Texts).unwrap().to_xml();
    assert!(xml.contains("p14:presetBounceEnd=\"50000\"") && xml.contains("p14:bounceEnd=\"50000\""), "{xml}");

    // A path goes on in its direction, and something that only fades does not bounce.
    let mut path = Effect::along_path(&SHAPE, "M 0 0 L 0.2 0 L 0.2 0.1 E", Trigger::Click);
    path.set_bounce(0.4);
    let highest = |part| state(&[path.clone()], &[2_000.0 * part]).offset;
    let beyond = (60..100).map(|part| highest(f64::from(part) / 100.0)).fold(0.0, |most, at| at.y.max(most));
    assert!((0.101..0.15).contains(&beyond), "{beyond}");
    let mut fade = effect(EffectClass::Entrance, "Fade", Trigger::Click);
    fade.set_bounce(0.5);
    assert_eq!((fade.can_bounce(), fade.bounce()), (false, 0.0));
}
