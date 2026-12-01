//! Real control interactions proving collection identity, transform release,
//! pointer cancellation and page/idle clock lifetime in the UI workspaces.

use super::*;
use ferroui_base::input::{IPointer, MouseButton, MouseDevice};
use ferroui_base::Point;
use ferroui_controls::{Button, InfoBar, InfoBarSeverity, TextBlock};

fn click(window: &Window, name: &str) -> Result<(), Box<dyn Error>> {
    let button = require_control(window, name)?
        .cast::<Button>()
        .ok_or_else(|| format!("{name} is not a native Button"))?;
    if !button.is_enabled() {
        return Err(format!("{name} unexpectedly disabled its action").into());
    }
    button.on_click();
    pump(100);
    Ok(())
}

fn text(window: &Window, name: &str) -> Result<String, Box<dyn Error>> {
    Ok(require_control(window, name)?
        .cast::<TextBlock>()
        .ok_or_else(|| format!("{name} is not a native TextBlock"))?
        .text()
        .unwrap_or_default())
}

fn has_text(window: &Window, name: &str, expected: &str) -> Result<(), Box<dyn Error>> {
    let value = text(window, name)?;
    if !value.contains(expected) {
        return Err(format!("{name} expected '{expected}', got '{value}'").into());
    }
    Ok(())
}

fn missing(window: &Window, name: &str) -> Result<(), Box<dyn Error>> {
    if find_control(window, name).is_some() {
        Err(format!("{name} remained mounted after collection removal").into())
    } else {
        Ok(())
    }
}

fn open_diagnostics(window: &Window, name: &str) -> Result<(), Box<dyn Error>> {
    let diagnostics = require_control(window, name)?
        .cast::<Expander>()
        .ok_or_else(|| format!("{name} is not a native Expander"))?;
    diagnostics.set_is_expanded(true);
    pump(80);
    Ok(())
}

fn idle_clock(window: &Window, ticks: &str) -> Result<(), Box<dyn Error>> {
    pump(1600);
    let before = text(window, ticks)?;
    pump(180);
    if text(window, ticks)? != before {
        return Err(format!("{ticks} continued ticking after its motion settled").into());
    }
    Ok(())
}

fn dispatch_drag(window: &Window, id: u32) -> Result<(), Box<dyn Error>> {
    let row = require_control(window, &format!("DispatchRow{id}"))?;
    let header = require_control(window, &format!("DispatchHandle{id}"))?;
    header.bring_into_view();
    pump(100);
    idle_clock(window, "DispatchTicks")?;
    let start = header
        .translate_point(Point::new(12.0, 10.0), window)
        .ok_or("dispatch header is disconnected from the window")?;
    window.mouse_move(start, RawInputModifiers::NONE);
    window.mouse_down(start, MouseButton::Left, RawInputModifiers::NONE);
    pump(50);
    if !MouseDevice::primary()
        .pointer()
        .captured()
        .is_some_and(|captured| captured.ptr_eq(&header))
    {
        return Err("the hit-tested dispatch header did not capture its pointer".into());
    }
    // The user holds the row still long enough for the physics clock to stop,
    // then continues the same gesture without a second pointer press.
    idle_clock(window, "DispatchTicks")?;
    let ticks = text(window, "DispatchTicks")?;
    let before = row
        .render_transform()
        .ok_or("dispatch row lost its body transform")?
        .value();
    let end = Point::new(start.x + 72.0, start.y + 8.0);
    window.mouse_move(end, RawInputModifiers::LEFT_MOUSE_BUTTON);
    pump(160);
    let after = row
        .render_transform()
        .ok_or("dispatch drag removed its body transform")?
        .value();
    if text(window, "DispatchTicks")? == ticks
        || (after.m31 - before.m31).hypot(after.m32 - before.m32) < 0.5
    {
        return Err(
            "moving after a stationary pointer hold did not wake and move the dispatch row".into(),
        );
    }
    window.mouse_up(end, MouseButton::Left, RawInputModifiers::NONE);
    if MouseDevice::primary().pointer().captured().is_some() {
        return Err("dispatch release retained pointer capture".into());
    }
    idle_clock(window, "DispatchTicks")?;

    // Release and external capture loss each mutate the physics state. Verify
    // both schedule a sync even when the preceding hold was already asleep.
    for cancel in [false, true] {
        let point = header
            .translate_point(Point::new(12.0, 10.0), window)
            .ok_or("dispatch header lost its window")?;
        window.mouse_move(point, RawInputModifiers::NONE);
        window.mouse_down(point, MouseButton::Left, RawInputModifiers::NONE);
        pump(50);
        if MouseDevice::primary().pointer().captured().is_none() {
            return Err("dispatch header did not begin the follow-up drag".into());
        }
        idle_clock(window, "DispatchTicks")?;
        let ticks = text(window, "DispatchTicks")?;
        if cancel {
            MouseDevice::primary().pointer().capture(None);
        } else {
            window.mouse_up(point, MouseButton::Left, RawInputModifiers::NONE);
        }
        pump(100);
        if text(window, "DispatchTicks")? == ticks {
            return Err(format!(
                "dispatch {} did not wake the idle synchronization clock",
                if cancel { "capture loss" } else { "release" }
            )
            .into());
        }
        if MouseDevice::primary().pointer().captured().is_some() {
            return Err("dispatch pointer capture survived release/cancellation".into());
        }
        if cancel {
            window.mouse_up(point, MouseButton::Left, RawInputModifiers::NONE);
        }
    }
    Ok(())
}

