//! The commands for text: moving the caret, typing and formatting.

use super::{Editor, Merge, Selection, TextPlace, TextSelection};
use crate::model::ShapeContent;
use crate::render::LaidShape;
use ferroui_drawingml::color::DrawingColor;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::geometry::TextWarp;
use ferroui_drawingml::text::{
    Autofit, BodyProperties, CharacterProperties, Field, Paragraph, ParagraphProperties, Run, RunContent,
    TextAlignment, TextAnchor, TextBody, TextFont, TextLayout, TextPosition, TextRange, UnderlineKind, VerticalText,
    WarpReference,
};
use ferroui_geometry::{Matrix, Point};
use ferroui_openxml_math::Justification;
use ferroui_rendering_contracts::media::Color;
use std::rc::Rc;
use std::sync::Arc;

/// How far the caret goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    Character,
    Word,
    /// Up or down.
    Line,
    /// To the start or the end of the line.
    LineEdge,
    /// To the start of this paragraph or the next one.
    Paragraph,
    /// To the start or the end of the text.
    Text,
}

/// How letters are made small or large.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LetterCase {
    Sentence,
    Lower,
    Upper,
    EachWord,
    Toggle,
}

/// What the selected text has in common. A value is `None` where it is not the same everywhere.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextFormat {
    pub characters: CharacterProperties,
    pub paragraph: ParagraphProperties,
    /// The properties of the text body: those of the last shape.
    pub body: BodyProperties,
    /// Whether there is any text to format.
    pub has_text: bool,
}

/// How text looks at a place.
#[derive(Clone, Debug)]
pub struct TextLook {
    /// The text around the place that looks the same.
    pub range: TextRange,
    /// The properties with everything they inherit.
    pub characters: CharacterProperties,
    pub paragraph: ParagraphProperties,
    /// The font for letters of the west. One of the theme has its own name.
    pub font: String,
}

/// A text that is laid out, and where it is.
pub struct TextView {
    shape: Rc<LaidShape>,
    cell: Option<(usize, usize)>,
}

impl TextView {
    pub fn layout(&self) -> Option<&TextLayout> {
        match (self.cell, &self.shape.table) {
            (Some((row, column)), Some(table)) => Some(&table.cell(row, column)?.text.layout),
            _ => Some(&self.shape.text.as_ref()?.layout),
        }
    }

    /// From the coordinates of the layout to those of the sheet.
    pub fn to_sheet(&self) -> Matrix {
        let own = match (self.cell, &self.shape.table, &self.shape.text) {
            (Some((row, column)), Some(table), _) => {
                table.cell(row, column).map(|cell| Matrix::create_translation(cell.bounds.x, cell.bounds.y))
            }
            (_, _, Some(text)) => Some(text.transform),
            _ => None,
        };
        own.unwrap_or(Matrix::IDENTITY) * self.shape.to_sheet()
    }

    pub fn shape(&self) -> &Rc<LaidShape> {
        &self.shape
    }
}

const SIZES: [i32; 23] = [
    800, 900, 1_000, 1_050, 1_100, 1_200, 1_400, 1_600, 1_800, 2_000, 2_400, 2_800, 3_200, 3_600, 4_000, 4_400, 4_800,
    5_400, 6_000, 6_600, 7_200, 8_000, 8_800,
];

/// The next larger or smaller size of the list of sizes.
fn next_size(size: i32, larger: bool) -> i32 {
    let last = 9_600;
    if larger {
        let next = SIZES.into_iter().chain([last]).find(|known| *known > size);
        return next.unwrap_or((size / 1_000 + 1) * 1_000).min(*CharacterProperties::SIZES.end());
    }
    if size > last {
        return ((size - 1) / 1_000 * 1_000).max(last);
    }
    let next = SIZES.into_iter().rev().find(|known| *known < size);
    next.unwrap_or(size - 100).max(*CharacterProperties::SIZES.start())
}

impl Editor {
    /// A text of the sheet as it is laid out.
    pub fn text_view(&self, place: TextPlace) -> Option<TextView> {
        let shape = Rc::clone(self.laid().shape(place.shape)?);
        Some(TextView { shape, cell: place.cell })
    }

    /// A text of the sheet as it is in the document.
    pub fn text_body(&self, place: TextPlace) -> Option<Arc<TextBody>> {
        let sheet = self.sheet();
        let shape = sheet.shape(place.shape)?;
        match (&shape.content, place.cell) {
            (ShapeContent::Table(table), Some((row, column))) => table.cell(row, column)?.text.clone(),
            (ShapeContent::Shape, None) => Some(shape.text.clone().unwrap_or_else(|| Arc::new(TextBody::new("")))),
            _ => None,
        }
    }

