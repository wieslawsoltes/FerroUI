//! Paragraphs: their properties, and everything in their text.

use super::chars::{flag, plain_text, text, word, CharWords, SHADED_PARAGRAPH};
use super::{Open, Writer};
use crate::content::*;
use crate::props::*;
use crate::resolve::{CellFormat, ParagraphFormat};
use crate::rtf::words::{self, word_of};
use crate::{LevelSuffix, Str};
use ferroui_openxml::{Element, Ns};
use std::rc::Rc;
use std::sync::Arc;

/// What a paragraph ends with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum End {
    Paragraph,
    /// The end of the story, which ends the paragraph too.
    Nothing,
    Cell,
    Section,
}

/// A note whose mark is the text behind it.
pub(super) struct PendingNote {
    endnote: bool,
    story: StoryId,
}

impl Writer<'_> {
    pub(super) fn paragraph(
        &mut self,
        paragraph: &Paragraph,
        cell: Option<&Arc<CellFormat>>,
        depth: usize,
        end: End,
    ) {
        let format = self.resolver.paragraph(&paragraph.props, cell);
        if let Some((list, level)) = format.list {
            self.list_text(paragraph, &format, list, level);
        }
        let words = self.paragraph_words(&format);
        let mut start = String::from("\\pard\\plain ");
        if let Some(change) = &paragraph.props.change {
            // Before the other words, because a space behind a group is text.
            self.old_paragraph(&mut start, change, cell);
        }
        start.push_str(&words);
        if depth > 0 {
            start.push_str("\\intbl");
        }
        word(&mut start, "itap", depth as i32);
        self.out.push_str(&start);
        self.current = (self.current.0 + 1, start);
        self.out.push(' ');

        let first_link = self.open.len();
        let mut points = paragraph.points.iter().peekable();
        for (start, run) in paragraph.spans() {
            let run_end = start + run.length as usize;
            let mut from = start;
            while from < run_end {
                while let Some(point) = points.next_if(|point| point.offset as usize <= from) {
                    self.point(&point.kind);
                }
                let to = points
                    .peek()
                    .map_or(run_end, |point| (point.offset as usize).min(run_end));
                self.run(run, &paragraph.text[from..to], &format);
                from = to;
            }
        }
        for point in points {
            self.point(&point.kind);
        }
        self.end_note_mark();
        self.end_links(first_link);
        if let Some(from) = self.ends_from {
            self.close_open(from);
        }

        let base = self.base_of(&paragraph.mark.style, &format);
        let mark = self.resolver.run(&paragraph.mark, &format);
        let mark = self.char_words(&mark, &base);
        let end = match end {
            End::Nothing => return,
            End::Paragraph => "\\par ",
            End::Cell if depth > 1 => "\\nestcell{\\nonesttables\\par }",
            End::Cell => "\\cell ",
            End::Section => "\\sect ",
        };
        self.out.push('{');
        self.out.push_str(&mark.words);
        let mut out = std::mem::take(&mut self.out);
        self.revisions(&mut out, paragraph.mark_revisions.iter().map(|own| &**own));
        self.out = out;
        self.out.push_str(end);
        self.out.push_str("}\r\n");
    }

    /// The number of a paragraph as text, for programs that know no lists.
    fn list_text(
        &mut self,
        paragraph: &Paragraph,
        format: &Arc<ParagraphFormat>,
        list: i32,
        level: u8,
    ) {
        let label = self.counters.label(&self.resolver, list, level);
        let label = label.unwrap_or_default();
        let mark = self.resolver.number(&paragraph.mark, format);
        let words = match mark {
            Some(mark) => self.all_chars(&mark, &RunProps::default()),
            None => CharWords::default(),
        };
        let numbering = &self.document.numbering;
        let level = numbering.level(list, level, &self.document.styles);
        self.out.push_str("{\\listtext\\pard\\plain ");
        if !words.words.is_empty() {
            self.out.push_str(&words.words);
            self.out.push(' ');
        }
        let units: Vec<u16> = label.encode_utf16().collect();
        text(&mut self.out, &units, &words);
        self.out
            .push_str(match level.map(|(level, _)| level.suffix) {
                Some(LevelSuffix::Space) => " ",
                Some(LevelSuffix::Nothing) => "",
                _ => "\\tab",
            });
        self.out.push('}');
    }

    /// The words for the effective properties of a paragraph.
    fn paragraph_words(&mut self, format: &Arc<ParagraphFormat>) -> Rc<str> {
        let key = Arc::as_ptr(format) as usize;
        if let Some(known) = self.paragraphs.get(&key) {
            return known.clone();
        }
        let style = self.resolver.paragraph_style(&format.props).clone();
        let mut out = String::new();
        if let Some(number) = self.paragraph_style(&style) {
            word(&mut out, "s", number);
        }
        self.add_paragraph(&mut out, &format.props);
        match format.list {
            Some((list, level)) => {
                if let Some(number) = self.list_number(list) {
                    word(&mut out, "ls", number);
                    word(&mut out, "ilvl", i32::from(level));
                }
            }
            None => {
                let styled = Arc::new(ParagraphProps {
                    style: Some(style),
                    ..ParagraphProps::default()
                });
                if self.resolver.paragraph(&styled, None).list.is_some() {
                    word(&mut out, "ls", 0);
                }
            }
        }
        let words: Rc<str> = out.into();
        self.paragraphs.insert(key, words.clone());
        words
    }

    /// The words for properties of a paragraph, without its style and its list.
    pub(super) fn add_paragraph(&mut self, out: &mut String, props: &ParagraphProps) {
        let is_mirrored = props.right_to_left == Some(true);
        flag(out, if is_mirrored { "rtlpar" } else { "ltrpar" });
        // Left and right are the sides of the page here.
        let alignment = match props.justification.unwrap_or(Justification::Start) {
            Justification::Start | Justification::NumTab if is_mirrored => Justification::End,
            Justification::NumTab => Justification::Start,
            Justification::End if is_mirrored => Justification::Start,
            other => other,
        };
        flag(out, word_of(words::ALIGNMENTS, alignment).unwrap_or("ql"));
        let number = |value: Option<i32>| value.unwrap_or(0);
        let (start, end) = (number(props.indent_start), number(props.indent_end));
        let (left, right) = if is_mirrored {
            (end, start)
        } else {
            (start, end)
        };
        word(out, "fi", number(props.first_line));
        word(out, "li", left);
        word(out, "ri", right);
        word(out, "lin", start);
        word(out, "rin", end);
        for (value, name) in [
            (props.first_line_chars, "cufi"),
            (props.indent_start_chars, "culi"),
            (props.indent_end_chars, "curi"),
            (props.before_lines, "lisb"),
            (props.after_lines, "lisa"),
        ] {
            if let Some(value) = value.filter(|value| *value != 0) {
                word(out, name, value);
            }
        }
        for (value, auto, name, auto_name) in [
            (props.before, props.before_auto, "sb", "sbauto"),
            (props.after, props.after_auto, "sa", "saauto"),
        ] {
            word(out, name, number(value));
            if auto == Some(true) {
                word(out, auto_name, 1);
            }
        }
        let line = props.line.filter(|line| *line != 0);
        let (line, is_multiple) = match (line, props.line_rule.unwrap_or(LineRule::Auto)) {
            (None, _) => (240, 1),
            (Some(line), LineRule::Auto) => (line, 1),
            (Some(line), LineRule::AtLeast) => (line.abs(), 0),
            (Some(line), LineRule::Exact) => (-line.abs(), 0),
        };
        word(out, "sl", line);
        word(out, "slmult", is_multiple);
        let on = |value: Option<bool>| value == Some(true);
        for (value, name) in [
            (on(props.keep_next), "keepn"),
            (on(props.keep_lines), "keep"),
            (on(props.page_break_before), "pagebb"),
            (props.widow_control != Some(false), "widctlpar"),
            (props.widow_control == Some(false), "nowidctlpar"),
            (on(props.suppress_line_numbers), "noline"),
            (on(props.contextual_spacing), "contextualspace"),
            (on(props.mirror_indents), "indmirror"),
            (on(props.suppress_overlap), "absnoovrlp1"),
            (props.snap_to_grid == Some(false), "nosnaplinegrid"),
            (props.word_wrap == Some(false), "nocwrap"),
            (props.overflow_punctuation == Some(false), "nooverflow"),
            (on(props.top_line_punctuation), "toplinepunct"),
            (props.auto_space_letters != Some(false), "aspalpha"),
            (props.auto_space_digits != Some(false), "aspnum"),
            (props.adjust_right_indent != Some(false), "adjustright"),
        ] {
            if value {
                flag(out, name);
            }
        }
        if props.suppress_hyphens == Some(true) {
            word(out, "hyphpar", 0);
        }
        let alignment = match props.text_alignment.unwrap_or(TextAlignment::Auto) {
            TextAlignment::Auto => "faauto",
            TextAlignment::Top => "fahang",
            TextAlignment::Center => "facenter",
            TextAlignment::Baseline => "faroman",
            TextAlignment::Bottom => "favar",
        };
        flag(out, alignment);
        if let Some(level) = props.outline_level.filter(|level| *level < 9) {
            word(out, "outlinelevel", i32::from(level));
        }
        if let Some(borders) = &props.borders {
            for (border, name) in [
                (&borders.top, "brdrt"),
                (&borders.left, "brdrl"),
                (&borders.bottom, "brdrb"),
                (&borders.right, "brdrr"),
                (&borders.between, "brdrbtw"),
                (&borders.bar, "brdrbar"),
            ] {
                if let Some(border) = border.as_ref().filter(|border| border.is_visible()) {
                    flag(out, name);
                    self.border(out, border);
                }
            }
        }
        if let Some(shading) = &props.shading {
            self.shading(out, shading, &SHADED_PARAGRAPH);
        }
        for tab in props.tabs.iter().flatten() {
            if let Some(leader) = word_of(words::TAB_LEADERS, tab.leader) {
                flag(out, leader);
            }
            if let Some(kind) = word_of(words::TAB_KINDS, tab.kind) {
                flag(out, kind);
            }
            match tab.kind {
                TabKind::Clear => {}
                TabKind::Bar => word(out, "tb", tab.position),
                TabKind::Number => word(out, "jclisttab\\tx", tab.position),
                _ => word(out, "tx", tab.position),
            }
        }
        match props.text_direction {
            Some(TextDirection::TbRl) => flag(out, "frmtxtbrl"),
            Some(TextDirection::BtLr) => flag(out, "frmtxbtlr"),
            Some(TextDirection::LrTbV) => flag(out, "frmtxlrtbv"),
            Some(TextDirection::TbRlV | TextDirection::TbLrV) => flag(out, "frmtxtbrlv"),
            _ => {}
        }
        if let Some(frame) = &props.frame {
            add_frame(out, frame);
        }
    }

    fn old_paragraph(
        &mut self,
        out: &mut String,
        change: &PropertyChange<ParagraphProps>,
        cell: Option<&Arc<CellFormat>>,
    ) {
        let (author, date) = self.author(&change.author);
        let format = self.resolver.paragraph(&change.old, cell);
        let words = self.paragraph_words(&format);
        word(out, "prauth", author);
        word(out, "prdate", date);
        out.push_str("{\\*\\oldpprops ");
        out.push_str(&words);
        out.push('}');
    }

    fn point(&mut self, kind: &PointKind) {
        let named = |writer: &mut Self, word: &str, name: &str| {
            writer.out.push_str("{\\*");
            flag(&mut writer.out, word);
            writer.out.push(' ');
            plain_text(&mut writer.out, name);
            writer.out.push('}');
        };
        match kind {
            PointKind::BookmarkStart { id, name, columns } => {
                self.bookmarks.insert(*id, name.clone());
                match columns {
                    Some((first, last)) => {
                        let word = format!("bkmkstart\\bkmkcolf{first}\\bkmkcoll{last}");
                        named(self, &word, name);
                    }
                    None => named(self, "bkmkstart", name),
                }
            }
            PointKind::BookmarkEnd { id } => {
                if let Some(name) = self.bookmarks.remove(id) {
                    named(self, "bkmkend", &name);
                }
            }
            PointKind::CommentStart { id } => named(self, "atrfstart", &id.to_string()),
            PointKind::CommentEnd { id } => named(self, "atrfend", &id.to_string()),
            PointKind::MoveStart { from, id, name, .. } => {
                self.moves.insert(*id, name.clone());
                named(self, if *from { "mvfmf" } else { "mvtof" }, name);
            }
            PointKind::MoveEnd { from, id } => {
                if let Some(name) = self.moves.remove(id) {
                    named(self, if *from { "mvfml" } else { "mvtol" }, &name);
                }
            }
            PointKind::PermissionStart { .. }
            | PointKind::PermissionEnd { .. }
            | PointKind::Other(_) => {}
        }
    }

    /// Whether the text that comes is the code of a field.
    fn in_code(&self) -> bool {
        self.open
            .iter()
            .any(|open| matches!(open, Open::Field { in_code: true, .. }))
    }

    fn run(&mut self, run: &Run, units: &[u16], format: &Arc<ParagraphFormat>) {
        let link =
            Wrap::chain(run.wrap.as_ref()).find(|wrap| matches!(wrap.kind, WrapKind::Hyperlink(_)));
        let address = link.map_or(0, |link| Arc::as_ptr(link) as usize);
        let current = self.open.iter().rev().find_map(|open| match open {
            Open::Link { address, .. } => Some(*address),
            Open::Field { .. } => None,
        });
        let props = self.resolver.run(&run.props, format);
        let base = self.base_of(&run.props.style, format);
        let words = self.char_words(&props, &base);
        if current.unwrap_or(0) != address {
            if let Some(Open::Link { is_done, .. }) = self
                .open
                .iter_mut()
                .rev()
                .find(|open| matches!(open, Open::Link { is_done: false, .. }))
            {
                *is_done = true;
            }
            self.drop_done();
            let link = link.and_then(|link| match &link.kind {
                WrapKind::Hyperlink(link) => Some(link),
                _ => None,
            });
            if let Some(link) = link.filter(|_| !self.in_code()) {
                self.out.push_str("{\\field{\\*\\fldinst {");
                self.out.push_str(&words.words);
                self.out.push(' ');
                plain_text(&mut self.out, &link_code(link));
                self.out.push_str("}}{\\fldrslt ");
                self.open.push(Open::Link {
                    address,
                    is_done: false,
                    paragraph: self.current.0,
                });
            }
        }
        match &run.content {
            Content::Object(object) => self.object(object, run, &words),
            Content::Code if !self.in_code() => {}
            _ => {
                self.start_run(run, &words);
                text(&mut self.out, units, &words);
                self.out.push('}');
                self.end_note_mark();
            }
        }
    }

    /// Starts a group with the formatting of a run.
    fn start_run(&mut self, run: &Run, words: &CharWords) {
        self.out.push('{');
        self.out.push_str(&words.words);
        if let Some(fit) = words.fit {
            let goes_on = self.fit == Some(fit.id);
            word(
                &mut self.out,
                "fittext",
                if goes_on { -1 } else { fit.width },
            );
        }
        self.fit = words.fit.map(|fit| fit.id);
        let mut out = std::mem::take(&mut self.out);
        self.revisions(&mut out, Wrap::revisions(run.wrap.as_ref()));
        self.out = out;
        self.out.push(' ');
    }

    fn object(&mut self, object: &Object, run: &Run, words: &CharWords) {
        let simple = match object {
            Object::FieldBegin(mark) => {
                self.out.push_str("{\\field");
                if mark.dirty {
                    self.out.push_str("\\flddirty");
                }
                if mark.locked {
                    self.out.push_str("\\fldlock");
                }
                self.out.push_str("{\\*\\fldinst ");
                for data in &mark.data {
                    self.form_field(data);
                }
                self.open.push(Open::Field {
                    in_code: true,
                    has_ended: false,
                    paragraph: self.current.0,
                });
                return;
            }
            Object::FieldSeparator => {
                self.close_open_links();
                if let Some(Open::Field { in_code, .. }) = self.open.last_mut() {
                    if *in_code {
                        *in_code = false;
                        self.out.push_str("}{\\fldrslt ");
                    }
                }
                return;
            }
            Object::FieldEnd => {
                self.close_open_links();
                let field = self.open.iter_mut().rev().find(|open| {
                    matches!(
                        open,
                        Open::Field {
                            has_ended: false,
                            ..
                        }
                    )
                });
                if let Some(Open::Field { has_ended, .. }) = field {
                    *has_ended = true;
                }
                self.drop_done();
                return;
            }
            Object::Note {
                endnote,
                story,
                custom_mark,
            } => {
                self.end_note_mark();
                let note = PendingNote {
                    endnote: *endnote,
                    story: *story,
                };
                self.start_run(run, words);
                if *custom_mark {
                    self.out.push('}');
                    self.note_mark = Some(note);
                } else {
                    self.out.push_str("\\chftn ");
                    self.note(&note);
                    self.out.push('}');
                }
                return;
            }
            Object::Comment { id } => {
                self.start_run(run, words);
                self.comment(*id);
                self.out.push('}');
                return;
            }
            Object::Drawing(drawing) => {
                self.start_run(run, words);
                self.drawing(drawing);
                self.out.push('}');
                return;
            }
            Object::Equation(equation) => {
                self.start_run(run, words);
                self.out.push_str("{\\mmath");
                crate::rtf::math::write(&equation.element, &mut self.out, &|text, out| {
                    plain_text(out, text);
                });
                self.out.push_str("}}");
                return;
            }
            Object::Ruby(ruby) => {
                self.start_run(run, words);
                self.ruby(ruby);
                self.out.push('}');
                return;
            }
            Object::Symbol { font, unit } => {
                self.start_run(run, words);
                let font = self.font(&FontRef::Name(font.clone()));
                word(&mut self.out, "f", font);
                self.out.push(' ');
                text(&mut self.out, &[*unit], &CharWords::default());
                self.out.push('}');
                return;
            }
            Object::Tab {
                alignment,
                base,
                leader,
            } => {
                let leader = match leader {
                    TabLeader::None => "\\ptablnone",
                    TabLeader::Hyphen => "\\ptablminus",
                    TabLeader::Underscore | TabLeader::Heavy => "\\ptabluscore",
                    TabLeader::MiddleDot => "\\ptablmdot",
                    TabLeader::Dot => "\\ptabldot",
                };
                let base = match base {
                    TabBase::Margin => "\\pmartab",
                    TabBase::Indent => "\\pindtab",
                };
                let alignment = match alignment {
                    TabAlignment::Left => "ql",
                    TabAlignment::Center => "qc",
                    TabAlignment::Right => "qr",
                };
                format!("{leader}{base}{alignment} ")
            }
            Object::Break(clear) => {
                let number = match clear {
                    BreakClear::None => 0,
                    BreakClear::Left => 1,
                    BreakClear::Right => 2,
                    BreakClear::All => 3,
                };
                format!("\\lbr{number}\\line ")
            }
            Object::NoteNumber { .. } => "\\chftn ".into(),
            Object::CommentNumber => "\\chatn ".into(),
            Object::Separator => "\\chftnsep ".into(),
            Object::ContinuationSeparator => "\\chftnsepc ".into(),
            Object::Value(kind) => match kind {
                ValueKind::PageNumber => "\\chpgn ",
                _ => "\\chdate ",
            }
            .into(),
            Object::Other(_) => return,
        };
        self.start_run(run, words);
        self.out.push_str(&simple);
        self.out.push('}');
    }

    /// Writes the note whose mark was written just now.
    pub(super) fn end_note_mark(&mut self) {
        if let Some(note) = self.note_mark.take() {
            self.out.push_str("{\\super ");
            self.note(&note);
            self.out.push('}');
        }
    }

    fn note(&mut self, note: &PendingNote) {
        let Some(story) = self.document.story(note.story).cloned() else {
            return;
        };
        self.out.push_str(if note.endnote {
            "{\\footnote\\ftnalt "
        } else {
            "{\\footnote "
        });
        self.story(&story, End::Nothing);
        self.out.push('}');
    }

    fn comment(&mut self, id: u32) {
        let Some(comment) = self.document.comment(id) else {
            return;
        };
        let Some(story) = self.document.story(comment.story).cloned() else {
            return;
        };
        let date = comment
            .author
            .date
            .as_deref()
            .and_then(crate::rtf::read::pack_date);
        let parent = comment
            .parent
            .and_then(|parent| self.comments.iter().position(|known| *known == parent));
        let parent = parent.map(|parent| parent as i64 - self.comments.len() as i64);
        self.comments.push(id);
        let out = &mut self.out;
        out.push_str("{\\*\\atnid ");
        plain_text(out, comment.initials.as_deref().unwrap_or_default());
        out.push_str("}{\\*\\atnauthor ");
        plain_text(out, &comment.author.name);
        out.push_str("}\\chatn {\\*\\annotation{\\*\\atnref ");
        out.push_str(&id.to_string());
        out.push('}');
        for (word, value) in [("atndate", date.map(i64::from)), ("atnparent", parent)] {
            if let Some(value) = value {
                out.push_str(&format!("{{\\*\\{word} {value}}}"));
            }
        }
        self.story(&story, End::Nothing);
        self.out.push('}');
    }

    /// Small text over other text is a field in files of this kind.
    fn ruby(&mut self, ruby: &Ruby) {
        let join = |parts: &[(Arc<str>, Arc<RunProps>)]| -> String {
            parts.iter().map(|(text, _)| &**text).collect()
        };
        let (base, over) = (join(&ruby.base), join(&ruby.text));
        let alignment = match &*ruby.alignment {
            "center" => 0,
            "distributeLetter" => 1,
            "distributeSpace" => 2,
            "left" => 3,
            "right" => 4,
            _ => 2,
        };
        let font = ruby
            .text
            .first()
            .and_then(|(_, props)| props.font_east_asia.as_ref())
            .map_or_else(|| Str::from("MS Mincho"), |font| self.resolver.font(font));
        let code = format!(
            "EQ \\* jc{alignment} \\* \"Font:{font}\" \\* hps{} \\o\\ad(\\s\\up {}({over}),{base})",
            ruby.size,
            (ruby.raise + 1) / 2,
        );
        self.out.push_str("{\\field{\\*\\fldinst {");
        plain_text(&mut self.out, &code);
        self.out.push_str("}}{\\fldrslt }}");
    }

    /// The properties of a form field.
    fn form_field(&mut self, data: &Element) {
        if &*data.local != "ffData" {
            return;
        }
        let value =
            |element: &Element, name: &str| element.child_val(Ns::W, name).map(str::to_owned);
        let out = &mut self.out;
        let text = |out: &mut String, name: &str, text: Option<String>| {
            if let Some(text) = text.filter(|text| !text.is_empty()) {
                out.push_str("{\\*");
                flag(out, name);
                out.push(' ');
                plain_text(out, &text);
                out.push('}');
            }
        };
        out.push_str("{\\*\\formfield{");
        let number = |element: &Element, name: &str| {
            value(element, name).and_then(|number| number.parse::<i32>().ok())
        };
        let switch = |element: &Element, name: &str| {
            let own = element.child(Ns::W, name)?;
            Some(i32::from(ferroui_openxml::units::on_off(own.attr("val"))))
        };
        if let Some(check) = data.child(Ns::W, "checkBox") {
            word(out, "fftype", 1);
            word(out, "ffres", switch(check, "checked").unwrap_or(25));
            word(out, "ffhps", number(check, "size").unwrap_or(20));
            word(out, "ffdefres", switch(check, "default").unwrap_or(0));
        } else if let Some(list) = data.child(Ns::W, "ddList") {
            word(out, "fftype", 2);
            word(out, "ffhaslistbox", 1);
            word(out, "ffres", number(list, "result").unwrap_or(0));
            word(out, "ffdefres", number(list, "default").unwrap_or(0));
            for item in list.children_named(Ns::W, "listEntry") {
                text(out, "ffl", item.attr("val").map(str::to_owned));
            }
        } else {
            word(out, "fftype", 0);
            if let Some(input) = data.child(Ns::W, "textInput") {
                if let Some(length) = number(input, "maxLength") {
                    word(out, "ffmaxlen", length);
                }
                text(out, "ffdeftext", value(input, "default"));
                text(out, "ffformat", value(input, "format"));
            }
        }
        text(out, "ffname", value(data, "name"));
        out.push_str("}}");
    }

    /// Ends the links that were opened since there were `from` groups open.
    fn end_links(&mut self, from: usize) {
        for open in self.open.iter_mut().skip(from) {
            if let Open::Link { is_done, .. } = open {
                *is_done = true;
            }
        }
        self.close_open_links();
        self.drop_done();
    }

    /// Ends a link that is the innermost group.
    fn close_open_links(&mut self) {
        while let Some(Open::Link { .. }) = self.open.last() {
            self.close_last();
        }
    }

    /// Closes the groups of what has ended, from the innermost on.
    fn drop_done(&mut self) {
        while let Some(
            Open::Link { is_done: true, .. }
            | Open::Field {
                has_ended: true, ..
            },
        ) = self.open.last()
        {
            self.close_last();
        }
    }

    /// Ends everything that was opened since there were `from` groups open.
    pub(super) fn close_open(&mut self, from: usize) {
        while self.open.len() > from {
            self.close_last();
        }
    }

    fn close_last(&mut self) {
        let Some(Open::Link { paragraph, .. } | Open::Field { paragraph, .. }) = self.open.pop()
        else {
            return;
        };
        self.out.push_str("}}");
        if paragraph != self.current.0 {
            // Behind the group the properties are those of the paragraph it started in.
            self.out.push_str(&self.current.1);
            self.out.push(' ');
        }
    }
}

