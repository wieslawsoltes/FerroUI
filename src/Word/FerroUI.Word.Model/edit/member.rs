//! One shape or picture of a group, without taking the group apart.

use super::group::{child_transform, names_of, pair, stories_in, Bounds};
use super::{Action, Editor, ObjectOrder, Selection};
use crate::content::*;
use crate::{Position, Str, TextRange};
use ferroui_openxml::xml::Node;
use ferroui_openxml::{Element, Ns};

/// Which one of a group: the index in the group, and then that in each group in it.
pub type MemberPath = Vec<u32>;

/// A shape, a picture or a chart in a group or on a drawing canvas.
#[derive(Clone, Debug, PartialEq)]
pub struct Member {
    pub path: MemberPath,
    pub name: Str,
    /// What it shows, for people who cannot see it.
    pub description: Str,
    /// Left, top, width and height in the drawing before it is turned, in EMU. The member itself
    /// is not turned either.
    pub rect: [f64; 4],
    /// How the member is turned about its middle in the drawing, in 60,000ths of a degree.
    pub rotation: i32,
    /// The stories of its text.
    pub stories: Vec<StoryId>,
}

/// A group: where it is, and the coordinates in it.
#[derive(Clone, Copy, Debug)]
struct Frame {
    bounds: Bounds,
    /// Left, top, width and height of what is in it, in its own coordinates.
    inner: [f64; 4],
}

impl Frame {
    /// The frame of a group of a size. `usual` is where it is without a place of its own.
    fn of(group: &Element, usual: Bounds) -> Self {
        let props = group.child(Ns::WPG, "grpSpPr");
        let transform = props.and_then(|props| props.child(Ns::A, "xfrm"));
        let pair = |local: &str, names: [&str; 2]| {
            let element = transform.and_then(|transform| transform.child(Ns::A, local));
            names.map(|name| element.and_then(|element| element.attr(name)?.parse::<f64>().ok()))
        };
        let (from, span) = (
            pair("chOff", ["x", "y"]),
            pair("chExt", ["cx", "cy"]).map(|size| size.filter(|size| *size > 0.0)),
        );
        let [_, _, width, height] = usual.rect;
        Self {
            bounds: usual,
            inner: match span {
                [Some(across), Some(down)] => {
                    let [x, y] = from.map(Option::unwrap_or_default);
                    [x, y, across, down]
                }
                _ => [0.0, 0.0, width, height],
            },
        }
    }

    fn scale(&self) -> (f64, f64) {
        let scale = |size: f64, inner: f64| if inner > 0.0 { size / inner } else { 1.0 };
        (
            scale(self.bounds.rect[2], self.inner[2]),
            scale(self.bounds.rect[3], self.inner[3]),
        )
    }
}

fn is_group(element: &Element) -> bool {
    matches!(&*element.local, "wgp" | "grpSp" | "wpc")
}

fn is_member(element: &Element) -> bool {
    matches!(
        &*element.local,
        "wsp" | "pic" | "grpSp" | "wgp" | "graphicFrame" | "contentPart"
    )
}

fn members(group: &Element) -> impl Iterator<Item = &Element> {
    group.elements().filter(|child| is_member(child))
}

/// The place of a child of a group says itself.
fn own_bounds(child: &Element) -> Bounds {
    let transform = if matches!(&*child.local, "graphicFrame" | "contentPart") {
        child.elements().find(|part| &*part.local == "xfrm")
    } else {
        let props = child
            .elements()
            .find(|part| matches!(&*part.local, "spPr" | "grpSpPr"));
        props.and_then(|props| props.child(Ns::A, "xfrm"))
    };
    transform.map(Bounds::read).unwrap_or_default()
}

/// The fill a group has for those in it that take it from there.
fn fill_of(group: &Element) -> Option<&Element> {
    let props = group.child(Ns::WPG, "grpSpPr")?;
    let mut parts = props.elements();
    parts.find(|part| part.local.ends_with("Fill") && &*part.local != "grpFill")
}

