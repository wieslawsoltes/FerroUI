//! Mail merge: fills the fields of a document with the records of a table.

use super::fields::field_piece;
use super::import::Importer;
use super::update::{comparison, FieldSource, FieldUpdate, NoSource, Value};
use super::{Action, Editor, Field, Selection};
use crate::content::*;
use crate::merge::{AddressPart, Merge, MergeKind, MergeQuestion};
use crate::props::*;
use crate::{
    fields, DateTime, Document, FieldCode, NumberFormat, Path, Position, StoryId, TextRange,
};
use rustc_hash::FxHashMap;
use std::ops::Range;
use std::sync::Arc;

const NO_COLUMN: &str = "Error! MergeField was not found in header record of data source.";

/// What is counted while the fields of a copy are filled.
struct Filler<'m> {
    merge: &'m Merge,
    source: &'m dyn FieldSource,
    /// The letter whose record is used now. Behind the last one fields are empty.
    letter: usize,
    end: usize,
    /// The number of the letter among those that are made.
    sequence: i32,
    /// The texts that fields gave a name.
    names: FxHashMap<String, String>,
    /// A field says that the letter is not wanted.
    is_skipped: bool,
}

impl Filler<'_> {
    fn go_on(&mut self) {
        self.letter += 1;
        self.sequence += 1;
    }

    fn answer(&self, question: &str, usual: &str) -> String {
        let mut answers = self.merge.answers.iter();
        let answer = answers.find(|(text, _)| text == question);
        answer.map_or(usual, |(_, answer)| answer).to_owned()
    }

    /// The text of a field for a column.
    fn field(&self, code: &FieldCode, language: Option<&str>) -> String {
        let name = code.argument(0).unwrap_or_default();
        if self.letter >= self.end {
            return String::new();
        }
        let Some(value) = self.merge.value(self.letter, name) else {
            return NO_COLUMN.into();
        };
        let mut text = value.to_owned();
        if let Some(picture) = code.switch("@") {
            let moment: Option<DateTime> = crate::merge::date_in(value);
            if let Some(moment) = moment {
                text = moment.format(picture, language, self.source);
            }
        } else if let Some(picture) = code.switch("#") {
            if let Some(number) = crate::formula::number_in(value) {
                text = fields::number_picture(number, picture);
            }
        }
        let text = code.cased(text);
        if text.is_empty() {
            return text;
        }
        let around = |switch: &str| code.switch(switch).unwrap_or_default();
        format!("{}{text}{}", around("b"), around("f"))
    }

    fn block(&self, code: &FieldCode) -> String {
        let pattern = code.switch("f").unwrap_or_default();
        let usual = code.switch("e").unwrap_or_default();
        if code.name == "GREETINGLINE" {
            let text = self.merge.fill(self.letter, pattern, true);
            return text.unwrap_or_else(|| usual.to_owned());
        }
        let leaves_country = match code.switch("c") {
            Some("1") => false,
            Some("2") => {
                let country = self.merge.part(self.letter, AddressPart::Country);
                country.eq_ignore_ascii_case(usual.trim())
            }
            _ => true,
        };
        let text = self.merge.fill(self.letter, pattern, leaves_country);
        text.unwrap_or_default()
    }
}

/// What a field of a merge shows while no record does.
fn name_shown(code: &FieldCode) -> Option<String> {
    let name = match &*code.name {
        "MERGEFIELD" => code.argument(0)?.replace('_', " "),
        "ADDRESSBLOCK" => "AddressBlock".into(),
        "GREETINGLINE" => "GreetingLine".into(),
        "MERGEREC" => "Merge Record #".into(),
        "MERGESEQ" => "Merge Sequence #".into(),
        "NEXT" => "Next Record".into(),
        "NEXTIF" => "Next Record If".into(),
        "SKIPIF" => "Skip Record If".into(),
        _ => return None,
    };
    Some(format!("\u{AB}{name}\u{BB}"))
}

/// Whether a field is replaced by its text in a letter.
fn is_filled(name: &str) -> bool {
    matches!(
        name,
        "MERGEFIELD"
            | "ADDRESSBLOCK"
            | "GREETINGLINE"
            | "MERGEREC"
            | "MERGESEQ"
            | "NEXT"
            | "NEXTIF"
            | "SKIPIF"
            | "ASK"
            | "FILLIN"
            | "IF"
            | "COMPARE"
            | "QUOTE"
            | "SET"
    )
}