    /// The text that is edited.
    pub fn edited_text(&self) -> Option<(TextPlace, TextSelection, Arc<TextBody>)> {
        let place = self.state.selection.text_place()?;
        Some((place, self.state.selection.text?, self.text_body(place)?))
    }

    /// Changes a text of the sheet, and the shape with it when it is as high as its text.
    pub(super) fn change_body<T>(&mut self, place: TextPlace, change: impl FnOnce(&mut TextBody) -> T) -> Option<T> {
        let result = self.change_sheet(|sheet| {
            sheet.change_shape(place.shape, |shape| match (&mut shape.content, place.cell) {
                (ShapeContent::Table(table), Some((row, column))) => {
                    Arc::make_mut(table).cell_mut(row, column).map(|cell| change(cell.text_mut()))
                }
                (ShapeContent::Shape, None) => Some(change(shape.text_mut())),
                _ => None,
            })
        });
        self.fit(&[place.shape]);
        result.flatten().flatten()
    }

    /// Changes the text that is edited; `edit` gives the selection after it.
    fn edit_text(
        &mut self,
        name: &'static str,
        merge: Option<Merge>,
        edit: impl FnOnce(&mut TextBody, TextSelection, Option<Arc<CharacterProperties>>) -> Option<TextSelection>,
    ) -> bool {
        self.run(name, merge, |editor| {
            let typed = editor.typed.clone();
            let Some((place, selection, _)) = editor.edited_text() else { return false };
            let after = editor.change_body(place, |body| edit(body, selection, typed)).flatten();
            if let Some(after) = after {
                editor.state.selection.text = Some(after);
            }
            after.is_some()
        })
    }

    /// Puts the caret into a text. The whole text is selected with `all`.
    pub fn edit_shape(&mut self, place: TextPlace, all: bool) -> bool {
        let Some(body) = self.text_body(place) else { return false };
        let text = match all {
            true => TextSelection::range(body.all()),
            false => TextSelection::caret(body.end()),
        };
        self.select(Selection::text(place, text));
        true
    }

    /// Ends the editing of a text: its shape or its cell is selected. An empty text box goes.
    pub fn leave_text(&mut self) {
        let Some((place, _, body)) = self.edited_text() else { return };
        let is_empty_box = place.cell.is_none()
            && body.is_empty()
            && self
                .sheet()
                .shape(place.shape)
                .is_some_and(|shape| shape.is_text_box() && shape.properties.line.is_none());
        let mut selection = self.state.selection.clone();
        selection.text = None;
        selection.cells = None;
        self.select(selection);
        if is_empty_box {
            self.delete_shapes_named("Delete", &[place.shape]);
        }
    }

    /// The place in a text that is nearest to a point of the sheet.
    pub fn position_at(&self, place: TextPlace, point: Point) -> Option<(TextPosition, bool)> {
        let view = self.text_view(place)?;
        let own = point * view.to_sheet().try_invert()?;
        let (position, trailing, _) = view.layout()?.hit(own)?;
        Some((position, trailing))
    }

    /// Moves the caret, or the end of the selection with `extends`.
    pub fn move_caret(&mut self, motion: Motion, forward: bool, extends: bool) -> bool {
        if self.is_in_equation() {
            return self.move_in_equation(motion, forward, extends);
        }
        if motion == Motion::Character && !extends && self.enter_beside(forward) {
            return true;
        }
        let Some((place, selection, body)) = self.edited_text() else { return false };
        let view = self.text_view(place);
        let layout = view.as_ref().and_then(TextView::layout);
        let range = selection.to_range();
        let mut moved = TextSelection { column: None, trailing: false, ..selection };
        // Without a selection that is made longer, the caret goes to the end of the one there is.
        let collapses = !extends && !selection.is_caret() && motion == Motion::Character;
        match motion {
            _ if collapses => moved.focus = if forward { range.end } else { range.start },
            Motion::Character => moved.focus = body.next_caret(selection.focus, forward),
            Motion::Word => moved.focus = body.next_word(selection.focus, forward),
            Motion::Text => moved.focus = if forward { body.end() } else { body.start() },
            Motion::Paragraph => {
                let at = selection.focus;
                moved.focus = match (forward, at.offset) {
                    (false, 0) => TextPosition::new(at.paragraph.saturating_sub(1), 0),
                    (false, _) => TextPosition::new(at.paragraph, 0),
                    (true, _) if at.paragraph + 1 < body.paragraphs.len() => TextPosition::new(at.paragraph + 1, 0),
                    (true, _) => body.end(),
                };
            }
            Motion::LineEdge => {
                let Some(layout) = layout else { return false };
                let edge = layout.line_edge(selection.focus, selection.trailing, forward);
                (moved.focus, moved.trailing) = edge.unwrap_or((selection.focus, selection.trailing));
            }
            Motion::Line => {
                let Some(layout) = layout else { return false };
                let column = selection.column.unwrap_or_else(|| layout.column(selection.focus, selection.trailing));
                let next = layout.line_down(selection.focus, selection.trailing, column, if forward { 1 } else { -1 });
                match next {
                    Some((focus, trailing)) => (moved.focus, moved.trailing) = (focus, trailing),
                    None => {
                        if !extends && place.cell.is_some() && self.move_to_cell_beside(forward) {
                            return true;
                        }
                        moved.focus = if forward { body.end() } else { body.start() };
                    }
                }
                moved.column = Some(column);
            }
        }
        if !extends {
            moved.anchor = moved.focus;
        }
        if moved.focus == selection.focus && moved.anchor == selection.anchor && motion == Motion::Character && !extends
        {
            // At the end of a cell the next one comes.
            return place.cell.is_some() && self.next_cell(forward, false);
        }
        self.set_text_selection(moved);
        true
    }

