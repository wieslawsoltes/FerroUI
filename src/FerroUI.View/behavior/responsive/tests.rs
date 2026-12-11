use super::{
    adaptive, adaptive_class, aspect_ratio, aspect_ratio_class, breakpoint_range, Comparison,
};
use crate::prelude::*;
use ferroui_controls::testing::{TestServices, UnitTestApplication};
use ferroui_controls::{Border, Control, Window};

#[test]
fn responsive_rust_behaviors_follow_real_native_bounds() {
    use Comparison::{GreaterThanOrEqual, LessThan};

    let _app = UnitTestApplication::start(TestServices::styled_window());
    let owner = Owner::new_root();
    let view = owner.with(|| {
        rsx! { Border {
            width: 160.0, height: 80.0,
            behaviors: [
                adaptive(None, None, [
                    adaptive_class("wide", false, None,
                        breakpoint_range(Some(100.0), GreaterThanOrEqual, None, LessThan),
                        breakpoint_range(None, GreaterThanOrEqual, None, LessThan)),
                ]),
                aspect_ratio(None, None, [
                    aspect_ratio_class(":landscape", true, None,
                        breakpoint_range(Some(1.5), GreaterThanOrEqual, None, LessThan)),
                ]),
            ],
        }}
        .mount()
    });
    let window = Window::new();
    window.set_content(Some(Control::boxed(&view)));
    window.show();
    window.update_layout();
    let card = view.cast::<Border>().unwrap();
    assert!(card.classes().contains("wide"));
    assert!(card.classes().contains(":landscape"));
    card.set_width(60.0);
    window.update_layout();
    assert!(!card.classes().contains("wide"));
    assert!(!card.classes().contains(":landscape"));
    window.close();
    owner.dispose();
}