/// Whether a field is there only for a merge.
fn is_of_merge(name: &str) -> bool {
    is_filled(name) && !matches!(name, "ASK" | "FILLIN" | "IF" | "COMPARE" | "QUOTE" | "SET")
}

/// The code of a field for a column.
pub fn merge_field_code(column: &str) -> String {
    let name = column.trim().replace(' ', "_");
    if name
        .chars()
        .all(|char| char.is_alphanumeric() || char == '_')
    {
        format!("MERGEFIELD {name}")
    } else {
        let plain = column.trim().replace('\\', "\\\\").replace('"', "\\\"");
        format!("MERGEFIELD \"{plain}\"")
    }
}

impl Document {
    /// The names of the columns that the fields of the document want, each once.
    pub fn merge_columns(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        self.visit_codes(&mut |code| {
            if let ("MERGEFIELD", Some(name)) = (&*code.name, code.argument(0)) {
                if !names.iter().any(|known| known == name) {
                    names.push(name.to_owned());
                }
            }
        });
        names
    }

    /// The places of the fields of a merge in a story, in the order of the text.
    pub fn merge_ranges(&self, story: StoryId) -> Vec<TextRange> {
        let Some(content) = self.story(story) else {
            return Vec::new();
        };
        let mut ranges: Vec<TextRange> = Vec::new();
        for field in content.fields(story) {
            let is_in_last = ranges.last().is_some_and(|last| field.begin < last.end);
            if !is_in_last && is_filled(&content.parsed_code(&field).name) {
                ranges.push(field.range());
            }
        }
        ranges
    }

    /// Whether the document has fields of a merge.
    pub fn has_merge_fields(&self) -> bool {
        let mut has = false;
        self.visit_codes(&mut |code| has |= is_of_merge(&code.name));
        has
    }

    /// What the fields of the document ask for, each once.
    pub fn merge_questions(&self) -> Vec<MergeQuestion> {
        let mut questions: Vec<MergeQuestion> = Vec::new();
        self.visit_codes(&mut |code| {
            let (name, text) = match &*code.name {
                "ASK" => (code.argument(0), code.argument(1)),
                "FILLIN" => (None, code.argument(0)),
                _ => return,
            };
            let Some(text) = text else { return };
            if questions.iter().all(|known| known.text != text) {
                questions.push(MergeQuestion {
                    name: name.map(str::to_owned),
                    text: text.to_owned(),
                    usual: code.switch("d").unwrap_or_default().to_owned(),
                });
            }
        });
        questions
    }

    fn visit_codes(&self, visit: &mut dyn FnMut(&FieldCode)) {
        for id in self.shown_stories() {
            if let Some(story) = self.story(id) {
                for field in story.fields(id) {
                    visit(&story.parsed_code(&field));
                }
            }
        }
    }

    /// Makes one document of a copy for each letter: with pages of their own, or as a list for a
    /// directory. A copy with several labels takes the records of as many letters.
    pub fn merged(
        &self,
        kind: MergeKind,
        merge: &Merge,
        letters: Range<usize>,
        source: &dyn FieldSource,
    ) -> Self {
        let mut base = self.clone();
        Arc::make_mut(&mut base.settings).set_merge(None, None);
        let end = letters.end.min(merge.len());
        let (mut letter, mut sequence) = (letters.start, 1);
        let mut copies: Vec<Self> = Vec::new();
        while letter < end {
            let mut editor = Editor::new(base.clone());
            let mut filler = Filler {
                merge,
                source,
                letter,
                end,
                sequence,
                names: FxHashMap::default(),
                is_skipped: false,
            };
            editor.fill_letter(&mut filler);
            letter = filler.letter + 1;
            if !filler.is_skipped {
                sequence = filler.sequence + 1;
                copies.push(editor.into_document());
            }
        }
        join(base, &copies, kind)
    }
}

