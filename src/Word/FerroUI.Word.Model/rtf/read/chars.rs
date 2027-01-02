//! The formatting of characters.

use super::{Reader, State};
use crate::content::*;
use crate::props::*;
use crate::rtf::words::{self, value_of};
use crate::Str;
use std::sync::Arc;

/// The font that counts for a byte: the one of Latin text, of the rest of western text, of East
/// Asian text, or of text in complex scripts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Script {
    #[default]
    Low,
    High,
    Double,
    Complex,
}

/// The formatting of text at a place in the file.
#[derive(Clone, Debug, Default)]
pub(super) struct Chars {
    pub props: RunProps,
    /// The numbers of the fonts by [`Script`].
    pub fonts: [Option<i32>; 4],
    /// The script of the text, and the one of the font that is named next.
    script: Script,
    naming: Option<Script>,
    /// Whether the font of other western characters was named for itself.
    high_is_named: bool,
    /// Whether the text and its properties are those of complex scripts. Nothing says so where a
    /// file does not use the words for it: then the associated properties are.
    complex: Option<bool>,
    pub right_to_left: bool,
    pub revisions: [Option<Change>; 4],
    /// Who changed the formatting, and the formatting before.
    change: Option<Change>,
    old: Option<Arc<RunProps>>,
}

/// The number of an author and a date.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) struct Change {
    pub author: i32,
    pub date: i32,
}

const KINDS: [RevisionKind; 4] = [
    RevisionKind::Inserted,
    RevisionKind::Deleted,
    RevisionKind::MovedFrom,
    RevisionKind::MovedTo,
];

/// What a group is taken from: its link, its changes.
pub(super) type WrapKey = (Option<Arc<Hyperlink>>, [Option<Change>; 4]);

impl Reader {
    /// The formatting, to be changed. What was read so far gets the old one.
    fn chars(&mut self) -> &mut Chars {
        self.settle();
        Arc::make_mut(&mut self.state.chars)
    }

    /// The formatting text has where nothing is said.
    pub(super) fn plain(&self) -> Chars {
        let font = |number: Option<i32>| Some(self.fonts.get(&number?)?.face.clone());
        let fonts = self.default_fonts.map(|own| own.or(self.default_font));
        Chars {
            props: RunProps {
                font_ascii: font(fonts[0]),
                font_high_ansi: font(fonts[1]),
                font_east_asia: font(fonts[2]),
                font_complex: font(self.default_fonts[3]),
                size: Some(24),
                language: self.default_language.and_then(language),
                ..RunProps::default()
            },
            fonts,
            ..Chars::default()
        }
    }

