//! What is in the lines of a paragraph.

use super::{css, escape, note_name, PendingNote, Writer};
use crate::chars;
use crate::content::*;
use crate::html::math;
use crate::html::symbols::{is_symbol_font, to_unicode};
use crate::props::*;
use crate::resolve::ParagraphFormat;
use crate::{Document, NumberFormat, Str};
use rustc_hash::FxHashSet;
use std::fmt::Write;
use std::rc::Rc;
use std::sync::Arc;

/// Fields in fields.
const MAX_FIELDS: usize = 30;

/// The tags around text with the same looks.
#[derive(Debug, Default)]
pub(super) struct RunLook {
    open: String,
    close: String,
}

/// A field that has begun and not ended.
#[derive(Clone, Debug)]
struct Field {
    in_code: bool,
    /// The code as text, and as the page has it for Word with the fields in it.
    code: String,
    words: String,
    link: Option<Rc<Link>>,
    /// What a check box or a list of a form shows, as long as no text came for it.
    form: Option<String>,
}

#[derive(Debug, Default)]
pub(super) struct Fields(Vec<Field>);

/// The elements around some text by their address, with the link and the revision in them.
type KnownWrap = (*const Wrap, Option<Rc<Link>>, Option<Revision>);

#[derive(Debug, Default, PartialEq, Eq)]
struct Link {
    address: String,
    title: String,
    frame: String,
}

/// What is open while the text of a paragraph is written.
struct Place<'p> {
    paragraph: &'p Paragraph,
    format: &'p Arc<ParagraphFormat>,
    /// The run that is written.
    index: usize,
    revision: Option<Revision>,
    link: Option<Rc<Link>>,
    /// What the text in the link starts from.
    link_base: Option<Arc<RunProps>>,
    look: Option<Rc<RunLook>>,
    /// A space here would not be seen.
    after_space: bool,
    /// Where the last space is that could turn out to be at the end of a line.
    space_at: usize,
    /// The last thing was the end of a line.
    after_break: bool,
    has_text: bool,
}

/// The bookmarks that links and the codes of fields name.
pub(super) fn link_targets(document: &Document) -> FxHashSet<Str> {
    let mut targets = FxHashSet::default();
    for (_, story) in document.stories() {
        story.visit_paragraphs(&mut |paragraph| {
            let mut last: Option<&Arc<Wrap>> = None;
            let mut code: Vec<u16> = Vec::new();
            let mut at = 0;
            for run in &paragraph.runs {
                let end = (at + run.length as usize).min(paragraph.text.len());
                if let Some(wrap) = &run.wrap {
                    if last.is_none_or(|last| !Arc::ptr_eq(last, wrap)) {
                        if let Some(Hyperlink {
                            anchor: Some(anchor),
                            ..
                        }) = Wrap::hyperlink(Some(wrap))
                        {
                            targets.insert(anchor.clone());
                        }
                        last = Some(wrap);
                    }
                }
                if matches!(run.content, Content::Code) {
                    code.extend_from_slice(&paragraph.text[at..end]);
                } else if !code.is_empty() && !matches!(run.content, Content::Text) {
                    add_targets(&code, &mut targets);
                    code.clear();
                }
                if let Some(Object::Drawing(drawing)) = run.content.object().map(|own| &**own) {
                    let link = document.drawing_link(drawing);
                    targets.extend(link.and_then(|link| link.anchor));
                }
                at = end;
            }
            add_targets(&code, &mut targets);
        });
    }
    targets
}

fn add_targets(code: &[u16], targets: &mut FxHashSet<Str>) {
    let code = String::from_utf16_lossy(code);
    if let Some(Link { address, .. }) = link_of(&code) {
        if let Some(anchor) = address.strip_prefix('#') {
            targets.insert(anchor.into());
        }
    }
}

/// The words of the code of a field: quotes hold words together.
fn code_words(code: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let (mut in_quotes, mut is_word) = (false, false);
    let mut chars = code.chars();
    while let Some(char) = chars.next() {
        match char {
            '"' | '“' | '”' => {
                in_quotes = !in_quotes;
                is_word = true;
            }
            '\\' if in_quotes => word.extend(chars.next()),
            char if char.is_whitespace() && !in_quotes => {
                if std::mem::take(&mut is_word) {
                    words.push(std::mem::take(&mut word));
                }
            }
            char => {
                word.push(char);
                is_word = true;
            }
        }
    }
    if is_word {
        words.push(word);
    }
    words
}

