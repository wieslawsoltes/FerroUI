//! What a frame records: scrolling nothing, and an edit only the page that it changes.

use super::views::pages;
use super::{run, settle, Stage};
use crate::WordCommand;
use ferroui_base::input::RawInputModifiers;
use ferroui_base::{Point, Vector};
use ferroui_platform_integration::headless::HeadlessWindowExtensions;
use std::collections::BTreeMap;

impl Stage {
    /// How often each page that is shown was recorded, with what is marked on it.
    fn recorded(&self) -> BTreeMap<usize, (usize, usize)> {
        let views = self.editor.canvas().page_views();
        let count =
            |view: &ferroui_base::Ref<crate::canvas::PageView>| (view.page(), view.recorded());
        views.iter().map(count).collect()
    }

    fn wheel(&self, lines: f64) {
        let at = Point::new(500.0, 400.0);
        self.window
            .mouse_wheel(at, Vector::new(0.0, lines), RawInputModifiers::NONE);
        self.show();
    }
}

#[test]
fn scrolling_records_no_page_again() {
    run(|| {
        let stage = pages();
        let mut known = stage.recorded();
        let seen = stage.editor.canvas().viewport();
        for lines in [1.0, 1.0, 2.0, 4.0, 4.0, -3.0, -3.0, 2.0] {
            stage.wheel(lines);
            let now = stage.recorded();
            for (page, count) in &now {
                // A page that comes into sight is recorded once.
                let before = known.get(page).copied().unwrap_or((1, 1));
                assert!(count.0 <= before.0 && count.1 <= before.1, "page {page}");
            }
            known = now;
        }
        assert_ne!(stage.editor.canvas().viewport().y, seen.y);
    });
}

#[test]
fn typing_records_only_its_page() {
    run(|| {
        let stage = pages();
        assert!(stage.run(WordCommand::ZoomWholePage));
        stage.editor.canvas().set_zoom(0.3, false);
        settle();
        stage.wait();
        stage.show();
        let before = stage.recorded();
        assert!(before.len() > 2, "several pages are seen");
        let here = stage.editor.canvas().focus_page();
        stage.write("more");
        stage.show();
        for (page, count) in stage.recorded() {
            let old = before[&page].0;
            match page == here {
                true => assert!(count.0 > old, "page {page}"),
                false => assert_eq!(count.0, old, "page {page}"),
            }
        }
    });
}
