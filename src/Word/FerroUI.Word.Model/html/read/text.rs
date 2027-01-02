//! Paragraphs and what is in their lines.

use super::look::{BreakKind, Case, Look, Own, White};
use super::{Block, Level, Reader};
use crate::chars;
use crate::content::{Block as Content2, *};
use crate::html::tree::{Element, Kind, NodeId, NONE};
use crate::props::*;
use std::sync::Arc;

/// The end of a line: what it waits for, its properties and what is around it.
type Break = (Option<BreakClear>, Arc<RunProps>, Option<Arc<Wrap>>);

/// A paragraph that text is added to.
#[derive(Debug)]
pub(super) struct Open {
    pub paragraph: Paragraph,
    node: NodeId,
    is_element: bool,
    /// A space that counts when something follows it.
    space: Option<(Arc<RunProps>, Option<Arc<Wrap>>)>,
    /// Spaces do not count here.
    at_start: bool,
    /// Ends of lines that count when something follows them.
    breaks: Vec<Break>,
    /// Points that go in front of what follows.
    pub points: Vec<PointKind>,
}

impl Open {
    /// Adds the ends of lines that wait for more text.
    fn settle_breaks(&mut self) {
        for (clear, props, wrap) in self.breaks.drain(..) {
            push_break(&mut self.paragraph, clear, &props, wrap);
        }
    }

    /// Adds what was waiting for more text.
    fn settle(&mut self) {
        self.settle_breaks();
        if let Some((props, wrap)) = self.space.take() {
            self.paragraph.push_units(" ", &props, Content::Text, wrap);
        }
        let offset = self.paragraph.text.len() as u32;
        let points = self.points.drain(..);
        self.paragraph
            .points
            .extend(points.map(|kind| Point { offset, kind }));
    }
}

fn push_break(
    paragraph: &mut Paragraph,
    clear: Option<BreakClear>,
    props: &Arc<RunProps>,
    wrap: Option<Arc<Wrap>>,
) {
    match clear {
        Some(clear) => paragraph.push_object(Object::Break(clear), props, wrap),
        None => paragraph.push_units("\n", props, Content::Text, wrap),
    }
}