    /// Whether the text at the caret runs from right to left, where the left arrow goes forward.
    pub fn is_right_to_left(&self) -> bool {
        let Some((place, selection, _)) = self.edited_text() else { return false };
        let view = self.text_view(place);
        let layout = view.as_ref().and_then(TextView::layout);
        let paragraph = layout.and_then(|layout| layout.paragraphs.get(selection.focus.paragraph));
        paragraph.is_some_and(|paragraph| paragraph.properties.right_to_left == Some(true))
    }

    pub fn set_text_selection(&mut self, text: TextSelection) {
        let selection = Selection { text: Some(text), equation: None, ..self.state.selection.clone() };
        self.select(selection);
    }

    /// Selects all of the text that is edited, or all shapes.
    pub fn select_all(&mut self) {
        if self.select_equation() {
            return;
        }
        match self.edited_text() {
            Some((_, _, body)) => self.set_text_selection(TextSelection::range(body.all())),
            None => {
                let sheet = self.sheet();
                let all = sheet.shapes.iter().filter(|shape| !shape.is_hidden);
                self.select(Selection::shapes(all.map(|shape| shape.id).collect()));
            }
        }
    }

    /// Types text. It replaces the selection, and text typed after it belongs to the same step.
    pub fn insert_text(&mut self, text: &str) -> bool {
        if text.is_empty() {
            return false;
        }
        if self.state.selection.text.is_none() {
            return self
                .run("Typing", Some(Merge::Typing), |editor| editor.edit_selected(true) && editor.insert_text(text));
        }
        if self.is_in_equation() {
            return self.type_in_equation(text);
        }
        let is_caret = self.state.selection.text.is_some_and(|text| text.is_caret());
        if !is_caret {
            self.merge = None;
        }
        self.edit_text("Typing", Some(Merge::Typing), |body, selection, typed| {
            let range = selection.to_range();
            let typed = typed.or_else(|| {
                // What replaces a selection looks like its first character.
                (!range.is_empty()).then(|| body.characters_in(range).first().map(|first| Arc::clone(&first.2)))?
            });
            let at = body.delete(range);
            Some(TextSelection::caret(body.insert(at, text, typed)))
        })
    }

    /// Goes into the text of the only selected shape or cell.
    pub fn edit_selected(&mut self, all: bool) -> bool {
        let selection = &self.state.selection;
        let Some(shape) = selection.single() else { return false };
        let cell = selection.cells.map(|cells| (cells.row, cells.column));
        let is_table = self.sheet().shape(shape).is_some_and(|shape| matches!(shape.content, ShapeContent::Table(_)));
        let cell = if is_table { cell.or(Some((0, 0))) } else { None };
        self.edit_shape(TextPlace { shape, cell }, all)
    }

    /// Begins another paragraph, or another line in it.
    pub fn insert_break(&mut self, is_line: bool) -> bool {
        self.merge = None;
        if self.is_in_equation() {
            return self.break_in_equation(is_line);
        }
        self.edit_text("Typing", Some(Merge::Typing), |body, selection, typed| {
            let at = body.delete(selection.to_range());
            let at = match is_line {
                true => body.insert(at, "\u{B}", typed),
                false => body.split(at),
            };
            Some(TextSelection::caret(at))
        })
    }