/// The code of the field for a link.
pub(super) fn link_code(link: &Hyperlink) -> String {
    let quoted = |text: &str| text.replace('\\', "\\\\").replace('"', "\\\"");
    let mut code = "HYPERLINK".to_owned();
    if let Some(target) = &link.target {
        code.push_str(&format!(" \"{}\"", quoted(target)));
    }
    for (switch, value) in [
        ("l", link.anchor.as_ref().or(link.location.as_ref())),
        ("o", link.tooltip.as_ref()),
        ("t", link.frame.as_ref()),
    ] {
        if let Some(value) = value {
            code.push_str(&format!(" \\{switch} \"{}\"", quoted(value)));
        }
    }
    code.push(' ');
    code
}

fn add_frame(out: &mut String, frame: &Frame) {
    if let Some(drop) = frame.drop_cap.filter(|drop| *drop != DropCap::None) {
        word(out, "dropcapli", frame.lines.unwrap_or(3));
        word(out, "dropcapt", if drop == DropCap::Drop { 1 } else { 2 });
    }
    if let Some(width) = frame.width {
        word(out, "absw", width);
    }
    if let Some(height) = frame.height {
        let is_exact = frame.height_rule == Some(LineRule::Exact);
        word(out, "absh", if is_exact { -height } else { height });
    }
    match frame.horizontal_anchor {
        Some(HorizontalAnchor::Margin) => flag(out, "phmrg"),
        Some(HorizontalAnchor::Page) => flag(out, "phpg"),
        _ => flag(out, "phcol"),
    }
    match frame.vertical_anchor {
        Some(VerticalAnchor::Margin) => flag(out, "pvmrg"),
        Some(VerticalAnchor::Page) => flag(out, "pvpg"),
        // Word leaves the name of the margin out.
        None if frame.y.is_some() || frame.y_align.is_some() => flag(out, "pvmrg"),
        _ => flag(out, "pvpara"),
    }
    add_place(out, "", (frame.x, frame.x_align), (frame.y, frame.y_align));
    if let Some(space) = frame.horizontal_space {
        word(out, "dfrmtxtx", space);
    }
    if let Some(space) = frame.vertical_space {
        word(out, "dfrmtxty", space);
    }
    match frame.wrap {
        Some(FrameWrap::NotBeside) => flag(out, "nowrap"),
        Some(FrameWrap::None) => flag(out, "overlay"),
        Some(FrameWrap::Tight) => flag(out, "wraptight"),
        Some(FrameWrap::Through) => flag(out, "wrapthrough"),
        Some(FrameWrap::Around) => flag(out, "wraparound"),
        Some(FrameWrap::Auto) => flag(out, "wrapdefault"),
        None => {}
    }
    if frame.anchor_lock {
        word(out, "abslock", 1);
    }
}

