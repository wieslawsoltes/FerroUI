//! The text of a cell in the box it is typed in: places in it, its fonts, and the references that a
//! click writes into it.

use ferroui_base::media::{
    BaselineAlignment, FontFamily, FontStyle, FontWeight, IBrush, TextDecoration, TextDecorationCollection,
    TextDecorationLocation,
};
use ferroui_controls::documents::{CharacterFormat, DocumentSnapshot, InlineSnapshot, InlineSnapshotKind};
use ferroui_controls::RichEditBox;
use ferroui_document_text::TextContext;
use ferroui_spreadsheet_core::formula::tokens::{reference_of, tokens, TokenKind};
use ferroui_spreadsheet_core::formula::{Expression, Reference};
use ferroui_spreadsheet_core::style::{Font, FontPosition, Underline};
use ferroui_spreadsheet_core::{parse_formula, Color, Palette, TextRun};
use ferroui_spreadsheet_rendering::PIXELS_PER_POINT;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

/// The text of a box. A line that ends is one character, as in a cell.
pub(crate) fn text_of(text_box: &RichEditBox) -> String {
    let text = text_box.text();
    if text.contains(['\r', '\u{b}', '\u{2028}']) {
        text.replace(['\r', '\u{b}', '\u{2028}'], "\n")
    } else {
        text
    }
}

/// The byte of a text at a place that counts in the units of the box.
pub(super) fn to_byte(text: &str, place: usize) -> usize {
    let mut units = 0;
    for (at, character) in text.char_indices() {
        if units >= place {
            return at;
        }
        units += character.len_utf16();
    }
    text.len()
}

pub(super) fn to_units(text: &str, byte: usize) -> usize {
    text.char_indices().take_while(|(at, _)| *at < byte).map(|(_, character)| character.len_utf16()).sum()
}

/// What is different in a text: the range of the old one, and what is there in the new one. The
/// range is in bytes of the old text.
pub(super) fn difference<'a>(old: &str, new: &'a str) -> (Range<usize>, &'a str) {
    let same = |(one, other): &((usize, char), char)| one.1 == *other;
    let start =
        old.char_indices().zip(new.chars()).take_while(same).last().map_or(0, |((at, character), _)| at + character.len_utf8());
    let ending = old[start..].chars().rev().zip(new[start..].chars().rev()).take_while(|(one, other)| one == other);
    let end: usize = ending.map(|(character, _)| character.len_utf8()).sum();
    (start..old.len() - end, &new[start..new.len() - end])
}

/// Replaces a part of the text of a box, in bytes. What is there takes the format of what was.
pub(super) fn replace(text_box: &RichEditBox, text: &str, range: Range<usize>, with: &str) {
    let (start, end) = (to_units(text, range.start), to_units(text, range.end));
    if let Ok(range) = text_box.text_document().get_range(start, end) {
        // The only error is a place that is not in the text.
        let _ = range.set_text(with);
    }
}

/// The cells that a formula names, and where in its text it does.
pub(super) fn references(text: &str) -> Vec<(Range<usize>, Reference)> {
    let named = tokens(text).into_iter().filter(|token| token.kind == TokenKind::Reference);
    named.filter_map(|token| Some((token.range.clone(), reference_of(&text[token.range])?))).collect()
}

pub(super) fn text_of_reference(reference: Reference) -> String {
    Expression::Reference(reference).to_string()
}

/// Adds the parentheses that a formula leaves open at its end.
pub(super) fn closed(text: String) -> String {
    if !text.trim_start().starts_with('=') || parse_formula(&text).is_ok() {
        return text;
    }
    let mut open = Vec::new();
    for token in tokens(&text) {
        match token.kind {
            TokenKind::Open => open.push(if text[token.range].starts_with('{') { '}' } else { ')' }),
            TokenKind::Close => drop(open.pop()),
            _ => {}
        }
    }
    let completed = format!("{text}{}", open.into_iter().rev().collect::<String>());
    if parse_formula(&completed).is_ok() {
        completed
    } else {
        text
    }
}

/// How the fonts of a cell are in the box, and what of them the box does not know.
pub(super) struct Fonts {
    pub base: Font,
    /// From points to the units of the box.
    pub scale: f64,
    /// The colors of the cell that come from the theme, with what they are now.
    colors: Vec<(u32, Color)>,
}

/// The fonts that a text is drawn with: the one it names, and the one that stands in for it.
pub(super) fn family(context: &TextContext, font: &Font) -> FontFamily {
    let face = context.face(&font.name, if font.bold { 700 } else { 400 }, font.italic);
    let used = face.typeface.family_name();
    if used.eq_ignore_ascii_case(&font.name) {
        FontFamily::new(used)
    } else {
        FontFamily::new(&format!("{}, {used}", font.name))
    }
}

