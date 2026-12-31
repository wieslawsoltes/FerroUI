//! Read the catalog's live view from the UI thread without simulating navigation.

use crate::host::view_model;
use control_catalog::MainView;
use ferroui_base::input::InputElement;
use ferroui_base::metadata::from_markup_value;
use ferroui_base::{Rect, Ref, Visual};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::primitives::{OverlayLayer, PopupOverlayLayer};
use ferroui_controls::{ContentControl, ContentDialog, TextBlock, TextBox, TopLevel};
use serde_json::{json, Value};

pub(crate) fn start(view: &Ref<MainView>) {
    let state_view = view.downgrade();
    let pages_view = view.downgrade();
    if let Err(error) = ferroui_uwp::debug_server::start(
        env!("CARGO_PKG_VERSION"),
        move || {
            state_view
                .upgrade()
                .map_or(Value::Null, |view| state(&view))
        },
        move || {
            pages_view
                .upgrade()
                .map_or(Value::Null, |view| pages(&view))
        },
    ) {
        ferroui_uwp::log_info(&format!("debug server: {error}"));
    }
}

fn state(view: &MainView) -> Value {
    let page = view_model(view)
        .and_then(|vm| vm.current_page_item())
        .map_or_else(|| "Home".to_owned(), |item| item.header());
    let navigation = view.current_navigation_page();
    let modal = navigation
        .as_ref()
        .and_then(|page| page.modal_stack().last().cloned());
    let visible_page = modal
        .clone()
        .or_else(|| navigation.and_then(|page| page.current_page()));
    let title = visible_page
        .and_then(|page| from_markup_value::<String>(&page.header()))
        .unwrap_or_else(|| page.clone());

    let popup_open = PopupOverlayLayer::get_popup_overlay_layer(view)
        .is_some_and(|layer| !layer.children().snapshot().is_empty());
    let overlay = OverlayLayer::get_overlay_layer(view).map(|layer| layer.children().snapshot());
    let overlay_open = overlay
        .as_ref()
        .is_some_and(|children| !children.is_empty());
    let dialog_open = overlay.is_some_and(|children| {
        children.iter().any(|child| {
            child
                .cast::<ContentDialog>()
                .is_some_and(|dialog| dialog.is_open())
        })
    });
    let focused = TopLevel::get_top_level(Some(view)).and_then(|root| {
        let element = root.focus_manager().get_focused_element()?;
        Some(focus(&element, &root))
    });

    let hdmi = ferroui_uwp::current_hdmi_mode_summary().map(|mode| {
        json!({
            "width": mode.width,
            "height": mode.height,
            "refresh_hz": mode.refresh_hz,
            "bits_per_pixel": mode.bits_per_pixel,
            "hdr10_supported": mode.hdr10_supported,
            "render_fps": mode.render_fps,
        })
    });
    let memory = json!({
        "usage_mib": ferroui_uwp::app_memory_usage().map(ferroui_uwp::mebibytes),
        "limit_mib": ferroui_uwp::app_memory_usage_limit().map(ferroui_uwp::mebibytes),
        "level": ferroui_uwp::app_memory_usage_level(),
    });
    #[cfg(feature = "progpu-rust")]
    let dxbc_cache = {
        let stats = ferroui_progpu_rust::dxbc_cache_stats();
        json!({
            "aot_hits": stats.aot_hits,
            "disk_hits": stats.disk_hits,
            "fxc_compiles": stats.fxc_compiles,
            "naga_translations": stats.naga_translations,
            "wgsl_fallbacks": stats.wgsl_fallbacks,
            "aot_table_entries": stats.aot_table_entries,
            "lookup_ms": stats.lookup_nanoseconds as f64 / 1_000_000.0,
            "fxc_ms": stats.fxc_nanoseconds as f64 / 1_000_000.0,
            "dxbc_bytes_served": stats.dxbc_bytes_served,
        })
    };
    #[cfg(all(feature = "progpu", not(feature = "progpu-rust")))]
    let dxbc_cache = {
        let stats = ferroui_progpu::dxbc_cache_stats();
        json!({
            "aot_hits": stats.aot_hits,
            "disk_hits": stats.disk_hits,
            "fxc_compiles": stats.fxc_compiles,
            "naga_translations": stats.naga_translations,
            "wgsl_fallbacks": stats.wgsl_fallbacks,
            "aot_table_entries": stats.aot_table_entries,
            "lookup_ms": stats.lookup_nanoseconds as f64 / 1_000_000.0,
            "fxc_ms": stats.fxc_nanoseconds as f64 / 1_000_000.0,
            "dxbc_bytes_served": stats.dxbc_bytes_served,
        })
    };
    #[cfg(not(any(feature = "progpu-rust", feature = "progpu")))]
    let dxbc_cache = Value::Null;

    json!({
        "page": { "name": page, "title": title },
        "focused_element": focused,
        "popup_open": popup_open,
        "overlay_open": overlay_open,
        "dialog_open": dialog_open,
        "modal_page_open": modal.is_some(),
        "renderer": crate::host::renderer_name(),
        "surface_kind": format!("{:?}", crate::host::surface_kind()),
        "hdmi": hdmi,
        "memory": memory,
        "dxbc_cache": dxbc_cache,
    })
}

fn focus(element: &Ref<InputElement>, root: &TopLevel) -> Value {
    let bounds = element.transform_to_visual(root).map(|transform| {
        let bounds = element.bounds();
        let rect = Rect::new(0.0, 0.0, bounds.width, bounds.height).transform_to_aabb(transform);
        json!({ "x": rect.x, "y": rect.y, "width": rect.width, "height": rect.height })
    });
    let ancestors = element
        .get_visual_ancestors()
        .take(8)
        .map(|ancestor| json!({ "type": ancestor.get_type().name(), "name": ancestor.name() }))
        .collect::<Vec<_>>();

    json!({
        "type": element.get_type().name(),
        "name": element.name(),
        "automation_name": AutomationProperties::get_name(element),
        "text": text(&element.clone().upcast()),
        "bounds_dips": bounds,
        "focus_visible": element.classes().contains(":focus-visible"),
        "ancestors": ancestors,
    })
}

fn text(element: &Ref<Visual>) -> Option<String> {
    if let Some(text_box) = element.cast::<TextBox>() {
        return (text_box.password_char() == '\0')
            .then(|| text_box.text())
            .flatten();
    }
    element
        .cast::<TextBlock>()
        .and_then(|block| block.text())
        .or_else(|| {
            let content = element.cast::<ContentControl>()?.content();
            from_markup_value::<String>(&content)
                .or_else(|| from_markup_value::<Ref<TextBlock>>(&content)?.text())
        })
}

fn pages(view: &MainView) -> Value {
    let Some(vm) = view_model(view) else {
        return Value::Null;
    };
    let mut pages = vec![vm.home_item().header()];
    for section in vm.home_sections().iter() {
        pages.push(section.title());
        if let Some(items) = section.items() {
            pages.extend(items.iter().map(|item| item.header()));
        }
    }
    pages.push(vm.settings_item().header());
    json!(pages)
}
