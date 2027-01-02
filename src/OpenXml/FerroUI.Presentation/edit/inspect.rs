//! What a presentation says beside its slides, and what its author may not want to give away.

use super::shapes::{clean_up, delete_shape};
use super::Editor;
use crate::model::{Presentation, Sheet, NEW_TITLE};
use crate::render::LaidSheet;
use ferroui_geometry::Rect;
use ferroui_openxml::properties::CoreProperties;

/// The things that are looked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Personal {
    Comments,
    /// The author, the title and the other properties of the file.
    Properties,
    Notes,
    /// Shapes that are hidden on their slides.
    HiddenShapes,
    /// Shapes beside their slides.
    OutsideShapes,
}

impl Personal {
    pub const ALL: [Self; 5] = [Self::Comments, Self::Properties, Self::Notes, Self::HiddenShapes, Self::OutsideShapes];
}

fn hidden_shapes(sheet: &Sheet) -> Vec<u32> {
    let mut hidden = Vec::new();
    sheet.visit(&mut |shape| {
        if shape.is_hidden {
            hidden.push(shape.id);
        }
    });
    hidden
}

/// The shapes that are beside a slide as a whole. Those that an effect brings in are not among them.
fn outside_shapes(sheet: &Sheet, laid: &LaidSheet) -> Vec<u32> {
    let slide = Rect::from_size(laid.size);
    let timing = sheet.timing.as_deref().map(crate::timing::Timing::read);
    let is_moved = |id: u32| {
        let Some(timing) = &timing else { return false };
        let mut without = timing.clone();
        without.retain_shapes(&|known| known != id);
        without != *timing
    };
    let is_outside = |shape: &&std::rc::Rc<crate::render::LaidShape>| {
        !shape.shape.is_hidden && !shape.bounds().intersects(slide) && !is_moved(shape.shape.id)
    };
    laid.shapes.iter().filter(is_outside).map(|shape| shape.shape.id).collect()
}

impl Editor {
    fn outside_shapes(&self, slide: usize) -> Vec<u32> {
        let laid = self.laid_at(crate::model::SheetRef::Slide(slide));
        laid.map(|laid| outside_shapes(&self.document().slide(slide), &laid)).unwrap_or_default()
    }

    /// How much there is of something.
    pub fn count_personal(&self, what: Personal) -> usize {
        let document = self.document();
        let slides = 0..document.slide_count();
        match what {
            Personal::Comments => {
                slides.flat_map(|slide| document.comments(slide)).map(|comment| 1 + comment.replies.len()).sum()
            }
            Personal::Properties => {
                let mut known = CoreProperties::clone(&document.properties);
                // These say nothing about a person.
                (known.revision, known.created, known.modified) = (None, None, None);
                known.title = known.title.filter(|title| title != NEW_TITLE);
                usize::from(known != CoreProperties::default())
            }
            Personal::Notes => {
                slides.filter(|slide| document.notes(*slide).is_some_and(|notes| !notes.is_empty())).count()
            }
            Personal::HiddenShapes => slides.map(|slide| hidden_shapes(&document.slide(slide)).len()).sum(),
            Personal::OutsideShapes => slides.map(|slide| self.outside_shapes(slide).len()).sum(),
        }
    }

    /// Takes something out of the presentation.
    pub fn remove_personal(&mut self, what: Personal) -> bool {
        if self.count_personal(what) == 0 {
            return false;
        }
        let count = self.document().slide_count();
        let outside: Vec<Vec<u32>> = match what {
            Personal::OutsideShapes => (0..count).map(|slide| self.outside_shapes(slide)).collect(),
            _ => Vec::new(),
        };
        let remove = |document: &mut Presentation, slide: usize, shapes: &[u32]| {
            if shapes.is_empty() {
                return;
            }
            document.change_slide(slide, |sheet| {
                for id in shapes {
                    // A placeholder with something in it is an empty one first.
                    if delete_shape(sheet, *id, true) && sheet.shape(*id).is_some() {
                        delete_shape(sheet, *id, true);
                    }
                }
                clean_up(sheet);
            });
        };
        self.change_document("Inspect Document", |document| {
            match what {
                Personal::Properties => document.set_properties(CoreProperties {
                    revision: document.properties.revision.clone(),
                    created: document.properties.created.clone(),
                    modified: document.properties.modified.clone(),
                    ..CoreProperties::default()
                }),
                Personal::Comments => (0..count).for_each(|slide| document.set_comments(slide, &[])),
                Personal::Notes => {
                    for slide in 0..count {
                        if document.notes(slide).is_some_and(|notes| !notes.is_empty()) {
                            document.set_notes(slide, &ferroui_drawingml::text::TextBody::new(""));
                        }
                    }
                }
                Personal::HiddenShapes => {
                    for slide in 0..count {
                        let hidden = hidden_shapes(&document.slide(slide));
                        remove(document, slide, &hidden);
                    }
                }
                Personal::OutsideShapes => {
                    outside.iter().enumerate().for_each(|(slide, shapes)| remove(document, slide, shapes));
                }
            }
            true
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{check, editor};
    use super::*;
    use crate::model::Shape;
    use ferroui_drawingml::properties::Geometry;
    use ferroui_drawingml::text::TextBody;
    use ferroui_drawingml::transform::EmuRect;

    #[test]
    fn everything_personal_is_found_and_removed() {
        let mut editor = editor();
        assert!(Personal::ALL.iter().all(|what| editor.count_personal(*what) == 0));
        editor.add_comment("Me", "M", "Is this right?");
        editor.change_document("Notes", |document| {
            document.set_notes(0, &TextBody::new("Say hello"));
            let creator = Some("Me".to_owned());
            document.set_properties(CoreProperties { creator, ..CoreProperties::default() });
            true
        });
        let mut add = |x: i64| {
            let shape = Shape::drawn(Geometry::of_name("rect"), EmuRect::new(x, 1_000_000, 1_000_000, 1_000_000));
            editor.insert_shape("Insert Shape", shape, "Rectangle").unwrap()
        };
        let (hidden, outside, seen) = (add(1_000_000), add(-2_000_000), add(-500_000));
        editor.set_shape_hidden(hidden, true);
        assert!(Personal::ALL.iter().all(|what| editor.count_personal(*what) == 1));
        for what in Personal::ALL {
            assert!(editor.remove_personal(what), "{what:?}");
            assert_eq!(editor.count_personal(what), 0, "{what:?}");
            assert!(!editor.remove_personal(what));
        }
        let sheet = check(&editor).slide(0);
        assert!(sheet.shape(hidden).is_none() && sheet.shape(outside).is_none() && sheet.shape(seen).is_some());
        editor.undo();
        assert_eq!(editor.count_personal(Personal::OutsideShapes), 1);
    }
}
