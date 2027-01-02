//! The text of old files: the characters in one record, and in others how many of them look how.

use super::record::{kind, u16_at, u32_at, wide_string, Reader, Record};
use super::styles::{
    language, later_runs, list_style, read_language, ruler, CharacterLook, LevelLook, Levels, ParagraphLook,
    StyleSource, KINDS, LEVELS,
};
use ferroui_drawingml::text::{
    CharacterProperties, Field, Hyperlink, Paragraph, ParagraphProperties, Run, RunContent, TextBody,
};
use ferroui_openxml::SmallStr;
use std::sync::Arc;

const NEW_PARAGRAPH: u16 = 0x0D;
const NEW_LINE: u16 = 0x0B;

/// Text that is made when it is shown, in the place of one character.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OldField {
    SlideNumber,
    /// A date with a number for how it looks.
    Date(u8),
    /// The date, the header and the footer that the slide says.
    OwnDate,
    Header,
    Footer,
}

/// What text needs of the sheet it is on.
pub(super) trait TextHost: StyleSource {
    /// What a click on a text or the pointer over it does, and which of the two it is.
    fn link(&mut self, interaction: Record<'_>) -> Option<(Hyperlink, bool)>;
    /// The identifier of a new field.
    fn field_id(&mut self) -> SmallStr;
}

/// How many characters a look is for, the level of their paragraphs, and what differs.
type ParagraphLooks = Vec<(usize, u16, ParagraphLook)>;
type CharacterLooks = Vec<(usize, CharacterLook)>;

/// A text with the records that belong to it.
#[derive(Clone, Debug, Default)]
pub(super) struct OldText<'a> {
    /// What kind of text it is, for the look in the master.
    pub of: usize,
    units: Vec<u16>,
    styles: Option<Record<'a>>,
    /// The levels of text in a master.
    levels: Option<Record<'a>>,
    languages: Option<Record<'a>>,
    ruler: Option<Record<'a>>,
    fields: Vec<(usize, OldField)>,
    /// Each link with the characters it is for.
    links: Vec<(Record<'a>, usize, usize)>,
    pub later: Option<Record<'a>>,
}

impl<'a> OldText<'a> {
    /// The texts in a run of records. Each one starts with its kind.
    pub fn read_all(records: impl Iterator<Item = Record<'a>>) -> Vec<Self> {
        let mut texts: Vec<Self> = Vec::new();
        let mut link = None;
        for record in records {
            if record.kind == kind::TEXT_HEADER {
                let of = (u32_at(record.data, 0) as usize).min(KINDS - 1);
                texts.push(Self { of, ..Self::default() });
                link = None;
                continue;
            }
            if let Some(text) = texts.last_mut() {
                text.add(record, &mut link);
            }
        }
        texts
    }

    /// A text that is somewhere else, with what the records of its shape say about it.
    pub fn with(mut self, records: impl Iterator<Item = Record<'a>>) -> Self {
        let mut link = None;
        records.for_each(|record| self.add(record, &mut link));
        self
    }

    fn add(&mut self, record: Record<'a>, link: &mut Option<Record<'a>>) {
        let position = u32_at(record.data, 0) as usize;
        match record.kind {
            kind::TEXT_CHARACTERS => {
                self.units = record.data.as_chunks::<2>().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect();
            }
            kind::TEXT_BYTES => self.units = record.data.iter().map(|byte| u16::from(*byte)).collect(),
            kind::TEXT_STYLES => self.styles = Some(record),
            kind::TEXT_LEVELS => self.levels = Some(record),
            kind::TEXT_LANGUAGES => self.languages = Some(record),
            kind::TEXT_RULER => self.ruler = Some(record),
            kind::FIELD_SLIDE_NUMBER => self.fields.push((position, OldField::SlideNumber)),
            kind::FIELD_DATE => {
                let format = record.data.get(4).copied().unwrap_or(0);
                self.fields.push((position, OldField::Date(format)));
            }
            kind::FIELD_RTF_DATE => self.fields.push((position, OldField::Date(0))),
            kind::FIELD_GENERIC_DATE => self.fields.push((position, OldField::OwnDate)),
            kind::FIELD_HEADER => self.fields.push((position, OldField::Header)),
            kind::FIELD_FOOTER => self.fields.push((position, OldField::Footer)),
            kind::INTERACTION => *link = Some(record),
            kind::TEXT_INTERACTION => {
                if let Some(link) = link.take() {
                    self.links.push((link, position, u32_at(record.data, 4) as usize));
                }
            }
            _ => {}
        }
    }