    /// Deletes the selection, or the character or the word at the caret.
    pub fn delete_text(&mut self, forward: bool, word: bool) -> bool {
        if self.is_in_equation() {
            return self.delete_in_equation(forward);
        }
        if !word && self.select_beside(forward) {
            return true;
        }
        let merge = if forward { Merge::DeletingForward } else { Merge::DeletingBack };
        let has_range = self.state.selection.text.is_some_and(|text| !text.is_caret());
        if has_range {
            self.merge = None;
        }
        // The bullets in SmartArt are those of its layout.
        let levels = self.resolved_paragraph().filter(|_| self.diagram_node().is_none());
        self.edit_text("Delete", (!has_range).then_some(merge), |body, selection, _| {
            let mut range = selection.to_range();
            if range.is_empty() {
                let at = selection.focus;
                let has_bullet = levels.as_ref().is_some_and(|properties| {
                    !matches!(properties.bullet, None | Some(ferroui_drawingml::text::Bullet::None))
                });
                if !forward && at.offset == 0 && has_bullet {
                    // The bullet goes first, and only then the paragraph joins the one before it.
                    body.change_paragraphs(range, super::lists::remove_bullet);
                    return Some(TextSelection::caret(at));
                }
                let other = if word { body.next_word(at, forward) } else { body.next_caret(at, forward) };
                range = TextRange::new(at, other);
                if range.is_empty() {
                    return None;
                }
            }
            Some(TextSelection::caret(body.delete(range)))
        })
    }

    /// The properties of the paragraph with the caret, with everything it inherits.
    fn resolved_paragraph(&self) -> Option<ParagraphProperties> {
        let (place, selection, _) = self.edited_text()?;
        let view = self.text_view(place)?;
        Some(view.layout()?.paragraphs.get(selection.focus.paragraph)?.properties.clone())
    }

    /// The texts that a command for text changes, with the range in each: the selection in the text
    /// that is edited, and else all text of the selected cells and shapes.
    pub(super) fn text_targets(&self) -> Vec<(TextPlace, TextRange)> {
        if let Some((place, selection, _)) = self.edited_text() {
            return vec![(place, selection.to_range())];
        }
        let sheet = self.sheet();
        let mut targets = Vec::new();
        let mut add = |place: TextPlace, body: Option<&Arc<TextBody>>| {
            targets.push((place, body.map_or_else(TextRange::default, |body| body.all())));
        };
        for id in &self.state.selection.shapes {
            let Some(shape) = sheet.shape(*id) else { continue };
            shape.visit(&mut |shape| match &shape.content {
                ShapeContent::Table(table) => {
                    for (row, cells) in table.rows.iter().enumerate() {
                        for (column, cell) in cells.cells.iter().enumerate() {
                            let is_selected =
                                self.state.selection.cells.is_none_or(|cells| cells.contains(row, column));
                            if is_selected && !cell.is_merged() {
                                add(TextPlace { shape: shape.id, cell: Some((row, column)) }, cell.text.as_ref());
                            }
                        }
                    }
                }
                ShapeContent::Shape => add(TextPlace { shape: shape.id, cell: None }, shape.text.as_ref()),
                _ => {}
            });
        }
        targets
    }

    /// The runs of a range with the properties they have in the end.
    fn resolved_runs(&self, place: TextPlace, range: TextRange) -> Vec<(TextRange, Arc<CharacterProperties>)> {
        let (Some(body), Some(view)) = (self.text_body(place), self.text_view(place)) else { return Vec::new() };
        let Some(layout) = view.layout() else { return Vec::new() };
        let mut result = Vec::new();
        for index in body.paragraphs_in(range) {
            let (Some(paragraph), Some(laid)) = (body.paragraphs.get(index), layout.paragraphs.get(index)) else {
                continue;
            };
            let from = if index == range.start.paragraph { range.start.offset } else { 0 };
            let to = if index == range.end.paragraph { range.end.offset } else { usize::MAX };
            let mut start = 0;
            for (run, resolved) in paragraph.runs.iter().zip(&laid.runs) {
                let end = start + run.len();
                let (one, two) = (start.max(from), end.min(to));
                // A caret is in the run before it.
                let is_at_caret = from == to && start < from.max(1) && from <= end;
                if one < two || is_at_caret {
                    let range = TextRange { start: TextPosition::new(index, one), end: TextPosition::new(index, two) };
                    result.push((range, Arc::clone(resolved)));
                }
                start = end;
            }
            if paragraph.runs.is_empty() {
                let mut own = paragraph.end.as_deref().cloned().unwrap_or_default();
                if let Some(level) = &laid.properties.characters {
                    own.inherit(level);
                }
                let at = TextPosition::new(index, 0);
                result.push((TextRange { start: at, end: at }, Arc::new(own)));
            }
        }
        result
    }

    /// A color as it is seen on the sheet that is edited, with the theme of the sheet.
    pub fn color_of(&self, color: &DrawingColor) -> Color {
        let context = self.state.document.context(&self.sheet());
        color.resolve(&context.theme_context().colors(None)).to_color()
    }

    /// The color of the selected text, when all of it has the same one.
    pub fn text_color(&self) -> Option<Color> {
        match self.text_format().characters.fill? {
            Fill::Solid(color) => Some(self.color_of(&color)),
            _ => None,
        }
    }

