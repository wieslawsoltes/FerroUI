//! Reproducible headless captures of the actual WinUI 3 sample, rendered by Skia.
//! `cargo run -p physics-sandbox --no-default-features --features preview --bin physics-studio-preview -- ui dark preview.png 1280 800`
//! Optional final argument exercises editor input, dialogs, data, or live UI trees.

use ferroui_base::input::{Key, PhysicalKey, RawInputModifiers};
use ferroui_base::media::imaging::{IBitmap, PngBitmapEncoderOptions};
use ferroui_base::styling::ThemeVariant;
use ferroui_base::threading::{Dispatcher, DispatcherFrame, DispatcherPriority, DispatcherTimer};
use ferroui_base::Ref;
use ferroui_controls::{
    AppBuilder, Application, Canvas, CheckBox, ComboBox, ContentDialog, Control, Expander, ListBox,
    NumberBox, TextBox, Window,
};
use ferroui_platform_integration::headless::{
    FerroHeadlessPlatform, FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions,
    HeadlessWindowExtensions,
};
use ferroui_platform_integration::SkiaApplicationExtensions;
use ferroui_view::prelude::*;
use std::error::Error;
use std::time::Duration;

mod preview_ribbon;
mod preview_tree;

ferroui_markup_xaml::include_compiled_xaml!();
use compiled_markup::THEME_PARTS_FERROUI_THEMES_WINUI_WINUITHEME as THEME_PARTS;

#[derive(Clone, Copy, Debug)]
enum Scenario {
    Search,
    Find,
    Context,
    Insert,
    Lifecycle,
    Properties,
    Defaults,
    Import,
    Diagnostics,
    Outputs,
    Ribbon,
    RibbonSearch,
    RibbonLayout,
    TreeDispatch,
    TreeNotifications,
    TreeInspector,
    TreeLifecycle,
}

impl Scenario {
    fn parse(value: &str) -> Result<Self, Box<dyn Error>> {
        match value {
            "search" => Ok(Self::Search),
            "find" => Ok(Self::Find),
            "context" => Ok(Self::Context),
            "insert" => Ok(Self::Insert),
            "lifecycle" => Ok(Self::Lifecycle),
            "properties" => Ok(Self::Properties),
            "defaults" => Ok(Self::Defaults),
            "import" => Ok(Self::Import),
            "diagnostics" => Ok(Self::Diagnostics),
            "outputs" => Ok(Self::Outputs),
            "ribbon" => Ok(Self::Ribbon),
            "ribbon-search" => Ok(Self::RibbonSearch),
            "ribbon-layout" => Ok(Self::RibbonLayout),
            "tree-dispatch" => Ok(Self::TreeDispatch),
            "tree-notifications" => Ok(Self::TreeNotifications),
            "tree-inspector" => Ok(Self::TreeInspector),
            "tree-lifecycle" => Ok(Self::TreeLifecycle),
            _ => Err(format!(
                "unknown preview scenario '{value}'; expected an editor scenario or tree-dispatch, tree-notifications, tree-inspector, tree-lifecycle"
            )
            .into()),
        }
    }
}

/// Advance real timers and rendering without waiting for an animated page to become idle.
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

fn find_control(window: &Window, name: &str) -> Option<Ref<Control>> {
    window.find_descendant_of_type_where::<Control>(false, |control| {
        control.name().as_deref() == Some(name)
    })
}

fn require_control(window: &Window, name: &str) -> Result<Ref<Control>, Box<dyn Error>> {
    find_control(window, name).ok_or_else(|| {
        format!("preview scenario could not find '{name}' in the rendered UI").into()
    })
}

fn press(window: &Window, key: Key) {
    press_with_modifiers(window, key, RawInputModifiers::NONE);
}

fn press_with_modifiers(window: &Window, key: Key, modifiers: RawInputModifiers) {
    window.key_press(key, modifiers, PhysicalKey::None, None);
    window.key_release(key, modifiers, PhysicalKey::None, None);
}