    pub(super) fn chars_word(&mut self, word: &str, value: Option<i32>) -> bool {
        let on = value != Some(0);
        let number = value.unwrap_or(0);
        macro_rules! switch {
            ($field:ident, $complex:ident) => {{
                let chars = self.chars();
                if chars.complex == Some(true) {
                    chars.props.$complex = Some(on);
                } else {
                    chars.props.$field = Some(on);
                }
            }};
        }
        macro_rules! associated {
            ($field:ident, $complex:ident, $value:expr) => {{
                let chars = self.chars();
                if chars.complex == Some(false) {
                    chars.props.$field = Some($value);
                } else {
                    chars.props.$complex = Some($value);
                }
            }};
        }
        match word {
            "plain" => {
                self.settle();
                self.state.chars = Arc::new(self.plain());
            }
            "insrsid" | "charrsid" | "delrsid" | "cgrid" => {
                if word == "cgrid" {
                    self.chars().props.snap_to_grid = (!on).then_some(false);
                }
            }
            "f" => self.font(number, false),
            "af" => self.font(number, true),
            "fs" => {
                let chars = self.chars();
                let size = number.clamp(2, 3276);
                if chars.complex == Some(true) {
                    chars.props.size_complex = Some(size);
                } else {
                    chars.props.size = Some(size);
                }
            }
            "afs" => associated!(size, size_complex, number.clamp(2, 3276)),
            "b" => switch!(bold, bold_complex),
            "ab" => associated!(bold, bold_complex, on),
            "i" => switch!(italic, italic_complex),
            "ai" => associated!(italic, italic_complex, on),
            "rtlch" | "ltrch" => {
                let chars = self.chars();
                chars.right_to_left = word == "rtlch";
                chars.complex = Some(chars.right_to_left);
                (chars.naming, chars.script) = (None, Script::Low);
            }
            "fcs" => self.chars().complex = Some(number == 1),
            "loch" => self.script(Script::Low),
            "hich" => self.script(Script::High),
            "dbch" => self.script(Script::Double),
            "lang" | "langnp" => {
                if number == 1024 {
                    self.chars().props.no_proof = Some(true);
                } else {
                    let language = language(number);
                    let chars = self.chars();
                    if chars.complex == Some(true) {
                        chars.props.language_complex = language;
                    } else {
                        chars.props.language = language;
                    }
                }
            }
            "langfe" | "langfenp" => {
                if number != 1024 {
                    self.chars().props.language_east_asia = language(number);
                }
            }
            "alang" => {
                let language = language(number);
                let chars = self.chars();
                if chars.complex == Some(false) {
                    chars.props.language = language;
                } else {
                    chars.props.language_complex = language;
                }
            }
            "noproof" => self.chars().props.no_proof = Some(on),
            "cf" => {
                let color = self.color(number);
                self.chars().props.color = color;
            }
            "cb" | "chcbpat" => {
                let color = self.color(number);
                self.chars().shading().fill = color.unwrap_or_default();
            }
            "chcfpat" => {
                let color = self.color(number);
                self.chars().shading().color = color.unwrap_or_default();
            }
            "chshdng" => self.chars().shading().pattern = words::pattern_of(number),
            "highlight" => {
                let color = self.color(number);
                let (highlight, fill) = super::highlight(number, color);
                let chars = self.chars();
                chars.props.highlight = highlight;
                if let Some(fill) = fill {
                    chars.shading().fill = fill;
                }
            }
            "cs" => {
                let style = self.style_id(super::header::CHARACTER, number);
                self.chars().props.style = style;
            }
            "super" | "sub" | "nosupersub" => {
                let position = match word {
                    "super" if on => VerticalPosition::Superscript,
                    "sub" if on => VerticalPosition::Subscript,
                    _ => VerticalPosition::Baseline,
                };
                self.chars().props.vertical = Some(position);
            }
            "up" => self.chars().props.position = Some(value.unwrap_or(6).clamp(-3168, 3168)),
            "dn" => self.chars().props.position = Some(-value.unwrap_or(6).clamp(-3168, 3168)),
            "strike" => self.chars().props.strike = Some(on),
            "striked" => self.chars().props.double_strike = Some(on),
            "caps" => self.chars().props.caps = Some(on),
            "scaps" => self.chars().props.small_caps = Some(on),
            "outl" => self.chars().props.outline = Some(on),
            "shad" => self.chars().props.shadow = Some(on),
            "embo" => self.chars().props.emboss = Some(on),
            "impr" => self.chars().props.imprint = Some(on),
            "v" => self.chars().props.vanish = Some(on),
            "webhidden" => self.chars().props.web_hidden = Some(on),
            "spv" => self.chars().props.special_vanish = Some(on),
            "expnd" => self.chars().props.spacing = Some(number.clamp(-6336, 6336) * 5),
            "expndtw" => self.chars().props.spacing = Some(number.clamp(-31_680, 31_680)),
            "charscalex" => {
                self.chars().props.scale = Some(value.unwrap_or(100).clamp(1, 600));
            }
            "kerning" => self.chars().props.kern = Some(number.clamp(0, 3276)),
            "ulc" => {
                let color = self.color(number);
                let chars = self.chars();
                let kind = chars
                    .props
                    .underline
                    .map_or(UnderlineKind::None, |own| own.kind);
                chars.props.underline = Some(Underline { kind, color });
            }
            "chbrdr" => {
                self.chars().props.border = Some(Border::NONE);
                self.border = super::BorderPlace::Chars;
            }
            "animtext" => {
                const EFFECTS: [&str; 7] = [
                    "none",
                    "lights",
                    "blinkBackground",
                    "sparkle",
                    "antsBlack",
                    "antsRed",
                    "shimmer",
                ];
                let effect = usize::try_from(number)
                    .ok()
                    .and_then(|number| EFFECTS.get(number));
                self.chars().props.effect = effect.map(|effect| (*effect).into());
            }
            "fittext" => {
                // Less than nothing: the text before goes on.
                if number > 0 {
                    self.fit_texts += 1;
                }
                let id = self.fit_texts;
                let chars = self.chars();
                if number > 0 {
                    chars.props.fit_text = Some(FitText { width: number, id });
                }
            }
            "twoinone" => {
                let brackets = ["none", "round", "square", "angle", "curly"];
                let brackets = brackets.get(usize::try_from(number).unwrap_or(0));
                self.chars().props.east_asian_layout = Some(EastAsianLayout {
                    combine: true,
                    combine_brackets: brackets.map(|name| (*name).into()),
                    ..EastAsianLayout::default()
                });
            }
            "horzvert" => {
                self.chars().props.east_asian_layout = Some(EastAsianLayout {
                    vertical: true,
                    vertical_compress: number == 1,
                    ..EastAsianLayout::default()
                });
            }
            "revised" | "deleted" | "mvf" | "mvt" => {
                let index = match word {
                    "revised" => 0,
                    "deleted" => 1,
                    "mvf" => 2,
                    _ => 3,
                };
                let chars = self.chars();
                let old = chars.revisions[index].take();
                chars.revisions[index] = on.then(|| old.unwrap_or_default());
            }
            "revauth" | "revauthdel" | "revdttm" | "revdttmdel" | "mvauth" | "mvdate" => {
                let chars = self.chars();
                let moved = if chars.revisions[2].is_some() { 2 } else { 3 };
                let index = match word {
                    "revauth" | "revdttm" => 0,
                    "revauthdel" | "revdttmdel" => 1,
                    _ => moved,
                };
                if let Some(change) = &mut chars.revisions[index] {
                    if word.ends_with("date") || word.contains("dttm") {
                        change.date = number;
                    } else {
                        change.author = number;
                    }
                }
            }
            "crauth" => {
                self.chars().change.get_or_insert_default().author = number;
            }
            "crdate" => {
                self.chars().change.get_or_insert_default().date = number;
            }
            _ => {
                if let Some(kind) = value_of(words::UNDERLINES, word) {
                    let chars = self.chars();
                    let kind = if on { kind } else { UnderlineKind::None };
                    let color = chars.props.underline.and_then(|own| own.color);
                    chars.props.underline = Some(Underline { kind, color });
                } else if let Some(emphasis) = value_of(words::EMPHASES, word) {
                    self.chars().props.emphasis = Some(emphasis);
                } else if let Some(pattern) = word
                    .strip_prefix("chbg")
                    .and_then(|name| value_of(words::PATTERNS, name))
                {
                    self.chars().shading().pattern = pattern;
                } else {
                    return false;
                }
            }
        }
        true
    }