/// Puts the copies of a document behind each other.
fn join(base: Document, copies: &[Document], kind: MergeKind) -> Document {
    let mut whole = base.clone();
    let body = |blocks: Vec<Arc<Block>>| {
        Arc::new(Story {
            kind: StoryKind::Body,
            blocks,
        })
    };
    let Some(first) = copies.first() else {
        let empty = Arc::new(Block::Paragraph(Paragraph::default()));
        whole.set_story(StoryId::BODY, body(vec![empty]));
        return whole;
    };
    whole = first.clone();
    let mut blocks = first.body().blocks.clone();
    let is_list = kind == MergeKind::Directory;
    // The headers that a later copy would take from the one before it.
    let missing = missing_headers(&base);
    let blank = (!is_list && !missing.is_empty() && copies.len() > 1).then(|| {
        let mut story = Story::empty(StoryKind::Header);
        story.blocks = vec![Arc::new(Block::Paragraph(Paragraph::default()))];
        whole.add_story(story)
    });
    if !is_list {
        number_from_one(&mut blocks, &mut whole.section, copies.len() > 1);
    }
    let (mut next_point, mut names) = (None, Vec::new());
    for copy in &copies[1..] {
        let mut importer = match next_point {
            None => Importer::new(copy, &mut whole, true),
            Some(next) => Importer::go_on(copy, &mut whole, next, std::mem::take(&mut names)),
        };
        // Headers without fields are the same for all.
        for (_, section) in base.sections() {
            for header in section.headers.iter().flatten() {
                let (own, new) = (base.story(header.story), copy.story(header.story));
                if matches!((own, new), (Some(own), Some(new)) if Arc::ptr_eq(own, new)) {
                    importer.keep_story(header.story);
                }
            }
        }
        if !is_list {
            importer.restart_lists();
        }
        let mut added = importer.blocks(&copy.body().blocks);
        let mut section = importer.section(&copy.section);
        (next_point, names) = {
            let (point, names) = importer.end();
            (Some(point), names)
        };
        if !is_list {
            number_from_one(&mut added, &mut section, true);
            change_first_section(&mut added, &mut section, |props| {
                props.start = Some(match (kind, props.start) {
                    (_, Some(SectionStart::Continuous) | None) => SectionStart::NextPage,
                    (_, Some(start)) => start,
                });
                let Some(story) = blank else { return };
                let headers = props.headers.get_or_insert_with(Vec::new);
                headers.extend(missing.iter().map(|known| HeaderRef { story, ..*known }));
            });
            end_section(&mut blocks, std::mem::replace(&mut whole.section, section));
        }
        blocks.append(&mut added);
    }
    whole.set_story(StoryId::BODY, body(blocks));
    whole
}

/// The headers and footers that a later section of a document has and the first one has not.
fn missing_headers(document: &Document) -> Vec<HeaderRef> {
    let sections = document.sections();
    let of = |section: &Arc<SectionProps>| section.headers.clone().unwrap_or_default();
    let first = sections.first().map(|(_, section)| of(section));
    let mut missing = Vec::new();
    for header in sections.iter().skip(1).flat_map(|(_, section)| of(section)) {
        let is_same =
            |known: &HeaderRef| known.kind == header.kind && known.footer == header.footer;
        if !first.iter().flatten().any(is_same) && !missing.iter().any(is_same) {
            missing.push(header);
        }
    }
    missing
}

/// Changes the first section of some blocks, which can be the one at their end.
fn change_first_section(
    blocks: &mut [Arc<Block>],
    last: &mut Arc<SectionProps>,
    change: impl FnOnce(&mut SectionProps),
) {
    let first = blocks.iter_mut().find(|block| {
        let paragraph = block.paragraph();
        paragraph.is_some_and(|paragraph| paragraph.section.is_some())
    });
    let section = match first.map(Arc::make_mut) {
        Some(Block::Paragraph(paragraph)) => paragraph.section.as_mut(),
        _ => None,
    };
    change(Arc::make_mut(section.unwrap_or(last)));
}

/// The pages of each letter are counted anew.
fn number_from_one(blocks: &mut [Arc<Block>], last: &mut Arc<SectionProps>, is_one_of: bool) {
    if is_one_of {
        change_first_section(blocks, last, |props| {
            let numbers = props.page_numbers.get_or_insert_with(Default::default);
            numbers.start.get_or_insert(1);
        });
    }
}

/// Ends a section with the last of some blocks.
fn end_section(blocks: &mut Vec<Arc<Block>>, section: Arc<SectionProps>) {
    let is_free = blocks.last().is_some_and(|block| {
        let paragraph = block.paragraph();
        paragraph.is_some_and(|paragraph| paragraph.section.is_none())
    });
    if !is_free {
        blocks.push(Arc::new(Block::Paragraph(Paragraph::default())));
    }
    if let Some(Block::Paragraph(paragraph)) = blocks.last_mut().map(Arc::make_mut) {
        paragraph.section = Some(section);
    }
}

