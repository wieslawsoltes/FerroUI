//! What stands before the text: fonts, colours, styles and lists.

use super::build::RowDef;
use super::chars::Chars;
use super::paragraph::{BorderPlace, OldNumber, Par, Side};
use super::{CodePage, Reader};
use crate::exchange::{beside_style, Beside};
use crate::props::*;
use crate::rtf::words::{self, value_of};
use crate::{
    builtin_style, AbstractList, Level, LevelOverride, LevelSuffix, List, ListKind, Str, Style,
    StyleKind, StylePart, Styles,
};
use rustc_hash::FxHashMap;
use std::sync::Arc;

/// The kinds of styles, whose numbers are told apart by their words.
pub(super) const PARAGRAPH: u8 = 0;
pub(super) const CHARACTER: u8 = 1;
const SECTION: u8 = 2;
pub(super) const TABLE: u8 = 3;

/// No document has as many; the work for each grows with their number.
const MAX_STYLES: usize = 4000;

#[derive(Clone, Debug)]
pub(super) struct Font {
    pub face: FontRef,
    pub encoding: Option<CodePage>,
}

/// The font that is described now.
#[derive(Debug, Default)]
pub(super) struct FontEntry {
    number: i32,
    pub encoding: Option<CodePage>,
    theme: Option<ThemeFont>,
    pub name: Vec<u16>,
}

/// The colour that is described now.
#[derive(Debug, Default)]
pub(super) struct ColorEntry {
    rgb: Option<[u8; 3]>,
    theme: Option<ThemeColor>,
    tint: Option<u8>,
    shade: Option<u8>,
}

/// A style of the file.
#[derive(Debug, Default)]
pub(super) struct StyleEntry {
    pub kind: u8,
    pub number: i32,
    pub name: Vec<u16>,
    based_on: Option<i32>,
    next: Option<i32>,
    link: Option<i32>,
    quick: bool,
    priority: Option<i32>,
    hidden: bool,
    semi_hidden: bool,
    unhide: bool,
    locked: bool,
    auto: bool,
    part: Option<TablePart>,
    chars: Arc<Chars>,
    paragraph: Arc<Par>,
    row: Arc<RowDef>,
}

/// The list that is described now.
#[derive(Debug, Default)]
pub(super) struct ListEntry {
    id: i32,
    kind: Option<ListKind>,
    pub name: Option<Str>,
    levels: Vec<Level>,
}

/// The level that is described now.
#[derive(Debug)]
pub(super) struct LevelEntry {
    level: Level,
    /// The text with the numbers of levels in it.
    pub text: Vec<u16>,
}

#[derive(Debug, Default)]
pub(super) struct OverrideEntry {
    list: i32,
    number: i32,
    overrides: Vec<LevelOverride>,
    /// The override of a level: its start counts, its format counts.
    current: (bool, bool),
}

/// The lists made of numbers that were properties of their paragraphs.
#[derive(Debug, Default)]
pub(super) struct OldLists {
    known: FxHashMap<OldNumber, i32>,
    last: Option<(OldNumber, i32)>,
}

impl Reader {
    pub(super) fn font_word(&mut self, word: &str, value: Option<i32>) {
        let number = value.unwrap_or(0);
        match word {
            "f" => {
                if !self.font.name.is_empty() {
                    self.end_font();
                }
                self.font.number = number;
            }
            "fcharset" => self.font.encoding = CodePage::of_charset(number),
            "cpg" => self.font.encoding = Some(CodePage::of_page(number)),
            _ => {
                if let Some(font) = value_of(words::THEME_FONTS, word) {
                    self.font.theme = Some(font);
                }
            }
        }
    }

    pub(super) fn end_font(&mut self) {
        self.settle();
        let font = std::mem::take(&mut self.font);
        let name = String::from_utf16_lossy(&font.name);
        let mut name = name.trim();
        if name.is_empty() {
            return;
        }
        // Windows 3 had a font for each script.
        let scripts = [
            " CE",
            " Cyr",
            " Greek",
            " Tur",
            " Baltic",
            " (Hebrew)",
            " (Arabic)",
            " (Thai)",
            " (Vietnamese)",
        ];
        if let Some(short) = scripts.iter().find_map(|script| name.strip_suffix(script)) {
            name = short;
        }
        let face = match font.theme.filter(|_| self.has_theme) {
            Some(theme) => FontRef::Theme(theme),
            None => FontRef::Name(name.into()),
        };
        if self.fonts.len() < 20_000 {
            self.fonts.insert(
                font.number,
                Font {
                    face,
                    encoding: font.encoding,
                },
            );
        }
        if Some(font.number) == self.default_font {
            self.reset_formatting();
        }
    }

