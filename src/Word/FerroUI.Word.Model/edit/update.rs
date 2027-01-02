//! Computing what fields show.

use super::refs::{heading_level, number_of};
use super::{Action, Editor, Field};
use crate::cite::Citation;
use crate::content::*;
use crate::dates::{DateNames, DateTime};
use crate::formula::{self, Names};
use crate::props::*;
use crate::{numbers, Document, FieldCode, FormTextKind, Path, Position, Str, TextRange};
use ferroui_openxml::properties::CustomValue;
use std::sync::Arc;

/// What fields need that the document itself does not say.
pub trait FieldSource: DateNames {
    /// The number of the page a place is on, as its section counts, and the format of it.
    fn page(&self, _position: &Position) -> Option<(i32, NumberFormat)> {
        None
    }

    fn page_count(&self) -> Option<i32> {
        None
    }

    /// The path of the file.
    fn file(&self) -> Option<String> {
        None
    }

    fn file_size(&self) -> Option<u64> {
        None
    }

    /// The date and the time where the user is.
    fn now(&self) -> Option<DateTime> {
        None
    }

    /// Universal time as the clock of the user shows it.
    fn local(&self, time: DateTime) -> DateTime {
        time
    }
}

/// Knows nothing: fields that need more than the document keep what they show.
pub struct NoSource;

impl DateNames for NoSource {}
impl FieldSource for NoSource {}

/// Which fields an update is for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FieldUpdate {
    #[default]
    All,
    /// The page numbers in tables of contents and references only.
    PageNumbers,
    /// Formulas, calculations in forms, and the references they are made of.
    Formulas,
    /// Citations and lists of sources only.
    Citations,
}

impl FieldUpdate {
    fn is_for(self, code: &FieldCode) -> bool {
        match self {
            Self::All => true,
            Self::PageNumbers => turn(code) == Some(2),
            Self::Formulas => matches!(&*code.name, "=" | "FORMTEXT" | "REF" | "IF"),
            Self::Citations => matches!(&*code.name, "CITATION" | "BIBLIOGRAPHY"),
        }
    }
}

/// What a field shows.
pub(super) enum Value {
    Text(String),
    /// Text with its formatting, in one paragraph.
    Piece(Paragraph),
    /// Paragraphs, the last of which goes on with the end of the field.
    Blocks(Vec<Arc<Block>>),
}

const NOT_FOUND: &str = "Error! Reference source not found.";
const NO_BOOKMARK: &str = "Error! Bookmark not defined.";

/// The order in which fields are computed: references need the numbers, and lists of pages
/// need the references.
fn turn(code: &FieldCode) -> Option<u8> {
    Some(match &*code.name {
        "REF" | "NOTEREF" | "STYLEREF" | "=" | "IF" | "COMPARE" | "QUOTE" | "CITATION"
        | "FORMTEXT" => 1,
        "PAGEREF" => 2,
        "TOC" | "INDEX" | "TOA" | "BIBLIOGRAPHY" => 3,
        "SEQ" | "SET" | "PAGE" | "NUMPAGES" | "SECTION" | "DATE" | "TIME" | "CREATEDATE"
        | "SAVEDATE" | "PRINTDATE" | "TITLE" | "SUBJECT" | "AUTHOR" | "KEYWORDS" | "COMMENTS"
        | "LASTSAVEDBY" | "REVNUM" | "EDITTIME" | "TEMPLATE" | "NUMWORDS" | "NUMCHARS"
        | "FILENAME" | "FILESIZE" | "DOCPROPERTY" | "INFO" | "DOCVARIABLE" | "USERNAME"
        | "USERINITIALS" => 0,
        // A name alone is a reference to a bookmark.
        name if is_known(name) => return None,
        _ if code.arguments.is_empty() => 1,
        _ => return None,
    })
}

/// Names of fields that are not computed, so they are no names of bookmarks.
fn is_known(name: &str) -> bool {
    matches!(
        name,
        "" | "HYPERLINK"
            | "FORMCHECKBOX"
            | "FORMDROPDOWN"
            | "MERGEFIELD"
            | "MERGEREC"
            | "MERGESEQ"
            | "NEXT"
            | "NEXTIF"
            | "SKIPIF"
            | "ADDRESSBLOCK"
            | "GREETINGLINE"
            | "DATABASE"
            | "ASK"
            | "FILLIN"
            | "XE"
            | "TC"
            | "TA"
            | "RD"
            | "ADDIN"
            | "ADVANCE"
            | "AUTONUM"
            | "AUTONUMLGL"
            | "AUTONUMOUT"
            | "AUTOTEXT"
            | "AUTOTEXTLIST"
            | "BARCODE"
            | "DISPLAYBARCODE"
            | "MERGEBARCODE"
            | "CONTROL"
            | "DDE"
            | "DDEAUTO"
            | "EMBED"
            | "EQ"
            | "GOTOBUTTON"
            | "HTMLACTIVEX"
            | "INCLUDEPICTURE"
            | "INCLUDETEXT"
            | "LINK"
            | "LISTNUM"
            | "MACROBUTTON"
            | "PRINT"
            | "PRIVATE"
            | "SECTIONPAGES"
            | "SHAPE"
            | "SYMBOL"
            | "USERADDRESS"
    )
}

