//! Pictures, shapes and text boxes under the pointer: moving, sizing, turning and cropping.

use super::members::InGroup;
use super::pointer::{Drag, Keys};
use super::target::Handle;
use super::WordCanvas;
use crate::commands::WordCommand;
use crate::dialogs::WrapStyle;
use crate::look;
use ferroui_base::{Matrix, Point, Rect, Size};
use ferroui_openxml::units::{emu_to_pixels, pixels_to_emu};
use ferroui_word_layout::{ObjectPlace, Patch};
use ferroui_word_model::edit::{Action, Editor, ObjectOrder};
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
    pub place: Patch,
    pub position: Position,
    anchor: Option<Arc<Anchor>>,
    /// For one in a group: its rectangle and its rotation are as if the group were not turned.
    pub in_group: Option<InGroup>,
    /// Degrees.
    pub rotation: f64,
    /// What is cut off at the left, the top, the right and the bottom, as parts of the picture.
    crop: Option<[f64; 4]>,
    /// The object keeps its form when a corner is dragged.
    keeps_form: bool,
    /// The pointer has moved far enough.
    pub is_moving: bool,
    /// Those that are selected with it, and change with it.
    pub others: Vec<ObjectDrag>,
    click: Click,
}

/// What a click without a drag does to the selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Click {
    /// The object is the only one that stays selected.
    Alone,
    /// What is under the pointer is selected in the group.
    Member,
    /// It is not selected any more.
    Leaves,
    Nothing,
}

/// The new size and rotation of an object, and what is cut off.
#[derive(Clone, Copy, Default)]
pub(super) struct Shaped {
    pub size: Option<Size>,
    /// In 60,000ths of a degree.
    pub rotation: Option<i32>,
    /// What is cut off at the sides of a picture, in thousandths of a percent.
    pub crop: Option<[i32; 4]>,
}

impl Shaped {
    fn apply(&self, drawing: &mut Drawing) {
        if let Some(crop) = self.crop {
            drawing.set_crop(crop);
        }
        if let Some(size) = self.size {
            drawing.set_size(pixels_to_emu(size.width), pixels_to_emu(size.height));
        }
        if let Some(rotation) = self.rotation {
            drawing.set_rotation(rotation);
        }
    }
}

/// How selected objects are lined up with each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Arrangement {
    Left,
    Center,
    Right,
    Top,
    Middle,
    Bottom,
    /// The same space between all, from the first to the last.
    Across,
    Down,
}

impl ObjectDrag {
    pub fn is_far(&self, at: Point) -> bool {
        super::pointer::far(self.start, at)
    }

    /// It is moved, and not sized or turned.
    pub fn moves(&self) -> bool {
        self.handle.is_none()
    }
}