    /// How the text behind a place looks. At the end of a paragraph that is its last text.
    pub fn look_at(&self, place: TextPlace, position: TextPosition) -> Option<TextLook> {
        let body = self.text_body(place)?;
        let paragraph = position.paragraph;
        let length = body.paragraphs.get(paragraph)?.len();
        let all = TextRange { start: TextPosition::new(paragraph, 0), end: TextPosition::new(paragraph, length) };
        let runs = self.resolved_runs(place, all);
        let (range, characters) = runs.iter().find(|(range, _)| position < range.end).or(runs.last())?;
        let view = self.text_view(place)?;
        let fonts = &view.shape.context().theme.fonts;
        let font = characters.latin.as_ref().map_or("+mn-lt", |font| &*font.typeface);
        Some(TextLook {
            range: *range,
            characters: characters.completed(),
            paragraph: view.layout()?.paragraphs.get(paragraph)?.properties.clone(),
            font: fonts.resolve(font, None).unwrap_or(font).to_owned(),
        })
    }

    /// What the selected text has in common.
    pub fn text_format(&self) -> TextFormat {
        let mut format = TextFormat::default();
        let (mut characters, mut paragraph) = (None::<CharacterProperties>, None::<ParagraphProperties>);
        // A very long selection is judged by its first part.
        for (place, range) in self.text_targets().into_iter().take(400) {
            let Some(view) = self.text_view(place) else { continue };
            let Some(layout) = view.layout() else { continue };
            format.has_text = true;
            for (_, run) in self.resolved_runs(place, range) {
                let run = run.completed();
                match &mut characters {
                    Some(characters) => characters.keep_common(&run),
                    None => characters = Some(run),
                }
            }
            let Some(body) = self.text_body(place) else { continue };
            for index in body.paragraphs_in(range) {
                let Some(laid) = layout.paragraphs.get(index) else { continue };
                let mut own = ParagraphProperties { characters: None, ..laid.properties.clone() };
                own.level = Some(body.paragraphs[index].properties.level() as u8);
                own.alignment.get_or_insert(TextAlignment::Left);
                own.margin_start.get_or_insert(0);
                own.indent.get_or_insert(0);
                match &mut paragraph {
                    Some(paragraph) => paragraph.keep_common(&own),
                    None => paragraph = Some(own),
                }
            }
            match (place.cell, &view.shape.table, &view.shape.text) {
                (Some((row, column)), Some(_), _) => {
                    if let ShapeContent::Table(table) = &view.shape.shape.content {
                        let cell = table.cell(row, column).and_then(|cell| cell.properties.as_ref());
                        format.body = cell.map(|cell| cell.body()).unwrap_or_default();
                    }
                }
                (_, _, Some(text)) => format.body = text.properties.clone(),
                _ => {}
            }
        }
        format.characters = characters.unwrap_or_default();
        format.paragraph = paragraph.unwrap_or_default();
        if let Some(characters) = self.chart_characters() {
            format.has_text = true;
            format.characters = characters.completed();
            return format;
        }
        if let Some(equation) = self.equation_format(&self.equation_base()) {
            format.characters = equation.completed();
            if let Some(math) = self.equation().map(|(math, _)| math).filter(|math| math.is_display) {
                format.paragraph.alignment = Some(match math.justification {
                    Some(Justification::Left) => TextAlignment::Left,
                    Some(Justification::Right) => TextAlignment::Right,
                    _ => TextAlignment::Center,
                });
            }
            return format;
        }
        if let Some(typed) = &self.typed {
            format.characters.apply(typed);
        }
        format
    }

    /// Changes the characters of the selection. `change` gets what a run says itself, and what it
    /// looks like with everything it inherits. With only a caret, the word around it is changed, or
    /// the text that is typed next.
    pub fn change_characters(
        &mut self,
        name: &'static str,
        change: impl Fn(&mut CharacterProperties, &CharacterProperties),
    ) -> bool {
        if self.is_in_equation() {
            return self.format_equation(name, &self.equation_base(), &change);
        }
        if let Some(is_done) = self.change_chart_characters(name, &change) {
            return is_done;
        }
        if let Some((place, selection, body)) = self.edited_text().filter(|(_, selection, _)| selection.is_caret()) {
            let word = body.word_at(selection.focus);
            let is_inside = word.start < selection.focus && selection.focus < word.end;
            if !is_inside || body.text_in(word).trim().is_empty() {
                let range = selection.to_range();
                let own = match &self.typed {
                    Some(typed) => Arc::clone(typed),
                    None => body.paragraphs[selection.focus.paragraph].properties_at(selection.focus.offset),
                };
                let resolved = self.resolved_runs(place, range).pop().map_or_else(Arc::default, |(_, run)| run);
                let mut resolved = CharacterProperties::clone(&resolved);
                resolved.apply(&own);
                let mut typed = CharacterProperties::clone(&own);
                change(&mut typed, &resolved);
                self.typed = Some(Arc::new(typed));
                self.merge = None;
                if !body.paragraphs[selection.focus.paragraph].is_empty() {
                    return true;
                }
                // An empty paragraph keeps the look for when the caret comes back to it.
                let typed = self.typed.clone();
                let changed = self.edit_text(name, None, |body, selection, _| {
                    let paragraph = Arc::make_mut(&mut body.paragraphs[selection.focus.paragraph]);
                    paragraph.end.clone_from(&typed);
                    Some(selection)
                });
                self.typed = typed;
                return changed;
            }
            return self.run(name, None, |editor| editor.change_runs(place, word, &change));
        }
        let targets = self.text_targets();
        self.run(name, None, |editor| {
            let mut is_changed = false;
            for (place, range) in &targets {
                is_changed |= editor.change_runs(*place, *range, &change);
            }
            is_changed
        })
    }

