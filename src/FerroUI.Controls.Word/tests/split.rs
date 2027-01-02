//! Two views of one document.

use super::views::pages;
use super::{run, settle, Stage};
use crate::{WordCanvas, WordCommand as C, WordTool};
use ferroui_base::{Point, Rect, Ref};
use ferroui_controls::{Border, ScrollViewer};
use ferroui_word_model::{Path, Position, StoryId};

impl Stage {
    fn viewer(&self, index: usize) -> (Ref<WordCanvas>, Ref<ScrollViewer>) {
        let mut viewers = self.editor.viewers();
        let (canvas, viewer) = viewers.nth(index).expect("the view is there");
        (canvas.clone(), viewer)
    }

    /// Where the views are in the window, and how far their pages are scrolled.
    fn split_views(&self) -> Vec<(Rect, f64)> {
        let viewers = self.editor.viewers().map(|(_, viewer)| {
            let size = viewer.bounds().size();
            let corner = viewer.translate_point(Point::default(), &self.window);
            let corner = corner.expect("the view is in the window");
            let area = Rect::new(corner.x, corner.y, size.width, size.height);
            (area, viewer.offset().y)
        });
        viewers.collect()
    }

    fn is_lower(&self) -> bool {
        self.editor.lower_canvas().is_some()
    }

    /// Takes the edge of a pane to another place.
    fn drag_pane(&self, by: f64) -> [f64; 2] {
        let pane = self.editor.open_panes().pop().expect("a pane is open");
        let before = pane.view.bounds();
        let at = Point::new(2.0, before.height / 2.0);
        let at = pane.view.translate_point(at, &self.window).unwrap();
        self.press(at, Point::new(at.x + by, at.y));
        self.show();
        [before.width, pane.view.bounds().width]
    }

    fn drag_edge(&self, to: f64) {
        let edge = self.window.get_visual_descendants();
        let mut edge = edge.filter_map(|part| part.downcast::<Border>().ok());
        let edge = edge.find(|edge| edge.name().as_deref() == Some("PART_SplitEdge"));
        let edge = edge.expect("the template has an edge");
        let size = edge.bounds();
        let middle = Point::new(size.width / 2.0, size.height / 2.0);
        let at = edge.translate_point(middle, &self.window).unwrap();
        self.press(at, Point::new(at.x, to));
        self.show();
    }
}

#[test]
fn a_split_editor_shows_two_places() {
    run(|| {
        let stage = pages();
        let before = stage.split_views();
        assert_eq!(before.len(), 1);
        assert!(stage.run(C::SplitWindow));
        stage.show();
        assert!(stage.editor.is_split() && !stage.is_lower());
        let views = stage.split_views();
        // They are of one height, and go on with each other.
        assert!((views[0].0.height - views[1].0.height).abs() < 1.5);
        assert!(views[0].0.bottom() < views[1].0.y);
        assert_eq!(views[0].1, before[0].1);
        assert!((views[1].1 - views[0].1 - views[0].0.height).abs() < 1.5);

        // The caret moves far away, and only the view with it follows.
        stage.keys("Ctrl+Home");
        stage.show();
        let now = stage.split_views();
        assert!(now[0].1 < 60.0);
        assert_eq!(now[1].1, views[1].1);

        // A click into the lower view goes on there.
        let inside = now[1].0.center();
        stage.click(inside);
        stage.show();
        assert!(stage.is_lower() && stage.viewer(1).0.is_focused());
        let at = stage
            .session
            .read(|editor| editor.selection().focus.clone());
        assert!(at.path.index() > 10, "{at:?}");
        stage.write("X");
        stage.keys("Ctrl+End");
        stage.show();
        let last = stage.split_views();
        assert_eq!(last[0].1, now[0].1);
        assert!(last[1].1 > now[1].1);

        // The next pane is the upper view, and behind it the lower one again.
        stage.keys("F6");
        assert!(!stage.is_lower() && stage.viewer(0).0.is_focused());
        stage.keys("F6");
        assert!(stage.is_lower());

        // What is left is the view where the user worked.
        stage.keys("Ctrl+Alt+S");
        stage.show();
        assert!(!stage.editor.is_split());
        let left = stage.split_views();
        assert_eq!(left.len(), 1);
        assert!(stage.editor.canvas().is_focused());
        // It is higher than before, so its end can be reached with less.
        assert!(
            left[0].1 > now[1].1 && left[0].1 <= last[1].1,
            "{left:?} {last:?}"
        );
    });
}

