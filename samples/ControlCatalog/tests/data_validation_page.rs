//! End-to-end tests of `DataValidationPage` and `TextBoxValidationPage`.
//!
//! Not ports: the upstream sample has no tests.

use super::support::*;
use crate::pages::{DataValidationPage, TextBoxValidationPage};
use ferroui_base::data::core::plugins::{BindingPlugins, DataAnnotationsValidationPlugin, IDataValidationPlugin};
use ferroui_base::data::core::ValueTypes;
use ferroui_base::threading::Dispatcher;
use ferroui_base::{Ref, Visual};
use ferroui_controls::{Control, DataValidationErrors, ItemsControl, TextBlock, TextBox, ToolTip, Window};
use std::rc::Rc;

struct DataAnnotationsGuard {
    previous: Vec<Rc<dyn IDataValidationPlugin>>,
}

impl DataAnnotationsGuard {
    fn enable() -> Self {
        let previous = BindingPlugins::data_validators();
        BindingPlugins::update_data_validators(|validators| {
            if !validators.iter().any(|plugin| plugin.is_data_annotations_validation()) {
                validators.insert(0, Rc::new(DataAnnotationsValidationPlugin));
            }
        });
        Self { previous }
    }
}

impl Drop for DataAnnotationsGuard {
    fn drop(&mut self) {
        let previous = std::mem::take(&mut self.previous);
        BindingPlugins::update_data_validators(|validators| *validators = previous);
    }
}

fn show(control: &Ref<Control>) -> Ref<Window> {
    let window = Window::new();
    window.set_width(900.0);
    window.set_height(700.0);
    window.set_content(Some(Control::boxed(control.clone())));
    window.show();
    Dispatcher::ui_thread().run_jobs(None);
    window
}

fn type_text(text_box: &Ref<TextBox>, text: &str) {
    text_box.set_current_value(TextBox::text_property(), Some(text.to_string()));
    Dispatcher::ui_thread().run_jobs(None);
}

fn error_strings(control: &Control) -> Vec<String> {
    DataValidationErrors::get_errors(control)
        .unwrap_or_default()
        .iter()
        .map(|error| ValueTypes::to_display_string(Some(error)))
        .collect()
}

fn visible_texts(root: &Visual) -> Vec<String> {
    root.get_visual_descendants()
        .filter(|visual| visual.is_effectively_visible())
        .filter_map(|visual| visual.cast::<TextBlock>())
        .filter_map(|block| block.text())
        .collect()
}

