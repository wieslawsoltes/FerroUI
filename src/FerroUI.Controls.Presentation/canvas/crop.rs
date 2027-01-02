//! Cropping a picture: its edges are moved over it, or it is moved behind them.

use super::overlay::rect_of;
use super::pointer::{to_emu, Drag, Keys};
use super::target::Target;
use super::SlideCanvas;
use ferroui_base::{Point, Rect};
use ferroui_drawingml::fill::RelativeInsets;
use ferroui_openxml::units::emu_to_pixels;
use ferroui_presentation::edit::ResizeHandle;
use ferroui_presentation::render::LaidShape;

/// The whole picture, in the coordinates of its shape.
#[derive(Clone, Copy)]
pub(super) struct CropFrame {
    pub whole: Rect,
}

pub(super) struct CropDrag {
    side: Option<ResizeHandle>,
    start: Point,
    frame: CropFrame,
    kept: Rect,
}

impl SlideCanvas {
    /// The picture that is cropped now.
    pub fn cropped(&self) -> Option<u32> {
        self.cropped.get()
    }

    /// Begins to crop the selected picture, or ends it.
    pub fn toggle_crop(&self) -> bool {
        if self.cropped.take().is_none() {
            self.leave_points();
            let picture = self.read(|editor| {
                let id = editor.selection().single()?;
                editor.laid().shape(id)?.shape.picture_fill().map(|_| id)
            });
            self.cropped.set(picture.flatten());
        }
        self.notify_mode();
        self.cropped.get().is_some()
    }

    pub(super) fn crop_frame(&self, laid: &LaidShape) -> Option<CropFrame> {
        let crop = laid.shape.picture_fill()?.crop;
        let part = |value: i32| f64::from(value) / 100_000.0;
        let (width, height) = (laid.size().width, laid.size().height);
        let (shown_x, shown_y) = (1.0 - part(crop.left) - part(crop.right), 1.0 - part(crop.top) - part(crop.bottom));
        let (full_width, full_height) = (width / shown_x.max(0.001), height / shown_y.max(0.001));
        let (x, y) = (-part(crop.left) * full_width, -part(crop.top) * full_height);
        Some(CropFrame { whole: Rect::new(x, y, full_width, full_height) })
    }

    pub(super) fn crop_target(&self, at: Point) -> Option<Target> {
        let laid = self.laid()?;
        let shape = laid.shape(self.cropped.get()?)?;
        let own = self.to_sheet(at) * shape.to_sheet().try_invert()?;
        let (size, reach) = (shape.size(), self.on_sheet(10.0));
        let near = |one: f64, two: f64| (one - two).abs() <= reach;
        let side = ResizeHandle::ALL.into_iter().find(|side| {
            let x = f64::from(side.x + 1) / 2.0 * size.width;
            let y = f64::from(side.y + 1) / 2.0 * size.height;
            near(own.x, x) && near(own.y, y)
        });
        if side.is_some() {
            return Some(Target::Crop(side));
        }
        let whole = self.crop_frame(shape)?.whole;
        whole.contains(own).then_some(Target::Crop(None))
    }

    pub(super) fn press_crop(&self, side: Option<ResizeHandle>, start: Point) {
        let Some(laid) = self.laid() else { return };
        let Some(shape) = self.cropped.get().and_then(|id| laid.shape(id)) else { return };
        let Some(frame) = self.crop_frame(shape) else { return };
        self.edit(|editor| editor.begin_gesture());
        let kept = Rect::from_size(shape.size());
        *self.drag.borrow_mut() = Drag::Crop(CropDrag { side, start, frame, kept });
    }

