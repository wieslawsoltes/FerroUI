//! Several drawings that are selected together, and groups of them.

use super::object::{lies_across, GROUP, PICTURE, SHAPE};
use super::{Action, Editor, Selection};
use crate::content::*;
use crate::props::RunProps;
use crate::{Position, TextRange};
use ferroui_openxml::xml::Node;
use ferroui_openxml::{Element, Ns};
use std::sync::Arc;

/// A rectangle with its rotation about its middle, in EMU and in 60,000ths of a degree.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Bounds {
    /// Left, top, width, height.
    pub rect: [f64; 4],
    pub rotation: i32,
    pub flips: (bool, bool),
}

impl Bounds {
    pub fn middle(&self) -> (f64, f64) {
        let [x, y, width, height] = self.rect;
        (x + width / 2.0, y + height / 2.0)
    }

    pub fn around((x, y): (f64, f64), width: f64, height: f64) -> [f64; 4] {
        [x - width / 2.0, y - height / 2.0, width, height]
    }

    /// The rectangle a drawing is placed by, whose sides are exchanged when it lies across.
    pub fn placed(&self) -> [f64; 4] {
        let [_, _, width, height] = self.rect;
        match lies_across(self.rotation) {
            true => Self::around(self.middle(), height, width),
            false => self.rect,
        }
    }

    /// The upright rectangle around the turned one.
    pub fn outer(&self) -> [f64; 4] {
        let [_, _, width, height] = self.rect;
        let (sin, cos) = self.turn();
        let (sin, cos) = (sin.abs(), cos.abs());
        let size = (width * cos + height * sin, height * cos + width * sin);
        Self::around(self.middle(), size.0, size.1)
    }

    fn turn(&self) -> (f64, f64) {
        (f64::from(self.rotation) / 60_000.0).to_radians().sin_cos()
    }

    pub fn read(transform: &Element) -> Self {
        let pair = |local: &str, names: [&str; 2]| {
            let element = transform.child(Ns::A, local);
            let value = |name: &str| element.and_then(|element| element.attr(name)?.parse().ok());
            names.map(|name| value(name).unwrap_or(0.0))
        };
        let ([x, y], [width, height]) = (pair("off", ["x", "y"]), pair("ext", ["cx", "cy"]));
        let is_on = |name: &str| matches!(transform.attr(name), Some("1" | "true"));
        let rotation = transform.attr("rot").and_then(|value| value.parse().ok());
        Self {
            rect: [x, y, width, height],
            rotation: rotation.unwrap_or(0),
            flips: (is_on("flipH"), is_on("flipV")),
        }
    }

    /// The box of a child of a group, whose coordinates are `inner`, where the group is.
    pub fn out_of(&self, group: &Self, inner: [f64; 4]) -> Self {
        let scale = |size: f64, inner: f64| if inner > 0.0 { size / inner } else { 1.0 };
        let (x_scale, y_scale) = (
            scale(group.rect[2], inner[2]),
            scale(group.rect[3], inner[3]),
        );
        let (x, y) = self.middle();
        let (middle_x, middle_y) = group.middle();
        let mirrored = |value: f64, is_mirrored: bool| if is_mirrored { -value } else { value };
        let x = mirrored(
            (x - inner[0]) * x_scale - group.rect[2] / 2.0,
            group.flips.0,
        );
        let y = mirrored(
            (y - inner[1]) * y_scale - group.rect[3] / 2.0,
            group.flips.1,
        );
        let (sin, cos) = group.turn();
        let middle = (middle_x + x * cos - y * sin, middle_y + x * sin + y * cos);
        // One that lies across is as wide as the group stretches it down.
        let (own_x, own_y) = match lies_across(self.rotation) {
            true => (y_scale, x_scale),
            false => (x_scale, y_scale),
        };
        // A mirrored group turns what is in it the other way.
        let is_other_way = group.flips.0 != group.flips.1;
        let own = if is_other_way {
            -self.rotation
        } else {
            self.rotation
        };
        Self {
            rect: Self::around(middle, self.rect[2] * own_x, self.rect[3] * own_y),
            rotation: (own + group.rotation).rem_euclid(21_600_000),
            flips: (self.flips.0 ^ group.flips.0, self.flips.1 ^ group.flips.1),
        }
    }

