//! Pictures in place of the drawings that web pages and the Rich Text Format have no words for.

use crate::content::*;
use crate::edit::{fragment::change_paragraphs, object::set_vector, Picture};
use crate::figures::{figures, Figure, FigureKind};
use crate::files::FileFormat;
use crate::resolve::Resolver;
use crate::Document;
use ferroui_openxml::{ct, Element, Ns};
use std::sync::Arc;

/// The most of the text of a drawing that describes its picture.
const MAX_DESCRIPTION: usize = 500;

/// What a drawing looks like.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Depiction {
    /// A PNG file.
    pub png: Vec<u8>,
    /// What it shows, in EMU from the corner of the drawing: left, top, width, height.
    pub area: [i64; 4],
}

/// Whether programs for web pages show a kind of pictures.
pub(crate) fn is_for_pages(content_type: &str) -> bool {
    matches!(
        content_type,
        "image/png" | "image/jpeg" | "image/gif" | "image/svg+xml" | "image/bmp" | "image/webp"
    )
}

/// The data that an element which shows a picture names.
fn embedded(element: &Element) -> Option<u32> {
    let is_blip = element.ns == Ns::A && &*element.local == "blip";
    is_blip.then(|| element.attr_ns(Ns::R, "embed")?.parse().ok())?
}

impl Document {
    /// The drawings of which a file of a kind would not show what they are. Web pages know
    /// pictures and boxes with text, and the Rich Text Format knows shapes too, but no charts.
    pub fn drawings_without_words(&self, format: FileFormat) -> Vec<Arc<Object>> {
        let mut found = Vec::new();
        if !matches!(
            format,
            FileFormat::Html | FileFormat::WebArchive | FileFormat::Rtf
        ) {
            return found;
        }
        let mut resolver = None;
        for (_, story) in self.stories() {
            story.visit_paragraphs(&mut |paragraph| {
                for run in &paragraph.runs {
                    let Content::Object(object) = &run.content else {
                        continue;
                    };
                    let Object::Drawing(drawing) = &**object else {
                        continue;
                    };
                    let resolver = resolver.get_or_insert_with(|| Resolver::new(self));
                    let figures = figures(self, resolver, drawing);
                    if !drawing.hidden && !self.has_words_for(&figures, format) {
                        found.push(Arc::clone(object));
                    }
                }
            });
        }
        found
    }

    fn has_words_for(&self, figures: &[Figure], format: FileFormat) -> bool {
        let is_unknown = |figure: &Figure| matches!(figure.kind, FigureKind::Unknown);
        if format == FileFormat::Rtf {
            return !figures.iter().any(is_unknown);
        }
        match figures {
            [] => true,
            [figure] => match &figure.kind {
                FigureKind::Picture { resource, .. } => {
                    let data = self.resource_data(*resource);
                    data.is_none_or(|(_, content_type)| is_for_pages(content_type))
                }
                FigureKind::Shape(shape) => shape.story.is_some() || !shape.lines.is_empty(),
                FigureKind::Unknown => false,
            },
            _ => false,
        }
    }

    /// The vector images that are in drawings without the pixels that programs show which do not
    /// know them, as those of web pages are: the indices of their data.
    pub fn vectors_without_pixels(&self) -> Vec<u32> {
        let count = self.resources.iter().count() as u32;
        let is_vector = |index: &u32| {
            let data = self.resource_data(*index);
            data.is_some_and(|(_, content_type)| content_type == ct::SVG)
        };
        let vectors: Vec<u32> = (0..count).filter(is_vector).collect();
        if vectors.is_empty() {
            return vectors;
        }
        let mut found = Vec::new();
        for (_, story) in self.stories() {
            story.visit_paragraphs(&mut |paragraph| {
                for run in &paragraph.runs {
                    if let Some(Object::Drawing(drawing)) = run.content.object().map(|one| &**one) {
                        drawing.element.visit(&mut |element| {
                            let index = embedded(element).filter(|index| vectors.contains(index));
                            found.extend(index);
                        });
                    }
                }
            });
        }
        found.sort_unstable();
        found.dedup();
        found
    }