/// The child of a group at a way.
fn child_at<'e>(group: &'e Element, path: &[u32]) -> Option<&'e Element> {
    let (first, rest) = path.split_first()?;
    let child = members(group).nth(*first as usize)?;
    match rest {
        [] => Some(child),
        _ => child_at(child, rest),
    }
}

fn child_at_mut<'e>(group: &'e mut Element, path: &[u32]) -> Option<&'e mut Element> {
    let (first, rest) = path.split_first()?;
    let mut children = group.elements_mut().filter(|child| is_member(child));
    let child = children.nth(*first as usize)?;
    match rest {
        [] => Some(child),
        _ => child_at_mut(child, rest),
    }
}

/// The shape, the picture or the group in a `wp:inline` or a `wp:anchor`.
fn content_mut(place: &mut Element) -> Option<&mut Element> {
    place
        .child_mut(Ns::A, "graphic")?
        .child_mut(Ns::A, "graphicData")?
        .elements_mut()
        .next()
}

/// Makes the coordinates of a group, and of the groups on ways in it, fit what is in them. What is
/// seen stays where it is. Gives the new place of the group.
fn fit(group: &mut Element, paths: &[&[u32]], bounds: Bounds) -> Bounds {
    let children = group.elements_mut().filter(|child| is_member(child));
    for (index, child) in (0..).zip(children).filter(|(_, child)| is_group(child)) {
        let inside = paths.iter().filter_map(|path| path.split_first());
        let inside = inside.filter(|(first, rest)| **first == index && !rest.is_empty());
        let inside: Vec<&[u32]> = inside.map(|(_, rest)| rest).collect();
        if inside.is_empty() {
            continue;
        }
        let old = own_bounds(child);
        let new = fit(child, &inside, old);
        if let Some(transform) = child_transform(child).filter(|_| new != old) {
            new.write(transform);
        }
    }
    if &*group.local == "wpc" {
        // A canvas has the size it was given.
        return bounds;
    }
    let frame = Frame::of(group, bounds);
    let edges = members(group).map(|child| own_bounds(child).outer());
    let all = edges.fold(None, |all: Option<[f64; 4]>, [x, y, width, height]| {
        let (right, bottom) = (x + width, y + height);
        Some(match all {
            None => [x, y, right, bottom],
            Some(all) => [
                all[0].min(x),
                all[1].min(y),
                all[2].max(right),
                all[3].max(bottom),
            ],
        })
    });
    let Some([left, top, right, bottom]) = all.map(|all| all.map(f64::round)) else {
        return bounds;
    };
    let inner = [left, top, right - left, bottom - top];
    let is_same = |one: &f64, other: &f64| (one - other).abs() < 2.0;
    if inner.iter().zip(&frame.inner).all(|(a, b)| is_same(a, b)) {
        return bounds;
    }
    let (across, down) = frame.scale();
    let middle = Bounds {
        rect: inner,
        ..Bounds::default()
    };
    let middle = middle.out_of(&frame.bounds, frame.inner).middle();
    let fitted = Bounds {
        rect: Bounds::around(middle, inner[2] * across, inner[3] * down),
        ..bounds
    };
    if let Some(transform) = child_transform(group) {
        let is_old = |node: &Node| matches!(node, Node::Element(child) if child.is(Ns::A, "chOff") || child.is(Ns::A, "chExt"));
        transform.children.retain(|node| !is_old(node));
        let [x, y, width, height] = inner.map(|value| value as i64);
        transform.push(pair("chOff", ["x", "y"], [x, y]));
        transform.push(pair("chExt", ["cx", "cy"], [width, height]));
    }
    fitted
}

