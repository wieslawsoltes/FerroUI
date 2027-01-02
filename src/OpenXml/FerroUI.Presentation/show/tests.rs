use super::*;
use crate::model::{Presentation, Shape};
use crate::render::tests::renderer;
use crate::render::ShapeLook;
use crate::timing::{Effect, EffectClass, Interaction, Preset, Trigger};
use ferroui_drawingml::color::DrawingColor;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::properties::Geometry;
use ferroui_drawingml::text::TextBody;
use ferroui_drawingml::transform::{EmuRect, Transform2D};
use ferroui_geometry::Rect;
use ferroui_openxml::units::EMU_PER_INCH;
use ferroui_openxml::{rel, schema};
use ferroui_render::{Color, Renderer};

/// Slides with a square at 1, 1 (96, 96 to 192, 192 in pixels) and its identifier.
fn slides(count: usize) -> (Presentation, u32) {
    let mut presentation = Presentation::new();
    let mut id = 0;
    for index in 0..count {
        if index > 0 {
            assert!(presentation.insert_slide(index, 0, 6));
        }
        presentation.set_layout(index, 0, 6);
        presentation.change_slide(index, |sheet| {
            sheet.shapes.clear();
            let bounds = EmuRect::new(EMU_PER_INCH, EMU_PER_INCH, EMU_PER_INCH, EMU_PER_INCH);
            let mut shape = Shape::new(Geometry::rectangle(), bounds);
            shape.properties_mut().fill = Some(Fill::Solid(DrawingColor::rgb(0)));
            id = sheet.add_shape(shape, "Square");
        });
    }
    (presentation, id)
}

fn effect(class: EffectClass, name: &str, shape: u32, trigger: Trigger) -> Effect {
    let preset = Preset::all().iter().find(|preset| preset.class == class && preset.name == name).unwrap();
    preset.build(&Target::Shape(shape), None, trigger)
}

fn set_timing(presentation: &mut Presentation, slide: usize, timing: &Timing) {
    presentation.change_slide(slide, |sheet| sheet.timing = timing.write(&*sheet).map(Arc::new));
}

fn show(presentation: Presentation) -> SlideShow {
    SlideShow::new(Arc::new(presentation), ShowSettings::default())
}

const IN_SQUARE: Point = Point { x: 144.0, y: 144.0 };

#[test]
fn clicks_start_effects_and_then_the_next_slide() {
    let (_backend, renderer) = renderer();
    let (mut presentation, id) = slides(2);
    let mut timing = Timing::default();
    for class in [EffectClass::Entrance, EffectClass::Exit] {
        timing.effects.push(effect(class, "Fade", id, Trigger::Click));
    }
    set_timing(&mut presentation, 0, &timing);
    let mut show = show(presentation);
    show.start(&renderer, 0, 0.0);
    assert_eq!(show.take_events(), [ShowEvent::Slide(0)]);
    assert_eq!((show.slide(), show.steps_left(), show.is_moving()), (Some(0), 2, false));
    let size = |show: &mut SlideShow| show.scene(&renderer).bounds();
    assert!(show.scene(&renderer).bounds().width > 1_000.0, "the background is always there");
    let hidden = show.link_at(&renderer, IN_SQUARE);
    assert_eq!(hidden, None);
    show.next(&renderer);
    assert!(show.is_moving());
    show.advance(&renderer, 250.0);
    assert!(show.is_moving());
    show.advance(&renderer, 600.0);
    assert!(!show.is_moving() && show.steps_left() == 1);
    assert!(size(&mut show).width > 0.0);
    // Back to before the effect, and on again.
    show.previous(&renderer);
    assert_eq!((show.slide(), show.steps_left()), (Some(0), 2));
    for _ in 0..3 {
        show.next(&renderer);
    }
    assert_eq!(show.slide(), Some(1));
    // Backwards a slide comes with everything that happened on it.
    show.previous(&renderer);
    assert_eq!((show.slide(), show.steps_left()), (Some(0), 0));
    show.go_on(&renderer);
    show.next(&renderer);
    assert!(show.is_over() && show.slide().is_none() && show.scene(&renderer).is_empty());
    show.take_events();
    show.next(&renderer);
    assert_eq!(show.take_events(), [ShowEvent::Ended]);
}