fn search_input(window: &Window) -> Result<Ref<TextBox>, Box<dyn Error>> {
    let input = require_control(window, "GraphSearchInput")?
        .cast::<TextBox>()
        .ok_or("GraphSearchInput is not a TextBox")?;
    let count = window
        .get_visual_descendants()
        .filter_map(|visual| visual.cast::<Control>())
        .filter(|control| control.name().as_deref() == Some("GraphSearchInput"))
        .count();
    if count != 1 {
        return Err(format!("expected one graph search input, found {count}").into());
    }
    if !input.is_focused() {
        return Err("the graph search input did not receive keyboard focus".into());
    }
    Ok(input)
}

fn verify_search_query(window: &Window) -> Result<Ref<TextBox>, Box<dyn Error>> {
    let input = search_input(window)?;
    let mut typed = String::new();
    for character in "slider".chars() {
        typed.push(character);
        window.key_text_input(&character.to_string());
        pump(25);
        let current = require_control(window, "GraphSearchInput")?;
        if !current.ptr_eq(&input) {
            return Err("typing replaced the graph search TextBox instead of preserving it".into());
        }
        if !input.is_focused() || input.text().as_deref() != Some(typed.as_str()) {
            return Err(format!("graph search lost focus or text while typing '{typed}'").into());
        }
    }
    let results = require_control(window, "GraphSearchResults")?
        .cast::<ListBox>()
        .ok_or("GraphSearchResults is not a ListBox")?;
    if results.item_count() == 0 || results.selected_index() < 0 {
        return Err("the graph search has no selected result for 'slider'".into());
    }
    if results.item_count() > 1 {
        let first = results.selected_index();
        press(window, Key::Down);
        pump(25);
        if results.selected_index() != first + 1 {
            return Err("Down did not select the next graph search result".into());
        }
        press(window, Key::Up);
        pump(25);
        if results.selected_index() != first {
            return Err("Up did not restore the previous graph search result".into());
        }
    }
    Ok(input)
}

fn require_dismissed(
    window: &Window,
    canvas: &Control,
    action: &str,
) -> Result<(), Box<dyn Error>> {
    if find_control(window, "GraphSearchInput").is_some() {
        return Err(format!("{action} did not close graph search").into());
    }
    if !canvas.is_focused() {
        return Err(format!("{action} did not restore graph keyboard focus").into());
    }
    Ok(())
}

