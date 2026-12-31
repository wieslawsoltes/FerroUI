//! Diagnostic and regression tests for `ProgressBar` under the WinUI theme:
//! auto-sizing, indeterminate animations (horizontal & vertical), toggling
//! `IsIndeterminate`, `:paused` / `:error`, and dynamic resize.

use super::support::*;
use ferroui_base::animation::SignedDuration;
use ferroui_base::controls::NameScopeRef;
use ferroui_base::layout::{HorizontalAlignment, Orientation};
use ferroui_base::media::{MediaObjectExt, TransformGroup, TranslateTransform};
use ferroui_base::threading::Dispatcher;
use ferroui_base::Ref;
use ferroui_controls::{Border, Control, Panel, ProgressBar, StackPanel, TabControl, TabItem, TextBlock, Window};
use std::cell::RefCell;
use std::rc::Rc;

fn translation(indicator: &Border) -> (f64, f64) {
    let transform = indicator.render_transform().expect("the animation sets a render transform");
    let group =
        transform.as_object().and_then(|object| object.to_ref().cast::<TransformGroup>()).expect("a transform group");
    let translation =
        group.children().iter().find_map(|child| child.cast::<TranslateTransform>()).expect("a translation in the group");
    (translation.x(), translation.y())
}

struct Shown {
    progress_bar: Ref<ProgressBar>,
    first: Ref<Border>,
    second: Ref<Border>,
    _window: Ref<Window>,
}

fn show_bar(bar: Ref<ProgressBar>, in_centered_stack: bool) -> Shown {
    let name_scope: Rc<RefCell<Option<NameScopeRef>>> = Rc::new(RefCell::new(None));
    let _ = bar.template_applied({
        let name_scope = name_scope.clone();
        move |_, e| *name_scope.borrow_mut() = Some(e.name_scope().clone())
    });
    let window = Window::new();
    if in_centered_stack {
        let outer = StackPanel::new();
        outer.set_orientation(Orientation::Horizontal);
        outer.set_horizontal_alignment(HorizontalAlignment::Center);
        outer.children().add(bar.clone().upcast::<Control>());
        window.set_content(Some(Control::boxed(&outer)));
    } else {
        window.set_content(Some(Control::boxed(&bar)));
    }
    window.show();
    Dispatcher::ui_thread().run_jobs(None);
    let name_scope = name_scope.borrow().clone().expect("the template of the progress bar was applied");
    Shown {
        first: name_scope.get_as::<Border>("IndeterminateProgressBarIndicator"),
        second: name_scope.get_as::<Border>("IndeterminateProgressBarIndicator2"),
        progress_bar: bar,
        _window: window,
    }
}