/// Where the code of a field leads, if it is a link.
fn link_of(code: &str) -> Option<Link> {
    let words = code_words(code);
    let mut words = words.into_iter();
    let mut link = Link::default();
    if !words.next()?.eq_ignore_ascii_case("HYPERLINK") {
        return None;
    }
    while let Some(word) = words.next() {
        match &*word.to_ascii_lowercase() {
            "\\l" => {
                link.address.push('#');
                link.address.push_str(&words.next().unwrap_or_default());
            }
            "\\o" => link.title = words.next().unwrap_or_default(),
            "\\t" => link.frame = words.next().unwrap_or_default(),
            "\\n" => link.frame = "_blank".into(),
            "\\m" => {}
            _ if link.address.is_empty() => link.address = word,
            _ => {}
        }
    }
    is_safe(&link.address).then_some(link)
}

/// Programs in addresses are left out.
fn is_safe(address: &str) -> bool {
    let start: String = address
        .chars()
        .filter(|char| !char.is_whitespace() && !char.is_control())
        .take(12)
        .collect::<String>()
        .to_ascii_lowercase();
    !address.is_empty()
        && !["javascript:", "vbscript:", "data:"]
            .iter()
            .any(|scheme| start.starts_with(scheme))
}

fn link_of_wrap(link: &Hyperlink) -> Option<Link> {
    let mut address = link.target.as_deref().unwrap_or("").to_owned();
    if let Some(anchor) = link.anchor.as_deref().or(link.location.as_deref()) {
        if !address.contains('#') {
            address.push('#');
            address.push_str(anchor);
        }
    }
    let text = |text: &Option<Str>| text.as_deref().unwrap_or("").to_owned();
    is_safe(&address).then(|| Link {
        address,
        title: text(&link.tooltip),
        frame: text(&link.frame),
    })
}

impl Writer<'_, '_> {
    /// Writes the text of a paragraph. Says whether anything of it is seen.
    pub(super) fn content(&mut self, paragraph: &Paragraph, format: &Arc<ParagraphFormat>) -> bool {
        let begin = self.out.len();
        let outer = std::mem::take(&mut self.lifted);
        let has_text = self.in_line(paragraph, format);
        let lifted = std::mem::replace(&mut self.lifted, outer);
        self.out.insert_str(begin, &lifted);
        has_text
    }