#[test]
fn a_show_goes_to_a_click() {
    let (_backend, renderer) = renderer();
    let (mut presentation, id) = slides(3);
    let mut timing = Timing::default();
    // The first effect starts by itself, the others wait for a click.
    for (class, trigger) in [
        (EffectClass::Entrance, Trigger::After),
        (EffectClass::Emphasis, Trigger::Click),
        (EffectClass::Exit, Trigger::Click),
    ] {
        let name = if class == EffectClass::Emphasis { "Spin" } else { "Fade" };
        timing.effects.push(effect(class, name, id, trigger));
    }
    set_timing(&mut presentation, 0, &timing);
    let mut show = show(presentation);
    assert_eq!((show.position(), show.clicks()), (0, (0, 0)), "nothing is seen yet");
    show.start(&renderer, 0, 0.0);
    show.advance(&renderer, 100.0);
    assert_eq!((show.clicks(), show.is_moving()), ((2, 0), true));
    show.next(&renderer);
    assert_eq!(show.clicks(), (2, 1));
    // What comes before the click is over, its own effect runs.
    show.go_to_click(2);
    assert_eq!((show.clicks(), show.is_moving(), show.steps_left()), ((2, 2), true, 0));
    show.advance(&renderer, 10_000.0);
    assert_eq!((show.link_at(&renderer, IN_SQUARE), show.is_moving()), (None, false));
    // Before all clicks, with the effects that start by themselves done.
    show.go_to_click(0);
    assert_eq!((show.clicks(), show.is_moving()), ((2, 0), false));
    show.go_to_click(9);
    assert_eq!(show.clicks(), (2, 2), "there are no more");

    // A slide that was seen comes back with all its effects done, another one with none.
    show.go_to_click(0);
    show.go_to(&renderer, 1);
    assert_eq!((show.position(), show.slide(), show.clicks()), (1, Some(1), (0, 0)));
    show.go_back_to(&renderer, 0);
    assert_eq!((show.position(), show.slide(), show.clicks()), (0, Some(0), (2, 2)));
    show.go_back_to(&renderer, 2);
    assert_eq!((show.position(), show.slide()), (2, Some(2)));
    show.go_back_to(&renderer, 7);
    assert_eq!(show.slide(), Some(2), "there is no such slide");
    show.next(&renderer);
    assert_eq!((show.is_over(), show.position(), show.clicks()), (true, 3, (0, 0)));
}

#[test]
fn slides_come_by_themselves() {
    let (_backend, renderer) = renderer();
    let (mut presentation, _) = slides(3);
    for slide in 0..3 {
        let fade = TransitionKind::Fade { through_black: false };
        let transition = Transition { duration: 500.0, after: Some(1_000.0), ..Transition::new(fade) };
        presentation.change_slide(slide, |sheet| transition.set_on(sheet));
    }
    presentation.change_slide(1, |sheet| sheet.set_hidden(true));
    let presentation = Arc::new(presentation);
    let settings = ShowSettings { is_looped: true, ..ShowSettings::default() };
    let mut show = SlideShow::new(Arc::clone(&presentation), settings);
    assert_eq!(show.order(), [0, 2]);
    show.start(&renderer, 0, 0.0);
    assert!(show.is_moving());
    show.advance(&renderer, 600.0);
    assert!(!show.is_moving());
    assert_eq!((show.slide(), show.time_to_next()), (Some(0), Some(900.0)));
    show.advance(&renderer, 1_500.0);
    assert_eq!(show.slide(), Some(2));
    // The transition draws both of the slides.
    show.advance(&renderer, 1_750.0);
    assert!(!show.scene(&renderer).is_empty());
    show.advance(&renderer, 2_100.0);
    show.set_paused(true);
    show.advance(&renderer, 9_000.0);
    assert_eq!((show.slide(), show.time_to_next()), (Some(2), None));
    show.set_paused(false);
    show.advance(&renderer, 10_000.0);
    assert_eq!(show.slide(), Some(0), "the show starts again");
    // A hidden slide is seen when someone asks for it.
    show.go_to(&renderer, 1);
    assert_eq!(show.slide(), Some(1));
    let settings = ShowSettings { uses_timings: false, ..ShowSettings::default() };
    let mut still = SlideShow::new(presentation, settings);
    still.start(&renderer, 1, 0.0);
    still.advance(&renderer, 90_000.0);
    assert_eq!(still.slide(), Some(1));
}