/// What a changed drawing of a member is in its group: the new content in what was there.
fn put_back(old: &Element, drawing: &Drawing) -> Option<Element> {
    let mut content = drawing.graphic_content()?.clone();
    let props = drawing.place()?.child(Ns::WP, "docPr");
    let named = |names: &mut Element| {
        names.set_attr(Ns::NONE, "name", &*drawing.name);
        match drawing.description.is_empty() {
            true => drop(names.remove_attr(Ns::NONE, "descr")),
            false => names.set_attr(Ns::NONE, "descr", &*drawing.description),
        }
    };
    let inner = match &*content.local {
        "pic" => Some("nvPicPr"),
        "contentPart" => Some("nvContentPartPr"),
        _ => None,
    };
    if let Some(inner) = inner {
        let ns = content.ns;
        let own = content.child_mut(ns, inner);
        if let Some(own) = own.and_then(|props| props.child_mut(ns, "cNvPr")) {
            named(own);
        }
        return Some(content);
    }
    let mut names = names_of(old).cloned().unwrap_or_else(|| {
        let ns = if content.ns == Ns::WPS {
            Ns::WPS
        } else {
            Ns::WPG
        };
        Element::new(ns, "cNvPr").with_attr("id", "0")
    });
    named(&mut names);
    names.children = props.map(|own| own.children.clone()).unwrap_or_default();
    let is_names = |node: &Node| matches!(node, Node::Element(part) if &*part.local == "cNvPr");
    if &*old.local == "graphicFrame" {
        let mut frame = old.clone();
        frame.children.retain(|node| !is_names(node));
        frame.children.insert(0, Node::Element(names));
        let data = frame.child_mut(Ns::A, "graphic")?;
        let data = data.child_mut(Ns::A, "graphicData")?;
        *data.elements_mut().next()? = content;
        return Some(frame);
    }
    content.children.retain(|node| !is_names(node));
    content.children.insert(0, Node::Element(names));
    content.local = old.local.clone();
    Some(content)
}

impl Drawing {
    /// The group or the canvas in the drawing, and its frame. `turned` gives it its rotation;
    /// without that it is as it was before.
    fn group_frame(&self, turned: bool) -> Option<(&Element, Frame)> {
        let content = self.graphic_content().filter(|it| is_group(it))?;
        let own = own_bounds(content);
        let bounds = Bounds {
            rect: [0.0, 0.0, self.width as f64, self.height as f64],
            rotation: if turned { own.rotation } else { 0 },
            flips: own.flips,
        };
        Some((content, Frame::of(content, bounds)))
    }

    /// The frame of the group that a member is in, and the fill it has from there.
    fn frame_at(&self, path: &[u32], turned: bool) -> Option<(Frame, Option<&Element>)> {
        let (mut group, mut frame) = self.group_frame(turned)?;
        let mut fill = fill_of(group);
        let (_, groups) = path.split_last()?;
        for index in groups {
            group = members(group)
                .nth(*index as usize)
                .filter(|it| is_group(it))?;
            let bounds = own_bounds(group).out_of(&frame.bounds, frame.inner);
            // What a group does not say itself is as large in its parent.
            let own = Frame::of(group, own_bounds(group));
            frame = Frame { bounds, ..own };
            fill = fill_of(group).or(fill);
        }
        Some((frame, fill))
    }

    /// The shapes, pictures and charts in a group or on a canvas, also those in groups in it, with
    /// the one in front last.
    pub fn members(&self) -> Vec<Member> {
        fn add(
            group: &Element,
            frame: &Frame,
            known: &[StoryId],
            path: &[u32],
            all: &mut Vec<Member>,
        ) {
            for (index, child) in members(group).enumerate() {
                let mut path = path.to_vec();
                path.push(index as u32);
                let own = own_bounds(child);
                let bounds = own.out_of(&frame.bounds, frame.inner);
                if is_group(child) {
                    let frame = Frame {
                        bounds,
                        ..Frame::of(child, own)
                    };
                    add(child, &frame, known, &path, all);
                    continue;
                }
                let named = |name: &str| names_of(child).and_then(|names| names.attr(name));
                all.push(Member {
                    path,
                    name: named("name").unwrap_or_default().into(),
                    description: named("descr").unwrap_or_default().into(),
                    rect: bounds.rect,
                    rotation: bounds.rotation,
                    stories: stories_in(child, known),
                });
            }
        }
        let mut all = Vec::new();
        if let Some((content, frame)) = self.group_frame(false) {
            add(content, &frame, &self.stories, &[], &mut all);
        }
        all
    }