/// The names of a formula at a place in a document.
pub(super) struct Around<'d> {
    pub document: &'d Document,
    pub place: &'d Position,
}

impl Around<'_> {
    fn of_table(&self, story: StoryId, path: &Path, cells: &str) -> Option<Vec<f64>> {
        let table = self.document.story(story)?.table(path)?;
        let [first, last] = formula::cell_names(cells)?;
        let inside = |index: usize, from: Option<usize>, to: Option<usize>| {
            from.is_none_or(|from| index >= from) && to.is_none_or(|to| index <= to)
        };
        let mut values = Vec::new();
        for (index, row) in table.rows.iter().enumerate() {
            if !inside(index, first.0, last.0) {
                continue;
            }
            for (number, cell) in row.cells.iter().enumerate() {
                if inside(number, first.1, last.1) {
                    values.extend(formula::number_in(&super::table::cell_text(cell)));
                }
            }
        }
        Some(values)
    }

    /// The numbers from the cell of the place in one direction, up to an empty cell.
    fn beside(&self, direction: &str) -> Option<Vec<f64>> {
        let (path, row, cell) = self.place.path.table()?;
        let table = self.document.story(self.place.story)?.table(&path)?;
        let column = table.column_of(row, cell);
        let mut texts: Vec<String> = Vec::new();
        let at_column = |row: usize| {
            let cells = &table.rows[row].cells;
            let index = (0..cells.len()).rfind(|cell| table.column_of(row, *cell) <= column)?;
            Some(super::table::cell_text(&cells[index]))
        };
        match direction {
            "ABOVE" => texts.extend((0..row).rev().map_while(at_column)),
            "BELOW" => texts.extend((row + 1..table.rows.len()).map_while(at_column)),
            "LEFT" => texts.extend(
                table.rows[row].cells[..cell]
                    .iter()
                    .rev()
                    .map(|cell| super::table::cell_text(cell)),
            ),
            "RIGHT" => texts.extend(
                table.rows[row].cells[cell + 1..]
                    .iter()
                    .map(|cell| super::table::cell_text(cell)),
            ),
            _ => return None,
        }
        Some(
            texts
                .iter()
                .take_while(|text| !text.trim().is_empty())
                .filter_map(|text| formula::number_in(text))
                .collect(),
        )
    }
}

impl Names for Around<'_> {
    fn cells(&self, table: Option<&str>, cells: &str) -> Option<Vec<f64>> {
        match table {
            Some(name) => {
                let start = self.document.bookmark(name)?.range.start;
                let (path, ..) = start.path.table()?;
                self.of_table(start.story, &path, cells)
            }
            None => self.beside(&cells.to_ascii_uppercase()).or_else(|| {
                let (path, ..) = self.place.path.table()?;
                self.of_table(self.place.story, &path, cells)
            }),
        }
    }

    fn value(&self, name: &str) -> Option<f64> {
        let bookmark = self.document.bookmark(name)?;
        formula::number_in(&self.document.text_of(&bookmark.range))
    }
}

/// A number as a formula without a picture shows it.
fn plain_number(value: f64) -> String {
    let text = format!("{value:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".into()
    } else {
        text.into()
    }
}

/// Whether two sides of a comparison in a field are as its sign says.
fn compares(left: &str, sign: &str, right: &str) -> Option<bool> {
    use std::cmp::Ordering::{Equal, Greater, Less};
    let numbers = (
        left.trim().parse::<f64>().ok(),
        right.trim().parse::<f64>().ok(),
    );
    let order = match numbers {
        (Some(left), Some(right)) => left.partial_cmp(&right)?,
        _ if right.contains(['*', '?']) && matches!(sign, "=" | "<>") => {
            let is_like = is_like(left, right);
            return Some(is_like == (sign == "="));
        }
        _ => left.cmp(right),
    };
    Some(match sign {
        "=" => order == Equal,
        "<>" => order != Equal,
        "<" => order == Less,
        ">" => order == Greater,
        "<=" => order != Greater,
        ">=" => order != Less,
        _ => return None,
    })
}