    pub(super) fn color_word(&mut self, word: &str, value: Option<i32>) {
        let part = value.unwrap_or(0).clamp(0, 255) as u8;
        let entry = &mut self.color_entry;
        match word {
            "red" => entry.rgb.get_or_insert_default()[0] = part,
            "green" => entry.rgb.get_or_insert_default()[1] = part,
            "blue" => entry.rgb.get_or_insert_default()[2] = part,
            "ctint" => entry.tint = (part != 255).then_some(part),
            "cshade" => entry.shade = (part != 255).then_some(part),
            _ => {
                if let Some(color) = value_of(words::THEME_COLORS, word) {
                    entry.theme = Some(color);
                }
            }
        }
    }

    pub(super) fn end_color(&mut self) {
        let entry = std::mem::take(&mut self.color_entry);
        let color = match (entry.theme.filter(|_| self.has_theme), entry.rgb) {
            (Some(color), rgb) => Color::Theme {
                color,
                tint: entry.tint,
                shade: entry.shade,
                rgb: rgb.unwrap_or_default(),
            },
            (None, Some(rgb)) => Color::Rgb(rgb),
            (None, None) => Color::Auto,
        };
        if self.colors.len() < 100_000 {
            self.colors.push(color);
        }
    }

    /// A colour of the table.
    pub(super) fn color(&self, number: i32) -> Option<Color> {
        let color = usize::try_from(number)
            .ok()
            .and_then(|index| self.colors.get(index));
        Some(color.copied().unwrap_or_default())
    }

    /// Starts a style, which has the formatting that is usual.
    pub(super) fn start_style(&mut self) {
        self.style = StyleEntry::default();
        self.style_row = std::mem::take(&mut self.row);
        self.state.chars = Arc::new(self.plain());
        self.state.paragraph = Arc::new(self.usual_paragraph());
        self.border = BorderPlace::None;
    }

    /// The words of styles beside those of formatting.
    pub(super) fn style_word(&mut self, word: &str, value: Option<i32>) -> bool {
        let on = value != Some(0);
        let number = value.unwrap_or(0);
        match word {
            "s" => (self.style.kind, self.style.number) = (PARAGRAPH, number),
            "ds" => (self.style.kind, self.style.number) = (SECTION, number),
            "cs" => {
                (self.style.kind, self.style.number) = (CHARACTER, number);
                self.state.chars = Arc::default();
            }
            "ts" => (self.style.kind, self.style.number) = (TABLE, number),
            "sbasedon" => self.style.based_on = Some(number).filter(|number| *number != 222),
            "snext" => self.style.next = Some(number),
            "slink" => self.style.link = Some(number),
            "sqformat" => self.style.quick = on,
            "spriority" => self.style.priority = Some(number),
            "shidden" => self.style.hidden = on,
            "ssemihidden" => self.style.semi_hidden = on,
            "sunhideused" => self.style.unhide = on,
            "slocked" => self.style.locked = on,
            "sautoupd" => self.style.auto = on,
            "additive" | "styrsid" | "tsrowd" => {}
            "tsbrdrt" => self.style_side(Side::Top),
            "tsbrdrl" => self.style_side(Side::Left),
            "tsbrdrb" => self.style_side(Side::Bottom),
            "tsbrdrr" => self.style_side(Side::Right),
            "tsbrdrh" => self.style_side(Side::InsideH),
            "tsbrdrv" => self.style_side(Side::InsideV),
            "tsbrdrdgl" => self.style_side(Side::Down),
            "tsbrdrdgr" => self.style_side(Side::Up),
            "tscellcbpat" | "tscellcfpat" | "tscellpct" => {
                let word = match word {
                    "tscellcbpat" => "clcbpat",
                    "tscellcfpat" => "clcfpat",
                    _ => "clshdng",
                };
                return self.table_word(word, value);
            }
            "tscellpaddl" => return self.table_word("trpaddl", value),
            "tscellpaddt" => return self.table_word("trpaddt", value),
            "tscellpaddr" => return self.table_word("trpaddr", value),
            "tscellpaddb" => return self.table_word("trpaddb", value),
            "tsvertalt" => return self.table_word("clvertalt", value),
            "tsvertalc" => return self.table_word("clvertalc", value),
            "tsvertalb" => return self.table_word("clvertalb", value),
            "tscbandsh" => {
                Arc::make_mut(&mut self.row).table.row_band_size = Some(number.max(1) as u16);
            }
            "tscbandsv" => {
                Arc::make_mut(&mut self.row).table.column_band_size = Some(number.max(1) as u16);
            }
            _ => match value_of(words::TABLE_PARTS, word) {
                Some(part) => self.style.part = Some(part),
                None => return false,
            },
        }
        true
    }