pub(super) fn drawing_of(object: &ObjectPlace) -> Option<&Drawing> {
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
        let mut drag = self.object_drag(object, handle, start)?;
        let others = match drag.in_group {
            Some(_) => {
                let group = self.selected_object();
                group.map(|group| self.selected_member_places(&group))
            }
            None => Some(self.selected_objects()),
        };
        drag.others = others
            .into_iter()
            .flatten()
            .filter(|other| {
                (&other.position, other.place) != (&object.position, object.place)
                    && other.page == object.page
            })
            .filter_map(|other| self.object_drag(&other, handle, start))
            .collect();
        self.edit(|editor| editor.begin_gesture());
        Some(drag)
    }

    fn object_drag(
        &self,
        object: &ObjectPlace,
        handle: Option<Handle>,
        start: Point,
    ) -> Option<ObjectDrag> {
        let drawing = drawing_of(object)?;
        let is_picture = drawing.picture_resource().is_some();
        let crop = self.is_cropping.get() && is_picture;
        Some(ObjectDrag {
            start,
            handle,
            page: object.page,
            place: object.place,
            position: object.position.clone(),
            anchor: drawing.anchor.clone(),
            in_group: self.group_around(object),
            rotation: f64::from(drawing.rotation()) / 60_000.0,
            crop: crop.then(|| drawing.crop().map(|part| f64::from(part) / 100_000.0)),
            keeps_form: is_picture || drawing.graphic_content().is_none(),
            is_moving: false,
            others: Vec::new(),
            click: Click::Alone,
        })
    }

    /// The objects that are selected together, where they are on the pages.
    pub(crate) fn selected_objects(&self) -> Vec<ObjectPlace> {
        let near = self.focus_page.get();
        let Some(session) = self.session() else {
            return Vec::new();
        };
        session.locate(|editor, locator| {
            let places = editor.selected_objects();
            let places = places.iter().filter_map(|at| locator.object(at, near));
            places.collect()
        })
    }

    /// A press on an object: with a key it is selected with the others, or not any more.
    pub(super) fn press_object(&self, object: &ObjectPlace, at: Point, keys: Keys) {
        if self.press_member(object, at, keys) {
            return;
        }
        let all = self.selected_objects();
        let is_with_others = object.floating && all.iter().all(|other| other.floating);
        let (own, mut others): (Vec<_>, Vec<_>) = all
            .iter()
            .map(|place| place.position.clone())
            .partition(|place| *place == object.position);
        let mut click = Click::Alone;
        if (keys.shift || keys.control) && is_with_others && !all.is_empty() {
            // With Ctrl a drag makes copies of what is selected.
            if keys.control && !own.is_empty() && !self.is_read_only() {
                click = Click::Leaves;
            } else {
                click = Click::Nothing;
                self.edit(|editor| editor.toggle_object(&object.position));
            }
            if !keys.control {
                return;
            }
        } else {
            if own.is_empty() {
                others.clear();
            } else if others.is_empty() {
                click = Click::Member;
            }
            others.push(object.position.clone());
            self.edit(|editor| editor.select_objects(&others));
        }
        if self.is_read_only() {
            return;
        }
        if !object.floating {
            self.start_drag(Drag::Press {
                start: at,
                caret: None,
            });
        } else if let Some(mut drag) = self.start_object(object, None, at) {
            drag.click = click;
            self.start_drag(Drag::Object(Box::new(drag)));
        }
    }

    /// Ends a drag of an object. Without one, a click on one of several selects it alone.
    pub(super) fn release_object(&self, drag: &ObjectDrag) {
        let member = (drag.click == Click::Member && !drag.is_moving && drag.handle.is_none())
            .then(|| self.member_at(&self.selected_object()?, drag.start))
            .flatten()
            .map(|member| member.path);
        self.edit(|editor| {
            editor.end_gesture();
            match drag.click {
                _ if drag.is_moving || drag.handle.is_some() => {}
                Click::Leaves => {
                    editor.toggle_object(&drag.position);
                }
                Click::Member => {
                    if let Some(member) = member {
                        editor.select_members(&drag.position, &[member]);
                    }
                }
                Click::Alone if !drag.others.is_empty() => {
                    editor.select_objects(std::slice::from_ref(&drag.position));
                }
                Click::Alone | Click::Nothing => {}
            }
        });
    }

    /// Changes several objects as one step of a gesture: each with the corner of its rectangle at
    /// a place of its page. They stay with their paragraphs. `copies` leaves others like them
    /// where they were.
    fn change_several(&self, changes: &[(&ObjectDrag, Point, Shaped)], copies: bool) {
        if changes.iter().any(|(drag, ..)| drag.in_group.is_some()) {
            return self.change_members(changes);
        }
        let Some(session) = self.session() else {
            return;
        };
        let moved = |place: Place, by: f64| match place {
            Place::Offset(offset) => Place::Offset(offset + pixels_to_emu(by)),
            kept => kept,
        };
        let old: Vec<&Position> = changes.iter().map(|(drag, ..)| &drag.position).collect();
        let new = beside_copies(&old, copies);
        let mut places: Vec<_> = changes
            .iter()
            .zip(&new)
            .filter_map(|((drag, to, shaped), position)| {
                let anchor = drag.anchor.as_deref()?;
                let corner = drag.place.rect.position();
                let by = Point::new(to.x - corner.x, to.y - corner.y);
                let (horizontal, vertical) = anchor_moved(anchor, by, *to, false);
                Some((drag.page, position, *to, shaped, horizontal, vertical))
            })
            .collect();
        let apply = |places: &[(usize, &Position, Point, &Shaped, _, _)]| {
            session.edit(|editor| {
                editor.update_gesture(Action::Object, |editor| {
                    if copies {
                        duplicate(editor, &old);
                    }
                    for (_, position, _, shaped, horizontal, vertical) in places {
                        editor.change_drawing(position, |drawing| shaped.apply(drawing));
                        editor.move_object(position, None, *horizontal, *vertical);
                    }
                })
            });
        };
        apply(&places);
        // What the offsets count from is only known when the page is made again.
        let mut is_exact = true;
        for (page, position, to, _, horizontal, vertical) in &mut places {
            let now = session.locate(|_, locator| locator.object(position, *page));
            let Some(now) = now.filter(|now| now.page == *page) else {
                continue;
            };
            let now = now.place.rect.position();
            let (x, y) = (to.x - now.x, to.y - now.y);
            if x.abs() >= 0.5 || y.abs() >= 0.5 {
                horizontal.1 = moved(horizontal.1, x);
                vertical.1 = moved(vertical.1, y);
                is_exact = false;
            }
        }
        if !is_exact {
            apply(&places);
        }
    }

    /// The object of a drag and those that are selected with it.
    fn all_of(drag: &ObjectDrag) -> impl Iterator<Item = &ObjectDrag> {
        std::iter::once(drag).chain(&drag.others)
    }

    fn move_several(&self, drag: &ObjectDrag, by: Point, copies: bool) {
        let changes = Self::all_of(drag).map(|drag| {
            let corner = drag.place.rect.position();
            let to = Point::new(corner.x + by.x, corner.y + by.y);
            (drag, to, Shaped::default())
        });
        self.change_several(&changes.collect::<Vec<_>>(), copies);
    }

    /// Lines the selected objects up with each other, or makes the spaces between them the same.
    pub(crate) fn arrange_objects(&self, arrangement: Arrangement) -> bool {
        let objects = self.selected_objects();
        let is_down = matches!(
            arrangement,
            Arrangement::Top | Arrangement::Middle | Arrangement::Bottom | Arrangement::Down
        );
        let spreads = matches!(arrangement, Arrangement::Across | Arrangement::Down);
        let (Some(first), count) = (objects.first(), objects.len()) else {
            return false;
        };
        if count < if spreads { 3 } else { 2 } || objects.iter().any(|object| !object.floating) {
            return false;
        }
        let Some(drag) = self.start_object(first, None, Point::default()) else {
            return false;
        };
        let drags: Vec<&ObjectDrag> = Self::all_of(&drag).collect();
        let spans: Vec<(f64, f64)> = drags
            .iter()
            .map(|drag| {
                let bounds = drag.place.bounds();
                match is_down {
                    true => (bounds.y, bounds.bottom()),
                    false => (bounds.x, bounds.right()),
                }
            })
            .collect();
        let start = spans.iter().map(|span| span.0).fold(f64::MAX, f64::min);
        let end = spans.iter().map(|span| span.1).fold(f64::MIN, f64::max);
        let mut moves: Vec<f64> = spans
            .iter()
            .map(|span| match arrangement {
                Arrangement::Left | Arrangement::Top => start - span.0,
                Arrangement::Right | Arrangement::Bottom => end - span.1,
                _ => (start + end - span.0 - span.1) / 2.0,
            })
            .collect();
        if spreads {
            let taken: f64 = spans.iter().map(|span| span.1 - span.0).sum();
            let space = (end - start - taken) / (spans.len() - 1) as f64;
            let mut order: Vec<usize> = (0..spans.len()).collect();
            order.sort_by(|one, two| {
                let middle = |index: usize| spans[index].0 + spans[index].1;
                middle(*one).total_cmp(&middle(*two))
            });
            let mut at = start;
            for index in order {
                moves[index] = at - spans[index].0;
                at += spans[index].1 - spans[index].0 + space;
            }
        }
        let changes = drags.iter().zip(moves).map(|(drag, by)| {
            let corner = drag.place.rect.position();
            let to = match is_down {
                true => Point::new(corner.x, corner.y + by),
                false => Point::new(corner.x + by, corner.y),
            };
            (*drag, to, Shaped::default())
        });
        self.change_several(&changes.collect::<Vec<_>>(), false);
        self.edit(|editor| editor.end_gesture()).unwrap_or(false)
    }

    /// Makes one group of the selected objects.
    pub(crate) fn group_objects(&self) -> bool {
        let objects = self.selected_objects();
        let page = objects.first().map(|object| object.page);
        if objects.iter().any(|object| Some(object.page) != page) {
            return false;
        }
        let members = objects.into_iter().map(|object| {
            let rect = object.place.rect;
            let rect = [rect.x, rect.y, rect.width, rect.height].map(pixels_to_emu);
            (object.position, rect)
        });
        let members: Vec<_> = members.collect();
        self.edit(|editor| editor.can_group_objects() && editor.group_objects(&members))
            .unwrap_or(false)
    }

    /// Takes the selected groups apart.
    pub(crate) fn ungroup_objects(&self) -> bool {
        self.edit(|editor| {
            editor.change(Action::Object, |editor| {
                let mut parts = Vec::new();
                let all = editor.selected_objects();
                // The places behind a group move with what comes out of it.
                for at in all.iter().rev() {
                    if editor.ungroup_object(at) {
                        let count = editor.selected_objects().len();
                        for known in &mut parts {
                            let known: &mut Position = known;
                            if known.path == at.path && known.story == at.story {
                                known.offset += count as u32 - 1;
                            }
                        }
                        parts.extend(editor.selected_objects());
                    }
                }
                parts.sort();
                editor.select_objects(&parts);
                !parts.is_empty()
            })
        })
        .unwrap_or(false)
    }

    pub(super) fn drag_object(&self, drag: &ObjectDrag, at: Point, keys: Keys) {
        let zoom = self.zoom.get();
        let moved = Point::new((at.x - drag.start.x) / zoom, (at.y - drag.start.y) / zoom);
        // In a turned group the way is another one.
        let turned = drag.in_group.as_ref().map_or(0.0, |group| group.turned);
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
                let moved = Matrix::create_rotation(-turned.to_radians()).transform(moved);
                if !drag.others.is_empty() {
                    return self.move_several(drag, moved, keys.control);
                }
                let corner = drag.place.rect.position();
                let to = Point::new(corner.x + moved.x, corner.y + moved.y);
                self.change_object(drag, to, keys.control, Shaped::default());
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
                angle -= turned;
                if !drag.others.is_empty() {
                    let by = angle - drag.rotation;
                    let changes = Self::all_of(drag).map(|drag| {
                        let angle = (drag.rotation + by).rem_euclid(360.0);
                        let shaped = Shaped {
                            rotation: Some((angle * 60_000.0).round() as i32),
                            ..Shaped::default()
                        };
                        (drag, drag.place.rect.position(), shaped)
                    });
                    return self.change_several(&changes.collect::<Vec<_>>(), false);
                }
                let shaped = Shaped {
                    rotation: Some((angle.rem_euclid(360.0) * 60_000.0).round() as i32),
                    ..Shaped::default()
                };
                self.change_object(drag, drag.place.rect.position(), false, shaped);
            }
            Some(Handle::Resize(x, y)) => {
                // The way of the pointer along the sides of the object.
                let turned = (drag.rotation + turned).to_radians();
                let moved = Matrix::create_rotation(-turned).transform(moved);
                let (rect, crop) = resized(drag, (x, y), moved, keys);
                if !drag.others.is_empty() {
                    let old = drag.place.rect;
                    let grown = (rect.width / old.width, rect.height / old.height);
                    let twice = if keys.control { 2.0 } else { 1.0 };
                    let changes = Self::all_of(drag).map(|drag| {
                        let own = drag.place.rect;
                        let moved = Point::new(
                            own.width * (grown.0 - 1.0) * f64::from(x) / twice,
                            own.height * (grown.1 - 1.0) * f64::from(y) / twice,
                        );
                        let (rect, _) = resized(drag, (x, y), moved, keys);
                        let shaped = Shaped {
                            size: Some(rect.size()),
                            ..Shaped::default()
                        };
                        (drag, corner_of(drag, rect), shaped)
                    });
                    return self.change_several(&changes.collect::<Vec<_>>(), false);
                }
                let to = corner_of(drag, rect);
                let shaped = Shaped {
                    size: Some(rect.size()),
                    crop: crop.map(|crop| crop.map(|part| (part * 100_000.0).round() as i32)),
                    rotation: None,
                };
                self.change_object(drag, to, false, shaped);
            }
        }
    }

    /// Changes an object as a part of the drag, with the corner of its rectangle at a place of the
    /// page where the drag began. `copies` leaves another one like it where it was.
    fn change_object(&self, drag: &ObjectDrag, to: Point, copies: bool, shaped: Shaped) {
        if drag.in_group.is_some() {
            return self.change_members(&[(drag, to, shaped)]);
        }
        let Some(session) = self.session() else {
            return;
        };
        let Some(anchor) = &drag.anchor else {
            session.edit(|editor| {
                editor.update_gesture(Action::Object, |editor| {
                    editor.change_drawing(&drag.position, |drawing| shaped.apply(drawing));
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
                let by = Point::new(to.x - corner.x, to.y - corner.y);
                anchor_moved(anchor, by, to, drag.handle.is_some())
            }
        };
        let place = |horizontal, vertical| {
            session.edit(|editor| {
                editor.update_gesture(Action::Object, |editor| {
                    if copies {
                        duplicate(editor, &[&drag.position]);
                    }
                    editor.change_drawing(&drag.position, |drawing| shaped.apply(drawing));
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
        let Some(object) = self.selected_place().filter(|object| object.floating) else {
            return false;
        };
        let Some(mut drag) = self.start_object(&object, None, Point::default()) else {
            return false;
        };
        drag.is_moving = true;
        let corner = object.place.rect.position();
        let turned = drag.in_group.as_ref().map_or(0.0, |group| group.turned);
        let by = Matrix::create_rotation(-turned.to_radians()).transform(Point::new(x, y));
        match drag.others.is_empty() {
            true => {
                let to = Point::new(corner.x + by.x, corner.y + by.y);
                self.change_object(&drag, to, false, Shaped::default());
            }
            false => self.move_several(&drag, by, false),
        }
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
        let goes_back = matches!(order, ObjectOrder::Back | ObjectOrder::Forward);
        self.edit(|editor| {
            if editor.selected_members().is_some() {
                return editor.order_members(order);
            }
            // They keep their order among each other.
            let mut all = editor.selected_objects();
            let document = editor.document().clone();
            all.sort_by_key(|at| {
                let anchor = document
                    .drawing_at(at)
                    .and_then(|drawing| drawing.anchor.clone());
                anchor.map(|anchor| anchor.order)
            });
            if goes_back {
                all.reverse();
            }
            editor.change(Action::Object, |editor| {
                let moved = all.iter().filter(|at| editor.order_object(at, order));
                moved.count() > 0
            })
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
            look::each(editor, &mut |editor, at| {
                let drawing = editor.document().drawing_at(at);
                let old = drawing.and_then(|drawing| drawing.anchor.clone());
                let side = match old.as_deref().map(|anchor| &anchor.wrap) {
                    Some(TextWrap::Square(side) | TextWrap::Tight { side, .. }) => *side,
                    _ => WrapSide::Both,
                };
                editor.set_object_wrap(at, style.to_model(side, old.as_deref()))
            })
        })
        .unwrap_or(false)
    }

    /// Turns or mirrors the selected object.
    pub(crate) fn turn_object(&self, command: WordCommand) -> bool {
        const QUARTER: i32 = 90 * 60_000;
        self.edit(|editor| {
            look::change(editor, |drawing| {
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
        !self.is_read_only()
            && self
                .selected_place()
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
    pub(super) fn open_object(&self, object: &ObjectPlace, at: Point) {
        let member = self.member_at(object, at);
        if let Some(member) = &member {
            let path = std::slice::from_ref(&member.path);
            self.edit(|editor| editor.select_members(&object.position, path));
        }
        let is_picture = |drawing: &Drawing| drawing.picture_resource().is_some();
        let opened = drawing_of(object)
            .is_some_and(|drawing| member.is_some() || !is_picture(drawing))
            && self
                .edit(|editor| editor.open_shape_text(&object.position))
                .unwrap_or(false);
        let handler = self.open_handler.borrow().clone();
        if let (false, Some(handler)) = (opened, handler) {
            handler();
        }
    }
}

/// Puts a copy behind each of several objects.
fn duplicate(editor: &mut Editor, objects: &[&Position]) {
    let mut objects = objects.to_vec();
    // The places of those before one stay valid.
    objects.sort_unstable_by(|one, other| other.cmp(one));
    for object in objects {
        editor.duplicate_object(object);
    }
}

/// Where objects are when each has a copy behind it.
fn beside_copies(objects: &[&Position], copies: bool) -> Vec<Position> {
    let moved = |own: &&Position| {
        let before = objects.iter().filter(|other| {
            copies
                && other.story == own.story
                && other.path == own.path
                && other.offset < own.offset
        });
        own.with_offset(own.offset as usize + before.count())
    };
    objects.iter().map(moved).collect()
}

/// Where an object goes that is moved by a way, in its anchor. `to` is the place on the page, for
/// one that has no distances yet.
fn anchor_moved(
    anchor: &Anchor,
    by: Point,
    to: Point,
    keeps: bool,
) -> ((HorizontalBase, Place), (VerticalBase, Place)) {
    let offset = |base: f64| Place::Offset(pixels_to_emu(base));
    let horizontal = match anchor.horizontal {
        (base, Place::Offset(old)) => (base, offset(emu_to_pixels(old) + by.x)),
        kept if by.x.abs() < 0.01 && keeps => kept,
        _ => (HorizontalBase::Column, offset(to.x)),
    };
    let vertical = match anchor.vertical {
        (base, Place::Offset(old)) => (base, offset(emu_to_pixels(old) + by.y)),
        kept if by.y.abs() < 0.01 && keeps => kept,
        _ => (VerticalBase::Paragraph, offset(to.y)),
    };
    (horizontal, vertical)
}

/// The corner of the new rectangle of an object. It turns around another middle now, so the side
/// that stays would move.
fn corner_of(drag: &ObjectDrag, rect: Rect) -> Point {
    let old = drag.place.rect.center();
    let new = turn(drag.rotation, old, rect.center());
    Point::new(new.x - rect.width / 2.0, new.y - rect.height / 2.0)
}

/// The rectangle with a side moved, and with what is cut off then. The way is along its sides.
fn resized(
    drag: &ObjectDrag,
    (x, y): (i8, i8),
    moved: Point,
    keys: Keys,
) -> (Rect, Option<[f64; 4]>) {
    let rect = drag.place.rect;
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
