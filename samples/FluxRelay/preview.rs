//! Actual-control Skia captures and interaction/lifecycle assertions.
//!
//! `cargo run -p flux-relay --no-default-features --features preview
//! --bin flux-relay-preview -- dark flux-relay.png 1320 900 play`

use ferroui_base::input::{
    IPointer, Key, MouseButton, MouseDevice, PhysicalKey, RawInputModifiers,
};
use ferroui_base::media::imaging::{IBitmap, PngBitmapEncoderOptions};
use ferroui_base::styling::ThemeVariant;
use ferroui_base::threading::{Dispatcher, DispatcherFrame, DispatcherPriority, DispatcherTimer};
use ferroui_base::{Point, Ref};
use ferroui_controls::primitives::{RangeBase, ToggleButton};
use ferroui_controls::{AppBuilder, Application, Button, Control, Slider, Window};
use ferroui_platform_integration::headless::{
    FerroHeadlessPlatform, FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions,
    HeadlessWindowExtensions,
};
use ferroui_platform_integration::SkiaApplicationExtensions;
use ferroui_view::prelude::*;
use flux_relay::levels::{LEVEL_COUNT, REFERENCE_SOLUTIONS};
use flux_relay::model::{Gravity, Phase};
use flux_relay::ui::GameSession;
use std::error::Error;
use std::time::{Duration, Instant};

ferroui_markup_xaml::include_compiled_xaml!();
use compiled_markup::THEME_PARTS_FERROUI_THEMES_WINUI_WINUITHEME as THEME_PARTS;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scenario {
    Still,
    Flight,
    Victory,
    Play,
    Lifecycle,
    Campaign,
    Machine,
}

impl Scenario {
    fn parse(value: &str) -> Result<Self> {
        match value {
            "still" => Ok(Self::Still),
            "flight" => Ok(Self::Flight),
            "victory" => Ok(Self::Victory),
            "play" => Ok(Self::Play),
            "lifecycle" => Ok(Self::Lifecycle),
            "campaign" => Ok(Self::Campaign),
            "machine" => Ok(Self::Machine),
            _ => Err(
                "scenario must be still, flight, victory, play, lifecycle, campaign, or machine"
                    .into(),
            ),
        }
    }
}

fn pump(milliseconds: u64) {
    FerroHeadlessPlatform::force_render_timer_tick(1);
    let frame = DispatcherFrame::new();
    let finish = frame.clone();
    let _timer = DispatcherTimer::run_once(
        move || finish.set_continue(false),
        Duration::from_millis(milliseconds),
        DispatcherPriority::NORMAL,
    );
    Dispatcher::ui_thread().push_frame(&frame);
}

fn require_control(window: &Window, name: &str) -> Result<Ref<Control>> {
    window
        .find_descendant_of_type_where::<Control>(false, |control| {
            control.name().as_deref() == Some(name)
        })
        .ok_or_else(|| format!("missing control '{name}'").into())
}

fn click(window: &Window, name: &str) -> Result<()> {
    let button = require_control(window, name)?
        .cast::<Button>()
        .ok_or_else(|| format!("{name} is not a native Button"))?;
    if !button.is_effectively_enabled() {
        return Err(format!("{name} is disabled").into());
    }
    button.on_click();
    pump(60);
    Ok(())
}

