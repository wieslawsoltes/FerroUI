//! One shape or picture of a group under the pointer, while the group is selected.

use super::objects::{drawing_of, ObjectDrag, Shaped};
use super::pointer::{Drag, Keys};
use super::target::NEAR;
use super::WordCanvas;
use ferroui_base::{Matrix, Point, Rect};
use ferroui_openxml::units::EMU_PER_INCH;
use ferroui_word_layout::{ObjectPlace, Patch};
use ferroui_word_model::edit::{Action, Member, MemberPath};
use ferroui_word_model::{Drawing, Hyperlink, Object, StoryId};
use std::sync::Arc;

/// What a drag knows of the group around a member.
#[derive(Clone)]
pub(super) struct InGroup {
    path: MemberPath,
    /// The rectangle of the group on its page, before it is turned.
    group: Rect,
    /// How the group is turned, in degrees.
    pub turned: f64,
}

/// A group on a page, and what is in it.
struct GroupPlace<'o> {
    object: &'o ObjectPlace,
    drawing: &'o Drawing,
}

impl<'o> GroupPlace<'o> {
    /// Absent for an object that is no group.
    fn of(object: &'o ObjectPlace) -> Option<Self> {
        let drawing = drawing_of(object)?;
        Some(Self { object, drawing })
    }

    /// Where a member is on the page.
    fn place_of(&self, member: &Member) -> Patch {
        let [x, y, width, height] = member.rect.map(|value| value / PIXEL);
        let group = self.object.place;
        let rect = Rect::new(group.rect.x + x, group.rect.y + y, width, height);
        let middle = rect.center();
        let turned = (f64::from(member.rotation) / 60_000.0).to_radians();
        Patch {
            rect,
            matrix: Matrix::create_translation(-middle.x, -middle.y)
                * Matrix::create_rotation(turned)
                * Matrix::create_translation(middle.x, middle.y)
                * group.matrix,
        }
    }

    /// The member at a point of the page, the one in front of others first.
    fn member_at(&self, point: Point, margin: f64) -> Option<Member> {
        let members = self.drawing.members();
        let is_there = |member: &Member| {
            let mut place = self.place_of(member);
            // A line is hardly more than nothing.
            let thin = place.rect.width.min(place.rect.height) < 2.0 * margin;
            place.rect = place.rect.inflate(if thin { margin } else { 0.0 });
            place.contains(point)
        };
        members.into_iter().rev().find(is_there)
    }
}

/// EMU in a pixel.
const PIXEL: f64 = EMU_PER_INCH as f64 / 96.0;

impl WordCanvas {
    /// The selected object, or what is selected in it when it is a group, where it is on the
    /// pages.
    pub(crate) fn selected_place(&self) -> Option<ObjectPlace> {
        let object = self.selected_object()?;
        let mut members = self.selected_member_places(&object);
        Some(members.pop().unwrap_or(object))
    }

    /// Where the selected members of a group are on its page, with that which tools for one are
    /// for at the end.
    pub(super) fn selected_member_places(&self, object: &ObjectPlace) -> Vec<ObjectPlace> {
        let paths = self.read(|editor| {
            let members = editor.selected_members();
            let members = members.filter(|(at, _)| *at == object.position);
            members.map(|(_, paths)| paths.to_vec())
        });
        let (Some(paths), Some(group)) = (paths.flatten(), GroupPlace::of(object)) else {
            return Vec::new();
        };
        let all = group.drawing.members();
        let places = paths.iter().filter_map(|path| {
            let member = all.iter().find(|member| member.path == *path)?;
            Some(ObjectPlace {
                object: Arc::new(Object::Drawing(group.drawing.member(path)?)),
                place: group.place_of(member),
                floating: true,
                ..object.clone()
            })
        });
        places.collect()
    }

    /// The member of a group at a point of the control.
    pub(super) fn member_at(&self, object: &ObjectPlace, at: Point) -> Option<Member> {
        let point = self.to_page(object.page, at);
        GroupPlace::of(object)?.member_at(point, NEAR / 2.0 / self.zoom.get())
    }

    /// Where the member with a text is.
    pub(super) fn place_of_text(&self, object: &ObjectPlace, text: StoryId) -> Patch {
        let found = GroupPlace::of(object).and_then(|group| {
            let members = group.drawing.members();
            let member = members.iter().find(|it| it.stories.contains(&text))?;
            Some(group.place_of(member))
        });
        found.unwrap_or(object.place)
    }

