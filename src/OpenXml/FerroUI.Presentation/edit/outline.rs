//! Writing outside of the sheet: the notes below it, and the texts of all slides as an outline.

use super::{Editor, Merge};
use crate::model::{Sheet, SheetRef};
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

fn outline_of(body: &TextBody) -> String {
    let lines = body.paragraphs.iter().map(|paragraph| {
        let level = usize::from(paragraph.properties.level.unwrap_or(0));
        format!("{}{}", "\t".repeat(level), paragraph.text())
    });
    lines.collect::<Vec<_>>().join("\n")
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
            let lines: Vec<(usize, &str)> = text
                .split('\n')
                .map(|line| {
                    let rest = line.trim_start_matches('\t');
                    ((line.len() - rest.len()).min(8), rest)
                })
                .collect();
            body.set_text(&lines.iter().map(|(_, line)| *line).collect::<Vec<_>>().join("\n"));
            for (paragraph, (level, _)) in body.paragraphs.iter_mut().zip(&lines) {
                if usize::from(paragraph.properties.level.unwrap_or(0)) != *level {
                    let properties = &mut Arc::make_mut(paragraph).properties;
                    Arc::make_mut(properties).level = (*level > 0).then_some(*level as u8);
                }
            }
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
}