    fn style_side(&mut self, side: Side) {
        // A side without a line behind it says nothing.
        self.border = BorderPlace::Row(side);
    }

    pub(super) fn end_style(&mut self) {
        let mut style = std::mem::take(&mut self.style);
        let name = String::from_utf16_lossy(&style.name);
        let name = name.trim().trim_end_matches(';').trim();
        style.chars = self.state.chars.clone();
        style.paragraph = self.state.paragraph.clone();
        style.row = std::mem::replace(&mut self.row, std::mem::take(&mut self.style_row));
        self.border = BorderPlace::None;
        if style.kind == SECTION || self.styles.len() >= MAX_STYLES {
            return;
        }
        let key = (style.kind, style.number);
        if !self.style_ids.contains_key(&key) {
            // The first name is the one of the style, the others are for people.
            let name = name.split([',', ';']).next().unwrap_or_default();
            let name = if name.is_empty() { "Style" } else { name };
            let known = builtin_style(name).map(|style| style.id);
            let id = known
                .filter(|id| !self.used_ids.contains(id))
                .unwrap_or_else(|| {
                    let stem: String = name.chars().filter(|char| char.is_alphanumeric()).collect();
                    (0..)
                        .map(|number| match number {
                            0 if !stem.is_empty() => stem.clone(),
                            number => format!("{stem}{number}"),
                        })
                        .map(Str::from)
                        .find(|id| !self.used_ids.contains(id))
                        .unwrap_or_default()
                });
            self.used_ids.insert(id.clone());
            self.style_ids.insert(key, id);
        }
        style.name = name.encode_utf16().collect();
        self.styles.push(style);
    }

    /// The identifier of a style.
    pub(super) fn style_id(&self, kind: u8, number: i32) -> Option<Str> {
        self.style_ids.get(&(kind, number)).cloned()
    }