    /// The box in the coordinates `inner` of a group, for one that is where the group is: what
    /// [`Self::out_of`] makes of it again.
    pub fn within_group(&self, group: &Self, inner: [f64; 4]) -> Self {
        let scale = |size: f64, inner: f64| match size > 0.0 && inner > 0.0 {
            true => inner / size,
            false => 1.0,
        };
        let (x_scale, y_scale) = (
            scale(group.rect[2], inner[2]),
            scale(group.rect[3], inner[3]),
        );
        let ((x, y), (middle_x, middle_y)) = (self.middle(), group.middle());
        let (x, y) = (x - middle_x, y - middle_y);
        let (sin, cos) = group.turn();
        let (x, y) = (x * cos + y * sin, y * cos - x * sin);
        let mirrored = |value: f64, is_mirrored: bool| if is_mirrored { -value } else { value };
        let middle = (
            inner[0] + (mirrored(x, group.flips.0) + group.rect[2] / 2.0) * x_scale,
            inner[1] + (mirrored(y, group.flips.1) + group.rect[3] / 2.0) * y_scale,
        );
        let own = self.rotation - group.rotation;
        let is_other_way = group.flips.0 != group.flips.1;
        let rotation = (if is_other_way { -own } else { own }).rem_euclid(21_600_000);
        let (own_x, own_y) = match lies_across(rotation) {
            true => (y_scale, x_scale),
            false => (x_scale, y_scale),
        };
        Self {
            rect: Self::around(middle, self.rect[2] * own_x, self.rect[3] * own_y),
            rotation,
            flips: (self.flips.0 ^ group.flips.0, self.flips.1 ^ group.flips.1),
        }
    }

    /// Writes the box into a transform, whose other children stay.
    pub fn write(&self, transform: &mut Element) {
        for (name, is_on) in [("flipH", self.flips.0), ("flipV", self.flips.1)] {
            match is_on {
                true => transform.set_attr(Ns::NONE, name, "1"),
                false => drop(transform.remove_attr(Ns::NONE, name)),
            }
        }
        match self.rotation {
            0 => drop(transform.remove_attr(Ns::NONE, "rot")),
            rotation => transform.set_attr(Ns::NONE, "rot", rotation.to_string()),
        }
        let [x, y, width, height] = self.rect.map(|value| value.round() as i64);
        let parts = [
            pair("off", ["x", "y"], [x, y]),
            pair("ext", ["cx", "cy"], [width, height]),
        ];
        let is_old = |node: &Node| matches!(node, Node::Element(child) if child.is(Ns::A, "off") || child.is(Ns::A, "ext"));
        transform.children.retain(|node| !is_old(node));
        transform.children.splice(0..0, parts.map(Node::Element));
    }
}

pub(super) fn a(local: &str) -> Element {
    Element::new(Ns::A, local)
}

fn wpg(local: &str) -> Element {
    Element::new(Ns::WPG, local)
}

pub(super) fn pair(local: &str, names: [&str; 2], values: [i64; 2]) -> Element {
    a(local)
        .with_attr(names[0], values[0].to_string())
        .with_attr(names[1], values[1].to_string())
}

/// The place of a child in its group.
pub(super) fn child_transform(child: &mut Element) -> Option<&mut Element> {
    if matches!(&*child.local, "graphicFrame" | "contentPart") {
        return child.elements_mut().find(|part| &*part.local == "xfrm");
    }
    let props = child
        .elements_mut()
        .find(|part| matches!(&*part.local, "spPr" | "grpSpPr"))?;
    if props.child(Ns::A, "xfrm").is_none() {
        props.children.insert(0, Node::Element(a("xfrm")));
    }
    props.child_mut(Ns::A, "xfrm")
}

