//! Not from the reference: the Fluent styles constructed in code
//! ([`TreeDataGridFluentTheme`](crate::TreeDataGridFluentTheme), #1549) present the control as the
//! document included by its URI does.

use crate::{TreeDataGrid, TreeDataGridFluentTheme};
use ferroui_base::controls::ResourceKey;
use ferroui_base::Ref;
use ferroui_controls::primitives::TemplatedControl;
use ferroui_controls::testing::{TestServices, UnitTestApplication};
use ferroui_controls::{Application, Control, Window};

#[test]
fn fluent_styles_constructed_in_code_template_the_control() {
    let services = TestServices::styled_window()
        .with_theme(|| ferroui_themes_fluent::FluentTheme::new().as_style());
    let _app = UnitTestApplication::start(services);
    let theme = TreeDataGridFluentTheme::new();
    // The control theme of the generic document, which the Fluent one includes, and a brush of
    // the Fluent document itself.
    assert!(theme
        .try_get_resource(&ResourceKey::from(TreeDataGrid::TYPE), None)
        .is_some());
    assert!(theme
        .try_get_resource(&ResourceKey::from("TreeDataGridGridLinesBrush"), None)
        .is_some());
    Application::current()
        .expect("the application")
        .styles()
        .add(theme.as_style());

    let grid = TreeDataGrid::new();
    let window = Window::new();
    window.set_content(Some(Control::boxed(&grid.clone().upcast::<Control>())));
    window.show();
    let templated: Ref<TemplatedControl> = grid.upcast();
    assert!(
        templated.template().is_some(),
        "the control theme set no template"
    );
}