    pub(super) fn has_member(&self, path: &[u32]) -> bool {
        let group = self.group_frame(false);
        group.is_some_and(|(content, _)| child_at(content, path).is_some())
    }

    /// A member as a drawing of its own in a line of text, as large and turned as in the group
    /// before that is turned. What it takes from the group it has itself then.
    pub fn member(&self, path: &[u32]) -> Option<Self> {
        self.member_in(path, false, true)
            .map(|(drawing, _)| drawing)
    }

    fn member_in(&self, path: &[u32], turned: bool, is_whole: bool) -> Option<(Self, Bounds)> {
        let (frame, fill) = self.frame_at(path, turned)?;
        let (content, _) = self.group_frame(turned)?;
        let mut child = child_at(content, path)?.clone();
        let bounds = own_bounds(&child).out_of(&frame.bounds, frame.inner);
        let fill = fill.filter(|_| is_whole);
        if let (Some(fill), Some(props)) = (fill, child.child_mut(child.ns, "spPr")) {
            for part in props.elements_mut() {
                if part.is(Ns::A, "grpFill") {
                    *part = fill.clone();
                }
            }
        }
        let stories = stories_in(&child, &self.stories);
        Some((Self::of_member(child, &bounds, stories), bounds))
    }

    /// A member as a drawing that floats where it is in the group, when the group floats.
    pub(super) fn member_out(&self, path: &[u32], index: u32) -> Option<Self> {
        let (mut drawing, bounds) = self.member_in(path, true, true)?;
        let Some(anchor) = self.anchor.as_deref() else {
            return Some(drawing);
        };
        let (_, frame) = self.group_frame(true)?;
        let (corner, placed) = (frame.bounds.placed(), bounds.placed());
        let place = |place: Place, by: f64| match place {
            Place::Offset(offset) => Place::Offset(offset + by.round() as i64),
            kept => kept,
        };
        drawing.set_anchor(Some(&Anchor {
            horizontal: (
                anchor.horizontal.0,
                place(anchor.horizontal.1, placed[0] - corner[0]),
            ),
            vertical: (
                anchor.vertical.0,
                place(anchor.vertical.1, placed[1] - corner[1]),
            ),
            order: anchor.order.saturating_add(index),
            relative_width: None,
            relative_height: None,
            ..anchor.clone()
        }));
        Some(drawing)
    }

    /// Those directly in a group, each as a drawing of its own.
    pub(super) fn taken_apart(&self) -> Vec<Self> {
        let count = self.graphic_content().map_or(0, |it| members(it).count());
        let parts = (0..count as u32).map(|index| self.member_out(&[index], index));
        parts.flatten().collect()
    }

    /// Changes a member as if it were a drawing of its own ([`Drawing::member`]). The group is as
    /// large as what is in it then.
    pub fn change_member(&mut self, path: &[u32], change: impl FnOnce(&mut Self)) -> bool {
        let Some((mut part, old)) = self.member_in(path, false, false) else {
            return false;
        };
        let shape = |part: &Self| {
            let bounds = part.graphic_content().map(own_bounds).unwrap_or_default();
            (part.width, part.height, bounds.rotation, bounds.flips)
        };
        let before = shape(&part);
        change(&mut part);
        let after = shape(&part);
        // Its corner stays when it has another size, and its middle when it is turned.
        let bounds = (before != after).then(|| {
            let (width, height, rotation, flips) = after;
            let (width, height) = (width as f64, height as f64);
            let [x, y, ..] = old.placed();
            let sized = Bounds {
                rect: [x, y, width, height],
                rotation: old.rotation,
                ..old
            };
            let [_, _, across, down] = sized.placed();
            Bounds {
                rect: Bounds::around((x + across / 2.0, y + down / 2.0), width, height),
                rotation,
                flips,
            }
        });
        self.put_member(path, &part, bounds)
    }