#[test]
fn a_shape_has_its_own_effects() {
    let (_backend, renderer) = renderer();
    let (mut presentation, id) = slides(2);
    let spin = effect(EffectClass::Emphasis, "Spin", id, Trigger::Click);
    let mut timing = Timing::default();
    timing.interactions.push(Interaction::click(id, vec![spin]));
    set_timing(&mut presentation, 0, &timing);
    let mut show = show(presentation);
    show.start(&renderer, 0, 0.0);
    assert_eq!(show.link_at(&renderer, IN_SQUARE), Some(LinkAction::None));
    show.click(&renderer, IN_SQUARE);
    assert_eq!(show.slide(), Some(0));
    assert!(show.is_moving());
    show.click(&renderer, Point::new(600.0, 600.0));
    assert_eq!(show.slide(), Some(1));
}

#[test]
fn links_lead_to_slides_and_addresses() {
    let (_backend, renderer) = renderer();
    let (mut presentation, id) = slides(4);
    let uri = Arc::clone(&presentation.slide(3).uri);
    let link = |sheet: &mut crate::model::Sheet, action: &LinkAction, target: Option<(&str, &str, bool)>| {
        let relationship = target.map_or(Default::default(), |(kind, target, is_external)| {
            Arc::make_mut(&mut sheet.relationships).add(kind, target, is_external)
        });
        let click = Hyperlink::new(&relationship, action.action().as_deref(), None);
        sheet.change_shape(id, |shape| shape.click = Some(click));
    };
    let to_slide = ferroui_openxml::relative_target(&presentation.slide(0).uri, &uri);
    presentation.change_slide(0, |sheet| {
        link(sheet, &LinkAction::Slide(3), Some((rel::SLIDE, &to_slide, false)));
    });
    presentation.change_slide(3, |sheet| link(sheet, &LinkAction::LastViewed, None));
    presentation.change_slide(1, |sheet| {
        let target = (rel::HYPERLINK, "https://example.com/", true);
        link(sheet, &LinkAction::Open(String::new()), Some(target));
    });
    let reopened = Presentation::open(presentation.save().unwrap()).unwrap();
    let mut show = show(reopened);
    show.start(&renderer, 0, 0.0);
    show.click(&renderer, IN_SQUARE);
    assert_eq!(show.slide(), Some(3));
    show.click(&renderer, IN_SQUARE);
    assert_eq!(show.slide(), Some(0));
    show.click(&renderer, Point::new(600.0, 600.0));
    show.take_events();
    show.click(&renderer, IN_SQUARE);
    assert_eq!(show.take_events(), [ShowEvent::Open("https://example.com/".into())]);
    assert_eq!(show.slide(), Some(1));
}

#[test]
fn settings_are_kept_and_valid() {
    let (mut presentation, _) = slides(3);
    for (kind, slides) in [
        (ShowKind::Kiosk, ShowSlides::Range(2, 3)),
        (ShowKind::Browsed, ShowSlides::Custom(0)),
        (ShowKind::Presented, ShowSlides::All),
    ] {
        let pen = DrawingColor::rgb(0x00FF00);
        let mut settings = ShowSettings::default();
        (settings.kind, settings.slides, settings.is_looped, settings.pen) = (kind, slides, true, Some(pen));
        let element = settings.write();
        assert_eq!(schema::validate(&element, 5), [], "{}", element.to_xml());
        presentation.set_show_properties(Some(element));
        let back = Presentation::open(presentation.save().unwrap()).unwrap();
        let back = ShowSettings::read(&back.show_properties().unwrap());
        assert_eq!((back.kind, back.slides, back.is_looped, &back.pen), (kind, slides, true, &settings.pen));
        // Changing what was read changes nothing else.
        assert_eq!(back.write(), settings.write());
    }
}

/// How much of a color a picture of the show has in the square of 96 pixels at a place.
fn share(backend: &Renderer, scene: &Scene, place: (u32, u32), is_it: impl Fn(&[u8; 4]) -> bool) -> f64 {
    let surface = backend.create_offscreen(1280, 720);
    surface.draw(|canvas| {
        canvas.clear(Color::from_rgb(255, 255, 255));
        scene.draw_to(canvas.raw_context());
    });
    let pixels = surface.read_pixels();
    let places = (0..96 * 96).map(|index| (place.0 + index % 96, place.1 + index / 96));
    let count = places.filter(|(x, y)| is_it(&pixels.rgba_pixel(*x, *y).unwrap())).count();
    count as f64 / (96.0 * 96.0)
}

