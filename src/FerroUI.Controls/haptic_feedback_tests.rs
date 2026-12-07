//! Tests of `HapticFeedback` (#1835) with a platform feedback that records what it played.

use crate::date_time_pickers::{DateTimePickerPanel, DateTimePickerPanelType};
use crate::mouse_test_helper::MouseTestHelper;
use crate::platform::{FeedbackAction, FeedbackType, IPlatformFeedback, PlatformFeedback, PlatformFeedbackExtensions};
use crate::primitives::{Thumb, Track};
use crate::pull_to_refresh::RefreshInfoProvider;
use crate::templates::{FuncControlTemplate, FuncTemplateNameScopeExtensions};
use crate::test_support::{test_scope, TestRoot};
use crate::testing::{MockWindowingPlatform, TestServices, UnitTestApplication};
use crate::text_box_tests_input::TouchTestHelper;
use crate::{
    Border, Button, CheckBox, ClickMode, Control, DrawerPage, DrawerPlacement, Grid, GridSplitter, GridUnitType,
    HapticFeedback, HapticFeedbackType, RadioButton, RefreshVisualizer, RowDefinition, RowDefinitions, Slider,
    SplitViewDisplayMode, ToggleSwitch, Window,
};
use ferroui_base::input::{
    InputElement, KeyModifiers, Pointer, PointerEventArgs, PointerPointProperties, PointerType, PullDirection,
    PullGestureEventArgs, RawInputModifiers, SwipeGestureEventArgs, VectorEventArgs,
};
use ferroui_base::input::PointerUpdateKind;
use ferroui_base::layout::ILayoutManager;
use ferroui_base::{Point, Ref, Size, Vector};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// A platform feedback that records what it is asked to perform and answers `result`.
struct RecordingFeedback {
    performed: RefCell<Vec<(FeedbackAction, FeedbackType)>>,
    result: Cell<bool>,
}

impl IPlatformFeedback for RecordingFeedback {
    fn perform(&self, feedback: FeedbackAction, type_: FeedbackType) -> bool {
        self.performed.borrow_mut().push((feedback, type_));
        self.result.get()
    }
}

impl RecordingFeedback {
    fn take(&self) -> Vec<(FeedbackAction, FeedbackType)> {
        std::mem::take(&mut *self.performed.borrow_mut())
    }
}

fn haptic(action: FeedbackAction) -> (FeedbackAction, FeedbackType) {
    (action, FeedbackType::Haptic)
}

/// A shown window of 400 x 300 whose platform has the recording feedback, with `content`.
fn window_with(content: impl ferroui_base::IntoRef<Control>) -> (Ref<Window>, Rc<RecordingFeedback>) {
    let feedback = Rc::new(RecordingFeedback { performed: RefCell::new(Vec::new()), result: Cell::new(true) });
    let window_impl = MockWindowingPlatform::create_window_mock_with_size(400.0, 300.0);
    window_impl.setup_feature::<dyn IPlatformFeedback>(feedback.clone());
    let window = Window::with_impl(window_impl);
    window.set_content(Some(Control::boxed(content)));
    window.show();
    window.layout_manager().execute_layout_pass();
    (window, feedback)
}

fn start() -> impl Sized {
    UnitTestApplication::start(TestServices::styled_window())
}

#[test]
fn every_kind_has_its_action() {
    use HapticFeedbackType::*;
    let kinds = [
        Click, LongPress, SelectionChanged, ToggleOn, ToggleOff, Confirm, Reject, ThresholdReached, Alignment,
        LevelChanged, TextHandleMove,
    ];
    let actions: std::collections::HashSet<_> = kinds.iter().map(|kind| kind.action()).collect();
    assert_eq!(kinds.len(), actions.len());
    assert_eq!(FeedbackAction::click(), Click.action());
    assert_eq!(FeedbackAction::hold(), LongPress.action());
    assert_eq!(FeedbackAction::text_handle_move(), TextHandleMove.action());
}