    /// Gives members other places in the drawing before that is turned: each has its left, top,
    /// width and height in EMU, and its rotation. The group is as large as what is in it then.
    pub fn place_members(&mut self, members: &[(MemberPath, [f64; 4], i32)]) -> bool {
        // All places are those in the group as it is now, so it is fitted once.
        let mut places = Vec::new();
        for (path, rect, rotation) in members {
            let Some((frame, _)) = self.frame_at(path, false) else {
                return false;
            };
            let Some((content, _)) = self.group_frame(false) else {
                return false;
            };
            let Some(child) = child_at(content, path) else {
                return false;
            };
            let old = own_bounds(child).out_of(&frame.bounds, frame.inner);
            let new = Bounds {
                rect: *rect,
                rotation: rotation.rem_euclid(21_600_000),
                flips: old.flips,
            };
            places.push((path, new.within_group(&frame.bounds, frame.inner)));
        }
        let paths: Vec<&[u32]> = members.iter().map(|(path, ..)| &**path).collect();
        self.edit_group(&paths, |content| {
            for (path, bounds) in &places {
                let child = child_at_mut(content, path);
                if let Some(transform) = child.and_then(child_transform) {
                    bounds.write(transform);
                }
            }
        })
    }

    fn put_member(&mut self, path: &[u32], part: &Self, bounds: Option<Bounds>) -> bool {
        let found = self.group_frame(false).and_then(|(content, _)| {
            let old = child_at(content, path)?;
            let (frame, _) = self.frame_at(path, false)?;
            let bounds = match bounds {
                Some(bounds) => bounds.within_group(&frame.bounds, frame.inner),
                None => own_bounds(old),
            };
            let mut child = put_back(old, part)?;
            if let Some(transform) = child_transform(&mut child) {
                bounds.write(transform);
            }
            Some(child)
        });
        let Some(child) = found else { return false };
        for story in &part.stories {
            if !self.stories.contains(story) {
                self.stories.push(*story);
            }
        }
        let put = |content: &mut Element| {
            if let Some(old) = child_at_mut(content, path) {
                *old = child;
            }
        };
        match bounds {
            Some(_) => self.edit_group(&[path], put),
            None => self.edit(|place| {
                if let Some(content) = content_mut(place) {
                    put(content);
                }
            }),
        }
    }

    /// Changes what is in the group, and makes the groups on the ways to its members fit.
    fn edit_group(&mut self, paths: &[&[u32]], change: impl FnOnce(&mut Element)) -> bool {
        let Some((_, frame)) = self.group_frame(true) else {
            return false;
        };
        let old = frame.bounds;
        let mut new = old;
        let is_done = self.edit(|place| {
            if let Some(content) = content_mut(place) {
                change(content);
                new = fit(content, paths, new);
            }
        });
        if new == old || !is_done {
            return is_done;
        }
        self.set_size(new.rect[2].round() as i64, new.rect[3].round() as i64);
        if let Some(anchor) = self.anchor.clone() {
            let (from, to) = (old.placed(), new.placed());
            let place = |place: Place, by: f64| match place {
                Place::Offset(offset) => Place::Offset(offset + by.round() as i64),
                kept => kept,
            };
            let mut anchor = (*anchor).clone();
            anchor.horizontal.1 = place(anchor.horizontal.1, to[0] - from[0]);
            anchor.vertical.1 = place(anchor.vertical.1, to[1] - from[1]);
            self.set_anchor(Some(&anchor));
        }
        true
    }

