//! Tests of `TextBox` and `DataValidationErrors` under the WinUI theme.

use super::support::*;
use ferroui_base::controls::ResourceKey;
use ferroui_base::data::core::ValueTypes;
use ferroui_base::data::BindingError;
use ferroui_base::metadata::from_markup_value;
use ferroui_base::styling::{ControlTheme, IStyle, Selectors, Setter, Style};
use ferroui_base::threading::Dispatcher;
use ferroui_base::Ref;
use ferroui_controls::{Application, Border, Control, DataValidationErrors, ItemsControl, TextBlock, TextBox, ToolTip, Window};
use std::rc::Rc;

fn brush_color(brush: &Rc<dyn ferroui_base::media::IBrush>) -> Option<ferroui_base::media::Color> {
    brush.as_solid_color_brush().map(|b| b.color())
}

fn critical_color(window: &Ref<Window>) -> ferroui_base::media::Color {
    let app = Application::current().expect("application");
    let variant = window.actual_theme_variant();
    let brush = app
        .try_get_resource(&ResourceKey::String("SystemFillColorCriticalBrush".into()), variant.as_ref())
        .flatten()
        .expect("SystemFillColorCriticalBrush resource");
    let brush = from_markup_value::<Rc<dyn ferroui_base::media::IBrush>>(&Some(brush))
        .expect("SystemFillColorCriticalBrush is an IBrush");
    brush_color(&brush).expect("SystemFillColorCriticalBrush is a solid color brush")
}

fn border_color(text_box: &Ref<TextBox>) -> Option<ferroui_base::media::Color> {
    let border = text_box
        .get_visual_descendants()
        .find_map(|v| (v.name().as_deref() == Some("BorderElement")).then(|| v.cast::<Border>()).flatten())?;
    let brush = border.border_brush()?;
    brush_color(&brush)
}

#[test]
fn text_box_error_border_and_inline_message_show_even_while_focused() {
    let _app = start_themed_application();
    let text_box = TextBox::new();
    let window = Window::new();
    window.set_width(500.0);
    window.set_height(300.0);
    window.set_content(Some(Control::boxed(text_box.clone())));
    window.show();
    Dispatcher::ui_thread().run_jobs(None);

    let critical = critical_color(&window);
    let normal_border = border_color(&text_box);
    assert_ne!(normal_border, Some(critical));

    // Trigger validation error on unfocused TextBox.
    DataValidationErrors::set_error(&text_box, Some(&BindingError::message("Invalid email")));
    Dispatcher::ui_thread().run_jobs(None);
    window.update_layout();

    assert!(text_box.classes().contains(":error"));
    assert_eq!(border_color(&text_box), Some(critical), "unfocused :error TextBox must use critical border brush");

    let error_texts: Vec<String> = text_box
        .get_visual_descendants()
        .filter(|v| v.is_effectively_visible())
        .filter_map(|v| v.cast::<TextBlock>())
        .filter_map(|b| b.text())
        .collect();
    assert!(
        error_texts.iter().any(|t| t == "Invalid email"),
        "inline error text should be visible under TextBox; got {error_texts:?}"
    );

    // Focus the TextBox while :error is active: the critical border must stay visible!
    text_box.pseudo_classes().set(":focus", true);
    Dispatcher::ui_thread().run_jobs(None);
    window.update_layout();
    assert!(text_box.classes().contains(":focus"));
    assert!(text_box.classes().contains(":error"));
    assert_eq!(
        border_color(&text_box),
        Some(critical),
        "focused :error TextBox must still show critical border brush"
    );

    // Clear the error: inline message hides and border returns to focused brush.
    DataValidationErrors::clear_errors(&text_box);
    Dispatcher::ui_thread().run_jobs(None);
    window.update_layout();
    assert!(!text_box.classes().contains(":error"));
    assert_ne!(border_color(&text_box), Some(critical));

    window.close();
}

#[test]
fn tooltip_data_validation_errors_shows_inline_icon_and_tooltip() {
    let _app = start_themed_application();
    let text_box = TextBox::new();
    let app = Application::current().expect("application");
    let tooltip_theme = app
        .try_get_resource(&ResourceKey::String("TooltipDataValidationErrors".into()), None)
        .flatten()
        .and_then(|v| from_markup_value::<Ref<ControlTheme>>(&Some(v)))
        .expect("TooltipDataValidationErrors resource");

    let style = Style::with_selector(Selectors::of_type::<DataValidationErrors>());
    style.setters().add(Setter::new(
        ferroui_base::StyledElement::theme_property(),
        Some(tooltip_theme),
    ));
    text_box.styles().add(Rc::<dyn IStyle>::from(style));

    let window = Window::new();
    window.set_width(500.0);
    window.set_height(300.0);
    window.set_content(Some(Control::boxed(text_box.clone())));
    window.show();
    Dispatcher::ui_thread().run_jobs(None);

    DataValidationErrors::set_error(&text_box, Some(&BindingError::message("Give me 5 or more letter")));
    Dispatcher::ui_thread().run_jobs(None);
    window.update_layout();

    let icon = text_box
        .get_visual_descendants()
        .find(|v| v.name().as_deref() == Some("InlineErrorIcon") && v.is_effectively_visible())
        .and_then(|v| v.cast::<Control>())
        .expect("TooltipDataValidationErrors must show visible InlineErrorIcon");

    ToolTip::set_is_open(&icon, true);
    Dispatcher::ui_thread().run_jobs(None);
    window.update_layout();

    let tip = ToolTip::get_tip(&icon).expect("InlineErrorIcon must have ToolTip.Tip");
    let tip_items = from_markup_value::<Ref<ItemsControl>>(&Some(tip))
        .expect("ToolTip.Tip must be an ItemsControl");
    let source = tip_items.items_source().expect("ToolTip ItemsControl must have ItemsSource");
    assert_eq!(source.count(), 1);
    assert_eq!(ValueTypes::to_display_string(source.get_at(0).as_ref()), "Give me 5 or more letter");
    ToolTip::set_is_open(&icon, false);

    window.close();
}