/// Whether text is as a mask with `*` and `?` says.
fn is_like(text: &str, mask: &str) -> bool {
    let (text, mask): (Vec<char>, Vec<char>) = (text.chars().collect(), mask.chars().collect());
    let (mut at, mut in_mask, mut star) = (0, 0, None);
    while at < text.len() {
        if mask.get(in_mask) == Some(&'*') {
            star = Some((in_mask, at));
            in_mask += 1;
        } else if mask
            .get(in_mask)
            .is_some_and(|char| *char == '?' || *char == text[at])
        {
            at += 1;
            in_mask += 1;
        } else if let Some((place, from)) = star {
            in_mask = place + 1;
            at = from + 1;
            star = Some((place, from + 1));
        } else {
            return false;
        }
    }
    mask[in_mask..].iter().all(|char| *char == '*')
}

/// A comparison at the start of the arguments of a field, and the arguments behind it.
pub(super) fn comparison(arguments: &[String]) -> Option<(bool, &[String])> {
    const SIGNS: [&str; 6] = ["<=", ">=", "<>", "=", "<", ">"];
    if let [left, sign, right, rest @ ..] = arguments {
        if SIGNS.contains(&&**sign) {
            return Some((compares(left, sign, right)?, rest));
        }
    }
    let (first, rest) = arguments.split_first()?;
    let sign = SIGNS.iter().find(|sign| first.contains(**sign))?;
    let (left, right) = first.split_once(sign)?;
    Some((compares(left, sign, right)?, rest))
}

impl Document {
    /// The number of each `SEQ` field of a story, by the place of its start.
    fn sequences(
        &self,
        story: StoryId,
        resolver: &crate::resolve::Resolver,
    ) -> Vec<(Position, i32)> {
        let Some(content) = self.story(story) else {
            return Vec::new();
        };
        let mut counts: Vec<(String, i32, Path)> = Vec::new();
        let mut found = Vec::new();
        for field in content.fields(story) {
            let code = content.parsed_code(&field);
            let (Some(name), true) = (code.argument(0), code.name == "SEQ") else {
                continue;
            };
            let index = counts
                .iter()
                .position(|(known, ..)| known.eq_ignore_ascii_case(name))
                .unwrap_or_else(|| {
                    counts.push((name.to_owned(), 0, content.first()));
                    counts.len() - 1
                });
            let (_, count, last) = &mut counts[index];
            let level: Option<u8> = code.switch("s").and_then(|level| level.parse().ok());
            if let Some(level) = level {
                // The numbers start again behind a heading.
                let restarts = content
                    .paragraphs(last, &field.begin.path)
                    .filter(|(path, _)| *path != *last)
                    .any(|(_, paragraph)| {
                        heading_level(resolver, paragraph).is_some_and(|own| own <= level)
                    });
                if restarts {
                    *count = 0;
                }
            }
            *last = field.begin.path.clone();
            if let Some(start) = code.switch("r").and_then(|start| start.parse().ok()) {
                *count = start;
            } else if !code.has("c") {
                *count += 1;
            }
            found.push((field.begin, *count));
        }
        found
    }

    /// A property of the document by the name that fields use.
    fn property(&self, name: &str) -> Option<String> {
        let core = &self.core;
        let known = match &*name.to_ascii_uppercase() {
            "TITLE" => &core.title,
            "SUBJECT" => &core.subject,
            "AUTHOR" => &core.creator,
            "KEYWORDS" => &core.keywords,
            "COMMENTS" => &core.description,
            "LASTSAVEDBY" | "LAST AUTHOR" => &core.last_modified_by,
            "REVNUM" | "REVISION NUMBER" => &core.revision,
            "CATEGORY" => &core.category,
            _ => &None,
        };
        if let Some(text) = known {
            return Some(text.clone());
        }
        if let Some(value) = self.custom.get(name) {
            return Some(match value {
                CustomValue::Text(text) | CustomValue::Date(text) => text.clone(),
                CustomValue::Integer(number) => number.to_string(),
                CustomValue::Number(number) => number.to_string(),
                CustomValue::Boolean(true) => "Y".into(),
                CustomValue::Boolean(false) => "N".into(),
                CustomValue::Other(element) => element.text(),
            });
        }
        self.extended.get(name)
    }

    /// What `SET` fields give names to.
    fn variable(&self, name: &str) -> Option<String> {
        self.shown_stories().into_iter().find_map(|id| {
            let story = self.story(id)?;
            let fields = story.fields(id);
            fields.iter().rev().find_map(|field| {
                let code = story.parsed_code(field);
                let is_it = code.name == "SET"
                    && code
                        .argument(0)
                        .is_some_and(|own| own.eq_ignore_ascii_case(name));
                is_it.then(|| code.arguments[1..].join(" "))
            })
        })
    }
}

