//! Tags: pairs of a name and a text that programs keep with a presentation, a sheet or a shape.

use super::{Presentation, SheetRef};
use ferroui_drawingml::xml::set_child;
use ferroui_openxml::{ct, rel, Element, Ns, SmallStr};

/// What has the tags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TagOwner {
    Presentation,
    Sheet(SheetRef),
    /// A shape by its identifier.
    Shape(SheetRef, u32),
}

/// The list with the relationship to the part with the tags (`p:custDataLst`).
const LIST: &str = "custDataLst";

fn p(local: &str) -> Element {
    Element::new(Ns::P, local)
}

/// The relationship to the tags in the parent of the list.
pub(super) fn tags_in(parent: &Element) -> Option<SmallStr> {
    parent.child_local(LIST)?.child_local("tags")?.attr_ns(Ns::R, "id").map(SmallStr::new)
}

/// Puts a relationship to tags in the place of the one that is there. Other data stays.
pub(super) fn set_tags_in(parent: &mut Element, order: &[&str], id: Option<&str>) {
    let mut list = parent.child_local(LIST).cloned().unwrap_or_else(|| p(LIST));
    set_child(&mut list, &["custData", "tags"], &["tags"], id.map(|id| p("tags").with_attr_ns(Ns::R, "id", id)));
    let is_used = list.elements().next().is_some();
    set_child(parent, order, &[LIST], is_used.then_some(list));
}

impl Presentation {
    /// The part with the tags of something.
    fn tags_part(&self, owner: TagOwner) -> Option<String> {
        match owner {
            TagOwner::Presentation => {
                let id = tags_in(self.root())?;
                self.package().resolve(self.uri(), &id)
            }
            TagOwner::Sheet(view) => {
                let sheet = self.sheet(view)?;
                sheet.resolve(&sheet.tags()?)
            }
            TagOwner::Shape(view, shape) => {
                let sheet = self.sheet(view)?;
                sheet.resolve(&sheet.shape(shape)?.tags()?)
            }
        }
    }

    /// The tags in their order. The names are in capital letters, as PowerPoint writes them.
    pub fn tags(&self, owner: TagOwner) -> Vec<(String, String)> {
        let part = self.tags_part(owner).and_then(|uri| self.package().part(&uri)?.element().ok());
        let Some(root) = part else { return Vec::new() };
        let text = |tag: &Element, name| tag.attr(name).unwrap_or_default().to_owned();
        root.elements().filter(|tag| tag.local == "tag").map(|tag| (text(tag, "name"), text(tag, "val"))).collect()
    }

    /// Replaces the tags. Returns whether the owner is there.
    pub fn set_tags(&mut self, owner: TagOwner, tags: &[(String, String)]) -> bool {
        let is_there = match owner {
            TagOwner::Presentation => true,
            TagOwner::Sheet(view) => self.sheet(view).is_some(),
            TagOwner::Shape(view, shape) => self.sheet(view).is_some_and(|sheet| sheet.shape(shape).is_some()),
        };
        if !is_there {
            return false;
        }
        let mut uri = None;
        if !tags.is_empty() {
            let of = |(name, value): &(String, String)| {
                p("tag").with_attr("name", name.to_uppercase()).with_attr("val", value.clone())
            };
            let list = p("tagLst").with_children(tags.iter().map(of));
            // Something that was copied has its tags in the same part as the original.
            let own = self.tags_part(owner).filter(|uri| self.uses_of_part(uri) == 1);
            let own = own.unwrap_or_else(|| self.package().free_uri("/ppt/tags/tag", "xml"));
            self.add_part(&own, ct::USER_DEFINED_TAGS, list.to_part(), None);
            uri = Some(own);
        }
        match owner {
            TagOwner::Presentation => self.set_presentation_tags(uri.as_deref()),
            TagOwner::Sheet(view) => {
                self.change_sheet(view, |sheet| {
                    let id = uri.map(|uri| sheet.relate(rel::USER_DEFINED_TAGS, &uri));
                    sheet.set_tags(id.as_deref());
                });
            }
            TagOwner::Shape(view, shape) => {
                self.change_sheet(view, |sheet| {
                    let id = uri.map(|uri| sheet.relate(rel::USER_DEFINED_TAGS, &uri));
                    sheet.change_shape(shape, |shape| shape.set_tags(id.as_deref()));
                });
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Shape;
    use ferroui_drawingml::properties::Geometry;
    use ferroui_drawingml::transform::EmuRect;

    fn list(tags: &[(&str, &str)]) -> Vec<(String, String)> {
        tags.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect()
    }

    #[test]
    fn tags_are_kept_with_what_has_them() {
        let mut document = Presentation::new();
        let slide = SheetRef::Slide(0);
        let shape = Shape::drawn(Geometry::of_name("rect"), EmuRect::new(0, 0, 100, 100));
        let id = document.change_sheet(slide, |sheet| sheet.add_shape(shape, "Box")).unwrap();
        let owners = [TagOwner::Presentation, TagOwner::Sheet(slide), TagOwner::Shape(slide, id)];
        for (at, owner) in owners.into_iter().enumerate() {
            assert!(document.tags(owner).is_empty());
            assert!(document.set_tags(owner, &list(&[("state", &at.to_string()), ("Other", "a & b")])));
        }
        assert!(!document.set_tags(TagOwner::Shape(slide, 999), &list(&[("a", "b")])));
        // A copy of the slide has its own tags as soon as they change.
        document.duplicate_slide(0);
        document.set_tags(TagOwner::Sheet(SheetRef::Slide(1)), &list(&[("STATE", "copy")]));
        document.set_tags(TagOwner::Shape(SheetRef::Slide(1), id), &[]);

        let document = Presentation::open(document.save().unwrap()).unwrap();
        for (at, owner) in owners.into_iter().enumerate() {
            assert_eq!(document.tags(owner), list(&[("STATE", &at.to_string()), ("OTHER", "a & b")]));
        }
        assert_eq!(document.tags(TagOwner::Sheet(SheetRef::Slide(1))), list(&[("STATE", "copy")]));
        assert!(document.tags(TagOwner::Shape(SheetRef::Slide(1), id)).is_empty());
    }
}