    fn script(&mut self, script: Script) {
        let chars = self.chars();
        // A font that is only associated with the script does not make the text one of it.
        chars.naming = Some(std::mem::replace(&mut chars.script, script));
    }

    fn font(&mut self, number: i32, is_associated: bool) {
        let face = self.fonts.get(&number).map(|font| font.face.clone());
        let default = self.default_font;
        let chars = self.chars();
        let named = chars.naming.map(|_| chars.script);
        let before = chars.naming.take();
        let high_is_named = chars.high_is_named;
        let is_complex = match chars.complex {
            Some(complex) => complex,
            None => is_associated && named.is_none(),
        };
        if is_complex && is_associated && Some(number) == default {
            // The word processor says so where there is no font for complex scripts.
            return;
        }
        let mut set = |scripts: &[Script]| {
            for script in scripts {
                chars.fonts[*script as usize] = Some(number);
                let slot = match script {
                    Script::Low => &mut chars.props.font_ascii,
                    Script::High => &mut chars.props.font_high_ansi,
                    Script::Double => &mut chars.props.font_east_asia,
                    Script::Complex => &mut chars.props.font_complex,
                };
                slot.clone_from(&face);
            }
        };
        match named {
            _ if is_complex => set(&[Script::Complex]),
            Some(Script::Low) if !is_associated && !high_is_named => {
                set(&[Script::Low, Script::High]);
            }
            Some(script) => set(&[script]),
            None => set(&[Script::Low, Script::High, Script::Double]),
        }
        match named {
            Some(Script::High) => chars.high_is_named = true,
            None if !is_complex => chars.high_is_named = false,
            _ => {}
        }
        if is_associated {
            if let Some(before) = before {
                chars.script = before;
            }
        }
    }

    /// The number of the font text is in.
    pub(super) fn current_font(&self) -> Option<i32> {
        let chars = &self.state.chars;
        let script = if chars.complex == Some(true) {
            Script::Complex
        } else {
            chars.script
        };
        chars.fonts[script as usize].or(self.default_font)
    }