fn run_scenario(window: &Window, scenario: Scenario) -> Result<(), Box<dyn Error>> {
    match scenario {
        Scenario::TreeDispatch => return preview_tree::dispatch(window),
        Scenario::TreeNotifications => return preview_tree::notifications(window),
        Scenario::TreeInspector => return preview_tree::inspector(window),
        Scenario::TreeLifecycle => return preview_tree::lifecycle(window),
        _ => {}
    }
    if matches!(scenario, Scenario::Outputs) {
        return run_outputs_scenario(window);
    }
    let canvas = require_control(window, "GraphCanvas")?;
    if !canvas.focus() || !canvas.is_focused() {
        return Err("GraphCanvas could not take keyboard focus; show the Edit graph view".into());
    }
    let nodes = canvas
        .visual_parent()
        .and_then(|parent| {
            parent.find_descendant_of_type_where::<Canvas>(false, |canvas| {
                canvas.render_transform().is_some()
            })
        })
        .ok_or("preview scenario could not find the transformed graph node canvas")?;
    let initial_count = nodes.children().count();
    match scenario {
        Scenario::Ribbon => return preview_ribbon::commands(window, &canvas, &nodes),
        Scenario::RibbonSearch => return preview_ribbon::search(window, &canvas, &nodes),
        Scenario::RibbonLayout => return preview_ribbon::layout(window, &canvas),
        Scenario::Defaults => {
            run_defaults_scenario(window, &canvas)?;
            if nodes.children().count() != initial_count + 1 {
                return Err(
                    "the input-default workflow changed an unexpected number of components".into(),
                );
            }
            return Ok(());
        }
        Scenario::Import | Scenario::Diagnostics => {
            run_import_scenario(
                window,
                &canvas,
                &nodes,
                matches!(scenario, Scenario::Diagnostics),
            )?;
            return Ok(());
        }
        _ => {}
    }
    if matches!(scenario, Scenario::Properties) {
        run_properties_scenario(window, &canvas)?;
        if nodes.children().count() != initial_count {
            return Err("editing properties or restoring history changed the node count".into());
        }
        return Ok(());
    }
    press(
        window,
        match scenario {
            Scenario::Find => Key::F3,
            Scenario::Context => Key::Space,
            Scenario::Search | Scenario::Insert | Scenario::Lifecycle => Key::F4,
            Scenario::Properties
            | Scenario::Defaults
            | Scenario::Import
            | Scenario::Diagnostics
            | Scenario::Outputs
            | Scenario::Ribbon
            | Scenario::RibbonSearch
            | Scenario::RibbonLayout
            | Scenario::TreeDispatch
            | Scenario::TreeNotifications
            | Scenario::TreeInspector
            | Scenario::TreeLifecycle => unreachable!(),
        },
    );
    pump(100);
    if matches!(scenario, Scenario::Context) {
        let menu = canvas
            .context_menu()
            .ok_or("GraphCanvas has no native context menu")?;
        let host = menu
            .popup_host()
            .ok_or("Space did not create the graph's native context-menu host")?;
        let host = host.as_control();
        if !menu.is_open()
            || !host.is_effectively_visible()
            || !window.is_visual_ancestor_of(&host)
            || host.bounds().width <= 0.0
            || host.bounds().height <= 0.0
        {
            return Err("the native context menu is not visible in the captured window".into());
        }
        return Ok(());
    }

    let input = verify_search_query(window)?;
    if matches!(scenario, Scenario::Insert) {
        press(window, Key::Return);
        pump(120);
        require_dismissed(window, &canvas, "component insertion")?;
        if nodes.children().count() != initial_count + 1 {
            return Err("Enter did not add exactly one component to the graph canvas".into());
        }
    } else if matches!(scenario, Scenario::Lifecycle) {
        press(window, Key::Escape);
        pump(100);
        require_dismissed(window, &canvas, "Escape")?;

        press(window, Key::F4);
        pump(100);
        let reopened = search_input(window)?;
        if reopened.ptr_eq(&input) || reopened.text().is_some_and(|text| !text.is_empty()) {
            return Err("reopening component search did not create a fresh empty input".into());
        }

        if !canvas.focus() {
            return Err("GraphCanvas could not receive the Find command".into());
        }
        press(window, Key::F3);
        pump(100);
        let replacement = search_input(window)?;
        if replacement.ptr_eq(&reopened)
            || replacement.placeholder_text().as_deref()
                != Some("Name, nickname, node ID, text, or error…")
        {
            return Err("Find did not replace the open component-search popup".into());
        }
        verify_search_query(window)?;
        press(window, Key::Return);
        pump(120);
        require_dismissed(window, &canvas, "Find confirmation")?;
        if nodes.children().count() != initial_count {
            return Err("search cancellation or Find changed the graph's node count".into());
        }
    }
    Ok(())
}

fn parameter_number(window: &Window, name: &str) -> Result<Ref<NumberBox>, Box<dyn Error>> {
    require_control(window, name)?
        .cast::<NumberBox>()
        .ok_or_else(|| format!("{name} is not a native NumberBox").into())
}

fn activate(window: &Window, control: &Control) -> Result<(), Box<dyn Error>> {
    control.bring_into_view();
    if !control.is_enabled() || !control.focus() {
        return Err(format!(
            "control {:?} could not receive keyboard activation",
            control.name()
        )
        .into());
    }
    press(window, Key::Space);
    pump(120);
    Ok(())
}