    /// Gives vector images the PNG files with their pixels.
    pub fn set_pixels(&mut self, pixels: &[(u32, Vec<u8>)]) {
        if pixels.is_empty() {
            return;
        }
        let known: Vec<(u32, u32)> = pixels
            .iter()
            .map(|(vector, png)| (*vector, self.add_picture(ct::PNG, png.as_slice())))
            .collect();
        let of = |element: &Element| {
            let vector = embedded(element)?;
            known.iter().find(|(known, _)| *known == vector).copied()
        };
        let has_one = |object: &Object| {
            let mut has_one = false;
            if let Object::Drawing(drawing) = object {
                let visit = &mut |element: &Element| has_one |= of(element).is_some();
                drawing.element.visit(visit);
            }
            has_one
        };
        self.change_objects(&|object| has_one(object), &|object| {
            let mut object = Object::clone(object);
            if let Object::Drawing(drawing) = &mut object {
                Arc::make_mut(&mut drawing.element).visit_mut(&mut |element| {
                    if let Some((vector, png)) = of(element) {
                        element.set_attr(Ns::R, "embed", png.to_string());
                        set_vector(element, vector);
                    }
                });
            }
            Arc::new(object)
        });
    }

    /// Puts other objects in place of some, where these are.
    fn change_objects(
        &mut self,
        is_one: &dyn Fn(&Arc<Object>) -> bool,
        other: &dyn Fn(&Arc<Object>) -> Arc<Object>,
    ) {
        let has_one = |story: &Story| {
            let mut has_one = false;
            story.visit_paragraphs(&mut |paragraph| {
                let objects = paragraph.runs.iter().filter_map(|run| run.content.object());
                has_one |= objects.into_iter().any(is_one);
            });
            has_one
        };
        let changed: Vec<(StoryId, Arc<Story>)> = self
            .stories()
            .filter(|(_, story)| has_one(story))
            .map(|(id, story)| (id, Arc::clone(story)))
            .collect();
        for (id, mut story) in changed {
            change_paragraphs(&mut Arc::make_mut(&mut story).blocks, &mut |paragraph| {
                for run in &mut paragraph.runs {
                    if let Content::Object(object) = &mut run.content {
                        if is_one(object) {
                            *object = other(object);
                        }
                    }
                }
            });
            self.set_story(id, story);
        }
    }

    /// Puts pictures in place of drawings, where these are.
    pub fn depict(&mut self, drawings: &[(Arc<Object>, Depiction)]) {
        if drawings.is_empty() {
            return;
        }
        let resolver = Resolver::new(self);
        let mut pictures = Vec::with_capacity(drawings.len());
        for (object, depiction) in drawings {
            if let Object::Drawing(drawing) = &**object {
                let picture = self.picture_of(&resolver, drawing, depiction);
                pictures.push((object, Arc::new(Object::Drawing(picture))));
            }
        }
        let other = |object: &Arc<Object>| {
            let mut known = pictures.iter();
            known.find(|(known, _)| Arc::ptr_eq(known, object))
        };
        self.change_objects(&|object| other(object).is_some(), &|object| {
            other(object).map_or(object, |(_, picture)| picture).clone()
        });
    }

    fn picture_of(
        &mut self,
        resolver: &Resolver,
        drawing: &Drawing,
        depiction: &Depiction,
    ) -> Drawing {
        let description = match &*drawing.description {
            "" => self.words_in(resolver, drawing),
            description => description.to_owned(),
        };
        let [left, top, width, height] = depiction.area;
        let mut picture = Drawing::picture(&Picture {
            resource: self.add_picture(ct::PNG, depiction.png.as_slice()),
            svg: None,
            width,
            height,
            name: drawing.name.to_string(),
            description,
        });
        if let Some(link) = self.drawing_link(drawing) {
            self.link_drawing(&mut picture, Some(&link));
        }
        picture.anchor = drawing.anchor.clone().map(|mut anchor| {
            let place = Arc::make_mut(&mut anchor);
            let sides = [
                (&mut place.horizontal.1, left),
                (&mut place.vertical.1, top),
            ];
            for (place, by) in sides {
                if let Place::Offset(offset) = place {
                    *offset += by;
                }
            }
            anchor
        });
        picture
    }

    /// The text that is seen in a drawing.
    fn words_in(&self, resolver: &Resolver, drawing: &Drawing) -> String {
        let mut words = String::new();
        let mut add = |text: &str| {
            for word in text.split_whitespace() {
                if words.len() + word.len() > MAX_DESCRIPTION {
                    break;
                }
                if !words.is_empty() {
                    words.push(' ');
                }
                words.push_str(word);
            }
        };
        for figure in figures(self, resolver, drawing) {
            if let FigureKind::Shape(shape) = &figure.kind {
                if let Some(story) = shape.story.and_then(|story| self.story(story)) {
                    add(&story.plain_text());
                }
                shape.lines.iter().for_each(|line| add(&line.text));
            }
        }
        words
    }
}
