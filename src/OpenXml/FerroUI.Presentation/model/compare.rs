//! What is different between two presentations that come from the same one, and how a difference is
//! taken over.
//!
//! Slides belong together when they have the same identifier, and shapes when they have the same one
//! on such slides: both stay when a presentation is saved under another name and changed there.

use super::import::PartCopier;
use super::{Background, PasteLook, Presentation, Shape, Sheet, SheetRef};
use ferroui_openxml::xml::Node;
use ferroui_openxml::{resolve_target, Element, Ns, SmallStr};
use ferroui_openxml_diagram::model::DataModel;
use rustc_hash::FxHasher;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// In what way two presentations are different.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DifferenceKind {
    SlideAdded,
    SlideDeleted,
    SlideOrder,
    /// The theme, the master or its layouts.
    Design,
    /// Which layout the slide has.
    Layout,
    Background,
    Transition,
    Animations,
    Notes,
    Comments,
    /// Whether the slide is hidden.
    Visibility,
    ShapeAdded,
    ShapeDeleted,
    /// How a shape is different: in its text, in its place and size, or in something else.
    Shape {
        text: bool,
        place: bool,
        look: bool,
    },
}

/// Something that another version of a presentation has changed.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Difference {
    pub kind: DifferenceKind,
    /// The identifier of the slide; `None` for what is about all of them.
    pub slide: Option<u32>,
    pub shape: Option<u32>,
    /// The name of the shape, or the title of the slide.
    pub name: String,
}

impl Difference {
    fn of_all(kind: DifferenceKind) -> Self {
        Self { kind, slide: None, shape: None, name: String::new() }
    }

    /// What happened, such as `Text and place`.
    pub fn label(&self) -> String {
        let label = match self.kind {
            DifferenceKind::SlideAdded => "Slide inserted",
            DifferenceKind::SlideDeleted => "Slide deleted",
            DifferenceKind::SlideOrder => "Order of the slides",
            DifferenceKind::Design => "Design",
            DifferenceKind::Layout => "Layout",
            DifferenceKind::Background => "Background",
            DifferenceKind::Transition => "Transition",
            DifferenceKind::Animations => "Animations",
            DifferenceKind::Notes => "Notes",
            DifferenceKind::Comments => "Comments",
            DifferenceKind::Visibility => "Hidden or shown",
            DifferenceKind::ShapeAdded => "Inserted",
            DifferenceKind::ShapeDeleted => "Deleted",
            DifferenceKind::Shape { text, place, look } => {
                let parts = [(text, "text"), (place, "place"), (look, "look")];
                let parts: Vec<&str> = parts.into_iter().filter(|(is_it, _)| *is_it).map(|(_, name)| name).collect();
                let label = match &parts[..] {
                    [first, second, third] => format!("{first}, {second} and {third}"),
                    parts => parts.join(" and "),
                };
                return label[..1].to_uppercase() + &label[1..];
            }
        };
        label.to_owned()
    }
}

/// The state of a proofing tool and the like, which says nothing about a slide.
const NOISE: [&str; 5] = ["dirty", "err", "smtClean", "smtId", "noProof"];

/// Something as it can be compared with the same thing of another presentation: what relationships
/// lead to stands in the place of their names, and numbers that are given anew are left out.
pub(super) fn comparable(document: &Presentation, sheet: &Sheet, mut element: Element) -> Element {
    element.visit_mut(&mut |element| {
        element.declarations.clear();
        match &*element.local {
            "cNvPr" | "stCxn" | "endCxn" | "zmPr" => drop(element.remove_attr(Ns::NONE, "id")),
            "rPr" | "endParaRPr" | "defRPr" => element.attributes.retain(|it| !NOISE.contains(&&*it.local)),
            _ => {}
        }
        element.children.retain(|child| {
            let is_identity = |element: &Element| matches!(&*element.local, "creationId" | "modId" | "rowId" | "colId");
            !matches!(child, Node::Element(ext)
                if ext.local == "ext" && ext.elements().next().is_some_and(is_identity))
        });
        element.children.retain(
            |child| !matches!(child, Node::Element(list) if list.local == "extLst" && list.children.is_empty()),
        );
        for attribute in &mut element.attributes {
            if attribute.ns == Ns::R && !attribute.value.is_empty() {
                attribute.value = target_key(document, sheet, &attribute.value);
            }
        }
    });
    element
}