#[test]
fn a_morph_moves_shapes_from_slide_to_slide() {
    let (backend, renderer) = renderer();
    let (mut presentation, id) = slides(2);
    for slide in 0..2 {
        presentation.change_slide(slide, |sheet| {
            sheet.change_shape(id, |shape| {
                if slide == 1 {
                    let unit = EMU_PER_INCH;
                    let bounds = EmuRect::new(5 * unit, 3 * unit, unit, unit);
                    shape.set_transform(Some(Transform2D::new(bounds)));
                }
            });
            let kind = TransitionKind::Morph(crate::transition::MorphBy::Object);
            Transition { duration: 1_000.0, ..Transition::new(kind) }.set_on(sheet);
        });
    }
    let mut show = show(presentation);
    show.start(&renderer, 0, 0.0);
    show.advance(&renderer, 1_000.0);
    show.next(&renderer);
    let dark = |pixel: &[u8; 4]| pixel[0] < 100;
    let mut at = |time: f64, place: (u32, u32)| {
        show.advance(&renderer, time);
        share(&backend, &show.scene(&renderer), place, dark)
    };
    assert!(at(1_000.0, (96, 96)) > 0.95);
    // Halfway it is in the middle between its two places, and nowhere else.
    assert!(at(1_500.0, (288, 192)) > 0.95);
    assert!(at(1_500.0, (96, 96)) < 0.01);
    assert!(at(2_000.0, (480, 288)) > 0.95);
}

#[test]
fn a_transition_is_drawn_when_its_time_goes_on() {
    let (_backend, renderer) = renderer();
    let mut presentation = slides(2).0;
    presentation.change_slide(1, |sheet| Transition::new(TransitionKind::Honeycomb).set_on(sheet));
    let mut show = show(presentation);
    show.start(&renderer, 0, 0.0);
    show.next(&renderer);
    let mut scene_at = |time: f64| {
        show.advance(&renderer, time);
        let ShowLook::Passing(scene) = show.look(&renderer) else { panic!("no transition at {time}") };
        scene
    };
    let (one, same, other) = (scene_at(100.0), scene_at(100.0), scene_at(120.0));
    assert!(Rc::ptr_eq(&one, &same));
    assert!(!Rc::ptr_eq(&one, &other));
}

#[test]
fn paragraphs_and_words_come_one_by_one() {
    let (backend, renderer) = renderer();
    let (mut presentation, id) = slides(1);
    presentation.change_slide(0, |sheet| {
        sheet.change_shape(id, |shape| {
            let bounds = EmuRect::new(EMU_PER_INCH, EMU_PER_INCH, 6 * EMU_PER_INCH, 4 * EMU_PER_INCH);
            *shape = Shape::text_box(TextBody::new("One two three\nFour five"), bounds);
            shape.id = id;
        });
    });
    let appear = effect(EffectClass::Entrance, "Appear", id, Trigger::Click);
    let text = presentation.slide(0);
    let effects = appear.by_paragraph(&[Some(0), Some(0)], 1, false);
    assert_eq!(effects.len(), 2);
    let timeline = Timeline::new(&effects, Some(&*text));
    let options = RenderOptions::default();
    let sheet = renderer.lay_out(presentation.context(&text), presentation.slide_size(), options, None);
    let ink = |steps: usize, time: f64, timeline: &Timeline| {
        let states = preview(&renderer, &sheet, timeline, steps, time);
        let scene = renderer.animated_frame(&sheet, &states).whole;
        let dark = |pixel: &[u8; 4]| pixel[0] < 128;
        [(96, 96), (192, 96)].map(|place| share(&backend, &scene, place, dark)).iter().sum::<f64>()
    };
    let (none, first, both) = (ink(0, 0.0, &timeline), ink(1, 10.0, &timeline), ink(2, 10.0, &timeline));
    assert_eq!(none, 0.0);
    assert!(first > 0.0 && both > first * 1.2, "{first} {both}");
    // Word by word: at the end all of it is there, as if nothing had happened to it.
    let mut words = effect(EffectClass::Entrance, "Fade", id, Trigger::Click);
    words.iterate =
        Some(crate::timing::Iterate { by_letter: false, interval: 0.5, is_relative: true, is_backward: false });
    let timeline = Timeline::new(&[words], Some(&*text));
    let duration = timeline.steps[0].duration;
    let whole = ink(1, duration + 1.0, &timeline);
    let half = ink(1, duration / 2.0, &timeline);
    assert!(half > 0.0 && half < whole * 0.9, "{half} {whole}");
    assert!((whole - both).abs() < both * 0.02, "{whole} {both}");
}