pub(super) fn dispatch(window: &Window) -> Result<(), Box<dyn Error>> {
    click(window, "InteractionTabDispatch")?;
    open_diagnostics(window, "DispatchMotionDiagnostics")?;
    has_text(window, "DispatchSummary", "4 waiting")?;
    let original_row = require_control(window, "DispatchRow1041")?;
    let note = require_control(window, "DispatchNote1041")?
        .cast::<TextBox>()
        .ok_or("packing note is not a native TextBox")?;
    if !note.focus() || !note.is_focused() {
        return Err("the packing note did not receive keyboard focus".into());
    }
    window.key_text_input("Fragile · leave at reception");
    pump(40);
    click(window, "DispatchPrioritize")?;
    if !require_control(window, "DispatchNote1041")?.ptr_eq(&note)
        || !note.is_focused()
        || note.text().as_deref() != Some("Fragile · leave at reception")
    {
        return Err(
            "reprioritizing orders replaced the editable note, moved keyboard focus, or lost its value".into(),
        );
    }
    window.key_text_input(" · confirmed");
    pump(40);
    if note.text().as_deref() != Some("Fragile · leave at reception · confirmed") {
        return Err(
            "the retained packing note did not accept keyboard input after reordering".into(),
        );
    }
    click(window, "DispatchShip1041")?;
    missing(window, "DispatchRow1041")?;
    has_text(window, "DispatchSummary", "3 waiting")?;
    has_text(window, "DispatchDiagnostics", "3 bound orders")?;
    if original_row.render_transform().is_some() {
        return Err("removed order retained a physics transform while an external owner kept its visual alive".into());
    }
    click(window, "DispatchUndo")?;
    let restored = require_control(window, "DispatchNote1041")?
        .cast::<TextBox>()
        .unwrap();
    if restored.ptr_eq(&note)
        || restored.text().as_deref() != Some("Fragile · leave at reception · confirmed")
    {
        return Err("undo did not create a fresh order visual with its saved packing note".into());
    }
    has_text(window, "DispatchDiagnostics", "4 bound orders")?;
    let filter = require_control(window, "DispatchExpressOnly")?
        .cast::<CheckBox>()
        .unwrap();
    filter.set_is_checked(Some(true));
    pump(160);
    missing(window, "DispatchRow1041")?;
    has_text(window, "DispatchDiagnostics", "2 bound orders")?;
    filter.set_is_checked(Some(false));
    pump(160);
    has_text(window, "DispatchDiagnostics", "4 bound orders")?;
    click(window, "DispatchReceive")?;
    require_control(window, "DispatchRow1045")?;
    click(window, "DispatchFirst1045")?;
    let list = require_control(window, "DispatchQueue")?;
    let first = require_control(window, "DispatchRow1045")?;
    let top = first
        .translate_point(Point::new(0.0, 0.0), &list)
        .ok_or("new order is disconnected from its queue")?;
    // A newly promoted row may still have its physics displacement; its layout
    // slot must already be the first one before the spring finishes.
    if first.bounds().y.abs() > 0.1 || !top.y.is_finite() {
        return Err("move-first failed to update the logical list layout".into());
    }
    let width = window.width();
    window.set_width(760.0);
    pump(160);
    require_control(window, "DispatchNote1041")?;
    has_text(window, "DispatchDiagnostics", "5 bound orders")?;
    window.set_width(width);
    pump(120);
    dispatch_drag(window, 1045)?;
    Ok(())
}

pub(super) fn notifications(window: &Window) -> Result<(), Box<dyn Error>> {
    click(window, "InteractionTabNotifications")?;
    open_diagnostics(window, "NotificationMotionDiagnostics")?;
    let original = require_control(window, "Notice1")?
        .cast::<InfoBar>()
        .ok_or("notification is not a native InfoBar")?;
    if original.severity() != InfoBarSeverity::Error {
        return Err("retry notice did not start in its error state".into());
    }
    click(window, "NoticeAction1")?;
    if !require_control(window, "Notice1")?.ptr_eq(&original)
        || original.severity() != InfoBarSeverity::Success
    {
        return Err(
            "retry replaced its InfoBar instead of updating its action state in place".into(),
        );
    }
    let report = require_control(window, "NotificationResult")?
        .cast::<TextBox>()
        .unwrap();
    if !report
        .text()
        .unwrap_or_default()
        .contains("4 orders · 8 packages")
    {
        return Err("retry did not produce the local dispatch report".into());
    }
    click(window, "NoticeDismiss1")?;
    missing(window, "Notice1")?;
    has_text(window, "NotificationDiagnostics", "2 attached notices")?;
    click(window, "NotificationUndo")?;
    let restored = require_control(window, "Notice1")?
        .cast::<InfoBar>()
        .unwrap();
    if restored.ptr_eq(&original) || restored.severity() != InfoBarSeverity::Success {
        return Err("undo lost the completed notice state or reused an unmounted InfoBar".into());
    }
    click(window, "NotificationClearRead")?;
    missing(window, "Notice1")?;
    require_control(window, "Notice2")?;
    require_control(window, "Notice3")?;
    click(window, "NotificationUndo")?;
    idle_clock(window, "NotificationTicks")?;
    let ticks = text(window, "NotificationTicks")?;
    click(window, "NotificationReceive")?;
    require_control(window, "Notice4")?;
    if text(window, "NotificationTicks")? == ticks {
        return Err("receiving a notice did not wake the idle animation clock".into());
    }
    Ok(())
}

