//! The formatting of characters, and the characters.

use super::{FontKey, Writer};
use crate::chars;
use crate::content::{Revision, RevisionKind};
use crate::props::*;
use crate::rtf::codepage::western_byte;
use crate::rtf::words::{self, word_of};
use std::fmt::Write;
use std::rc::Rc;
use std::sync::Arc;

/// Adds a word with a number.
pub(super) fn word(out: &mut String, name: &str, number: i32) {
    // Writing into a text does not fail.
    let _ = write!(out, "\\{name}{number}");
}

/// Adds a word without one.
pub(super) fn flag(out: &mut String, name: &str) {
    out.push('\\');
    out.push_str(name);
}

/// The words for the formatting of text.
#[derive(Debug, Default)]
pub(super) struct CharWords {
    pub words: String,
    /// The fonts of ASCII, of the rest of western text and of East Asian text, where the text
    /// has to name them.
    fonts: Option<[i32; 3]>,
    /// Ambiguous characters are East Asian ones.
    is_east_asian: bool,
    pub fit: Option<FitText>,
}

impl Writer<'_> {
    /// The words for effective properties, which the resolver keeps at their address. `base` are
    /// those of the style alone.
    pub(super) fn char_words(
        &mut self,
        props: &Arc<RunProps>,
        base: &Arc<RunProps>,
    ) -> Rc<CharWords> {
        let key = (Arc::as_ptr(props) as usize, Arc::as_ptr(base) as usize);
        if let Some(known) = self.chars.get(&key) {
            return known.clone();
        }
        let words = Rc::new(self.all_chars(props, base));
        self.chars.insert(key, words.clone());
        words
    }

    /// The words for all there is to say about text. What is off is stated only where the style
    /// turns it on: programs differ in whether its name is enough for that.
    pub(super) fn all_chars(&mut self, props: &RunProps, base: &RunProps) -> CharWords {
        let usual = RunProps::usual();
        let mut all = usual.clone();
        all.apply(props);
        let size = all.size.unwrap_or(20);
        let size_complex = all.size_complex.unwrap_or(20);
        let mut base_all = usual.clone();
        base_all.apply(base);
        let mut stated = all.without(&usual);
        // What is as usual, but not in the style.
        let mut others = all.clone();
        others.clear(&base_all.without(&usual));
        all.clear(&others);
        stated.apply(&all);
        stated.size = Some(size);
        stated.size_complex = Some(size_complex);
        for font in [
            &mut stated.font_ascii,
            &mut stated.font_high_ansi,
            &mut stated.font_east_asia,
            &mut stated.font_complex,
        ] {
            font.get_or_insert_with(|| FontRef::Name("Times New Roman".into()));
        }
        stated.change.clone_from(&props.change);
        self.make_chars(&stated)
    }

    /// The words for what properties state.
    pub(super) fn make_chars(&mut self, props: &RunProps) -> CharWords {
        let mut out = String::new();
        if let Some(number) = props
            .style
            .as_ref()
            .and_then(|style| self.char_style(style))
        {
            word(&mut out, "cs", number);
        }
        // Before the other words, because a space behind a group is text.
        if let Some(change) = &props.change {
            let (author, date) = self.author(&change.author);
            word(&mut out, "crauth", author);
            word(&mut out, "crdate", date);
            let old = self.make_chars(&change.old);
            out.push_str("{\\*\\oldcprops ");
            out.push_str(&old.words);
            out.push('}');
        }
        let is_complex = props.right_to_left == Some(true) || props.complex == Some(true);
        let on = |out: &mut String, value: Option<bool>, name: &str| match value {
            Some(true) => flag(out, name),
            Some(false) => word(out, name, 0),
            _ => {}
        };
        let [ascii, high, east, complex] = [
            &props.font_ascii,
            &props.font_high_ansi,
            &props.font_east_asia,
            &props.font_complex,
        ]
        .map(|font| font.as_ref().map(|font| self.font(font)));
        let languages = [
            &props.language,
            &props.language_east_asia,
            &props.language_complex,
        ]
        .map(|name| name.as_deref().and_then(words::language_number));
        let mut fonts = None;
        if is_complex {
            // The properties that do not count for the text come first.
            let latin = if props.right_to_left == Some(true) {
                "ltrch"
            } else {
                "rtlch"
            };
            flag(&mut out, latin);
            out.push_str("\\fcs0 ");
            if let Some(font) = ascii {
                word(&mut out, "af", font);
            }
            if let Some(size) = props.size {
                word(&mut out, "afs", size);
            }
            on(&mut out, props.bold, "ab");
            on(&mut out, props.italic, "ai");
            if let Some(language) = languages[0] {
                word(&mut out, "alang", language);
            }
            let own = if props.right_to_left == Some(true) {
                "rtlch"
            } else {
                "ltrch"
            };
            out.push(' ');
            flag(&mut out, own);
            out.push_str("\\fcs1 ");
            on(&mut out, props.bold_complex, "b");
            on(&mut out, props.italic_complex, "i");
            if let Some(font) = complex {
                word(&mut out, "f", font);
            }
            if let Some(size) = props.size_complex {
                word(&mut out, "fs", size);
            }
            if let Some(language) = languages[2] {
                word(&mut out, "lang", language);
            }
        } else {
            out.push_str("\\rtlch\\fcs1 ");
            if let Some(font) = complex {
                word(&mut out, "af", font);
            }
            if let Some(size) = props.size_complex {
                word(&mut out, "afs", size);
            }
            on(&mut out, props.bold_complex, "ab");
            on(&mut out, props.italic_complex, "ai");
            if let Some(language) = languages[2] {
                word(&mut out, "alang", language);
            }
            out.push_str(" \\ltrch\\fcs0 ");
            on(&mut out, props.bold, "b");
            on(&mut out, props.italic, "i");
            match (ascii, high, east) {
                (Some(ascii), Some(high), Some(east)) if ascii == high && high == east => {
                    word(&mut out, "f", ascii);
                }
                (Some(ascii), Some(high), Some(east)) => {
                    fonts = Some([ascii, high, east]);
                    fonts_for(&mut out, [ascii, high, east], 0);
                }
                _ => {
                    if let Some(font) = east {
                        word(&mut out, "dbch\\af", font);
                    }
                    if let Some(font) = high.filter(|_| high != ascii) {
                        word(&mut out, "hich\\af", font);
                    }
                    if let Some(font) = ascii {
                        word(&mut out, "loch\\f", font);
                    }
                }
            }
            if let Some(size) = props.size {
                word(&mut out, "fs", size);
            }
            if let Some(language) = languages[0] {
                word(&mut out, "lang", language);
                word(&mut out, "langnp", language);
            }
        }
        if let Some(language) = languages[1] {
            word(&mut out, "langfe", language);
            word(&mut out, "langfenp", language);
        }
        for (value, name) in [
            (props.caps, "caps"),
            (props.small_caps, "scaps"),
            (props.strike, "strike"),
            (props.outline, "outl"),
            (props.shadow, "shad"),
            (props.emboss, "embo"),
            (props.imprint, "impr"),
            (props.vanish, "v"),
            (props.web_hidden, "webhidden"),
            (props.special_vanish, "spv"),
        ] {
            on(&mut out, value, name);
        }
        match props.double_strike {
            Some(true) => word(&mut out, "striked", 1),
            Some(false) => word(&mut out, "striked", 0),
            _ => {}
        }
        if props.no_proof == Some(true) {
            flag(&mut out, "noproof");
        }
        if props.snap_to_grid == Some(false) {
            word(&mut out, "cgrid", 0);
        }
        if let Some(color) = &props.color {
            let color = self.color(color);
            word(&mut out, "cf", color);
        }
        if let Some(spacing) = props.spacing {
            word(&mut out, "expnd", spacing / 5);
            word(&mut out, "expndtw", spacing);
        }
        for (value, name) in [(props.scale, "charscalex"), (props.kern, "kerning")] {
            if let Some(value) = value {
                word(&mut out, name, value);
            }
        }
        match props.position {
            Some(position) if position < 0 => word(&mut out, "dn", -position),
            Some(position) => word(&mut out, "up", position),
            None => {}
        }
        match props.vertical {
            Some(VerticalPosition::Superscript) => flag(&mut out, "super"),
            Some(VerticalPosition::Subscript) => flag(&mut out, "sub"),
            Some(VerticalPosition::Baseline) => flag(&mut out, "nosupersub"),
            None => {}
        }
        if let Some(highlight) = props.highlight {
            let index = Highlight::ALL.iter().position(|known| *known == highlight);
            word(&mut out, "highlight", index.unwrap_or(0) as i32);
        }
        if let Some(underline) = props.underline {
            if let Some(name) = word_of(words::UNDERLINES, underline.kind) {
                flag(&mut out, name);
            }
            if let Some(color) = underline.color {
                let color = self.color(&color);
                word(&mut out, "ulc", color);
            }
        }
        let emphasis = props.emphasis.and_then(|own| word_of(words::EMPHASES, own));
        if let Some(emphasis) = emphasis {
            flag(&mut out, emphasis);
        }
        if let Some(border) = &props.border {
            if border.is_visible() {
                flag(&mut out, "chbrdr");
                self.border(&mut out, border);
            }
        }
        if let Some(shading) = &props.shading {
            self.shading(&mut out, shading, &SHADED_TEXT);
        }
        if let Some(effect) = props.effect.as_deref().filter(|effect| *effect != "none") {
            let effects = [
                "lights",
                "blinkBackground",
                "sparkle",
                "antsBlack",
                "antsRed",
                "shimmer",
            ];
            if let Some(index) = effects.iter().position(|known| *known == effect) {
                word(&mut out, "animtext", index as i32 + 1);
            }
        }
        if let Some(layout) = &props.east_asian_layout {
            if layout.combine {
                let brackets = ["none", "round", "square", "angle", "curly"];
                let own = layout.combine_brackets.as_deref().unwrap_or("none");
                let index = brackets.iter().position(|known| *known == own);
                word(&mut out, "twoinone", index.unwrap_or(0) as i32);
            } else if layout.vertical {
                word(&mut out, "horzvert", i32::from(layout.vertical_compress));
            }
        }
        CharWords {
            words: out,
            fonts,
            is_east_asian: props.font_hint == Some(FontHint::EastAsia),
            fit: props.fit_text,
        }
    }

    /// The number of a font in the table.
    pub(super) fn font(&mut self, font: &FontRef) -> i32 {
        let key = match font {
            FontRef::Theme(font) if self.has_theme => FontKey::Theme(*font),
            font => {
                let name = self.resolver.font(font);
                FontKey::Name(if name.is_empty() {
                    "Times New Roman".into()
                } else {
                    name
                })
            }
        };
        self.fonts.number(key)
    }

    /// The number of a colour in the table.
    pub(super) fn color(&mut self, color: &Color) -> i32 {
        let color = match color {
            Color::Auto => return 0,
            Color::Theme {
                color: own,
                tint,
                shade,
                ..
            } if self.has_theme && *own != ThemeColor::None => Color::Theme {
                color: *own,
                tint: *tint,
                shade: *shade,
                rgb: self.resolver.rgb(color).unwrap_or_default(),
            },
            color => Color::Rgb(self.resolver.rgb(color).unwrap_or_default()),
        };
        self.colors.number(color)
    }

    /// A shading, unless it shows nothing.
    pub(super) fn shading(&mut self, out: &mut String, shading: &Shading, names: &Shaded) {
        let density = shading.pattern.density();
        if density == 0 && shading.fill == Color::Auto {
            return;
        }
        match word_of(words::PATTERNS, shading.pattern) {
            Some(pattern) => {
                flag(out, names.pattern);
                out.push_str(pattern);
            }
            None => word(out, names.share, density as i32 * 10),
        }
        if density > 0 && shading.color != Color::Auto {
            let color = self.color(&shading.color);
            word(out, names.color, color);
        }
        if shading.fill != Color::Auto {
            let color = self.color(&shading.fill);
            word(out, names.fill, color);
        }
    }

    /// The line of a border behind the word for its side.
    pub(super) fn border(&mut self, out: &mut String, border: &Border) {
        let art = border.art.as_deref().and_then(words::border_art_number);
        if let Some(art) = art {
            word(out, "brdrart", art);
            // Points of a picture become twentieths.
            word(out, "brdrw", i32::from(border.size) * 20);
        } else {
            let name = word_of(words::BORDERS, border.kind).unwrap_or("brdrs");
            flag(out, name);
            if !border.is_visible() {
                return;
            }
            word(out, "brdrw", (i32::from(border.size) * 5 + 1) / 2);
        }
        if border.shadow {
            flag(out, "brdrsh");
        }
        if border.frame {
            flag(out, "brdrframe");
        }
        if border.space > 0 {
            word(out, "brsp", i32::from(border.space) * 20);
        }
        if border.color != Color::Auto {
            let color = self.color(&border.color);
            word(out, "brdrcf", color);
        }
    }

    /// The words for what is not accepted yet.
    pub(super) fn revisions<'r>(
        &mut self,
        out: &mut String,
        revisions: impl Iterator<Item = &'r Revision>,
    ) {
        for revision in revisions {
            let (author, date) = self.author(&revision.author);
            let mut mark = |names: [&str; 3]| {
                flag(out, names[0]);
                word(out, names[1], author);
                word(out, names[2], date);
            };
            let inserted = ["revised", "revauth", "revdttm"];
            let deleted = ["deleted", "revauthdel", "revdttmdel"];
            match revision.kind {
                RevisionKind::Inserted => mark(inserted),
                RevisionKind::Deleted => mark(deleted),
                // Programs that do not know moves take them for these.
                RevisionKind::MovedFrom => {
                    mark(deleted);
                    mark(["mvf", "mvauth", "mvdate"]);
                }
                RevisionKind::MovedTo => {
                    mark(inserted);
                    mark(["mvt", "mvauth", "mvdate"]);
                }
            }
        }
    }

    /// The numbers of an author and a date.
    pub(super) fn author(&mut self, author: &Author) -> (i32, i32) {
        let date = author
            .date
            .as_deref()
            .and_then(crate::rtf::read::pack_date)
            .unwrap_or(0);
        let index = self.authors.iter().position(|known| *known == author.name);
        let index = index.unwrap_or_else(|| {
            self.authors.push(author.name.clone());
            self.authors.len() - 1
        });
        (index as i32, date)
    }
}