/// What an application draws shape by shape is what the whole slide looks like.
#[test]
fn shapes_move_without_being_drawn_again() {
    let (_backend, renderer) = renderer();
    let (mut presentation, square) = slides(2);
    let mut timing = Timing::default();
    timing.effects =
        ["Fly In", "Wipe"].map(|name| effect(EffectClass::Entrance, name, square, Trigger::Click)).to_vec();
    set_timing(&mut presentation, 0, &timing);
    let mut show = show(presentation);
    show.start_without_transition(&renderer, 0, 0.0);
    assert_eq!(show.animated_shapes().into_iter().collect::<Vec<_>>(), [square]);
    let look = |show: &mut SlideShow| {
        let ShowLook::Slide(sheet, states) = show.look(&renderer) else { panic!("there is a slide") };
        renderer.look_of(&sheet, sheet.shape(square).unwrap(), &states)
    };
    assert_eq!(look(&mut show), ShapeLook::Gone);
    // After the next click the square is there, and after two it is the next slide that comes.
    let (sheet, states) = show.look_after_next(&renderer).unwrap();
    assert_ne!(renderer.look_of(&sheet, sheet.shape(square).unwrap(), &states), ShapeLook::Gone);

    show.next(&renderer);
    show.advance(&renderer, 100.0);
    let ShapeLook::Posed { transform, opacity } = look(&mut show) else { panic!("it only moves") };
    assert!(opacity == 1.0 && (transform.m31, transform.m32) != (0.0, 0.0));
    let scene = show.scene(&renderer);
    let bounds = Rect::new(96.0, 96.0, 96.0, 96.0).transform_to_aabb(transform);
    assert!(scene.bounds().contains_rect(bounds), "{bounds:?} is not in {:?}", scene.bounds());

    show.next(&renderer);
    show.advance(&renderer, 200.0);
    let ShapeLook::Drawn(states) = look(&mut show) else { panic!("it is drawn in part") };
    let sheet = Rc::clone(show.sheet().unwrap());
    let drawn = renderer.drawn_look(&sheet, sheet.shape(square).unwrap(), &states);
    assert!(!drawn.is_empty());
    show.advance(&renderer, 10_000.0);
    let (next, _) = show.look_after_next(&renderer).unwrap();
    assert!(!Rc::ptr_eq(&next, &sheet));
}

#[test]
fn a_video_hides_until_it_plays() {
    let (_, renderer) = renderer();
    let (mut presentation, square) = slides(2);
    let mut timing = Timing::default();
    let mut video = MediaNode::new(square, true);
    video.shows_when_stopped = false;
    timing.media.push(video);
    set_timing(&mut presentation, 0, &timing);
    let mut show = show(presentation);
    show.start(&renderer, 0, 0.0);
    let is_seen = |show: &mut SlideShow| match show.look(&renderer) {
        ShowLook::Slide(_, states) => states.get(&Target::Shape(square)).is_none_or(|state| !state.is_gone()),
        _ => panic!("no slide"),
    };
    assert!(show.animated_shapes().contains(&square));
    assert!(!is_seen(&mut show));
    show.set_playing(vec![square]);
    assert!(is_seen(&mut show));
    show.set_playing(Vec::new());
    assert!(!is_seen(&mut show));
    assert!(show.media(square).is_some());
    show.next(&renderer);
    assert!(is_seen(&mut show) && show.media(square).is_none());
}

#[test]
fn a_film_goes_through_the_show_by_itself() {
    let (_backend, renderer) = renderer();
    let (mut presentation, id) = slides(3);
    let mut timing = Timing::default();
    for class in [EffectClass::Entrance, EffectClass::Exit] {
        timing.effects.push(effect(class, "Fade", id, Trigger::Click));
    }
    set_timing(&mut presentation, 0, &timing);
    presentation.change_slide(1, |sheet| sheet.set_hidden(true));
    let options = FilmOptions { slide_time: 3_000.0, frame_rate: 10.0, ..FilmOptions::default() };
    let frames = |presentation: &Presentation, options: FilmOptions| {
        let mut film = Film::new(&renderer, Arc::new(presentation.clone()), options);
        let mut frames = Vec::new();
        while let Some(frame) = film.next_frame(&renderer) {
            frames.push((frame.start, frame.duration, film.progress()));
            assert!(frames.len() < 1_000);
        }
        frames
    };
    let all = frames(&presentation, options);
    // A second before, between and after the two effects of half a second; then a slide that stays.
    let still: Vec<_> = all.iter().filter(|(_, duration, _)| *duration > 100.0).map(|it| (it.1, it.2)).collect();
    assert_eq!(still, [(1_000.0, (1, 2)), (1_000.0, (1, 2)), (1_000.0, (1, 2)), (3_000.0, (2, 2))]);
    assert_eq!(all.iter().map(|(_, duration, _)| duration).sum::<f64>(), 7_000.0);
    assert!(all.windows(2).all(|pair| pair[0].0 + pair[0].1 == pair[1].0));

    // The time that a slide says is the one of everything on it.
    let transition = Transition { after: Some(2_000.0), ..Transition::default() };
    presentation.change_slide(0, |sheet| transition.set_on(sheet));
    let all = frames(&presentation, options);
    assert_eq!(all[0].1, 2_000.0);
    let only = FilmOptions { slides: ShowSlides::Range(3, 3), ..options };
    assert_eq!(frames(&presentation, only).len(), 1);
    let without = FilmOptions { uses_timings: false, ..options };
    assert_eq!(frames(&presentation, without)[0].1, 1_000.0);
}