#[test]
fn is_enabled_is_true_by_default_and_inherited() {
    let _scope = test_scope();
    let parent = Border::new();
    let child = Border::new();
    parent.set_child(Some(child.clone().upcast()));
    let _root = TestRoot::with_child(parent.clone());

    assert!(HapticFeedback::get_is_enabled(&child));
    HapticFeedback::set_is_enabled(&parent, false);
    assert!(!HapticFeedback::get_is_enabled(&child));
    HapticFeedback::set_is_enabled(&child, true);
    assert!(HapticFeedback::get_is_enabled(&child));
}

#[test]
fn perform_plays_the_haptic_feedback_of_the_platform() {
    let _app = start();
    let target = Border::new();
    let (_window, feedback) = window_with(&target);

    assert!(HapticFeedback::perform(&target, HapticFeedbackType::SelectionChanged));
    assert_eq!(vec![haptic(FeedbackAction::selection_changed())], feedback.take());

    // The platform answers whether it played it.
    feedback.result.set(false);
    assert!(!HapticFeedback::perform(&target, HapticFeedbackType::LevelChanged));
    assert_eq!(vec![haptic(FeedbackAction::level_changed())], feedback.take());
}

#[test]
fn perform_plays_nothing_where_it_is_turned_off() {
    let _app = start();
    let target = Border::new();
    let (window, feedback) = window_with(&target);

    HapticFeedback::set_is_enabled(&window, false);
    assert!(!HapticFeedback::perform(&target, HapticFeedbackType::Confirm));
    assert!(feedback.take().is_empty());

    HapticFeedback::set_is_enabled(&target, true);
    assert!(HapticFeedback::perform(&target, HapticFeedbackType::Reject));
    assert_eq!(vec![haptic(FeedbackAction::reject())], feedback.take());
}

#[test]
fn perform_needs_a_top_level_whose_platform_has_feedback() {
    let _app = start();

    let detached = Border::new();
    let _root = TestRoot::with_child(detached.clone());
    assert!(!HapticFeedback::perform(&detached, HapticFeedbackType::Click));

    let in_window = Border::new();
    let window = Window::with_impl(MockWindowingPlatform::create_window_mock());
    window.set_content(Some(Control::boxed(&in_window)));
    window.show();
    assert!(!HapticFeedback::perform(&in_window, HapticFeedbackType::Click));
}

#[test]
fn turning_haptics_off_leaves_out_the_haptic_part_of_the_platform_feedback() {
    let _app = start();
    let target = Button::new();
    let (_window, feedback) = window_with(&target);
    HapticFeedback::set_is_enabled(&target, false);

    target.perform_click();
    assert_eq!(vec![(FeedbackAction::click(), FeedbackType::Sound)], feedback.take());

    PlatformFeedback::set_feedback_type(&target, FeedbackType::Haptic);
    target.perform_click();
    assert!(feedback.take().is_empty());

    HapticFeedback::set_is_enabled(&target, true);
    target.perform_click();
    assert_eq!(vec![haptic(FeedbackAction::click())], feedback.take());
}

#[test]
fn a_hold_plays_the_long_press_where_the_element_asks_for_no_haptic_feedback() {
    let _app = start();
    let target = Border::new();
    let (_window, feedback) = window_with(&target);
    let element: &InputElement = &target;

    // No feedback of its own (the default of a border): the long press only.
    assert!(element.perform_feedback(FeedbackAction::hold()));
    assert_eq!(vec![haptic(FeedbackAction::hold())], feedback.take());

    // Other actions still need a type.
    assert!(!element.perform_feedback(FeedbackAction::click()));
    assert!(feedback.take().is_empty());

    // A sound, then the long press.
    PlatformFeedback::set_feedback_type(&target, FeedbackType::Sound);
    element.perform_feedback(FeedbackAction::hold());
    assert_eq!(vec![(FeedbackAction::hold(), FeedbackType::Sound), haptic(FeedbackAction::hold())], feedback.take());

    // A type with a haptic part plays it once.
    PlatformFeedback::set_feedback_type(&target, FeedbackType::Auto);
    element.perform_feedback(FeedbackAction::hold());
    assert_eq!(vec![(FeedbackAction::hold(), FeedbackType::Auto)], feedback.take());

    // Turned off: the sound only.
    HapticFeedback::set_is_enabled(&target, false);
    element.perform_feedback(FeedbackAction::hold());
    assert_eq!(vec![(FeedbackAction::hold(), FeedbackType::Sound)], feedback.take());
    PlatformFeedback::set_feedback_type(&target, FeedbackType::None);
    assert!(!element.perform_feedback(FeedbackAction::hold()));
    assert!(feedback.take().is_empty());
}

