use super::controller::{Command, Controller, Hud};
use super::{caption, icon_label};
use crate::levels::{Gravity, LEVELS, LEVEL_COUNT};
use crate::model::{Phase, MAX_AIM, MAX_POWER, MIN_AIM, MIN_POWER};
use ferroui_base::layout::{HorizontalAlignment, Orientation};
use ferroui_base::StyledElement;
use ferroui_controls::primitives::{RangeBase, ToggleButton};
use ferroui_controls::{Button, InfoBarSeverity, Symbol};
use ferroui_view::prelude::*;
use std::rc::Rc;

pub(super) fn campaign(controller: Rc<Controller>) -> Element {
    let hud = controller.hud;
    let mut row = wrap_panel().item_spacing(6.0).line_spacing(6.0);
    for (index, level) in LEVELS.iter().enumerate() {
        let select = controller.clone();
        row = row.child(
            toggle_button()
                .name(format!("FluxLevel{index}"))
                .automation_properties_name(Some(format!("Room {}: {}", index + 1, level.name)))
                .is_checked(move || hud.with(|hud| Some(hud.room == index)))
                .is_enabled(move || hud.with(|hud| index <= hud.unlocked))
                .content(text_block().text(move || {
                    hud.with(|hud| {
                        if hud.completed.get(index) == Some(&true) {
                            format!("{:02}  {}  ✓", index + 1, level.name)
                        } else {
                            format!("{:02}  {}", index + 1, level.name)
                        }
                    })
                }))
                .on(Button::click_event(), move |button, _| {
                    select.command(Command::Level(index));
                    let selected = select.hud.with_untracked(|hud| hud.room == index);
                    button.set_current_value(ToggleButton::is_checked_property(), Some(selected));
                }),
        );
    }
    row.into()
}