fn pointer_click(window: &Window, name: &str) -> Result<()> {
    let control = require_control(window, name)?;
    control.bring_into_view();
    pump(60);
    let center = || {
        let bounds = control.bounds();
        control
            .translate_point(Point::new(bounds.width * 0.5, bounds.height * 0.5), window)
            .ok_or_else(|| format!("{name} is disconnected from its window"))
    };
    let trace = |event: &str, point: Point| {
        if std::env::var_os("FERROUI_FLUX_TRACE_INPUT").is_none() {
            return;
        }
        let hit = window.input_hit_test(point);
        let hit_name = hit
            .as_ref()
            .map(|hit| {
                format!(
                    "{}:{}",
                    hit.get_type().name(),
                    hit.clone()
                        .cast::<Control>()
                        .and_then(|control| control.name())
                        .unwrap_or_default()
                )
            })
            .unwrap_or_else(|| "none".to_owned());
        let captured = MouseDevice::primary().pointer().captured();
        println!(
            "Pointer {event} {name}: point={point:?}, current={:?}, hit={hit_name}, over={}, pressed={:?}, captured={}",
            center().ok(), control.is_pointer_over(),
            control.clone().cast::<Button>().map(|button| button.is_pressed()),
            captured.as_ref().is_some_and(|target| target.ptr_eq(&control)),
        );
    };
    // Headless input flushes pending dispatcher work around each event. A live
    // capsule can move during that flush, so follow its current control centre
    // instead of releasing at the old down coordinate.
    let point = center()?;
    trace("before-move", point);
    window.mouse_move(point, RawInputModifiers::NONE);
    let point = center()?;
    trace("before-down", point);
    window.mouse_down(point, MouseButton::Left, RawInputModifiers::NONE);
    trace("after-down", point);
    let point = center()?;
    trace("before-up", point);
    window.mouse_up(point, MouseButton::Left, RawInputModifiers::NONE);
    trace("after-up", point);
    pump(80);
    Ok(())
}

fn press(window: &Window, key: Key) {
    window.key_press(key, RawInputModifiers::NONE, PhysicalKey::None, None);
    window.key_release(key, RawInputModifiers::NONE, PhysicalKey::None, None);
    pump(40);
}

fn expect_phase(session: &GameSession, expected: Phase) -> Result<()> {
    let actual = session.game.borrow().phase();
    if actual != expected {
        return Err(format!("expected {expected:?}, got {actual:?}").into());
    }
    Ok(())
}

fn expect_stopped(session: &GameSession, context: &str) -> Result<()> {
    pump(60);
    let ticks = session.ticks.get();
    let elapsed = session.game.borrow().elapsed();
    pump(180);
    if session.clock_running.get()
        || session.ticks.get() != ticks
        || session.game.borrow().elapsed() != elapsed
    {
        return Err(format!("the simulation clock continued while {context}").into());
    }
    Ok(())
}

fn wait_for(session: &GameSession, description: &str, predicate: impl Fn() -> bool) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(8);
    while !predicate() {
        if Instant::now() >= deadline {
            let game = session.game.borrow();
            return Err(format!(
                "timed out waiting for {description}; phase {:?}, delivered {}/{}, message {}",
                game.phase(),
                game.delivered(),
                game.goal(),
                game.message(),
            )
            .into());
        }
        pump(40);
    }
    Ok(())
}

fn first_capsule(window: &Window) -> Result<Ref<Control>> {
    window
        .get_visual_descendants()
        .filter_map(|visual| visual.cast::<Control>())
        .find(|control| {
            control.is_effectively_visible()
                && control
                    .name()
                    .is_some_and(|name| name.starts_with("FluxCapsule"))
        })
        .ok_or_else(|| "launch did not mount a visible capsule control".into())
}

fn check_slider_keyboard(window: &Window, name: &str) -> Result<()> {
    let slider = require_control(window, name)?
        .cast::<Slider>()
        .ok_or_else(|| format!("{name} is not a native Slider"))?;
    if !slider.focus() || !slider.is_focused() {
        return Err(format!("{name} did not take keyboard focus").into());
    }
    let original = slider.value();
    press(window, Key::Right);
    if slider.value() <= original || !slider.is_focused() {
        return Err(format!("{name} did not respond to the routed Right key").into());
    }
    press(window, Key::Left);
    if (slider.value() - original).abs() > 0.001 || !require_control(window, name)?.ptr_eq(&slider)
    {
        return Err(format!("{name} changed identity or failed to restore its value").into());
    }
    Ok(())
}