impl Editor {
    /// Computes what fields show: those the range touches, or all of the document.
    pub fn update_fields(
        &mut self,
        range: Option<&TextRange>,
        what: FieldUpdate,
        source: &dyn FieldSource,
    ) -> bool {
        if self.read_only {
            return false;
        }
        let before = self.version;
        self.change(Action::UpdateFields, |editor| {
            let ranges = match range {
                Some(range) => vec![range.clone()],
                None => editor
                    .document
                    .shown_stories()
                    .into_iter()
                    .map(|story| TextRange {
                        start: editor.document.start_of(story),
                        end: editor.document.end_of(story),
                    })
                    .collect(),
            };
            for turn in 0..4 {
                for range in &ranges {
                    editor.update_turn(range, turn, what, source);
                }
            }
        });
        self.version != before
    }

    /// Computes the fields of a range as a part of a change.
    pub(crate) fn refresh_fields(&mut self, range: &TextRange, source: &dyn FieldSource) {
        for turn in 0..4 {
            self.update_turn(range, turn, FieldUpdate::All, source);
        }
    }

    pub(super) fn update_turn(
        &mut self,
        range: &TextRange,
        now: u8,
        what: FieldUpdate,
        source: &dyn FieldSource,
    ) {
        let id = range.start.story;
        let Some(story) = self.document.story(id).cloned() else {
            return;
        };
        let fields: Vec<(Field, FieldCode)> = story
            .fields(id)
            .into_iter()
            .filter(|field| field.begin <= range.end && field.end >= range.start)
            .map(|field| {
                let code = story.parsed_code(&field);
                (field, code)
            })
            .collect();
        let rebuilt: Vec<TextRange> = fields
            .iter()
            .filter(|(_, code)| what == FieldUpdate::All && turn(code) == Some(3))
            .map(|(field, _)| field.range())
            .collect();
        let wanted = |field: &Field, code: &FieldCode| {
            let own = turn(code)?;
            let locked = story
                .paragraph(&field.begin.path)
                .and_then(|paragraph| paragraph.object_at(field.begin.offset as usize))
                .is_some_and(|object| matches!(&**object, Object::FieldBegin(mark) if mark.locked));
            let in_list = own != 3
                && rebuilt
                    .iter()
                    .any(|list| list.start < field.begin && field.end < list.end);
            let fits = own == now && !locked && !in_list;
            (fits && what.is_for(code)).then_some(())
        };
        let fields: Vec<&(Field, FieldCode)> = fields
            .iter()
            .filter(|(field, code)| wanted(field, code).is_some())
            .collect();
        if fields.is_empty() {
            return;
        }
        let sequences = if now == 0 {
            let document = self.document.clone();
            document.sequences(id, self.resolver())
        } else {
            Vec::new()
        };
        drop(story);
        let mut sources = None;
        self.untracked += 1;
        for (field, _) in fields.into_iter().rev() {
            // A field in the code of this one may have changed it.
            let Some(story) = self.document.story(id) else {
                break;
            };
            let Some(field) = story.field_from(&field.begin) else {
                continue;
            };
            let code = story.parsed_code(&field);
            let value = match &*code.name {
                "SEQ" => sequences
                    .iter()
                    .find(|(begin, _)| *begin == field.begin)
                    .map(|(_, number)| {
                        let is_hidden = code.has("h") && !code.has("*");
                        Value::Text(if is_hidden {
                            String::new()
                        } else {
                            code.number(*number, NumberFormat::Decimal)
                        })
                    }),
                "TOC" => Some(Value::Blocks(self.contents(&field, &code, source))),
                "INDEX" => {
                    let blocks = self.index(&field, &code, source);
                    self.put_index(&field, &code, blocks);
                    None
                }
                "TOA" => Some(Value::Blocks(self.authorities(&field, &code, source))),
                "CITATION" | "BIBLIOGRAPHY" => {
                    let (sources, cited) = sources.get_or_insert_with(|| {
                        let document = &self.document;
                        (document.sources(), document.cited_tags())
                    });
                    if code.name == "CITATION" {
                        let known = sources.style.and_then(|_| Citation::parse(&code));
                        known.map(|citation| Value::Text(sources.citation(&citation, cited)))
                    } else {
                        self.bibliography(sources, cited).map(Value::Blocks)
                    }
                }
                _ => self.value_of(&field, &code, source),
            };
            if let Some(value) = value {
                self.set_value(&field, &code, value);
            }
        }
        self.untracked -= 1;
    }