pub(super) fn inspector(window: &Window) -> Result<(), Box<dyn Error>> {
    click(window, "InteractionTabInspector")?;
    open_diagnostics(window, "InspectorMotionDiagnostics")?;
    let original = require_control(window, "DocumentInspector")?;
    require_control(window, "InspectorTitle")?
        .cast::<TextBox>()
        .unwrap()
        .set_text(Some("Dispatch plan · revised"));
    click(window, "InspectorClose")?;
    missing(window, "DocumentInspector")?;
    if original.render_transform().is_some() {
        return Err("closing the inspector retained its transform override".into());
    }
    click(window, "InspectorReopen")?;
    let reopened = require_control(window, "DocumentInspector")?;
    if reopened.ptr_eq(&original) {
        return Err("reopening the inspector reused its disposed visual".into());
    }
    if require_control(window, "InspectorTitle")?
        .cast::<TextBox>()
        .unwrap()
        .text()
        .as_deref()
        != Some("Dispatch plan · revised")
    {
        return Err("reopening the inspector lost its document settings".into());
    }
    let handle = require_control(window, "InspectorDragHandle")?;
    if !handle.focus() {
        return Err("the inspector drag header is not keyboard focusable".into());
    }
    press(window, Key::Left);
    press(window, Key::Down);
    pump(650);
    has_text(window, "InspectorTicks", "dock 2")?;
    // Move to the upper dock so the header stays in the visible scroll viewport
    // for the actual pointer/capture/cancel path, even in compact captures.
    press(window, Key::Up);
    pump(650);
    let start = handle
        .translate_point(Point::new(12.0, 10.0), window)
        .ok_or("inspector header disconnected from window")?;
    let end = Point::new(start.x + 90.0, start.y + 35.0);
    window.mouse_move(start, RawInputModifiers::NONE);
    window.mouse_down(start, MouseButton::Left, RawInputModifiers::NONE);
    pump(40);
    window.mouse_move(end, RawInputModifiers::LEFT_MOUSE_BUTTON);
    pump(60);
    if MouseDevice::primary().pointer().captured().is_none() {
        return Err("dragging the inspector did not capture its pointer".into());
    }
    press(window, Key::Escape);
    if MouseDevice::primary().pointer().captured().is_some() {
        return Err("Escape did not release the inspector's captured pointer".into());
    }
    window.mouse_up(end, MouseButton::Left, RawInputModifiers::NONE);
    has_text(window, "InspectorStatus", "cancelled")?;
    idle_clock(window, "InspectorTicks")?;
    has_text(window, "InspectorTicks", "dock 0")?;
    let width = window.width();
    window.set_width(760.0);
    pump(800);
    let stage = require_control(window, "InspectorStage")?;
    let panel = require_control(window, "DocumentInspector")?;
    let origin = panel
        .translate_point(Point::new(0.0, 0.0), &stage)
        .ok_or("inspector lost its resized workspace")?;
    if origin.x < -0.5
        || origin.y < -0.5
        || origin.x + panel.bounds().width > stage.bounds().width + 0.5
    {
        return Err("inspector escaped its workspace after resizing".into());
    }
    window.set_width(width);
    pump(120);
    Ok(())
}

pub(super) fn lifecycle(window: &Window) -> Result<(), Box<dyn Error>> {
    notifications(window)?;
    let old_ticks = require_control(window, "NotificationTicks")?
        .cast::<TextBlock>()
        .unwrap();
    // Keep an external owner of the detached page. Its clock must still stop.
    let old_page = require_control(window, "NotificationWorkspace")?;
    click(window, "InteractionTabDispatch")?;
    let stopped = old_ticks.text();
    pump(250);
    if old_ticks.text() != stopped {
        return Err("notification clock kept updating after page removal".into());
    }
    if old_page.get_logical_parent().is_some() {
        return Err("navigation left the old workspace in the logical tree".into());
    }
    dispatch(window)?;
    inspector(window)?;
    // Repeated navigation exercises disposal while the previous entrance/reflow
    // remains active, not only pages whose motion has already settled.
    for _ in 0..2 {
        click(window, "InteractionTabNotifications")?;
        click(window, "NotificationReceive")?;
        click(window, "InteractionTabDispatch")?;
        has_text(window, "DispatchSummary", "4 waiting")?;
    }
    Ok(())
}