/// Solve the introductory room through exactly the same launch action as a player.
fn win_first_room(window: &Window, session: &GameSession, check_motion: bool) -> Result<()> {
    expect_phase(session, Phase::Ready)?;
    expect_stopped(session, "waiting for the first launch")?;
    if check_motion {
        check_slider_keyboard(window, "FluxAim")?;
        check_slider_keyboard(window, "FluxPower")?;
    }
    pointer_click(window, "FluxLaunch")?;
    expect_phase(session, Phase::Running)?;

    if check_motion {
        let capsule = first_capsule(window)?;
        let name = capsule.name().ok_or("capsule has no stable name")?;
        let before = capsule
            .render_transform()
            .ok_or("capsule lacks a physics transform")?
            .value();
        let ticks = session.ticks.get();
        pump(120);
        let after = capsule
            .render_transform()
            .ok_or("capsule lost its physics transform")?
            .value();
        if !require_control(window, &name)?.ptr_eq(&capsule)
            || session.ticks.get() <= ticks
            || (after.m31 - before.m31).hypot(after.m32 - before.m32) < 0.5
        {
            return Err("physics did not move the retained capsule control".into());
        }
        click(window, "FluxPause")?;
        expect_phase(session, Phase::Paused)?;
        expect_stopped(session, "paused")?;
        click(window, "FluxPause")?;
        expect_phase(session, Phase::Running)?;
    }

    wait_for(session, "the first delivery", || {
        session.game.borrow().delivered() >= 1
    })?;
    let first_score = session.game.borrow().score();
    if first_score == 0 {
        return Err("a real receiver delivery did not award score".into());
    }
    while session.game.borrow().phase() != Phase::Won {
        let delivered = session.game.borrow().delivered();
        click(window, "FluxLaunch")?;
        wait_for(session, "the next receiver delivery", || {
            session.game.borrow().delivered() > delivered
        })?;
    }
    let game = session.game.borrow();
    if game.delivered() != game.goal() || game.stars() == 0 || game.highest_unlocked() < 1 {
        return Err("winning did not record the objective, rating, and next-room unlock".into());
    }
    drop(game);
    expect_stopped(session, "the room is complete")?;
    Ok(())
}

