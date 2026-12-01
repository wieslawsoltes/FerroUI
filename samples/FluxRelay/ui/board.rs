//! A fixed coordinate root containing ordinary FerroUI controls. The Viewbox
//! scales the whole tree, so layout, rendering, and input share one transform.

use super::controller::{Command, Controller, SCALE};
use super::{caption, card, icon_label};
use crate::levels::{FieldKind, WORLD_HEIGHT, WORLD_WIDTH};
use crate::model::{EntityKind, EntityView};
use ferroui_base::layout::{HorizontalAlignment, VerticalAlignment};
use ferroui_base::media::{ITransform, MatrixTransform, Stretch};
use ferroui_base::{Matrix, Ref, RelativePoint};
use ferroui_controls::primitives::ToggleButton;
use ferroui_controls::{Border, Button, ClickMode, Symbol};
use ferroui_view::prelude::*;
use std::rc::Rc;

pub(super) fn build(controller: Rc<Controller>, field_console_visible: Signal<bool>) -> Element {
    controller.clear_bindings();
    let hud = controller.hud;
    let (entities, fields, launcher) = {
        let game = controller.session.game.borrow();
        (
            game.entities().to_vec(),
            game.fields().to_vec(),
            game.level().launcher,
        )
    };
    let width = WORLD_WIDTH as f64 * SCALE;
    let height = WORLD_HEIGHT as f64 * SCALE;
    let mut stage = canvas()
        .name("FluxStage")
        .width(width)
        .height(height)
        .clip_to_bounds(true);

    // Grid lines are lightweight Border controls, not a bespoke drawing layer.
    for x in 1..WORLD_WIDTH as usize {
        stage = stage.child(
            border()
                .canvas_left(x as f64 * SCALE)
                .width(1.0)
                .height(height)
                .opacity(0.22)
                .is_hit_test_visible(false)
                .dynamic_resource(Border::background_property(), "CardStrokeColorDefaultBrush"),
        );
    }
    for y in 1..WORLD_HEIGHT as usize {
        stage = stage.child(
            border()
                .canvas_top(y as f64 * SCALE)
                .height(1.0)
                .width(width)
                .opacity(0.22)
                .is_hit_test_visible(false)
                .dynamic_resource(Border::background_property(), "CardStrokeColorDefaultBrush"),
        );
    }

    for field in &fields {
        let id = field.id;
        let diameter = field.radius as f64 * SCALE * 2.0;
        stage = stage.child(
            border()
                .name(format!("FluxFieldRange{id}"))
                .canvas_left((field.position.x - field.radius) as f64 * SCALE)
                .canvas_top((field.position.y - field.radius) as f64 * SCALE)
                .width(diameter)
                .height(diameter)
                .corner_radius(if field.kind == FieldKind::Wind {
                    0.0
                } else {
                    diameter * 0.5
                })
                .border_thickness(1.0)
                .is_hit_test_visible(false)
                .opacity(move || {
                    hud.with(|hud| {
                        if hud.fields.get(id) == Some(&true) {
                            0.55
                        } else {
                            0.18
                        }
                    })
                })
                .dynamic_resource(
                    Border::background_property(),
                    "SubtleFillColorSecondaryBrush",
                )
                .dynamic_resource(
                    Border::border_brush_property(),
                    "AccentFillColorDefaultBrush",
                ),
        );
    }

    for entity in entities {
        stage = stage.child(body_control(controller.clone(), entity));
    }

    for field in &fields {
        let command = controller.clone();
        let id = field.id;
        let symbol = match field.kind {
            FieldKind::Attract => Symbol::Download,
            FieldKind::Repel => Symbol::Upload,
            FieldKind::Wind => Symbol::Forward,
        };
        stage = stage.child(
            toggle_button()
                .name(format!("FluxField{id}"))
                .canvas_left(field.position.x as f64 * SCALE - 58.0)
                .canvas_top(field.position.y as f64 * SCALE - 24.0)
                .width(116.0)
                .height(48.0)
                .automation_properties_name(Some(format!(
                    "Toggle {} field",
                    field.label.to_lowercase()
                )))
                .content(icon_label(symbol, field.label))
                .is_enabled(move || hud.with(|hud| hud.can_edit()))
                .is_checked(move || hud.with(|hud| Some(hud.fields.get(id) == Some(&true))))
                .on(Button::click_event(), move |button, _| {
                    command.command(Command::Field(id));
                    let enabled = command
                        .hud
                        .with_untracked(|hud| hud.fields.get(id) == Some(&true));
                    button.set_current_value(ToggleButton::is_checked_property(), Some(enabled));
                }),
        );
    }

    // A real launcher button and a native icon show the configured initial direction.
    let fire = controller.clone();
    let aim = memo(move |_| hud.with(|hud| hud.aim));
    stage = stage
        .child(
            symbol_icon()
                .symbol(Symbol::Forward)
                .font_size(26.0)
                .canvas_left(move || {
                    launcher.x as f64 * SCALE + 90.0 * aim.get().to_radians().cos() - 14.0
                })
                .canvas_top(move || {
                    launcher.y as f64 * SCALE + 90.0 * aim.get().to_radians().sin() - 14.0
                })
                .width(28.0)
                .height(28.0)
                .render_transform_origin(RelativePoint::CENTER)
                .is_hit_test_visible(false)
                .render_transform(move || {
                    let transform = MatrixTransform::with_matrix(Matrix::create_rotation(
                        aim.get().to_radians(),
                    ));
                    let value: Rc<dyn ITransform> = (&transform).into();
                    Some(value)
                }),
        )
        .child(
            button()
                .name("FluxLauncher")
                .canvas_left(launcher.x as f64 * SCALE - 58.0)
                .canvas_top(launcher.y as f64 * SCALE - 24.0)
                .width(116.0)
                .height(48.0)
                .content(icon_label(Symbol::Send, "LAUNCH"))
                .automation_properties_name(Some("Launch a capsule into the chamber".to_owned()))
                .is_enabled(move || hud.with(|hud| hud.can_launch()))
                .on_click(move |_| fire.command(Command::Launch)),
        )
        .child(
            caption("CHAMBER / 18 × 10 m")
                .canvas_left(24.0)
                .canvas_top(18.0)
                .font_size(11.0)
                .is_hit_test_visible(false),
        )
        .child(
            caption("")
                .name("FluxChamberGravity")
                .canvas_left(width - 210.0)
                .canvas_top(18.0)
                .width(186.0)
                .horizontal_alignment(HorizontalAlignment::Right)
                .text(move || {
                    hud.with(|hud| format!("GRAVITY / {}", hud.gravity.label().to_uppercase()))
                })
                .font_size(11.0)
                .is_hit_test_visible(false),
        );

    let chamber = card()
        .name("FluxChamber")
        .clip_to_bounds(true)
        .vertical_alignment(VerticalAlignment::Top)
        .child(
            viewbox()
                .stretch(Stretch::Uniform)
                .max_height(height)
                .horizontal_alignment(HorizontalAlignment::Center)
                .vertical_alignment(VerticalAlignment::Top)
                .child(stage),
        );

    let mut field_switches = wrap_panel().item_spacing(6.0).line_spacing(6.0);
    for field in fields {
        let command = controller.clone();
        let id = field.id;
        field_switches = field_switches.child(
            toggle_button()
                .name(format!("FluxFieldConsole{id}"))
                .content(field.label)
                .min_height(40.0)
                .automation_properties_name(Some(format!(
                    "Toggle {} field",
                    field.label.to_lowercase()
                )))
                .is_checked(move || hud.with(|hud| Some(hud.fields.get(id) == Some(&true))))
                .is_enabled(move || hud.with(|hud| hud.can_edit()))
                .on(Button::click_event(), move |button, _| {
                    command.command(Command::Field(id));
                    let enabled = command
                        .hud
                        .with_untracked(|hud| hud.fields.get(id) == Some(&true));
                    button.set_current_value(ToggleButton::is_checked_property(), Some(enabled));
                }),
        );
    }
    stack_panel()
        .spacing(12.0)
        .child(chamber)
        .child(
            group_box()
                .name("FluxCompactFields")
                .header("Field switches")
                .is_visible(move || field_console_visible.get())
                .content(
                    stack_panel()
                        .spacing(10.0)
                        .child(field_switches)
                        .child(text_block().text(move || hud.with(|hud| hud.phase_label())))
                        .child(caption("").text(move || hud.with(|hud| hud.message.clone()))),
                ),
        )
        .into()
}

