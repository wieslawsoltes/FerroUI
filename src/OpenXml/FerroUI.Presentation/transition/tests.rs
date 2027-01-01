use super::*;
use ferroui_openxml::{compatibility, schema};

fn strings(element: &Element) -> String {
    element.to_xml()
}

#[test]
fn every_kind_is_valid_and_comes_back() {
    for kind in TransitionKind::all().iter().flatten() {
        let transition = Transition { after: Some(3_000.0), on_click: false, ..Transition::new(*kind) };
        let element = transition.write().unwrap();
        let back = Transition::read(&Element::parse(&strings(&element)).unwrap());
        assert_eq!(back, transition, "{}", strings(&element));
        let all = match element.is(Ns::MC, "AlternateContent") {
            true => element.elements().filter_map(|choice| choice.elements().next()).collect(),
            false => vec![&element],
        };
        for element in all {
            let mut issues = schema::validate(element, 10);
            // The schema is older than the morph.
            issues.retain(|issue| !issue.message.contains("p159:morph"));
            assert!(issues.is_empty(), "{kind:?} {issues:?}\n{}", strings(element));
        }
    }
}

#[test]
fn older_applications_get_a_fade() {
    let element = Transition::new(TransitionKind::Honeycomb).write().unwrap();
    let fallback = compatibility::fallback(&element).unwrap().elements().next().unwrap();
    assert!(fallback.child(Ns::P, "fade").is_some());
    assert_eq!(Transition::read(fallback).kind, TransitionKind::Fade { through_black: false });
}

#[test]
fn what_a_file_leaves_out_is_the_default() {
    let read = |content: &str| {
        let text = format!(
            r#"<p:transition xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" {content}</p:transition>"#
        );
        Transition::read(&Element::parse(&text).unwrap())
    };
    // A wipe comes from the right, and everything moves to the left.
    assert_eq!(read("><p:wipe/>").kind, TransitionKind::Reveal(Reveal::Wipe(Side::Right)));
    assert_eq!(read("><p:push/>").kind, TransitionKind::Push(Side::Left));
    assert_eq!(read(">").kind, TransitionKind::None);
    assert_eq!(read(r#"spd="slow"><p:fade/>"#).duration, 2_000.0);
    assert!(Transition::default().write().is_none());
    // A kind of the future fades.
    assert_eq!(read("><p:something/>").kind, TransitionKind::Fade { through_black: false });
}

#[test]
fn sounds_are_kept() {
    let sound = TransitionSound::Play { relationship: "rId4".into(), name: "chime.wav".into(), is_looped: true };
    for sound in [sound, TransitionSound::Stop] {
        let kind = TransitionKind::Fade { through_black: true };
        let transition = Transition { sound: Some(sound), ..Transition::new(kind) };
        let element = transition.write().unwrap();
        assert_eq!(Transition::read(&Element::parse(&strings(&element)).unwrap()), transition);
    }
}

#[test]
fn a_random_transition_is_one_that_is_seen() {
    for number in 0..200 {
        let kind = TransitionKind::Random.chosen(number);
        assert!(!matches!(kind, TransitionKind::Random | TransitionKind::None));
        assert_eq!(kind.chosen(number + 1), kind);
    }
}