fn run_defaults_scenario(window: &Window, canvas: &Control) -> Result<(), Box<dyn Error>> {
    press(window, Key::F4);
    pump(80);
    search_input(window)?;
    window.key_text_input("Addition");
    pump(60);
    press(window, Key::Return);
    pump(100);
    press(window, Key::F2);
    pump(100);
    require_control(window, "GraphInputDefaults")?
        .cast::<Expander>()
        .ok_or("Input defaults is not a native Expander")?
        .set_is_expanded(true);
    pump(80);
    let original = parameter_number(window, "GraphInputValue0")?.value();
    parameter_number(window, "GraphInputValue0")?.set_numeric_value(7.125);
    pump(60);
    activate(window, &*require_control(window, "GraphInputApply0")?)?;
    if parameter_number(window, "GraphInputValue0")?.value() != 7.125 {
        return Err("Apply did not retain the precise input default".into());
    }
    let output = require_control(window, "GraphSelectionOutput")?
        .cast::<TextBox>()
        .ok_or("Selection output is not a native TextBox")?
        .text()
        .unwrap_or_default();
    if !output.contains("8.125") {
        return Err(
            format!("changing the input default did not evaluate Addition: {output}").into(),
        );
    }
    if !canvas.is_focused() {
        return Err(
            "Apply did not restore keyboard focus after rebuilding the input editor".into(),
        );
    }
    press_with_modifiers(window, Key::Z, RawInputModifiers::CONTROL);
    pump(100);
    if parameter_number(window, "GraphInputValue0")?.value() != original {
        return Err("Undo did not restore the built-in default".into());
    }
    press_with_modifiers(
        window,
        Key::Z,
        RawInputModifiers::CONTROL | RawInputModifiers::SHIFT,
    );
    pump(100);
    if parameter_number(window, "GraphInputValue0")?.value() != 7.125 {
        return Err("Redo did not restore the explicit input default".into());
    }
    activate(window, &*require_control(window, "GraphInputReset0")?)?;
    if parameter_number(window, "GraphInputValue0")?.value() != original {
        return Err("Reset did not restore the built-in default".into());
    }
    if !canvas.is_focused() {
        return Err(
            "Reset did not restore keyboard focus after rebuilding the input editor".into(),
        );
    }
    press_with_modifiers(window, Key::Z, RawInputModifiers::CONTROL);
    pump(100);
    if parameter_number(window, "GraphInputValue0")?.value() != 7.125 {
        return Err("Undo did not restore the value before Reset".into());
    }
    Ok(())
}

fn require_dialog(window: &Window, name: &str) -> Result<Ref<ContentDialog>, Box<dyn Error>> {
    let dialog = require_control(window, name)?
        .cast::<ContentDialog>()
        .ok_or("The editor overlay is not a native ContentDialog")?;
    if !dialog.is_open() {
        return Err("The editor dialog is not open".into());
    }
    Ok(dialog)
}

fn dialog_button(dialog: &ContentDialog, name: &str) -> Result<Ref<Control>, Box<dyn Error>> {
    dialog
        .find_descendant_of_type_where::<Control>(false, |control| {
            control.name().as_deref() == Some(name)
        })
        .ok_or_else(|| format!("native dialog part {name} is missing").into())
}

