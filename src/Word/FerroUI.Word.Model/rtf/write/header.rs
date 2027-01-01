//! The tables in front of the text: fonts, colours, styles, lists, and what is known about the
//! document.

use super::chars::{flag, plain_text, word};
use super::{FontKey, Writer, DEFAULT_CHARS};
use crate::numbering::{Level, LevelSuffix, ListKind};
use crate::props::*;
use crate::rtf::words::{self, word_of};
use crate::{DateTime, Style, StyleKind, StylePart};
use ferroui_openxml::properties::CustomValue;
use ferroui_openxml::{Element, Ns, Package};
use std::fmt::Write;
use std::sync::Arc;

impl Writer<'_> {
    pub(super) fn font_table(&self, out: &mut String) {
        out.push_str("{\\fonttbl");
        for (number, key) in self.fonts.iter() {
            let (name, theme) = match key {
                FontKey::Name(name) => (name.clone(), None),
                FontKey::Theme(font) => {
                    let name = self.resolver.font(&FontRef::Theme(*font));
                    (name, word_of(words::THEME_FONTS, *font))
                }
            };
            let name = if name.is_empty() {
                "Times New Roman"
            } else {
                &*name
            };
            out.push('{');
            if let Some(theme) = theme {
                flag(out, theme);
            }
            word(out, "f", number);
            let is_symbol = is_symbol_font(name);
            flag(out, family(name));
            word(out, "fcharset", if is_symbol { 2 } else { 0 });
            word(out, "fprq", if family(name) == "fmodern" { 1 } else { 2 });
            out.push(' ');
            plain_text(out, name);
            out.push_str(";}");
        }
        out.push_str("}\r\n");
    }

    pub(super) fn color_table(&self, out: &mut String) {
        out.push_str("{\\colortbl;");
        for (_, color) in self.colors.iter() {
            let rgb = match color {
                Color::Theme {
                    color,
                    tint,
                    shade,
                    rgb,
                } => {
                    if let Some(name) = word_of(words::THEME_COLORS, *color) {
                        flag(out, name);
                        word(out, "ctint", i32::from(tint.unwrap_or(255)));
                        word(out, "cshade", i32::from(shade.unwrap_or(255)));
                    }
                    *rgb
                }
                Color::Rgb(rgb) => *rgb,
                Color::Auto => [0; 3],
            };
            let _ = write!(out, "\\red{}\\green{}\\blue{};", rgb[0], rgb[1], rgb[2]);
        }
        out.push_str("}\r\n");
    }

    /// What the styles start from.
    pub(super) fn defaults(&mut self) -> String {
        let styles = self.document.styles.clone();
        let mut out = String::from("{\\*\\defchp ");
        let words = self.all_chars(&styles.run_defaults, &RunProps::default());
        out.push_str(&words.words);
        out.push_str("}{\\*\\defpap ");
        self.add_paragraph(&mut out, &styles.paragraph_defaults);
        out.push_str("}\r\n");
        out
    }

    pub(super) fn style_sheet(&mut self) -> String {
        let mut out = String::from("{\\stylesheet");
        for style in self.document.styles.iter().cloned().collect::<Vec<_>>() {
            let Some(number) = self.styles.get(&(style.kind, style.id.clone())).copied() else {
                continue;
            };
            match style.kind {
                StyleKind::Paragraph => {
                    out.push('{');
                    word(&mut out, "s", number);
                    let props = Arc::new(ParagraphProps {
                        style: Some(style.id.clone()),
                        ..ParagraphProps::default()
                    });
                    let format = self.resolver.paragraph(&props, None);
                    self.add_paragraph(&mut out, &format.props);
                    if let Some((list, level)) = format.list {
                        if let Some(number) = self.list_number(list) {
                            word(&mut out, "ls", number);
                            word(&mut out, "ilvl", i32::from(level));
                        }
                    }
                    let base = Arc::new(ParagraphProps {
                        style: style.based_on.clone(),
                        ..ParagraphProps::default()
                    });
                    let base = self.resolver.paragraph(&base, None);
                    let base = self.base_of(&None, &base);
                    let run = self.base_of(&None, &format);
                    let words = self.all_chars(&run, &base);
                    out.push_str(&words.words);
                }
                StyleKind::Character => {
                    out.push_str("{\\*");
                    word(&mut out, "cs", number);
                    out.push_str("\\additive ");
                    let mut props = RunProps::default();
                    for style in self.document.styles.chain(&style.id).into_iter().rev() {
                        props.apply(&style.props.run);
                    }
                    props.style = None;
                    if !props.is_empty() {
                        let words = self.make_chars(&props);
                        out.push_str(&words.words);
                    }
                }
                StyleKind::Table => {
                    out.push_str("{\\*");
                    self.table_style_entry(&mut out, number, &style, None);
                }
                StyleKind::Numbering => continue,
            }
            self.style_end(&mut out, &style);
            for (part, props) in &style.parts {
                if word_of(words::TABLE_PARTS, *part).is_some() {
                    out.push_str("{\\*");
                    self.table_style_entry(&mut out, number, &style, Some((*part, props)));
                    self.style_end(&mut out, &style);
                }
            }
        }
        out.push_str("}\r\n");
        out
    }

    fn table_style_entry(
        &mut self,
        out: &mut String,
        number: i32,
        style: &Style,
        part: Option<(TablePart, &StylePart)>,
    ) {
        word(out, "ts", number);
        flag(out, "tsrowd");
        if let Some(name) = part.and_then(|(part, _)| word_of(words::TABLE_PARTS, part)) {
            flag(out, name);
        }
        let styles = &self.document.styles;
        let mut paragraph = ParagraphProps::clone(&styles.paragraph_defaults);
        let mut run = RunProps::clone(&styles.run_defaults);
        let mut table = TableProps::default();
        let mut cell = CellProps::default();
        let own;
        let chain: Vec<&StylePart> = match part {
            Some((_, part)) => vec![part],
            None => {
                own = styles.chain(&style.id);
                own.iter().rev().map(|style| &style.props).collect()
            }
        };
        for props in chain {
            paragraph.apply_over(&props.paragraph);
            run.apply(&props.run);
            table.apply_over(&props.table);
            cell.apply_over(&props.cell);
        }
        self.table_look(out, &table, &cell);
        self.add_paragraph(out, &paragraph);
        let words = self.all_chars(&run, &RunProps::default());
        out.push_str(&words.words);
    }

    /// What a style has beside its looks, and its name.
    fn style_end(&mut self, out: &mut String, style: &Style) {
        let number = |writer: &Self, kind: StyleKind, id: &Option<crate::Str>| {
            let id = id.as_ref()?;
            writer.styles.get(&(kind, id.clone())).copied()
        };
        // The default style of characters says nothing, but some programs take its font then.
        let is_plain = style.kind == StyleKind::Character;
        let base = number(self, style.kind, &style.based_on);
        if let Some(base) = base.filter(|base| !is_plain || *base != DEFAULT_CHARS) {
            word(out, "sbasedon", base);
        }
        if style.kind == StyleKind::Paragraph {
            let own = number(self, style.kind, &Some(style.id.clone()));
            if let Some(next) = number(self, style.kind, &style.next).or(own) {
                word(out, "snext", next);
            }
        }
        let other = match style.kind {
            StyleKind::Paragraph => StyleKind::Character,
            _ => StyleKind::Paragraph,
        };
        if let Some(link) = number(self, other, &style.link) {
            word(out, "slink", link);
        }
        for (is_on, name) in [
            (style.auto_redefine, "sautoupd"),
            (style.hidden, "shidden"),
            (style.semi_hidden, "ssemihidden"),
            (style.unhide_when_used, "sunhideused"),
            (style.quick, "sqformat"),
            (style.locked, "slocked"),
        ] {
            if is_on {
                flag(out, name);
            }
        }
        if let Some(priority) = style.priority {
            word(out, "spriority", priority);
        }
        out.push(' ');
        plain_text(out, &style.name);
        if let Some(aliases) = &style.aliases {
            out.push(',');
            plain_text(out, aliases);
        }
        out.push_str(";}\r\n");
    }

    pub(super) fn list_tables(&mut self) -> String {
        let numbering = self.document.numbering.clone();
        let mut out = String::new();
        if self.lists.is_empty() {
            return out;
        }
        out.push_str("{\\*\\listtable");
        let mut definitions = Vec::new();
        for list in numbering.lists() {
            if let Some(definition) = numbering.definition_of(list, &self.document.styles) {
                if !definitions.contains(&definition.id) {
                    definitions.push(definition.id);
                }
            }
        }
        // Each needs an identifier that others do not have by chance.
        let identifier = |id: i32| 1_000_000_007 + id;
        for id in &definitions {
            let Some(definition) = numbering.definition(*id) else {
                continue;
            };
            out.push_str("{\\list");
            word(&mut out, "listtemplateid", identifier(*id));
            let is_single =
                definition.kind == Some(ListKind::SingleLevel) && definition.levels.len() == 1;
            if is_single {
                word(&mut out, "listsimple", 1);
            } else if definition.kind != Some(ListKind::MultiLevel) {
                flag(&mut out, "listhybrid");
            }
            for index in 0..if is_single { 1 } else { 9 } {
                let level = definition.levels.iter().find(|level| level.level == index);
                match level {
                    Some(level) => self.list_level(&mut out, level),
                    None => {
                        let level = Level::new(index, NumberFormat::None, "");
                        self.list_level(&mut out, &level);
                    }
                }
            }
            out.push_str("{\\listname ");
            plain_text(&mut out, definition.name.as_deref().unwrap_or_default());
            out.push_str(";}");
            word(&mut out, "listid", identifier(*id));
            out.push_str("}\r\n");
        }
        out.push_str("}\r\n{\\*\\listoverridetable");
        for list in numbering.lists() {
            let Some(definition) = numbering.definition_of(list, &self.document.styles) else {
                continue;
            };
            let Some(number) = self.list_number(list.id) else {
                continue;
            };
            out.push_str("{\\listoverride");
            word(&mut out, "listid", identifier(definition.id));
            let count = list.overrides.iter().map(|own| own.level + 1).max();
            word(
                &mut out,
                "listoverridecount",
                match count {
                    None => 0,
                    Some(1) => 1,
                    Some(_) => 9,
                },
            );
            for index in 0..count.unwrap_or(0) {
                out.push_str("{\\lfolevel");
                if let Some(own) = list.overrides.iter().find(|own| own.level == index) {
                    match &own.definition {
                        Some(level) => {
                            out.push_str("\\listoverrideformat9 ");
                            let mut level = level.clone();
                            level.start = own.start.unwrap_or(level.start);
                            self.list_level(&mut out, &level);
                        }
                        None => {
                            flag(&mut out, "listoverridestartat");
                            word(&mut out, "levelstartat", own.start.unwrap_or(1));
                        }
                    }
                }
                out.push('}');
            }
            word(&mut out, "ls", number);
            out.push('}');
        }
        out.push_str("}\r\n");
        out
    }

    fn list_level(&mut self, out: &mut String, level: &Level) {
        let format = words::number_code(level.format);
        let alignment = match level.justification {
            Justification::Center => 1,
            Justification::End => 2,
            _ => 0,
        };
        let suffix = match level.suffix {
            LevelSuffix::Tab => 0,
            LevelSuffix::Space => 1,
            LevelSuffix::Nothing => 2,
        };
        out.push_str("{\\listlevel");
        for (name, value) in [
            ("levelnfc", format),
            ("levelnfcn", format),
            ("leveljc", alignment),
            ("leveljcn", alignment),
            ("levelfollow", suffix),
            ("levelstartat", level.start),
            ("levelspace", 0),
            ("levelindent", 0),
        ] {
            word(out, name, value);
        }
        if level.legal {
            word(out, "levellegal", 1);
        }
        if level.restart == Some(0) {
            word(out, "levelnorestart", 1);
        }
        // The places of numbers in the text are listed beside it.
        let mut units: Vec<u16> = Vec::new();
        let mut places = Vec::new();
        let mut rest = level.text.encode_utf16().peekable();
        while let Some(unit) = rest.next() {
            let digit = rest
                .peek()
                .filter(|_| unit == u16::from(b'%') && level.format != NumberFormat::Bullet)
                .and_then(|digit| digit.checked_sub(u16::from(b'1')))
                .filter(|digit| *digit < 9);
            match digit {
                Some(digit) => {
                    rest.next();
                    places.push(units.len() + 1);
                    units.push(digit);
                }
                None => units.push(unit),
            }
        }
        units.truncate(200);
        let _ = write!(out, "{{\\leveltext\\'{:02x}", units.len());
        for unit in units {
            match unit {
                0..9 => {
                    let _ = write!(out, "\\'{unit:02x}");
                }
                unit => plain_text(out, &String::from_utf16_lossy(&[unit])),
            }
        }
        out.push_str(";}{\\levelnumbers");
        for place in places.into_iter().filter(|place| *place <= 200) {
            let _ = write!(out, "\\'{place:02x}");
        }
        out.push_str(";}");
        let words = self.make_chars(&level.run);
        out.push_str(&words.words);
        if let Some(number) = level
            .style
            .as_ref()
            .and_then(|style| self.paragraph_style(style))
        {
            word(out, "s", number);
        }
        let props = &level.paragraph;
        for (name, value) in [
            ("fi", props.first_line),
            ("li", props.indent_start),
            ("lin", props.indent_start),
        ] {
            if let Some(value) = value {
                word(out, name, value);
            }
        }
        for tab in props.tabs.iter().flatten() {
            if tab.kind != TabKind::Clear {
                word(out, "jclisttab\\tx", tab.position);
            }
        }
        out.push('}');
    }

    pub(super) fn author_table(&self, out: &mut String) {
        if self.authors.len() < 2 {
            return;
        }
        out.push_str("{\\*\\revtbl ");
        for author in &self.authors {
            out.push('{');
            plain_text(out, author);
            out.push_str(";}");
        }
        out.push_str("}\r\n");
    }

    pub(super) fn info(&self, out: &mut String) {
        let core = &self.document.core;
        let extended = &self.document.extended;
        let mut info = String::new();
        let mut add = |name: &str, text: Option<&str>| {
            if let Some(text) = text.filter(|text| !text.is_empty()) {
                info.push_str("{\\");
                info.push_str(name);
                info.push(' ');
                plain_text(&mut info, text);
                info.push('}');
            }
        };
        add("title", core.title.as_deref());
        add("subject", core.subject.as_deref());
        add("author", core.creator.as_deref());
        add("keywords", core.keywords.as_deref());
        add("doccomm", core.description.as_deref());
        add("operator", core.last_modified_by.as_deref());
        add("category", core.category.as_deref());
        add("manager", extended.get("Manager").as_deref());
        add("company", extended.get("Company").as_deref());
        add("hlinkbase", extended.get("HyperlinkBase").as_deref());
        for (name, text) in [
            ("creatim", &core.created),
            ("revtim", &core.modified),
            ("printim", &core.last_printed),
        ] {
            if let Some(date) = text.as_deref().and_then(DateTime::parse) {
                let _ = write!(
                    info,
                    "{{\\{name}\\yr{}\\mo{}\\dy{}\\hr{}\\min{}}}",
                    date.year, date.month, date.day, date.hour, date.minute
                );
            }
        }
        if !info.is_empty() {
            let _ = write!(out, "{{\\info{info}}}\r\n");
        }
        let custom = &self.document.custom.items;
        if custom.is_empty() {
            return;
        }
        out.push_str("{\\*\\userprops ");
        for (name, value) in custom {
            let (kind, value) = match value {
                CustomValue::Text(text) => (30, text.clone()),
                CustomValue::Integer(number) => (3, number.to_string()),
                CustomValue::Number(number) => (5, number.to_string()),
                CustomValue::Boolean(is_on) => (11, i32::from(*is_on).to_string()),
                CustomValue::Date(date) => (64, date.clone()),
                CustomValue::Other(_) => continue,
            };
            out.push_str("{\\propname ");
            plain_text(out, name);
            out.push('}');
            word(out, "proptype", kind);
            out.push_str("{\\staticval ");
            plain_text(out, &value);
            out.push('}');
        }
        out.push_str("}\r\n");
    }

    /// The theme as a package of its own, and what its colours are used for.
    pub(super) fn theme(&self, out: &mut String) {
        if !self.has_theme {
            return;
        }
        let mut package = Package::new();
        let manager =
            "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";
        package.add_part(
            "/theme/theme/themeManager.xml",
            "application/vnd.openxmlformats-officedocument.themeManager+xml",
            Element::new(Ns::A, "themeManager").to_part(),
        );
        package
            .rels_mut("/")
            .add(manager, "theme/theme/themeManager.xml", false);
        package.add_part(
            "/theme/theme/theme1.xml",
            "application/vnd.openxmlformats-officedocument.theme+xml",
            self.document.theme.element.to_part(),
        );
        package.rels_mut("/theme/theme/themeManager.xml").add(
            ferroui_openxml::rel::THEME,
            "theme1.xml",
            false,
        );
        let Ok(data) = package.save() else { return };
        out.push_str("{\\*\\themedata ");
        add_hex(out, &data);
        out.push_str("}\r\n");
        let names = [
            ("bg1", ThemeColor::Background1),
            ("tx1", ThemeColor::Text1),
            ("bg2", ThemeColor::Background2),
            ("tx2", ThemeColor::Text2),
        ];
        let mut mapping = Element::new(Ns::A, "clrMap");
        for (name, color) in names {
            let long = self.document.settings.color_mapping(color);
            let short = match long {
                "light1" => "lt1",
                "dark1" => "dk1",
                "light2" => "lt2",
                "dark2" => "dk2",
                other => other,
            };
            mapping.set_attr(Ns::NONE, name, short);
        }
        for name in [
            "accent1", "accent2", "accent3", "accent4", "accent5", "accent6",
        ] {
            mapping.set_attr(Ns::NONE, name, name);
        }
        mapping.set_attr(Ns::NONE, "hlink", "hlink");
        mapping.set_attr(Ns::NONE, "folHlink", "folHlink");
        out.push_str("{\\*\\colorschememapping ");
        add_hex(out, &mapping.to_part());
        out.push_str("}\r\n");
    }
}