/// The `cNvPr` of a child of a group, which is in another element for a picture.
pub(super) fn names_of(child: &Element) -> Option<&Element> {
    let own = child.elements().find(|part| &*part.local == "cNvPr");
    let in_props = |props: &str| {
        let props = child.child_local(props)?;
        props.child_local("cNvPr")
    };
    own.or_else(|| in_props("nvPicPr"))
        .or_else(|| in_props("nvContentPartPr"))
}

impl Drawing {
    /// Whether it is a group of others.
    pub fn is_group(&self) -> bool {
        self.graphic_content()
            .is_some_and(|content| content.is(Ns::WPG, "wgp"))
    }

    /// Whether it can be one of a group: it floats, and is a shape, a picture, a chart, ink
    /// or a group.
    pub fn can_be_grouped(&self) -> bool {
        self.anchor.is_some()
            && self.graphic_content().is_some_and(|content| {
                content.is(Ns::WPS, "wsp")
                    || content.is(Ns::PIC, "pic")
                    || content.is(Ns::WPG, "wgp")
                    || content.is(Ns::C, "chart")
                    || content.is(Ns::W14, "contentPart")
            })
    }

    /// What the drawing is in a group, where it is at a place of it.
    fn to_member(&self, number: usize, (x, y): (f64, f64)) -> Option<Element> {
        let mut child = self.graphic_content()?.clone();
        let size = (self.width as f64, self.height as f64);
        let ns = if child.ns == Ns::WPS {
            Ns::WPS
        } else {
            Ns::WPG
        };
        let mut names = Element::new(ns, "cNvPr")
            .with_attr("id", number.to_string())
            .with_attr("name", &*self.name);
        if !self.description.is_empty() {
            names.set_attr(Ns::NONE, "descr", &*self.description);
        }
        let own = self.place().and_then(|place| place.child(Ns::WP, "docPr"));
        names.children = own.map(|own| own.children.clone()).unwrap_or_default();
        if child.is(Ns::C, "chart") {
            let mut place = wpg("xfrm");
            let bounds = Bounds {
                rect: [x, y, size.0, size.1],
                ..Bounds::default()
            };
            bounds.write(&mut place);
            let data = a("graphicData")
                .with_attr("uri", Ns::C.uri().as_str())
                .with_child(child);
            return Some(
                wpg("graphicFrame")
                    .with_child(names)
                    .with_child(wpg("cNvFrPr"))
                    .with_child(place)
                    .with_child(a("graphic").with_child(data)),
            );
        }
        let inner = match &*child.local {
            "pic" => Some("nvPicPr"),
            "contentPart" => Some("nvContentPartPr"),
            _ => None,
        };
        if let Some(inner) = inner {
            let ns = child.ns;
            let own = child.child_mut(ns, inner);
            if let Some(own) = own.and_then(|props| props.child_mut(ns, "cNvPr")) {
                *own = Element {
                    local: own.local.clone(),
                    ns: own.ns,
                    ..names
                };
            }
        } else {
            let is_old = |node: &Node| matches!(node, Node::Element(part) if part.is(ns, "cNvPr"));
            child.children.retain(|node| !is_old(node));
            child.children.insert(0, Node::Element(names));
            if child.ns == Ns::WPG {
                child.local = wpg("grpSp").local;
            }
        }
        let transform = child_transform(&mut child)?;
        let bounds = Bounds {
            rect: [x, y, size.0, size.1],
            ..Bounds::read(transform)
        };
        bounds.write(transform);
        Some(child)
    }

