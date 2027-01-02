//! A place where a native view below the surface shows is open under every group around it (#2672,
//! docs/porting/regions-and-overlays.md, section 5).

use super::*;
use crate::media::{Color, ImmediateDrawingContext};
use crate::rendering::composition::server::note_shows_what_is_behind;
use crate::rendering::scene_graph::ICustomDrawOperation;

const PLACE: Rect = Rect { x: 10.0, y: 5.0, width: 60.0, height: 30.0 };

/// What the host of a native view draws.
struct Place;

impl ICustomDrawOperation for Place {
    fn bounds(&self) -> Rect {
        PLACE
    }

    fn hit_test(&self, p: Point) -> bool {
        PLACE.contains(p)
    }

    fn render(&self, context: &mut ImmediateDrawingContext<'_>) {
        note_shows_what_is_behind();
        let clip = context.push_clip(PLACE);
        context.platform_impl().clear(Color::from_argb(0, 0, 0, 0));
        context.pop(clip);
    }

    fn equals(&self, other: &dyn ICustomDrawOperation) -> bool {
        std::ptr::eq(self as &dyn ICustomDrawOperation, other)
    }

    fn dispose(&self) {}

    fn place_below_surface(&self) -> Option<Rect> {
        Some(PLACE)
    }
}

#[repr(C)]
pub(super) struct ViewHost {
    base: Visual,
}

ferro_class!(ViewHost: Visual);
ferro_impl_classes!(ViewHost: FerroObjectImpl, StyledElementImpl);

#[crate::ferro_override]
impl VisualImpl for ViewHost {
    fn render(_this: &Self, context: &mut DrawingContext) {
        let place: Arc<dyn ICustomDrawOperation> = Arc::new(Place);
        context.custom(&place);
    }
}

pub(super) fn view_host() -> Ref<ViewHost> {
    let host = instantiate(ViewHost { base: Visual::construct() });
    host.set_bounds(Rect::new(20.0, 10.0, 100.0, 50.0));
    host
}

/// What a frame does where groups and places are concerned.
fn groups_and_places(s: &CompositorCanvas) -> Vec<String> {
    let is_of_group = |entry: &String| {
        ["Clear", "DrawColor", "PushOpacity", "PopOpacity", "PushClip", "PopClip", "PushEffect", "PopEffect"]
            .iter()
            .any(|name| entry.starts_with(name))
    };
    s.render_interface.log().entries().into_iter().filter(is_of_group).collect()
}

fn frame(s: &CompositorCanvas) -> Vec<String> {
    s.render_interface.log().clear();
    s.run_jobs();
    groups_and_places(s)
}

/// The entries between the clear of the frame and the end of it.
fn within_frame(s: &CompositorCanvas) -> Vec<String> {
    let entries = frame(s);
    let (first, last) = (entries.iter().position(|entry| entry == CLEARED), entries.iter().rposition(|entry| entry == "PopClip"));
    entries[first.unwrap() + 1..last.unwrap()].to_vec()
}

const CLEARED: &str = "Clear Transparent";
const TAKEN_OUT: &str = "Clear #00000000";

fn card_with_view() -> (CompositorCanvas, Ref<TestBorder>, Ref<ViewHost>) {
    let s = CompositorCanvas::new();
    let card = TestBorder::layer(100.0, 100.0, 200.0, 100.0);
    card.set_clip_to_bounds(true);
    let host = view_host();
    card.add(&host);
    s.canvas.add(&card);
    (s, card, host)
}

/// Where no group is, the place is taken out once.
#[test]
fn a_place_is_taken_out_once_without_a_group() {
    let (s, _card, _host) = card_with_view();
    let entries = within_frame(&s);
    assert_eq!(1, entries.iter().filter(|entry| *entry == TAKEN_OUT).count(), "{entries:?}");
    assert!(!entries.iter().any(|entry| entry.starts_with("DrawColor")), "{entries:?}");
}

/// A fading part lets as much of the view through below itself as it shows of its own, within its clips.
#[test]
fn a_place_is_taken_out_below_an_opacity_by_its_strength() {
    let (s, card, _host) = card_with_view();
    s.run_jobs();
    card.set_opacity(0.5);
    let entries = within_frame(&s);
    let group = entries.iter().position(|entry| entry == "PushOpacity 0.5").expect("a group");
    let below = ["PushClip 0, 0, 200, 100", "PushClip 30, 15, 60, 30", "DrawColor #80000000 DestinationOut", "PopClip", "PopClip"];
    assert_eq!(below.as_slice(), &entries[..group]);
    assert!(entries[group..].iter().any(|entry| entry == TAKEN_OUT), "the group itself: {entries:?}");
}

/// Of two groups in each other, the outer one takes out what the inner one lets through of it.
#[test]
fn a_place_is_taken_out_below_each_of_the_groups_around_it() {
    let (s, card, host) = card_with_view();
    card.set_opacity(0.5);
    host.set_opacity(0.5);
    let entries = within_frame(&s);
    let out: Vec<_> = entries.iter().filter(|entry| entry.starts_with("DrawColor") || entry.starts_with("PushOpacity")).collect();
    // A quarter of the picture is to be the view. Three quarters of what is below come through the
    // group: a third of that is taken out.
    assert_eq!(["DrawColor #55000000 DestinationOut", "PushOpacity 0.5", "DrawColor #80000000 DestinationOut", "PushOpacity 0.5"].as_slice(), out);
}

/// Nothing is known of how a mask cuts the view: below it, all of the place is taken out.
#[test]
fn a_place_is_taken_out_below_a_mask() {
    let (s, card, _host) = card_with_view();
    s.render_interface.log().clear();
    card.set_opacity_mask(Some(Brushes::black()));
    s.run_jobs();
    let entries = s.render_interface.log().entries();
    let mask = entries.iter().position(|entry| entry.starts_with("PushOpacityMask")).expect("a mask");
    assert!(entries[..mask].iter().any(|entry| entry == TAKEN_OUT), "{entries:?}");
    assert!(entries[mask..].iter().any(|entry| entry == TAKEN_OUT), "{entries:?}");
}

/// A group beside the view has nothing to do with it.
#[test]
fn a_group_without_a_place_takes_nothing_out() {
    let (s, _card, _host) = card_with_view();
    let beside = TestBorder::layer(400.0, 100.0, 50.0, 50.0);
    beside.set_opacity(0.5);
    s.canvas.add(&beside);
    let entries = within_frame(&s);
    assert!(entries.iter().any(|entry| entry == "PushOpacity 0.5"), "{entries:?}");
    assert!(!entries.iter().any(|entry| entry.starts_with("DrawColor")), "{entries:?}");
}
