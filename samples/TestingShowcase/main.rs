//! Self-contained interactive FerroUI sample application for end-to-end UI testing
//! with Playwright, Puppeteer, Selenium 4, WebdriverIO, Appium, Cypress, and Robot Framework.
//!
//! Runs on FerroUI's pure-Rust headless platform with real Vello rendering so the exact
//! same binary works on developer workstations and displayless CI runners without Xvfb.
//!
//! ```text
//! # Drive with Playwright / Puppeteer over the Semantic CDP Projection Bridge:
//! ferroui-auto bridge --launch target/debug/testing-showcase --headless
//!
//! # Drive with Selenium 4 / WebdriverIO / Puppeteer BiDi / Appium / Robot Framework:
//! ferroui-auto serve --app target/debug/testing-showcase --headless
//!
//! # Or start the built-in servers directly:
//! FERROUI_CDP_PORT=9222 FERROUI_AUTOMATION_PORT=9223 cargo run -p testing-showcase
//! ```

use ferroui_base::input::{InputElement, Key, KeyModifiers};
use ferroui_base::layout::{HorizontalAlignment, Orientation};
use ferroui_base::logging::{LogEventLevel, Logger};
use ferroui_base::styling::ThemeVariant;
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::{BoxedValue, Ref, Thickness};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::primitives::{RangeBase, ToggleButton};
use ferroui_controls::{
    AppBuilder, Application, Button, CheckBox, ComboBox, Control, ProgressBar, RadioButton,
    ScrollViewer, Slider, StackPanel, TabControl, TabItem, TextBlock, TextBox, ToggleSwitch,
    Window,
};
use ferroui_platform_integration::headless::{
    FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions,
};
use ferroui_platform_integration::VelloApplicationExtensions;
use ferroui_themes_simple::SimpleTheme;
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::io::Write;
use std::rc::Rc;

ferroui_base::ferro_thread_local! {
    static CDP_SERVER: RefCell<Option<ferroui_devtools::DevToolsServer>> = const { RefCell::new(None) };
    static AUTOMATION_SERVER: RefCell<Option<ferroui_automation::server::AutomationServer>> = const { RefCell::new(None) };
}

fn boxed_str(text: &str) -> BoxedValue {
    Rc::new(text.to_owned()) as BoxedValue
}

fn tag_control(control: &Control, id: &str, accessible_name: Option<&str>) {
    control.set_name(Some(id.to_owned()));
    AutomationProperties::set_automation_id(control, Some(id));
    if let Some(name) = accessible_name {
        AutomationProperties::set_name(control, Some(name));
    }
}

struct ShowcaseHandles {
    counter: Rc<Cell<u32>>,
    log_count: Rc<Cell<u32>>,
    counter_text: Ref<TextBlock>,
    name_input: Ref<TextBox>,
    greeting_text: Ref<TextBlock>,
    secret_input: Ref<TextBox>,
    agree_check: Ref<CheckBox>,
    plan_free: Ref<RadioButton>,
    plan_pro: Ref<RadioButton>,
    plan_text: Ref<TextBlock>,
    dark_toggle: Ref<ToggleSwitch>,
    theme_text: Ref<TextBlock>,
    volume_slider: Ref<Slider>,
    volume_progress: Ref<ProgressBar>,
    volume_text: Ref<TextBlock>,
    role_combo: Ref<ComboBox>,
    role_text: Ref<TextBlock>,
    pin_toggle: Ref<ToggleButton>,
    tri_check: Ref<CheckBox>,
    readonly_input: Ref<TextBox>,
    shortcut_text: Ref<TextBlock>,
    log_status: Ref<TextBlock>,
    scroll_status: Ref<TextBlock>,
    tabs: Ref<TabControl>,
}