pub(super) fn console(controller: Rc<Controller>) -> Element {
    let hud = controller.hud;
    let aim = controller.clone();
    let power = controller.clone();
    let launch = controller.clone();
    let pause = controller.clone();
    let retry = controller.clone();
    let pulse = controller.clone();
    let next = controller.clone();
    let phase = memo(move |_| hud.with(|hud| hud.phase));
    let mut gravity = uniform_grid().columns(4).rows(1);
    for (direction, label, symbol) in [
        (Gravity::Left, "Left", Symbol::Back),
        (Gravity::Up, "Up", Symbol::Up),
        (Gravity::Down, "Down", Symbol::Download),
        (Gravity::Right, "Right", Symbol::Forward),
    ] {
        let select = controller.clone();
        gravity = gravity.child(
            toggle_button()
                .name(format!("FluxGravity{label}"))
                .margin((0.0, 0.0, 4.0, 0.0))
                .min_width(0.0)
                .horizontal_alignment(HorizontalAlignment::Stretch)
                .automation_properties_name(Some(format!("Set gravity {label}")))
                .is_checked(move || hud.with(|hud| Some(hud.gravity == direction)))
                .is_enabled(move || hud.with(|hud| hud.can_edit()))
                .content(symbol_icon().symbol(symbol).font_size(16.0))
                .on(Button::click_event(), move |button, _| {
                    select.command(Command::Gravity(direction));
                    let selected = select.hud.with_untracked(|hud| hud.gravity == direction);
                    button.set_current_value(ToggleButton::is_checked_property(), Some(selected));
                }),
        );
    }

    group_box()
        .header("Launch console")
        .content(
            stack_panel()
                .spacing(10.0)
                .child(
                    grid()
                        .column_definitions("*,Auto")
                        .child(
                            text_block()
                                .name("FluxDelivered")
                                .text(move || {
                                    hud.with(|hud| {
                                        format!("{} / {} delivered", hud.delivered, hud.goal)
                                    })
                                })
                                .dynamic_resource(
                                    StyledElement::theme_property(),
                                    "BodyStrongTextBlockStyle",
                                ),
                        )
                        .child(
                            caption("")
                                .grid_column(1)
                                .name("FluxSupply")
                                .text(move || hud.with(|hud| format!("{} left", hud.remaining))),
                        ),
                )
                .child(
                    progress_bar()
                        .minimum(0.0)
                        .maximum(move || hud.with(|hud| hud.goal as f64))
                        .value(move || hud.with(|hud| hud.delivered as f64)),
                )
                .child(
                    stack_panel()
                        .spacing(2.0)
                        .child(
                            text_block()
                                .text(move || hud.with(|hud| format!("Angle  {:+.0}°", hud.aim))),
                        )
                        .child(
                            slider()
                                .name("FluxAim")
                                .minimum(MIN_AIM as f64)
                                .maximum(MAX_AIM as f64)
                                .small_change(1.0)
                                .large_change(5.0)
                                .tick_frequency(1.0)
                                .is_snap_to_tick_enabled(true)
                                .automation_properties_name(Some(
                                    "Launch angle in degrees".to_owned(),
                                ))
                                .is_enabled(move || hud.with(|hud| hud.can_edit()))
                                .value(move || hud.with(|hud| hud.aim))
                                .on_changed(RangeBase::value_property(), move |value| {
                                    if *value != hud.with_untracked(|hud| hud.aim) {
                                        aim.command(Command::Aim(*value as f32));
                                    }
                                }),
                        ),
                )
                .child(
                    stack_panel()
                        .spacing(2.0)
                        .child(
                            text_block().text(move || {
                                hud.with(|hud| format!("Power  {:.1} m/s", hud.power))
                            }),
                        )
                        .child(
                            slider()
                                .name("FluxPower")
                                .minimum(MIN_POWER as f64)
                                .maximum(MAX_POWER as f64)
                                .small_change(0.25)
                                .large_change(1.0)
                                .tick_frequency(0.25)
                                .is_snap_to_tick_enabled(true)
                                .automation_properties_name(Some(
                                    "Launch power in metres per second".to_owned(),
                                ))
                                .is_enabled(move || hud.with(|hud| hud.can_edit()))
                                .value(move || hud.with(|hud| hud.power))
                                .on_changed(RangeBase::value_property(), move |value| {
                                    if (*value - hud.with_untracked(|hud| hud.power)).abs() > 0.0001
                                    {
                                        power.command(Command::Power(*value as f32));
                                    }
                                }),
                        ),
                )
                .child(
                    button()
                        .name("FluxLaunch")
                        .horizontal_alignment(HorizontalAlignment::Stretch)
                        .content(icon_label(Symbol::Send, "Launch capsule"))
                        .automation_properties_accelerator_key(Some("Space; F5".to_owned()))
                        .is_enabled(move || hud.with(|hud| hud.can_launch()))
                        .on_click(move |_| launch.command(Command::Launch)),
                )
                .child(
                    grid()
                        .column_definitions("*,6,*")
                        .child(
                            button()
                                .name("FluxPause")
                                .horizontal_alignment(HorizontalAlignment::Stretch)
                                .content(dynamic(move || {
                                    icon_label(
                                        if phase.get() == Phase::Paused {
                                            Symbol::Play
                                        } else {
                                            Symbol::Pause
                                        },
                                        if phase.get() == Phase::Paused {
                                            "Resume"
                                        } else {
                                            "Pause"
                                        },
                                    )
                                }))
                                .is_enabled(move || {
                                    hud.with(|hud| {
                                        matches!(hud.phase, Phase::Running | Phase::Paused)
                                    })
                                })
                                .on_click(move |_| pause.command(Command::Pause)),
                        )
                        .child(
                            button()
                                .name("FluxRetry")
                                .grid_column(2)
                                .horizontal_alignment(HorizontalAlignment::Stretch)
                                .content(icon_label(Symbol::Refresh, "Retry"))
                                .on_click(move |_| retry.command(Command::Retry)),
                        ),
                )
                .child(text_block().text("Gravity").margin((0.0, 4.0, 0.0, 0.0)))
                .child(gravity)
                .child(
                    button()
                        .name("FluxPulse")
                        .horizontal_alignment(HorizontalAlignment::Stretch)
                        .content(
                            stack_panel()
                                .orientation(Orientation::Horizontal)
                                .spacing(7.0)
                                .child(symbol_icon().symbol(Symbol::Upload).font_size(16.0))
                                .child(text_block().text(move || {
                                    hud.with(|hud| format!("Pulse · {} charges", hud.pulses))
                                })),
                        )
                        .is_enabled(move || {
                            hud.with(|hud| {
                                hud.phase == Phase::Running && hud.active > 0 && hud.pulses > 0
                            })
                        })
                        .on_click(move |_| pulse.command(Command::Pulse)),
                )
                .child(
                    button()
                        .name("FluxNext")
                        .horizontal_alignment(HorizontalAlignment::Stretch)
                        .content(icon_label(Symbol::Forward, "Next relay"))
                        .is_visible(move || {
                            hud.with(|hud| hud.phase == Phase::Won && hud.room + 1 < LEVEL_COUNT)
                        })
                        .on_click(move |_| next.command(Command::Next)),
                )
                .child(
                    caption("")
                        .text(move || hud.with(|hud| hud.hint))
                        .font_size(12.0),
                ),
        )
        .into()
}

pub(super) fn status(hud: Signal<Hud>) -> Element {
    info_bar()
        .name("FluxStatus")
        .is_open(true)
        .is_closable(false)
        .severity(move || {
            hud.with(|hud| match hud.phase {
                Phase::Won => InfoBarSeverity::Success,
                Phase::Lost => InfoBarSeverity::Warning,
                _ => InfoBarSeverity::Informational,
            })
        })
        .title(move || {
            hud.with(|hud| {
                if hud.phase == Phase::Won {
                    format!("{} · {} / 3 stars", hud.phase_label(), hud.stars)
                } else {
                    hud.phase_label().to_owned()
                }
            })
        })
        .message(move || hud.with(|hud| hud.message.clone()))
        .into()
}

pub(super) fn diagnostics(hud: Signal<Hud>) -> Element {
    expander().name("FluxDiagnostics").header(icon_label(Symbol::Setting, "Physics inspector"))
        .content(
            stack_panel().spacing(7.0).margin(12.0)
                .child(text_block().name("FluxPhase").text(move || hud.with(|hud| hud.phase_label())))
                .child(caption("").name("FluxTelemetry").text(move || hud.with(|hud| hud.telemetry.clone())))
                .child(caption("").name("FluxTicks").text(move || hud.with(|hud| format!("{} presentation frames · clock {}", hud.frames, if hud.clock { "running" } else { "idle" }))))
                .child(caption("Physics advances at a fixed 120 Hz. Scene objects retain their control identities and layout slots; motion only updates their render transforms.")),
        ).into()
}