    /// What a field shows, or nothing when it stays as it is.
    pub(super) fn value_of(
        &mut self,
        field: &Field,
        code: &FieldCode,
        source: &dyn FieldSource,
    ) -> Option<Value> {
        let plain = NumberFormat::Decimal;
        let text = |text: String| Some(Value::Text(code.cased(text)));
        let document = self.document.clone();
        let is_date = matches!(
            &*code.name,
            "DATE" | "TIME" | "CREATEDATE" | "SAVEDATE" | "PRINTDATE"
        );
        let language = is_date.then(|| self.language_at(&field.begin));
        let language = language.flatten();
        let date = |moment: DateTime, usual: &str| {
            let picture = code.switch("@").unwrap_or(usual);
            let text = moment.format(picture, language.as_deref(), source);
            Some(Value::Text(code.cased(text)))
        };
        let stored = |moment: &Option<String>| {
            let moment = source.local(DateTime::parse(moment.as_deref()?)?);
            date(moment, "M/d/yyyy h:mm:ss am/pm")
        };
        let name = code.argument(0).unwrap_or_default();
        match &*code.name {
            "PAGE" => {
                let (number, format) = source.page(&field.begin)?;
                text(code.number(number, format))
            }
            "NUMPAGES" => text(code.number(source.page_count()?, plain)),
            "SECTION" => {
                let block = field.begin.path.block as usize;
                let number = document
                    .sections()
                    .iter()
                    .filter(|(end, _)| *end < block)
                    .count();
                text(code.number(number as i32 + 1, plain))
            }
            "DATE" => date(source.now()?, "M/d/yyyy"),
            "TIME" => date(source.now()?, "h:mm am/pm"),
            "CREATEDATE" => stored(&document.core.created),
            "SAVEDATE" => stored(&document.core.modified),
            "PRINTDATE" => stored(&document.core.last_printed),
            "TITLE" | "SUBJECT" | "AUTHOR" | "KEYWORDS" | "COMMENTS" => {
                let property = document.property(&code.name);
                let named = code.argument(0).map(str::to_owned);
                text(named.or(property).unwrap_or_default())
            }
            "LASTSAVEDBY" | "REVNUM" => text(document.property(&code.name)?),
            "EDITTIME" => {
                let minutes = document.extended.get("TotalTime")?.trim().parse().ok()?;
                text(code.number(minutes, plain))
            }
            "TEMPLATE" => text(document.extended.get("Template")?),
            "NUMWORDS" => text(code.number(document.statistics(true).words as i32, plain)),
            "NUMCHARS" => text(code.number(document.statistics(true).characters as i32, plain)),
            "FILENAME" => {
                let file = source.file()?;
                let name = file.rsplit(['/', '\\']).next().unwrap_or(&file).to_owned();
                text(if code.has("p") { file } else { name })
            }
            "FILESIZE" => {
                let size = source.file_size()?;
                let size = if code.has("m") {
                    size.div_ceil(1_000_000)
                } else if code.has("k") {
                    size.div_ceil(1000)
                } else {
                    size
                };
                text(code.number(size.min(i32::MAX as u64) as i32, plain))
            }
            "DOCPROPERTY" | "INFO" => match document.property(name) {
                Some(value) => {
                    let moment = code
                        .switch("@")
                        .and_then(|_| DateTime::parse(&value))
                        .map(|moment| source.local(moment));
                    match moment {
                        Some(moment) => date(moment, ""),
                        None => text(value),
                    }
                }
                None => text("Error! Unknown document property name.".into()),
            },
            "DOCVARIABLE" => {
                let variables = document.settings.element("docVars")?;
                let value = variables.elements().find(|variable| {
                    variable
                        .attr("name")
                        .is_some_and(|own| own.eq_ignore_ascii_case(name))
                })?;
                text(value.attr("val").unwrap_or_default().to_owned())
            }
            "USERNAME" => text(code.argument(0).unwrap_or(&self.author).to_owned()),
            "USERINITIALS" => text(code.argument(0).unwrap_or(&self.initials).to_owned()),
            "SET" => Some(Value::Text(String::new())),
            "QUOTE" => text(code.arguments.join(" ")),
            "IF" => {
                let (is_so, rest) = comparison(&code.arguments)?;
                text(rest.get(usize::from(!is_so)).cloned().unwrap_or_default())
            }
            "COMPARE" => {
                let (is_so, _) = comparison(&code.arguments)?;
                text(u8::from(is_so).to_string())
            }
            "FORMTEXT" => {
                let form = document.form_at(&field.begin)?;
                let crate::FormKind::Text(form) = form.data.kind else {
                    return None;
                };
                let mut moment = |usual: &str| {
                    let picture = Some(&*form.format).filter(|picture| !picture.is_empty());
                    let language = self.language_at(&field.begin);
                    let picture = picture.unwrap_or(usual);
                    let text = source.now()?.format(picture, language.as_deref(), source);
                    Some(Value::Text(text))
                };
                match form.kind {
                    FormTextKind::CurrentDate => moment("M/d/yyyy"),
                    FormTextKind::CurrentTime => moment("h:mm am/pm"),
                    FormTextKind::Calculated => {
                        let around = Around {
                            document: &document,
                            place: &field.begin,
                        };
                        let code = form.default.trim_start_matches(['=', ' ']);
                        let value = formula::evaluate(code, &around);
                        Some(Value::Text(match value {
                            None => "!Syntax Error".into(),
                            Some(value) if form.format.is_empty() => plain_number(value),
                            Some(value) => crate::fields::number_picture(value, &form.format),
                        }))
                    }
                    _ => None,
                }
            }
            "=" => {
                let around = Around {
                    document: &document,
                    place: &field.begin,
                };
                let value = formula::evaluate(name, &around);
                text(match (value, code.switch("#")) {
                    (None, _) => "!Syntax Error".into(),
                    (Some(value), Some(picture)) => crate::fields::number_picture(value, picture),
                    (Some(value), None) if code.number_format().is_some() => {
                        code.number(value.round() as i32, plain)
                    }
                    (Some(value), None) => plain_number(value),
                })
            }
            "STYLEREF" => self.style_reference(&document, field, code),
            "NOTEREF" => self.note_reference(&document, field, code),
            "PAGEREF" => {
                let Some(bookmark) = document.bookmark(name) else {
                    return text(NO_BOOKMARK.into());
                };
                let (number, format) = source.page(&bookmark.range.start)?;
                let number = code.number(number, format);
                if code.has("p") {
                    let same = source.page(&field.begin) == source.page(&bookmark.range.start);
                    return text(if same {
                        place_word(&field.begin, &bookmark.range.start).into()
                    } else {
                        format!("on page {number}")
                    });
                }
                text(number)
            }
            "REF" => self.reference(&document, field, code, name),
            own => self.reference(&document, field, code, own),
        }
    }