    fn in_line(&mut self, paragraph: &Paragraph, format: &Arc<ParagraphFormat>) -> bool {
        let (base, ..) = self.base(format);
        let mut place = Place {
            paragraph,
            format,
            index: 0,
            revision: None,
            link: None,
            link_base: None,
            look: None,
            after_space: true,
            space_at: 0,
            after_break: false,
            has_text: false,
        };
        if std::mem::take(&mut self.wants_back_link) {
            // Notes without a number of their own are found, too.
            let has_number = paragraph.runs.iter().any(|run| {
                matches!(&run.content, Content::Object(object) if matches!(**object, Object::NoteNumber { .. }))
            });
            if !has_number {
                self.back_link(false);
            }
        }
        let mut points = paragraph.points.iter().peekable();
        // What is around the last run, and what that means.
        let mut wrap: Option<KnownWrap> = None;
        let mut start = 0;
        for (index, run) in paragraph.runs.iter().enumerate() {
            place.index = index;
            let end = (start + run.length as usize).min(paragraph.text.len());
            let (link, revision) = match &run.wrap {
                None => (None, None),
                Some(own) => match &wrap {
                    Some((known, link, revision)) if *known == Arc::as_ptr(own) => {
                        (link.clone(), revision.clone())
                    }
                    _ => {
                        let link = Wrap::hyperlink(Some(own))
                            .and_then(link_of_wrap)
                            .map(Rc::new);
                        let revision = Wrap::revisions(Some(own)).next().cloned();
                        wrap = Some((Arc::as_ptr(own), link.clone(), revision.clone()));
                        (link, revision)
                    }
                },
            };
            let link = link.or_else(|| {
                self.fields
                    .0
                    .iter()
                    .rev()
                    .find_map(|field| field.link.clone())
            });
            let look = self.resolver.run(&run.props, format);
            let mut from = start;
            while from < end {
                while let Some(point) = points.next_if(|point| point.offset as usize <= from) {
                    self.point(&point.kind, &mut place);
                }
                let to = points
                    .peek()
                    .map_or(end, |point| (point.offset as usize).clamp(from + 1, end));
                match &run.content {
                    Content::Code => self.add_code(&paragraph.text[from..to]),
                    Content::Text => {
                        if let Some(field) = self.fields.0.last_mut() {
                            field.form = None;
                        }
                        self.enter(&mut place, &revision, &link, &look, &base);
                        self.text(&paragraph.text, from..to, &look, &mut place);
                    }
                    Content::Object(object) => {
                        self.object(object, &revision, &link, &look, &base, &mut place);
                    }
                }
                from = to;
            }
            start = end;
        }
        for point in points {
            self.point(&point.kind, &mut place);
        }
        if place.after_space && place.space_at > 0 {
            let space = if self.options.plain {
                "&nbsp;"
            } else {
                "<span style=\"mso-spacerun:yes\">&nbsp;</span>"
            };
            self.out
                .replace_range(place.space_at..=place.space_at, space);
        }
        if place.after_break {
            // The last end of a line in an element is not seen.
            self.out.push_str("<br>");
        }
        self.leave_link(&mut place);
        self.leave_revision(&mut place);
        place.has_text
    }

    /// Writes the paragraph without text as high as its mark is.
    pub(super) fn empty_content(&mut self, paragraph: &Paragraph, format: &Arc<ParagraphFormat>) {
        let (base, ..) = self.base(format);
        let mark = self.resolver.run(&paragraph.mark, format);
        let look = self.run_look(&mark, &base, format);
        let text = if self.options.plain {
            "&nbsp;"
        } else {
            "<o:p>&nbsp;</o:p>"
        };
        self.out.push_str(&look.open);
        self.out.push_str(text);
        self.out.push_str(&look.close);
    }

    fn run_look(
        &mut self,
        look: &Arc<RunProps>,
        base: &Arc<RunProps>,
        format: &Arc<ParagraphFormat>,
    ) -> Rc<RunLook> {
        let key = (Arc::as_ptr(look) as usize, Arc::as_ptr(base) as usize);
        if let Some(known) = self.runs.get(&key) {
            return known.clone();
        }
        let plain = self.options.plain;
        let class = look
            .style
            .as_ref()
            .filter(|_| !plain)
            .and_then(|style| self.class_of(style))
            .filter(|class| class != "MsoHyperlink");
        let styled = class.as_ref().map(|_| {
            let props = Arc::new(RunProps {
                style: look.style.clone(),
                ..RunProps::default()
            });
            self.resolver.run(&props, format)
        });
        let (css, tags) = css::run(&self.resolver, look, base, styled.as_deref(), plain);
        let mut made = RunLook::default();
        let language = look
            .language
            .as_deref()
            .filter(|language| !language.is_empty() && look.language != base.language);
        let is_rtl = look.right_to_left == Some(true);
        let turns = is_rtl != (format.props.right_to_left == Some(true));
        if !css.is_empty() || class.is_some() || language.is_some() || turns {
            made.open.push_str("<span");
            if turns {
                let name = if is_rtl { "rtl" } else { "ltr" };
                let _ = write!(made.open, " dir=\"{name}\"");
            }
            if let Some(class) = class {
                let _ = write!(made.open, " class=\"{class}\"");
            }
            if let Some(language) = language {
                made.open.push_str(" lang=\"");
                escape(language, &mut made.open);
                made.open.push('"');
            }
            if !css.is_empty() {
                made.open.push_str(" style=\"");
                made.open.push_str(&css.0);
                made.open.push('"');
            }
            made.open.push('>');
        }
        for tag in &tags {
            let _ = write!(made.open, "<{tag}>");
        }
        for tag in tags.iter().rev() {
            let name = tag.split(' ').next().unwrap_or_default();
            let _ = write!(made.close, "</{name}>");
        }
        if made.open.starts_with("<span") {
            made.close.push_str("</span>");
        }
        let made = Rc::new(made);
        self.runs.insert(key, made.clone());
        made
    }