    pub fn is_empty(&self) -> bool {
        self.units.is_empty()
    }

    /// Replaces the fields that stand for the texts of a sheet.
    pub fn replace_field(&mut self, field: OldField, text: &str) {
        let Some(index) = self.fields.iter().position(|(_, own)| *own == field) else { return };
        let (position, _) = self.fields.remove(index);
        let text: Vec<u16> = text.encode_utf16().collect();
        if position < self.units.len() {
            let added = text.len();
            self.units.splice(position..=position, text);
            for (other, _) in &mut self.fields {
                if *other > position {
                    *other = *other + added - 1;
                }
            }
        }
    }

    /// The paragraphs that the looks are for: how many characters, the level and what differs.
    fn read_styles(&self) -> (ParagraphLooks, CharacterLooks) {
        let (mut paragraphs, mut characters) = (Vec::new(), Vec::new());
        let length = self.units.len() + 1;
        if let Some(styles) = self.styles {
            let mut reader = Reader::new(styles.data);
            let mut end = 0;
            while end < length {
                let Some(count) = reader.u32() else { break };
                let Some(level) = reader.u16() else { break };
                let Some(look) = ParagraphLook::read(&mut reader) else { break };
                end += (count as usize).max(1);
                paragraphs.push((end, level, look));
            }
            end = 0;
            while end < length {
                let Some(count) = reader.u32() else { break };
                let Some(look) = CharacterLook::read(&mut reader) else { break };
                end += (count as usize).max(1);
                characters.push((end, look));
            }
        } else if let Some(levels) = self.levels {
            let mut end = 0;
            for run in levels.data.as_chunks::<6>().0 {
                end += (u32_at(run, 0) as usize).max(1);
                paragraphs.push((end, u16_at(run, 4), ParagraphLook::default()));
            }
        }
        (paragraphs, characters)
    }

    fn read_languages(&self) -> Vec<(usize, Option<&'static str>)> {
        let mut languages = Vec::new();
        let mut reader = Reader::new(self.languages.map_or(&[], |record| record.data));
        let mut end = 0;
        while let Some(count) = reader.u32() {
            let Some(number) = read_language(&mut reader) else { break };
            end += (count as usize).max(1);
            languages.push((end, number.and_then(language)));
        }
        languages
    }

