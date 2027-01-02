//! Diagrams (SmartArt) as objects of the text. What is in their parts is changed by the program
//! that lays them out.

use super::{Action, Editor};
use crate::content::{Content, Drawing, Object};
use crate::docx::{drawing_attribute, DIAGRAM_DRAWING};
use crate::resources::Resource;
use crate::{Document, Position, TextRange};
use ferroui_openxml::{ct, rel, Element, Ns, Relationships};
use std::sync::Arc;

const DIAGRAM: &str = "http://schemas.openxmlformats.org/drawingml/2006/diagram";

/// The parts of a diagram.
#[derive(Clone, Debug, PartialEq)]
pub struct DiagramParts {
    /// The nodes and their texts (`dgm:dataModel`).
    pub data: Element,
    /// How the nodes become shapes (`dgm:layoutDef`).
    pub layout: Element,
    pub style: Element,
    pub colors: Element,
    /// The shapes that the diagram was saved with (`dsp:drawing`).
    pub shapes: Option<Element>,
    /// The pictures of the nodes: what the data refers to, with the whole names of the parts.
    pub pictures: Relationships,
}

/// The attribute that leads to a part, the relationship, the type, and how the part is called.
const ROLES: [(&str, &str, &str, &str); 5] = [
    ("dm", rel::DIAGRAM_DATA, ct::DIAGRAM_DATA, "data"),
    (
        "lo",
        rel::DIAGRAM_LAYOUT_DEFINITION,
        ct::DIAGRAM_LAYOUT_DEFINITION,
        "layout",
    ),
    ("qs", rel::DIAGRAM_STYLE, ct::DIAGRAM_STYLE, "quickStyle"),
    ("cs", rel::DIAGRAM_COLORS, ct::DIAGRAM_COLORS, "colors"),
    (
        DIAGRAM_DRAWING,
        rel::DIAGRAM_PERSIST_LAYOUT,
        ct::DIAGRAM_PERSIST_LAYOUT,
        "drawing",
    ),
];

impl Drawing {
    /// The identifiers of the parts of the diagram that is shown (`dgm:relIds`).
    pub fn diagram_ids(&self) -> Option<&Element> {
        let content = self.graphic_content()?;
        match content.is(Ns::DGM, "relIds") {
            true => Some(content),
            false => content.descendant(Ns::DGM, "relIds"),
        }
    }
}

impl Document {
    /// The name of a part of a diagram.
    fn diagram_part(&self, ids: &Element, role: &str) -> Option<&str> {
        let resource = self.resources.of_attribute(ids.attr_ns(Ns::R, role)?)?;
        (!resource.external).then_some(&*resource.target)
    }

    /// The name of the part with the nodes of a diagram, which its pictures belong to.
    pub fn diagram_data_part(&self, ids: &Element) -> Option<&str> {
        self.diagram_part(ids, ROLES[0].0)
    }

    /// The parts of a diagram from its identifiers.
    pub fn diagram_parts(&self, ids: &Element) -> Option<DiagramParts> {
        let element = |role: usize| {
            let part = self.package.part(self.diagram_part(ids, ROLES[role].0)?)?;
            part.element().ok()
        };
        let uri = self.diagram_data_part(ids)?;
        let mut pictures = Relationships::default();
        for known in self.package.rels(uri) {
            let mut known = known.clone();
            if !known.external {
                known.target = ferroui_openxml::resolve_target(uri, &known.target).into();
            }
            pictures.insert(known);
        }
        Some(DiagramParts {
            data: element(0)?,
            layout: element(1)?,
            style: element(2)?,
            colors: element(3)?,
            shapes: element(4),
            pictures,
        })
    }

    /// The parts of the diagram in the drawing at a position.
    pub fn diagram_at(&self, at: &Position) -> Option<DiagramParts> {
        self.diagram_parts(self.drawing_at(at)?.diagram_ids()?)
    }

    /// Adds the parts of a diagram, and gives the identifiers that lead to them. A part that is as
    /// in the diagram `like` stays the one of that.
    fn add_diagram(&mut self, parts: &DiagramParts, like: Option<&Element>) -> Element {
        let known = like.and_then(|like| Some((like, self.diagram_parts(like)?)));
        let mut ids = Element::new(Ns::DGM, "relIds")
            .with_declaration(Ns::DGM)
            .with_declaration(Ns::R);
        let of = |parts: &DiagramParts| {
            [
                Some(parts.data.clone()),
                Some(parts.layout.clone()),
                Some(parts.style.clone()),
                Some(parts.colors.clone()),
                parts.shapes.clone(),
            ]
        };
        let before = known.as_ref().map(|(ids, known)| (*ids, of(known)));
        for (index, (role, relationship, content_type, name)) in ROLES.into_iter().enumerate() {
            let Some(element) = &of(parts)[index] else {
                continue;
            };
            // The data and the shapes have the pictures of their own.
            let has_pictures = name == "data" || name == "drawing";
            let same = before
                .as_ref()
                .filter(|(_, before)| !has_pictures && before[index].as_ref() == Some(element));
            if let Some(id) = same.and_then(|(ids, _)| ids.attr_ns(Ns::R, role)) {
                ids.set_attr(Ns::R, role, id);
                continue;
            }
            let package = self.package_mut();
            let uri = package.free_uri(&format!("/word/diagrams/{name}"), "xml");
            package.add_part(&uri, content_type, element.to_part());
            if has_pictures {
                for picture in &parts.pictures {
                    let mut picture = picture.clone();
                    if !picture.external {
                        picture.target =
                            ferroui_openxml::relative_target(&uri, &picture.target).into();
                    }
                    package.rels_mut(&uri).insert(picture);
                }
            }
            let index = self.add_resource(Resource {
                relationship: relationship.into(),
                target: uri.into(),
                external: false,
            });
            ids.set_attr(Ns::R, role, index.to_string());
        }
        ids
    }

