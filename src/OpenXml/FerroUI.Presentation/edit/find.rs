//! Finding and replacing text, and fonts.

use super::{Editor, Selection, TextPlace, TextSelection};
use crate::model::{Presentation, ShapeContent, Sheet, SheetRef};
use ferroui_drawingml::text::{TextBody, TextFont, TextRange};
use std::sync::Arc;

/// What is looked for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FindOptions {
    pub text: String,
    pub matches_case: bool,
    pub whole_words: bool,
    /// The notes of the slides are searched too.
    pub in_notes: bool,
}

/// The texts of a sheet, from the back to the front.
pub(super) fn texts(sheet: &Sheet) -> Vec<(TextPlace, Arc<TextBody>)> {
    let mut texts = Vec::new();
    sheet.visit(&mut |shape| match &shape.content {
        ShapeContent::Table(table) => {
            for (row, line) in table.rows.iter().enumerate() {
                for (column, cell) in line.cells.iter().enumerate().filter(|(_, cell)| !cell.is_merged()) {
                    if let Some(text) = &cell.text {
                        texts.push((TextPlace { shape: shape.id, cell: Some((row, column)) }, Arc::clone(text)));
                    }
                }
            }
        }
        ShapeContent::Shape => {
            if let Some(text) = &shape.text {
                texts.push((TextPlace { shape: shape.id, cell: None }, Arc::clone(text)));
            }
        }
        _ => {}
    });
    texts
}

impl FindOptions {
    fn in_text(&self, text: &TextBody) -> Vec<TextRange> {
        text.find(&self.text, self.matches_case, self.whole_words)
    }
}

/// How much there is in a presentation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Statistics {
    pub slides: usize,
    /// How many of the slides the show leaves out.
    pub hidden_slides: usize,
    /// How many slides have notes.
    pub notes: usize,
    /// The words and the paragraphs with text on the slides, and in the notes.
    pub words: usize,
    pub paragraphs: usize,
}

impl Presentation {
    pub fn statistics(&self) -> Statistics {
        let mut found = Statistics { slides: self.slide_count(), ..Statistics::default() };
        let mut count = |text: &TextBody| {
            for paragraph in &text.paragraphs {
                let words = paragraph.text().split_whitespace().count();
                found.words += words;
                found.paragraphs += usize::from(words > 0);
            }
        };
        for slide in self.slides() {
            texts(&slide).iter().for_each(|(_, text)| count(text));
        }
        let notes: Vec<TextBody> = (0..self.slide_count()).filter_map(|slide| self.notes(slide)).collect();
        notes.iter().for_each(&mut count);
        found.notes = notes.iter().filter(|notes| !notes.is_empty()).count();
        found.hidden_slides = self.slides().filter(|slide| slide.is_hidden()).count();
        found
    }
}

impl Editor {
    /// The sheets that are searched, in their order.
    pub(super) fn searched(&self, options: &FindOptions) -> Vec<SheetRef> {
        let slide = |index| [Some(SheetRef::Slide(index)), options.in_notes.then_some(SheetRef::Notes(index))];
        match self.view() {
            SheetRef::Slide(_) | SheetRef::Notes(_) => {
                (0..self.document().slide_count()).flat_map(slide).flatten().collect()
            }
            view => vec![view],
        }
    }

    /// Every place a text is at.
    pub fn find_all(&self, options: &FindOptions) -> Vec<(SheetRef, TextPlace, TextRange)> {
        let mut found = Vec::new();
        if options.text.is_empty() {
            return found;
        }
        for view in self.searched(options) {
            let is_empty_notes = matches!(view, SheetRef::Notes(slide) if self.document().notes_sheet(slide).is_none());
            let Some(sheet) = self.document().sheet(view).filter(|_| !is_empty_notes) else { continue };
            for (place, text) in texts(&sheet) {
                found.extend(options.in_text(&text).into_iter().map(|range| (view, place, range)));
            }
        }
        found
    }

    /// Selects the next place a text is at, from the caret on and around the end to the start.
    /// Returns whether there is one.
    pub fn find_next(&mut self, options: &FindOptions, backward: bool) -> bool {
        let found = self.find_all(options);
        if found.is_empty() {
            return false;
        }
        // Where the search is now: the order of the sheets, of the texts on a sheet, and in a text.
        let sheets = self.searched(options);
        let order = |view: SheetRef| sheets.iter().position(|sheet| *sheet == view).unwrap_or(0);
        let here = texts(&self.sheet());
        let at = self.edited_text().map(|(place, selection, _)| {
            (here.iter().position(|(known, _)| *known == place).unwrap_or(0), selection.to_range())
        });
        let current = order(self.view());
        let is_after = |(view, place, range): &(SheetRef, TextPlace, TextRange)| {
            let sheet = order(*view);
            if sheet != current {
                return sheet > current;
            }
            let Some((text, own)) = at else { return true };
            let other = here.iter().position(|(known, _)| known == place).unwrap_or(0);
            (other, range.start) >= (text, own.end) && (other, range.start) != (text, own.start)
        };
        let is_before = |(view, place, range): &(SheetRef, TextPlace, TextRange)| {
            let sheet = order(*view);
            if sheet != current {
                return sheet < current;
            }
            let Some((text, own)) = at else { return false };
            let other = here.iter().position(|(known, _)| known == place).unwrap_or(0);
            (other, range.end) <= (text, own.start)
        };
        let next = match backward {
            false => found.iter().find(|place| is_after(place)).or(found.first()),
            true => found.iter().rev().find(|place| is_before(place)).or(found.last()),
        };
        let Some((view, place, range)) = next.copied() else { return false };
        self.set_view(view);
        self.select(Selection::text(place, TextSelection::range(range)));
        true
    }