impl Fonts {
    pub fn new(base: Font, zoom: f64, palette: &Palette) -> Self {
        let mut fonts = Self { base, scale: PIXELS_PER_POINT * zoom, colors: Vec::new() };
        fonts.note(fonts.base.color, palette);
        fonts
    }

    fn note(&mut self, color: Color, palette: &Palette) {
        let shown = palette.resolve(color).unwrap_or(0xFF00_0000);
        if !self.colors.iter().any(|(known, _)| *known == shown) {
            self.colors.push((shown, color));
        }
    }

    fn format(&mut self, font: &Font, context: &TextContext, palette: &Palette) -> CharacterFormat {
        self.note(font.color, palette);
        let base = &self.base;
        let (is_super, is_sub) = (font.position == FontPosition::Superscript, font.position == FontPosition::Subscript);
        let own_decorations = || {
            let parts = [
                (font.underline != Underline::None, TextDecorationLocation::Underline),
                (font.strikethrough, TextDecorationLocation::Strikethrough),
            ];
            decorations(parts.into_iter().filter(|(is_on, _)| *is_on).map(|(_, location)| location))
        };
        CharacterFormat {
            font_family: (font.name != base.name).then(|| family(context, font)),
            font_size: (font.size != base.size).then_some(font.size.0 * self.scale),
            font_weight: (font.bold != base.bold).then_some(if font.bold { FontWeight::Bold } else { FontWeight::Normal }),
            font_style: (font.italic != base.italic).then_some(if font.italic { FontStyle::Italic } else { FontStyle::Normal }),
            foreground: (font.color != base.color).then(|| {
                let brush: Rc<dyn IBrush> = crate::util::brush(palette.resolve(font.color).unwrap_or(0xFF00_0000));
                Some(brush)
            }),
            text_decorations: (font.underline != base.underline || font.strikethrough != base.strikethrough)
                .then(|| Some(own_decorations())),
            baseline_alignment: (is_super || is_sub).then_some(if is_super {
                BaselineAlignment::Superscript
            } else {
                BaselineAlignment::Subscript
            }),
            ..CharacterFormat::default()
        }
    }

    /// Gives the parts of the text in the box their fonts.
    pub fn apply(&mut self, text_box: &RichEditBox, text: &str, runs: &[TextRun], context: &TextContext, palette: &Palette) {
        let (mut at, mut start) = (0, 0);
        for run in runs {
            let end = (at + run.length as usize).min(text.len());
            let Some(part) = text.get(at..end) else {
                return;
            };
            let length: usize = part.chars().map(char::len_utf16).sum();
            if let Some(font) = &run.font {
                let format = self.format(font, context, palette);
                if let Ok(range) = text_box.text_document().get_range(start, start + length) {
                    let _ = range.set_character_format(&format);
                }
            }
            (at, start) = (end, start + length);
        }
    }

    /// The font that a format of the box means.
    fn font_of(&self, format: &CharacterFormat) -> Font {
        let mut font = self.base.clone();
        if let Some(name) = format.font_family.as_ref().and_then(|family| family.family_names().iter().next().map(str::to_owned))
        {
            if !name.starts_with('$') {
                font.name = name.as_str().into();
            }
        }
        if let Some(size) = format.font_size {
            font.size = ((size / self.scale * 20.0).round() / 20.0).into();
        }
        if let Some(weight) = format.font_weight {
            font.bold = weight.value() >= 600;
        }
        if let Some(style) = format.font_style {
            font.italic = style != FontStyle::Normal;
        }
        if let Some(decorations) = &format.text_decorations {
            let has = |location| {
                decorations
                    .as_ref()
                    .is_some_and(|list| list.list().snapshot().iter().any(|decoration| decoration.location() == location))
            };
            font.strikethrough = has(TextDecorationLocation::Strikethrough);
            match has(TextDecorationLocation::Underline) {
                false => font.underline = Underline::None,
                true if font.underline == Underline::None => font.underline = Underline::Single,
                true => {}
            }
        }
        if let Some(Some(brush)) = &format.foreground {
            if let Some(brush) = brush.as_solid_color_brush() {
                let shown = brush.color().to_uint32();
                let known = self.colors.iter().find(|(known, _)| *known == shown);
                font.color = known.map_or(Color::Argb(shown), |(_, color)| *color);
            }
        }
        match format.baseline_alignment {
            Some(BaselineAlignment::Superscript) => font.position = FontPosition::Superscript,
            Some(BaselineAlignment::Subscript) => font.position = FontPosition::Subscript,
            Some(_) => font.position = FontPosition::Baseline,
            None => {}
        }
        font
    }

