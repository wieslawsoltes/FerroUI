//! Objects of other programs: files that are embedded in the document, with a picture of each.

use super::object::Picture;
use super::{Action, Editor};
use crate::content::*;
use crate::{Document, Position, Str};
use ferroui_openxml::units::{EMU_PER_POINT, EMU_PER_TWIP};
use ferroui_openxml::{Element, Ns};
use ferroui_openxml_encryption::embedded::EmbeddedFile;

/// What a document says about an object of another program.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ObjectInfo {
    /// The program and the kind of its files, such as `Excel.Sheet.12`.
    pub program: Str,
    /// What is seen stands for the file, and is no picture of what is in it.
    pub is_icon: bool,
    /// The address of the file when it is not in the document.
    pub link: Option<String>,
}

/// The start of the names of the shapes that objects are in. A number from 1025 follows.
const SHAPE: &str = "_x0000_i";
/// What the number of an object has more than the one of its shape. They are seconds since 1970 in
/// files of Word.
const FIRST_OBJECT: u64 = 1_400_000_000;

fn o(local: &str) -> Element {
    Element::new(Ns::O, local)
}

fn v(local: &str) -> Element {
    Element::new(Ns::V, local)
}

/// `o:OLEObject` of a drawing.
fn ole(element: &Element) -> Option<&Element> {
    element.descendant(Ns::O, "OLEObject")
}

/// The kind of shape that frames a picture.
fn picture_frame() -> Element {
    v("shapetype")
        .with_attr("id", "_x0000_t75")
        .with_attr("coordsize", "21600,21600")
        .with_attr_ns(Ns::O, "spt", "75")
        .with_attr_ns(Ns::O, "preferrelative", "t")
        .with_attr("path", "m@4@5l@4@11@9@11@9@5xe")
        .with_attr("filled", "f")
        .with_attr("stroked", "f")
        .with_child(v("stroke").with_attr("joinstyle", "miter"))
        .with_child(
            [
                "if lineDrawn pixelLineWidth 0",
                "sum @0 1 0",
                "sum 0 0 @1",
                "prod @2 1 2",
                "prod @3 21600 pixelWidth",
                "prod @3 21600 pixelHeight",
                "sum @0 0 1",
                "prod @6 1 2",
                "prod @7 21600 pixelWidth",
                "sum @8 21600 0",
                "prod @7 21600 pixelHeight",
                "sum @10 21600 0",
            ]
            .into_iter()
            .fold(v("formulas"), |all, formula| {
                all.with_child(v("f").with_attr("eqn", formula))
            }),
        )
        .with_child(
            v("path")
                .with_attr_ns(Ns::O, "extrusionok", "f")
                .with_attr("gradientshapeok", "t")
                .with_attr_ns(Ns::O, "connecttype", "rect"),
        )
        .with_child(
            o("lock")
                .with_attr_ns(Ns::V, "ext", "edit")
                .with_attr("aspectratio", "t"),
        )
}

impl Drawing {
    /// What is known about the object of another program that the drawing shows, when it is one.
    pub fn embedded(&self, document: &Document) -> Option<ObjectInfo> {
        let object = ole(&self.element)?;
        let link = (object.attr("Type") == Some("Link"))
            .then(|| {
                let id = object.attr_ns(Ns::R, "id")?;
                Some(document.resources.of_attribute(id)?.target.to_string())
            })
            .flatten();
        Some(ObjectInfo {
            program: object.attr("ProgID").unwrap_or_default().into(),
            is_icon: object.attr("DrawAspect") == Some("Icon"),
            link,
        })
    }

    /// An object in the line: a picture, and the resource with its file.
    fn of_file(program: &str, file: u32, picture: &Picture, is_icon: bool, number: u32) -> Self {
        let shape = format!("{SHAPE}{number}");
        let points = |emu: i64| emu as f64 / EMU_PER_POINT as f64;
        let style = format!(
            "width:{:.2}pt;height:{:.2}pt",
            points(picture.width),
            points(picture.height)
        );
        let twips = |emu: i64| (emu / EMU_PER_TWIP).to_string();
        let data = v("imagedata")
            .with_attr_ns(Ns::R, "id", picture.resource.to_string())
            .with_attr_ns(Ns::O, "title", "");
        let element = Element::new(Ns::W, "object")
            .with_attr_ns(Ns::W, "dxaOrig", twips(picture.width))
            .with_attr_ns(Ns::W, "dyaOrig", twips(picture.height))
            .with_child(picture_frame())
            .with_child(
                v("shape")
                    .with_attr("id", shape.as_str())
                    .with_attr("type", "#_x0000_t75")
                    .with_attr("alt", picture.description.as_str())
                    .with_attr("style", style)
                    .with_attr_ns(Ns::O, "ole", "")
                    .with_child(data),
            )
            .with_child(
                o("OLEObject")
                    .with_attr("Type", "Embed")
                    .with_attr("ProgID", program)
                    .with_attr("ShapeID", shape)
                    .with_attr("DrawAspect", if is_icon { "Icon" } else { "Content" })
                    .with_attr("ObjectID", format!("_{}", FIRST_OBJECT + u64::from(number)))
                    .with_attr_ns(Ns::R, "id", file.to_string()),
            );
        Self::from_element(element, Vec::new())
    }
}