    /// Opens what belongs around text, and closes what does not.
    fn enter(
        &mut self,
        place: &mut Place<'_>,
        revision: &Option<Revision>,
        link: &Option<Rc<Link>>,
        look: &Arc<RunProps>,
        base: &Arc<RunProps>,
    ) {
        if place.revision != *revision {
            self.leave_link(place);
            self.leave_revision(place);
            if let Some(revision) = revision {
                self.enter_revision(revision);
                place.revision = Some(revision.clone());
            }
        }
        let is_same = match (&place.link, link) {
            (None, None) => true,
            (Some(open), Some(link)) => Rc::ptr_eq(open, link) || open == link,
            _ => false,
        };
        if !is_same {
            self.leave_link(place);
            if let Some(link) = link {
                let is_lined = self.is_lined(place);
                place.link_base = Some(self.enter_link(link, look, base, is_lined));
                place.link = Some(link.clone());
            }
        }
        let base = place.link_base.as_ref().unwrap_or(base).clone();
        let own = match &place.link_base {
            // The line of the link is that of its text.
            Some(link) if link.underline == look.underline => {
                let key = (Arc::as_ptr(look) as usize, 0);
                self.links
                    .entry(key)
                    .or_insert_with(|| {
                        Arc::new(RunProps {
                            underline: None,
                            ..(**look).clone()
                        })
                    })
                    .clone()
            }
            _ => look.clone(),
        };
        let wanted = self.run_look(&own, &base, place.format);
        if place
            .look
            .as_ref()
            .is_some_and(|open| Rc::ptr_eq(open, &wanted))
        {
            return;
        }
        self.leave_look(place);
        self.out.push_str(&wanted.open);
        place.look = Some(wanted);
    }

    fn leave_look(&mut self, place: &mut Place<'_>) {
        if let Some(look) = place.look.take() {
            self.out.push_str(&look.close);
        }
    }

    fn leave_link(&mut self, place: &mut Place<'_>) {
        self.leave_look(place);
        place.link_base = None;
        if place.link.take().is_some() {
            self.out.push_str("</a>");
        }
    }

    /// Whether all text of the link that begins has a simple line under it. No element in
    /// the one of the link could take it away.
    fn is_lined(&self, place: &Place<'_>) -> bool {
        let runs = &place.paragraph.runs[place.index..];
        let Some(first) = runs.first() else {
            return false;
        };
        let wrap = first.wrap.as_ref();
        let is_field = Wrap::hyperlink(wrap).is_none();
        let mut depth = 0;
        for run in runs.iter().take(64) {
            match (&run.wrap, wrap) {
                _ if is_field => {}
                (Some(own), Some(first)) if Arc::ptr_eq(own, first) => {}
                _ => break,
            }
            match &run.content {
                Content::Text => {}
                Content::Code => continue,
                Content::Object(object) => {
                    match **object {
                        Object::FieldBegin(_) => depth += 1,
                        Object::FieldEnd if is_field && depth == 0 => break,
                        Object::FieldEnd => depth -= 1,
                        _ => {}
                    }
                    continue;
                }
            }
            let look = self.resolver.run(&run.props, place.format);
            let is_single = look
                .underline
                .is_some_and(|line| line.kind == UnderlineKind::Single && line.color.is_none());
            if !is_single {
                return false;
            }
        }
        true
    }

    fn open_link(&mut self, link: &Link) {
        self.out.push_str("<a href=\"");
        escape(&link.address, &mut self.out);
        self.out.push('"');
        for (name, value) in [("title", &link.title), ("target", &link.frame)] {
            if !value.is_empty() {
                let _ = write!(self.out, " {name}=\"");
                escape(value, &mut self.out);
                self.out.push('"');
            }
        }
    }

