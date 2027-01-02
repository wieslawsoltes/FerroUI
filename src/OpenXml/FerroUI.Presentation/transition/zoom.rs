//! The way from a slide into the picture of another one, and back.

use super::draw::{smooth, Frame};
use super::stage::Stage;
use ferroui_drawingml::drawing::{Group, Scene};
use ferroui_geometry::{Matrix, Rect, Size};
use ferroui_rendering_contracts::platform::IPlatformRenderInterface;
use std::rc::Rc;

/// How one slide becomes larger until its picture on another one fills the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ZoomWay {
    /// Where the picture is on the slide that has it.
    pub picture: Rect,
    /// In milliseconds.
    pub duration: f64,
    /// Whether the picture has the background of its slide.
    pub shows_background: bool,
}

/// How much of the way the target needs until nothing of the picture is seen through it, which can
/// be an older or another one.
const FADE: f64 = 0.3;

impl ZoomWay {
    /// Where everything on the outer slide is, when a part of the way is gone. At the end of it the
    /// picture is as large as the slide. What is in the middle grows by the same factor in each
    /// moment, so that the way looks as if it had one speed.
    pub fn camera(&self, size: Size, part: f64) -> Matrix {
        let axis = |start: f64, length: f64, whole: f64| {
            let full = whole / length.max(1e-3);
            let scale = full.powf(part);
            let gone = if (full - 1.0).abs() < 1e-6 { part } else { (scale - 1.0) / (full - 1.0) };
            (scale, -start * full * gone)
        };
        let (x, left) = axis(self.picture.x, self.picture.width, size.width);
        let (y, top) = axis(self.picture.y, self.picture.height, size.height);
        Matrix::create_scale(x, y) * Matrix::create_translation(left, top)
    }

    /// What is seen when a part of the way from the outer slide into the inner one is gone.
    pub fn draw(
        &self,
        render: &dyn IPlatformRenderInterface,
        size: Size,
        (outer, inner): (&Frame, &Frame),
        progress: f64,
    ) -> Scene {
        if progress <= 0.0 || size.width <= 0.0 || size.height <= 0.0 {
            return Scene::clone(&outer.whole);
        }
        if progress >= 1.0 {
            return Scene::clone(&inner.whole);
        }
        let part = smooth(progress);
        let camera = self.camera(size, part);
        let in_picture = Matrix::create_scale(self.picture.width / size.width, self.picture.height / size.height)
            * Matrix::create_translation(self.picture.x, self.picture.y)
            * camera;
        let mut stage = Stage::new(render, size);
        stage.add(&outer.whole, Some(camera), None, 1.0);
        let clip = Some(stage.rectangle(stage.area()));
        let opacity = (progress / FADE).min(1.0);
        if self.shows_background {
            stage.add(&inner.whole, Some(in_picture), clip, opacity);
        } else {
            stage.add(&inner.background, Some(in_picture), clip.clone(), part);
            stage.add(&inner.content, Some(in_picture), clip, opacity);
        }
        let mut scene = Scene::new();
        let clip = Some(stage.rectangle(stage.area()));
        scene.group(Group { clip, content: Rc::new(stage.scene), ..Group::default() });
        scene
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_geometry::Point;

    #[test]
    fn the_picture_fills_the_slide_at_the_end_of_the_way() {
        let size = Size::new(1_280.0, 720.0);
        let way = ZoomWay { picture: Rect::new(700.0, 100.0, 320.0, 180.0), duration: 1_000.0, shows_background: true };
        assert_eq!(way.camera(size, 0.0), Matrix::IDENTITY);
        let at = |part: f64, point: Point| point * way.camera(size, part);
        let close = |one: Point, two: Point| (one.x - two.x).abs() < 1e-6 && (one.y - two.y).abs() < 1e-6;
        assert!(close(at(1.0, way.picture.top_left()), Point::new(0.0, 0.0)));
        assert!(close(at(1.0, way.picture.bottom_right()), Point::new(1_280.0, 720.0)));
        // In the middle of the way the picture is twice as large, and no edge of the slide is seen.
        let middle = way.picture.transform_to_aabb(way.camera(size, 0.5));
        assert!((middle.width - 640.0).abs() < 1e-6, "{middle:?}");
        let whole = Rect::from_size(size).transform_to_aabb(way.camera(size, 0.5));
        assert!(whole.x <= 0.0 && whole.y <= 0.0 && whole.right() >= 1_280.0 && whole.bottom() >= 720.0, "{whole:?}");
    }

    #[test]
    fn a_picture_as_large_as_the_slide_only_moves() {
        let size = Size::new(960.0, 540.0);
        let way = ZoomWay { picture: Rect::new(96.0, 0.0, 960.0, 540.0), duration: 1.0, shows_background: true };
        assert_eq!(Point::new(96.0, 0.0) * way.camera(size, 0.5), Point::new(48.0, 0.0));
    }
}