fn body_control(controller: Rc<Controller>, entity: EntityView) -> Element {
    let width = entity.size.x as f64 * SCALE;
    let height = entity.size.y as f64 * SCALE;
    let hud = controller.hud;
    match entity.kind {
        EntityKind::Capsule => {
            let attach = controller.clone();
            let pulse = controller;
            button()
                .name(format!("FluxCapsule{}", entity.id))
                // Activate at contact: a moving target may have left the pointer
                // by release. This retains the native Button input/keyboard path.
                .click_mode(ClickMode::Press)
                .width(width)
                .height(height)
                .min_width(0.0)
                .min_height(0.0)
                .corner_radius(width * 0.5)
                .padding(0.0)
                .content(symbol_icon().symbol(Symbol::Favorite).font_size(16.0))
                .automation_properties_name(Some(format!(
                    "Flying capsule {}. Activate to pulse.",
                    entity.id - 99
                )))
                .with(move |target: &Ref<Button>| attach.bind(entity, target.clone().upcast()))
                .on_click(move |_| pulse.command(Command::Pulse))
                .into()
        }
        EntityKind::Receiver => {
            let attach = controller;
            card()
                .name("FluxReceiver")
                .width(width)
                .height(height)
                .padding(8.0)
                .border_thickness(2.0)
                .dynamic_resource(
                    Border::border_brush_property(),
                    "AccentFillColorDefaultBrush",
                )
                .with(move |target: &Ref<Border>| attach.bind(entity, target.clone().upcast()))
                .child(
                    stack_panel()
                        .spacing(7.0)
                        .vertical_alignment(VerticalAlignment::Center)
                        .child(symbol_icon().symbol(Symbol::Download).font_size(22.0))
                        .child(
                            text_block()
                                .text("RECEIVER")
                                .font_size(11.0)
                                .horizontal_alignment(HorizontalAlignment::Center),
                        )
                        .child(
                            text_block()
                                .name("FluxReceiverProgress")
                                .text(move || {
                                    hud.with(|hud| format!("{} / {}", hud.delivered, hud.goal))
                                })
                                .horizontal_alignment(HorizontalAlignment::Center),
                        )
                        .child(
                            progress_bar()
                                .minimum(0.0)
                                .maximum(move || hud.with(|hud| hud.goal as f64))
                                .value(move || hud.with(|hud| hud.delivered as f64))
                                .height(4.0),
                        ),
                )
                .into()
        }
        EntityKind::Bumper => {
            let attach = controller;
            let bumper = card()
                .name(format!("FluxBumper{}", entity.id))
                .width(width)
                .height(height)
                .corner_radius(width * 0.5)
                .border_thickness(2.0)
                .with(move |target: &Ref<Border>| attach.bind(entity, target.clone().upcast()));
            if width >= 36.0 {
                bumper
                    .child(symbol_icon().symbol(Symbol::Sync).font_size(20.0))
                    .into()
            } else {
                bumper.into()
            }
        }
        EntityKind::Platform | EntityKind::Rotor => {
            let attach = controller;
            let moving = entity.kind == EntityKind::Rotor;
            let surface = card()
                .name(format!("FluxBody{}", entity.id))
                .width(width)
                .height(height)
                .corner_radius(3.0)
                .dynamic_resource(
                    Border::background_property(),
                    if moving {
                        "AccentFillColorDefaultBrush"
                    } else {
                        "SystemFillColorSolidNeutralBrush"
                    },
                )
                .with(move |target: &Ref<Border>| attach.bind(entity, target.clone().upcast()));
            if width >= 60.0 && height >= 20.0 && !entity.label.is_empty() {
                surface
                    .child(
                        text_block()
                            .text(entity.label)
                            .font_size(10.0)
                            .horizontal_alignment(HorizontalAlignment::Center)
                            .vertical_alignment(VerticalAlignment::Center),
                    )
                    .into()
            } else {
                surface.into()
            }
        }
    }
}
