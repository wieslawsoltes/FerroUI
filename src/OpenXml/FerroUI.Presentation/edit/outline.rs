//! Writing outside of the sheet: the notes below it, and the texts of all slides as an outline.

use super::slides::insert_in_section;
use super::{Editor, Merge};
use crate::model::{outline_of, Outline, PlaceholderKind, Presentation, Sheet, SheetRef};
use ferroui_drawingml::text::TextBody;
use std::sync::Arc;

/// The text of a placeholder of a slide, for an outline. In the text of a list, each paragraph
/// begins with as many tabs as its level is deep.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutlineText {
    pub shape: u32,
    pub is_title: bool,
    pub text: String,
}

/// Writes a text of an outline into a body. Tabs at the start of a paragraph say its level.
fn write_outline(body: &mut TextBody, text: &str) {
    let of_line = |line| {
        let rest = str::trim_start_matches(line, '\t');
        ((line.len() - rest.len()).min(8), rest)
    };
    let lines: Vec<(usize, &str)> = text.split('\n').map(of_line).collect();
    body.set_text(&lines.iter().map(|(_, line)| *line).collect::<Vec<_>>().join("\n"));
    for (paragraph, (level, _)) in body.paragraphs.iter_mut().zip(&lines) {
        if usize::from(paragraph.properties.level.unwrap_or(0)) != *level {
            let properties = &mut Arc::make_mut(paragraph).properties;
            Arc::make_mut(properties).level = (*level > 0).then_some(*level as u8);
        }
    }
}

/// The layout for slides with a title and points: the one for content, or any that has both.
fn content_layout(document: &Presentation, master: usize) -> usize {
    let find = |is_it: &dyn Fn(&Sheet) -> bool| {
        (0..document.layout_count(master))
            .find(|index| document.layout(master, *index).is_some_and(|sheet| is_it(&sheet)))
    };
    let of_type = |name: &'static str| find(&move |sheet| sheet.attribute("type") == Some(name));
    let has_both = |sheet: &Sheet| {
        let has = |is_it: fn(PlaceholderKind) -> bool| {
            sheet.shapes.iter().any(|shape| shape.placeholder.as_ref().is_some_and(|it| is_it(it.kind)))
        };
        has(PlaceholderKind::is_title) && has(PlaceholderKind::is_body)
    };
    of_type("obj").or_else(|| of_type("tx")).or_else(|| find(&has_both)).unwrap_or(0)
}

impl Editor {
    /// The notes of a slide as plain text.
    pub fn notes_text(&self, slide: usize) -> String {
        self.document().notes(slide).map(|notes| notes.text_in(notes.all())).unwrap_or_default()
    }

    /// Writes the notes of a slide. What goes on in the same notes is one step of the history.
    pub fn set_notes_text(&mut self, slide: usize, text: &str) -> bool {
        self.run("Notes", Some(Merge::Notes(slide)), |editor| {
            let mut notes = editor.document().notes(slide).unwrap_or_default();
            if slide >= editor.document().slide_count() || !notes.set_text(text) {
                return false;
            }
            editor.state.document.set_notes(slide, &notes);
            editor.touch();
            true
        })
    }

    /// The titles and the texts of a slide that an outline has: those in placeholders.
    pub fn outline(&self, slide: usize) -> Vec<OutlineText> {
        if slide >= self.document().slide_count() {
            return Vec::new();
        }
        let sheet: Arc<Sheet> = self.document().slide(slide);
        let texts = sheet.shapes.iter().filter_map(|shape| {
            let kind = shape.placeholder.as_ref()?.kind;
            let text = shape.text.as_ref().filter(|_| kind.is_title() || (kind.is_body() && shape.can_have_text()))?;
            Some(OutlineText { shape: shape.id, is_title: kind.is_title(), text: outline_of(text) })
        });
        texts.collect()
    }

    /// Writes a text of the outline. Tabs at the start of a paragraph say its level.
    pub fn set_outline_text(&mut self, slide: usize, shape: u32, text: &str) -> bool {
        self.run("Typing", Some(Merge::Outline(slide, shape)), |editor| {
            let sheet = editor.document().sheet(SheetRef::Slide(slide));
            let body = sheet.as_ref().and_then(|sheet| sheet.shape(shape)?.text.clone());
            let Some(mut body) = body.map(|body| TextBody::clone(&body)) else { return false };
            if outline_of(&body) == text {
                return false;
            }
            write_outline(&mut body, text);
            editor.state.document.change_slide(slide, |sheet| {
                sheet.change_shape(shape, |shape| shape.text = Some(Arc::new(body)));
            });
            // What was selected in the text may be gone.
            if editor.slide() == Some(slide) {
                editor.state.selection.text = None;
            }
            editor.touch();
            true
        })
    }

    /// Inserts a slide for each title of an outline behind the selected slides.
    pub fn insert_outline(&mut self, outline: &Outline) -> bool {
        let at = self.chosen_slides().last().map_or(self.document().slide_count(), |last| last + 1);
        self.run_slides("Slides from Outline", |_, document| {
            let before = at.checked_sub(1).and_then(|index| document.layout_of(&document.slide(index)));
            let master = before.map_or(0, |(master, _)| master);
            let layout = content_layout(document, master);
            for (index, slide) in outline.slides.iter().enumerate() {
                insert_in_section(document, at + index, master, layout).then_some(())?;
                document.change_slide(at + index, |sheet| {
                    let id_of = |is_it: fn(PlaceholderKind) -> bool| {
                        let shape = sheet
                            .shapes
                            .iter()
                            .find(|shape| shape.placeholder.as_ref().is_some_and(|it| is_it(it.kind)));
                        shape.map(|shape| shape.id)
                    };
                    let (title, points) = (id_of(PlaceholderKind::is_title), id_of(PlaceholderKind::is_body));
                    let mut write = |shape: Option<u32>, text: &str| {
                        let Some(shape) = shape.filter(|_| !text.is_empty()) else { return };
                        sheet.change_shape(shape, |shape| {
                            let mut body = shape.text.as_deref().cloned().unwrap_or_default();
                            write_outline(&mut body, text);
                            shape.text = Some(Arc::new(body));
                        });
                    };
                    write(title, &slide.title);
                    write(points, &slide.points.join("\n"));
                });
            }
            (!outline.slides.is_empty()).then(|| (at..at + outline.slides.len()).collect())
        })
    }
}