    fn enter_link(
        &mut self,
        link: &Link,
        look: &Arc<RunProps>,
        base: &Arc<RunProps>,
        is_lined: bool,
    ) -> Arc<RunProps> {
        self.open_link(link);
        // Without these browsers show links in their own way.
        self.out.push_str(" style=\"color:");
        let rgb = look.color.and_then(|color| self.resolver.rgb(&color));
        css::color(&mut self.out, rgb.unwrap_or_default());
        self.out.push_str(if is_lined {
            ";text-decoration:underline\">"
        } else {
            ";text-decoration:none\">"
        });
        let key = (Arc::as_ptr(look) as usize, Arc::as_ptr(base) as usize);
        self.links
            .entry(key)
            .or_insert_with(|| {
                Arc::new(RunProps {
                    color: look.color,
                    underline: look.underline.filter(|_| is_lined),
                    ..(**base).clone()
                })
            })
            .clone()
    }

    fn enter_revision(&mut self, revision: &Revision) {
        let tag = if revision.kind.removes() {
            "del"
        } else {
            "ins"
        };
        let _ = write!(self.out, "<{tag}");
        if !revision.author.name.is_empty() {
            self.out.push_str(" cite=\"mailto:");
            for char in revision.author.name.chars() {
                match char {
                    ' ' => self.out.push_str("%20"),
                    '%' => self.out.push_str("%25"),
                    '"' => self.out.push_str("%22"),
                    '<' => self.out.push_str("%3C"),
                    '>' => self.out.push_str("%3E"),
                    '&' => self.out.push_str("&amp;"),
                    char => self.out.push(char),
                }
            }
            self.out.push('"');
        }
        if let Some(date) = &revision.author.date {
            self.out.push_str(" datetime=\"");
            escape(date, &mut self.out);
            self.out.push('"');
        }
        self.out.push('>');
    }

    fn leave_revision(&mut self, place: &mut Place<'_>) {
        if let Some(revision) = place.revision.take() {
            self.out.push_str(if revision.kind.removes() {
                "</del>"
            } else {
                "</ins>"
            });
        }
    }

    /// Writes characters. `all` is the text of the paragraph, `range` the part that is written.
    fn text(
        &mut self,
        all: &[u16],
        range: std::ops::Range<usize>,
        look: &RunProps,
        place: &mut Place<'_>,
    ) {
        let font = look
            .font_ascii
            .as_ref()
            .map(|font| self.resolver.font(font))
            .filter(|font| is_symbol_font(font));
        let plain = self.options.plain;
        let mut at = range.start;
        while at < range.end {
            let unit = all[at];
            let same = || {
                all[at..range.end]
                    .iter()
                    .take_while(|other| **other == unit)
                    .count()
            };
            let mut count = 1;
            let was_space = std::mem::take(&mut place.after_space);
            let was_break = std::mem::take(&mut place.after_break);
            match unit {
                0x20 => {
                    count = same();
                    let next = all.get(at + count).copied().unwrap_or(chars::RETURN);
                    let is_last = matches!(
                        next,
                        chars::RETURN
                            | chars::LINE_BREAK
                            | chars::PAGE_BREAK
                            | chars::COLUMN_BREAK
                            | chars::TAB
                    );
                    if count == 1 && !was_space && !is_last {
                        place.space_at = self.out.len();
                        self.out.push(' ');
                        place.after_space = true;
                    } else {
                        if !plain {
                            self.out.push_str("<span style=\"mso-spacerun:yes\">");
                        }
                        for index in 0..count {
                            let is_plain = index + 1 == count && !is_last && count > 1;
                            if is_plain {
                                place.space_at = self.out.len();
                            }
                            self.out.push_str(if is_plain { " " } else { "&nbsp;" });
                            place.after_space = is_plain;
                        }
                        if !plain {
                            self.out.push_str("</span>");
                        }
                    }
                }
                chars::TAB => {
                    count = same();
                    self.tabs(count);
                }
                chars::RETURN | chars::LINE_BREAK => {
                    self.out.push_str("<br>\n");
                    place.space_at = 0;
                    place.after_space = true;
                    place.after_break = true;
                }
                chars::PAGE_BREAK | chars::COLUMN_BREAK => {
                    let is_page = unit == chars::PAGE_BREAK;
                    self.out.push_str(if is_page {
                        "<br style=\"page-break-before:always\">\n"
                    } else {
                        "<br style=\"break-before:column;mso-column-break-before:always\">\n"
                    });
                    place.space_at = 0;
                    place.after_space = true;
                    place.after_break = true;
                }
                chars::NO_BREAK_HYPHEN => self.out.push('\u{2011}'),
                chars::SOFT_HYPHEN => self.out.push_str("&shy;"),
                0xA0 => self.out.push_str("&nbsp;"),
                0..=0x1F => {
                    place.after_space = was_space;
                    place.after_break = was_break;
                    at += 1;
                    continue;
                }
                0xF020..=0xF0FF if font.is_some() => {
                    let sign = font.as_deref().and_then(|font| to_unicode(font, unit));
                    self.symbol(sign, unit);
                }
                _ => {
                    // All up to the next character that is special.
                    count = all[at..range.end]
                        .iter()
                        .take_while(|unit| {
                            !matches!(**unit, 0..=0x20 | 0xA0)
                                && !(font.is_some() && (0xF020..=0xF0FF).contains(*unit))
                        })
                        .count()
                        .max(1);
                    for char in char::decode_utf16(all[at..at + count].iter().copied()) {
                        match char.unwrap_or(char::REPLACEMENT_CHARACTER) {
                            '&' => self.out.push_str("&amp;"),
                            '<' => self.out.push_str("&lt;"),
                            '>' => self.out.push_str("&gt;"),
                            char => self.out.push(char),
                        }
                    }
                }
            }
            place.has_text = true;
            at += count;
        }
    }