#[test]
fn effects_play_their_sounds_when_they_start() {
    let (_backend, renderer) = renderer();
    let (mut presentation, id) = slides(1);
    let uri = presentation.add_media(Arc::<[u8]>::from(SOUNDS[0].wave()), "wav", WAVE);
    let mut timing = Timing::default();
    for (index, trigger) in [Trigger::Click, Trigger::After].into_iter().enumerate() {
        let mut effect = effect(EffectClass::Entrance, "Fade", id, trigger);
        presentation.change_slide(0, |sheet| {
            let relationship = sheet.relate(rel::AUDIO, &uri).to_string();
            let play = TransitionSound::Play { relationship, name: "applause.wav".to_owned(), is_looped: false };
            effect.sound = Some(if index == 0 { play } else { TransitionSound::Stop });
        });
        timing.effects.push(effect);
    }
    set_timing(&mut presentation, 0, &timing);
    let mut show = show(presentation);
    show.start(&renderer, 0, 0.0);
    let sounds = |show: &mut SlideShow| {
        let events = show.take_events().into_iter();
        let sounds = events.filter(|event| matches!(event, ShowEvent::PlaySound { .. } | ShowEvent::StopSound));
        sounds.collect::<Vec<_>>()
    };
    show.advance(&renderer, 5_000.0);
    assert!(sounds(&mut show).is_empty());
    show.next(&renderer);
    show.advance(&renderer, 5_010.0);
    assert_eq!(sounds(&mut show), [ShowEvent::PlaySound { part: uri, is_looped: false }]);
    show.advance(&renderer, 10_000.0);
    assert_eq!(sounds(&mut show), [ShowEvent::StopSound]);
    show.advance(&renderer, 15_000.0);
    assert!(sounds(&mut show).is_empty());
}

#[test]
fn every_built_in_sound_is_a_short_wave() {
    for sound in &SOUNDS {
        let wave = sound.wave();
        assert!(wave.len() > 400 && wave.len() < 200_000, "{} has {} bytes", sound.name, wave.len());
        assert_eq!((&wave[..4], &wave[8..16]), (&b"RIFF"[..], &b"WAVEfmt "[..]));
        let samples: Vec<i16> =
            wave[44..].as_chunks::<2>().0.iter().map(|sample| i16::from_le_bytes(*sample)).collect();
        let loudest = samples.iter().map(|sample| sample.unsigned_abs()).max().unwrap();
        assert!((4_000..=30_000).contains(&loudest), "{}: {loudest}", sound.name);
        // It is silent at both ends.
        assert!(samples[0].abs() < 3_000 && samples[samples.len() - 1].abs() < 300, "{}", sound.name);
        assert_eq!(BuiltInSound::find(sound.name).unwrap().name, sound.name);
    }
}

