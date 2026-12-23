//! Flux Relay is a control tree: even the moving capsules are ordinary buttons.
//! Physics owns their render transforms, never their per-frame layout slots.

mod board;
mod controller;
mod panels;

use crate::model::Game;
use controller::{Command, Controller};
use ferroui_base::input::Key;
use ferroui_base::layout::{HorizontalAlignment, Orientation, VerticalAlignment};
use ferroui_base::media::TextWrapping;
use ferroui_base::styling::ThemeVariant;
use ferroui_base::StyledElement;
use ferroui_controls::primitives::ScrollBarVisibility;
use ferroui_controls::{Application, Border, Dock, Symbol, TextBlock, TextBox};
use ferroui_view::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The same session is used by the desktop app and real-control headless scenarios.
/// These probes do not provide a second gameplay path: all game rules live in `Game`.
#[derive(Clone)]
pub struct GameSession {
    pub game: Rc<RefCell<Game>>,
    pub ticks: Rc<Cell<u64>>,
    pub clock_running: Rc<Cell<bool>>,
}

impl GameSession {
    pub fn new() -> Self {
        Self {
            game: Rc::new(RefCell::new(Game::new())),
            ticks: Rc::new(Cell::new(0)),
            clock_running: Rc::new(Cell::new(false)),
        }
    }
}

impl Default for GameSession {
    fn default() -> Self {
        Self::new()
    }
}

pub fn flux_relay() -> Element {
    flux_relay_with_session(GameSession::new())
}