    /// A drawing in the line of a child of a group, with its text.
    pub(super) fn of_member(mut child: Element, bounds: &Bounds, stories: Vec<StoryId>) -> Self {
        let names = names_of(&child);
        let name = |name: &str| {
            let value = names.and_then(|names| names.attr(name));
            value.unwrap_or_default().to_owned()
        };
        let (name, description) = (name("name"), name("descr"));
        // A link of the member, which a picture keeps in itself.
        let links = names.filter(|_| !child.is(Ns::PIC, "pic"));
        let links = links.map(|names| names.children.clone());
        let with_links = |mut drawing: Self| {
            if let Some(links) = links.filter(|links| !links.is_empty()) {
                drawing.edit(|place| {
                    if let Some(props) = place.child_mut(Ns::WP, "docPr") {
                        props.children = links;
                    }
                });
            }
            drawing
        };
        let [_, _, width, height] = bounds.rect;
        let size = (width.round() as i64, height.round() as i64);
        let own = Bounds {
            rect: [0.0, 0.0, width, height],
            ..*bounds
        };
        if let Some(transform) = child_transform(&mut child) {
            own.write(transform);
        }
        let uri = match &*child.local {
            "graphicFrame" => {
                let data = child
                    .child(Ns::A, "graphic")
                    .and_then(|graphic| graphic.child(Ns::A, "graphicData"));
                let uri = data.and_then(|data| data.attr("uri")).unwrap_or_default();
                let content = data.and_then(|data| data.elements().next()).cloned();
                let uri = uri.to_owned();
                let content = content.unwrap_or_default();
                let drawing = Self::graphic(&name, &description, size, &uri, content, stories);
                return with_links(drawing);
            }
            "contentPart" => {
                let uri = ferroui_openxml::ink::requirement().uri();
                let drawing = Self::graphic(&name, &description, size, &uri, child, stories);
                return with_links(drawing.as_ink());
            }
            "pic" => PICTURE,
            "wsp" => SHAPE,
            _ => GROUP,
        };
        if &*child.local != "pic" {
            let is_names =
                |node: &Node| matches!(node, Node::Element(part) if &*part.local == "cNvPr");
            child.children.retain(|node| !is_names(node));
        }
        if &*child.local == "grpSp" {
            child.local = wpg("wgp").local;
        }
        let mut drawing = Self::graphic(&name, &description, size, uri, child, stories);
        if bounds.rotation != 0 {
            drawing.set_rotation(bounds.rotation);
        }
        with_links(drawing)
    }
}

/// The stories of the text boxes in an element.
pub(super) fn stories_in(element: &Element, known: &[StoryId]) -> Vec<StoryId> {
    let mut found = Vec::new();
    element.visit(&mut |part| {
        let story = element_story(part).filter(|story| known.contains(story));
        found.extend(story.filter(|story| !found.contains(story)));
    });
    found
}

impl Editor {
    /// The places of the drawings that are selected together, in the order of the text. Empty when
    /// something else is selected too.
    pub fn selected_objects(&self) -> Vec<Position> {
        let Some(first) = self.selected_object() else {
            return Vec::new();
        };
        let mut all = vec![first];
        for range in &self.selection.others {
            let is_single = range.start.path == range.end.path
                && range.end.offset == range.start.offset + 1
                && self.document.drawing_at(&range.start).is_some();
            if !is_single {
                return Vec::new();
            }
            all.push(range.start.clone());
        }
        all.sort();
        all
    }

    /// Selects drawings; the last one is that which tools for one are for.
    pub fn select_objects(&mut self, places: &[Position]) {
        let range = |place: &Position| TextRange {
            start: place.clone(),
            end: place.with_offset(place.offset as usize + 1),
        };
        let Some((last, others)) = places.split_last() else {
            return;
        };
        let last = range(last);
        let mut selection = Selection::new(last.start, last.end);
        selection.others = others.iter().map(range).collect();
        self.select(selection);
    }

    /// Adds a drawing to the selected ones, or takes it away from them.
    pub fn toggle_object(&mut self, at: &Position) {
        let mut all = self.selected_objects();
        if all.iter().any(|place| place.story != at.story) {
            all.clear();
        }
        match all.iter().position(|place| place == at) {
            Some(index) if all.len() > 1 => drop(all.remove(index)),
            Some(_) => return,
            None => all.push(at.clone()),
        }
        self.select_objects(&all);
    }