    /// What the text of the paragraph with the caret has when it says nothing itself.
    fn equation_base(&self) -> CharacterProperties {
        let properties = self.resolved_paragraph().and_then(|properties| properties.characters);
        properties.map(|properties| CharacterProperties::clone(&properties)).unwrap_or_default()
    }

    fn change_runs(
        &mut self,
        place: TextPlace,
        range: TextRange,
        change: &impl Fn(&mut CharacterProperties, &CharacterProperties),
    ) -> bool {
        let runs = self.resolved_runs(place, range);
        let changed = self.change_body(place, |body| {
            for (range, resolved) in &runs {
                body.change_characters(*range, |own| change(own, resolved));
            }
            // The ends of paragraphs belong to what is changed when all of their text does.
            for index in body.paragraphs_in(range) {
                let paragraph = &body.paragraphs[index];
                let is_whole = (index > range.start.paragraph || range.start.offset == 0)
                    && (index < range.end.paragraph || range.end.offset >= paragraph.len());
                let resolved = runs.iter().rev().find(|(range, _)| range.start.paragraph == index);
                if let (true, Some((_, resolved))) = (is_whole && !paragraph.is_empty(), resolved) {
                    let paragraph = Arc::make_mut(&mut body.paragraphs[index]);
                    let mut end = paragraph.end.as_deref().cloned().unwrap_or_default();
                    change(&mut end, resolved);
                    paragraph.end = Some(Arc::new(end));
                }
            }
        });
        changed.is_some()
    }

    /// Gives the selected text what `properties` says.
    pub fn format_characters(&mut self, name: &'static str, properties: &CharacterProperties) -> bool {
        self.change_characters(name, |own, _| own.apply(properties))
    }

    pub fn toggle_bold(&mut self) -> bool {
        let bold = Some(self.text_format().characters.bold != Some(true));
        self.format_characters("Bold", &CharacterProperties { bold, ..Default::default() })
    }

    pub fn toggle_italic(&mut self) -> bool {
        let italic = Some(self.text_format().characters.italic != Some(true));
        self.format_characters("Italic", &CharacterProperties { italic, ..Default::default() })
    }

    pub fn toggle_underline(&mut self) -> bool {
        let is_plain = matches!(self.text_format().characters.underline, None | Some(UnderlineKind::None));
        let underline = Some(if is_plain { UnderlineKind::Single } else { UnderlineKind::None });
        self.format_characters("Underline", &CharacterProperties { underline, ..Default::default() })
    }

    pub fn toggle_strike(&mut self) -> bool {
        use ferroui_drawingml::text::StrikeKind;
        let is_plain = matches!(self.text_format().characters.strike, None | Some(StrikeKind::None));
        let strike = Some(if is_plain { StrikeKind::Single } else { StrikeKind::None });
        self.format_characters("Strikethrough", &CharacterProperties { strike, ..Default::default() })
    }

    /// Makes the text stand higher (`30_000`) or lower (`-25_000`), or brings it back to the line.
    pub fn toggle_baseline(&mut self, baseline: i32) -> bool {
        let is_set = self.text_format().characters.baseline.is_some_and(|own| own.signum() == baseline.signum());
        let baseline = Some(if is_set { 0 } else { baseline });
        self.format_characters("Baseline", &CharacterProperties { baseline, ..Default::default() })
    }

    /// The font of the headings or of the text of the theme, by the name a list of fonts has for it.
    pub fn theme_fonts(&self) -> [String; 2] {
        let laid = self.laid();
        let fonts = &laid.context.theme.fonts;
        [format!("{} (Headings)", fonts.major.latin), format!("{} (Body)", fonts.minor.latin)]
    }

    /// The font that the selected text has in common, as [`Editor::theme_fonts`] names it when it is
    /// one of the theme.
    pub fn font(&self) -> Option<String> {
        let font = self.text_format().characters.latin?;
        let [heading, body] = self.theme_fonts();
        Some(match &*font.typeface {
            "+mj-lt" => heading,
            "+mn-lt" => body,
            name => name.to_owned(),
        })
    }