fn play(window: &Window, session: &GameSession) -> Result<()> {
    win_first_room(window, session, true)?;
    click(window, "FluxNext")?;
    if session.game.borrow().level_index() != 1 {
        return Err("Next did not enter the newly unlocked room".into());
    }
    expect_phase(session, Phase::Ready)?;

    let field = require_control(window, "FluxField0")?
        .cast::<ToggleButton>()
        .ok_or("the field switch is not a native ToggleButton")?;
    let checked = field.is_checked();
    click(window, "FluxField0")?;
    if field.is_checked() == checked {
        return Err("the magnetic field control did not change state".into());
    }
    click(window, "FluxField0")?;
    click(window, "FluxGravityLeft")?;
    if session.game.borrow().gravity() != Gravity::Left {
        return Err("the gravity control did not change the actual physics world".into());
    }
    click(window, "FluxGravityDown")?;

    click(window, "FluxLevel0")?;
    if session.game.borrow().level_index() != 0 {
        return Err("an unlocked campaign button did not select its room".into());
    }
    click(window, "FluxLevel1")?;
    pointer_click(window, "FluxLaunch")?;
    let pulses = session.game.borrow().pulses_remaining();
    click(window, "FluxPulse")?;
    if session.game.borrow().pulses_remaining() + 1 != pulses {
        return Err("a pulse did not consume its finite gameplay resource".into());
    }
    // A moving capsule remains an ordinary hit-tested Button. Exercise its
    // actual transformed hit region rather than calling that button directly.
    let capsule = first_capsule(window)?;
    let name = capsule.name().ok_or("the flying capsule has no name")?;
    let pulses = session.game.borrow().pulses_remaining();
    pointer_click(window, &name)?;
    if session.game.borrow().pulses_remaining() + 1 != pulses {
        return Err("clicking the rendered moving capsule did not trigger its pulse action".into());
    }
    click(window, "FluxPause")?;
    click(window, "FluxRetry")?;
    expect_phase(session, Phase::Ready)?;
    let game = session.game.borrow();
    if game.launched() != 0 || game.delivered() != 0 || game.active_capsules() != 0 {
        return Err("Retry did not reset the room's live physics state".into());
    }
    drop(game);
    expect_stopped(session, "the room has restarted")?;

    let app = Application::current().ok_or("no application during theme test")?;
    let initial_theme = app.actual_theme_variant();
    click(window, "FluxTheme")?;
    if app.actual_theme_variant() == initial_theme {
        return Err("theme command did not change the actual WinUI theme".into());
    }
    click(window, "FluxTheme")?;

    let width = window.width();
    let height = window.height();
    window.set_width(760.0);
    window.set_height(720.0);
    pump(180);
    let compact_field = require_control(window, "FluxFieldConsole0")?
        .cast::<ToggleButton>()
        .ok_or("the compact field control is not a native ToggleButton")?;
    if !compact_field.is_effectively_visible() {
        return Err("compact layout did not expose its full-size field controls".into());
    }
    let enabled = session.game.borrow().fields()[0].enabled;
    click(window, "FluxFieldConsole0")?;
    let scene_field = require_control(window, "FluxField0")?
        .cast::<ToggleButton>()
        .ok_or("the scene field control is not a native ToggleButton")?;
    if session.game.borrow().fields()[0].enabled == enabled
        || compact_field.is_checked() != Some(!enabled)
        || scene_field.is_checked() != Some(!enabled)
    {
        return Err("compact and scene field controls did not share the same game state".into());
    }
    click(window, "FluxFieldConsole0")?;
    let stage = require_control(window, "FluxStage")?;
    stage.bring_into_view();
    pump(60);
    let bounds = stage.bounds();
    let left = stage
        .translate_point(Point::new(0.0, 0.0), window)
        .ok_or("resized stage is disconnected")?;
    let right = stage
        .translate_point(Point::new(bounds.width, bounds.height), window)
        .ok_or("resized stage is disconnected")?;
    if !left.x.is_finite() || !right.x.is_finite() || left.x < -2.0 || right.x > 762.0 {
        return Err(
            format!("the scaled stage overflowed a compact window: {left:?} to {right:?}").into(),
        );
    }
    require_control(window, "FluxLaunch")?;
    window.set_width(width);
    window.set_height(height);
    pump(180);
    Ok(())
}