impl ShowcaseHandles {
    fn reset(&self) {
        self.counter.set(0);
        self.log_count.set(0);
        self.counter_text.set_text(Some("Count: 0"));
        self.name_input.set_text(Some(""));
        self.greeting_text.set_text(Some("Hello, Guest!"));
        self.secret_input.set_text(Some(""));
        self.agree_check.set_is_checked(Some(false));
        self.plan_free.set_is_checked(Some(true));
        self.plan_pro.set_is_checked(Some(false));
        self.plan_text.set_text(Some("Plan: Free"));
        self.dark_toggle.set_is_checked(Some(false));
        self.theme_text.set_text(Some("Theme: Light"));
        if let Some(app) = Application::current() {
            app.set_requested_theme_variant(Some(ThemeVariant::light()));
        }
        self.volume_slider.set_value(RangeBase::value_property(), 25.0);
        self.volume_progress.set_value(RangeBase::value_property(), 25.0);
        self.volume_text.set_text(Some("Volume: 25"));
        self.role_combo.set_selected_index(0);
        self.role_text.set_text(Some("Role: Engineer"));
        self.pin_toggle.set_is_checked(Some(false));
        self.tri_check.set_is_checked(None);
        self.readonly_input.set_text(Some("Locked value"));
        self.shortcut_text.set_text(Some("Shortcut: none"));
        self.log_status.set_text(Some("Logs: 0"));
        self.scroll_status.set_text(Some("Scroll action: idle"));
        self.tabs.set_selected_index(0);
    }

    fn navigate_to(&self, target: &str) -> Result<Value, String> {
        let lower = target.trim().to_ascii_lowercase();
        let tab = lower
            .strip_prefix("ferroui://tab/")
            .or_else(|| lower.strip_prefix("ferroui://page/"))
            .or_else(|| lower.strip_prefix("ferroui://"))
            .unwrap_or(&lower)
            .trim_matches('/');
        let tab = tab
            .strip_prefix("tab/")
            .or_else(|| tab.strip_prefix("page/"))
            .unwrap_or(tab);
        match tab {
            "" | "overview" | "home" | "0" => {
                self.tabs.set_selected_index(0);
                Ok(json!({ "tab": "Overview", "index": 0 }))
            }
            "scroll" | "1" => {
                self.tabs.set_selected_index(1);
                Ok(json!({ "tab": "Scroll", "index": 1 }))
            }
            other => Err(format!("unknown showcase target '{other}'")),
        }
    }
}