#[test]
fn effects_start_at_bookmarks() {
    use crate::model::MediaBookmark;
    let (_backend, renderer) = renderer();
    let (mut presentation, square) = slides(1);
    let video = presentation.change_slide(0, |sheet| {
        let mut shape = Shape::clone(sheet.shape(square).unwrap());
        shape.set_media(true, "rId8", "rId9");
        let bookmark = |name: &str, time| MediaBookmark { name: name.to_owned(), time };
        shape.set_media_bookmarks(&[bookmark("One", 0.0), bookmark("Two", 2_000.0)]);
        sheet.add_shape(shape, "Video")
    });
    let video = video.unwrap();
    let at = |name: &str, class, effect_name| Interaction {
        bookmark: Some(name.to_owned()),
        ..Interaction::click(video, vec![effect(class, effect_name, square, Trigger::Click)])
    };
    let mut timing = Timing::default();
    let entrance = at("One", EffectClass::Entrance, "Appear");
    timing.interactions =
        vec![entrance, at("Two", EffectClass::Exit, "Disappear"), at("Gone", EffectClass::Exit, "Disappear")];
    set_timing(&mut presentation, 0, &timing);
    let mut show = show(presentation);
    show.start(&renderer, 0, 0.0);
    let is_gone = |show: &mut SlideShow| match show.look(&renderer) {
        ShowLook::Slide(_, states) => states.get(&Target::Shape(square)).is_some_and(|state| state.is_gone()),
        _ => panic!("no slide"),
    };
    assert!(is_gone(&mut show));
    assert_eq!(show.time_to_bookmark(video, 500.0), Some(1_500.0));
    assert_eq!((show.time_to_bookmark(video, 2_000.0), show.time_to_bookmark(square, 0.0)), (None, None));
    // The first picture comes a moment after the start.
    show.media_starts(video, 0.0);
    show.media_is_at(video, 40.0);
    assert!(!is_gone(&mut show));
    show.media_is_at(video, 1_900.0);
    assert!(!is_gone(&mut show));
    show.media_is_at(video, 2_010.0);
    assert!(is_gone(&mut show));
    // A player that is not exact does not start the effects again.
    let started = |show: &SlideShow| show.stage.as_ref().unwrap().reactions[1].track.started.clone();
    let before = started(&show);
    show.advance(&renderer, 5.0);
    show.media_is_at(video, 1_990.0);
    show.media_is_at(video, 2_020.0);
    assert!(before.len() == 1 && started(&show) == before);
    // It starts again, and its bookmarks do.
    show.media_is_at(video, 30.0);
    show.advance(&renderer, 10.0);
    assert!(show.take_events().iter().all(|event| !matches!(event, ShowEvent::Media { .. })));
    // A start behind a bookmark leaves that one out.
    show.media_starts(video, 2_500.0);
    show.media_is_at(video, 2_600.0);
    show.media_is_at(square, 2_600.0);
}

/// A sound of 1,000 samples a second that is as loud as `value` all the time, and quieter on the
/// right side.
fn flat(milliseconds: usize, value: i16) -> Vec<u8> {
    super::sounds::write_wave(&[value, value / 2].repeat(milliseconds), 2, 1_000)
}

/// All samples of a film, and how long it is.
fn listen(renderer: &SlideRenderer, presentation: &Presentation) -> (Vec<[i16; 2]>, f64) {
    let options = FilmOptions { slide_time: 1_000.0, frame_rate: 10.0, ..FilmOptions::default() };
    let mut film = Film::new(renderer, Arc::new(presentation.clone()), options);
    assert!(film.has_sound());
    let (mut samples, mut end) = (Vec::new(), 0.0);
    while let Some(frame) = film.next_frame(renderer) {
        samples.extend(frame.samples);
        end = frame.start + frame.duration;
        assert!(end < 60_000.0);
    }
    (samples, end)
}

#[test]
fn a_film_has_the_sounds_of_its_show() {
    let (_backend, renderer) = renderer();
    let (mut presentation, id) = slides(3);
    let uri = presentation.add_media(Arc::<[u8]>::from(flat(400, 8_000)), "wav", WAVE);
    let long = presentation.add_media(Arc::<[u8]>::from(flat(3_000, 16_000)), "wav", WAVE);
    let play = |sheet: &mut Sheet, uri: &str, is_looped| {
        let relationship = sheet.relate(rel::AUDIO, uri).to_string();
        TransitionSound::Play { relationship, name: "flat.wav".to_owned(), is_looped }
    };
    // The effect comes after a second, with a sound that the next slide does not end.
    presentation.change_slide(0, |sheet| {
        let mut appear = effect(EffectClass::Entrance, "Appear", id, Trigger::Click);
        appear.sound = Some(play(sheet, &uri, false));
        let mut timing = Timing::default();
        timing.effects.push(appear);
        sheet.timing = timing.write(&*sheet).map(Arc::new);
    });
    presentation.change_slide(1, |sheet| {
        let transition = Transition { sound: Some(play(sheet, &uri, true)), ..Transition::default() };
        transition.set_on(sheet);
    });
    presentation.change_slide(2, |sheet| {
        let transition = Transition { sound: Some(play(sheet, &long, false)), ..Transition::default() };
        transition.set_on(sheet);
    });
    let (samples, end) = listen(&renderer, &presentation);
    assert_eq!(samples.len(), (end * 44.1).round() as usize);
    let loud = |time: f64| samples[(time * 44.1) as usize].map(|value| (f64::from(value) / 1_000.0).round() as i32);
    assert_eq!((loud(250.0), loud(700.0), loud(950.0)), ([0, 0], [8, 4], [0, 0]));
    // It goes on and on, until another one is heard.
    let second = end - 2_000.0;
    assert_eq!((loud(second - 50.0), loud(second + 50.0), loud(second + 950.0)), ([0, 0], [8, 4], [8, 4]));
    assert_eq!((loud(second + 1_050.0), loud(end - 10.0)), ([16, 8], [16, 8]));
}