fn lifecycle(window: &Window, session: &GameSession, show_game: Signal<bool>) -> Result<()> {
    play(window, session)?;
    click(window, "FluxLaunch")?;
    expect_phase(session, Phase::Running)?;
    let content = window.content().ok_or("window has no game content")?;
    let retained = Control::from_boxed(&content).ok_or("game content is not a Control")?;
    let ticks = session.ticks.get();
    window.set_content(None);
    pump(120);
    expect_stopped(
        session,
        "the game is detached but its controls remain retained",
    )?;
    if retained.visual_parent().is_some() {
        return Err("removing game content left its visual parent attached".into());
    }
    window.set_content(Some(content));
    pump(180);
    if !session.clock_running.get() || session.ticks.get() <= ticks {
        return Err("reattaching the running game did not resume its clock".into());
    }

    // Studio navigation disposes an entire reactive page owner. Returning
    // creates a new controller/control tree around the retained game session.
    // Keep old controls alive so this verifies owner cleanup, not just Drop.
    wait_for(session, "the launch cooldown before navigation", || {
        session.game.borrow().can_launch()
    })?;
    let old_root = require_control(window, "FluxRoot")?;
    let old_capsule = first_capsule(window)?;
    let capsule_name = old_capsule
        .name()
        .ok_or("the retained capsule has no name")?;
    let old_launch = require_control(window, "FluxLaunch")?
        .cast::<Button>()
        .ok_or("the retained launch action is not a Button")?;
    if !old_launch.is_effectively_enabled() {
        return Err("the retained launch action was disabled before navigation".into());
    }
    show_game.set(false);
    pump(100);
    require_control(window, "FluxAway")?;
    expect_stopped(session, "the previous reactive page owner is disposed")?;
    if old_root.is_attached_to_visual_tree() || old_capsule.is_attached_to_visual_tree() {
        return Err("retained controls stayed attached after navigating away".into());
    }
    let (configuration, records, fields, poses, frozen_elapsed, frozen_ticks) = {
        let game = session.game.borrow();
        (
            (
                game.level_index(),
                game.aim(),
                game.power(),
                game.gravity(),
                game.launched(),
                game.delivered(),
                game.score(),
                game.pulses_remaining(),
                game.highest_unlocked(),
            ),
            game.records().to_vec(),
            game.fields()
                .iter()
                .map(|field| field.enabled)
                .collect::<Vec<_>>(),
            game.entities()
                .iter()
                .map(|entity| (entity.id, entity.position, entity.angle, entity.active))
                .collect::<Vec<_>>(),
            game.elapsed(),
            session.ticks.get(),
        )
    };
    let resumed_at = Instant::now();
    show_game.set(true);
    let remounted_poses = session
        .game
        .borrow()
        .entities()
        .iter()
        .map(|entity| (entity.id, entity.position, entity.angle, entity.active))
        .collect::<Vec<_>>();
    if remounted_poses != poses {
        return Err(
            "creating the replacement page reset or moved its retained physics bodies".into(),
        );
    }
    // Initial layout can occupy the dispatcher longer than a fixed wall-clock
    // delay. Synchronize on an actual resumed physics step, with the same
    // bounded deadline used for deliveries, instead of assuming a timer tick.
    wait_for(
        session,
        "the first physics step of the replacement page",
        || {
            session.clock_running.get()
                && session.ticks.get() > frozen_ticks
                && session.game.borrow().elapsed() > frozen_elapsed
        },
    )?;
    let new_root = require_control(window, "FluxRoot")?;
    let new_capsule = require_control(window, &capsule_name)?;
    if new_root.ptr_eq(&old_root)
        || new_capsule.ptr_eq(&old_capsule)
        || !new_capsule.is_attached_to_visual_tree()
    {
        return Err("navigation did not create a fresh presentation for the retained game".into());
    }
    {
        let game = session.game.borrow();
        let current = (
            game.level_index(),
            game.aim(),
            game.power(),
            game.gravity(),
            game.launched(),
            game.delivered(),
            game.score(),
            game.pulses_remaining(),
            game.highest_unlocked(),
        );
        let current_fields: Vec<_> = game.fields().iter().map(|field| field.enabled).collect();
        let advanced = game.elapsed() - frozen_elapsed;
        if current != configuration
            || game.records().as_slice() != records
            || current_fields != fields
        {
            return Err(
                "the new page lost room settings, campaign records or live resources".into(),
            );
        }
        if !session.clock_running.get()
            || session.ticks.get() <= frozen_ticks
            || advanced <= 0.0
            || advanced > resumed_at.elapsed().as_secs_f32() + 0.05
        {
            return Err(format!(
                "the replacement clock did not resume once, or caught up time spent away: running={}, ticks={}→{}, elapsed={:.6}→{:.6}, advanced={:.6}, wall={:.6}, phase={:?}, new_root_loaded={}, new_root_attached={}, old_root_loaded={}, old_root_attached={}, capsule_attached={}",
                session.clock_running.get(), frozen_ticks, session.ticks.get(),
                frozen_elapsed, game.elapsed(), advanced, resumed_at.elapsed().as_secs_f32(),
                game.phase(), new_root.is_loaded(), new_root.is_attached_to_visual_tree(),
                old_root.is_loaded(), old_root.is_attached_to_visual_tree(),
                new_capsule.is_attached_to_visual_tree(),
            ).into());
        }
    }
    let launched = session.game.borrow().launched();
    let phase = session.game.borrow().phase();
    old_launch.on_click();
    if session.game.borrow().launched() != launched || session.game.borrow().phase() != phase {
        return Err(
            "a retained old command still changed the game after its owner was disposed".into(),
        );
    }
    click(window, "FluxPause")?;
    expect_stopped(session, "the newly mounted game is paused")?;
    Ok(())
}

