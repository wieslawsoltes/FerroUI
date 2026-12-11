//! The gallery in a window of its own, in the Fluent theme (the units the gallery needs) with the
//! themes of the colour picker and the TreeDataGrid.

use ferroui_base::styling::{IStyle, Styles};
use ferroui_controls_color_picker::ColorPickerFluentTheme;
use ferroui_controls_treedatagrid::TreeDataGridFluentTheme;
use std::rc::Rc;

// `compiled_markup`: the table of the units of the Fluent theme the build wrote (`build.rs`).
ferroui_markup_xaml::include_compiled_xaml!();
use compiled_markup::THEME_PARTS_FERROUI_THEMES_FLUENT_FLUENTTHEME as THEME_PARTS;

fn main() {
    let start_dark = std::env::args().any(|arg| arg == "--dark");
    let name = if start_dark { "view-gallery-dark" } else { "view-gallery" };
    ferroui_view::launch_themed(
        || {
            let styles = Styles::new();
            styles.add(ferroui_themes_fluent::FluentTheme::with_parts(None, THEME_PARTS).as_style());
            // The Fluent styles of the two libraries, constructed in code: no loader table, so
            // neither their Simple nor their generic-only styles are linked (#1549).
            styles.add(ColorPickerFluentTheme::new().as_style());
            styles.add(TreeDataGridFluentTheme::new().as_style());
            let style: Rc<dyn IStyle> = styles.into();
            style
        },
        move || {
            use ferroui_view::prelude::*;
            window()
                .title("ferroui-view gallery")
                .width(1000.0)
                .height(640.0)
                .child(view_gallery::gallery().start_dark(start_dark))
                .into_element()
        },
        move |window| {
            if std::env::args().any(|arg| arg == "--inspector") {
                // The inspector of the components of the gallery, as its picture.
                let inspector = ferroui_view::open_inspector();
                // The bar selected, so that its properties show.
                if let Some(list) = inspector.get_logical_descendants().find_map(|d| d.cast::<ferroui_controls::ListBox>()) {
                    list.set_selected_index(13);
                }
                seven_guis_model::capture_if_asked(&inspector, "view-inspector");
            } else {
                seven_guis_model::capture_if_asked(window, name);
            }
        },
    );
}
