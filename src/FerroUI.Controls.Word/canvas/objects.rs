//! Pictures, shapes and text boxes under the pointer: moving, sizing, turning and cropping.

use super::pointer::Keys;
use super::target::Handle;
use super::WordCanvas;
use crate::commands::WordCommand;
use crate::dialogs::WrapStyle;
use ferroui_base::{Matrix, Point, Rect};
use ferroui_openxml::units::{emu_to_pixels, pixels_to_emu};
use ferroui_word_layout::{ObjectPlace, Patch};
use ferroui_word_model::edit::{Action, ObjectOrder};
use ferroui_word_model::{
    Anchor, Drawing, HorizontalBase, Object, Place, Position, TextWrap, VerticalBase, WrapSide,
};
use std::sync::Arc;

/// The smallest size an object is dragged to.
const SMALLEST: f64 = 4.0;

/// An object that is changed with the pointer. Everything is as it was when the button went down.
pub(super) struct ObjectDrag {
    /// Where the pointer was in the control.
    start: Point,
    /// Without a handle the object moves.
    handle: Option<Handle>,
    page: usize,
    place: Patch,
    position: Position,
    anchor: Option<Arc<Anchor>>,
    /// Degrees.
    rotation: f64,
    /// What is cut off at the left, the top, the right and the bottom, as parts of the picture.
    crop: Option<[f64; 4]>,
    /// The object keeps its form when a corner is dragged.
    keeps_form: bool,
    /// The pointer has moved far enough.
    pub is_moving: bool,
}

impl ObjectDrag {
    pub fn is_far(&self, at: Point) -> bool {
        super::pointer::far(self.start, at)
    }
}

fn drawing_of(object: &ObjectPlace) -> Option<&Drawing> {
    match &*object.object {
        Object::Drawing(drawing) => Some(drawing),
        _ => None,
    }
}

impl WordCanvas {
    pub(super) fn start_object(
        &self,
        object: &ObjectPlace,
        handle: Option<Handle>,
        start: Point,
    ) -> Option<ObjectDrag> {
        let drawing = drawing_of(object)?;
        let is_picture = drawing.picture_resource().is_some();
        let crop = self.is_cropping.get() && is_picture;
        self.edit(|editor| editor.begin_gesture());
        Some(ObjectDrag {
            start,
            handle,
            page: object.page,
            place: object.place,
            position: object.position.clone(),
            anchor: drawing.anchor.clone(),
            rotation: f64::from(drawing.rotation()) / 60_000.0,
            crop: crop.then(|| drawing.crop().map(|part| f64::from(part) / 100_000.0)),
            keeps_form: is_picture || drawing.graphic_content().is_none(),
            is_moving: false,
        })
    }

    pub(super) fn drag_object(&self, drag: &ObjectDrag, at: Point, keys: Keys) {
        let zoom = self.zoom.get();
        let moved = Point::new((at.x - drag.start.x) / zoom, (at.y - drag.start.y) / zoom);
        match drag.handle {
            None => {
                let moved = if keys.shift {
                    // Along one axis only.
                    if moved.x.abs() >= moved.y.abs() {
                        Point::new(moved.x, 0.0)
                    } else {
                        Point::new(0.0, moved.y)
                    }
                } else {
                    moved
                };
                let corner = drag.place.rect.position();
                let to = Point::new(corner.x + moved.x, corner.y + moved.y);
                self.change_object(drag, to, &|_| {});
            }
            Some(Handle::Rotate) => {
                let middle = drag.place.matrix.transform(drag.place.rect.center());
                let point = self.to_page(drag.page, at);
                let angle = (point.y - middle.y).atan2(point.x - middle.x).to_degrees() + 90.0;
                let step = if keys.shift { 15.0 } else { 1.0 };
                let mut angle = (angle / step).round() * step;
                // The upright places are easy to find.
                let upright = (angle / 90.0).round() * 90.0;
                if (angle - upright).abs() < 3.0 && !keys.alt {
                    angle = upright;
                }
                let rotation = (angle.rem_euclid(360.0) * 60_000.0).round() as i32;
                self.change_object(drag, drag.place.rect.position(), &|drawing| {
                    drawing.set_rotation(rotation);
                });
            }
            Some(Handle::Resize(x, y)) => {
                let (rect, crop) = resized(drag, (x, y), moved, keys);
                // The rectangle turns around another middle now, so the side that stays would move.
                let old = drag.place.rect.center();
                let new = turn(drag.rotation, old, rect.center());
                let to = Point::new(new.x - rect.width / 2.0, new.y - rect.height / 2.0);
                self.change_object(drag, to, &|drawing| {
                    if let Some(crop) = crop {
                        drawing.set_crop(crop.map(|part| (part * 100_000.0).round() as i32));
                    }
                    drawing.set_size(pixels_to_emu(rect.width), pixels_to_emu(rect.height));
                });
            }
        }
    }