#[test]
fn winui_indeterminate_progress_bar_animates_horizontally_when_toggled() {
    let (_app, clock) = start_themed_application_with_clock();
    let bar = ProgressBar::new();
    bar.set_width(300.0);
    let shown = show_bar(bar, false);
    let seconds = |s: f64| SignedDuration::from_milliseconds(s * 1000.0);

    // Toggle indeterminate on AFTER initial layout (matching ProgressBarPage.xaml CheckBox).
    shown.progress_bar.set_is_indeterminate(true);
    Dispatcher::ui_thread().run_jobs(None);

    let settings = shown.progress_bar.template_settings();
    assert_eq!(120.0, settings.container_width(), "container_width");
    assert_eq!(180.0, settings.container2_width(), "container2_width");
    assert_eq!(120.0, shown.first.width(), "first indicator width");
    assert_eq!(180.0, shown.second.width(), "second indicator width");
    assert_eq!(1.0, shown.first.opacity(), "first indicator opacity");
    assert_eq!(1.0, shown.second.opacity(), "second indicator opacity");

    clock.pulse(seconds(0.0));
    let x0 = translation(&shown.first).0;
    let x2_0 = translation(&shown.second).0;
    assert_eq!(settings.container_animation_start_position(), x0, "first at t=0");
    assert_eq!(settings.container2_animation_start_position(), x2_0, "second at t=0");

    clock.pulse(seconds(0.75));
    let x_mid = translation(&shown.first).0;
    assert!(
        settings.container_animation_start_position() < x_mid
            && x_mid < settings.container_animation_end_position(),
        "first mid-flight: {} < {} < {}",
        settings.container_animation_start_position(),
        x_mid,
        settings.container_animation_end_position()
    );

    clock.pulse(seconds(1.5));
    let x_end = translation(&shown.first).0;
    let x2_mid = translation(&shown.second).0;
    assert_eq!(settings.container_animation_end_position(), x_end, "first at t=1.5");
    assert!(
        settings.container2_animation_start_position() < x2_mid
            && x2_mid < settings.container2_animation_end_position(),
        "second mid-flight: {} < {} < {}",
        settings.container2_animation_start_position(),
        x2_mid,
        settings.container2_animation_end_position()
    );

    // Toggle off and back on: animation must restart cleanly.
    shown.progress_bar.set_is_indeterminate(false);
    Dispatcher::ui_thread().run_jobs(None);
    assert_eq!(0.0, shown.first.opacity());
    shown.progress_bar.set_is_indeterminate(true);
    Dispatcher::ui_thread().run_jobs(None);
    clock.pulse(seconds(2.0));
    assert_eq!(settings.container_animation_start_position(), translation(&shown.first).0, "restarted at t=0");
    clock.pulse(seconds(2.75));
    let x_restarted = translation(&shown.first).0;
    assert!(
        settings.container_animation_start_position() < x_restarted
            && x_restarted < settings.container_animation_end_position(),
        "restarted mid-flight: {} < {} < {}",
        settings.container_animation_start_position(),
        x_restarted,
        settings.container_animation_end_position()
    );
}

#[test]
fn winui_indeterminate_progress_bar_animates_vertically_when_toggled() {
    let (_app, clock) = start_themed_application_with_clock();
    let bar = ProgressBar::new();
    bar.set_orientation(Orientation::Vertical);
    bar.set_height(200.0);
    let shown = show_bar(bar, false);
    let seconds = |s: f64| SignedDuration::from_milliseconds(s * 1000.0);

    shown.progress_bar.set_is_indeterminate(true);
    Dispatcher::ui_thread().run_jobs(None);

    let settings = shown.progress_bar.template_settings();
    assert_eq!(80.0, settings.container_width());
    assert_eq!(80.0, shown.first.height());

    clock.pulse(seconds(0.0));
    assert_eq!(settings.container_animation_start_position(), translation(&shown.first).1);
    clock.pulse(seconds(0.75));
    let y_mid = translation(&shown.first).1;
    assert!(
        settings.container_animation_start_position() < y_mid
            && y_mid < settings.container_animation_end_position(),
        "vertical mid-flight: {} < {} < {}",
        settings.container_animation_start_position(),
        y_mid,
        settings.container_animation_end_position()
    );
}

#[test]
fn winui_progress_bar_in_auto_sized_stack_panel_has_visible_length() {
    let (_app, clock) = start_themed_application_with_clock();
    let bar = ProgressBar::new();
    bar.set_is_indeterminate(true);
    let shown = show_bar(bar, true);
    let bounds = shown.progress_bar.bounds();
    assert!(
        bounds.width >= 100.0,
        "horizontal ProgressBar collapsed in auto-sized StackPanel: bounds={bounds:?}"
    );
    let settings = shown.progress_bar.template_settings();
    assert!(settings.container_width() > 0.0);
    let seconds = |s: f64| SignedDuration::from_milliseconds(s * 1000.0);
    clock.pulse(seconds(0.0));
    let x0 = translation(&shown.first).0;
    clock.pulse(seconds(0.75));
    let x1 = translation(&shown.first).0;
    assert!(x1 > x0, "indicator did not move: x0={x0}, x1={x1}");
}

