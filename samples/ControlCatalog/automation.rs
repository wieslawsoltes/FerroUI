//! Opt-in automation actions registered by ControlCatalog when built with `--features automation`.
//!
//! Works identically across Desktop, Headless, Browser, Android, and iOS lifetimes.

use crate::main_view::MainView;
use crate::models::PageItem;
use crate::view_models::MainWindowViewModel;
use ferroui_base::metadata::from_markup_value;
use ferroui_base::styling::ThemeVariant;
use ferroui_controls::{Application, PageNavigationHost, TopLevel};
use serde_json::{json, Value};
use std::rc::Rc;

fn find_main_view() -> Option<ferroui_base::Ref<MainView>> {
    for top in ferroui_automation::host::open_top_levels() {
        if let Some(view) = top.get_visual_descendants().find_map(|v| v.cast::<MainView>()) {
            return Some(view);
        }
    }
    let lifetime = Application::current()?.application_lifetime()?;
    if let Some(desktop) = lifetime.as_classic_desktop_style_application_lifetime() {
        let win = desktop.main_window()?;
        if let Some(view) = win.get_visual_descendants().find_map(|v| v.cast::<MainView>()) {
            return Some(view);
        }
    }
    if let Some(single) = lifetime.as_single_top_level_application_lifetime() {
        if let Some(top) = single.top_level() {
            if let Some(view) = top.get_visual_descendants().find_map(|v| v.cast::<MainView>()) {
                return Some(view);
            }
        }
    }
    if let Some(single_view) = lifetime.as_single_view_application_lifetime() {
        if let Some(main_view) = single_view.main_view() {
            if let Some(view) = main_view.cast::<MainView>() {
                return Some(view);
            }
            if let Some(host) = main_view.cast::<PageNavigationHost>() {
                if let Some(page) = host.page() {
                    if let Some(view) = page.cast::<MainView>() {
                        return Some(view);
                    }
                }
            }
            if let Some(top) = TopLevel::get_top_level(Some(&main_view)) {
                if let Some(view) = top.get_visual_descendants().find_map(|v| v.cast::<MainView>()) {
                    return Some(view);
                }
            }
        }
    }
    None
}

fn find_view_model() -> Option<Rc<MainWindowViewModel>> {
    if let Some(view) = find_main_view() {
        if let Some(vm) = from_markup_value::<Rc<MainWindowViewModel>>(&view.data_context()) {
            return Some(vm);
        }
    }
    for top in ferroui_automation::host::open_top_levels() {
        if let Some(vm) = from_markup_value::<Rc<MainWindowViewModel>>(&top.data_context()) {
            return Some(vm);
        }
    }
    None
}

fn all_page_items(vm: &MainWindowViewModel) -> Vec<(String, Rc<PageItem>)> {
    let mut out = Vec::new();
    out.push(("Home".to_owned(), vm.home_item()));
    for section in vm.home_sections().iter() {
        let title = section.title();
        for item in section.items().unwrap_or_default().iter() {
            out.push((title.clone(), item.clone()));
        }
    }
    out.push(("Settings".to_owned(), vm.settings_item()));
    out
}

/// Registers ControlCatalog's automation actions (`catalog.list_pages`, `catalog.navigate`,
/// `catalog.current_page`, `catalog.set_theme_variant`, `catalog.set_drawer`, `catalog.go_back`).
/// Must be called on the UI thread after application setup.
pub fn register_automation_actions() {
    ferroui_automation::host::register_action("catalog.list_pages", |_| {
        let vm = find_view_model().ok_or_else(|| "MainWindowViewModel not ready".to_owned())?;
        let entries: Vec<Value> = all_page_items(&vm)
            .into_iter()
            .map(|(section, item)| {
                json!({
                    "section": section,
                    "header": item.header(),
                    "description": item.description(),
                })
            })
            .collect();
        Ok(Value::Array(entries))
    });

    ferroui_automation::host::register_action("catalog.navigate", |args| {
        let header = args
            .as_str()
            .or_else(|| args["header"].as_str())
            .ok_or_else(|| "catalog.navigate requires string or {\"header\":\"...\"}".to_owned())?;
        let vm = find_view_model().ok_or_else(|| "MainWindowViewModel not ready".to_owned())?;
        let target = all_page_items(&vm)
            .into_iter()
            .find(|(_, item)| item.header().eq_ignore_ascii_case(header))
            .map(|(_, item)| item)
            .ok_or_else(|| format!("ControlCatalog has no page '{header}'"))?;
        let resolved = target.header();
        vm.navigate_to_item(&target);
        Ok(json!({ "navigated": true, "header": resolved }))
    });

    ferroui_automation::host::register_action("catalog.current_page", |_| {
        let view = find_main_view().ok_or_else(|| "MainView not ready".to_owned())?;
        let vm = from_markup_value::<Rc<MainWindowViewModel>>(&view.data_context())
            .ok_or_else(|| "MainWindowViewModel not ready".to_owned())?;
        let header = vm.current_page_item().map(|p| p.header());
        let drawer_open = view.navigation_view().is_pane_open();
        let can_go_back = view.content_frame().can_go_back();
        let nav_depth = view
            .current_navigation_page()
            .map_or(0, |p| p.stack_depth());
        Ok(json!({
            "header": header,
            "drawer_open": drawer_open,
            "can_go_back": can_go_back,
            "nav_depth": nav_depth,
        }))
    });

    ferroui_automation::host::register_action("catalog.set_theme_variant", |args| {
        let raw = args
            .as_str()
            .or_else(|| args["variant"].as_str())
            .unwrap_or("default")
            .to_ascii_lowercase();
        let variant = match raw.as_str() {
            "light" => ThemeVariant::light(),
            "dark" => ThemeVariant::dark(),
            "highcontrast" | "high_contrast" => ThemeVariant::new("HighContrast", Some(ThemeVariant::dark())),
            _ => ThemeVariant::default(),
        };
        if let Some(app) = Application::current() {
            app.set_requested_theme_variant(Some(variant));
            Ok(json!({ "variant": raw }))
        } else {
            Err("Application::current() is unavailable".to_owned())
        }
    });

    ferroui_automation::host::register_action("catalog.set_drawer", |args| {
        let open = args
            .as_bool()
            .or_else(|| args["open"].as_bool())
            .ok_or_else(|| "catalog.set_drawer requires boolean or {\"open\":bool}".to_owned())?;
        let view = find_main_view().ok_or_else(|| "MainView not ready".to_owned())?;
        view.navigation_view().set_is_pane_open(open);
        Ok(json!({ "drawer_open": view.navigation_view().is_pane_open() }))
    });

    ferroui_automation::host::register_action("catalog.go_back", |_| {
        let view = find_main_view().ok_or_else(|| "MainView not ready".to_owned())?;
        if let Some(page) = view.current_navigation_page().filter(|p| p.stack_depth() > 1) {
            drop(page.pop_async());
            Ok(json!({ "popped": true }))
        } else if view.content_frame().can_go_back() {
            let _ = view.content_frame().go_back();
            Ok(json!({ "frame_back": true }))
        } else {
            Ok(json!({ "back": false }))
        }
    });
}