    pub(super) fn drag_crop(&self, drag: &CropDrag, point: Point, keys: Keys) {
        let CropDrag { side, start, frame: CropFrame { whole }, kept } = *drag;
        let Some(id) = self.cropped.get() else { return };
        self.edit(|editor| {
            editor.update_gesture(|editor| {
                let laid = editor.laid();
                let Some(shape) = laid.shape(id) else { return };
                let to_sheet = shape.to_sheet();
                let Some(back) = to_sheet.try_invert() else { return };
                let (from, to) = (start * back, point * back);
                let (x, y) = (to.x - from.x, to.y - from.y);
                let (mut new, mut picture) = (kept, whole);
                match side {
                    None => picture = Rect::new(whole.x + x, whole.y + y, whole.width, whole.height),
                    Some(side) => {
                        let (mut left, mut top, mut right, mut bottom) = (kept.x, kept.y, kept.right(), kept.bottom());
                        match side.x {
                            1.. => right = (right + x).max(left + 1.0),
                            0 => {}
                            _ => left = (left + x).min(right - 1.0),
                        }
                        match side.y {
                            1.. => bottom = (bottom + y).max(top + 1.0),
                            0 => {}
                            _ => top = (top + y).min(bottom - 1.0),
                        }
                        if keys.control {
                            // The opposite side moves the other way.
                            let (by_left, by_right) = (left - kept.x, right - kept.right());
                            let (by_top, by_bottom) = (top - kept.y, bottom - kept.bottom());
                            (left, right) = (left - by_right, right - by_left);
                            (top, bottom) = (top - by_bottom, bottom - by_top);
                        }
                        new = rect_of(Point::new(left, top), Point::new(right, bottom));
                    }
                }
                let part = |length: f64, whole: f64| (length / whole.max(0.001) * 100_000.0).round() as i32;
                let crop = RelativeInsets {
                    left: part(new.x - picture.x, picture.width),
                    top: part(new.y - picture.y, picture.height),
                    right: part(picture.right() - new.right(), picture.width),
                    bottom: part(picture.bottom() - new.bottom(), picture.height),
                };
                // The shape turns around its middle, which moves with its edges.
                let center = new.center() * to_sheet * shape.around().try_invert().unwrap_or_default();
                let place = Rect::new(center.x - new.width / 2.0, center.y - new.height / 2.0, new.width, new.height);
                editor.crop_picture(crop, to_emu(place));
            })
        });
    }

    /// Crops the selected picture to a ratio of its sides, as large as it can be.
    pub fn crop_to_ratio(&self, width: f64, height: f64) -> bool {
        let Some(laid) = self.laid() else { return false };
        let Some(id) = self.read(|editor| editor.selection().single()).flatten() else { return false };
        let Some((shape, frame)) = laid.shape(id).and_then(|shape| Some((shape, self.crop_frame(shape)?))) else {
            return false;
        };
        let whole = frame.whole;
        let scale = (whole.width / width).min(whole.height / height);
        self.crop_to(shape, whole, (width * scale, height * scale))
    }

    /// Shows all of the selected picture (`fills` is false), or as much as fills its shape, without
    /// stretching it.
    pub fn crop_to_shape(&self, fills: bool) -> bool {
        let Some(laid) = self.laid() else { return false };
        let Some(id) = self.read(|editor| editor.selection().single()).flatten() else { return false };
        let Some(shape) = laid.shape(id) else { return false };
        let Some(size) = self.read(|editor| editor.picture_size(id)).flatten() else { return false };
        let (width, height) = (emu_to_pixels(size.0), emu_to_pixels(size.1));
        let area = shape.size();
        let (one, two) = (area.width / width, area.height / height);
        let scale = if fills { one.max(two) } else { one.min(two) };
        // How much of the picture is beside the shape, on each side.
        let beside = |area: f64, length: f64| ((1.0 - area / (length * scale)) / 2.0 * 100_000.0).round() as i32;
        let (x, y) = (beside(area.width, width), beside(area.height, height));
        let crop = RelativeInsets { left: x, top: y, right: x, bottom: y };
        let bounds = shape.transform.bounds;
        self.edit(|editor| editor.crop_picture(crop, bounds)).unwrap_or(false)
    }

    /// Crops to a size in the middle of the whole picture.
    fn crop_to(&self, shape: &LaidShape, whole: Rect, size: (f64, f64)) -> bool {
        let part = |room: f64, length: f64| ((1.0 - length / room) / 2.0 * 100_000.0).round() as i32;
        let (x, y) = (part(whole.width, size.0), part(whole.height, size.1));
        let crop = RelativeInsets { left: x, top: y, right: x, bottom: y };
        let center = whole.center() * shape.matrix;
        let place = Rect::new(center.x - size.0 / 2.0, center.y - size.1 / 2.0, size.0, size.1);
        self.edit(|editor| editor.crop_picture(crop, to_emu(place))).unwrap_or(false)
    }
}