    /// The text with its look. `base` is the one it has without anything of its own, and `inherited`
    /// the one that its shape gets from where it is. The footers of a master `give` the look of their
    /// text to those of the slides.
    pub fn body(&self, base: &Levels, inherited: &Levels, gives: bool, host: &mut dyn TextHost) -> TextBody {
        let (paragraphs, characters) = self.read_styles();
        let mut base = base.clone();
        if let Some(levels) = self.ruler.and_then(|record| ruler(record.data)) {
            for (base, own) in base.iter_mut().zip(levels) {
                base.paragraph = own.over(&base.paragraph);
            }
        }
        if gives {
            if let Some((_, _, own)) = paragraphs.first() {
                base[0].paragraph = own.over(&base[0].paragraph);
            }
            if let Some((_, own)) = characters.first() {
                base[0].characters = own.over(&base[0].characters);
            }
        }
        let mut body = TextBody { list_style: Arc::new(list_style(&base, inherited, host)), ..TextBody::default() };
        let writer = Writer {
            text: self,
            base: &base,
            languages: self.read_languages(),
            later: self.later.map(|record| LaterRuns::new(record, &characters)),
            characters,
        };
        let links: Vec<(Hyperlink, bool, usize, usize)> = self
            .links
            .iter()
            .filter_map(|(link, start, end)| host.link(*link).map(|(link, on_hover)| (link, on_hover, *start, *end)))
            .collect();
        body.paragraphs.clear();
        let mut start = 0;
        loop {
            let length = self.units[start..].iter().position(|unit| *unit == NEW_PARAGRAPH);
            let end = length.map_or(self.units.len(), |length| start + length);
            let own = at(&paragraphs, start, |(end, _, _)| *end);
            body.paragraphs.push(Arc::new(writer.paragraph(start, end, own, &links, host)));
            if length.is_none() {
                break;
            }
            start = end + 1;
        }
        body
    }
}

/// The item whose end is the first after a place.
fn at<T>(items: &[T], place: usize, end: impl Fn(&T) -> usize) -> Option<&T> {
    items.get(items.partition_point(|item| end(item) <= place))
}

/// What later programs added to the runs: for each one the place where it ends.
struct LaterRuns(Vec<(usize, ParagraphLook)>);

impl LaterRuns {
    /// Runs with the same group belong together, and have the next of the properties whose number
    /// fits the group.
    fn new(record: Record<'_>, characters: &[(usize, CharacterLook)]) -> Self {
        let looks = later_runs(record);
        let mut runs: Vec<(usize, ParagraphLook)> = Vec::new();
        let (mut next, mut group) = (0, None);
        for (end, look) in characters {
            if group != Some(look.group) {
                while next % 16 != usize::from(look.group) {
                    next += 1;
                }
                group = Some(look.group);
                runs.push((*end, looks.get(next).cloned().unwrap_or_default()));
                next += 1;
            } else if let Some(run) = runs.last_mut() {
                run.0 = *end;
            }
        }
        if characters.is_empty() {
            runs.extend(looks.into_iter().next().map(|look| (usize::MAX, look)));
        }
        Self(runs)
    }
}

struct Writer<'t, 'a> {
    text: &'t OldText<'a>,
    base: &'t Levels,
    characters: Vec<(usize, CharacterLook)>,
    languages: Vec<(usize, Option<&'static str>)>,
    later: Option<LaterRuns>,
}

impl Writer<'_, '_> {
    fn paragraph(
        &self,
        start: usize,
        end: usize,
        own: Option<&(usize, u16, ParagraphLook)>,
        links: &[(Hyperlink, bool, usize, usize)],
        host: &mut dyn TextHost,
    ) -> Paragraph {
        let level = own.map_or(0, |(_, level, _)| usize::from(*level).min(LEVELS - 1));
        let base = &self.base[level];
        let mut look = own.map(|(_, _, look)| look.clone()).unwrap_or_default();
        if let Some((_, later)) = self.later.as_ref().and_then(|later| at(&later.0, start, |(end, _)| *end)) {
            look = later.over(&look);
        }
        let properties = ParagraphProperties {
            level: Some(level as u8).filter(|level| *level > 0),
            ..look.properties(&base.paragraph, host)
        };
        let mut paragraph = Paragraph { properties: Arc::new(properties), ..Paragraph::default() };
        let mut place = start;
        while place < end {
            let until = self.run_end(place, end, links);
            self.push_runs(&mut paragraph, place, until, base, links, host);
            place = until;
        }
        paragraph.end = Some(Arc::new(self.look(end, base, host)));
        paragraph
    }

    /// Where the characters end that look like the one at a place.
    fn run_end(&self, place: usize, end: usize, links: &[(Hyperlink, bool, usize, usize)]) -> usize {
        let run = at(&self.characters, place, |(end, _)| *end).map(|(end, _)| *end);
        let language = at(&self.languages, place, |(end, _)| *end).map(|(end, _)| *end);
        let edges = links.iter().flat_map(|(_, _, start, end)| [*start, *end]);
        let edges = edges.chain(run).chain(language).filter(|edge| *edge > place);
        edges.fold(end, usize::min)
    }

    fn look(&self, place: usize, base: &LevelLook, host: &mut dyn TextHost) -> CharacterProperties {
        let none = CharacterLook::default();
        let own = at(&self.characters, place, |(end, _)| *end).map_or(&none, |(_, look)| look);
        let mut properties = own.properties(&base.characters, host);
        let language = at(&self.languages, place, |(end, _)| *end).and_then(|(_, language)| *language);
        properties.language = language.map(SmallStr::new);
        properties
    }