fn run_import_scenario(
    window: &Window,
    canvas: &Control,
    nodes: &Canvas,
    diagnostics: bool,
) -> Result<(), Box<dyn Error>> {
    use ferroui_nodegraph::{try_graph_to_json, NodeGraph, NodeRegistry};
    let original_count = nodes.children().count();
    press_with_modifiers(
        window,
        Key::V,
        RawInputModifiers::CONTROL | RawInputModifiers::SHIFT,
    );
    pump(200);
    let dialog = require_dialog(window, "GraphImportDialog")?;
    let input = require_control(window, "GraphImportJson")?
        .cast::<TextBox>()
        .ok_or("JSON input is not a native TextBox")?;
    input.set_text(Some("{ invalid"));
    pump(40);
    activate(window, &*dialog_button(&dialog, "PrimaryButton")?)?;
    if !dialog.is_open()
        || nodes.children().count() != original_count
        || !require_control(window, "GraphImportError")?.is_visible()
    {
        return Err("invalid JSON changed the graph or closed its validation dialog".into());
    }
    let registry = NodeRegistry::with_standard_library();
    let mut source = NodeGraph::new("Portable expression");
    let expression = source
        .add_node(&registry, "math.expression", 0.0, 0.0)
        .ok_or("Expression component missing")?;
    source.configure_text(expression, "Review expression", "sin(");
    let json = try_graph_to_json(&source)?;
    input.set_text(Some(&json));
    pump(40);
    activate(window, &*dialog_button(&dialog, "PrimaryButton")?)?;
    pump(160);
    if dialog.is_open() || nodes.children().count() != original_count + 1 || !canvas.is_focused() {
        return Err("valid definition insertion failed or did not restore canvas focus".into());
    }
    press_with_modifiers(window, Key::Z, RawInputModifiers::CONTROL);
    pump(100);
    if nodes.children().count() != original_count {
        return Err("definition insertion was not one Undo transaction".into());
    }
    press_with_modifiers(
        window,
        Key::Z,
        RawInputModifiers::CONTROL | RawInputModifiers::SHIFT,
    );
    pump(100);
    if nodes.children().count() != original_count + 1 {
        return Err("Redo did not restore the inserted definition".into());
    }
    if diagnostics {
        press(window, Key::F8);
        pump(200);
        let dialog = require_dialog(window, "GraphDiagnosticsDialog")?;
        let list = require_control(window, "GraphDiagnosticsList")?
            .cast::<ListBox>()
            .ok_or("Diagnostics is not a native ListBox")?;
        if list.item_count() == 0 || !dialog.is_primary_button_enabled() {
            return Err("the invalid expression did not produce a navigable diagnostic".into());
        }
        activate(window, &*dialog_button(&dialog, "SecondaryButton")?)?;
        if !dialog.is_open() || list.item_count() == 0 {
            return Err("diagnostics Recompute closed the dialog or lost the error".into());
        }
        activate(window, &*dialog_button(&dialog, "PrimaryButton")?)?;
        pump(160);
        if dialog.is_open() || !canvas.is_focused() {
            return Err(
                "diagnostic navigation did not close the dialog and focus the graph".into(),
            );
        }
        press(window, Key::F8);
        pump(200);
        require_dialog(window, "GraphDiagnosticsDialog")?;
    } else {
        press_with_modifiers(
            window,
            Key::V,
            RawInputModifiers::CONTROL | RawInputModifiers::SHIFT,
        );
        pump(200);
        require_dialog(window, "GraphImportDialog")?;
        require_control(window, "GraphImportJson")?
            .cast::<TextBox>()
            .unwrap()
            .set_text(Some(&json));
        pump(80);
    }
    Ok(())
}