    fn reference(
        &mut self,
        document: &Document,
        field: &Field,
        code: &FieldCode,
        name: &str,
    ) -> Option<Value> {
        let Some(bookmark) = document.bookmark(name) else {
            let text = document
                .variable(name)
                .unwrap_or_else(|| NOT_FOUND.to_owned());
            return Some(Value::Text(code.cased(text)));
        };
        let start = &bookmark.range.start;
        let place = code.has("p").then(|| place_word(&field.begin, start));
        if ["n", "r", "w"].iter().any(|switch| code.has(switch)) {
            let story = document.story(start.story)?;
            let from = if field.begin.story == start.story {
                &field.begin.path
            } else {
                &start.path
            };
            let mut text = number_of(self.resolver(), story, &start.path, from, code)?;
            if let Some(place) = place {
                text = format!("{text} {place}");
            }
            return Some(Value::Text(text));
        }
        if let Some(place) = place {
            return Some(Value::Text(code.cased(place.into())));
        }
        let keeps_text = code.switches.iter().any(|(name, text)| {
            name == "*"
                && text
                    .as_deref()
                    .is_none_or(|text| !text.eq_ignore_ascii_case("MERGEFORMATINET"))
        });
        let range = &bookmark.range;
        let is_paragraph = range.start.path == range.end.path
            || (range.end.offset == 0
                && range.end.path == range.start.path.with_index(range.start.path.index() + 1));
        if keeps_text {
            let text = document.text_of(range);
            return Some(Value::Text(code.cased(text.trim_end_matches('\n').into())));
        }
        let story = document.story(range.start.story)?;
        if is_paragraph {
            let paragraph = story.paragraph(&range.start.path)?;
            let end = if range.start.path == range.end.path {
                range.end.offset as usize
            } else {
                paragraph.len()
            };
            let piece = shown_text(&paragraph.slice(range.start.offset as usize..end));
            return Some(Value::Piece(piece));
        }
        let mut blocks: Vec<Arc<Block>> = self.copy_range(range).document().body().blocks.clone();
        super::fragment::change_paragraphs(&mut blocks, &mut |paragraph| {
            *paragraph = shown_text(paragraph);
        });
        Some(Value::Blocks(blocks))
    }