    /// Replaces the selected text when it is what is looked for, and goes to the next place.
    pub fn replace_next(&mut self, options: &FindOptions, with: &str) -> bool {
        let is_found = self.edited_text().is_some_and(|(_, selection, body)| {
            options.in_text(&body).contains(&selection.to_range()) && !selection.is_caret()
        });
        if is_found {
            self.run("Replace", None, |editor| match with {
                "" => editor.delete_text(true, false),
                with => editor.insert_text(with),
            });
        }
        self.find_next(options, false) || is_found
    }

    /// Replaces a text everywhere. Returns how many times it was there.
    pub fn replace_all(&mut self, options: &FindOptions, with: &str) -> usize {
        let found = self.find_all(options);
        let count = found.len();
        self.run("Replace All", None, |editor| {
            let view = editor.state.view;
            let selection = editor.state.selection.clone();
            // From the end to the start, so that the places before one that is changed stay right.
            for (sheet, place, range) in found.iter().rev() {
                editor.state.view = *sheet;
                editor.touch();
                editor.change_body(*place, |body| {
                    let look = body.characters_in(*range).first().map(|first| Arc::clone(&first.2));
                    let at = body.delete(*range);
                    if !with.is_empty() {
                        body.insert(at, with, look);
                    }
                });
            }
            editor.state.view = view;
            editor.touch();
            editor.state.selection = Selection { text: None, ..selection };
            !found.is_empty()
        });
        count
    }

    /// The names of the fonts in the presentation, in their order.
    pub fn used_fonts(&self) -> Vec<String> {
        let mut fonts = std::collections::BTreeSet::new();
        let mut note = |element: &ferroui_openxml::Element| {
            element.visit(&mut |element| {
                if let "latin" | "ea" | "cs" | "sym" | "buFont" = &*element.local {
                    let face = element.attr("typeface").unwrap_or_default();
                    if !face.is_empty() && !face.starts_with('+') {
                        fonts.insert(face.to_owned());
                    }
                }
            });
        };
        let document = self.document();
        document.slides().for_each(|sheet| note(&sheet.write()));
        for master in 0..document.master_count() {
            if let Some(sheet) = document.master(master) {
                note(&sheet.write());
            }
            (0..document.layout_count(master))
                .filter_map(|layout| document.layout(master, layout))
                .for_each(|sheet| note(&sheet.write()));
        }
        for master in 0..document.master_count() {
            let scheme = &document.theme(master).fonts;
            fonts.extend(
                ["+mj-lt", "+mn-lt"].into_iter().filter_map(|face| scheme.resolve(face, None)).map(str::to_owned),
            );
        }
        fonts.into_iter().collect()
    }

    /// Uses another font wherever one is used.
    pub fn replace_font(&mut self, old: &str, new: &str) -> bool {
        self.change_document("Replace Fonts", |document| {
            let mut is_changed = false;
            let replaced = |element: &mut ferroui_openxml::Element| {
                let mut count = 0;
                element.visit_mut(&mut |element| {
                    let is_font = matches!(&*element.local, "latin" | "ea" | "cs" | "sym" | "buFont");
                    if is_font && element.attr("typeface").is_some_and(|face| face.eq_ignore_ascii_case(old)) {
                        *element = TextFont::new(new).write(&element.local);
                        count += 1;
                    }
                });
                count > 0
            };
            document.change_all(true, |sheet| {
                let mut element = sheet.write();
                if !replaced(&mut element) {
                    return false;
                }
                *sheet = sheet.with_element(element);
                is_changed = true;
                true
            });
            for master in 0..document.master_count() {
                let theme = document.theme(master);
                let mut fonts = theme.fonts.clone();
                let mut is_used = false;
                for collection in [&mut fonts.major, &mut fonts.minor] {
                    if collection.latin.eq_ignore_ascii_case(old) {
                        collection.latin = new.to_owned();
                        is_used = true;
                    }
                }
                if is_used {
                    document.change_theme(master, |theme| theme.set_fonts(fonts));
                    is_changed = true;
                }
            }
            is_changed
        })
    }
}