    /// Takes members out of the group. Groups in it with nothing in them go too.
    pub(super) fn remove_members(&mut self, paths: &[MemberPath]) -> bool {
        fn remove(group: &mut Element, path: &[u32]) {
            let [first, rest @ ..] = path else { return };
            if let Some(child) = child_at_mut(group, &[*first]).filter(|_| !rest.is_empty()) {
                remove(child, rest);
                if members(child).next().is_some() {
                    return;
                }
            }
            let mut index = 0;
            group.children.retain(|node| {
                let Node::Element(child) = node else {
                    return true;
                };
                if !is_member(child) {
                    return true;
                }
                index += 1;
                index != *first + 1
            });
        }
        let mut paths = paths.to_vec();
        paths.sort();
        paths.dedup();
        // The way to one before another stays as it is.
        let is_done = self.edit(|place| {
            if let Some(content) = content_mut(place) {
                for path in paths.iter().rev() {
                    remove(content, path);
                }
            }
        });
        let kept = self
            .graphic_content()
            .map(|it| stories_in(it, &self.stories));
        self.stories = kept.unwrap_or_default();
        // The groups on the ways can have other places now, so those left are all fitted.
        let all: Vec<MemberPath> = self.members().into_iter().map(|it| it.path).collect();
        let all: Vec<&[u32]> = all.iter().map(Vec::as_slice).collect();
        is_done && self.edit_group(&all, |_| {})
    }

    /// Changes which member is over others in its group. Gives the way to it then.
    pub(super) fn order_member(&mut self, path: &[u32], order: ObjectOrder) -> Option<MemberPath> {
        let (content, _) = self.group_frame(false)?;
        let (own, groups) = path.split_last()?;
        let group = match groups {
            [] => content,
            _ => child_at(content, groups)?,
        };
        let count = members(group).count() as u32;
        let to = match order {
            ObjectOrder::Front => count.checked_sub(1)?,
            ObjectOrder::Back => 0,
            ObjectOrder::Forward => (own + 1).min(count.checked_sub(1)?),
            ObjectOrder::Backward => own.saturating_sub(1),
            ObjectOrder::InFrontOfText | ObjectOrder::BehindText => return None,
        };
        if to == *own || *own >= count {
            return None;
        }
        let is_done = self.edit(|place| {
            let group = content_mut(place).and_then(|content| match groups {
                [] => Some(content),
                _ => child_at_mut(content, groups),
            });
            let Some(group) = group else { return };
            let is_it = |node: &Node| matches!(node, Node::Element(child) if is_member(child));
            let places = group.children.iter().enumerate();
            let places = places.filter(|(_, node)| is_it(node)).map(|(at, _)| at);
            let places: Vec<usize> = places.collect();
            let node = group.children.remove(places[*own as usize]);
            group.children.insert(places[to as usize], node);
        });
        let mut new = groups.to_vec();
        new.push(to);
        is_done.then_some(new)
    }
}

impl Editor {
    /// The members of the selected group that are selected in it, and the place of the group. The
    /// last one is that which tools for one are for.
    pub fn selected_members(&self) -> Option<(Position, &[MemberPath])> {
        let members = &self.selection.members;
        let at = self.selected_object().filter(|_| !members.is_empty())?;
        Some((at, members))
    }

    /// Selects members of a group, or the group itself.
    pub fn select_members(&mut self, at: &Position, members: &[MemberPath]) {
        let end = at.with_offset(at.offset as usize + 1);
        let mut selection = Selection::new(at.clone(), end);
        selection.members = members.to_vec();
        self.select(selection);
    }

    /// Selects a member with the others, or not any more.
    pub fn toggle_member(&mut self, at: &Position, member: &MemberPath) {
        let known = self.selected_members().filter(|(place, _)| place == at);
        let mut all = known.map(|(_, all)| all.to_vec()).unwrap_or_default();
        match all.iter().position(|path| path == member) {
            Some(index) if all.len() > 1 => drop(all.remove(index)),
            Some(_) => return,
            None => all.push(member.clone()),
        }
        self.select_members(at, &all);
    }

    /// The selected drawing: the member of a group that is selected in it, as a drawing of its
    /// own, or the one in the text.
    pub fn selected_drawing(&self) -> Option<Drawing> {
        let drawing = self.document.drawing_at(&self.selected_object()?)?;
        match self.selection.members.last() {
            Some(path) => drawing.member(path),
            None => Some(drawing.clone()),
        }
    }