/// Configure native controls; their change handlers dispatch ordinary game
/// commands. Reference solutions describe player inputs, never body positions.
fn configure_solution(window: &Window, session: &GameSession, index: usize) -> Result<()> {
    let solution = &REFERENCE_SOLUTIONS[index];
    for (name, value) in [
        ("FluxAim", solution.aim as f64),
        ("FluxPower", solution.power as f64),
    ] {
        require_control(window, name)?
            .cast::<Slider>()
            .ok_or_else(|| format!("{name} is not a native Slider"))?
            .set_current_value(RangeBase::value_property(), value);
        pump(40);
    }
    click(window, &format!("FluxGravity{}", solution.gravity.label()))?;
    let field_count = session.game.borrow().fields().len();
    for field in 0..field_count {
        let enabled = session.game.borrow().fields()[field].enabled;
        if enabled != solution.enabled_fields.contains(&field) {
            click(window, &format!("FluxField{field}"))?;
        }
    }
    let game = session.game.borrow();
    if (game.aim() - solution.aim).abs() > 0.001
        || (game.power() - solution.power).abs() > 0.001
        || game.gravity() != solution.gravity
    {
        return Err(
            format!("room {index} controls did not apply the requested shot settings").into(),
        );
    }
    Ok(())
}

fn campaign(window: &Window, session: &GameSession, pause_final_flight: bool) -> Result<()> {
    for index in 0..LEVEL_COUNT {
        if session.game.borrow().level_index() != index {
            return Err(format!("campaign entered an unexpected room instead of {index}").into());
        }
        expect_phase(session, Phase::Ready)?;
        configure_solution(window, session, index)?;
        if pause_final_flight && index + 1 == LEVEL_COUNT {
            pointer_click(window, "FluxLaunch")?;
            pump(450);
            click(window, "FluxPause")?;
            expect_phase(session, Phase::Paused)?;
            expect_stopped(session, "the final machine is paused for capture")?;
            require_control(window, "FluxStage")?.bring_into_view();
            pump(80);
            return Ok(());
        }
        while session.game.borrow().phase() != Phase::Won {
            let delivered = session.game.borrow().delivered();
            click(window, "FluxLaunch")?;
            wait_for(session, "a campaign delivery", || {
                session.game.borrow().delivered() > delivered
            })?;
        }
        let game = session.game.borrow();
        if game.stars() != 3 || game.delivered() != game.goal() || !game.records()[index].completed
        {
            return Err(format!("room {index} did not record its clean completed run").into());
        }
        println!(
            "Verified room {}: {} / {} pts / {} stars",
            index + 1,
            game.level().name,
            game.score(),
            game.stars(),
        );
        drop(game);
        expect_stopped(session, "a campaign room is complete")?;
        if index + 1 < LEVEL_COUNT {
            click(window, "FluxNext")?;
        }
    }
    if session.game.borrow().highest_unlocked() != LEVEL_COUNT - 1 {
        return Err("the completed campaign did not retain all room unlocks".into());
    }
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let theme = args.first().map(String::as_str).unwrap_or("dark");
    if !matches!(theme, "light" | "dark") {
        return Err("theme must be light or dark".into());
    }
    let output = args.get(1).map(String::as_str).unwrap_or("flux-relay.png");
    let width: f64 = args
        .get(2)
        .map(|v| v.parse())
        .transpose()?
        .unwrap_or(1320.0);
    let height: f64 = args.get(3).map(|v| v.parse()).transpose()?.unwrap_or(900.0);
    let scenario = args
        .get(4)
        .map(|value| Scenario::parse(value))
        .transpose()?
        .unwrap_or(Scenario::Still);
    if args.len() > 5
        || !(width.is_finite() && height.is_finite() && width >= 320.0 && height >= 320.0)
    {
        return Err(
            "expected theme output.png width height [scenario], with finite dimensions >= 320"
                .into(),
        );
    }
    AppBuilder::configure::<Application>()
        .with(std::rc::Rc::new(flux_relay::font_options()))
        .use_skia()
        .use_headless(FerroHeadlessPlatformOptions {
            use_headless_drawing: false,
            should_render_on_ui_thread: true,
            use_shared_mouse_device: Some(true),
            overlay_popups: true,
            ..Default::default()
        })
        .setup_without_starting();
    let app = Application::current().ok_or("application setup failed")?;
    app.set_requested_theme_variant(Some(if theme == "dark" {
        ThemeVariant::dark()
    } else {
        ThemeVariant::light()
    }));
    app.styles()
        .add(ferroui_themes_winui::WinUITheme::with_parts(None, THEME_PARTS).as_style());
    flux_relay::install_theme_fonts(&app);
    let owner = Owner::new_root();
    let session = GameSession::new();
    let (window, show_game) = owner.with(|| {
        let show_game = signal(true);
        let page_session = session.clone();
        let window = window()
            .width(width)
            .height(height)
            .child(dynamic(move || {
                if show_game.get() {
                    flux_relay::ui::flux_relay_with_session(page_session.clone())
                } else {
                    border()
                        .name("FluxAway")
                        .child(text_block().text("Another workspace"))
                        .into()
                }
            }))
            .into_element()
            .mount()
            .cast::<Window>()
            .expect("root is a window");
        (window, show_game)
    });
    window.show();
    let result = (|| -> Result<()> {
        pump(400);
        let scenario_result = match scenario {
            Scenario::Still => Ok(()),
            Scenario::Flight => (|| {
                pointer_click(&window, "FluxLaunch")?;
                pump(450);
                click(&window, "FluxPause")?;
                expect_phase(&session, Phase::Paused)
            })(),
            Scenario::Victory => win_first_room(&window, &session, false),
            Scenario::Play => play(&window, &session),
            Scenario::Lifecycle => lifecycle(&window, &session, show_game),
            Scenario::Campaign => campaign(&window, &session, false),
            Scenario::Machine => campaign(&window, &session, true),
        };
        let capture_ticks = session.ticks.get();
        let capture_elapsed = session.game.borrow().elapsed();
        // The capture API drains pending UI/layout work and waits for rendering
        // to complete. Every successful scenario ends Ready, Paused or Won,
        // so flushing its final frame cannot advance game time.
        let frame = window
            .capture_rendered_frame()
            .ok_or("renderer produced no frame")?;
        frame.save(
            &mut std::fs::File::create(output)?,
            &PngBitmapEncoderOptions::default().into(),
        )?;
        println!("Captured Flux Relay / {theme} at {width}×{height}: {output}");
        scenario_result?;
        if session.clock_running.get()
            || session.ticks.get() != capture_ticks
            || session.game.borrow().elapsed() != capture_elapsed
        {
            return Err("flushing the final rendered frame advanced a stopped game".into());
        }
        println!("Verified Flux Relay scenario: {scenario:?}");
        Ok(())
    })();
    window.close();
    pump(80);
    let stopped = expect_stopped(&session, "the game window is closed");
    owner.dispose();
    result?;
    stopped
}
