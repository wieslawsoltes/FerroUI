//! The small tool bar beside text that was selected with the pointer.

use super::{run, settle, stage, Stage};
use crate::WordCommand as C;
use ferroui_base::input::{MouseButton, RawInputModifiers};
use ferroui_base::{Point, Ref};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{Button, Control};
use ferroui_platform_integration::headless::HeadlessWindowExtensions;
use std::time::Duration;

impl Stage {
    fn bar(&self) -> Option<Ref<Control>> {
        let bar = self.editor.mini_bar().borrow().clone()?;
        assert!(bar.popup.is_open());
        bar.popup.child()
    }

    /// Selects a part of the first paragraph with the pointer, and waits for the bar.
    fn sweep(&self, from: usize, to: usize) {
        let start = self.start();
        let from = self.middle(&start.with_offset(from));
        let to = self.middle(&start.with_offset(to));
        let (button, none) = (MouseButton::Left, RawInputModifiers::NONE);
        self.window.mouse_move(from, none);
        self.window.mouse_down(from, button, none);
        self.window
            .mouse_move(to, RawInputModifiers::LEFT_MOUSE_BUTTON);
        self.window.mouse_up(to, button, none);
        settle();
        std::thread::sleep(Duration::from_millis(300));
        settle();
        settle();
    }

    /// Clicks a button of the bar.
    fn press_in_bar(&self, name: &str) {
        let bar = self.bar().expect("the bar is shown");
        let button = bar
            .get_visual_descendants()
            .filter_map(|part| part.downcast::<Button>().ok())
            .find(|part| AutomationProperties::get_name(part).as_deref() == Some(name))
            .unwrap_or_else(|| panic!("the bar has {name}"));
        let bounds = button.bounds();
        let middle = Point::new(bounds.width / 2.0, bounds.height / 2.0);
        let at = button.translate_point(middle, &self.window);
        self.click(at.expect("the bar is in the window"));
    }

    fn is_bold(&self) -> bool {
        self.session
            .ask(|editor| editor.format().run.bold == Some(true))
    }
}

#[test]
fn a_swept_selection_gets_a_bar_that_formats_it() {
    run(|| {
        let stage = stage();
        stage.write("one two three");
        assert!(stage.bar().is_none());
        stage.sweep(4, 7);
        assert!(stage.bar().is_some());
        stage.press_in_bar("Bold");
        assert!(stage.is_bold());
        // It stays for more, and the keys still go to the text.
        assert!(stage.bar().is_some());
        stage.press_in_bar("Bold");
        assert!(!stage.is_bold());
        stage.editor.set_font_size(30.0);
        stage.write("x");
        assert!(stage.bar().is_none());
        assert_eq!(stage.text(0).len(), "one x three".len());
    });
}

#[test]
fn the_bar_goes_with_the_pointer_and_with_other_work() {
    run(|| {
        let stage = stage();
        stage.write("one two three");
        stage.sweep(4, 7);
        let near = stage.middle(&stage.start().with_offset(7));
        let none = RawInputModifiers::NONE;
        stage.window.mouse_move(near, none);
        settle();
        assert!(stage.bar().is_some());
        stage
            .window
            .mouse_move(Point::new(near.x, near.y + 400.0), none);
        settle();
        assert!(stage.bar().is_none());
        // Without a selection there is nothing to show it for.
        stage.click(stage.middle(&stage.start()));
        std::thread::sleep(Duration::from_millis(300));
        settle();
        assert!(stage.bar().is_none());
        stage.sweep(4, 7);
        assert!(stage.bar().is_some());
        stage.run(C::Copy);
        stage.keys("Escape");
        assert!(stage.bar().is_none());
    });
}

#[test]
fn the_bar_can_be_turned_off_and_is_not_for_readers() {
    run(|| {
        let stage = stage();
        stage.write("one two three");
        stage.editor.set_shows_mini_bar(false);
        stage.sweep(4, 7);
        assert!(stage.bar().is_none());
        stage.editor.set_shows_mini_bar(true);
        stage.editor.set_is_read_only(true);
        stage.sweep(0, 3);
        assert!(stage.bar().is_none());
    });
}

#[test]
fn the_menu_for_text_has_the_bar_above_it() {
    run(|| {
        let stage = stage();
        stage.write("one two three");
        stage.sweep(4, 7);
        stage.keys("Escape");
        let at = stage.middle(&stage.start().with_offset(5));
        let none = RawInputModifiers::NONE;
        let right = |at| {
            stage.window.mouse_move(at, none);
            stage.window.mouse_down(at, MouseButton::Right, none);
            stage.window.mouse_up(at, MouseButton::Right, none);
            settle();
            settle();
        };
        right(at);
        assert!(stage.bar().is_some());
        stage.press_in_bar("Italic");
        let is_italic = stage.session.ask(|editor| editor.format().run.italic);
        assert_eq!(is_italic, Some(true));
        // Another click beside the selection takes the selection away.
        stage.click(stage.middle(&stage.start().with_offset(1)));
        stage.click(stage.middle(&stage.start().with_offset(1)));
        assert!(stage.bar().is_none());
    });
}