    fn push_runs(
        &self,
        paragraph: &mut Paragraph,
        start: usize,
        end: usize,
        base: &LevelLook,
        links: &[(Hyperlink, bool, usize, usize)],
        host: &mut dyn TextHost,
    ) {
        let mut properties = self.look(start, base, host);
        for (link, on_hover, from, to) in links {
            if (*from..*to).contains(&start) {
                let slot = if *on_hover { &mut properties.hover } else { &mut properties.click };
                *slot = Some(link.clone());
            }
        }
        let properties = Arc::new(properties);
        let field_at = |place: usize| self.text.fields.iter().find(|(position, _)| *position == place);
        let mut from = start;
        let mut place = start;
        let flush = |from: usize, to: usize, paragraph: &mut Paragraph| {
            if from < to {
                let text = clean(&self.text.units[from..to]);
                if !text.is_empty() {
                    paragraph.runs.push(Run::text(&text, Arc::clone(&properties)));
                }
            }
        };
        while place < end {
            let field = field_at(place);
            let is_break = self.text.units[place] == NEW_LINE;
            if field.is_some() || is_break {
                flush(from, place, paragraph);
                paragraph.runs.push(match field {
                    Some((_, field)) => field_run(*field, host.field_id(), Arc::clone(&properties)),
                    None => Run::line_break(Arc::clone(&properties)),
                });
                from = place + 1;
            }
            place += 1;
        }
        flush(from, end, paragraph);
    }
}

/// Characters as text, without those that a document of today cannot have.
fn clean(units: &[u16]) -> String {
    String::from_utf16_lossy(units).chars().filter(|character| *character >= ' ' || *character == '\t').collect()
}

fn field_run(field: OldField, id: SmallStr, properties: Arc<CharacterProperties>) -> Run {
    let (kind, text) = match field {
        OldField::SlideNumber => ("slidenum".to_owned(), "‹#›"),
        OldField::Date(format) => (format!("datetime{}", u32::from(format.min(12)) + 1), "‹date›"),
        OldField::OwnDate => ("datetime1".to_owned(), "‹date›"),
        OldField::Header | OldField::Footer => return Run::text("", properties),
    };
    let field = Field { id, kind: Some(kind.as_str().into()), paragraph: None };
    Run { content: RunContent::Field(Arc::new(field)), text: text.into(), properties }
}

/// The texts of headers and footers of a sheet.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct OldHeaders {
    format: u16,
    flags: u16,
    pub date: String,
    pub header: String,
    pub footer: String,
}

impl OldHeaders {
    pub fn read(record: Record<'_>) -> Option<Self> {
        let atom = record.child(kind::HEADERS_ATOM)?;
        let text = |instance| record.string(instance).unwrap_or_default();
        Some(Self {
            format: u16_at(atom.data, 0),
            flags: u16_at(atom.data, 2),
            date: text(0),
            header: text(1),
            footer: text(2),
        })
    }

    fn has(&self, bit: u32) -> bool {
        self.flags >> bit & 1 != 0
    }

    pub fn has_date(&self) -> bool {
        self.has(0)
    }

    pub fn has_number(&self) -> bool {
        self.has(3)
    }

    pub fn has_header(&self) -> bool {
        self.has(4)
    }

    pub fn has_footer(&self) -> bool {
        self.has(5)
    }

    /// The text of the date: the one of today, or one that stays.
    pub fn fill_date(&self, text: &mut OldText<'_>) {
        if self.has(1) {
            let format = OldField::Date(self.format.min(12) as u8);
            for (_, field) in &mut text.fields {
                if *field == OldField::OwnDate {
                    *field = format;
                }
            }
        } else {
            text.replace_field(OldField::OwnDate, &self.date);
        }
    }
}

/// The text of a record that holds nothing else.
pub(super) fn plain_text(record: Record<'_>) -> String {
    wide_string(record.data)
}