    fn symbol(&mut self, sign: Option<char>, unit: u16) {
        match sign {
            Some(sign) => {
                let mut units = [0; 4];
                escape(sign.encode_utf8(&mut units), &mut self.out);
            }
            None => {
                let _ = write!(self.out, "&#{unit};");
            }
        }
    }

    fn tabs(&mut self, count: usize) {
        if self.options.plain {
            for _ in 0..count.min(1000) {
                self.out.push_str("&nbsp;&nbsp;&nbsp; ");
            }
            return;
        }
        let _ = write!(self.out, "<span style=\"mso-tab-count:{count}\">");
        for _ in 0..count.min(100) {
            self.out
                .push_str("&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp; ");
        }
        self.out.push_str("</span>");
    }

    fn point(&mut self, kind: &PointKind, place: &mut Place<'_>) {
        let PointKind::BookmarkStart { name, .. } = kind else {
            return;
        };
        if name.is_empty() || name.starts_with('_') && !self.targets.contains(name) {
            return;
        }
        let in_link = place.link.is_some();
        self.out
            .push_str(if in_link { "<span id=\"" } else { "<a name=\"" });
        escape(name, &mut self.out);
        self.out
            .push_str(if in_link { "\"></span>" } else { "\"></a>" });
    }

    fn object(
        &mut self,
        object: &Object,
        revision: &Option<Revision>,
        link: &Option<Rc<Link>>,
        look: &Arc<RunProps>,
        base: &Arc<RunProps>,
        place: &mut Place<'_>,
    ) {
        match object {
            Object::FieldBegin(mark) => return self.begin_field(mark),
            Object::FieldSeparator => return self.separate_field(),
            Object::FieldEnd => {
                if let Some(text) = self.figure() {
                    self.enter(place, revision, link, look, base);
                    self.out.push_str(&text);
                }
                return self.end_field();
            }
            Object::Note {
                endnote,
                story,
                custom_mark,
            } => {
                // A link in a link is none.
                self.leave_link(place);
                self.enter(place, revision, &None, &self.without_line(look), base);
                self.note_reference(*endnote, *story, *custom_mark);
            }
            Object::NoteNumber { .. } => {
                self.leave_link(place);
                self.enter(place, revision, &None, look, base);
                self.back_link(true);
            }
            Object::Symbol { font, unit } => {
                self.enter(place, revision, link, look, base);
                let sign = to_unicode(font, *unit);
                if sign.is_some() {
                    self.symbol(sign, *unit);
                } else {
                    self.out.push_str("<span style=\"font-family:'");
                    escape(&font.replace(['\'', '"'], ""), &mut self.out);
                    self.out.push('\'');
                    if !self.options.plain {
                        self.out
                            .push_str(";mso-char-type:symbol;mso-symbol-font-family:'");
                        escape(&font.replace(['\'', '"'], ""), &mut self.out);
                        self.out.push('\'');
                    }
                    self.out.push_str("\">");
                    // The letter at the place of the sign, as Word writes it.
                    let letter = match unit {
                        0xF020..=0xF0FF => crate::rtf::western_unit((*unit - 0xF000) as u8),
                        unit => *unit,
                    };
                    self.symbol(char::from_u32(u32::from(letter)), *unit);
                    self.out.push_str("</span>");
                }
            }
            Object::Tab { .. } => {
                self.enter(place, revision, link, look, base);
                self.tabs(1);
            }
            Object::Break(clear) => {
                self.enter(place, revision, link, look, base);
                let side = match clear {
                    BreakClear::None => "none",
                    BreakClear::Left => "left",
                    BreakClear::Right => "right",
                    BreakClear::All => "all",
                };
                let _ = writeln!(self.out, "<br clear=\"{side}\">");
                place.space_at = 0;
                place.after_space = true;
                place.after_break = true;
                place.has_text = true;
                return;
            }
            Object::Ruby(ruby) => {
                self.enter(place, revision, link, look, base);
                let text = |parts: &[(Arc<str>, Arc<RunProps>)]| -> String {
                    parts.iter().map(|(text, _)| &**text).collect()
                };
                self.out.push_str("<ruby>");
                escape(&text(&ruby.base), &mut self.out);
                self.out.push_str("<rp>(</rp><rt>");
                escape(&text(&ruby.text), &mut self.out);
                self.out.push_str("</rt><rp>)</rp></ruby>");
            }
            Object::Equation(equation) => {
                self.leave_link(place);
                self.enter(place, revision, &None, base, base);
                if self.options.plain {
                    math::to_mathml(&equation.element, &mut self.out);
                } else {
                    self.out.push_str("<!--[if gte msEquation 12]>");
                    math::to_office(&equation.element, &mut self.out);
                    self.out.push_str("<![endif]--><!--[if !msEquation]-->");
                    math::to_mathml(&equation.element, &mut self.out);
                    self.out.push_str("<!--[endif]-->");
                }
            }
            Object::Drawing(drawing) => {
                let before = std::mem::take(&mut self.out);
                self.is_held = link.is_some() || revision.is_some();
                self.drawing(drawing);
                let pictures = std::mem::replace(&mut self.out, before);
                if pictures.is_empty() {
                    return;
                }
                self.enter(place, revision, link, base, base);
                // A link cannot have others in it, as the text of a shape could.
                let own = match link.is_none() && drawing.stories.is_empty() {
                    true => self.document.drawing_link(drawing),
                    false => None,
                };
                let own = own.as_ref().and_then(link_of_wrap);
                if let Some(own) = &own {
                    self.open_link(own);
                    self.out.push_str(" style=\"text-decoration:none\">");
                }
                self.out.push_str(&pictures);
                if own.is_some() {
                    self.out.push_str("</a>");
                }
            }
            Object::Comment { .. }
            | Object::CommentNumber
            | Object::Separator
            | Object::ContinuationSeparator
            | Object::Value(_)
            | Object::Other(_) => return,
        }
        place.after_space = false;
        place.after_break = false;
        place.has_text = true;
    }