    /// The diagrams whose shapes are not in the document, because they were changed.
    pub fn diagrams_without_shapes(&self) -> Vec<Position> {
        let is_one = |object: &Object| match object {
            Object::Drawing(drawing) => drawing.diagram_ids().is_some_and(|ids| {
                ids.attr_ns(Ns::R, DIAGRAM_DRAWING).is_none()
                    && self.diagram_data_part(ids).is_some()
            }),
            _ => false,
        };
        let stories = self.shown_stories().into_iter();
        let drawings = stories.flat_map(|story| self.drawings(story));
        drawings
            .filter(|(_, object)| is_one(object))
            .map(|(at, _)| at)
            .collect()
    }

    /// Puts the parts of a diagram with its shapes in the place of those that it has, which is no
    /// change of what is seen.
    pub fn complete_diagram(&mut self, at: &Position, parts: &DiagramParts) -> bool {
        let Some(mut drawing) = self.drawing_at(at).cloned() else {
            return false;
        };
        let Some(known) = drawing.diagram_ids().cloned() else {
            return false;
        };
        let ids = self.add_diagram(parts, Some(&known));
        drawing.set_diagram_ids(&ids);
        let object = Content::Object(Arc::new(Object::Drawing(drawing)));
        let offset = at.offset as usize;
        let mut editor = Editor::new(std::mem::take(self));
        editor.change(Action::Object, |editor| {
            editor.update_paragraph(at.story, &at.path, |paragraph| {
                paragraph.change_runs(offset..offset + 1, &mut |run| {
                    run.content = object.clone();
                });
            });
        });
        *self = editor.document;
        true
    }
}

impl Drawing {
    fn set_diagram_ids(&mut self, ids: &Element) {
        self.edit(|place| {
            place.visit_mut(&mut |element| {
                if element.is(Ns::DGM, "relIds") {
                    element.attributes.clone_from(&ids.attributes);
                }
            });
        });
    }
}

/// Takes the saved shapes from a diagram that has another size now. They are made again from its
/// data.
pub(super) fn forget_shapes(place: &mut Element) {
    place.visit_mut(&mut |element| {
        if element.is(Ns::DGM, "relIds") {
            element.attributes.retain(|own| !drawing_attribute(own));
        }
    });
}

impl DiagramParts {
    /// Adds a picture for a node, and gives the relationship that the data has to name.
    pub fn add_picture(
        &mut self,
        editor: &mut Editor,
        content_type: &str,
        data: impl Into<Arc<[u8]>>,
    ) -> Option<Box<str>> {
        let index = editor.document.add_picture(content_type, data);
        self.add_resource(&editor.document, index)
    }

    /// Lets a node refer to a picture that is in the document, see
    /// [`add_picture`](Self::add_picture).
    pub fn add_resource(&mut self, document: &Document, index: u32) -> Option<Box<str>> {
        let uri = document.resources.get(index)?.target.clone();
        Some(self.pictures.add(rel::IMAGE, &uri, false).as_ref().into())
    }
}

impl Editor {
    /// Puts a diagram at the caret. It is as wide as the text, but at most six inches, and gets
    /// selected. `size` is the width and the height in EMU.
    pub fn insert_diagram(&mut self, parts: &DiagramParts, size: (i64, i64), name: &str) -> bool {
        if !self.can_edit_selection() {
            return false;
        }
        let ids = self.document.add_diagram(parts, None);
        let drawing = Drawing::graphic(name, "", size, DIAGRAM, ids, Vec::new());
        self.insert_drawing(drawing, Action::InsertObject)
    }

    /// Changes the diagram at a position. What is another part now gets a part of its own, so that
    /// the change can be undone.
    pub fn set_diagram(&mut self, at: &Position, parts: &DiagramParts) -> bool {
        let known = self.document.drawing_at(at);
        let Some(known) = known.and_then(|drawing| drawing.diagram_ids()).cloned() else {
            return false;
        };
        if !self.can_edit(&TextRange::at(at.clone())) {
            return false;
        }
        let ids = self.document.add_diagram(parts, Some(&known));
        self.change_drawing(at, |drawing| drawing.set_diagram_ids(&ids))
    }

    /// [`set_diagram`](Self::set_diagram) for text that is typed into a node. What is typed one
    /// after the other is undone as one step, until [`end_typing`](Self::end_typing).
    pub fn type_in_diagram(&mut self, at: &Position, parts: &DiagramParts) -> bool {
        let data = |editor: &Self| {
            let ids = editor.document.drawing_at(at)?.diagram_ids()?;
            editor.document.diagram_data_part(ids).map(str::to_owned)
        };
        let (step, before) = (self.history.last_step(), data(self));
        let is_changed = self.change(Action::Object, |editor| {
            let is_changed = editor.set_diagram(at, parts);
            if let Some(record) = editor.open.as_mut().filter(|_| is_changed) {
                record.join(1, false);
            }
            is_changed
        });
        // Nothing leads back to what was there between two letters.
        if let Some(part) = before.filter(|_| is_changed && self.history.last_step() == step) {
            if data(self).as_ref() != Some(&part) {
                self.document.package_mut().remove_part(&part);
            }
        }
        is_changed
    }
}