/// Where a frame or a table with text around it is. The words of tables start with a `t`.
pub(super) fn add_place(
    out: &mut String,
    prefix: &str,
    x: (Option<i32>, Option<AnchorAlign>),
    y: (Option<i32>, Option<AnchorAlign>),
) {
    for (axis, (offset, align)) in [("posx", x), ("posy", y)] {
        let suffix = match align {
            Some(AnchorAlign::Left) => "l",
            Some(AnchorAlign::Center) => "c",
            Some(AnchorAlign::Right) => "r",
            Some(AnchorAlign::Inside) if axis == "posx" => "i",
            Some(AnchorAlign::Outside) if axis == "posx" => "o",
            Some(AnchorAlign::Inside) => "in",
            Some(AnchorAlign::Outside) => "out",
            Some(AnchorAlign::Inline) => "il",
            Some(AnchorAlign::Top) => "t",
            Some(AnchorAlign::Bottom) => "b",
            None => {
                if let Some(offset) = offset {
                    let axis = match axis {
                        "posx" if offset < 0 => "posnegx",
                        "posy" if offset < 0 => "posnegy",
                        axis => axis,
                    };
                    word(out, &format!("{prefix}{axis}"), offset);
                }
                continue;
            }
        };
        flag(out, &format!("{prefix}{axis}{suffix}"));
    }
}