#[test]
fn a_toggle_switch_plays_its_toggle_when_the_user_turns_it() {
    let _app = start();
    let target = ToggleSwitch::new();
    // The one part the switch requires.
    target.set_template(Some(FuncControlTemplate::new(|_, ns| {
        let knobs = Grid::new();
        knobs.set_name(Some("PART_MovingKnobs".to_string()));
        knobs.register_in_name_scope(&**ns).upcast()
    })));
    let (_window, feedback) = window_with(&target);
    assert_eq!(FeedbackType::Sound, PlatformFeedback::get_feedback_type(&target));

    target.perform_click();
    assert_eq!(
        vec![haptic(FeedbackAction::toggle_on()), (FeedbackAction::click(), FeedbackType::Sound)],
        feedback.take()
    );

    target.perform_click();
    assert_eq!(
        vec![haptic(FeedbackAction::toggle_off()), (FeedbackAction::click(), FeedbackType::Sound)],
        feedback.take()
    );

    // A change by the application plays nothing.
    target.set_is_checked(Some(true));
    assert!(feedback.take().is_empty());

    // Turned off: the click sound only.
    HapticFeedback::set_is_enabled(&target, false);
    target.perform_click();
    assert_eq!(vec![(FeedbackAction::click(), FeedbackType::Sound)], feedback.take());
}

#[test]
fn a_check_box_plays_a_click_when_touched_into_another_state() {
    let _app = start();
    let target = CheckBox::new();
    target.set_click_mode(ClickMode::Press);
    let (_window, feedback) = window_with(&target);
    assert_eq!(FeedbackType::Sound, PlatformFeedback::get_feedback_type(&target));

    let touch = TouchTestHelper::new();
    touch.down(&target, Point::new(1.0, 1.0));
    touch.up(&target, Point::new(1.0, 1.0));
    assert_eq!(Some(true), target.is_checked());
    assert_eq!(
        vec![(FeedbackAction::click(), FeedbackType::Sound), haptic(FeedbackAction::click())],
        feedback.take()
    );

    // The mouse: the click sound only.
    let mouse = MouseTestHelper::new();
    mouse.down(&target);
    mouse.up(&target);
    assert_eq!(Some(false), target.is_checked());
    assert_eq!(vec![(FeedbackAction::click(), FeedbackType::Sound)], feedback.take());
}

#[test]
fn a_radio_button_plays_a_click_when_touched_on() {
    let _app = start();
    let target = RadioButton::new();
    target.set_click_mode(ClickMode::Press);
    let (_window, feedback) = window_with(&target);

    let touch = TouchTestHelper::new();
    touch.down(&target, Point::new(1.0, 1.0));
    touch.up(&target, Point::new(1.0, 1.0));
    assert_eq!(Some(true), target.is_checked());
    assert_eq!(
        vec![(FeedbackAction::click(), FeedbackType::Sound), haptic(FeedbackAction::click())],
        feedback.take()
    );

    // Already on: no change, no haptic.
    touch.down(&target, Point::new(1.0, 1.0));
    touch.up(&target, Point::new(1.0, 1.0));
    assert_eq!(vec![(FeedbackAction::click(), FeedbackType::Sound)], feedback.take());
}

/// A slider of 0 to 100 on a track of 100 whose thumb has no size, so a pointer at `x` is the
/// value `x` before snapping.
fn slider() -> Ref<Slider> {
    let slider = Slider::new();
    slider.set_template(Some(FuncControlTemplate::new(|_, ns| {
        let track = Track::new();
        track.set_name(Some("PART_Track".to_string()));
        track.set_orientation(ferroui_base::layout::Orientation::Horizontal);
        let thumb = Thumb::new();
        thumb.set_width(0.0);
        track.set_thumb(thumb);
        track.register_in_name_scope(&**ns).upcast()
    })));
    slider.set_minimum(0.0);
    slider.set_maximum(100.0);
    slider.set_width(100.0);
    slider.set_height(20.0);
    slider.set_horizontal_alignment(ferroui_base::layout::HorizontalAlignment::Left);
    slider.set_vertical_alignment(ferroui_base::layout::VerticalAlignment::Top);
    slider
}