    fn style_reference(
        &mut self,
        document: &Document,
        field: &Field,
        code: &FieldCode,
    ) -> Option<Value> {
        let name = code.argument(0)?;
        // A number alone is the level of a heading.
        let style = match name.parse::<u8>() {
            Ok(level) => document.styles.by_name(&format!("heading {level}")),
            Err(_) => document.styles.by_name(name),
        };
        let none = || {
            Some(Value::Text(
                "Error! No text of specified style in document.".into(),
            ))
        };
        let Some(style) = style else { return none() };
        let (id, name) = (style.id.clone(), style.link.clone());
        // Headers have theirs from the page, which the layout knows.
        if field.begin.story != StoryId::BODY {
            return None;
        }
        let body = document.body().clone();
        let resolver = self.resolver();
        let fits = |paragraph: &Paragraph| {
            *resolver.paragraph_style(&paragraph.props) == id
                || paragraph.runs.iter().any(|run| {
                    run.props
                        .style
                        .as_ref()
                        .is_some_and(|own| *own == id || Some(own) == name.as_ref())
                })
        };
        let found = {
            let before = body
                .paragraphs(&body.first(), &field.begin.path)
                .filter(|(path, paragraph)| *path != field.begin.path && fits(paragraph))
                .last();
            before.or_else(|| {
                body.paragraphs(&field.begin.path, &body.last())
                    .find(|(path, paragraph)| *path != field.begin.path && fits(paragraph))
            })
        };
        let Some((path, paragraph)) = found else {
            return none();
        };
        if ["n", "r", "w"].iter().any(|switch| code.has(switch)) {
            return number_of(resolver, &body, &path, &field.begin.path, code).map(Value::Text);
        }
        if code.has("p") {
            let place = Position::new(StoryId::BODY, path, 0);
            return Some(Value::Text(place_word(&field.begin, &place).into()));
        }
        Some(Value::Text(code.cased(paragraph.plain_text())))
    }

    fn note_reference(
        &mut self,
        document: &Document,
        field: &Field,
        code: &FieldCode,
    ) -> Option<Value> {
        let Some(bookmark) = document.bookmark(code.argument(0)?) else {
            return Some(Value::Text(NO_BOOKMARK.into()));
        };
        let range = &bookmark.range;
        let (endnote, index) = [false, true].into_iter().find_map(|endnote| {
            let index = self
                .note_references(endnote)
                .iter()
                .position(|(at, _)| *at >= range.start && *at <= range.end)?;
            Some((endnote, index))
        })?;
        let props = document.settings.notes(endnote);
        let usual = if endnote {
            NumberFormat::LowerRoman
        } else {
            NumberFormat::Decimal
        };
        let number = index as i32 + props.start.unwrap_or(1);
        let mut text = numbers::format(number, props.format.unwrap_or(usual), None, None);
        if code.has("p") {
            text = format!("{text} {}", place_word(&field.begin, &range.start));
        }
        if code.has("f") {
            let style = self.need_style(if endnote {
                "endnote reference"
            } else {
                "footnote reference"
            });
            let mut piece = Paragraph::default();
            let props = Arc::new(RunProps {
                style,
                ..RunProps::default()
            });
            piece.push_text(&text, &props);
            return Some(Value::Piece(piece));
        }
        Some(Value::Text(text))
    }

    /// Lets a field show something. What is selected behind it stays selected.
    pub(super) fn set_value(&mut self, field: &Field, code: &FieldCode, value: Value) {
        self.put_value(field, code, value);
        let story = self.document.story(field.begin.story);
        let Some(now) = story.and_then(|story| story.field_from(&field.begin)) else {
            return;
        };
        let shown = field.separator.as_ref().unwrap_or(&field.end);
        self.selection = self.selection.carried(shown, &field.end, &now.end);
    }