/// What a relationship leads to.
fn target_key(document: &Presentation, sheet: &Sheet, id: &str) -> SmallStr {
    let Some(relationship) = sheet.relationships.get(id) else { return SmallStr::default() };
    if relationship.external {
        return relationship.target.clone();
    }
    let uri = resolve_target(&sheet.uri, &relationship.target);
    if let Some(slide) = document.index_of_part(&uri).and_then(|index| document.slide_id(index)) {
        return format!("slide {slide}").as_str().into();
    }
    match part_key(document, &uri, 0) {
        Some(key) => format!("{key:x}").as_str().into(),
        // It leads nowhere.
        None => SmallStr::default(),
    }
}

/// What is in a part and in the parts that it leads to, whatever their relationships are called.
fn part_key(document: &Presentation, uri: &str, depth: u32) -> Option<u64> {
    let package = document.package();
    let part = package.part(uri)?;
    let mut hasher = FxHasher::default();
    match part.element().ok().filter(|_| part.content_type().ends_with("xml")) {
        Some(mut element) => {
            // The data of SmartArt as this crate writes them, which is how they come over.
            if let Some(Ok(model)) = (element.local == "dataModel").then(|| DataModel::read(&element)) {
                element = model.write();
            }
            element.visit_mut(&mut |element| {
                element.attributes.retain(|attribute| attribute.ns != Ns::R && attribute.local != "relId");
            });
            element.hash(&mut hasher);
        }
        None => part.data().ok()?.hash(&mut hasher),
    }
    let others = package.rels(uri).iter().filter(|_| depth < 3).map(|relationship| match relationship.external {
        true => {
            let mut hasher = FxHasher::default();
            relationship.target.hash(&mut hasher);
            hasher.finish()
        }
        false => part_key(document, &resolve_target(uri, &relationship.target), depth + 1).unwrap_or_default(),
    });
    others.fold(0, u64::wrapping_add).hash(&mut hasher);
    Some(hasher.finish())
}

/// Takes the text and the place out of a shape: what is left is how it looks.
fn parts_of(mut element: Element) -> (Option<Element>, Option<Element>, Element) {
    let mut take = |path: &[&str]| {
        let (last, parents) = path.split_last()?;
        let mut parent = &mut element;
        for name in parents {
            parent = parent.elements_mut().find(|child| child.local == **name)?;
        }
        let is_it = |node: &Node| matches!(node, Node::Element(child) if child.local == **last);
        match parent.children.iter().position(is_it).map(|index| parent.children.remove(index)) {
            Some(Node::Element(found)) => Some(found),
            _ => None,
        }
    };
    let text = take(&["txBody"]);
    let place = take(&["spPr", "xfrm"]).or_else(|| take(&["grpSpPr", "xfrm"])).or_else(|| take(&["xfrm"]));
    (text, place, element)
}

/// The slides of both, in the order of each of them.
fn common(one: &Presentation, other: &Presentation) -> Vec<(usize, usize)> {
    let pairs = (0..one.slide_count()).filter_map(|own| {
        let theirs = other.index_of(one.slide_id(own)?)?;
        Some((own, theirs))
    });
    let is_same = |(own, theirs): &(usize, usize)| {
        let ids = (one.slide(*own).creation_id(), other.slide(*theirs).creation_id());
        !matches!(ids, (Some(own), Some(theirs)) if own != theirs)
    };
    pairs.filter(is_same).collect()
}

fn title(document: &Presentation, slide: usize) -> String {
    document.slide(slide).title().unwrap_or_default().replace(['\n', '\u{B}'], " ")
}