    /// Changes an object as a part of the drag, with the corner of its rectangle at a place of the
    /// page where the drag began.
    fn change_object(&self, drag: &ObjectDrag, to: Point, change: &dyn Fn(&mut Drawing)) {
        let Some(session) = self.session() else {
            return;
        };
        let Some(anchor) = &drag.anchor else {
            session.edit(|editor| {
                editor.update_gesture(Action::Object, |editor| {
                    editor.change_drawing(&drag.position, |drawing| change(drawing));
                })
            });
            return;
        };
        let size = drag.place.rect.size();
        // The page under the middle of the object is the one it goes to.
        let middle = Point::new(to.x + size.width / 2.0, to.y + size.height / 2.0);
        let page = self
            .page_at(self.to_canvas(drag.page, middle))
            .unwrap_or(drag.page);
        let to = self.to_page(page, self.to_canvas(drag.page, to));
        let belongs = matches!(
            anchor.vertical.0,
            VerticalBase::Paragraph | VerticalBase::Line
        );
        let near = session
            .locate(|_, locator| locator.anchor_near(page, drag.position.story, (to.x, to.y)));
        let near = near.filter(|(position, _)| {
            drag.handle.is_none()
                && !anchor.locked
                && drag.position.path.steps.is_empty()
                && (belongs || page != drag.page)
                && position.path != drag.position.path
        });
        let corner = drag.place.rect.position();
        let offset = |base: f64| Place::Offset(pixels_to_emu(base));
        let (horizontal, vertical) = match &near {
            Some((_, origin)) => (
                (HorizontalBase::Column, offset(to.x - origin.x)),
                (VerticalBase::Paragraph, offset(to.y - origin.y)),
            ),
            None => {
                let by = (to.x - corner.x, to.y - corner.y);
                let horizontal = match anchor.horizontal {
                    (base, Place::Offset(old)) => (base, offset(emu_to_pixels(old) + by.0)),
                    kept if by.0.abs() < 0.01 && drag.handle.is_some() => kept,
                    _ => (HorizontalBase::Column, offset(to.x)),
                };
                let vertical = match anchor.vertical {
                    (base, Place::Offset(old)) => (base, offset(emu_to_pixels(old) + by.1)),
                    kept if by.1.abs() < 0.01 && drag.handle.is_some() => kept,
                    _ => (VerticalBase::Paragraph, offset(to.y)),
                };
                (horizontal, vertical)
            }
        };
        let place = |horizontal, vertical| {
            session.edit(|editor| {
                editor.update_gesture(Action::Object, |editor| {
                    editor.change_drawing(&drag.position, |drawing| change(drawing));
                    let to = near.as_ref().map(|(position, _)| position);
                    editor.move_object(&drag.position, to, horizontal, vertical)
                })
            })
        };
        let Some(position) = place(horizontal, vertical).flatten() else {
            return;
        };
        // What the offsets count from is only known when the page is made again.
        let Some(found) = session.page_of(&position, page) else {
            return;
        };
        let now = session.locate(|_, locator| locator.object(&position, found));
        let Some(now) = now.filter(|now| now.page == page) else {
            return;
        };
        let now = now.place.rect.position();
        let (x, y) = (to.x - now.x, to.y - now.y);
        if x.abs() < 0.5 && y.abs() < 0.5 {
            return;
        }
        let add = |place: Place, by: f64| match place {
            Place::Offset(offset) => Place::Offset(offset + pixels_to_emu(by)),
            kept => kept,
        };
        let corrected = (
            (horizontal.0, add(horizontal.1, x)),
            (vertical.0, add(vertical.1, y)),
        );
        if corrected != (horizontal, vertical) {
            place(corrected.0, corrected.1);
        }
    }

    /// Moves the selected object with the keys.
    pub(super) fn nudge_object(&self, x: f64, y: f64) -> bool {
        let Some(object) = self.selected_object().filter(|object| object.floating) else {
            return false;
        };
        let Some(mut drag) = self.start_object(&object, None, Point::default()) else {
            return false;
        };
        drag.is_moving = true;
        let corner = object.place.rect.position();
        self.change_object(&drag, Point::new(corner.x + x, corner.y + y), &|_| {});
        self.edit(|editor| editor.end_gesture());
        true
    }

    pub(crate) fn order_object(&self, command: WordCommand) -> bool {
        let order = match command {
            WordCommand::BringForward => ObjectOrder::Forward,
            WordCommand::BringToFront => ObjectOrder::Front,
            WordCommand::SendBackward => ObjectOrder::Backward,
            _ => ObjectOrder::Back,
        };
        self.edit(|editor| match editor.selected_object() {
            Some(at) => editor.order_object(&at, order),
            None => false,
        })
        .unwrap_or(false)
    }

    /// How text goes around the selected object.
    pub(crate) fn object_wrap(&self) -> Option<WrapStyle> {
        self.read(|editor| {
            let at = editor.selected_object()?;
            let drawing = editor.document().drawing_at(&at)?;
            Some(WrapStyle::of(drawing.anchor.as_deref()))
        })
        .flatten()
    }