#[test]
fn winui_vertical_progress_bar_in_auto_sized_stack_panel_has_visible_length() {
    let (_app, clock) = start_themed_application_with_clock();
    let bar = ProgressBar::new();
    bar.set_orientation(Orientation::Vertical);
    bar.set_is_indeterminate(true);
    let shown = show_bar(bar, true);
    let bounds = shown.progress_bar.bounds();
    assert!(
        bounds.height >= 100.0,
        "vertical ProgressBar collapsed in auto-sized StackPanel: bounds={bounds:?}"
    );
    let seconds = |s: f64| SignedDuration::from_milliseconds(s * 1000.0);
    clock.pulse(seconds(0.0));
    let y0 = translation(&shown.first).1;
    clock.pulse(seconds(0.75));
    let y1 = translation(&shown.first).1;
    assert!(y1 > y0, "vertical indicator did not move: y0={y0}, y1={y1}");
}

#[test]
fn winui_progress_bar_page_layout_both_bars_have_visible_length_and_animate() {
    let (_app, clock) = start_themed_application_with_clock();
    let hbar = ProgressBar::new();
    hbar.set_range_value(40.0);
    let vbar = ProgressBar::new();
    vbar.set_orientation(Orientation::Vertical);
    vbar.set_range_value(60.0);

    let h_scope: Rc<RefCell<Option<NameScopeRef>>> = Rc::new(RefCell::new(None));
    let _ = hbar.template_applied({
        let s = h_scope.clone();
        move |_, e| *s.borrow_mut() = Some(e.name_scope().clone())
    });
    let v_scope: Rc<RefCell<Option<NameScopeRef>>> = Rc::new(RefCell::new(None));
    let _ = vbar.template_applied({
        let s = v_scope.clone();
        move |_, e| *s.borrow_mut() = Some(e.name_scope().clone())
    });

    // Exact ProgressBarPage.xaml hierarchy: vertical StackPanel -> centered horizontal StackPanel
    // -> inner vertical StackPanel (horizontal bar) + sibling vertical bar.
    let inner_v = StackPanel::new();
    inner_v.set_spacing(16.0);
    inner_v.children().add(hbar.clone().upcast::<Control>());

    let row = StackPanel::new();
    row.set_orientation(Orientation::Horizontal);
    row.set_horizontal_alignment(HorizontalAlignment::Center);
    row.set_spacing(16.0);
    row.children().add(inner_v.upcast::<Control>());
    row.children().add(vbar.clone().upcast::<Control>());

    let page_stack = StackPanel::new();
    page_stack.set_orientation(Orientation::Vertical);
    page_stack.children().add(row.upcast::<Control>());

    let window = Window::new();
    window.set_content(Some(Control::boxed(&page_stack)));
    window.show();
    Dispatcher::ui_thread().run_jobs(None);

    // Determinate: neither bar collapses.
    assert_eq!(200.0, hbar.bounds().width, "determinate horizontal bar bounds={:?}", hbar.bounds());
    assert_eq!(3.0, hbar.bounds().height, "determinate horizontal bar height");
    assert_eq!(3.0, vbar.bounds().width, "determinate vertical bar width");
    assert_eq!(200.0, vbar.bounds().height, "determinate vertical bar bounds={:?}", vbar.bounds());

    // Toggle indeterminate on both: bounds remain 200x3 and 3x200 and both animate.
    hbar.set_is_indeterminate(true);
    vbar.set_is_indeterminate(true);
    Dispatcher::ui_thread().run_jobs(None);
    window.update_layout();
    Dispatcher::ui_thread().run_jobs(None);

    assert_eq!(200.0, hbar.bounds().width, "indeterminate horizontal bar bounds={:?}", hbar.bounds());
    assert_eq!(200.0, vbar.bounds().height, "indeterminate vertical bar bounds={:?}", vbar.bounds());

    let h_first = h_scope.borrow().clone().unwrap().get_as::<Border>("IndeterminateProgressBarIndicator");
    let v_first = v_scope.borrow().clone().unwrap().get_as::<Border>("IndeterminateProgressBarIndicator");
    assert_eq!(80.0, h_first.width());
    assert_eq!(80.0, v_first.height());

    let seconds = |s: f64| SignedDuration::from_milliseconds(s * 1000.0);
    clock.pulse(seconds(0.0));
    let hx0 = translation(&h_first).0;
    let vy0 = translation(&v_first).1;
    clock.pulse(seconds(0.75));
    let hx1 = translation(&h_first).0;
    let vy1 = translation(&v_first).1;
    assert!(hx1 > hx0 + 50.0, "horizontal bar did not animate: hx0={hx0}, hx1={hx1}");
    assert!(vy1 > vy0 + 50.0, "vertical bar did not animate: vy0={vy0}, vy1={vy1}");
}