#[test]
fn a_film_waits_for_the_sounds_of_its_slides() {
    let (_backend, renderer) = renderer();
    let renderer = Rc::new(renderer);
    let (mut presentation, id) = slides(2);
    let uri = presentation.add_media(Arc::<[u8]>::from(flat(3_000, 16_000)), "wav", WAVE);
    presentation.change_slide(0, |sheet| {
        let relationship = sheet.relate(rel::AUDIO, &uri);
        let shape = Arc::make_mut(sheet.shapes.iter_mut().find(|shape| shape.id == id).unwrap());
        shape.set_media(false, &relationship, "");
        let cut = crate::model::MediaCut { start: 500.0, end: 500.0, fade_in: 1_000.0, fade_out: 0.0 };
        assert!(shape.set_media_cut(cut));
    });
    let mut editor = crate::edit::Editor::new(Rc::clone(&renderer), presentation);
    editor.select(crate::edit::Selection::shapes(vec![id]));
    assert!(editor.change_media_playback("Start", |playback| {
        (playback.start, playback.volume) = (crate::edit::MediaStart::Automatically, 0.5);
    }));
    let (samples, end) = listen(&renderer, editor.document());
    assert!((end - 3_000.0).abs() < 50.0, "{end}");
    let loud = |time: f64| (f64::from(samples[(time * 44.1) as usize][0]) / 1_000.0).round() as i32;
    assert_eq!((loud(500.0), loud(1_500.0), loud(1_950.0), loud(2_100.0)), (4, 8, 8, 0));
}

#[test]
fn waves_of_all_kinds_are_read() {
    let file = |kind: u16, bits: u16, data: &[u8]| {
        let align = bits / 8;
        let mut format = [kind.to_le_bytes(), 1_u16.to_le_bytes()].concat();
        format.extend(8_000_u32.to_le_bytes());
        format.extend((8_000 * u32::from(align)).to_le_bytes());
        format.extend([align.to_le_bytes(), bits.to_le_bytes()].concat());
        let chunk = |name: &[u8], data: &[u8]| [name, &(data.len() as u32).to_le_bytes(), data].concat();
        // A chunk of an odd length has a byte behind it that does not count.
        let odd = [chunk(b"LIST", &[1, 2, 3]), vec![0]].concat();
        chunk(b"RIFF", &[b"WAVE".to_vec(), odd, chunk(b"fmt ", &format), chunk(b"data", data)].concat())
    };
    let read = |kind, bits, data: &[u8]| {
        let sound = Sound::read_wave(&file(kind, bits, data)).unwrap();
        assert!(sound.rate == 8_000 && sound.samples.iter().all(|[left, right]| left == right));
        sound.samples.iter().map(|[left, _]| (f64::from(*left) * 100.0).round() as i32).collect::<Vec<_>>()
    };
    assert_eq!(read(1, 8, &[128, 192, 0]), [0, 50, -100]);
    assert_eq!(read(1, 16, &[0, 64, 0, 192]), [50, -50]);
    assert_eq!(read(1, 24, &[0, 0, 64, 0, 0, 192]), [50, -50]);
    assert_eq!(read(1, 32, &[0, 0, 0, 64]), [50]);
    assert_eq!(read(3, 32, &0.5_f32.to_le_bytes()), [50]);
    assert_eq!(read(3, 64, &(-0.5_f64).to_le_bytes()), [-50]);
    assert_eq!(read(7, 8, &[0xFF, 0x80, 0x00]), [0, 98, -98]);
    assert_eq!(read(6, 8, &[0xD5, 0xAA, 0x2A]), [0, 98, -98]);
    assert!(Sound::read_wave(&file(2, 4, &[0; 8])).is_none() && Sound::read_wave(b"RIFF").is_none());
    let whole = file(1, 16, &[0; 64]);
    for length in 0..whole.len() {
        let _ = Sound::read_wave(&whole[..length]);
    }
}
