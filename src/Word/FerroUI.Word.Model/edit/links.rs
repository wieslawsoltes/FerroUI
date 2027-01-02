//! All links of a story, and the links of pictures, shapes and charts.

use super::{Action, Editor};
use crate::content::*;
use crate::resources::{Resource, TEXT_FOLDER};
use crate::{Document, Position, Str, TextRange};
use ferroui_openxml::xml::Node;
use ferroui_openxml::{rel, Element, Ns};

/// What has the name of a drawing: its properties, and those of the picture in it.
fn names_of(place: &mut Element) -> Vec<&mut Element> {
    let mut names = Vec::new();
    for child in place.elements_mut() {
        if child.is(Ns::WP, "docPr") {
            names.push(child);
        } else if child.is(Ns::A, "graphic") {
            let picture = child
                .child_mut(Ns::A, "graphicData")
                .and_then(|data| data.child_mut(Ns::PIC, "pic"))
                .and_then(|picture| picture.child_mut(Ns::PIC, "nvPicPr"))
                .and_then(|props| props.child_mut(Ns::PIC, "cNvPr"));
            names.extend(picture);
        }
    }
    names
}

impl Document {
    /// The link of a picture, a shape or a chart as a whole.
    pub fn drawing_link(&self, drawing: &Drawing) -> Option<Hyperlink> {
        let Some(place) = drawing.place() else {
            // Older programs have the address at the shape.
            let content = crate::docx::drawing_content(&drawing.element)?;
            let shape = content
                .elements()
                .find(|child| child.ns == Ns::V && &*child.local != "shapetype")?;
            let address = shape.attr("href").filter(|address| !address.is_empty())?;
            return Some(Hyperlink {
                tooltip: shape.attr("title").map(Str::from),
                ..Hyperlink::to(address)
            });
        };
        let own = place.child(Ns::WP, "docPr");
        let click = own
            .and_then(|own| own.child(Ns::A, "hlinkClick"))
            .or_else(|| {
                let picture = drawing.graphic_content()?;
                let props = picture.child(Ns::PIC, "nvPicPr")?;
                props.child(Ns::PIC, "cNvPr")?.child(Ns::A, "hlinkClick")
            })?;
        let resource = self.resources.of_attribute(click.attr_ns(Ns::R, "id")?)?;
        let address = match resource.external {
            true => &*resource.target,
            false => resource
                .target
                .strip_prefix(TEXT_FOLDER)
                .unwrap_or(&resource.target),
        };
        Some(Hyperlink {
            tooltip: click
                .attr("tooltip")
                .filter(|text| !text.is_empty())
                .map(Str::from),
            frame: click
                .attr("tgtFrame")
                .filter(|text| !text.is_empty())
                .map(Str::from),
            ..Hyperlink::to(address)
        })
    }

    /// The link of the drawing at a place, with the place it takes in the text.
    pub(super) fn object_link_at(&self, at: &Position) -> Option<(TextRange, Hyperlink)> {
        let link = self.drawing_link(self.drawing_at(at)?)?;
        let range = TextRange {
            start: at.clone(),
            end: at.with_offset(at.offset as usize + 1),
        };
        Some((range, link))
    }

    /// The links of a story in the order of the text: those of the text, of fields and of
    /// drawings.
    pub fn links(&self, story: StoryId) -> Vec<(TextRange, Hyperlink)> {
        let Some(content) = self.story(story) else {
            return Vec::new();
        };
        let mut links: Vec<(TextRange, Hyperlink)> = Vec::new();
        for (path, paragraph) in content.paragraphs(&content.first(), &content.last()) {
            let mut open: Option<(usize, usize, &Hyperlink)> = None;
            let at = |offset: usize| Position::new(story, path.clone(), offset);
            let mut add = |(start, end, link): (usize, usize, &Hyperlink)| {
                let (start, end) = (at(start), at(end));
                links.push((TextRange { start, end }, link.clone()));
            };
            for (start, run) in paragraph.spans() {
                let end = start + run.length as usize;
                let own = Wrap::hyperlink(run.wrap.as_ref());
                match (&mut open, own) {
                    (Some((_, last, link)), Some(own)) if *link == own => *last = end,
                    (_, own) => {
                        open.take().into_iter().for_each(&mut add);
                        open = own.map(|own| (start, end, own));
                    }
                }
            }
            open.take().into_iter().for_each(&mut add);
        }
        for field in content.fields(story) {
            let link = Hyperlink::of_code(&content.parsed_code(&field));
            if let Some((link, range)) = link.zip(field.result()) {
                links.push((range, link));
            }
        }
        for (at, _) in self.drawings(story) {
            links.extend(self.object_link_at(&at));
        }
        links.sort_by(|one, two| one.0.start.cmp(&two.0.start));
        links
    }
}

impl Document {
    /// Gives a drawing a link, or takes the one it has.
    pub fn link_drawing(&mut self, drawing: &mut Drawing, link: Option<&Hyperlink>) -> bool {
        let click = link.map(|link| {
            let address = match (&link.target, &link.anchor) {
                (Some(target), Some(anchor)) => format!("{target}#{anchor}"),
                (Some(target), None) => target.to_string(),
                (None, Some(anchor)) => format!("{TEXT_FOLDER}#{anchor}"),
                (None, None) => String::new(),
            };
            let resource = self.add_resource(Resource {
                relationship: rel::HYPERLINK.into(),
                target: address.into(),
                external: link.target.is_some(),
            });
            let mut click =
                Element::new(Ns::A, "hlinkClick").with_attr_ns(Ns::R, "id", resource.to_string());
            if let Some(tooltip) = &link.tooltip {
                click.set_attr(Ns::NONE, "tooltip", tooltip.to_string());
            }
            if let Some(frame) = &link.frame {
                click.set_attr(Ns::NONE, "tgtFrame", frame.to_string());
            }
            click
        });
        drawing.edit(|place| {
            for name in names_of(place) {
                name.children.retain(
                    |node| !matches!(node, Node::Element(child) if child.is(Ns::A, "hlinkClick")),
                );
                if let Some(click) = &click {
                    name.children.insert(0, Node::Element(click.clone()));
                }
            }
        })
    }
}

impl Editor {
    /// Gives the drawing at a place a link, or takes the one it has.
    pub(super) fn link_drawing(&mut self, at: &Position, link: Option<&Hyperlink>) -> bool {
        let Some(mut drawing) = self.document.drawing_at(at).cloned() else {
            return false;
        };
        let members = self.selected_members().filter(|(place, _)| place == at);
        let members = members.map(|(_, members)| members.to_vec());
        self.change(Action::Hyperlink, |editor| {
            let document = &mut editor.document;
            let is_done = match members {
                None => document.link_drawing(&mut drawing, link),
                Some(members) => members.iter().all(|path| {
                    drawing.change_member(path, |part| {
                        document.link_drawing(part, link);
                    })
                }),
            };
            is_done && editor.change_drawing(at, |own| *own = drawing)
        })
    }
}