    /// Puts what a field shows in the place of what it showed before.
    fn put_value(&mut self, field: &Field, code: &FieldCode, value: Value) {
        let old = field.result();
        let unchanged = |text: &str| {
            old.as_ref().is_some_and(|old| {
                old.start.path == old.end.path && self.document.text_of(old) == text
            })
        };
        let is_same = match &value {
            Value::Text(text) => unchanged(text),
            Value::Piece(piece) => unchanged(&piece.plain_text()),
            Value::Blocks(_) => false,
        };
        if is_same {
            return;
        }
        let Some(paragraph) = self.paragraph_at(&field.begin) else {
            return;
        };
        let props_of = |position: &Position| {
            self.paragraph_at(position)
                .and_then(|paragraph| paragraph.run_of(position.offset as usize))
                .map(|run| run.props.clone())
        };
        let format = |name: &str| {
            code.switches.iter().any(|(switch, text)| {
                switch == "*"
                    && text
                        .as_deref()
                        .is_some_and(|text| text.eq_ignore_ascii_case(name))
            })
        };
        let letter = (field.begin.offset as usize + 1..paragraph.len())
            .find(|at| paragraph.text[*at] > 0x20)
            .map(|at| field.begin.with_offset(at));
        let own = letter.as_ref().and_then(props_of);
        let before = old
            .as_ref()
            .filter(|old| !old.is_empty())
            .and_then(|old| props_of(&old.start));
        let props = if format("MERGEFORMAT") {
            before.or(own)
        } else {
            own
        };
        let props = props.or_else(|| props_of(&field.begin)).unwrap_or_default();
        let mark = paragraph
            .run_of(field.begin.offset as usize)
            .map(|run| (run.props.clone(), run.wrap.clone()))
            .unwrap_or_default();
        let old = match old {
            Some(old) => old,
            None => {
                if matches!(&value, Value::Text(text) if text.is_empty()) {
                    return;
                }
                let mut piece = Paragraph::default();
                piece.push_object(Object::FieldSeparator, &mark.0, mark.1.clone());
                TextRange::at(self.put_piece(&field.end, &piece))
            }
        };
        // The paragraph of the end keeps its looks when there are paragraphs before it.
        let tail = (old.start.path != old.end.path)
            .then(|| {
                self.paragraph_at(&old.end)
                    .map(|paragraph| (paragraph.props.clone(), paragraph.mark.clone()))
            })
            .flatten();
        let at = self.erase(&old).start;
        match value {
            Value::Text(text) => {
                let mut piece = Paragraph::default();
                for (index, line) in text.split('\n').enumerate() {
                    if index > 0 {
                        piece.push_units("\n", &props, Content::Text, mark.1.clone());
                    }
                    piece.push_units(line, &props, Content::Text, mark.1.clone());
                }
                self.put_piece(&at, &piece);
            }
            Value::Piece(mut piece) => {
                for run in &mut piece.runs {
                    run.wrap.clone_from(&mark.1);
                }
                piece.normalize();
                self.put_piece(&at, &piece);
            }
            Value::Blocks(blocks) => {
                let first = blocks.first().and_then(|block| block.paragraph());
                let section = first.and_then(|paragraph| paragraph.section.clone());
                let first =
                    first.map(|paragraph| (paragraph.props.clone(), paragraph.mark.clone()));
                let several = blocks.len() > 1;
                let end = self.put_blocks(&at, blocks, false);
                if !several {
                    return;
                }
                if section.is_some() {
                    self.update_paragraph(at.story, &at.path, |paragraph| {
                        paragraph.section = section;
                    });
                }
                let alone = field.begin.offset.eq(&0);
                if let (Some((props, mark)), true) = (first, alone) {
                    self.update_paragraph(at.story, &at.path, |paragraph| {
                        paragraph.props = props;
                        paragraph.mark = mark;
                    });
                }
                if let Some((props, mark)) = tail {
                    self.update_paragraph(end.story, &end.path, |paragraph| {
                        paragraph.props = props;
                        paragraph.mark = mark;
                    });
                }
            }
        }
    }
}

fn place_word(from: &Position, to: &Position) -> &'static str {
    if to < from {
        "above"
    } else {
        "below"
    }
}

/// The text of a paragraph as it is shown: without codes, marks and points, and without notes
/// and comments.
pub(super) fn shown_text(paragraph: &Paragraph) -> Paragraph {
    let mut shown = Paragraph {
        props: paragraph.props.clone(),
        mark: paragraph.mark.clone(),
        ..Paragraph::default()
    };
    let mut codes: Vec<bool> = Vec::new();
    for (start, run) in paragraph.spans() {
        let drops = match &run.content {
            Content::Code => true,
            Content::Text => false,
            Content::Object(object) => match &**object {
                Object::FieldBegin(_) => {
                    codes.push(true);
                    true
                }
                Object::FieldSeparator => {
                    if let Some(in_code) = codes.last_mut() {
                        *in_code = false;
                    }
                    true
                }
                Object::FieldEnd => {
                    codes.pop();
                    true
                }
                Object::Note { .. } | Object::Comment { .. } => true,
                Object::Drawing(drawing) => drawing.anchor.is_some(),
                _ => false,
            },
        };
        if drops || codes.contains(&true) {
            continue;
        }
        let end = start + run.length as usize;
        shown.text.extend_from_slice(&paragraph.text[start..end]);
        shown.push_run(end - start, &run.props, run.content.clone(), None);
    }
    shown
}

impl Editor {
    /// The identifier of a style that the document has or gets, for paragraphs of lists of
    /// contents.
    pub(super) fn level_style(&mut self, stem: &str, level: u8) -> Option<Str> {
        self.need_style(&format!("{stem} {level}"))
    }
}