fn add_hex(out: &mut String, data: &[u8]) {
    for line in data.chunks(64) {
        for byte in line {
            let _ = write!(out, "{byte:02x}");
        }
        out.push_str("\r\n");
    }
}

/// Whether a font has signs of its own instead of letters.
pub(super) fn is_symbol_font(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    matches!(
        &*name,
        "symbol" | "webdings" | "marlett" | "mt extra" | "zapfdingbats" | "opensymbol"
    ) || name.starts_with("wingdings")
}

/// What kind of letters a font has, for programs that have to find another one.
fn family(name: &str) -> &'static str {
    let name = name.to_ascii_lowercase();
    let has = |parts: &[&str]| parts.iter().any(|part| name.contains(part));
    if is_symbol_font(&name) {
        "ftech"
    } else if has(&["courier", "consolas", "mono", "menlo", "typewriter"]) {
        "fmodern"
    } else if has(&["script", "comic", "handwriting", "brush"]) {
        "fscript"
    } else if has(&[
        "times",
        "georgia",
        "garamond",
        "cambria",
        "serif",
        "roman",
        "palatino",
        "bookman",
        "century",
        "mincho",
        "baskerville",
    ]) && !name.contains("sans")
    {
        "froman"
    } else {
        "fswiss"
    }
}