/// The names of the words for a shading.
pub(super) struct Shaded {
    pattern: &'static str,
    share: &'static str,
    color: &'static str,
    fill: &'static str,
}

const SHADED_TEXT: Shaded = Shaded {
    pattern: "chbg",
    share: "chshdng",
    color: "chcfpat",
    fill: "chcbpat",
};
pub(super) const SHADED_PARAGRAPH: Shaded = Shaded {
    pattern: "bg",
    share: "shading",
    color: "cfpat",
    fill: "cbpat",
};
pub(super) const SHADED_CELL: Shaded = Shaded {
    pattern: "clbg",
    share: "clshdng",
    color: "clcfpat",
    fill: "clcbpat",
};
pub(super) const SHADED_ROW: Shaded = Shaded {
    pattern: "trbg",
    share: "trshdng",
    color: "trcfpat",
    fill: "trcbpat",
};

/// Names the fonts so that the text that comes is in the one of a script.
fn fonts_for(out: &mut String, fonts: [i32; 3], script: usize) {
    let names = ["loch", "hich", "dbch"];
    for other in (0..3).filter(|other| *other != script) {
        flag(out, names[other]);
        word(out, "af", fonts[other]);
    }
    flag(out, names[script]);
    word(out, "f", fonts[script]);
}

/// The script whose font counts for a character; nothing for one that goes with its neighbours.
fn script_of(unit: u16, is_east_asian: bool) -> Option<usize> {
    Some(match unit {
        0..0x80 => 0,
        0x1100..0x1200 | 0x2E80..0xA4D0 | 0xA960..0xA980 | 0xAC00..0xD800 => 2,
        // The upper halves of characters in planes with Chinese ones, and the lower halves.
        0xD840..0xD8C0 | 0xF900..0xFB00 | 0xFE30..0xFE50 | 0xFF00..0xFFF0 => 2,
        0xDC00..0xE000 => return None,
        0xA1..0x3000 if is_east_asian => 2,
        _ => 1,
    })
}