impl Reader<'_> {
    /// Begins a paragraph for the text in an element.
    pub(super) fn open_paragraph(&mut self, block: &Block) {
        self.split_section();
        let is_first = !block.used.replace(true);
        // The first paragraph in an item has the number.
        let mut item = None;
        let mut around = Some(block);
        while let Some(block) = around {
            item = block.item.take();
            if item.is_some() {
                block.used.set(true);
                break;
            }
            around = block.parent.as_deref();
        }
        let is_element = !matches!(
            self.tree.element(block.node).map(|element| &*element.name),
            Some("html" | "body") | None
        );
        let is_element = is_element && self.is_wanted(block.node);
        let frame = self.frame();
        let mut props = block.props.clone();
        if let Some(item) = item {
            let props = Arc::make_mut(&mut props);
            props.list = Some(ListRef {
                list: Some(item.list),
                level: Some(item.level),
            });
            let own = (
                props.indent_start.unwrap_or(0),
                props.first_line.unwrap_or(item.first_line),
            );
            if own == (item.indent, item.first_line) || item.keeps_indent {
                (props.indent_start, props.first_line) = (None, None);
            } else {
                props.first_line = Some(own.1);
            }
        }
        if std::mem::take(&mut frame.is_below_table) {
            frame.space = frame.space.max(frame.own_space);
        }
        let space = super::twips(std::mem::take(&mut frame.space).max(0.0));
        frame.own_space = 0.0;
        if is_first && space > props.before.unwrap_or(0) {
            Arc::make_mut(&mut props).before = Some(space);
        } else if !is_first && props.before.is_some_and(|before| before != 0) {
            Arc::make_mut(&mut props).before = Some(0);
        }
        if std::mem::take(&mut frame.begins_page) {
            Arc::make_mut(&mut props).page_break_before = Some(true);
        }
        frame.after = block.after.max(0.0);
        frame.open = Some(Open {
            paragraph: Paragraph {
                props,
                mark: block.mark.clone(),
                ..Paragraph::default()
            },
            node: block.node,
            is_element,
            space: None,
            at_start: true,
            breaks: Vec::new(),
            points: std::mem::take(&mut frame.points),
        });
    }

    fn open(&mut self, level: &Level) -> &mut Open {
        if self.frame().open.is_none() {
            self.open_paragraph(&level.block);
        }
        self.frame()
            .open
            .get_or_insert_with(|| unreachable_open(level))
    }

    /// Ends the paragraph that is open.
    pub(super) fn end_paragraph(&mut self) {
        let Some(mut open) = self.frame().open.take() else {
            return;
        };
        // The last end of a line is that of the paragraph.
        open.space = None;
        let is_line = open.breaks.pop();
        open.settle();
        let mut paragraph = open.paragraph;
        let is_blank = paragraph.text == [0xA0]
            && paragraph
                .runs
                .iter()
                .all(|run| matches!(run.content, Content::Text));
        if is_blank {
            // A space that only keeps the paragraph from being empty.
            paragraph.mark = paragraph.runs[0].props.clone();
            paragraph.text.clear();
            paragraph.runs.clear();
            for point in &mut paragraph.points {
                point.offset = 0;
            }
        } else if let (true, Some((_, props, _))) = (paragraph.is_empty(), is_line) {
            paragraph.mark = props;
        }
        let is_only_page = !open.is_element
            && paragraph.text == [chars::PAGE_BREAK]
            && paragraph.points.is_empty();
        self.last_block = if open.is_element { open.node } else { NONE };
        let frame = self.frame();
        if is_only_page {
            frame.begins_page = true;
            return;
        }
        frame.blocks.push(Arc::new(Content2::Paragraph(paragraph)));
    }

    /// Adds the text of a page.
    pub(super) fn add_text(&mut self, text: &str, level: &Level) {
        if level.look.is_space {
            // Word puts spaces that count into elements of their own.
            self.add_units(
                &text.replace(['\u{A0}', '\n', '\r'], " "),
                &level.look.run,
                level,
            );
            return;
        }
        if self.frame().fields.last() == Some(&true) {
            self.open(level).settle();
            let open = self.open(level);
            let wrap = level.wrap.clone();
            open.paragraph
                .push_units(text, &level.look.run, Content::Code, wrap);
            return;
        }
        let white = level.look.white;
        if white == White::Pre {
            let mut lines = text.split('\n');
            if let Some(first) = lines.next() {
                self.add_units(first.trim_end_matches('\r'), &level.look.run, level);
            }
            for line in lines {
                self.add_line_end(None, level);
                self.add_units(line.trim_end_matches('\r'), &level.look.run, level);
            }
            return;
        }
        let is_space = |char: char| matches!(char, ' ' | '\t' | '\n' | '\r' | '\u{C}');
        let mut rest = text;
        while !rest.is_empty() {
            let words = rest.trim_start_matches(is_space);
            if words.len() < rest.len() {
                let space = &rest[..rest.len() - words.len()];
                if white == White::Lines && space.contains('\n') {
                    for _ in 0..space.matches('\n').count() {
                        self.add_line_end(None, level);
                    }
                } else if let Some(open) = &mut self.frame().open {
                    if !open.at_start && open.space.is_none() {
                        open.space = Some((level.look.run.clone(), level.wrap.clone()));
                    }
                }
            }
            if words.is_empty() {
                return;
            }
            // Single spaces between words are as they will be.
            let bytes = words.as_bytes();
            let mut end = 0;
            while end < bytes.len() {
                if is_space(char::from(bytes[end])) {
                    let is_single = bytes[end] == b' '
                        && bytes
                            .get(end + 1)
                            .is_some_and(|next| !is_space(char::from(*next)));
                    if !is_single {
                        break;
                    }
                }
                end += 1;
            }
            self.add_units(&words[..end], &level.look.run, level);
            rest = &words[end..];
        }
    }

    /// Adds text in which every character counts.
    pub(super) fn add_units(&mut self, text: &str, props: &Arc<RunProps>, level: &Level) {
        if text.is_empty() {
            return;
        }
        let case = level.look.case;
        let symbols = level.look.symbols.clone();
        let wrap = level.wrap.clone();
        let is_office = self.kind.counts_lines;
        let open = self.open(level);
        let begins_word = open.at_start || open.space.is_some();
        open.settle();
        open.at_start = false;
        if let Some(font) = symbols {
            for char in text.chars() {
                let mut units = [0; 2];
                let unit = char.encode_utf16(&mut units)[0];
                let unit = match unit {
                    0xF000..=0xF0FF => unit,
                    unit => {
                        crate::rtf::western_byte(unit).map_or(unit, |byte| 0xF000 + u16::from(byte))
                    }
                };
                let symbol = Object::Symbol {
                    font: font.clone(),
                    unit,
                };
                open.paragraph.push_object(symbol, props, wrap.clone());
            }
            return;
        }
        let changed = match case {
            Case::AsIs => None,
            Case::Lower => Some(text.to_lowercase()),
            Case::Capitals => {
                let mut begins = begins_word;
                let mut out = String::with_capacity(text.len());
                for char in text.chars() {
                    if begins && char.is_alphabetic() {
                        out.extend(char.to_uppercase());
                    } else {
                        out.push(char);
                    }
                    begins = !(char.is_alphanumeric() || matches!(char, '\'' | '’'));
                }
                Some(out)
            }
        };
        let text = changed.as_deref().unwrap_or(text);
        let is_rtl = |char: char| matches!(char, '\u{590}'..='\u{8FF}' | '\u{FB1D}'..='\u{FEFC}');
        if !is_office && props.right_to_left.is_none() && text.contains(is_rtl) {
            // The looks of text from the right are others in word processors.
            let mut turned = RunProps::clone(props);
            turned.right_to_left = Some(true);
            let turned = Arc::new(turned);
            let mut rest = text;
            let mut is_turned = false;
            while !rest.is_empty() {
                let end = rest
                    .find(|char: char| char.is_alphanumeric() && is_rtl(char) != is_turned)
                    .unwrap_or(rest.len());
                let props = if is_turned { &turned } else { props };
                open.paragraph
                    .push_units(&rest[..end], props, Content::Text, wrap.clone());
                rest = &rest[end..];
                is_turned = !is_turned;
            }
            return;
        }
        let is_special = |char: char| matches!(char, '\u{2011}' | '\u{AD}' | '\u{FEFF}');
        if !text.contains(is_special) {
            open.paragraph.push_units(text, props, Content::Text, wrap);
            return;
        }
        let start = open.paragraph.text.len();
        for char in text.chars() {
            match char {
                '\u{2011}' => open.paragraph.text.push(chars::NO_BREAK_HYPHEN),
                '\u{AD}' => open.paragraph.text.push(chars::SOFT_HYPHEN),
                '\u{FEFF}' | '\u{FFFC}' => {}
                '\t' => open.paragraph.text.push(chars::TAB),
                char if u32::from(char) < 0x20 => {}
                char => {
                    let mut units = [0; 2];
                    let units = char.encode_utf16(&mut units);
                    open.paragraph.text.extend_from_slice(units);
                }
            }
        }
        let length = open.paragraph.text.len() - start;
        open.paragraph.push_run(length, props, Content::Text, wrap);
    }

    pub(super) fn add_object(&mut self, object: Object, props: &Arc<RunProps>, level: &Level) {
        let wrap = level.wrap.clone();
        let open = self.open(level);
        open.settle();
        open.at_start = false;
        open.paragraph.push_object(object, props, wrap);
    }

    fn add_line_end(&mut self, clear: Option<BreakClear>, level: &Level) {
        let (props, wrap) = (level.look.run.clone(), level.wrap.clone());
        let open = self.open(level);
        open.space = None;
        open.at_start = true;
        open.breaks.push((clear, props, wrap));
    }

    pub(super) fn add_break(&mut self, element: &Element<'_>, own: &Own, level: &Level) {
        let class = element.attr("class").unwrap_or("");
        if class.contains("Apple-interchange-newline") {
            self.ends_whole = true;
            return;
        }
        if own.is_section_break {
            return;
        }
        let unit = match own.before {
            Some(BreakKind::Page) => Some(chars::PAGE_BREAK),
            Some(BreakKind::Column) => Some(chars::COLUMN_BREAK),
            _ => None,
        };
        if let Some(unit) = unit {
            // The element itself begins no page.
            let (props, wrap) = (level.look.run.clone(), level.wrap.clone());
            let open = self.open(level);
            open.settle();
            open.at_start = true;
            open.paragraph.text.push(unit);
            open.paragraph.push_run(1, &props, Content::Text, wrap);
            return;
        }
        let clear = element
            .attr("clear")
            .and_then(|clear| BreakClear::parse(&clear.to_ascii_lowercase()))
            .filter(|clear| *clear != BreakClear::None);
        self.add_line_end(clear, level);
    }

    /// The mark of a paragraph in the pages of Word. The paragraph has no other text when there
    /// is a space in it.
    pub(super) fn add_mark(&mut self, text: &str, level: &Level) -> bool {
        if text.contains(|char: char| !char.is_whitespace()) {
            return false;
        }
        let run = level.look.run.clone();
        let open = self.open(level);
        open.settle_breaks();
        open.paragraph.mark = run;
        true
    }

    /// The marks of fields in the pages of Word.
    pub(super) fn field_part(&mut self, own: &Own, look: &Look, level: &Level) -> bool {
        let frame = self.frame();
        let object = match &*own.role {
            "field-begin" if frame.fields.len() < 20 => {
                frame.fields.push(true);
                Object::FieldBegin(FieldMark::default())
            }
            "field-separator" => {
                match frame.fields.last_mut() {
                    Some(is_code) if *is_code => *is_code = false,
                    _ => return true,
                }
                Object::FieldSeparator
            }
            "field-end" => {
                if frame.fields.pop().is_none() {
                    return true;
                }
                Object::FieldEnd
            }
            role => return role.starts_with("field-"),
        };
        self.add_object(object, &Arc::new((*look.run).clone()), level);
        true
    }

    /// The parts of forms: what they show.
    pub(super) fn add_control(&mut self, node: NodeId, element: &Element<'_>, level: &Level) {
        let value = element.attr("value").unwrap_or("");
        let is_checked = element.attr("checked").is_some();
        let text = if &*element.name == "select" {
            let options = self.tree.all_in(node).filter(|node| {
                self.tree
                    .element(*node)
                    .is_some_and(|element| &*element.name == "option")
            });
            let options: Vec<NodeId> = options.take(1000).collect();
            let is_selected = |node: &&NodeId| {
                let element = self.tree.element(**node);
                element.is_some_and(|element| element.attr("selected").is_some())
            };
            let shown = options.iter().find(is_selected).or(options.first());
            shown.map_or(String::new(), |node| self.tree.text_of(*node))
        } else {
            match &*element.attr("type").unwrap_or("text").to_ascii_lowercase() {
                "checkbox" => String::from(if is_checked { "☒" } else { "☐" }),
                "radio" => String::from(if is_checked { "◉" } else { "○" }),
                "hidden" | "image" | "file" | "password" | "range" | "color" => String::new(),
                _ => value.to_owned(),
            }
        };
        if !text.trim().is_empty() && self.is_wanted(node) {
            self.add_text(&text, level);
        }
    }

    /// Text with small text over it: each `rt` belongs to what is in front of it.
    pub(super) fn add_ruby(&mut self, node: NodeId, level: &Level) -> bool {
        let tree = self.tree;
        let mut pairs: Vec<(String, String)> = vec![Default::default()];
        for child in tree.children(node) {
            let (name, text) = match &tree.nodes[child as usize].kind {
                Kind::Text(text) => ("", text.to_string()),
                Kind::Element(element) => (&*element.name, tree.text_of(child)),
            };
            let text = text.trim();
            let last = pairs.len() - 1;
            match name {
                "rp" => {}
                "rt" => {
                    pairs[last].1 = text.to_owned();
                    pairs.push(Default::default());
                }
                "rtc" => return false,
                _ => pairs[last].0.push_str(text),
            }
        }
        if !self.is_wanted(node) {
            return true;
        }
        let size = super::side::half_points(level.look.size);
        let base_props = &level.look.run;
        let small = (size / 2).max(2);
        let text_props = Arc::new(RunProps {
            size: Some(small),
            ..(**base_props).clone()
        });
        for (base, text) in pairs {
            if text.is_empty() || base.is_empty() {
                self.add_text(&base, level);
                continue;
            }
            let look = crate::exchange::RubyLook {
                alignment: "distributeSpace",
                size: small,
                raise: size - 2,
                base_size: size,
            };
            let base = vec![(base.into(), base_props.clone())];
            let text = vec![(text.into(), text_props.clone())];
            let ruby = crate::exchange::ruby(&self.document, base, text, &look);
            self.add_object(Object::Ruby(ruby), base_props, level);
        }
        true
    }
}

