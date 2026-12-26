//! The magnifier of the platform over the text while a selection or caret handle of FerroUI is
//! dragged (#1794, docs/porting/native-text-services.md): `android.widget.Magnifier` on the
//! surface of the FerroUI view, from API 28. Below API 28 the top level offers no magnifier.

use ferroui_windowing_contracts::platform::ITextMagnifierImpl;
use ferroui_geometry::Point;
use std::cell::Cell;

/// The API level of `android.widget.Magnifier`.
pub(crate) const MAGNIFIER_SDK: i32 = 28;

/// What the magnifier asks of the Java view. The position is in device-independent pixels of the
/// view; the Java side scales it by the density of the display.
pub(crate) trait IMagnifierView {
    fn show_magnifier(&self, x: f32, y: f32);
    fn hide_magnifier(&self);
}

/// The magnifier of an Android top level.
pub(crate) struct AndroidTextMagnifier {
    view: Box<dyn IMagnifierView>,
    shown: Cell<bool>,
}

impl AndroidTextMagnifier {
    pub(crate) fn new(view: Box<dyn IMagnifierView>) -> Self {
        Self { view, shown: Cell::new(false) }
    }

    /// Whether a system of the API level has the magnifier.
    pub(crate) fn is_supported(sdk: i32) -> bool {
        sdk >= MAGNIFIER_SDK
    }
}

impl ITextMagnifierImpl for AndroidTextMagnifier {
    fn show(&self, position: Point) {
        self.shown.set(true);
        self.view.show_magnifier(position.x as f32, position.y as f32);
    }

    fn hide(&self) {
        if self.shown.replace(false) {
            self.view.hide_magnifier();
        }
    }
}

#[cfg(target_os = "android")]
pub(crate) use imp::ViewMagnifier;

#[cfg(target_os = "android")]
mod imp {
    use super::IMagnifierView;
    use crate::interop::java::{call_void, JavaObject, JavaValue};

    /// The magnifier of a `FerroView`: `showMagnifier`, `hideMagnifier`.
    pub(crate) struct ViewMagnifier {
        view: JavaObject,
    }

    impl ViewMagnifier {
        pub(crate) fn new(view: JavaObject) -> Self {
            Self { view }
        }
    }

    impl IMagnifierView for ViewMagnifier {
        fn show_magnifier(&self, x: f32, y: f32) {
            call_void(&self.view, "showMagnifier", "(FF)V", &[JavaValue::Float(x), JavaValue::Float(y)]);
        }

        fn hide_magnifier(&self) {
            call_void(&self.view, "hideMagnifier", "()V", &[]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    struct View(Rc<RefCell<Vec<String>>>);

    impl IMagnifierView for View {
        fn show_magnifier(&self, x: f32, y: f32) {
            self.0.borrow_mut().push(format!("show {x},{y}"));
        }
        fn hide_magnifier(&self) {
            self.0.borrow_mut().push("hide".into());
        }
    }

    #[test]
    fn the_magnifier_follows_the_handle_and_is_hidden_once_on_release() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let magnifier = AndroidTextMagnifier::new(Box::new(View(log.clone())));
        // Nothing to hide before it was shown.
        magnifier.hide();
        magnifier.show(Point::new(10.0, 20.5));
        magnifier.show(Point::new(18.0, 20.5));
        magnifier.hide();
        magnifier.hide();
        assert_eq!(*log.borrow(), ["show 10,20.5", "show 18,20.5", "hide"]);
    }

    #[test]
    fn the_magnifier_exists_from_api_28() {
        assert!(!AndroidTextMagnifier::is_supported(27));
        assert!(AndroidTextMagnifier::is_supported(28));
    }
}