#[test]
fn an_edit_is_seen_in_both_views() {
    run(|| {
        let stage = pages();
        stage.keys("Ctrl+Home");
        assert!(stage.run(C::SplitWindow));
        stage.viewer(1).1.scroll_to_home();
        stage.show();
        let place = |index: usize| {
            let (canvas, _) = stage.viewer(index);
            let at = Position::new(StoryId::BODY, Path::top(1), 0);
            stage.session.locate(|_, locator| {
                let caret = locator.caret(&at, false, 0).expect("the page is made");
                canvas.to_canvas(0, caret.place.bounds().top_left())
            })
        };
        assert_eq!(place(0), place(1));
        let old = place(1);
        stage.keys("Enter");
        stage.show();
        assert_eq!(place(0), place(1));
        assert!(place(1).y >= old.y);
        assert_eq!(stage.text(1), "word0");

        // The tool that was chosen for one view is used in the other one.
        stage.editor.canvas().set_tool(WordTool::TextBox);
        let area = stage.split_views()[1].0;
        let from = Point::new(area.center().x, area.y + 60.0);
        stage.press(from, Point::new(from.x + 120.0, from.y + 60.0));
        assert!(stage.is_lower());
        assert_eq!(stage.viewer(0).0.tool(), WordTool::Select);
        assert_eq!(stage.viewer(1).0.tool(), WordTool::Select);
        let drawn = stage
            .session
            .read(|editor| editor.document().drawings(StoryId::BODY).len());
        assert_eq!(drawn, 1);
    });
}

#[test]
fn the_zoom_keeps_the_place_of_each_view() {
    run(|| {
        let stage = pages();
        assert!(stage.run(C::SplitWindow));
        stage.keys("Ctrl+Home");
        stage.show();
        let middle = |index: usize| {
            let (canvas, viewer) = stage.viewer(index);
            let (offset, seen) = (viewer.offset(), viewer.viewport());
            let at = Point::new(offset.x + seen.width / 2.0, offset.y + seen.height / 2.0);
            let page = canvas.page_at(at).expect("a page is seen");
            (page, canvas.to_page(page, at).y)
        };
        let before = [middle(0), middle(1)];
        stage.editor.zoom_by(1.5);
        stage.show();
        for (index, (page, y)) in before.into_iter().enumerate() {
            let now = middle(index);
            assert_eq!(now.0, page);
            assert!((now.1 - y).abs() < 30.0, "{now:?} {y}");
        }
        assert_eq!(stage.viewer(0).0.zoom(), stage.viewer(1).0.zoom());
    });
}

#[test]
fn the_edge_of_a_split_editor_is_moved_and_lets_go() {
    run(|| {
        let stage = pages();
        assert!(stage.run(C::SplitWindow));
        stage.show();
        let views = stage.split_views();
        stage.drag_edge(views[0].0.y + 120.0);
        let now = stage.split_views();
        assert!((now[0].0.height - 120.0).abs() < 8.0, "{now:?}");
        let all = |views: &[(Rect, f64)]| views[0].0.height + views[1].0.height;
        assert!((all(&now) - all(&views)).abs() < 1.5);

        // At the top only the lower one is left, with its place.
        stage.drag_edge(views[0].0.y + 4.0);
        assert!(!stage.editor.is_split());
        let left = stage.split_views();
        assert!((left[0].1 - now[1].1).abs() < 1.5, "{left:?} {now:?}");

        // Another document is at its beginning in both views, and screens are not split.
        assert!(stage.run(C::SplitWindow));
        stage.show();
        assert!(stage.run(C::ReadView));
        stage.show();
        assert!(!stage.editor.is_split());
        assert!(!stage.run(C::SplitWindow));
        settle();
        assert!(!stage.editor.is_split());
    });
}

#[test]
fn a_pane_is_made_wider_at_its_edge() {
    run(|| {
        let stage = pages();
        assert!(stage.run(C::StylesPane));
        stage.show();
        let [before, now] = stage.drag_pane(-60.0);
        assert!((now - before - 60.0).abs() < 8.0, "{before} {now}");
    });
}