impl Presentation {
    /// Says what `other` has changed against this presentation.
    pub fn differences(&self, other: &Presentation) -> Vec<Difference> {
        let mut all = Vec::new();
        let common = common(self, other);
        let designs: Vec<usize> = common
            .iter()
            .filter_map(|(_, theirs)| other.layout_of(&other.slide(*theirs)))
            .map(|(master, _)| master)
            .collect();
        if (0..other.master_count())
            .any(|master| designs.contains(&master) && self.master_like(other, master).is_none())
        {
            all.push(Difference::of_all(DifferenceKind::Design));
        }
        let order: Vec<usize> = common.iter().map(|(_, theirs)| *theirs).collect();
        if !order.is_sorted() {
            all.push(Difference::of_all(DifferenceKind::SlideOrder));
        }
        // What is on the slides, in the order that they have here, with the new ones in their place.
        let mut rows: Vec<(usize, Difference)> = Vec::new();
        for slide in 0..self.slide_count() {
            let theirs = common.iter().find(|(own, _)| *own == slide).map(|(_, theirs)| *theirs);
            let id = self.slide_id(slide);
            match theirs {
                Some(theirs) => {
                    let found = self.slide_differences(slide, other, theirs).into_iter();
                    rows.extend(found.map(|found| (slide, found)));
                }
                None => {
                    let name = title(self, slide);
                    rows.push((slide, Difference { kind: DifferenceKind::SlideDeleted, slide: id, shape: None, name }));
                }
            }
        }
        for slide in (0..other.slide_count()).filter(|slide| !order.contains(slide)) {
            let name = title(other, slide);
            let found =
                Difference { kind: DifferenceKind::SlideAdded, slide: other.slide_id(slide), shape: None, name };
            let place = place_of(&common, slide);
            let at = rows.iter().position(|(own, _)| *own >= place).unwrap_or(rows.len());
            // Those that come after each other stay so.
            let same =
                rows[at..].iter().take_while(|(own, row)| *own == place && row.kind == DifferenceKind::SlideAdded);
            let at = at + same.count();
            rows.insert(at, (place, found));
        }
        all.extend(rows.into_iter().map(|(_, found)| found));
        all
    }

    fn slide_differences(&self, slide: usize, other: &Presentation, theirs: usize) -> Vec<Difference> {
        if self.is_same_slide(slide, other, theirs) {
            return Vec::new();
        }
        let (own, new) = (self.slide(slide), other.slide(theirs));
        let id = self.slide_id(slide);
        let mut all = Vec::new();
        let mut add = |is_different: bool, kind: DifferenceKind| {
            if is_different {
                all.push(Difference { kind, slide: id, shape: None, name: title(self, slide) });
            }
        };
        let layout = |document: &Presentation, sheet: &Sheet| {
            let (master, layout) = document.layout_of(sheet)?;
            document.layout(master, layout).map(|layout| layout.name.clone())
        };
        add(layout(self, &own) != layout(other, &new), DifferenceKind::Layout);
        let element = |document: &Presentation, sheet: &Sheet, element: Option<Element>| {
            element.map(|element| comparable(document, sheet, element))
        };
        let background = |document: &Presentation, sheet: &Sheet| {
            element(document, sheet, sheet.background.as_ref().map(Background::write))
        };
        add(background(self, &own) != background(other, &new), DifferenceKind::Background);
        let of = |document: &Presentation, sheet: &Sheet, known: &Option<Arc<Element>>| {
            element(document, sheet, known.as_deref().cloned())
        };
        let transitions = [of(self, &own, &own.transition), of(other, &new, &new.transition)];
        add(transitions[0] != transitions[1], DifferenceKind::Transition);
        let timings = [of(self, &own, &own.timing), of(other, &new, &new.timing)];
        add(timings[0] != timings[1], DifferenceKind::Animations);
        let notes = |document: &Presentation, slide: usize| {
            document.notes(slide).map(|notes| notes.text()).filter(|notes| !notes.is_empty())
        };
        add(notes(self, slide) != notes(other, theirs), DifferenceKind::Notes);
        add(self.said_on(slide) != other.said_on(theirs), DifferenceKind::Comments);
        add(own.is_hidden() != new.is_hidden(), DifferenceKind::Visibility);

        let about =
            |kind, shape: &Shape| Difference { kind, slide: id, shape: Some(shape.id), name: shape.name.to_string() };
        for shape in &own.shapes {
            let Some(theirs) = new.shapes.iter().find(|theirs| theirs.id == shape.id) else {
                all.push(about(DifferenceKind::ShapeDeleted, shape));
                continue;
            };
            let one = parts_of(comparable(self, &own, shape.write()));
            let two = parts_of(comparable(other, &new, theirs.write()));
            if one != two {
                let kind = DifferenceKind::Shape { text: one.0 != two.0, place: one.1 != two.1, look: one.2 != two.2 };
                all.push(about(kind, shape));
            }
        }
        let is_new = |shape: &&Arc<Shape>| own.shapes.iter().all(|own| own.id != shape.id);
        all.extend(new.shapes.iter().filter(is_new).map(|shape| about(DifferenceKind::ShapeAdded, shape)));
        all
    }