    /// Gives the selected text a font. Those of [`Editor::theme_fonts`] change with the theme.
    pub fn set_font(&mut self, name: &str) -> bool {
        let [heading, body] = self.theme_fonts();
        let (latin, complex) = match name {
            _ if name == heading => ("+mj-lt", "+mj-cs"),
            _ if name == body => ("+mn-lt", "+mn-cs"),
            _ => (name, name),
        };
        let (latin, complex) = (Some(TextFont::new(latin)), Some(TextFont::new(complex)));
        self.format_characters("Font", &CharacterProperties { latin, complex, ..Default::default() })
    }

    /// Gives the selected text a size in points.
    pub fn set_font_size(&mut self, points: f64) -> bool {
        let size = Some((points.clamp(1.0, 4_000.0) * 100.0).round() as i32);
        self.format_characters("Font Size", &CharacterProperties { size, ..Default::default() })
    }

    /// The next larger or smaller size for every run.
    pub fn step_size(&mut self, larger: bool) -> bool {
        self.change_characters("Font Size", |own, resolved| {
            own.size = Some(next_size(resolved.size.unwrap_or(1_800), larger));
        })
    }

    /// Takes away everything the text says itself, but not its links.
    pub fn clear_format(&mut self) -> bool {
        self.change_characters("Clear Formatting", |own, _| {
            *own = CharacterProperties {
                language: own.language.clone(),
                click: own.click.clone(),
                hover: own.hover.clone(),
                ..CharacterProperties::default()
            };
        })
    }

    /// Changes the case of the letters of the selection, or of the word at the caret.
    pub fn change_case(&mut self, case: LetterCase) -> bool {
        if self.is_in_equation() {
            return false;
        }
        let targets = self.text_targets();
        let is_caret = self.state.selection.text.is_some_and(|text| text.is_caret());
        self.run("Change Case", None, |editor| {
            let mut is_changed = false;
            for (place, mut range) in targets {
                if is_caret {
                    let Some(body) = editor.text_body(place) else { continue };
                    range = body.word_at(range.start);
                }
                let changed = editor.change_body(place, |body| {
                    let mut starts_sentence = true;
                    body.map_characters(range, |before, character| {
                        let upper = || one(character.to_uppercase(), character);
                        let lower = || one(character.to_lowercase(), character);
                        let is_start = before.is_none_or(|before| !before.is_alphanumeric() && before != '\'');
                        let result = match case {
                            LetterCase::Upper => upper(),
                            LetterCase::Lower => lower(),
                            LetterCase::EachWord => {
                                if is_start {
                                    upper()
                                } else {
                                    lower()
                                }
                            }
                            LetterCase::Toggle => {
                                if character.is_lowercase() {
                                    upper()
                                } else {
                                    lower()
                                }
                            }
                            LetterCase::Sentence => {
                                starts_sentence |= before.is_none();
                                if starts_sentence {
                                    upper()
                                } else {
                                    lower()
                                }
                            }
                        };
                        match character {
                            '.' | '!' | '?' => starts_sentence = true,
                            _ if character.is_alphanumeric() => starts_sentence = false,
                            _ => {}
                        }
                        result
                    });
                });
                is_changed |= changed.is_some();
            }
            is_changed
        })
    }

    /// Changes the paragraphs of the selection. `change` gets what a paragraph says itself, and what
    /// it looks like with everything it inherits.
    pub fn change_paragraphs(
        &mut self,
        name: &'static str,
        change: impl Fn(&mut ParagraphProperties, &ParagraphProperties),
    ) -> bool {
        let targets = self.text_targets();
        self.run(name, None, |editor| {
            let mut is_changed = false;
            for (place, range) in &targets {
                let Some(view) = editor.text_view(*place) else { continue };
                let Some(layout) = view.layout() else { continue };
                let changed = editor.change_body(*place, |body| {
                    for index in body.paragraphs_in(*range) {
                        let Some(laid) = layout.paragraphs.get(index) else { continue };
                        let at = TextPosition::new(index, 0);
                        let mut resolved = laid.properties.clone();
                        // The size of a bullet follows the text and not the level.
                        if let Some(run) = laid.runs.first() {
                            resolved.characters = Some(Arc::clone(run));
                        }
                        body.change_paragraphs(TextRange { start: at, end: at }, |own| change(own, &resolved));
                    }
                });
                is_changed |= changed.is_some();
            }
            is_changed
        })
    }

    /// Gives the selected paragraphs what `properties` says.
    pub fn format_paragraphs(&mut self, name: &'static str, properties: &ParagraphProperties) -> bool {
        self.change_paragraphs(name, |own, _| own.apply(properties))
    }