    /// Whether the selected drawings can be one group.
    pub fn can_group_objects(&self) -> bool {
        let all = self.selected_objects();
        let can_be = |at: &Position| {
            let drawing = self.document.drawing_at(at);
            drawing.is_some_and(Drawing::can_be_grouped)
        };
        all.len() > 1 && !self.read_only && all.iter().all(can_be)
    }

    /// Makes one group of drawings, each given with its rectangle on the page before its rotation,
    /// in EMU: left, top, width and height. The group is anchored where the first one is.
    pub fn group_objects(&mut self, members: &[(Position, [i64; 4])]) -> bool {
        let mut parts: Vec<(&Position, &Drawing, Bounds)> = Vec::new();
        for (at, rect) in members {
            let Some(drawing) = self.document.drawing_at(at) else {
                return false;
            };
            let bounds = Bounds {
                rect: rect.map(|value| value as f64),
                rotation: drawing.rotation(),
                flips: (false, false),
            };
            let range = TextRange {
                start: at.clone(),
                end: at.with_offset(at.offset as usize + 1),
            };
            if !drawing.can_be_grouped() || at.story != members[0].0.story || !self.can_edit(&range)
            {
                return false;
            }
            parts.push((at, drawing, bounds));
        }
        if parts.len() < 2 || self.read_only {
            return false;
        }
        parts.sort_by_key(|(at, ..)| (*at).clone());
        let (first, _, first_box) = parts[0];
        let first = first.clone();
        let Some(old) = self
            .document
            .drawing_at(&first)
            .and_then(|it| it.anchor.clone())
        else {
            return false;
        };
        let mut places: Vec<Position> = parts.iter().map(|(at, ..)| (*at).clone()).collect();
        let edges = parts.iter().map(|(.., bounds)| bounds.outer());
        let [left, top, right, bottom] = edges.fold(
            [f64::MAX, f64::MAX, f64::MIN, f64::MIN],
            |all, [x, y, width, height]| {
                [
                    all[0].min(x),
                    all[1].min(y),
                    all[2].max(x + width),
                    all[3].max(y + height),
                ]
            },
        );
        // The one in front is the last of the group.
        let order = |drawing: &Drawing| {
            let anchor = drawing.anchor.as_ref();
            anchor.map(|anchor| (!anchor.behind_text, anchor.order))
        };
        parts.sort_by_key(|(_, drawing, _)| order(drawing));
        let top_order = parts
            .iter()
            .filter_map(|(_, drawing, _)| order(drawing))
            .max();
        let size = [(right - left).round() as i64, (bottom - top).round() as i64];
        let place = a("xfrm")
            .with_child(pair("off", ["x", "y"], [0, 0]))
            .with_child(pair("ext", ["cx", "cy"], size))
            .with_child(pair("chOff", ["x", "y"], [0, 0]))
            .with_child(pair("chExt", ["cx", "cy"], size));
        let mut group = wpg("wgp")
            .with_child(wpg("cNvGrpSpPr"))
            .with_child(wpg("grpSpPr").with_child(place));
        let mut stories = Vec::new();
        for (index, (_, drawing, bounds)) in parts.iter().enumerate() {
            let at = (bounds.rect[0] - left, bounds.rect[1] - top);
            let Some(member) = drawing.to_member(index + 1, at) else {
                return false;
            };
            stories.extend_from_slice(&drawing.stories);
            group.push(member);
        }
        // Where the group is from its anchor, when that is known for the first one.
        let moved = |place: Place, from: f64, to: f64, page: f64| match place {
            Place::Offset(offset) => (true, Place::Offset(offset + (to - from).round() as i64)),
            _ => (false, Place::Offset(page.round() as i64)),
        };
        let placed = first_box.placed();
        let (keeps_x, x) = moved(old.horizontal.1, placed[0], left, left);
        let (keeps_y, y) = moved(old.vertical.1, placed[1], top, top);
        let anchor = Anchor {
            horizontal: (
                if keeps_x {
                    old.horizontal.0
                } else {
                    HorizontalBase::Page
                },
                x,
            ),
            vertical: (
                if keeps_y {
                    old.vertical.0
                } else {
                    VerticalBase::Page
                },
                y,
            ),
            order: top_order.map_or(old.order, |(_, order)| order),
            relative_width: None,
            relative_height: None,
            ..(*old).clone()
        };
        let number = self.free_drawing();
        let name = format!("Group {number}");
        let mut drawing = Drawing::graphic(&name, "", (size[0], size[1]), GROUP, group, stories);
        drawing.set_id(number);
        drawing.set_anchor(Some(&anchor));
        self.change(Action::Object, |editor| {
            places.sort();
            for at in places.iter().rev() {
                editor.cut(&TextRange {
                    start: at.clone(),
                    end: at.with_offset(at.offset as usize + 1),
                });
            }
            editor.put_drawings(&first, vec![drawing]);
        });
        true
    }