#[test]
fn winui_progress_bar_respects_explicit_width_and_narrow_container() {
    let (_app, _clock) = start_themed_application_with_clock();
    let explicit = ProgressBar::new();
    explicit.set_width(130.0);
    explicit.set_is_indeterminate(true);

    let narrow_host = Border::new();
    narrow_host.set_width(100.0);
    let narrow = ProgressBar::new();
    narrow.set_is_indeterminate(true);
    narrow_host.set_child(Some(narrow.clone().upcast::<Control>()));

    let stack = StackPanel::new();
    stack.set_orientation(Orientation::Horizontal);
    stack.children().add(explicit.clone().upcast::<Control>());
    stack.children().add(narrow_host.upcast::<Control>());

    let window = Window::new();
    window.set_content(Some(Control::boxed(&stack)));
    window.show();
    Dispatcher::ui_thread().run_jobs(None);

    assert_eq!(130.0, explicit.bounds().width, "explicit Width=130 must not be stretched to 200");
    assert_eq!(100.0, narrow.bounds().width, "narrow 100px container must not overflow");
}

#[test]
fn winui_indeterminate_progress_bar_resumes_after_tab_switch_and_reparent() {
    let (_app, clock) = start_themed_application_with_clock();
    let bar = ProgressBar::new();
    bar.set_width(250.0);
    bar.set_is_indeterminate(true);

    let name_scope: Rc<RefCell<Option<NameScopeRef>>> = Rc::new(RefCell::new(None));
    let _ = bar.template_applied({
        let s = name_scope.clone();
        move |_, e| *s.borrow_mut() = Some(e.name_scope().clone())
    });

    let tab1 = TabItem::new();
    tab1.set_header(Some(std::rc::Rc::new("Progress".to_string())));
    tab1.set_content(Some(Control::boxed(&bar)));

    let tab2 = TabItem::new();
    tab2.set_header(Some(std::rc::Rc::new("Other".to_string())));
    let label = TextBlock::new();
    label.set_text(Some("Other tab"));
    tab2.set_content(Some(Control::boxed(&label)));

    let tabs = TabControl::new();
    tabs.items().add(Some(std::rc::Rc::new(tab1) as _));
    tabs.items().add(Some(std::rc::Rc::new(tab2) as _));
    tabs.set_selected_index(0);

    let window = Window::new();
    window.set_content(Some(Control::boxed(&tabs)));
    window.show();
    Dispatcher::ui_thread().run_jobs(None);

    let first = name_scope.borrow().clone().unwrap().get_as::<Border>("IndeterminateProgressBarIndicator");
    let seconds = |s: f64| SignedDuration::from_milliseconds(s * 1000.0);

    clock.pulse(seconds(0.0));
    clock.pulse(seconds(0.75));
    let x_before = translation(&first).0;
    assert!(x_before > bar.template_settings().container_animation_start_position());

    // Switch away to tab 2 (detaches ProgressBar from visual tree) and back to tab 1.
    tabs.set_selected_index(1);
    Dispatcher::ui_thread().run_jobs(None);
    window.update_layout();
    clock.pulse(seconds(2.0));

    tabs.set_selected_index(0);
    Dispatcher::ui_thread().run_jobs(None);
    window.update_layout();
    Dispatcher::ui_thread().run_jobs(None);

    clock.pulse(seconds(3.0));
    let x_restart0 = translation(&first).0;
    clock.pulse(seconds(3.75));
    let x_restart1 = translation(&first).0;
    assert!(
        x_restart1 > x_restart0 + 50.0,
        "indeterminate animation did not resume after TabControl switch: x0={x_restart0}, x1={x_restart1}"
    );

    // Also test Panel remove & re-add.
    let panel = Panel::new();
    window.set_content(Some(Control::boxed(&panel)));
    tab1_detach_check(&panel, &window, &clock);
}