/// Builds standalone content without creating a window or installing a theme.
pub fn flux_relay_with_session(session: GameSession) -> Element {
    let controller = Controller::new(session);
    let hud = controller.hud;
    let compact = signal(false);
    let field_console_visible = signal(false);
    let theme_dark = signal(
        Application::current()
            .and_then(|app| app.actual_theme_variant())
            .is_none_or(|theme| theme == ThemeVariant::dark()),
    );
    let start = controller.clone();
    let stop = controller.clone();
    let cleanup = controller.clone();
    on_cleanup(move || cleanup.dispose());
    let keyboard = controller.clone();
    let stage = controller.clone();
    let revision = controller.revision;

    let header = grid()
        .column_definitions("*,Auto")
        .child(
            stack_panel()
                .spacing(3.0)
                .child(
                    stack_panel()
                        .orientation(Orientation::Horizontal)
                        .spacing(10.0)
                        .child(symbol_icon().symbol(Symbol::Switch).font_size(28.0))
                        .child(title("Flux Relay")),
                )
                .child(caption(
                    "A magnetic puzzle. Build momentum. Find your route.",
                )),
        )
        .child(
            button()
                .name("FluxTheme")
                .grid_column(1)
                .vertical_alignment(VerticalAlignment::Top)
                .automation_properties_name(Some("Switch light and dark theme".to_owned()))
                .content(dynamic(move || {
                    icon_label(
                        Symbol::PreviewLink,
                        if theme_dark.get() {
                            "Light theme"
                        } else {
                            "Dark theme"
                        },
                    )
                }))
                .on_click(move |_| {
                    let dark = Application::current()
                        .and_then(|app| app.actual_theme_variant())
                        .is_some_and(|theme| theme != ThemeVariant::dark());
                    theme_dark.set(dark);
                    if let Some(app) = Application::current() {
                        app.set_requested_theme_variant(Some(if dark {
                            ThemeVariant::dark()
                        } else {
                            ThemeVariant::light()
                        }));
                    }
                }),
        );

    let chamber_heading = grid()
        .column_definitions("*,Auto")
        .margin((0.0, 4.0, 0.0, 0.0))
        .child(
            stack_panel()
                .spacing(3.0)
                .child(
                    text_block()
                        .name("FluxRoomTitle")
                        .text(move || hud.with(|value| value.room_title.clone()))
                        .dynamic_resource(
                            StyledElement::theme_property(),
                            "SubtitleTextBlockStyle",
                        ),
                )
                .child(caption("").text(move || hud.with(|value| value.subtitle))),
        )
        .child(
            stack_panel()
                .grid_column(1)
                .spacing(2.0)
                .horizontal_alignment(HorizontalAlignment::Right)
                .child(
                    text_block()
                        .name("FluxScore")
                        .text(move || hud.with(|value| format!("{} pts", value.score)))
                        .dynamic_resource(
                            StyledElement::theme_property(),
                            "BodyStrongTextBlockStyle",
                        ),
                )
                .child(caption("").text(move || hud.with(|value| value.best.clone()))),
        );

    let chamber = grid()
        .row_definitions("Auto,Auto")
        .set(GridDefinitionsText::columns_property(), move || {
            Some(if compact.get() { "*" } else { "*,16,260" }.to_owned())
        })
        .child(dynamic(move || {
            revision.get();
            board::build(stage.clone(), field_console_visible)
        }))
        .child(
            border()
                .grid_column(move || if compact.get() { 0 } else { 2 })
                .grid_row(move || if compact.get() { 1 } else { 0 })
                .margin(move || {
                    if compact.get() {
                        ferroui_base::Thickness::new(0.0, 16.0, 0.0, 0.0)
                    } else {
                        ferroui_base::Thickness::uniform(0.0)
                    }
                })
                .child(panels::console(controller.clone())),
        );

    let help = expander()
        .name("FluxHelp")
        .header(icon_label(Symbol::Help, "How to play"))
        .content(
            stack_panel()
                .spacing(8.0)
                .margin(12.0)
                .child(caption("Deliver enough capsules to the receiver before your launch supply runs out. Set angle and power, then launch. A capsule must physically enter the receiver to count."))
                .child(caption("The outlines mark field influence. Tap a field switch to turn attraction, repulsion, or wind on and off, even during flight. Change gravity to bend the whole route; Pulse spends one reserve charge to lift active capsules."))
                .child(caption("F5: launch · P or Escape: pause/resume · R: retry · N: next completed room. Space activates the focused control, or launches when unhandled. Sliders keep their normal arrow-key behavior. Press a flying capsule to use Pulse.")),
        );

    dock_panel()
        .name("FluxRoot")
        .clip_to_bounds(true)
        .on_loaded(move |_| start.set_mounted(true))
        .on_unloaded(move |_| stop.set_mounted(false))
        .on_changed(
            ThemeVariant::actual_theme_variant_property(),
            move |theme| {
                theme_dark.set_if_changed(
                    theme
                        .as_ref()
                        .is_none_or(|theme| *theme == ThemeVariant::dark()),
                );
            },
        )
        .on_key_down(move |event| {
            if event.handled() {
                return;
            }
            // Keep normal editing if an embedding app adds a text editor. The
            // routed source may be an inner template control of the TextBox.
            let mut source = event
                .source()
                .and_then(|source| source.cast::<StyledElement>());
            while let Some(element) = source {
                if element.clone().cast::<TextBox>().is_some() {
                    return;
                }
                source = element.parent();
            }
            let command = match event.key {
                Key::Space | Key::F5 => Some(Command::Launch),
                Key::P | Key::Escape => Some(Command::Pause),
                Key::R => Some(Command::Retry),
                Key::N => Some(Command::Next),
                _ => None,
            };
            if let Some(command) = command {
                keyboard.command(command);
                event.set_handled(true);
            }
        })
        .child(
            border()
                .dock_panel_dock(Dock::Bottom)
                .padding((24.0, 8.0, 24.0, 10.0))
                .child(
                    caption("FerroUI Physics  /  live controls, real collisions")
                        .horizontal_alignment(HorizontalAlignment::Center),
                ),
        )
        .child(
            scroll_viewer()
                .horizontal_scroll_bar_visibility(ScrollBarVisibility::Disabled)
                .vertical_scroll_bar_visibility(ScrollBarVisibility::Auto)
                .content(
                    stack_panel()
                        .max_width(1320.0)
                        .margin((24.0, 20.0, 24.0, 12.0))
                        .spacing(14.0)
                        .on_size_changed(move |event| {
                            let width = event.new_size().width;
                            // Keep the launch console beside the board at the
                            // supported desktop minimum. Scaled field nodes get
                            // matching full-size switches below the smaller board.
                            compact.set_if_changed(width < 650.0);
                            field_console_visible.set_if_changed((650.0..970.0).contains(&width));
                        })
                        .child(header)
                        .child(panels::campaign(controller.clone()))
                        .child(chamber_heading)
                        .child(chamber)
                        .child(panels::status(hud))
                        .child(help)
                        .child(panels::diagnostics(hud)),
                ),
        )
        .into()
}

fn title(text: &'static str) -> El<TextBlock> {
    text_block()
        .text(text)
        .dynamic_resource(StyledElement::theme_property(), "TitleTextBlockStyle")
}

fn caption(text: &'static str) -> El<TextBlock> {
    text_block()
        .text(text)
        .text_wrapping(TextWrapping::Wrap)
        .dynamic_resource(
            TextBlock::foreground_property(),
            "TextFillColorSecondaryBrush",
        )
}

fn card() -> El<Border> {
    border()
        .border_thickness(1.0)
        .corner_radius(8.0)
        .dynamic_resource(
            Border::background_property(),
            "CardBackgroundFillColorDefaultBrush",
        )
        .dynamic_resource(
            Border::border_brush_property(),
            "CardStrokeColorDefaultBrush",
        )
}

fn icon_label(symbol: Symbol, label: &'static str) -> Element {
    stack_panel()
        .orientation(Orientation::Horizontal)
        .spacing(7.0)
        .vertical_alignment(VerticalAlignment::Center)
        .child(symbol_icon().symbol(symbol).font_size(16.0))
        .child(
            text_block()
                .text(label)
                .vertical_alignment(VerticalAlignment::Center),
        )
        .into()
}