    /// The link of an object, or of what is under the pointer in a group.
    pub(super) fn link_of(&self, object: &ObjectPlace, at: Point) -> Option<Hyperlink> {
        let member = self.member_at(object, at);
        self.read(|editor| {
            let document = editor.document();
            let own = member.and_then(|member| {
                let member = drawing_of(object)?.member(&member.path)?;
                document.drawing_link(&member)
            });
            own.or_else(|| document.link_at(&object.position).map(|(_, link)| link))
        })
        .flatten()
    }

    /// A press on a group that is selected, or in which something is: what is under the pointer is
    /// selected in it and can be dragged. Returns whether that is all there is to do.
    pub(super) fn press_member(&self, object: &ObjectPlace, at: Point, keys: Keys) -> bool {
        let known = self.read(|editor| {
            let members = editor.selected_members();
            let members = members.filter(|(place, _)| *place == object.position);
            members.map(|(_, paths)| paths.to_vec())
        });
        let known = known.flatten().unwrap_or_default();
        let is_selected = {
            let all = self.selected_objects();
            all.len() == 1 && all[0].position == object.position
        };
        if !is_selected || known.is_empty() && object.floating {
            // The first click is for the group, and a drag moves it.
            return false;
        }
        let Some(member) = self.member_at(object, at) else {
            return false;
        };
        if keys.shift || keys.control {
            self.edit(|editor| editor.toggle_member(&object.position, &member.path));
            return true;
        }
        if !known.contains(&member.path) {
            let paths = [member.path.clone()];
            self.edit(|editor| editor.select_members(&object.position, &paths));
        }
        if self.is_read_only() {
            return true;
        }
        // The one under the pointer leads the others.
        let places = self.selected_member_places(object);
        let place = GroupPlace::of(object).map(|group| group.place_of(&member));
        let own = places.iter().find(|other| Some(other.place) == place);
        if let Some(drag) = own.and_then(|own| self.start_object(own, None, at)) {
            self.start_drag(Drag::Object(Box::new(drag)));
        }
        true
    }

    /// What a drag of a selected member has to know of its group. Absent for other objects.
    pub(super) fn group_around(&self, member: &ObjectPlace) -> Option<InGroup> {
        let object = self.selected_object()?;
        let group = GroupPlace::of(&object).filter(|_| object.position == member.position)?;
        let paths = self.read(|editor| Some(editor.selected_members()?.1.to_vec()))??;
        let all = group.drawing.members();
        let mut selected = all.iter().filter(|member| paths.contains(&member.path));
        let own = selected.find(|own| group.place_of(own) == member.place)?;
        Some(InGroup {
            path: own.path.clone(),
            group: object.place.rect,
            turned: f64::from(group.drawing.rotation()) / 60_000.0,
        })
    }

    /// Changes members of a group as a part of a drag: each with the corner of its rectangle at a
    /// place of the page, where it would be without the rotation of the group.
    pub(super) fn change_members(&self, changes: &[(&ObjectDrag, Point, Shaped)]) {
        let Some((first, ..)) = changes.first() else {
            return;
        };
        let places = changes.iter().filter_map(|(drag, to, shaped)| {
            let own = drag.in_group.as_ref()?;
            let size = shaped.size.unwrap_or(drag.place.rect.size());
            let rect = [
                to.x - own.group.x,
                to.y - own.group.y,
                size.width,
                size.height,
            ];
            let rotation = (drag.rotation * 60_000.0).round() as i32;
            Some((
                own.path.clone(),
                rect.map(|value| value * PIXEL),
                shaped.rotation.unwrap_or(rotation),
            ))
        });
        let places: Vec<_> = places.collect();
        self.edit(|editor| {
            editor.update_gesture(Action::Object, |editor| {
                editor.change_drawing(&first.position, |drawing| {
                    for ((path, ..), (_, _, shaped)) in places.iter().zip(changes) {
                        if let Some(crop) = shaped.crop {
                            drawing.change_member(path, |own| {
                                own.set_crop(crop);
                            });
                        }
                    }
                    drawing.place_members(&places);
                })
            })
        });
    }
}