fn run_outputs_scenario(window: &Window) -> Result<(), Box<dyn Error>> {
    let templates = require_control(window, "DataGraphTemplateSelector")?
        .cast::<ComboBox>()
        .ok_or("The example selector is not a native ComboBox")?;
    if templates.item_count() != 5 {
        return Err("The data workspace does not expose all five examples".into());
    }
    for example in 0..5 {
        templates.set_selected_index(example);
        pump(150);
        let selector = require_control(window, "DataGraphOutputSelector")?
            .cast::<ComboBox>()
            .ok_or("The result selector is not a native ComboBox")?;
        if selector.item_count() == 0 {
            return Err(format!("example {example} has no named outputs").into());
        }
        for index in 0..selector.item_count() {
            selector.set_selected_index(index as i32);
            pump(30);
            let output = require_control(window, "DataGraphOutputValues")?
                .cast::<TextBox>()
                .ok_or("Result data is not a native TextBox")?;
            let text = output.text().unwrap_or_default();
            if text.is_empty()
                || text.starts_with("Error:")
                || text.contains("result component was removed")
            {
                return Err(
                    format!("example {example}, output {index} is not usable: {text}").into(),
                );
            }
        }
    }
    templates.set_selected_index(0);
    pump(120);
    require_control(window, "DataGraphOutputSelector")?
        .cast::<ComboBox>()
        .unwrap()
        .set_selected_index(0);
    pump(60);
    Ok(())
}