fn tab1_detach_check(panel: &Ref<Panel>, window: &Ref<Window>, clock: &Rc<MockGlobalClock>) {
    let bar = ProgressBar::new();
    bar.set_width(200.0);
    bar.set_is_indeterminate(true);
    let name_scope: Rc<RefCell<Option<NameScopeRef>>> = Rc::new(RefCell::new(None));
    let _ = bar.template_applied({
        let s = name_scope.clone();
        move |_, e| *s.borrow_mut() = Some(e.name_scope().clone())
    });
    panel.children().add(bar.clone().upcast::<Control>());
    window.update_layout();
    Dispatcher::ui_thread().run_jobs(None);

    let first = name_scope.borrow().clone().unwrap().get_as::<Border>("IndeterminateProgressBarIndicator");
    let seconds = |s: f64| SignedDuration::from_milliseconds(s * 1000.0);
    clock.pulse(seconds(5.0));
    clock.pulse(seconds(5.75));
    assert!(translation(&first).0 > bar.template_settings().container_animation_start_position());

    panel.children().remove(&bar.clone().upcast::<Control>());
    window.update_layout();
    clock.pulse(seconds(6.5));

    panel.children().add(bar.clone().upcast::<Control>());
    window.update_layout();
    Dispatcher::ui_thread().run_jobs(None);
    clock.pulse(seconds(7.0));
    let x0 = translation(&first).0;
    clock.pulse(seconds(7.75));
    let x1 = translation(&first).0;
    assert!(x1 > x0 + 40.0, "indeterminate animation did not resume after Panel remove/add: x0={x0}, x1={x1}");
}

#[test]
fn winui_indeterminate_progress_bar_paused_and_error_states() {
    let (_app, clock) = start_themed_application_with_clock();
    let bar = ProgressBar::new();
    bar.set_width(200.0);
    bar.set_is_indeterminate(true);
    let shown = show_bar(bar, false);
    let seconds = |s: f64| SignedDuration::from_milliseconds(s * 1000.0);

    clock.pulse(seconds(0.0));
    clock.pulse(seconds(0.5));
    assert_eq!(1.0, shown.first.opacity());

    shown.progress_bar.set_show_paused(true);
    Dispatcher::ui_thread().run_jobs(None);
    assert_eq!(0.0, shown.first.opacity(), "paused hides first indeterminate indicator");
    clock.pulse(seconds(1.0));
    clock.pulse(seconds(1.75));
    assert!((translation(&shown.second).0 - 0.0).abs() < 1e-6, "paused settles second indicator at 0");

    shown.progress_bar.set_show_paused(false);
    shown.progress_bar.set_show_error(true);
    Dispatcher::ui_thread().run_jobs(None);
    assert_eq!(0.0, shown.first.opacity(), "error hides first indeterminate indicator");

    shown.progress_bar.set_show_error(false);
    Dispatcher::ui_thread().run_jobs(None);
    assert_eq!(1.0, shown.first.opacity(), "clearing error restores repeating indeterminate animation");
    clock.pulse(seconds(3.0));
    let x0 = translation(&shown.first).0;
    clock.pulse(seconds(3.75));
    let x1 = translation(&shown.first).0;
    assert!(x1 > x0 + 40.0, "clearing error did not resume animation: x0={x0}, x1={x1}");
}