fn build_showcase_window() -> (Ref<Window>, Rc<ShowcaseHandles>) {
    let roles = ["Engineer", "Designer", "QA"];
    let counter = Rc::new(Cell::new(0u32));
    let log_count = Rc::new(Cell::new(0u32));

    let root = StackPanel::new();
    root.set_spacing(10.0);
    root.set_margin(Thickness::uniform(16.0));

    let title = TextBlock::new();
    tag_control(&title, "TitleHeading", Some("FerroUI Testing Showcase"));
    AutomationProperties::set_heading_level(&title, 1);
    title.set_text(Some("FerroUI Testing Showcase"));
    title.set_font_size(20.0);
    root.children().add(title.clone());

    // --- Tab 0: Overview ---
    let overview = StackPanel::new();
    overview.set_spacing(8.0);
    overview.set_margin(Thickness::uniform(8.0));

    let name_row = StackPanel::new();
    name_row.set_orientation(Orientation::Horizontal);
    name_row.set_spacing(12.0);

    let name_input = TextBox::new();
    tag_control(&name_input, "NameInput", Some("Name"));
    name_input.set_placeholder_text(Some("Enter your name..."));
    name_input.set_width(240.0);
    name_input.set_horizontal_alignment(HorizontalAlignment::Left);

    let greeting_text = TextBlock::new();
    tag_control(&greeting_text, "GreetingText", None);
    greeting_text.set_text(Some("Hello, Guest!"));

    {
        let greeting_text = greeting_text.clone();
        let name_input_ref = name_input.clone();
        name_input.text_changed(move |_, _| {
            let text = name_input_ref.text().unwrap_or_default();
            let trimmed = text.trim();
            if trimmed.is_empty() {
                greeting_text.set_text(Some("Hello, Guest!"));
            } else {
                greeting_text.set_text(Some(&format!("Hello, {trimmed}!")));
            }
        });
    }

    name_row.children().add(name_input.clone());
    name_row.children().add(greeting_text.clone());
    overview.children().add(name_row);

    let secret_input = TextBox::new();
    tag_control(&secret_input, "SecretInput", Some("Password"));
    secret_input.set_placeholder_text(Some("Enter secret..."));
    secret_input.set_password_char('*');
    secret_input.set_width(240.0);
    secret_input.set_horizontal_alignment(HorizontalAlignment::Left);
    overview.children().add(secret_input.clone());

    // Counter row
    let counter_row = StackPanel::new();
    counter_row.set_orientation(Orientation::Horizontal);
    counter_row.set_spacing(8.0);

    let inc_btn = Button::new();
    tag_control(&inc_btn, "IncrementBtn", Some("Increment"));
    inc_btn.set_content(Some(boxed_str("Increment")));
    inc_btn.set_horizontal_alignment(HorizontalAlignment::Left);

    let reset_btn = Button::new();
    tag_control(&reset_btn, "ResetBtn", Some("Reset"));
    reset_btn.set_content(Some(boxed_str("Reset")));
    reset_btn.set_horizontal_alignment(HorizontalAlignment::Left);

    let disabled_btn = Button::new();
    tag_control(&disabled_btn, "DisabledBtn", Some("Locked"));
    disabled_btn.set_content(Some(boxed_str("Locked")));
    disabled_btn.set_is_enabled(false);
    disabled_btn.set_horizontal_alignment(HorizontalAlignment::Left);

    let counter_text = TextBlock::new();
    tag_control(&counter_text, "CounterText", None);
    counter_text.set_text(Some("Count: 0"));

    {
        let counter = counter.clone();
        let counter_text = counter_text.clone();
        inc_btn.click(move |_, _| {
            let next = counter.get().saturating_add(1);
            counter.set(next);
            counter_text.set_text(Some(&format!("Count: {next}")));
        });
    }

    counter_row.children().add(inc_btn);
    counter_row.children().add(reset_btn.clone());
    counter_row.children().add(disabled_btn);
    counter_row.children().add(counter_text.clone());
    overview.children().add(counter_row);

    // CheckBox
    let agree_check = CheckBox::new();
    tag_control(&agree_check, "AgreeCheck", Some("I agree to terms"));
    agree_check.set_content(Some(boxed_str("I agree to terms")));
    agree_check.set_horizontal_alignment(HorizontalAlignment::Left);
    overview.children().add(agree_check.clone());

    // RadioButton group
    let plan_row = StackPanel::new();
    plan_row.set_orientation(Orientation::Horizontal);
    plan_row.set_spacing(12.0);

    let plan_free = RadioButton::new();
    tag_control(&plan_free, "PlanFreeRadio", Some("Free"));
    plan_free.set_group_name(Some("plan".to_owned()));
    plan_free.set_content(Some(boxed_str("Free")));
    plan_free.set_is_checked(Some(true));

    let plan_pro = RadioButton::new();
    tag_control(&plan_pro, "PlanProRadio", Some("Pro"));
    plan_pro.set_group_name(Some("plan".to_owned()));
    plan_pro.set_content(Some(boxed_str("Pro")));

    let plan_text = TextBlock::new();
    tag_control(&plan_text, "PlanText", None);
    plan_text.set_text(Some("Plan: Free"));

    {
        let plan_text = plan_text.clone();
        let plan_free_ref = plan_free.clone();
        plan_free.is_checked_changed(move |_, _| {
            if plan_free_ref.is_checked() == Some(true) {
                plan_text.set_text(Some("Plan: Free"));
            }
        });
    }
    {
        let plan_text = plan_text.clone();
        let plan_pro_ref = plan_pro.clone();
        plan_pro.is_checked_changed(move |_, _| {
            if plan_pro_ref.is_checked() == Some(true) {
                plan_text.set_text(Some("Plan: Pro"));
            }
        });
    }

    plan_row.children().add(plan_free.clone());
    plan_row.children().add(plan_pro.clone());
    plan_row.children().add(plan_text.clone());
    overview.children().add(plan_row);

    // ToggleSwitch (Dark Mode)
    let theme_row = StackPanel::new();
    theme_row.set_orientation(Orientation::Horizontal);
    theme_row.set_spacing(12.0);

    let dark_toggle = ToggleSwitch::new();
    tag_control(&dark_toggle, "DarkModeToggle", Some("Dark Mode"));
    dark_toggle.set_horizontal_alignment(HorizontalAlignment::Left);

    let theme_text = TextBlock::new();
    tag_control(&theme_text, "ThemeText", None);
    theme_text.set_text(Some("Theme: Light"));

    {
        let theme_text = theme_text.clone();
        let dark_toggle_ref = dark_toggle.clone();
        dark_toggle.is_checked_changed(move |_, _| {
            let is_dark = dark_toggle_ref.is_checked() == Some(true);
            theme_text.set_text(Some(if is_dark { "Theme: Dark" } else { "Theme: Light" }));
            if let Some(app) = Application::current() {
                app.set_requested_theme_variant(Some(if is_dark {
                    ThemeVariant::dark()
                } else {
                    ThemeVariant::light()
                }));
            }
        });
    }

    theme_row.children().add(dark_toggle.clone());
    theme_row.children().add(theme_text.clone());
    overview.children().add(theme_row);

    // Slider + ProgressBar
    let volume_row = StackPanel::new();
    volume_row.set_orientation(Orientation::Horizontal);
    volume_row.set_spacing(12.0);

    let volume_slider = Slider::new();
    tag_control(&volume_slider, "VolumeSlider", Some("Volume"));
    volume_slider.set_minimum(0.0);
    volume_slider.set_maximum(100.0);
    volume_slider.set_value(RangeBase::value_property(), 25.0);
    volume_slider.set_width(200.0);

    let volume_progress = ProgressBar::new();
    tag_control(&volume_progress, "VolumeProgress", Some("Volume Progress"));
    volume_progress.set_minimum(0.0);
    volume_progress.set_maximum(100.0);
    volume_progress.set_value(RangeBase::value_property(), 25.0);
    volume_progress.set_width(160.0);

    let volume_text = TextBlock::new();
    tag_control(&volume_text, "VolumeText", None);
    volume_text.set_text(Some("Volume: 25"));

    {
        let volume_progress = volume_progress.clone();
        let volume_text = volume_text.clone();
        volume_slider.value_changed(move |_, args| {
            let v = args.new_value().round();
            volume_progress.set_value(RangeBase::value_property(), v);
            volume_text.set_text(Some(&format!("Volume: {}", v as i64)));
        });
    }

    volume_row.children().add(volume_slider.clone());
    volume_row.children().add(volume_progress.clone());
    volume_row.children().add(volume_text.clone());
    overview.children().add(volume_row);

    // ComboBox
    let role_row = StackPanel::new();
    role_row.set_orientation(Orientation::Horizontal);
    role_row.set_spacing(12.0);

    let role_combo = ComboBox::new();
    tag_control(&role_combo, "RoleCombo", Some("Role"));
    role_combo.set_width(180.0);
    for item in roles {
        role_combo.items().add(Some(boxed_str(item)));
    }
    role_combo.set_selected_index(0);

    let role_text = TextBlock::new();
    tag_control(&role_text, "RoleText", None);
    role_text.set_text(Some("Role: Engineer"));

    {
        let role_text = role_text.clone();
        let role_combo_ref = role_combo.clone();
        role_combo.selection_changed(move |_, _| {
            let idx = role_combo_ref.selected_index();
            let selected = usize::try_from(idx)
                .ok()
                .and_then(|i| roles.get(i).copied())
                .unwrap_or("None");
            role_text.set_text(Some(&format!("Role: {selected}")));
        });
    }

    role_row.children().add(role_combo.clone());
    role_row.children().add(role_text.clone());
    overview.children().add(role_row);

    // Log + Shortcut row
    let diag_row = StackPanel::new();
    diag_row.set_orientation(Orientation::Horizontal);
    diag_row.set_spacing(12.0);

    let emit_log_btn = Button::new();
    tag_control(&emit_log_btn, "EmitLogBtn", Some("Emit Log"));
    emit_log_btn.set_content(Some(boxed_str("Emit Log")));
    emit_log_btn.set_horizontal_alignment(HorizontalAlignment::Left);

    let log_status = TextBlock::new();
    tag_control(&log_status, "LogStatusText", None);
    log_status.set_text(Some("Logs: 0"));

    {
        let log_count = log_count.clone();
        let log_status = log_status.clone();
        emit_log_btn.click(move |_, _| {
            let n = log_count.get().saturating_add(1);
            log_count.set(n);
            if let Some(logger) = Logger::try_get(LogEventLevel::Information, "TestingShowcase") {
                logger.log(None, &format!("Showcase log event #{n}"));
            }
            log_status.set_text(Some(&format!("Logs: {n}")));
        });
    }

    let shortcut_text = TextBlock::new();
    tag_control(&shortcut_text, "ShortcutText", None);
    shortcut_text.set_text(Some("Shortcut: none"));

    diag_row.children().add(emit_log_btn);
    diag_row.children().add(log_status.clone());
    diag_row.children().add(shortcut_text.clone());
    overview.children().add(diag_row);

    // Extra states row: ToggleButton (aria-pressed), tri-state CheckBox (mixed), read-only TextBox
    let extra_row = StackPanel::new();
    extra_row.set_orientation(Orientation::Horizontal);
    extra_row.set_spacing(12.0);

    let pin_toggle = ToggleButton::new();
    tag_control(&pin_toggle, "PinToggleBtn", Some("Pin"));
    pin_toggle.set_content(Some(boxed_str("Pin")));
    pin_toggle.set_is_checked(Some(false));

    let tri_check = CheckBox::new();
    tag_control(&tri_check, "TriStateCheck", Some("Tri-state"));
    tri_check.set_content(Some(boxed_str("Tri-state")));
    tri_check.set_is_three_state(true);
    tri_check.set_is_checked(None);

    let readonly_input = TextBox::new();
    tag_control(&readonly_input, "ReadOnlyInput", Some("Read-only Note"));
    readonly_input.set_text(Some("Locked value"));
    readonly_input.set_is_read_only(true);
    readonly_input.set_width(180.0);

    extra_row.children().add(pin_toggle.clone());
    extra_row.children().add(tri_check.clone());
    extra_row.children().add(readonly_input.clone());
    overview.children().add(extra_row);

    // --- Tab 1: Scroll ---
    let scroll_panel = StackPanel::new();
    scroll_panel.set_spacing(8.0);
    scroll_panel.set_margin(Thickness::uniform(8.0));

    let scroll_status = TextBlock::new();
    tag_control(&scroll_status, "ScrollStatusText", None);
    scroll_status.set_text(Some("Scroll action: idle"));
    scroll_panel.children().add(scroll_status.clone());

    let scroll_viewer = ScrollViewer::new();
    tag_control(&scroll_viewer, "ScrollArea", Some("Scrollable List"));
    scroll_viewer.set_width(520.0);
    scroll_viewer.set_height(240.0);
    scroll_viewer.set_horizontal_alignment(HorizontalAlignment::Left);

    let long_list = StackPanel::new();
    long_list.set_spacing(10.0);
    for idx in 1..=16 {
        let item = TextBlock::new();
        tag_control(&item, &format!("ScrollItem{idx}"), None);
        item.set_text(Some(&format!("Scrollable Row {idx}")));
        item.set_height(28.0);
        long_list.children().add(item);
    }

    let far_btn = Button::new();
    tag_control(&far_btn, "FarActionBtn", Some("Reach Bottom"));
    far_btn.set_content(Some(boxed_str("Reach Bottom")));
    far_btn.set_horizontal_alignment(HorizontalAlignment::Left);
    {
        let scroll_status = scroll_status.clone();
        far_btn.click(move |_, _| {
            scroll_status.set_text(Some("Scroll action: reached"));
        });
    }
    long_list.children().add(far_btn);
    scroll_viewer.set_content(Some(Control::boxed(long_list)));
    scroll_panel.children().add(scroll_viewer);

    // TabControl
    let tabs = TabControl::new();
    tag_control(&tabs, "MainTabs", Some("Showcase Tabs"));
    tabs.set_height(560.0);

    let overview_tab = TabItem::new();
    tag_control(&overview_tab, "OverviewTab", Some("Overview"));
    overview_tab.set_header(Some(boxed_str("Overview")));
    overview_tab.set_content(Some(Control::boxed(overview)));

    let scroll_tab = TabItem::new();
    tag_control(&scroll_tab, "ScrollTab", Some("Scroll"));
    scroll_tab.set_header(Some(boxed_str("Scroll")));
    scroll_tab.set_content(Some(Control::boxed(scroll_panel)));

    tabs.items().add(Some(Control::boxed(overview_tab)));
    tabs.items().add(Some(Control::boxed(scroll_tab)));
    tabs.set_selected_index(0);
    root.children().add(tabs.clone());

    let window = Window::new();
    window.set_name(Some("ShowcaseWindow".to_owned()));
    window.set_title(Some("FerroUI Testing Showcase".to_owned()));
    window.set_width(900.0);
    window.set_height(680.0);
    window.set_content(Some(Control::boxed(root)));

    // Global shortcut handler: Ctrl+K / Meta+K
    {
        let shortcut_text = shortcut_text.clone();
        window.add_handler(InputElement::key_down_event(), move |_, args| {
            let has_accel = args.key_modifiers.contains(KeyModifiers::CONTROL)
                || args.key_modifiers.contains(KeyModifiers::META);
            if has_accel && args.key == Key::K {
                shortcut_text.set_text(Some("Shortcut: Ctrl+K"));
            }
        });
    }

    let handles = Rc::new(ShowcaseHandles {
        counter,
        log_count,
        counter_text,
        name_input,
        greeting_text,
        secret_input,
        agree_check,
        plan_free,
        plan_pro,
        plan_text,
        dark_toggle,
        theme_text,
        volume_slider,
        volume_progress,
        volume_text,
        role_combo,
        role_text,
        pin_toggle,
        tri_check,
        readonly_input,
        shortcut_text,
        log_status,
        scroll_status,
        tabs,
    });

    {
        let handles = handles.clone();
        reset_btn.click(move |_, _| handles.reset());
    }

    (window, handles)
}