fn run_properties_scenario(window: &Window, canvas: &Control) -> Result<(), Box<dyn Error>> {
    press(window, Key::F3);
    pump(80);
    verify_search_query(window)?;
    press(window, Key::Return);
    pump(100);
    press(window, Key::F2);
    pump(100);
    let name = require_control(window, "GraphSelectionName")?
        .cast::<TextBox>()
        .ok_or("selection name is not a TextBox")?;
    if !name.is_focused() {
        return Err("F2 did not focus the selected component name".into());
    }
    window.key_text_input("Inspected parameter");
    press(window, Key::Return);
    pump(100);
    if !canvas.is_focused() {
        return Err("Rename did not restore graph keyboard focus".into());
    }
    press(window, Key::F2);
    pump(60);
    press_with_modifiers(window, Key::F, RawInputModifiers::CONTROL);
    pump(80);
    search_input(window)?;
    window.key_text_input("Inspected parameter");
    pump(50);
    press(window, Key::Return);
    pump(80);
    require_dismissed(window, canvas, "Find from the properties TextBox")?;

    let minimum = parameter_number(window, "GraphParameterMinimum")?;
    let maximum = parameter_number(window, "GraphParameterMaximum")?;
    let step = parameter_number(window, "GraphParameterStep")?;
    let original_min = minimum.value();
    let original_max = maximum.value();
    minimum.set_numeric_value(2.1);
    maximum.set_numeric_value(2.9);
    step.set_numeric_value(0.2);
    require_control(window, "GraphParameterInteger")?
        .cast::<CheckBox>()
        .ok_or("integer mode is not a native CheckBox")?
        .set_is_checked(Some(true));
    pump(60);
    let apply = require_control(window, "GraphParameterApply")?;
    if apply.is_enabled() || !require_control(window, "GraphParameterValidation")?.is_visible() {
        return Err("an integer range with no integers was not rejected".into());
    }
    minimum.set_numeric_value(2.5);
    maximum.set_numeric_value(6.5);
    pump(60);
    if !apply.is_enabled() {
        return Err("a valid draft parameter range could not be applied".into());
    }
    apply.bring_into_view();
    if !apply.focus() {
        return Err("Apply range could not receive keyboard focus".into());
    }
    press(window, Key::Space);
    pump(120);
    if require_control(window, "GraphParameterApply")?.is_enabled() {
        return Err("applying the range did not synchronize its draft controls".into());
    }
    if !canvas.is_focused() {
        return Err("Apply range did not restore canvas keyboard focus".into());
    }
    press_with_modifiers(window, Key::Z, RawInputModifiers::CONTROL);
    pump(100);
    if parameter_number(window, "GraphParameterMinimum")?.value() != original_min
        || parameter_number(window, "GraphParameterMaximum")?.value() != original_max
    {
        return Err("Undo did not restore the original parameter range".into());
    }
    press_with_modifiers(
        window,
        Key::Z,
        RawInputModifiers::CONTROL | RawInputModifiers::SHIFT,
    );
    pump(100);
    if parameter_number(window, "GraphParameterMinimum")?.value() != 2.5
        || parameter_number(window, "GraphParameterMaximum")?.value() != 6.5
    {
        return Err("Redo did not restore the applied parameter range".into());
    }
    if canvas.bounds().height < 120.0 {
        return Err("the properties pane left less than 120 DIPs of editing canvas".into());
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let page = args.first().map(String::as_str).unwrap_or("home");
    let dark = args.get(1).is_some_and(|arg| arg == "dark");
    let output = args
        .get(2)
        .map(String::as_str)
        .unwrap_or("physics-studio.png");
    let width: f64 = args
        .get(3)
        .map(|v| v.parse())
        .transpose()?
        .unwrap_or(1280.0);
    let height: f64 = args.get(4).map(|v| v.parse()).transpose()?.unwrap_or(800.0);
    let scenario = args
        .get(5)
        .map(|value| Scenario::parse(value))
        .transpose()?;
    if args.len() > 6 {
        return Err("expected page theme output.png width height [scenario]".into());
    }
    if let Some(scenario) = scenario {
        let tree = matches!(
            scenario,
            Scenario::TreeDispatch
                | Scenario::TreeNotifications
                | Scenario::TreeInspector
                | Scenario::TreeLifecycle
        );
        if tree && page != "ui" {
            return Err("tree preview scenarios require the ui page".into());
        }
        if !tree && !matches!(page, "nodegraph" | "data" | "datagraph") {
            return Err("editor preview scenarios require the nodegraph or data page".into());
        }
    }
    if !(width.is_finite() && height.is_finite() && width >= 320.0 && height >= 320.0) {
        return Err("preview dimensions must be finite and at least 320 DIPs".into());
    }
    // Startup selection is the same path the desktop sample uses.
    std::env::set_var("FERROUI_START_PAGE", page);
    AppBuilder::configure::<Application>()
        .with(std::rc::Rc::new(
            physics_sandbox::graph_ribbon::font_options(),
        ))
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
    app.set_requested_theme_variant(Some(if dark {
        ThemeVariant::dark()
    } else {
        ThemeVariant::light()
    }));
    app.styles()
        .add(ferroui_themes_winui::WinUITheme::with_parts(None, THEME_PARTS).as_style());
    physics_sandbox::graph_ribbon::install_theme(&app);
    let owner = Owner::new_root();
    let window = owner.with(|| {
        window()
            .width(width)
            .height(height)
            .child(physics_sandbox::physics_sandbox())
            .into_element()
            .mount()
            .cast::<Window>()
            .expect("root is a window")
    });
    window.show();
    let result = (|| -> Result<(), Box<dyn Error>> {
        pump(400);
        let scenario_result = scenario.map(|scenario| {
            let result = run_scenario(&window, scenario);
            if result.is_ok() {
                println!("Verified workspace scenario: {scenario:?}");
            }
            result
        });
        if scenario_result.as_ref().is_some_and(Result::is_ok)
            && matches!(
                scenario,
                Some(
                    Scenario::TreeDispatch
                        | Scenario::TreeNotifications
                        | Scenario::TreeInspector
                        | Scenario::TreeLifecycle
                )
            )
        {
            // Successful UI workflows finish with their final reflow settled.
            // Failed assertions retain the immediate frame for diagnosis.
            pump(1200);
            FerroHeadlessPlatform::force_render_timer_tick(1);
        }
        let frame = window
            .get_last_rendered_frame()
            .ok_or("renderer produced no frame")?;
        frame.save(
            &mut std::fs::File::create(output)?,
            &PngBitmapEncoderOptions::default().into(),
        )?;
        println!(
            "Captured {page} / {} at {width}×{height}: {output}",
            if dark { "dark" } else { "light" }
        );
        // A failed interaction still leaves its actual frame for diagnosis.
        if let Some(result) = scenario_result {
            result?;
        }
        Ok(())
    })();
    window.close();
    owner.dispose();
    result
}