    pub(crate) fn wrap_object(&self, command: WordCommand) -> bool {
        let Some(style) = command.wrap() else {
            return false;
        };
        self.edit(|editor| {
            let Some(at) = editor.selected_object() else {
                return false;
            };
            let old = editor
                .document()
                .drawing_at(&at)
                .and_then(|drawing| drawing.anchor.clone());
            let side = match old.as_deref().map(|anchor| &anchor.wrap) {
                Some(TextWrap::Square(side) | TextWrap::Tight { side, .. }) => *side,
                _ => WrapSide::Both,
            };
            editor.set_object_wrap(&at, style.to_model(side, old.as_deref()))
        })
        .unwrap_or(false)
    }

    /// Turns or mirrors the selected object.
    pub(crate) fn turn_object(&self, command: WordCommand) -> bool {
        const QUARTER: i32 = 90 * 60_000;
        self.edit(|editor| {
            let Some(at) = editor.selected_object() else {
                return false;
            };
            editor.change_drawing(&at, |drawing| {
                let now = drawing.rotation();
                match command {
                    WordCommand::RotateRight => drawing.set_rotation(now + QUARTER),
                    WordCommand::RotateLeft => drawing.set_rotation(now - QUARTER),
                    _ => drawing.flip(command == WordCommand::FlipHorizontal),
                };
            })
        })
        .unwrap_or(false)
    }

    // ----- Cropping -----

    pub fn is_cropping(&self) -> bool {
        self.is_cropping.get()
    }

    pub(crate) fn can_crop(&self) -> bool {
        !self.is_read_only.get()
            && self
                .selected_object()
                .as_ref()
                .and_then(drawing_of)
                .is_some_and(|drawing| drawing.picture_resource().is_some())
    }

    /// Lets the handles of the selected picture cut parts of it off, or makes them size it again.
    pub fn toggle_crop(&self) -> bool {
        let is_on = self.is_cropping.get();
        if !is_on && !self.can_crop() {
            return false;
        }
        self.is_cropping.set(!is_on);
        self.overlay.invalidate_visual();
        self.update_cursor();
        true
    }

    /// Sets the caret into the text of the selected shape, which has one from then on.
    pub(crate) fn open_object_text(&self) -> bool {
        let Some(object) = self.selected_object() else {
            return false;
        };
        self.edit(|editor| editor.open_shape_text(&object.position))
            .unwrap_or(false)
    }

    /// Opens what was clicked twice: the text of a shape, or what the application has for it.
    pub(super) fn open_object(&self, object: &ObjectPlace) {
        let opened = drawing_of(object).is_some_and(|drawing| drawing.picture_resource().is_none())
            && self
                .edit(|editor| editor.open_shape_text(&object.position))
                .unwrap_or(false);
        let handler = self.open_handler.borrow().clone();
        if let (false, Some(handler)) = (opened, handler) {
            handler();
        }
    }
}

/// The rectangle with a side moved, and with what is cut off then.
fn resized(
    drag: &ObjectDrag,
    (x, y): (i8, i8),
    moved: Point,
    keys: Keys,
) -> (Rect, Option<[f64; 4]>) {
    let rect = drag.place.rect;
    // The way of the pointer along the sides of the object.
    let inverse = Matrix::create_rotation(-drag.rotation.to_radians());
    let moved = inverse.transform(moved);
    let (x, y) = (f64::from(x), f64::from(y));
    let twice = if keys.control { 2.0 } else { 1.0 };
    let mut width = (rect.width + moved.x * x * twice).max(SMALLEST);
    let mut height = (rect.height + moved.y * y * twice).max(SMALLEST);
    let crop = drag.crop;
    let is_corner = x != 0.0 && y != 0.0;
    if is_corner && crop.is_none() && drag.keeps_form != keys.shift {
        let scale = (width / rect.width).max(height / rect.height);
        (width, height) = (rect.width * scale, rect.height * scale);
    }
    let mut full = rect;
    if let Some([left, top, right, bottom]) = crop {
        // No further than the picture goes, as parts of nothing are never needed.
        full.width = rect.width / (1.0 - left - right).max(0.01);
        full.height = rect.height / (1.0 - top - bottom).max(0.01);
        full.x -= left * full.width;
        full.y -= top * full.height;
        width = width.min(if x < 0.0 {
            rect.right() - full.x
        } else {
            full.right() - rect.x
        });
        height = height.min(if y < 0.0 {
            rect.bottom() - full.y
        } else {
            full.bottom() - rect.y
        });
    }
    let along = |from: f64, old: f64, new: f64, side: f64| {
        if twice == 2.0 {
            from + (old - new) / 2.0
        } else if side < 0.0 {
            from + old - new
        } else {
            from
        }
    };
    let new = Rect::new(
        along(rect.x, rect.width, width, x),
        along(rect.y, rect.height, height, y),
        width,
        height,
    );
    let crop = crop.map(|_| {
        [
            (new.x - full.x) / full.width,
            (new.y - full.y) / full.height,
            (full.right() - new.right()) / full.width,
            (full.bottom() - new.bottom()) / full.height,
        ]
    });
    (new, crop)
}

/// A point turned around a middle.
fn turn(degrees: f64, middle: Point, point: Point) -> Point {
    let turned = Matrix::create_rotation(degrees.to_radians())
        .transform(Point::new(point.x - middle.x, point.y - middle.y));
    Point::new(middle.x + turned.x, middle.y + turned.y)
}