fn register_showcase_actions(handles: &Rc<ShowcaseHandles>) {
    {
        let handles = handles.clone();
        ferroui_inspect::register_action("showcase.reset", move |_| {
            handles.reset();
            Ok(json!({ "reset": true }))
        });
    }
    {
        let handles = handles.clone();
        ferroui_inspect::register_action("showcase.set_counter", move |args| {
            let raw = args
                .get("value")
                .and_then(Value::as_u64)
                .or_else(|| args.as_u64())
                .ok_or_else(|| "showcase.set_counter expects integer `value`".to_owned())?;
            let next = u32::try_from(raw)
                .map_err(|_| "showcase.set_counter `value` exceeds u32::MAX".to_owned())?;
            handles.counter.set(next);
            handles.counter_text.set_text(Some(&format!("Count: {next}")));
            Ok(json!({ "count": next }))
        });
    }
    for action_name in ["ferroui.navigate", "catalog.navigate"] {
        let handles = handles.clone();
        ferroui_inspect::register_action(action_name, move |args| {
            let target = args
                .get("url")
                .and_then(Value::as_str)
                .or_else(|| args.get("header").and_then(Value::as_str))
                .or_else(|| args.get("page").and_then(Value::as_str))
                .or_else(|| args.get("target").and_then(Value::as_str))
                .or_else(|| args.as_str())
                .ok_or_else(|| {
                    format!("{action_name} expects `url`, `header`, `page`, or `target` string")
                })?;
            handles.navigate_to(target)
        });
    }
    ferroui_inspect::register_action("ferroui.reload", move |args| {
        if let Some(logger) = Logger::try_get(LogEventLevel::Information, "TestingShowcase") {
            let url = args
                .get("url")
                .and_then(Value::as_str)
                .unwrap_or("ferroui://app");
            logger.log(None, &format!("Showcase reloaded ({url})"));
        }
        Ok(json!({ "reloaded": true }))
    });
}