    /// Changes this presentation in the way that `other` did. Returns whether that is possible.
    pub fn take_difference(&mut self, other: &Presentation, difference: &Difference) -> bool {
        let common = common(self, other);
        let (own, theirs) = match difference.slide {
            Some(id) => (self.index_of(id), other.index_of(id)),
            None => (None, None),
        };
        match (difference.kind, own, theirs) {
            (DifferenceKind::Design, ..) => {
                let slides: Vec<usize> = (0..self.slide_count()).collect();
                return self.apply_design(other, &slides);
            }
            (DifferenceKind::SlideOrder, ..) => {
                let mut places = common.clone();
                places.sort_by_key(|(_, theirs)| *theirs);
                let ids: Vec<u32> = places.iter().filter_map(|(own, _)| self.slide_id(*own)).collect();
                let own: Vec<usize> = places.iter().map(|(own, _)| *own).collect();
                let stays = longest_rising(&own);
                // As few as possible are moved: each behind the one before it, and the first one in
                // front of the next that stays.
                for (index, id) in ids.iter().enumerate().filter(|(index, _)| !stays.contains(index)) {
                    let to = match index.checked_sub(1) {
                        Some(before) => self.index_of(ids[before]).map(|before| before + 1),
                        None => stays.first().and_then(|next| self.index_of(ids[*next])),
                    };
                    if let (Some(own), Some(to)) = (self.index_of(*id), to) {
                        self.move_slides(&[own], to);
                    }
                }
            }
            (DifferenceKind::SlideAdded, _, Some(theirs)) => {
                let at = place_of(&common, theirs);
                if self.import_slides(other, &[theirs], at, PasteLook::Destination).is_empty() {
                    return false;
                }
                if let (Some(id), None) = (difference.slide, own) {
                    self.set_slide_id(at, id);
                }
                self.take_comments(other, at, theirs);
            }
            (DifferenceKind::SlideDeleted, Some(own), _) => self.delete_slides(&[own]),
            (DifferenceKind::Layout, Some(own), Some(theirs)) => {
                let master = self.layout_of(&self.slide(own)).map_or(0, |(master, _)| master);
                let Some((master, layout)) = self.alike_layout(other, &other.slide(theirs), master) else {
                    return false;
                };
                self.set_layout(own, master, layout);
            }
            (DifferenceKind::Notes, Some(own), Some(theirs)) => {
                let notes = other.notes(theirs).unwrap_or_else(|| ferroui_drawingml::text::TextBody::new(""));
                self.set_notes(own, &notes);
            }
            (DifferenceKind::Comments, Some(own), Some(theirs)) => self.take_comments(other, own, theirs),
            (DifferenceKind::Visibility, Some(own), Some(theirs)) => {
                let is_hidden = other.slide(theirs).is_hidden();
                self.change_slide(own, |slide| slide.set_hidden(is_hidden));
            }
            (
                DifferenceKind::Background | DifferenceKind::Transition | DifferenceKind::Animations,
                Some(own),
                Some(theirs),
            ) => {
                self.take_aspect(other, own, theirs, difference.kind);
            }
            (DifferenceKind::ShapeDeleted, Some(own), _) => {
                self.change_slide(own, |slide| slide.shapes.retain(|shape| Some(shape.id) != difference.shape));
            }
            (DifferenceKind::ShapeAdded | DifferenceKind::Shape { .. }, Some(own), Some(theirs)) => {
                let Some(shape) = difference.shape else { return false };
                return self.take_shape(other, own, theirs, shape);
            }
            _ => return false,
        }
        true
    }