impl Editor {
    /// Shows a letter in the fields of the document, or the names of the fields.
    pub fn show_letter(
        &mut self,
        letter: Option<(&Merge, usize)>,
        source: &dyn FieldSource,
    ) -> bool {
        if self.read_only {
            return false;
        }
        let before = self.version();
        self.change(Action::ShowLetter, |editor| {
            editor.untracked += 1;
            match letter {
                Some((merge, letter)) => {
                    let mut filler = Filler {
                        merge,
                        source,
                        letter,
                        end: merge.len(),
                        sequence: letter as i32 + 1,
                        names: FxHashMap::default(),
                        is_skipped: false,
                    };
                    editor.fill_stories(&mut filler, false);
                }
                None => editor.show_names(),
            }
            editor.untracked -= 1;
        });
        self.version() != before
    }

    fn show_names(&mut self) {
        for id in self.document.shown_stories() {
            let Some(story) = self.document.story(id).cloned() else {
                continue;
            };
            for field in story.fields(id).into_iter().rev() {
                let code = story.parsed_code(&field);
                if let Some(name) = name_shown(&code) {
                    let now = self.document.story(id);
                    let now = now.and_then(|story| story.field_from(&field.begin));
                    if let Some(now) = now {
                        self.set_value(&now, &code, Value::Text(name));
                    }
                }
            }
        }
    }

    /// Makes a letter of the document: its fields become text.
    fn fill_letter(&mut self, filler: &mut Filler) {
        self.change(Action::ShowLetter, |editor| {
            editor.untracked += 1;
            editor.fill_stories(filler, true);
            // Sums of the data in tables.
            let start = editor.document.start_of(StoryId::BODY);
            let end = editor.document.end_of(StoryId::BODY);
            let whole = TextRange { start, end };
            editor.update_turn(&whole, 1, FieldUpdate::All, &NoSource);
            editor.untracked -= 1;
        });
    }

    /// The body goes through the records. What is beside it is filled for the first one.
    fn fill_stories(&mut self, filler: &mut Filler, ends: bool) {
        let first = (filler.letter, filler.sequence);
        let mut last = first;
        for id in self.document.shown_stories() {
            self.fill_story(id, filler, ends);
            if id == StoryId::BODY {
                last = (filler.letter, filler.sequence);
            }
            (filler.letter, filler.sequence) = first;
        }
        (filler.letter, filler.sequence) = last;
    }

    fn fill_story(&mut self, id: StoryId, filler: &mut Filler, ends: bool) {
        let Some(story) = self.document.story(id).cloned() else {
            return;
        };
        let fields = story.fields(id);
        let mut values: Vec<(Field, FieldCode, Value, bool)> = Vec::new();
        for field in &fields {
            // What is in a field that is filled went into its text.
            if values
                .last()
                .is_some_and(|(last, ..)| last.end > field.begin)
            {
                continue;
            }
            if let Some((code, value)) = self.filled(&story, field, filler) {
                let is_in_code = fields
                    .iter()
                    .any(|outer| outer.begin < field.begin && field.end < *outer.code_end());
                values.push((field.clone(), code, value, is_in_code));
            }
        }
        let mut done: Option<Path> = None;
        for (field, code, value, is_in_code) in values.into_iter().rev() {
            if done.as_ref().is_some_and(|path| *path != field.begin.path) {
                self.drop_blank_line(id, done.take(), filler);
            }
            self.set_value(&field, &code, value);
            if ends {
                self.make_text(&field.begin, is_in_code);
                done = Some(field.begin.path);
            }
        }
        self.drop_blank_line(id, done, filler);
    }

    /// Takes the marks and the code of a field away.
    fn make_text(&mut self, begin: &Position, is_in_code: bool) {
        let story = self.document.story(begin.story);
        let Some(field) = story.and_then(|story| story.field_from(begin)) else {
            return;
        };
        let behind = |at: &Position| at.with_offset(at.offset as usize + 1);
        if is_in_code {
            // It goes on as a part of the code around it.
            let (from, to) = (field.code_end().offset, field.end.offset);
            self.update_paragraph(begin.story, &field.end.path, |paragraph| {
                let mut at = 0;
                for run in &mut paragraph.runs {
                    let is_in = at >= from && at < to;
                    if is_in && matches!(run.content, Content::Text) {
                        run.content = Content::Code;
                    }
                    at += run.length;
                }
            });
        }
        if field.separator.is_some() {
            self.cut(&TextRange::new(field.end.clone(), behind(&field.end)));
        }
        self.cut(&TextRange::new(begin.clone(), behind(field.code_end())));
    }