    /// Takes the group at a place apart. What was in it is selected then.
    pub fn ungroup_object(&mut self, at: &Position) -> bool {
        let Some(drawing) = self.document.drawing_at(at).filter(|it| it.is_group()) else {
            return false;
        };
        let range = TextRange {
            start: at.clone(),
            end: at.with_offset(at.offset as usize + 1),
        };
        if self.read_only || !self.can_edit(&range) {
            return false;
        }
        let mut parts = drawing.taken_apart();
        if parts.is_empty() {
            return false;
        }
        let free = self.free_drawing();
        for (index, part) in parts.iter_mut().enumerate() {
            part.set_id(free + index as u32);
        }
        self.change(Action::Object, |editor| {
            editor.cut(&range);
            editor.put_drawings(at, parts);
        });
        true
    }

    /// Puts drawings into the text after each other, and selects them.
    pub(super) fn put_drawings(&mut self, at: &Position, drawings: Vec<Drawing>) {
        let props = Arc::new(RunProps {
            no_proof: Some(true),
            ..RunProps::default()
        });
        let (mut next, mut places) = (at.clone(), Vec::new());
        for drawing in drawings {
            places.push(next.clone());
            next = self.put_object(&next, Object::Drawing(drawing), &props);
        }
        self.select_objects(&places);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_goes_out_of_a_turned_group() {
        let child = Bounds {
            rect: [0.0, 0.0, 100.0, 50.0],
            ..Bounds::default()
        };
        let group = Bounds {
            rect: [0.0, 0.0, 400.0, 200.0],
            rotation: 90 * 60_000,
            flips: (false, false),
        };
        // The group shows its inside twice as large, and its top left corner at the top right.
        let out = child.out_of(&group, [0.0, 0.0, 200.0, 100.0]);
        assert_eq!(out.rotation, 90 * 60_000);
        let placed = out.placed().map(f64::round);
        assert_eq!(placed, [200.0, -100.0, 100.0, 200.0]);
        assert_eq!(group.placed(), [100.0, -100.0, 200.0, 400.0]);
        // And in again.
        for flips in [(false, false), (true, false), (false, true), (true, true)] {
            let group = Bounds { flips, ..group };
            for rotation in [0, 30 * 60_000, 90 * 60_000, 200 * 60_000] {
                let child = Bounds {
                    rect: [20.0, 10.0, 100.0, 50.0],
                    rotation,
                    flips: (true, false),
                };
                let inner = [5.0, -7.0, 200.0, 50.0];
                let back = child.out_of(&group, inner).within_group(&group, inner);
                assert_eq!(back.rect.map(f64::round), child.rect);
                assert_eq!((back.rotation, back.flips), (rotation, child.flips));
            }
        }
    }
}