    /// Takes something of a slide that is an element of its own.
    fn take_aspect(&mut self, other: &Presentation, own: usize, theirs: usize, kind: DifferenceKind) {
        let from = other.slide(theirs);
        let mut sheet = Sheet::clone(&self.slide(own));
        let mut copier = PartCopier::of_version(other, self);
        let mut take = |element: Element, sheet: &mut Sheet| {
            let mut element = element;
            element.visit_mut(&mut |element| {
                for attribute in element.attributes.iter_mut().filter(|it| it.ns == Ns::R && !it.value.is_empty()) {
                    attribute.value = copier.relate(self, &from, sheet, &attribute.value).unwrap_or_default();
                }
            });
            element
        };
        match kind {
            DifferenceKind::Background => {
                let element = from.background.as_ref().map(|background| take(background.write(), &mut sheet));
                sheet.background = element.as_ref().and_then(Background::read);
            }
            DifferenceKind::Transition => {
                sheet.transition = from.transition.as_deref().map(|known| Arc::new(take(known.clone(), &mut sheet)));
            }
            _ => sheet.timing = from.timing.as_deref().map(|known| Arc::new(take(known.clone(), &mut sheet))),
        }
        self.set_slide(own, Arc::new(sheet));
    }

    /// Takes a shape of a slide, with its identifier, in the place of the one that is there.
    fn take_shape(&mut self, other: &Presentation, own: usize, theirs: usize, id: u32) -> bool {
        let from = other.slide(theirs);
        let Some(index) = from.shapes.iter().position(|shape| shape.id == id) else { return false };
        let before = self.slide(own);
        let known = before.shapes.iter().position(|shape| shape.id == id);
        // A new one comes in front of what it is in front of there.
        let place = known.unwrap_or_else(|| {
            let mut behind = from.shapes[..index].iter().rev();
            let below = behind.find_map(|below| before.shapes.iter().position(|shape| shape.id == below.id));
            below.map_or(0, |below| below + 1)
        });
        if known.is_some() {
            self.change_slide(own, |slide| slide.shapes.retain(|shape| shape.id != id));
        }
        let to = SheetRef::Slide(own);
        let shapes = [Arc::clone(&from.shapes[index])];
        let copier = PartCopier::of_version(other, self);
        let added = self.copy_shapes(copier, SheetRef::Slide(theirs), &shapes, to, PasteLook::Destination);
        let [added] = added[..] else { return false };
        self.change_slide(own, |slide| {
            if let Some(at) = slide.shapes.iter().position(|shape| shape.id == added) {
                let mut shape = slide.shapes.remove(at);
                Arc::make_mut(&mut shape).set_connections(from.shapes[index].connections());
                slide.shapes.insert(place.min(slide.shapes.len()), shape);
            }
            // Its effects are a difference of their own.
            slide.timing.clone_from(&before.timing);
        });
        true
    }
}

/// The places of the most values that come in rising order.
fn longest_rising(values: &[usize]) -> Vec<usize> {
    // The length of the longest row that ends with each value, and the value before it there.
    let mut rows: Vec<(usize, Option<usize>)> = Vec::new();
    for (index, value) in values.iter().enumerate() {
        let before = (0..index).filter(|before| values[*before] < *value).max_by_key(|before| rows[*before].0);
        rows.push((before.map_or(1, |before| rows[before].0 + 1), before));
    }
    let mut at = (0..values.len()).max_by_key(|index| rows[*index].0);
    let mut found = Vec::new();
    while let Some(index) = at {
        found.push(index);
        at = rows[index].1;
    }
    found.reverse();
    found
}

/// Where a slide that is only in the other presentation comes in here: behind the one it follows.
fn place_of(common: &[(usize, usize)], theirs: usize) -> usize {
    let before = common.iter().filter(|(_, other)| *other < theirs).max_by_key(|(_, other)| *other);
    before.map_or(0, |(own, _)| own + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_longest_row_that_rises_is_found() {
        assert_eq!(longest_rising(&[3, 0, 1, 2]), [1, 2, 3]);
        assert_eq!(longest_rising(&[2, 1, 0]).len(), 1);
        assert!(longest_rising(&[]).is_empty());
    }

    #[test]
    fn a_difference_says_what_it_is() {
        let shape = |text, place, look| Difference::of_all(DifferenceKind::Shape { text, place, look }).label();
        assert_eq!(shape(true, true, true), "Text, place and look");
        assert_eq!(shape(false, true, false), "Place");
    }
}