    /// Makes the styles of the document.
    pub(super) fn finish_styles(&mut self) {
        let mut styles = Styles::default();
        let plain = self.plain();
        let run = self.default_chars.take();
        styles.run_defaults = Arc::new(self.run_props(run.as_deref().unwrap_or(&plain)));
        if let Some(paragraph) = self.default_paragraph.take() {
            let props = self.paragraph_props(&paragraph);
            let mut own = props.without(&ParagraphProps::usual());
            if own.line.is_some() || own.line_rule.is_some() {
                // Programs take a height without its rule in different ways.
                (own.line, own.line_rule) = (props.line, props.line_rule);
            }
            styles.paragraph_defaults = Arc::new(own);
        }
        let entries = std::mem::take(&mut self.styles);
        let by_key: FxHashMap<(u8, i32), usize> = entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.part.is_none())
            .map(|(index, entry)| ((entry.kind, entry.number), index))
            .collect();
        // A style comes behind the one it is based on.
        let mut order: Vec<usize> = Vec::with_capacity(entries.len());
        let mut is_done = vec![false; entries.len()];
        for start in 0..entries.len() {
            let mut chain = Vec::new();
            let mut next = Some(start);
            while let Some(index) = next.filter(|index| !is_done[*index]) {
                is_done[index] = true;
                chain.push(index);
                let entry = &entries[index];
                let base = entry.based_on.map(|base| (entry.kind, base));
                next = base.and_then(|base| by_key.get(&base).copied());
            }
            order.extend(chain.into_iter().rev());
        }
        let root = Beside::new(&self.document, styles.clone());
        for index in order {
            let entry = &entries[index];
            let Some(id) = self.style_id(entry.kind, entry.number) else {
                continue;
            };
            let base = entry
                .based_on
                .filter(|base| *base != entry.number)
                .and_then(|base| self.style_id(entry.kind, base))
                .filter(|base| styles.get(base).is_some());
            let paragraph = self.paragraph_props(&entry.paragraph);
            let run = self.run_props(&entry.chars);
            let props = match entry.kind {
                CHARACTER => StylePart {
                    run: Arc::new(RunProps {
                        size_complex: entry.chars.props.size_complex,
                        ..run
                    }),
                    ..StylePart::default()
                },
                TABLE => {
                    let (paragraph, run) = beside_style(&root, None, &paragraph, &run);
                    let mut table = entry.row.table.clone();
                    let cell = entry.row.next.props.clone();
                    if entry.part.is_none() && table.cell_margins.is_none() {
                        table.cell_margins = Some(CellMargins::default());
                    }
                    StylePart {
                        paragraph: Arc::new(paragraph),
                        run: Arc::new(run),
                        table: Arc::new(table),
                        cell: Arc::new(cell),
                        row: Arc::default(),
                    }
                }
                _ => {
                    let (paragraph, run) = match &base {
                        Some(base) => {
                            let beside = Beside::new(&self.document, styles.clone());
                            beside_style(&beside, Some(base), &paragraph, &run)
                        }
                        None => beside_style(&root, None, &paragraph, &run),
                    };
                    StylePart {
                        paragraph: Arc::new(paragraph),
                        run: Arc::new(run),
                        ..StylePart::default()
                    }
                }
            };
            if let Some(part) = entry.part {
                let mut style = styles.get(&id).map_or_else(
                    || Style::new(StyleKind::Table, id.clone(), id.clone()),
                    |style| Style::clone(style),
                );
                style.parts.retain(|(known, _)| *known != part);
                style.parts.push((part, props));
                styles.set(style);
                continue;
            }
            let names = String::from_utf16_lossy(&entry.name);
            let (name, aliases) = names
                .split_once([',', ';'])
                .map_or((&*names, None), |(name, rest)| (name, Some(rest)));
            let kind = match entry.kind {
                CHARACTER => StyleKind::Character,
                TABLE => StyleKind::Table,
                _ => StyleKind::Paragraph,
            };
            let known = builtin_style(name);
            let mut style = Style::new(kind, id.clone(), if name.is_empty() { &*id } else { name });
            if let Some(parts) = styles.get(&id).map(|old| old.parts.clone()) {
                style.parts = parts;
            }
            style.aliases = aliases.map(Into::into);
            style.based_on = base;
            style.next = entry.next.and_then(|next| self.style_id(entry.kind, next));
            let other = if entry.kind == CHARACTER {
                PARAGRAPH
            } else {
                CHARACTER
            };
            style.link = entry.link.and_then(|link| self.style_id(other, link));
            style.default = match entry.kind {
                PARAGRAPH => entry.number == 0,
                _ => matches!(name, "Default Paragraph Font" | "Normal Table"),
            };
            style.custom = known.is_none();
            style.quick = entry.quick;
            style.priority = entry.priority;
            style.hidden = entry.hidden;
            style.semi_hidden = entry.semi_hidden;
            style.unhide_when_used = entry.unhide;
            style.locked = entry.locked;
            style.auto_redefine = entry.auto;
            style.props = props;
            styles.set(style);
        }
        if styles.default_style(StyleKind::Paragraph).is_none() {
            let id = if styles.get("Normal").is_some() {
                styles.free_id("Normal")
            } else {
                "Normal".into()
            };
            let mut normal = Style::new(StyleKind::Paragraph, id, "Normal");
            normal.default = true;
            normal.quick = true;
            styles.set(normal);
        }
        self.document.styles = Arc::new(styles);
    }

    pub(super) fn list_word(&mut self, word: &str, value: Option<i32>) -> bool {
        let number = value.unwrap_or(0);
        match word {
            "listid" => {
                self.list.id = number;
                self.list_override.list = number;
            }
            "listsimple" => {
                self.list.kind = (number == 1).then_some(ListKind::SingleLevel);
            }
            "listhybrid" => self.list.kind = Some(ListKind::HybridMultiLevel),
            "ls" => self.list_override.number = number,
            "listoverridestartat" => self.list_override.current.0 = true,
            "listoverrideformat" => self.list_override.current.1 = number != 0 || value.is_none(),
            // The start of an override that changes nothing else.
            "levelstartat" => {
                if let Some(last) = self.list_override.overrides.last_mut() {
                    last.start = Some(number);
                }
            }
            _ => return false,
        }
        true
    }

    pub(super) fn end_list(&mut self) {
        let list = std::mem::take(&mut self.list);
        if list.levels.is_empty() || self.definitions.len() >= 50_000 {
            return;
        }
        let id = self.definitions.len() as i32;
        self.definitions.insert(list.id, id);
        let numbering = Arc::make_mut(&mut self.document.numbering);
        numbering.set_definition(AbstractList {
            id,
            kind: Some(list.kind.unwrap_or(ListKind::MultiLevel)),
            name: list.name,
            number_id: None,
            template: None,
            style_link: None,
            number_style_link: None,
            restart_after_break: None,
            levels: list.levels,
            extra: Vec::new(),
        });
    }

    pub(super) fn start_override_level(&mut self) {
        let level = self.list_override.overrides.len().min(8) as u8;
        self.list_override.current = (false, false);
        self.list_override.overrides.push(LevelOverride {
            level,
            ..LevelOverride::default()
        });
    }

    pub(super) fn end_override_level(&mut self) {
        let (has_start, has_format) = self.list_override.current;
        if let Some(last) = self.list_override.overrides.last_mut() {
            if !has_start {
                last.start = None;
            }
            if !has_format {
                last.definition = None;
            }
        }
    }

    pub(super) fn end_override(&mut self) {
        let entry = std::mem::take(&mut self.list_override);
        let Some(&definition) = self.definitions.get(&entry.list) else {
            return;
        };
        if entry.number <= 0 || self.lists.len() >= 50_000 {
            return;
        }
        self.lists.insert(entry.number, ());
        let mut overrides = entry.overrides;
        overrides.retain(|level| level.start.is_some() || level.definition.is_some());
        overrides.dedup_by_key(|level| level.level);
        Arc::make_mut(&mut self.document.numbering).set_list(List {
            id: entry.number,
            definition,
            overrides,
        });
    }

    pub(super) fn start_level(&mut self, in_override: bool) {
        let level = if in_override {
            self.list_override.overrides.len().saturating_sub(1)
        } else {
            self.list.levels.len()
        };
        self.level = LevelEntry {
            level: Level::new(level.min(8) as u8, NumberFormat::Decimal, ""),
            text: Vec::new(),
        };
        self.state.chars = Arc::default();
        self.state.paragraph = Arc::default();
    }

    pub(super) fn level_word(&mut self, word: &str, value: Option<i32>) -> bool {
        let number = value.unwrap_or(0);
        let level = &mut self.level.level;
        match word {
            "levelnfc" | "levelnfcn" => level.format = words::number_format(number),
            "leveljc" | "leveljcn" => {
                level.justification = match number {
                    1 => Justification::Center,
                    2 => Justification::End,
                    _ => Justification::Start,
                };
            }
            "levelfollow" => {
                level.suffix = match number {
                    1 => LevelSuffix::Space,
                    2 => LevelSuffix::Nothing,
                    _ => LevelSuffix::Tab,
                };
            }
            "levelstartat" => level.start = number,
            "levellegal" => level.legal = number == 1,
            "levelnorestart" => level.restart = (number == 1).then_some(0),
            "lvltentative" => level.tentative = true,
            "levelspace" | "levelindent" | "levelold" | "levelprev" | "levelprevspace"
            | "levelpicture" | "leveltemplateid" | "jclisttab" => {}
            _ => return false,
        }
        true
    }

    pub(super) fn end_level(&mut self, in_override: bool) {
        let entry = std::mem::take(&mut self.level);
        let mut level = entry.level;
        level.text = level_text(&entry.text).into();
        let mut paragraph = self.paragraph_props(&self.state.paragraph);
        level.style = paragraph.style.take();
        paragraph.auto_space_letters = None;
        paragraph.auto_space_digits = None;
        paragraph.adjust_right_indent = None;
        // The stop behind the number follows from the indent.
        level.paragraph = Arc::new(paragraph);
        level.run = Arc::new(RunProps {
            size_complex: self.state.chars.props.size_complex,
            ..self.run_props(&self.state.chars)
        });
        if in_override {
            if let Some(last) = self.list_override.overrides.last_mut() {
                last.start = None;
                last.definition = Some(level);
                self.list_override.current.0 = false;
            }
        } else if self.list.levels.len() < 9 {
            self.list.levels.push(level);
        }
    }

    /// The list of a number that is a property of its paragraph.
    pub(super) fn old_list(&mut self, number: &OldNumber) -> Option<ListRef> {
        if number.goes_on {
            return None;
        }
        let at = |list: i32| {
            Some(ListRef {
                list: Some(list),
                level: Some(0),
            })
        };
        if let Some((_, list)) = self
            .old_lists
            .last
            .as_ref()
            .filter(|(known, _)| known == number)
        {
            return at(*list);
        }
        let known = self.old_lists.known.get(number).copied();
        // Numbers start again in another list, bullets have nothing to count.
        if let Some(list) = known.filter(|_| number.is_bullet) {
            return at(list);
        }
        if self.lists.len() >= 50_000 {
            return None;
        }
        let format = match number.format {
            Some(format) => format,
            None if number.is_bullet => NumberFormat::Bullet,
            None => NumberFormat::Decimal,
        };
        let middle = if number.is_bullet { "" } else { "%1" };
        let text = format!("{}{middle}{}", number.before, number.after);
        let mut level = Level::new(0, format, text);
        level.start = number.start;
        let font = number.font.and_then(|font| self.fonts.get(&font));
        if let Some(FontRef::Name(name)) = font.map(|font| &font.face) {
            let mut run = RunProps::default();
            run.set_font(name.clone());
            level.run = Arc::new(run);
        }
        let numbering = Arc::make_mut(&mut self.document.numbering);
        let list = numbering.add(AbstractList {
            id: 0,
            kind: Some(ListKind::SingleLevel),
            name: None,
            number_id: None,
            template: None,
            style_link: None,
            number_style_link: None,
            restart_after_break: None,
            levels: vec![level],
            extra: Vec::new(),
        });
        self.lists.insert(list, ());
        self.old_lists.known.insert(number.clone(), list);
        self.old_lists.last = Some((number.clone(), list));
        at(list)
    }

    /// A paragraph without a number ends the list.
    pub(super) fn old_list_ends(&mut self) {
        self.old_lists.last = None;
    }

    pub(super) fn old_number_word(&mut self, word: &str, value: Option<i32>) {
        let number = value.unwrap_or(0);
        let entry = &mut self.old_number;
        match word {
            "pnlvlblt" => entry.is_bullet = true,
            "pnlvlcont" => entry.goes_on = true,
            "pnlvl" => entry.level = number.clamp(1, 9) as u8 - 1,
            "pnstart" => entry.start = number,
            "pnindent" => entry.indent = number,
            "pnf" => entry.font = Some(number),
            _ => {
                let format = match word {
                    "pndec" | "pnlvlbody" => NumberFormat::Decimal,
                    "pnucrm" => NumberFormat::UpperRoman,
                    "pnlcrm" => NumberFormat::LowerRoman,
                    "pnucltr" => NumberFormat::UpperLetter,
                    "pnlcltr" => NumberFormat::LowerLetter,
                    "pnord" => NumberFormat::Ordinal,
                    "pncard" => NumberFormat::CardinalText,
                    "pnordt" => NumberFormat::OrdinalText,
                    _ => return,
                };
                if word != "pnlvlbody" {
                    entry.format = Some(format);
                }
            }
        }
    }
}

/// The text of a level: the first character is the length, and the numbers from 0 to 8 stand for
/// those of the levels.
fn level_text(units: &[u16]) -> String {
    let Some((&length, rest)) = units.split_first() else {
        return String::new();
    };
    let rest = &rest[..rest.len().min(usize::from(length))];
    let mut text = String::new();
    for char in char::decode_utf16(rest.iter().copied()) {
        match char.unwrap_or(char::REPLACEMENT_CHARACTER) {
            level @ '\0'..='\u{8}' => {
                text.push('%');
                text.push(char::from(b'1' + level as u8));
            }
            char if char < ' ' => {}
            char => text.push(char),
        }
    }
    text
}

impl Default for LevelEntry {
    fn default() -> Self {
        Self {
            level: Level::new(0, NumberFormat::Decimal, ""),
            text: Vec::new(),
        }
    }
}
