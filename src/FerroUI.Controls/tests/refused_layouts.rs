//! Layouts a panel refuses, called by a binding of another language: a refusal is kept there and the layout goes on, where it is a panic elsewhere. That is one switch
//! for the process, so this is a test program of its own.

use ferroui_base::layout::{HorizontalAlignment, VerticalAlignment};
use ferroui_base::{refusal, FerroLocator, Ref, Size};
use ferroui_controls::{Border, Control, RelativePanel};

fn child(size: f64) -> Ref<Border> {
    let child = Border::new();
    child.set_width(size);
    child.set_height(size);
    child
}

/// The text of what the panel refuses when it is measured again.
fn measured(panel: &RelativePanel) -> Option<String> {
    let before = refusal::count();
    panel.invalidate_measure();
    panel.measure(Size::new(400.0, 400.0));
    refusal::take(before).map(|refusal| refusal.text)
}

/// Two children that are each at the right of the other one: the panel says so once and does not look for a place for either. It is laid out as soon as one of them
/// lets go of the other.
#[test]
fn a_circle_in_a_relative_panel_is_refused_and_the_next_layout_is_one_again() {
    let _scope = FerroLocator::enter_scope();
    refusal::hear();
    let (one, other) = (child(20.0), child(30.0));
    let panel = RelativePanel::new();
    panel.set_vertical_alignment(VerticalAlignment::Top);
    panel.set_horizontal_alignment(HorizontalAlignment::Left);
    panel.children().add(&one);
    panel.children().add(&other);
    RelativePanel::set_right_of(&one, Some(Control::boxed(&other)));
    RelativePanel::set_right_of(&other, Some(Control::boxed(&one)));
    for _ in 0..2 {
        assert_eq!(measured(&panel).as_deref(), Some("RelativePanel error: Circular dependency detected. Layout could not complete."));
    }
    RelativePanel::set_right_of(&one, None);
    assert_eq!(measured(&panel), None);
    assert_eq!(panel.desired_size(), Size::new(50.0, 30.0));
}