    /// The runs of the text in the box; `None` where all of it has the font of the cell.
    pub fn runs(&self, document: &DocumentSnapshot) -> Option<Arc<[TextRun]>> {
        let mut runs: Vec<TextRun> = Vec::new();
        let mut push = |length: usize, font: Option<Font>| {
            if length == 0 {
                return;
            }
            let length = u32::try_from(length).unwrap_or(u32::MAX);
            match runs.last_mut() {
                Some(last) if last.font.as_deref() == font.as_ref() => last.length += length,
                _ => runs.push(TextRun { length, font: font.map(Arc::new) }),
            }
        };
        for (index, paragraph) in document.paragraphs.iter().enumerate() {
            if index > 0 {
                push(1, None);
            }
            self.visit(&paragraph.inlines, &CharacterFormat::default(), &mut push);
        }
        runs.iter().any(|run| run.font.is_some()).then(|| runs.into())
    }

    fn visit(&self, inlines: &[InlineSnapshot], outer: &CharacterFormat, push: &mut impl FnMut(usize, Option<Font>)) {
        for inline in inlines {
            let mut format = merged(outer, &inline.format);
            let inner = match &inline.kind {
                InlineSnapshotKind::Run(text) => {
                    let font = self.font_of(&format);
                    push(text.len(), (font != self.base).then_some(font));
                    continue;
                }
                InlineSnapshotKind::Span(inner) | InlineSnapshotKind::Hyperlink { inlines: inner, .. } => inner,
                InlineSnapshotKind::Bold(inner) => {
                    format.font_weight = Some(FontWeight::Bold);
                    inner
                }
                InlineSnapshotKind::Italic(inner) => {
                    format.font_style = Some(FontStyle::Italic);
                    inner
                }
                InlineSnapshotKind::Underline(inner) => {
                    format.text_decorations = Some(Some(decorations([TextDecorationLocation::Underline])));
                    inner
                }
                InlineSnapshotKind::LineBreak => {
                    push(1, None);
                    continue;
                }
                _ => continue,
            };
            self.visit(inner, &format, push);
        }
    }
}

pub(super) fn decorations(locations: impl IntoIterator<Item = TextDecorationLocation>) -> TextDecorationCollection {
    TextDecorationCollection::from_items(locations.into_iter().map(|location| {
        let decoration = TextDecoration::new();
        decoration.set_location(location);
        decoration
    }))
}

fn merged(outer: &CharacterFormat, inner: &CharacterFormat) -> CharacterFormat {
    CharacterFormat {
        font_family: inner.font_family.clone().or_else(|| outer.font_family.clone()),
        font_size: inner.font_size.or(outer.font_size),
        font_weight: inner.font_weight.or(outer.font_weight),
        font_style: inner.font_style.or(outer.font_style),
        foreground: inner.foreground.clone().or_else(|| outer.foreground.clone()),
        text_decorations: inner.text_decorations.clone().or_else(|| outer.text_decorations.clone()),
        baseline_alignment: inner.baseline_alignment.or(outer.baseline_alignment),
        ..CharacterFormat::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_count_in_units_of_the_box() {
        let text = "a😀é=";
        assert_eq!([0, 1, 3, 4, 5].map(|place| to_byte(text, place)), [0, 1, 5, 7, 8]);
        assert_eq!([0, 1, 5, 7, 8].map(|byte| to_units(text, byte)), [0, 1, 3, 4, 5]);
    }

    #[test]
    fn a_difference_is_as_short_as_it_can_be() {
        assert_eq!(difference("=A1+B2", "=A1+C1+B2"), (4..4, "C1+"));
        assert_eq!(difference("abc", "abc"), (3..3, ""));
        assert_eq!(difference("aaa", "aa"), (2..3, ""));
        assert_eq!(difference("", "x"), (0..0, "x"));
        assert_eq!(difference("é1", "è1"), (0..2, "è"));
    }

    #[test]
    fn open_parentheses_are_closed() {
        let close = |text: &str| closed(text.to_owned());
        assert_eq!(close("=SUM(A1:A3"), "=SUM(A1:A3)");
        assert_eq!(close("=SUM((A1+1)*IF(A1,2,3"), "=SUM((A1+1)*IF(A1,2,3))");
        assert_eq!(close("=1+"), "=1+");
        assert_eq!(close("(a"), "(a");
    }
}
