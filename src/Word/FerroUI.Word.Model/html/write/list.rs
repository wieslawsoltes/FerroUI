//! Lists. Paragraphs in a list become its items, as long as nothing is between them.

use super::paragraph::{indents, Around};
use super::{css, escape, Writer};
use crate::content::Paragraph;
use crate::html::symbols::to_unicode;
use crate::props::*;
use crate::resolve::{label, ParagraphFormat};
use crate::{AbstractList, Level, LevelSuffix, ListKind, NumberFormat};
use smallvec::SmallVec;
use std::fmt::Write;
use std::sync::Arc;

/// A list whose element is not closed yet.
#[derive(Debug)]
pub(super) struct OpenList {
    list: i32,
    tag: &'static str,
    marker: Marker,
    /// Where the text of the items starts, in twips from the edge of the text around the list.
    left: i32,
    /// The number the next item has by itself.
    next: i32,
    has_item: bool,
}

/// What is in front of the items.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Marker {
    /// The value of the attribute `type`.
    Type(&'static str),
    Text(String),
    /// Each item states its own. Programs that do not see it show the one of the type.
    Own(&'static str),
}

/// The place of a paragraph in a list.
#[derive(Clone, Copy, Debug)]
pub(super) struct ListItem {
    list: i32,
    level: u8,
}

/// The lists that the page names, for the rules that tell Word how they are numbered.
#[derive(Debug, Default)]
pub(super) struct WordLists {
    /// The definitions, or the lists that change theirs, with a list that has them.
    definitions: Vec<((i32, Option<i32>), i32)>,
    lists: Vec<(i32, usize)>,
}

fn ordered(level: &Level) -> Marker {
    let (name, is_known) = match level.format {
        NumberFormat::Decimal => ("1", true),
        NumberFormat::LowerLetter => ("a", true),
        NumberFormat::UpperLetter => ("A", true),
        NumberFormat::LowerRoman => ("i", true),
        NumberFormat::UpperRoman => ("I", true),
        _ => ("1", false),
    };
    let text = format!("%{}.", level.level + 1);
    if is_known && *level.text == *text && level.custom_format.is_none() {
        Marker::Type(name)
    } else {
        Marker::Own(name)
    }
}

impl Writer<'_, '_> {
    /// The list a paragraph is an item of. Headings keep their element, and their number is a
    /// part of the text.
    pub(super) fn list_item(&self, format: &ParagraphFormat) -> Option<ListItem> {
        let (list, level) = format.list?;
        let numbering = self.resolver.numbering();
        let (own, _) = numbering.level(list, level, self.resolver.styles())?;
        let is_seen = !own.text.trim().is_empty()
            && (own.format != NumberFormat::None || !own.text.contains('%'));
        (is_seen && !self.is_heading(format)).then_some(ListItem { list, level })
    }

    /// Closes the lists that are deeper than `depth`.
    pub(super) fn close_lists(&mut self, depth: usize) {
        while self.lists.len() > depth {
            let Some(open) = self.lists.pop() else {
                return;
            };
            if open.has_item {
                self.out.push_str("</li>\n");
            }
            let _ = writeln!(self.out, "</{}>", open.tag);
        }
    }

    /// The sign of a bullet in Unicode, or the text of a number as it is.
    pub(super) fn shown_sign(&self, list: i32, level: u8, text: &str) -> String {
        let numbering = self.resolver.numbering();
        let Some((own, _)) = numbering.level(list, level, self.resolver.styles()) else {
            return text.to_owned();
        };
        let font = own
            .run
            .font_ascii
            .as_ref()
            .or(own.run.font_high_ansi.as_ref())
            .map(|font| self.resolver.font(font));
        text.chars()
            .filter_map(|char| match u32::from(char) {
                code @ 0xF020..=0xF0FF => Some(
                    font.as_deref()
                        .and_then(|font| to_unicode(font, code as u16))
                        .or_else(|| to_unicode("Wingdings", code as u16))
                        .or_else(|| to_unicode("Symbol", code as u16))
                        .unwrap_or('•'),
                ),
                code if code < 0x20 => None,
                _ => Some(char),
            })
            .collect()
    }

    fn marker(&self, item: &ListItem, level: &Level) -> Marker {
        if level.format != NumberFormat::Bullet {
            return ordered(level);
        }
        let sign = self.shown_sign(item.list, item.level, &level.text);
        match &*sign {
            "•" | "·" | "●" => Marker::Type("disc"),
            "o" | "○" | "◦" => Marker::Type("circle"),
            "▪" | "■" | "§" => Marker::Type("square"),
            _ => Marker::Text(sign),
        }
    }

    /// Writes an item of a list.
    pub(super) fn item(
        &mut self,
        paragraph: &Paragraph,
        format: &Arc<ParagraphFormat>,
        item: &ListItem,
        numbers: &SmallVec<[i32; 9]>,
    ) {
        let numbering = self.resolver.numbering().clone();
        let styles = self.resolver.styles().clone();
        let Some((level, _)) = numbering.level(item.list, item.level, &styles) else {
            return;
        };
        let (base, own, _) = self.base(format);
        let size = base.size.unwrap_or(20);
        let marker = self.marker(item, level);
        let is_ordered = level.format != NumberFormat::Bullet;
        let tag = if is_ordered { "ol" } else { "ul" };
        let number = numbers.last().copied().unwrap_or(1);
        let depth = usize::from(item.level);
        let indents = indents(&format.props, size);
        let is_rtl = format.props.right_to_left == Some(true);
        let left = if is_rtl { indents.right } else { indents.left };
        self.close_lists(depth + 1);
        let goes_on = self
            .lists
            .get(depth)
            .is_some_and(|open| open.list == item.list && open.marker == marker && open.tag == tag);
        if !goes_on {
            self.close_lists(depth);
        }
        while self.lists.len() <= depth {
            let is_own = self.lists.len() == depth;
            let around = self.lists.last().map_or(0, |open| open.left);
            let left = if is_own { left } else { around };
            let marker = if is_own {
                marker.clone()
            } else {
                Marker::Own("1")
            };
            self.start_list(tag, &marker, number, is_own, left - around, is_rtl);
            self.lists.push(OpenList {
                list: item.list,
                tag,
                marker,
                left,
                next: number,
                has_item: false,
            });
        }
        let Some(open) = self.lists.last_mut() else {
            return;
        };
        if std::mem::replace(&mut open.has_item, true) {
            self.out.push_str("</li>\n");
        }
        let around = Around {
            left: open.left,
            is_item: true,
            joins: self.joins,
            ..Around::default()
        };
        let has_value = is_ordered && open.next != number;
        open.next = number.saturating_add(1);
        let (usual, _) = self.usual(&format.props);
        let mut css = self.paragraph_css(&format.props, &usual, size, around);
        let distance = level.paragraph.first_line.unwrap_or(0);
        if indents.first != distance && !self.options.plain {
            css.points("mso-text-indent-alt", indents.first);
        }
        css.extend(&own);
        if let Marker::Own(_) = marker {
            let text = label(&self.resolver, item.list, item.level, numbers);
            let text = self.shown_sign(item.list, item.level, &text);
            css.name("list-style-type");
            string(&mut css.0, &text, level.suffix);
        }
        if indents.first >= 0 {
            css.add("list-style-position", "inside");
        }
        if !self.options.plain {
            if let Some(name) = self.word_list(item.list, item.level) {
                css.add("mso-list", &name);
            }
        }
        let id = self.resolver.paragraph_style(&format.props).clone();
        let class = self.class_of(&id).filter(|_| !self.options.plain);
        self.out.push_str("<li");
        if has_value {
            let _ = write!(self.out, " value=\"{number}\"");
        }
        self.attributes(&class, &format.props, &css);
        self.out.push('>');
        if !self.content(paragraph, format) {
            self.empty_content(paragraph, format);
        }
        self.write_boxes();
    }

    fn start_list(
        &mut self,
        tag: &str,
        marker: &Marker,
        number: i32,
        is_own: bool,
        indent: i32,
        is_rtl: bool,
    ) {
        let _ = write!(self.out, "<{tag}");
        let is_named = matches!(marker, Marker::Type(_)) || tag == "ol";
        if let (Marker::Type(name) | Marker::Own(name), true) = (marker, is_named) {
            let _ = write!(self.out, " type=\"{name}\"");
        }
        if is_own && tag == "ol" && number != 1 {
            let _ = write!(self.out, " start=\"{number}\"");
        }
        let (side, other) = if is_rtl {
            ("right", "left")
        } else {
            ("left", "right")
        };
        let mut css = css::Css::default();
        css.add("margin-top", "0pt");
        css.add("margin-bottom", "0pt");
        if indent < 0 {
            css.points(&format!("margin-{side}"), indent);
        }
        css.points(&format!("padding-{side}"), indent.max(0));
        if is_rtl {
            css.add(&format!("padding-{other}"), "0pt");
        }
        if let Marker::Text(text) = marker {
            css.name("list-style-type");
            string(&mut css.0, text, LevelSuffix::Tab);
        }
        let _ = writeln!(self.out, " style=\"{}\">", css.0);
    }

    /// The name of a list and a level as Word writes them: `l0 level1 lfo1`.
    pub(super) fn word_list(&mut self, list: i32, level: u8) -> Option<String> {
        let known = self
            .word_lists
            .lists
            .iter()
            .position(|(known, _)| *known == list);
        let index = match known {
            Some(index) => index,
            None => {
                let numbering = self.resolver.numbering();
                let found = numbering.list(list)?;
                let definition = numbering.definition_of(found, self.resolver.styles())?.id;
                let changes = found
                    .overrides
                    .iter()
                    .any(|change| change.definition.is_some());
                let key = (definition, changes.then_some(list));
                let lists = &mut self.word_lists;
                let place = lists
                    .definitions
                    .iter()
                    .position(|(known, _)| *known == key);
                let place = place.unwrap_or_else(|| {
                    lists.definitions.push((key, list));
                    lists.definitions.len() - 1
                });
                lists.lists.push((list, place));
                lists.lists.len() - 1
            }
        };
        let definition = self.word_lists.lists[index].1;
        Some(format!("l{definition} level{} lfo{}", level + 1, index + 1))
    }

    /// The rules for the lists that the page names.
    pub(super) fn list_rules(&self, out: &mut String) {
        let numbering = self.resolver.numbering();
        let styles = self.resolver.styles();
        for (index, (key, list)) in self.word_lists.definitions.iter().enumerate() {
            let definition = numbering.definition(key.0);
            let _ = write!(out, "@list l{index}\n\t{{mso-list-id:");
            let id = definition
                .and_then(|definition| definition.number_id.as_deref())
                .and_then(|id| u32::from_str_radix(id, 16).ok());
            let _ = write!(out, "{}", id.unwrap_or(1_000_000 + index as u32));
            if definition.is_some_and(|definition: &Arc<AbstractList>| {
                definition.kind == Some(ListKind::HybridMultiLevel)
            }) {
                out.push_str(";\n\tmso-list-type:hybrid");
            }
            out.push_str(";}\n");
            for level in 0..9 {
                let Some((level, _)) = numbering.level(*list, level, styles) else {
                    continue;
                };
                let _ = write!(out, "@list l{index}:level{}\n\t{{", level.level + 1);
                self.level_rule(out, level);
                out.push_str("}\n");
            }
        }
        for (index, (list, definition)) in self.word_lists.lists.iter().enumerate() {
            let Some(list) = numbering.list(*list) else {
                continue;
            };
            for change in &list.overrides {
                if let Some(start) = change.start {
                    let _ = writeln!(
                        out,
                        "@list l{definition}:level{} lfo{}\n\t{{mso-level-start-at:{start};}}",
                        change.level + 1,
                        index + 1
                    );
                }
            }
        }
    }

    fn level_rule(&self, out: &mut String, level: &Level) {
        let mut css = css::Css::default();
        if level.start != 1 {
            css.add("mso-level-start-at", &level.start.to_string());
        }
        let format = match level.format {
            NumberFormat::Decimal => String::new(),
            NumberFormat::LowerRoman => "roman-lower".into(),
            NumberFormat::UpperRoman => "roman-upper".into(),
            NumberFormat::LowerLetter => "alpha-lower".into(),
            NumberFormat::UpperLetter => "alpha-upper".into(),
            NumberFormat::DecimalZero => "arabic-leading-zero".into(),
            format => {
                let mut name = String::new();
                css::dashed(&mut name, format.name());
                name
            }
        };
        if !format.is_empty() {
            css.add("mso-level-number-format", &format);
        }
        match level.suffix {
            LevelSuffix::Tab => {}
            LevelSuffix::Space => css.add("mso-level-suffix", "space"),
            LevelSuffix::Nothing => css.add("mso-level-suffix", "none"),
        }
        if level.legal {
            css.add("mso-level-legal-format", "yes");
        }
        match level.restart {
            Some(0) => css.add("mso-level-reset-level", "never"),
            Some(after) => css.add("mso-level-reset-level", &format!("level{after}")),
            None => {}
        }
        if *level.text != *format!("%{}.", level.level + 1) {
            css.name("mso-level-text");
            if level.text.is_empty() {
                css.0.push_str("none");
            } else {
                css.0.push('"');
                for char in level.text.chars() {
                    match char {
                        '"' | '\\' | ')' | '(' => {
                            css.0.push('\\');
                            css.0.push(char);
                        }
                        '<' | '\n' | '\r' => {}
                        '\u{F000}'..='\u{F0FF}' => {
                            let _ = write!(css.0, "\\{:04X}", u32::from(char));
                        }
                        char => css.0.push(char),
                    }
                }
                css.0.push('"');
            }
        }
        let stop = level.paragraph.tabs.iter().flatten().next();
        match stop {
            Some(stop) => css.points("mso-level-tab-stop", stop.position),
            None => css.add("mso-level-tab-stop", "none"),
        }
        css.add(
            "mso-level-number-position",
            match level.justification {
                Justification::End => "right",
                Justification::Center => "center",
                _ => "left",
            },
        );
        if let Some(indent) = level.paragraph.indent_start {
            css.points("margin-left", indent);
        }
        if let Some(first) = level.paragraph.first_line {
            css.points("text-indent", first);
        }
        let run = &level.run;
        if let Some(font) = run.font_ascii.as_ref().or(run.font_high_ansi.as_ref()) {
            let name = self.resolver.font(font).replace(['\'', '"', '<', '\\'], "");
            css.add("font-family", &format!("\"{name}\""));
        }
        if let Some(size) = run.size {
            css.points("font-size", size * 10);
        }
        for (value, name, yes) in [
            (run.bold, "font-weight", "bold"),
            (run.italic, "font-style", "italic"),
        ] {
            if let Some(on) = value {
                css.add(name, if on { yes } else { "normal" });
            }
        }
        if let Some(color) = run.color {
            css.color("color", self.resolver.rgb(&color).unwrap_or_default());
        }
        out.push_str(&css.0);
        out.push(';');
    }
}

/// Text in front of an item as a style sheet has it.
fn string(out: &mut String, text: &str, suffix: LevelSuffix) {
    out.push('\'');
    let mut inner = String::new();
    for char in text.chars() {
        match char {
            '\'' | '\\' => {
                inner.push('\\');
                inner.push(char);
            }
            '\n' | '\r' => {}
            char => inner.push(char),
        }
    }
    escape(&inner, out);
    out.push_str(match suffix {
        LevelSuffix::Tab => "&nbsp; ",
        LevelSuffix::Space => " ",
        LevelSuffix::Nothing => "",
    });
    out.push('\'');
}