fn move_slider_to(slider: &Slider, x: f64) {
    let pointer = Pointer::new(Pointer::get_next_free_id(), PointerType::Touch, true);
    let e = PointerEventArgs::new(
        Some(InputElement::pointer_moved_event()),
        slider.to_ref(),
        pointer,
        Some(slider),
        Point::new(x, 10.0),
        1,
        PointerPointProperties::new(RawInputModifiers::LEFT_MOUSE_BUTTON, PointerUpdateKind::Other),
        KeyModifiers::NONE,
    );
    slider.move_to_pointer(&e);
}

#[test]
fn a_slider_plays_a_selection_change_at_each_tick_it_snaps_to() {
    let _app = start();
    let target = slider();
    target.set_is_snap_to_tick_enabled(true);
    target.set_tick_frequency(10.0);
    let (_window, feedback) = window_with(&target);

    move_slider_to(&target, 34.0);
    assert_eq!(30.0, target.value());
    assert_eq!(vec![haptic(FeedbackAction::selection_changed())], feedback.take());

    // The same tick.
    move_slider_to(&target, 33.0);
    assert!(feedback.take().is_empty());

    move_slider_to(&target, 36.0);
    assert_eq!(40.0, target.value());
    assert_eq!(vec![haptic(FeedbackAction::selection_changed())], feedback.take());

    // Step values too.
    target.set_is_snap_to_tick_enabled(false);
    target.set_step_frequency(5.0);
    move_slider_to(&target, 46.0);
    assert_eq!(45.0, target.value());
    assert_eq!(vec![haptic(FeedbackAction::selection_changed())], feedback.take());
}

#[test]
fn a_slider_that_does_not_snap_plays_nothing() {
    let _app = start();
    let target = slider();
    let (_window, feedback) = window_with(&target);

    move_slider_to(&target, 34.0);
    move_slider_to(&target, 61.0);
    assert_eq!(61.0, target.value());
    assert!(feedback.take().is_empty());
}

#[test]
fn a_date_time_picker_panel_plays_a_selection_change_for_each_item() {
    let _app = start();
    let panel = DateTimePickerPanel::new();
    panel.set_panel_type(DateTimePickerPanelType::Month);
    panel.set_item_format("%M");
    panel.set_minimum_value(1);
    panel.set_maximum_value(12);
    panel.set_height(200.0);
    let (_window, feedback) = window_with(&panel);
    // The value set by the presenters is not the user's.
    panel.set_selected_value(1);
    feedback.take();

    panel.set_offset(Vector::new(0.0, 3.0 * panel.item_height()));
    assert_eq!(4, panel.selected_value());
    assert_eq!(vec![haptic(FeedbackAction::selection_changed())], feedback.take());

    // Within the same item.
    panel.set_offset(Vector::new(0.0, 3.5 * panel.item_height()));
    assert_eq!(4, panel.selected_value());
    assert!(feedback.take().is_empty());
}

#[test]
fn pull_to_refresh_plays_the_threshold_each_time_the_pull_passes_it() {
    let _app = start();
    let provider = RefreshInfoProvider::new(PullDirection::TopToBottom, Some(Size::new(100.0, 100.0)), None);
    let visualizer = RefreshVisualizer::new();
    let (_window, feedback) = window_with(&visualizer);
    visualizer.set_refresh_info_provider(Some(provider.clone()));
    let pull = |distance: f64| {
        provider.interacting_state_entered(&PullGestureEventArgs::new(
            0,
            Vector::new(0.0, distance),
            PullDirection::TopToBottom,
        ))
    };

    pull(50.0);
    assert!(feedback.take().is_empty());
    pull(90.0);
    assert_eq!(vec![haptic(FeedbackAction::threshold_reached())], feedback.take());
    pull(95.0);
    assert!(feedback.take().is_empty());
    pull(80.0);
    pull(95.0);
    assert_eq!(vec![haptic(FeedbackAction::threshold_reached())], feedback.take());
}

fn drag_delta(splitter: &GridSplitter, vector: Vector) {
    let mut e = VectorEventArgs::new();
    e.set_routed_event(Some(Thumb::drag_delta_event()));
    e.vector = vector;
    splitter.raise_event(&e);
}