    fn without_line(&self, look: &Arc<RunProps>) -> Arc<RunProps> {
        look.clone()
    }

    fn note_reference(&mut self, endnote: bool, story: StoryId, custom_mark: bool) {
        let count = &mut self.note_counts[usize::from(endnote)];
        *count += 1;
        let index = *count;
        let settings = self.document.settings.notes(endnote);
        let usual = if endnote {
            NumberFormat::LowerRoman
        } else {
            NumberFormat::Decimal
        };
        let start = settings.start.unwrap_or(1);
        let number = if custom_mark {
            String::new()
        } else {
            let number = start.saturating_add(index as i32 - 1);
            crate::numbers::format(number, settings.format.unwrap_or(usual), None, None)
        };
        self.note_link(endnote, index, &number, false);
        self.notes.push(PendingNote {
            endnote,
            story,
            number,
            index,
        });
    }

    /// The link from a note back to its reference.
    fn back_link(&mut self, has_number: bool) {
        let Some(note) = self.note.clone() else {
            return;
        };
        self.wants_back_link = false;
        let number = if has_number { &*note.number } else { "" };
        self.note_link(note.endnote, note.index, number, true);
    }

    fn note_link(&mut self, endnote: bool, index: usize, number: &str, is_back: bool) {
        let name = note_name(endnote);
        let (own, other) = if is_back { ("", "ref") } else { ("ref", "") };
        self.out.push_str("<a style=\"");
        if !self.options.plain {
            let kind = if endnote { "endnote" } else { "footnote" };
            let _ = write!(self.out, "mso-{kind}-id:{name}{index};");
        }
        let _ = write!(
            self.out,
            "color:inherit;text-decoration:none\" href=\"#_{name}{other}{index}\" name=\"_{name}{own}{index}\">"
        );
        escape(number, &mut self.out);
        self.out.push_str("</a>");
    }