fn start_servers_from_env() {
    if let Some(result) = ferroui_devtools::DevToolsServer::start_from_env() {
        let server = result.expect("failed to start FerroUI CDP server");
        let addr = server.local_addr();
        println!("FerroUI CDP: http://{addr}");
        println!("FERROUI_CDP_URL=http://{addr}");
        CDP_SERVER.with(|slot| *slot.borrow_mut() = Some(server));
    }
    if let Ok(port_str) = std::env::var("FERROUI_AUTOMATION_PORT") {
        let trimmed = port_str.trim();
        if !trimmed.is_empty() {
            let port: u16 = trimmed
                .parse()
                .expect("FERROUI_AUTOMATION_PORT must be a u16 port (0 for ephemeral)");
            let no_auth = std::env::var("FERROUI_AUTOMATION_NO_AUTH")
                .map(|v| {
                    matches!(
                        v.trim().to_ascii_lowercase().as_str(),
                        "1" | "true" | "yes" | "on"
                    )
                })
                .unwrap_or(false);
            let require_auth = !no_auth;
            let fixed_token = std::env::var("FERROUI_AUTOMATION_TOKEN")
                .ok()
                .map(|t| t.trim().to_owned())
                .filter(|t| !t.is_empty());
            let server = ferroui_automation::server::AutomationServer::start_with_options(
                ferroui_automation::server::ServerOptions {
                    port,
                    token: fixed_token,
                    require_auth,
                    ..Default::default()
                },
            )
            .expect("failed to start FerroUI automation server");
            println!("FERROUI_AUTOMATION_ADDR={}", server.local_addr());
            if let Some(tok) = server.token() {
                println!("FERROUI_AUTOMATION_TOKEN={tok}");
            }
            AUTOMATION_SERVER.with(|slot| *slot.borrow_mut() = Some(server));
        }
    }
    let _ = std::io::stdout().flush();
}

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!(
            "Usage: testing-showcase [--headless]\n\n\
             Environment:\n\
             \x20 FERROUI_CDP_PORT=<port>         Start DevTools CDP server (0 selects ephemeral port)\n\
             \x20 FERROUI_AUTOMATION_PORT=<port>  Start FerroUI Automation server (0 selects ephemeral port)\n\
             \x20 FERROUI_AUTOMATION_TOKEN=<tok>  Optional fixed bearer token\n\
             \x20 FERROUI_AUTOMATION_NO_AUTH=1    Disable bearer auth for local testing"
        );
        return std::process::ExitCode::SUCCESS;
    }

    let exit_code = AppBuilder::configure::<Application>()
        .use_headless(FerroHeadlessPlatformOptions {
            use_headless_drawing: false,
            ..Default::default()
        })
        .use_vello()
        .log_to_trace(LogEventLevel::Information, &[])
        .after_setup(|builder| {
            let Some(app) = builder.instance() else {
                return;
            };
            app.styles().add(SimpleTheme::new().as_style());
            let (window, handles) = build_showcase_window();
            register_showcase_actions(&handles);
            if let Some(lifetime) = app.application_lifetime() {
                if let Some(desktop) = lifetime.as_classic_desktop_style_application_lifetime() {
                    desktop.set_main_window(Some(window));
                }
                if let Some(controlled) = lifetime.as_controlled_application_lifetime() {
                    controlled
                        .exit(Rc::new(|_| {
                            CDP_SERVER.with(|slot| slot.borrow_mut().take());
                            AUTOMATION_SERVER.with(|slot| slot.borrow_mut().take());
                        }))
                        .detach();
                }
            }
            // Start servers on the first loaded dispatcher pass after the main window
            // has been shown and laid out so clients see ready targets immediately.
            Dispatcher::ui_thread().post(start_servers_from_env, DispatcherPriority::LOADED);
        })
        .start_with_classic_desktop_lifetime(&args);

    std::process::ExitCode::from(exit_code as u8)
}