/// A paragraph for text that has none; there always is one.
fn unreachable_open(level: &Level) -> Open {
    Open {
        paragraph: Paragraph::default(),
        node: level.block.node,
        is_element: false,
        space: None,
        at_start: true,
        breaks: Vec::new(),
        points: Vec::new(),
    }
}

/// Makes the element of a line across the page a paragraph with a line below it.
pub(super) fn make_rule(block: &mut Block, own: &Own, element: &Element<'_>) {
    let size = element
        .attr("size")
        .and_then(|size| size.trim().parse::<f64>().ok())
        .or(match own.height {
            Some(super::look::Size::Points(points)) => Some(points / 0.75),
            _ => None,
        })
        .unwrap_or(1.0);
    let color = element
        .attr("color")
        .and_then(crate::html::css::color::parse_old)
        .or(own.back)
        .map_or(Color::Auto, Color::Rgb);
    let stated = (0..4)
        .filter_map(|side| own.border(side))
        .find(Border::is_visible);
    let mut border = stated.unwrap_or(Border {
        size: (size * 6.0).clamp(4.0, 48.0) as u16,
        color,
        ..Border::single(4, color)
    });
    border.space = 1;
    let props = Arc::make_mut(&mut block.props);
    props.borders = Some(Arc::new(ParagraphBorders {
        bottom: Some(border),
        ..ParagraphBorders::default()
    }));
    block.is_seen = true;
}