    /// Whether the text was given in the script of East Asian fonts.
    pub(super) fn is_east_asian(&self) -> bool {
        self.state.chars.script == Script::Double
    }

    /// The properties of text as the document has them.
    pub(super) fn run_props(&self, chars: &Chars) -> RunProps {
        let mut props = chars.props.clone();
        if chars.right_to_left {
            props.right_to_left = Some(true);
        } else if chars.complex == Some(true) {
            props.complex = Some(true);
        }
        if chars.script == Script::Double && chars.complex != Some(true) {
            props.font_hint = Some(FontHint::EastAsia);
        }
        props.size_complex = props.size_complex.or(props.size);
        if let (Some(change), Some(old)) = (&chars.change, &chars.old) {
            props.change = Some(Arc::new(PropertyChange {
                author: self.author(*change),
                old: old.clone(),
            }));
        }
        props
    }

    /// Takes what a group of old properties says.
    pub(super) fn set_old_chars(&mut self, inner: &State) {
        let old = Arc::new(self.run_props(&inner.chars));
        self.chars().old = Some(old);
    }

    /// The properties and the surroundings of the text that comes now.
    pub(super) fn run(&mut self) -> (Arc<RunProps>, Option<Arc<Wrap>>) {
        let chars = self.state.chars.clone();
        let known = self
            .last_run
            .as_ref()
            .filter(|(known, _)| Arc::ptr_eq(known, &chars))
            .map(|(_, props)| props.clone());
        let props = known.unwrap_or_else(|| {
            let props = self.run_props(&chars);
            let props = self.runs.get(props);
            self.last_run = Some((chars, props.clone()));
            props
        });
        (props, self.wrap())
    }

    pub(super) fn wrap(&mut self) -> Option<Arc<Wrap>> {
        let (link, changes) = (&self.state.link, self.state.chars.revisions);
        if link.is_none() && changes == [None; 4] {
            return None;
        }
        let is_same_link = |known: &Option<Arc<Hyperlink>>| match (known, link) {
            (None, None) => true,
            (Some(one), Some(two)) => Arc::ptr_eq(one, two),
            _ => false,
        };
        let known = self
            .last_wrap
            .as_ref()
            .filter(|((link, known), _, _)| is_same_link(link) && *known == changes);
        if let Some((_, _, wrap)) = known {
            return Some(wrap.clone());
        }
        // Text of the same link stays in one element, whatever is inserted or deleted of it.
        let outer = self
            .last_wrap
            .as_ref()
            .filter(|((known, _), _, _)| is_same_link(known))
            .and_then(|(_, outer, _)| outer.clone());
        let outer = outer.or_else(|| {
            let link = Hyperlink::clone(link.as_ref()?);
            Some(Wrap::new(None, WrapKind::Hyperlink(link)))
        });
        let wrap = self
            .revisions_of(&changes)
            .fold(outer.clone(), |parent, revision| {
                Some(Wrap::new(parent, WrapKind::Revision(revision)))
            })?;
        self.last_wrap = Some(((link.clone(), changes), outer, wrap.clone()));
        Some(wrap)
    }

    /// The changes as the document has them. Text that is moved can also be marked as inserted or
    /// deleted, for programs that do not know moves.
    pub(super) fn revisions_of<'r>(
        &'r self,
        changes: &'r [Option<Change>; 4],
    ) -> impl Iterator<Item = Revision> + 'r {
        changes
            .iter()
            .zip(KINDS)
            .enumerate()
            .filter(|(index, (change, _))| match index {
                0 => **change != changes[3],
                1 => **change != changes[2],
                _ => true,
            })
            .filter_map(|(_, (change, kind))| Some((change.as_ref()?, kind)))
            .map(|(change, kind)| Revision {
                kind,
                author: self.author(*change),
            })
    }

    pub(super) fn author(&self, change: Change) -> Author {
        let name = usize::try_from(change.author)
            .ok()
            .and_then(|index| self.authors.get(index))
            .cloned()
            .unwrap_or_else(|| "Unknown".into());
        Author {
            name,
            date: super::packed_date(change.date),
        }
    }
}

fn language(number: i32) -> Option<Str> {
    words::language(number).map(Str::from)
}

impl Chars {
    pub(super) fn shading(&mut self) -> &mut Shading {
        self.props
            .shading
            .get_or_insert_with(|| Shading::fill(Color::Auto))
    }
}