    /// Takes a line away that has nothing because the data has nothing for it.
    fn drop_blank_line(&mut self, id: StoryId, path: Option<Path>, filler: &Filler) {
        let Some(path) = path.filter(|_| !filler.merge.keeps_blank_lines) else {
            return;
        };
        let Some(story) = self.document.story(id) else {
            return;
        };
        let is_blank = story.paragraph(&path).is_some_and(|paragraph| {
            let text = String::from_utf16_lossy(&paragraph.text);
            text.trim().is_empty() && paragraph.section.is_none() && paragraph.points.is_empty()
        });
        let index = path.index();
        let is_needed = story.blocks_beside(&path).is_none_or(|blocks| {
            // A cell and a document end with a paragraph.
            let is_last = index + 1 == blocks.len();
            let before = index.checked_sub(1).and_then(|before| blocks.get(before));
            is_last && before.is_none_or(|block| block.paragraph().is_none())
        });
        if is_blank && !is_needed {
            self.replace_blocks(id, &path, 1, Vec::new());
        }
    }

    /// What a field shows in a letter; nothing for one that has nothing to do with it.
    fn filled(
        &mut self,
        story: &Story,
        field: &Field,
        filler: &mut Filler,
    ) -> Option<(FieldCode, Value)> {
        let plain = story.parsed_code(field);
        let name = plain.name.as_str();
        let named = match name {
            "REF" => plain.argument(0).unwrap_or_default(),
            name => name,
        };
        let named = filler.names.get(&named.to_ascii_uppercase()).cloned();
        if let Some(text) = named {
            let text = plain.cased(text);
            return Some((plain, Value::Text(text)));
        }
        if !is_filled(name) && name != "=" {
            return None;
        }
        let mut has_data = false;
        let code = story.code_with(field, &mut |inner| {
            let (_, value) = self.filled(story, inner, filler)?;
            has_data = true;
            match value {
                Value::Text(text) => Some(text),
                Value::Piece(piece) => Some(piece.plain_text()),
                Value::Blocks(_) => None,
            }
        });
        // A formula without data is one of the document.
        if name == "=" && !has_data {
            return None;
        }
        let code = FieldCode::parse(&code);
        let text = match &*code.name {
            "MERGEFIELD" => {
                let has_picture = code.switch("@").is_some();
                let language = has_picture.then(|| self.language_at(&field.begin));
                filler.field(&code, language.flatten().as_deref())
            }
            "ADDRESSBLOCK" | "GREETINGLINE" if filler.letter >= filler.end => String::new(),
            "ADDRESSBLOCK" | "GREETINGLINE" => filler.block(&code),
            "MERGEREC" => {
                let row = filler.merge.chosen.get(filler.letter);
                let number = row.map_or(0, |row| *row as i32 + 1);
                code.number(number, NumberFormat::Decimal)
            }
            "MERGESEQ" => code.number(filler.sequence, NumberFormat::Decimal),
            "NEXT" => {
                filler.go_on();
                String::new()
            }
            "NEXTIF" => {
                if comparison(&code.arguments).is_some_and(|(is_so, _)| is_so) {
                    filler.go_on();
                }
                String::new()
            }
            "SKIPIF" => {
                filler.is_skipped |= comparison(&code.arguments).is_some_and(|(is_so, _)| is_so);
                String::new()
            }
            "ASK" => {
                let question = code.argument(1).unwrap_or_default();
                let answer = filler.answer(question, code.switch("d").unwrap_or_default());
                let name = code.argument(0).unwrap_or_default().to_ascii_uppercase();
                filler.names.insert(name, answer);
                String::new()
            }
            "FILLIN" => {
                let question = code.argument(0).unwrap_or_default();
                filler.answer(question, code.switch("d").unwrap_or_default())
            }
            "SET" => {
                let name = code.argument(0).unwrap_or_default().to_ascii_uppercase();
                let value = code.argument(1).unwrap_or_default().to_owned();
                filler.names.insert(name, value);
                String::new()
            }
            _ => {
                let value = self.value_of(field, &code, filler.source)?;
                return Some((code, value));
            }
        };
        Some((code, Value::Text(text)))
    }