    /// Changes the drawing at a place, or what is selected in it when it is a group.
    pub fn change_chosen(&mut self, at: &Position, mut change: impl FnMut(&mut Drawing)) -> bool {
        let members = self.selected_members().filter(|(place, _)| place == at);
        let members = members.map(|(_, members)| members.to_vec());
        self.change_drawing(at, |drawing| match members {
            None => change(drawing),
            Some(members) => {
                for path in &members {
                    drawing.change_member(path, &mut change);
                }
            }
        })
    }

    /// Changes each of the selected drawings, or of the selected members of a group, as one step.
    /// `false` when nothing was done.
    pub fn change_selected(&mut self, mut change: impl FnMut(&mut Drawing)) -> bool {
        let all = self.selected_objects();
        if all.is_empty() {
            return false;
        }
        self.change(Action::Object, |editor| {
            let changed = all
                .iter()
                .filter(|at| editor.change_chosen(at, &mut change));
            changed.count() > 0
        })
    }

    /// The selected members as drawings in front of the text, where they are in their group.
    pub(super) fn members_out(&self) -> Option<Vec<Drawing>> {
        let (at, members) = self.selected_members()?;
        let drawing = self.document.drawing_at(&at)?;
        let mut members = members.to_vec();
        members.sort();
        let parts = members.iter().zip(0..);
        Some(
            parts
                .filter_map(|(path, index)| drawing.member_out(path, index))
                .collect(),
        )
    }

    /// Deletes the selected members. A group of one is none, so the last one is a drawing of its
    /// own then. `false` when no member is selected.
    pub(super) fn delete_members(&mut self) -> bool {
        let Some((at, members)) = self.selected_members() else {
            return false;
        };
        let members = members.to_vec();
        let range = TextRange {
            start: at.clone(),
            end: at.with_offset(at.offset as usize + 1),
        };
        self.change(Action::Delete, |editor| {
            if !editor.change_drawing(&at, |drawing| {
                drawing.remove_members(&members);
            }) {
                return false;
            }
            editor.select_members(&at, &[]);
            let drawing = editor.document.drawing_at(&at);
            let left = drawing.and_then(|drawing| {
                let content = drawing.graphic_content().filter(|_| drawing.is_group())?;
                Some(self::members(content).count())
            });
            match left {
                Some(0) => {
                    editor.erase(&range);
                    editor.selection = Selection::at(at);
                }
                Some(1) => drop(editor.ungroup_object(&at)),
                _ => {}
            }
            true
        })
    }

    /// Changes which of the members of a group is over others in it. `false` when no member is
    /// selected, or nothing can be done.
    pub fn order_members(&mut self, order: ObjectOrder) -> bool {
        let Some((at, members)) = self.selected_members() else {
            return false;
        };
        let mut members = members.to_vec();
        // One after another they keep their order among each other.
        let mut order_of: Vec<usize> = (0..members.len()).collect();
        order_of.sort_by(|one, other| members[*one].cmp(&members[*other]));
        if matches!(order, ObjectOrder::Back | ObjectOrder::Forward) {
            order_of.reverse();
        }
        let Some(mut drawing) = self.document.drawing_at(&at).cloned() else {
            return false;
        };
        let before = members.clone();
        for index in order_of {
            let from = members[index].clone();
            let Some(to) = drawing.order_member(&from, order) else {
                continue;
            };
            for path in &mut members {
                *path = moved(path, &from, &to);
            }
        }
        members != before
            && self.change(Action::Object, |editor| {
                editor.change_drawing(&at, |old| *old = drawing);
                editor.selection.members = members;
                true
            })
    }
}

/// Where a member is after another one of a group went from one place in it to another.
fn moved(path: &[u32], from: &[u32], to: &[u32]) -> MemberPath {
    let depth = from.len() - 1;
    let mut path = path.to_vec();
    if path.len() <= depth || path[..depth] != from[..depth] {
        return path;
    }
    let (own, from, to) = (path[depth], from[depth], to[depth]);
    path[depth] = match own {
        _ if own == from => to,
        _ if from < own && own <= to => own - 1,
        _ if to <= own && own < from => own + 1,
        _ => own,
    };
    path
}