/// Adds text, in the fonts of its scripts.
pub(super) fn text(out: &mut String, units: &[u16], words: &CharWords) {
    let Some(fonts) = words.fonts else {
        for unit in units {
            character(out, *unit);
        }
        return;
    };
    let mut current = 0;
    for unit in units {
        if let Some(script) = script_of(*unit, words.is_east_asian) {
            if script != current && fonts[script] != fonts[current] {
                fonts_for(out, fonts, script);
                out.push(' ');
                current = script;
            }
        }
        character(out, *unit);
    }
}

/// Adds the characters of names and of other text without formatting.
pub(super) fn plain_text(out: &mut String, text: &str) {
    for unit in text.encode_utf16() {
        character(out, unit);
    }
}

fn character(out: &mut String, unit: u16) {
    match unit {
        0x5C | 0x7B | 0x7D => {
            out.push('\\');
            out.push(unit as u8 as char);
        }
        0x20..0x7F => out.push(unit as u8 as char),
        chars::TAB => out.push_str("\\tab "),
        chars::LINE_BREAK | chars::RETURN => out.push_str("\\line "),
        chars::PAGE_BREAK => out.push_str("\\page "),
        chars::COLUMN_BREAK => out.push_str("\\column "),
        chars::NO_BREAK_HYPHEN => out.push_str("\\_"),
        chars::SOFT_HYPHEN => out.push_str("\\-"),
        0xA0 => out.push_str("\\~"),
        0..0x20 => {}
        unit => {
            let _ = write!(out, "\\u{}", unit as i16);
            match western_byte(unit) {
                Some(byte) => {
                    let _ = write!(out, "\\'{byte:02x}");
                }
                None => out.push('?'),
            }
        }
    }
}