fn assert_data_validation_page_works(inline_messages: bool) {
    let page = DataValidationPage::new();
    let control: Ref<Control> = page.clone().upcast();
    let window = show(&control);

    let email1 = page.get_control::<TextBox>("Email1");
    let email2 = page.get_control::<TextBox>("Email2");
    let setter_ex = page.get_control::<TextBox>("SetterException");

    assert!(!DataValidationErrors::get_has_errors(&email1));
    assert!(!DataValidationErrors::get_has_errors(&email2));
    assert!(!DataValidationErrors::get_has_errors(&setter_ex));

    // 1. Typing an invalid email into Email1 updates both Email1 and Email2 with DataAnnotations errors.
    type_text(&email1, "dfg");
    assert_eq!(email2.text().as_deref(), Some("dfg"));
    assert!(DataValidationErrors::get_has_errors(&email1), "Email1 must have :error for invalid email");
    assert!(DataValidationErrors::get_has_errors(&email2), "Email2 must have :error for invalid email");
    assert!(email1.classes().contains(":error"));
    assert!(email2.classes().contains(":error"));
    assert_eq!(
        error_strings(&email1),
        vec!["The DataAnnotationsSample field is not a valid e-mail address.".to_string()]
    );
    assert_eq!(
        error_strings(&email2),
        vec!["Error: The DataAnnotationsSample field is not a valid e-mail address.".to_string()]
    );

    window.update_layout();
    if inline_messages {
        // Inline error TextBlocks are visibly rendered under Email1 and Email2 (WinUI/Fluent).
        let email1_texts = visible_texts(&email1);
        let email2_texts = visible_texts(&email2);
        assert!(
            email1_texts.iter().any(|t| t == "The DataAnnotationsSample field is not a valid e-mail address."),
            "Email1 should display inline error text; visible texts: {email1_texts:?}"
        );
        assert!(
            email2_texts.iter().any(|t| t == "Error: The DataAnnotationsSample field is not a valid e-mail address."),
            "Email2 should display converted inline error text; visible texts: {email2_texts:?}"
        );
    } else {
        // SimpleTheme renders a visible error icon Canvas with ToolTip.Tip.
        let tip_host = email1
            .get_visual_descendants()
            .filter(|v| v.is_effectively_visible())
            .filter_map(|v| v.cast::<Control>())
            .find(|c| ToolTip::get_tip(c).is_some())
            .expect("SimpleTheme should display a visible error icon with ToolTip.Tip");
        ToolTip::set_is_open(&tip_host, true);
        Dispatcher::ui_thread().run_jobs(None);
        let tip_items = ferroui_base::metadata::from_markup_value::<Ref<ItemsControl>>(&ToolTip::get_tip(&tip_host))
            .expect("SimpleTheme ToolTip.Tip should be an ItemsControl");
        let source = tip_items.items_source().expect("SimpleTheme ToolTip ItemsSource");
        assert_eq!(source.count(), 1);
        assert_eq!(
            ValueTypes::to_display_string(source.get_at(0).as_ref()),
            "The DataAnnotationsSample field is not a valid e-mail address."
        );
        ToolTip::set_is_open(&tip_host, false);
    }

    // 2. Typing a valid email clears errors on both Email1 and Email2.
    type_text(&email1, "user@example.com");
    assert_eq!(email2.text().as_deref(), Some("user@example.com"));
    assert!(!DataValidationErrors::get_has_errors(&email1));
    assert!(!DataValidationErrors::get_has_errors(&email2));
    assert!(!email1.classes().contains(":error"));
    assert!(!email2.classes().contains(":error"));

    // 3. Typing a short string (< 5 chars) into SetterException triggers ExceptionValidationPlugin + ExceptionConverter.
    type_text(&setter_ex, "abc");
    assert!(DataValidationErrors::get_has_errors(&setter_ex));
    assert!(setter_ex.classes().contains(":error"));
    let setter_errors = error_strings(&setter_ex);
    assert_eq!(setter_errors.len(), 1);
    assert!(
        setter_errors[0].starts_with("Huh, there was an Exception:")
            && setter_errors[0].contains("Give me 5 or more letter please :-) (Parameter 'value')"),
        "unexpected SetterException error: {setter_errors:?}"
    );
    if inline_messages {
        window.update_layout();
        let icon = setter_ex
            .get_visual_descendants()
            .find(|v| {
                matches!(v.name().as_deref(), Some("InlineErrorIcon" | "PART_InlineErrorTemplatePanel"))
                    && v.is_effectively_visible()
            })
            .and_then(|v| v.cast::<Control>())
            .expect("TooltipDataValidationErrors should show visible error icon");
        ToolTip::set_is_open(&icon, true);
        Dispatcher::ui_thread().run_jobs(None);
        window.update_layout();
        let tip = ToolTip::get_tip(&icon);
        let tip_items = tip
            .as_ref()
            .and_then(|v| ferroui_base::metadata::from_markup_value::<Ref<ItemsControl>>(&Some(v.clone())))
            .expect("InlineErrorIcon ToolTip.Tip should be an ItemsControl");
        let source = tip_items.items_source().expect("ToolTip ItemsControl should have ItemsSource");
        assert_eq!(source.count(), 1);
        let tip_text = ValueTypes::to_display_string(source.get_at(0).as_ref());
        assert!(
            tip_text.starts_with("Huh, there was an Exception:")
                && tip_text.contains("Give me 5 or more letter please :-) (Parameter 'value')"),
            "unexpected tooltip text: {tip_text:?}"
        );
        ToolTip::set_is_open(&icon, false);
    }

    // 4. Typing >= 5 chars clears the setter error, re-typing invalid triggers it, and reverting to the
    //    SAME valid string clears it again.
    type_text(&setter_ex, "abcde");
    assert!(!DataValidationErrors::get_has_errors(&setter_ex));
    assert!(!setter_ex.classes().contains(":error"));

    type_text(&setter_ex, "ab");
    assert!(DataValidationErrors::get_has_errors(&setter_ex));

    type_text(&setter_ex, "abcde");
    assert!(!DataValidationErrors::get_has_errors(&setter_ex));

    window.close();
}

#[test]
fn data_validation_page_validates_all_fields_in_winui_theme() {
    let _guard = DataAnnotationsGuard::enable();
    let _app = start_catalog_app();
    assert_data_validation_page_works(true);
}

#[test]
fn data_validation_page_validates_all_fields_in_fluent_theme() {
    let _guard = DataAnnotationsGuard::enable();
    let _app = start_catalog_compositor_application();
    assert_data_validation_page_works(true);
}

#[test]
fn data_validation_page_validates_all_fields_in_simple_theme() {
    let _guard = DataAnnotationsGuard::enable();
    let _app = start_catalog_application();
    assert_data_validation_page_works(false);
}

#[test]
fn text_box_validation_page_reports_indei_errors_from_person_model() {
    let _guard = DataAnnotationsGuard::enable();
    let _app = start_catalog_app();
    let page = TextBoxValidationPage::new();
    let control: Ref<Control> = page.clone().upcast();
    let window = show(&control);

    let boxes: Vec<Ref<TextBox>> = page
        .get_visual_descendants()
        .filter_map(|v| v.cast::<TextBox>())
        .collect();
    let first_name = boxes
        .iter()
        .find(|tb| tb.placeholder_text().as_deref() == Some("First name"))
        .expect("First name TextBox")
        .clone();
    let last_name = boxes
        .iter()
        .find(|tb| tb.placeholder_text().as_deref() == Some("Last name"))
        .expect("Last name TextBox")
        .clone();

    assert_eq!(first_name.text().as_deref(), Some("John"));
    assert_eq!(last_name.text().as_deref(), Some("Doe"));
    assert!(!DataValidationErrors::get_has_errors(&first_name));
    assert!(!DataValidationErrors::get_has_errors(&last_name));

    type_text(&first_name, "");
    assert!(DataValidationErrors::get_has_errors(&first_name));
    assert_eq!(error_strings(&first_name), vec!["First Name Required".to_string()]);
    assert!(!DataValidationErrors::get_has_errors(&last_name));

    type_text(&first_name, "Jane");
    assert!(!DataValidationErrors::get_has_errors(&first_name));

    type_text(&last_name, "   ");
    assert!(DataValidationErrors::get_has_errors(&last_name));
    assert_eq!(error_strings(&last_name), vec!["Last Name Required".to_string()]);

    type_text(&last_name, "Smith");
    assert!(!DataValidationErrors::get_has_errors(&last_name));

    window.close();
}