    /// Aligns the selected paragraphs, or the equation with the caret that has lines for itself.
    pub fn align_text(&mut self, alignment: TextAlignment) -> bool {
        if self.is_equation_display() == Some(true) {
            return self.align_equation(match alignment {
                TextAlignment::Left => Justification::Left,
                TextAlignment::Right => Justification::Right,
                _ => Justification::CenterGroup,
            });
        }
        let alignment = Some(alignment);
        self.format_paragraphs("Align Text", &ParagraphProperties { alignment, ..Default::default() })
    }

    /// Changes how text stands in the selected shapes: its direction, its margins and its columns.
    /// For cells only what they can have is taken over.
    pub fn change_text_box(&mut self, name: &'static str, change: impl Fn(&mut BodyProperties)) -> bool {
        let mut places: Vec<TextPlace> = self.text_targets().into_iter().map(|(place, _)| place).collect();
        places.dedup();
        self.run(name, None, |editor| {
            for place in &places {
                match place.cell {
                    None => {
                        editor.change_body(*place, |body| change(Arc::make_mut(&mut body.properties)));
                    }
                    Some((row, column)) => {
                        editor.change_sheet(|sheet| {
                            sheet.change_shape(place.shape, |shape| {
                                let ShapeContent::Table(table) = &mut shape.content else { return };
                                let Some(cell) = Arc::make_mut(table).cell_mut(row, column) else { return };
                                let own = cell.properties_mut();
                                let mut body = BodyProperties {
                                    left: own.left,
                                    right: own.right,
                                    top: own.top,
                                    bottom: own.bottom,
                                    vertical: own.vertical,
                                    anchor: own.anchor,
                                    is_centered: own.is_centered,
                                    ..BodyProperties::default()
                                };
                                change(&mut body);
                                (own.left, own.right, own.top, own.bottom) =
                                    (body.left, body.right, body.top, body.bottom);
                                (own.vertical, own.anchor, own.is_centered) =
                                    (body.vertical, body.anchor, body.is_centered);
                            })
                        });
                    }
                }
            }
            let mut shapes: Vec<u32> = places.iter().map(|place| place.shape).collect();
            shapes.dedup();
            editor.fit(&shapes);
            !places.is_empty()
        })
    }

    /// Bends the selected texts into a form, or makes them straight.
    pub fn bend_text(&mut self, warp: Option<TextWarp>) -> bool {
        self.change_text_box("Transform Text", |body| {
            body.warp = Some(Arc::new(WarpReference::new(warp)));
            // The form fills the shape, so the shape does not follow the size of the text.
            if warp.is_some() {
                body.autofit = Some(Autofit::None);
            }
        })
    }

    pub fn anchor_text(&mut self, anchor: TextAnchor) -> bool {
        self.change_text_box("Align Text", |body| body.anchor = Some(anchor))
    }

    pub fn turn_text(&mut self, direction: VerticalText) -> bool {
        self.change_text_box("Text Direction", |body| body.vertical = Some(direction))
    }

    pub fn set_columns(&mut self, count: i32, spacing: i64) -> bool {
        self.change_text_box("Columns", |body| {
            (body.columns, body.column_spacing) = (Some(count.clamp(1, 16)), Some(spacing));
        })
    }

    pub fn set_autofit(&mut self, autofit: Autofit) -> bool {
        self.change_text_box("AutoFit", |body| body.autofit = Some(autofit))
    }

    /// Puts a field at the caret, such as `slidenum` or `datetime1`. `text` is seen where the field
    /// has no value; a date is saved with the one of today.
    pub fn insert_field(&mut self, kind: &str, text: &str) -> bool {
        self.leave_equation(true);
        self.merge = None;
        let id = crate::model::new_guid((self.now, self.version()));
        let today = self.now.and_then(|now| now.format(kind));
        let text = today.as_deref().unwrap_or(text);
        self.edit_text("Insert Field", None, |body, selection, typed| {
            let at = body.delete(selection.to_range());
            let properties = typed.unwrap_or_else(|| body.paragraphs[at.paragraph].properties_at(at.offset));
            let field = Field { id: id.as_str().into(), kind: Some(kind.into()), paragraph: None };
            let run = Run { content: RunContent::Field(Arc::new(field)), text: text.into(), properties };
            let paragraph = Paragraph { runs: vec![run], ..Paragraph::default() };
            Some(TextSelection::caret(body.insert_paragraphs(at, &[Arc::new(paragraph)])))
        })
    }
}

/// The only character of a mapping, or the one it was when the mapping has more.
fn one(mut mapped: impl Iterator<Item = char>, character: char) -> char {
    match (mapped.next(), mapped.next()) {
        (Some(mapped), None) => mapped,
        _ => character,
    }
}