    fn begin_field(&mut self, mark: &FieldMark) {
        if self.fields.0.len() >= MAX_FIELDS {
            return;
        }
        self.fields.0.push(Field {
            in_code: true,
            code: String::new(),
            words: String::from("<span style='mso-element:field-begin'></span>"),
            form: mark.form().and_then(|form| form.shown()),
            link: None,
        });
    }

    fn add_code(&mut self, units: &[u16]) {
        if let Some(field) = self.fields.0.last_mut().filter(|field| field.in_code) {
            let text = String::from_utf16_lossy(units);
            field.code.push_str(&text);
            // Two hyphens would end the comment that the code is in.
            let mut words = String::new();
            escape(&text, &mut words);
            field.words.push_str(&words.replace('-', "&#45;"));
        }
    }

    fn separate_field(&mut self) {
        let Some(field) = self.fields.0.last_mut().filter(|field| field.in_code) else {
            return;
        };
        field.in_code = false;
        field.link = link_of(&field.code).map(Rc::new);
        if field.link.is_some() {
            return;
        }
        field
            .words
            .push_str("<span style='mso-element:field-separator'></span>");
        let words = std::mem::take(&mut field.words);
        self.field_words(&words);
    }

    /// The text of an `EQ` field, a check box or a list without a result, where it is not in the
    /// code of another field.
    fn figure(&self) -> Option<String> {
        let (field, outer) = self.fields.0.split_last()?;
        if outer.iter().any(|field| field.in_code) {
            return None;
        }
        let shown = match &field.form {
            Some(shown) => shown.clone(),
            None if field.in_code => {
                let code = (field.code.as_str().into(), Arc::default());
                crate::eq::linear(&crate::eq::parse(&[code])?)
            }
            None => return None,
        };
        let mut text = String::new();
        escape(&shown, &mut text);
        Some(match self.options.plain {
            true => text,
            false => format!("<!--[if !supportFields]-->{text}<!--[endif]-->"),
        })
    }

    fn end_field(&mut self) {
        let Some(mut field) = self.fields.0.pop() else {
            return;
        };
        if field.link.is_some() || field.in_code && link_of(&field.code).is_some() {
            return;
        }
        field
            .words
            .push_str("<span style='mso-element:field-end'></span>");
        self.field_words(&field.words);
    }

    /// Writes parts of fields where only Word sees them.
    fn field_words(&mut self, words: &str) {
        if let Some(outer) = self.fields.0.iter_mut().rev().find(|field| field.in_code) {
            outer.words.push_str(words);
            return;
        }
        if !self.options.plain {
            self.out.push_str("<!--[if supportFields]>");
            self.out.push_str(words);
            self.out.push_str("<![endif]-->");
        }
    }
}