impl Document {
    /// The file of an object, which is in the document.
    pub fn embedded_file(&self, drawing: &Drawing) -> Option<EmbeddedFile> {
        let id = ole(&drawing.element)?.attr_ns(Ns::R, "id")?;
        let resource = self.resources.of_attribute(id)?;
        if resource.external {
            return None;
        }
        let data = self.package.part(&resource.target)?.data().ok()?;
        let file = EmbeddedFile::of_part(&resource.target, data);
        // An object that is seen as the name of its file has it as the description too.
        let named = EmbeddedFile::new(&drawing.description, file.data.clone());
        let is_name = !file.extension().is_empty() && named.extension() == file.extension();
        Some(if is_name { named } else { file })
    }
}

impl Editor {
    /// The object of another program that is selected.
    pub fn selected_embedding(&self) -> Option<ObjectInfo> {
        let document = self.document();
        let drawing = document.drawing_at(&self.selected_object()?)?;
        drawing.embedded(document)
    }

    /// The file in the selected object. There is none when the document only has a link to it.
    pub fn selected_file(&self) -> Option<EmbeddedFile> {
        let document = self.document();
        document.embedded_file(document.drawing_at(&self.selected_object()?)?)
    }

    /// Adds the part for a file, and makes the object that shows a picture for it.
    fn object_of(
        &mut self,
        file: &EmbeddedFile,
        picture: &Picture,
        is_icon: bool,
    ) -> Option<Drawing> {
        let part = file.part()?;
        let stem = format!("/word/embeddings/{}", part.stem);
        let resource = self.document.add_part(
            part.relationship,
            &stem,
            part.extension,
            part.content_type,
            part.data,
        );
        // Each object has its own number, which is in the name of its shape.
        let stories = self.document.shown_stories().into_iter();
        let objects = stories.flat_map(|story| self.document.drawings(story));
        let number = objects
            .filter_map(|(_, object)| match &*object {
                Object::Drawing(drawing) => drawing.name.strip_prefix(SHAPE)?.parse().ok(),
                _ => None,
            })
            .fold(1_024, u32::max);
        Some(Drawing::of_file(
            part.program,
            resource,
            picture,
            is_icon,
            number.saturating_add(1),
        ))
    }

    /// Embeds a file at the caret, with a picture that is seen for it: what is in the file, or an
    /// icon with its name. The description of the picture is the name of the file.
    pub fn embed_file(&mut self, file: &EmbeddedFile, mut picture: Picture, is_icon: bool) -> bool {
        if !self.can_edit_selection() {
            return false;
        }
        (picture.width, picture.height) = self.fitted((picture.width, picture.height));
        self.change(Action::Object, |editor| {
            let object = editor.object_of(file, &picture, is_icon);
            object.is_some_and(|object| editor.insert_drawing(object, Action::Object))
        })
    }

    /// Puts another file, or a newer version of the same one, into the object at a place. It keeps
    /// its width.
    pub fn replace_file(
        &mut self,
        at: &Position,
        file: &EmbeddedFile,
        mut picture: Picture,
        is_icon: bool,
    ) -> bool {
        let Some(old) = self.document.drawing_at(at).cloned() else {
            return false;
        };
        if ole(&old.element).is_none() || self.read_only {
            return false;
        }
        let height = old.width as f64 * picture.height as f64 / picture.width.max(1) as f64;
        (picture.width, picture.height) = (old.width, height as i64);
        self.change(Action::Object, |editor| {
            let Some(mut object) = editor.object_of(file, &picture, is_icon) else {
                return false;
            };
            if old.anchor.is_some() {
                object.set_anchor(old.anchor.as_deref());
            }
            editor.change_drawing(at, |drawing| *drawing = object)
        })
    }
}