fn drag_event(splitter: &GridSplitter, event: &'static ferroui_base::interactivity::RoutedEvent<VectorEventArgs>) {
    let e = VectorEventArgs::new();
    e.set_routed_event(Some(event));
    splitter.raise_event(&e);
}

/// Two rows of 70 to 110 and 10 to 140 around a splitter, in a grid of 200.
fn splitter_grid() -> (Ref<Grid>, Ref<GridSplitter>) {
    let splitter = GridSplitter::new();
    Grid::set_row(&splitter, 1);
    let top = Border::new();
    let bottom = Border::new();
    Grid::set_row(&bottom, 2);

    let row0 = RowDefinition::with_value(1.0, GridUnitType::Star);
    row0.set_min_height(70.0);
    row0.set_max_height(110.0);
    let row2 = RowDefinition::with_value(1.0, GridUnitType::Star);
    row2.set_min_height(10.0);
    row2.set_max_height(140.0);
    let grid = Grid::new();
    grid.set_row_definitions(RowDefinitions::from_items([
        row0,
        RowDefinition::with_height(crate::GridLength::AUTO),
        row2,
    ]));
    grid.set_height(200.0);
    grid.set_vertical_alignment(ferroui_base::layout::VerticalAlignment::Top);
    grid.children().add(top.upcast::<Control>());
    grid.children().add(splitter.clone().upcast::<Control>());
    grid.children().add(bottom.upcast::<Control>());
    (grid, splitter)
}

#[test]
fn a_grid_splitter_plays_an_alignment_when_it_reaches_a_limit() {
    let _app = start();
    let (grid, splitter) = splitter_grid();
    let (window, feedback) = window_with(&grid);
    // Each move is laid out before the next, as between the moves of a pointer.
    let drag = |y: f64| {
        drag_delta(&splitter, Vector::new(0.0, y));
        window.layout_manager().execute_layout_pass();
    };

    drag_event(&splitter, Thumb::drag_started_event());
    drag(-10.0);
    assert!(feedback.take().is_empty());

    // Past the minimum of the first row, and held there.
    drag(-100.0);
    assert_eq!(vec![haptic(FeedbackAction::alignment())], feedback.take());
    drag(-20.0);
    assert!(feedback.take().is_empty());

    // Away from it, then past the maximum.
    drag(10.0);
    assert!(feedback.take().is_empty());
    drag(100.0);
    assert_eq!(vec![haptic(FeedbackAction::alignment())], feedback.take());
    drag_event(&splitter, Thumb::drag_completed_event());
}

#[test]
fn a_grid_splitter_plays_an_alignment_for_each_drag_increment() {
    let _app = start();
    let (grid, splitter) = splitter_grid();
    splitter.set_drag_increment(10.0);
    let (_window, feedback) = window_with(&grid);

    drag_event(&splitter, Thumb::drag_started_event());
    // Less than half an increment: no move.
    drag_delta(&splitter, Vector::new(0.0, 4.0));
    assert!(feedback.take().is_empty());
    drag_delta(&splitter, Vector::new(0.0, 6.0));
    assert_eq!(vec![haptic(FeedbackAction::alignment())], feedback.take());
    drag_event(&splitter, Thumb::drag_completed_event());
}

#[test]
fn a_swipe_that_snaps_the_drawer_plays_an_alignment() {
    let _app = start();
    let page = DrawerPage::new();
    page.set_drawer_placement(DrawerPlacement::Left);
    page.set_display_mode(SplitViewDisplayMode::Overlay);
    page.set_width(400.0);
    page.set_height(300.0);
    let (_window, feedback) = window_with(&page);

    let swipe = SwipeGestureEventArgs::new(1, Vector::new(-20.0, 0.0), Vector::default());
    page.raise_event(&swipe);
    assert!(page.is_open());
    assert_eq!(vec![haptic(FeedbackAction::alignment())], feedback.take());

    let swipe = SwipeGestureEventArgs::new(2, Vector::new(20.0, 0.0), Vector::default());
    page.raise_event(&swipe);
    assert!(!page.is_open());
    assert_eq!(vec![haptic(FeedbackAction::alignment())], feedback.take());
}