    /// Puts a field for a column of the data at the caret.
    pub fn insert_merge_field(&mut self, column: &str) -> bool {
        self.insert_named_field(&merge_field_code(column))
    }

    /// Puts a field of a merge at the caret, which shows its name until a letter is shown.
    pub fn insert_named_field(&mut self, code: &str) -> bool {
        let name = name_shown(&FieldCode::parse(code));
        self.insert_field(code, &name.unwrap_or_default())
    }

    /// Puts a field that compares a column with a text at the caret: one of two texts, as `IF`
    /// has them, or `NEXTIF` and `SKIPIF` without texts.
    pub fn insert_merge_rule(
        &mut self,
        name: &str,
        column: &str,
        sign: &str,
        value: &str,
        texts: Option<[&str; 2]>,
    ) -> bool {
        if !self.can_edit_selection() {
            return false;
        }
        let plain = |text: &str| text.replace('\\', "\\\\").replace('"', "\\\"");
        let props = self.typing_props();
        self.change(Action::InsertField, |editor| {
            editor.delete_selected();
            let at = editor.selection.focus.clone();
            let wrap = editor.wrap_at(&at);
            let mut behind = format!(" {sign} \"{}\" ", plain(value));
            if let Some([one, other]) = texts {
                behind.push_str(&format!("\"{}\" \"{}\" ", plain(one), plain(other)));
            }
            let shown = match texts {
                Some([_, other]) => other.to_owned(),
                None => name_shown(&FieldCode::parse(name)).unwrap_or_default(),
            };
            // The column is a field in the code of this one.
            let mut piece = field_piece(&format!(" {name} "), &shown, &props, wrap.clone());
            let column = merge_field_code(column);
            let code = FieldCode::parse(&column);
            let shown = name_shown(&code).unwrap_or_default();
            let inner = field_piece(&format!(" {column} "), &shown, &props, wrap.clone());
            let start = name.len() + 3;
            let mut rest = Paragraph::default();
            rest.push_units(&behind, &props, Content::Code, wrap);
            piece.insert(start, &rest);
            piece.insert(start, &inner);
            let end = editor.put_piece(&at, &piece);
            editor.selection = Selection::at(end);
        });
        self.typing = None;
        true
    }

    /// Puts the first label of a page into all others, each with the next record.
    pub fn spread_labels(&mut self) -> bool {
        let blocks = &self.document.body().blocks;
        let found = blocks
            .iter()
            .enumerate()
            .find_map(|(index, block)| Some((index, block.table()?.clone())));
        let Some((index, table)) = found.filter(|_| !self.read_only) else {
            return false;
        };
        let Some(first) = table
            .rows
            .first()
            .and_then(|row| row.cells.first())
            .cloned()
        else {
            return false;
        };
        let width = |cell: &Cell| match cell.props.width {
            Some(Measure::Twips(width)) => width,
            _ => 0,
        };
        let is_label = |cell: &Cell| (width(cell) - width(&first)).abs() <= width(&first) / 20;
        let mut next = first.blocks.clone();
        let mark = field_piece(
            " NEXT ",
            &name_shown(&FieldCode::parse("NEXT")).unwrap_or_default(),
            &Arc::default(),
            None,
        );
        match next.first_mut().map(Arc::make_mut) {
            Some(Block::Paragraph(paragraph)) => paragraph.insert(0, &mark),
            _ => next.insert(0, Arc::new(Block::Paragraph(mark))),
        }
        let source = self.document.clone();
        self.change(Action::InsertField, |editor| {
            let mut table = table;
            let mut importer = Importer::new(&source, &mut editor.document, true);
            for (at, row) in table.rows.iter_mut().enumerate() {
                let row = Arc::make_mut(row);
                for (place, cell) in row.cells.iter_mut().enumerate() {
                    if (at, place) != (0, 0) && is_label(cell) {
                        importer.forget_stories();
                        Arc::make_mut(cell).blocks = importer.blocks(&next);
                    }
                }
            }
            let path = Path::top(index);
            editor.replace_blocks(StoryId::BODY, &path, 1, vec![Arc::new(Block::Table(table))]);
        });
        true
    }
}
