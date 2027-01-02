//! Mail merge: the list of the people who get the document, and the letter that is shown.

use crate::canvas::WordCanvas;
use crate::commands::WordCommand;
use crate::session::{SessionChange, Source, WordSession};
use crate::word_editor::WordEditor;
use ferroui_word_model::edit::{Action, Editor};
use ferroui_word_model::merge::{AddressParts, Merge, MergeData, MergeKind, MergeSettings};
use ferroui_word_model::{Block, Document};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// What a session knows of the merge of its document.
#[derive(Default)]
pub(crate) struct Mailing {
    recipients: Option<Rc<Merge>>,
    /// The letter that is shown, or was.
    letter: usize,
    shows_data: bool,
    highlights: bool,
    /// The address of the writer on the last envelope.
    pub sender: String,
}

/// What a list that is typed has at first.
const USUAL_COLUMNS: [&str; 13] = [
    "Title",
    "First Name",
    "Last Name",
    "Company Name",
    "Address Line 1",
    "Address Line 2",
    "City",
    "State",
    "ZIP Code",
    "Country or Region",
    "Home Phone",
    "Work Phone",
    "E-mail Address",
];

/// A list without anybody.
pub(crate) fn empty_list() -> MergeData {
    MergeData {
        columns: USUAL_COLUMNS.map(str::to_owned).into(),
        rows: vec![vec![String::new(); USUAL_COLUMNS.len()]],
    }
}

/// The tables in a file with their names.
pub(crate) fn lists_in(data: &[u8], name: &str) -> Result<Vec<(String, MergeData)>, String> {
    let path = Path::new(name);
    let extension = path.extension().unwrap_or_default();
    let extension = extension.to_string_lossy().to_ascii_lowercase();
    let lists = match &*extension {
        "csv" | "tsv" | "tab" | "txt" => vec![(String::new(), MergeData::from_bytes(data))],
        "xlsx" | "xlsm" | "xltx" | "xltm" => {
            let book = ferroui_spreadsheet_xlsx::read(data).map_err(|error| error.to_string())?;
            let (book, _) = &book;
            let lists = book.sheets().filter_map(|sheet| {
                let used = sheet.cells.used_range()?;
                let rows = (used.start.row..=used.end.row).map(|row| {
                    let columns = used.start.column..=used.end.column;
                    let cell = |column| {
                        let cell = ferroui_spreadsheet_core::CellRef { row, column };
                        book.shown_text(sheet.id, cell)
                    };
                    columns.map(cell).collect::<Vec<String>>()
                });
                Some((sheet.name.to_string(), MergeData::from_rows(rows)))
            });
            lists.collect()
        }
        _ => {
            let document = ferroui_word_model::files::read(data, Some(path));
            let document = document.map_err(|error| error.to_string())?;
            let list = MergeData::from_document(&document);
            list.map(|list| (String::new(), list)).into_iter().collect()
        }
    };
    let lists: Vec<_> = lists
        .into_iter()
        .filter(|(_, list)| !list.rows.is_empty())
        .collect();
    if lists.is_empty() {
        return Err(format!(
            "{name} has no table with a record in each row. Its first row has the names of the \
             columns."
        ));
    }
    Ok(lists)
}

impl WordSession {
    /// The kind of documents that are merged, when the document is one for a merge.
    pub fn merge_kind(&self) -> Option<MergeKind> {
        self.read(|editor| Some(editor.document().settings.merge()?.kind))
    }

    /// Makes the document one for a merge, or a usual one. Its fields stay.
    pub fn set_merge_kind(&self, kind: Option<MergeKind>) -> bool {
        if kind.is_none() {
            self.show_letter(None);
            self.mailing().borrow_mut().recipients = None;
        }
        self.change_merge(move |settings| match (kind, settings) {
            (Some(kind), settings) => Some(MergeSettings {
                kind,
                ..settings.unwrap_or_default()
            }),
            (None, _) => None,
        })
    }

    fn change_merge(
        &self,
        change: impl FnOnce(Option<MergeSettings>) -> Option<MergeSettings>,
    ) -> bool {
        let recipients = self.recipients();
        self.edit(|editor| {
            let old = editor.document().settings.merge();
            let new = change(old.clone());
            if new == old {
                return false;
            }
            let data = recipients.as_ref().map(|merge| &merge.data);
            editor.change_settings(|settings| settings.set_merge(new.as_ref(), data))
        })
    }

    /// The list with the people who get the document, once there is one.
    pub fn recipients(&self) -> Option<Rc<Merge>> {
        self.mailing().borrow().recipients.clone()
    }

    /// Takes a list for the merge. `source` is the file that it is from, which the document
    /// remembers.
    pub fn set_recipients(&self, data: MergeData, source: Option<&Path>) -> bool {
        let source = source.map(|path| path.to_string_lossy().into_owned());
        let known = self.read(|editor| editor.document().settings.merge());
        let mut merge = Merge::new(data);
        // What was said about the columns of the same file is still right.
        let known =
            known.filter(|known| known.source.is_some() && known.source == source_of(&source));
        if let Some(known) = known.filter(|known| known.parts != AddressParts::default()) {
            merge.parts = known.parts;
            merge.keeps_blank_lines = known.keeps_blank_lines;
        }
        self.update_recipients(merge, source.as_deref())
    }

    /// Changes the list: who gets the document, in which order, and what the columns are.
    pub(crate) fn update_recipients(&self, merge: Merge, source: Option<&str>) -> bool {
        if self.read(|editor| editor.read_only) {
            return false;
        }
        let (parts, keeps) = (merge.parts.clone(), merge.keeps_blank_lines);
        {
            let mut mailing = self.mailing().borrow_mut();
            mailing.letter = mailing.letter.min(merge.len().saturating_sub(1));
            mailing.recipients = Some(Rc::new(merge));
        }
        self.change_merge(|settings| {
            Some(MergeSettings {
                source: source.map(Into::into),
                parts,
                keeps_blank_lines: keeps,
                ..settings.unwrap_or_default()
            })
        });
        self.refresh_letter();
        self.raise(SessionChange {
            options: true,
            ..SessionChange::default()
        });
        true
    }

    /// The file of the list that the document names. It is not read before the user wants it.
    pub fn recipients_path(&self) -> Option<PathBuf> {
        let settings = self.read(|editor| editor.document().settings.merge())?;
        Some(PathBuf::from(&*settings.source?))
    }

    /// The letter that is shown, counted from 0, and how many there are.
    pub fn letter(&self) -> (usize, usize) {
        let mailing = self.mailing().borrow();
        let count = mailing.recipients.as_ref().map_or(0, |merge| merge.len());
        (mailing.letter, count)
    }

    /// Whether the fields show what is in the list.
    pub fn is_letter_shown(&self) -> bool {
        self.mailing().borrow().shows_data
    }

    /// Shows a letter in the fields of the document, or their names.
    pub fn show_letter(&self, letter: Option<usize>) -> bool {
        let recipients = self.recipients();
        let (_, count) = self.letter();
        if letter.is_some_and(|letter| letter >= count) {
            return false;
        }
        {
            let mut mailing = self.mailing().borrow_mut();
            if letter.is_none() && !mailing.shows_data {
                return false;
            }
            mailing.shows_data = letter.is_some();
            mailing.letter = letter.unwrap_or(mailing.letter);
        }
        self.refresh_letter();
        self.raise(SessionChange {
            options: true,
            ..SessionChange::default()
        });
        recipients.is_some()
    }

    fn refresh_letter(&self) {
        self.edit(|editor| self.fill_fields(editor));
    }

    fn fill_fields(&self, editor: &mut Editor) -> bool {
        let recipients = self.recipients();
        let source = Source { session: self };
        let (letter, _) = self.letter();
        let shown = recipients.as_deref().filter(|_| self.is_letter_shown());
        editor.show_letter(shown.map(|merge| (merge, letter)), &source)
    }

    /// Puts something of a merge into the document. Its fields show the letter that is shown.
    pub(crate) fn edit_merge(&self, edit: impl FnOnce(&mut Editor) -> bool) -> bool {
        let is_shown = self.is_letter_shown();
        self.edit(|editor| {
            editor.change(Action::InsertField, |editor| {
                let is_done = edit(editor);
                if is_done && is_shown {
                    self.fill_fields(editor);
                }
                is_done
            })
        })
    }

    pub fn highlights_merge_fields(&self) -> bool {
        self.mailing().borrow().highlights
    }

    pub fn set_highlights_merge_fields(&self, on: bool) {
        self.mailing().borrow_mut().highlights = on;
        self.raise(SessionChange {
            options: true,
            search: true,
            ..SessionChange::default()
        });
    }

    /// Writes some letters into one new document.
    pub fn merged(&self, letters: Range<usize>) -> Option<Document> {
        self.merged_with(letters, &[])
    }

    /// [`merged`](Self::merged) with the answers to what the fields ask for.
    pub fn merged_with(
        &self,
        letters: Range<usize>,
        answers: &[(String, String)],
    ) -> Option<Document> {
        let mut merge = Merge::clone(&*self.recipients()?);
        merge.answers = answers.to_vec();
        let kind = self.merge_kind().unwrap_or_default();
        let source = Source { session: self };
        Some(self.read(|editor| editor.document().merged(kind, &merge, letters, &source)))
    }

    /// Writes into the settings of a document for a file which letter is shown.
    pub(crate) fn complete_merge(&self, document: &mut Document) {
        let Some(mut settings) = document.settings.merge() else {
            return;
        };
        let Some(recipients) = self.recipients() else {
            return;
        };
        let (record, shows_data) = (self.letter().0, self.is_letter_shown());
        if (settings.record, settings.shows_data) != (record, shows_data) {
            (settings.record, settings.shows_data) = (record, shows_data);
            let own = std::sync::Arc::make_mut(&mut document.settings);
            own.set_merge(Some(&settings), Some(&recipients.data));
        }
    }

    /// Another document is open, which has another merge.
    pub(crate) fn forget_merge(&self) {
        let settings = self.read(|editor| editor.document().settings.merge());
        let mut mailing = self.mailing().borrow_mut();
        mailing.recipients = None;
        mailing.shows_data = false;
        mailing.letter = settings.map_or(0, |settings| settings.record);
    }

    /// What is wrong with the merge, or nothing.
    pub(crate) fn merge_errors(&self) -> Vec<String> {
        let Some(merge) = self.recipients() else {
            return vec!["The document has no recipients yet.".into()];
        };
        let mut errors = Vec::new();
        if merge.is_empty() {
            errors.push("Nobody in the list is to get the document.".into());
        }
        let (columns, has_fields) = self.read(|editor| {
            let document = editor.document();
            (document.merge_columns(), document.has_merge_fields())
        });
        for column in columns {
            if merge.value(0, &column).is_none() {
                errors.push(format!("The list has no column \u{201C}{column}\u{201D}."));
            }
        }
        if !has_fields {
            errors.push("The document has no merge fields, so all letters are the same.".into());
        }
        errors
    }
}

fn source_of(path: &Option<String>) -> Option<ferroui_word_model::Str> {
    path.as_deref().map(Into::into)
}

/// The lines of the address in a letter: some short ones before its text, of which one has a
/// number.
pub(crate) fn address_in(document: &Document) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut found: Vec<String> = Vec::new();
    for block in document.body().blocks.iter().take(30) {
        let text = match &**block {
            Block::Paragraph(paragraph) => paragraph.plain_text(),
            _ => String::new(),
        };
        let text = text.trim();
        if text.is_empty() || text.chars().count() > 60 {
            if (2..=7).contains(&lines.len()) {
                let has_number = |line: &String| line.contains(|char: char| char.is_ascii_digit());
                if lines.iter().any(has_number) {
                    // The one of the reader is behind the one of the writer.
                    found = std::mem::take(&mut lines);
                }
            }
            lines.clear();
        } else {
            lines.push(text.to_owned());
        }
    }
    found.join("\n")
}

impl WordCanvas {
    /// Runs a command of the merge that asks nothing.
    pub(crate) fn run_mailing(&self, command: WordCommand) -> bool {
        use WordCommand as Is;
        let Some(session) = self.session() else {
            return false;
        };
        let (letter, count) = session.letter();
        match command {
            Is::HighlightMergeFields => {
                session.set_highlights_merge_fields(!session.highlights_merge_fields());
                true
            }
            Is::PreviewMerge if session.is_letter_shown() => session.show_letter(None),
            Is::PreviewMerge => session.show_letter(Some(letter)),
            Is::FirstRecord => session.show_letter(Some(0)),
            Is::PreviousRecord => letter > 0 && session.show_letter(Some(letter - 1)),
            Is::NextRecord => session.show_letter(Some(letter + 1)),
            Is::LastRecord => count > 0 && session.show_letter(Some(count - 1)),
            Is::NextRecordRule => session.edit_merge(|editor| editor.insert_named_field("NEXT")),
            Is::MergeRecordNumber => {
                session.edit_merge(|editor| editor.insert_named_field("MERGEREC"))
            }
            Is::MergeSequenceNumber => {
                session.edit_merge(|editor| editor.insert_named_field("MERGESEQ"))
            }
            Is::UpdateLabels => session.edit_merge(Editor::spread_labels),
            _ => false,
        }
    }
}

impl WordEditor {
    /// Says what is wrong with the merge.
    pub(crate) fn check_merge(&self) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let errors = session.merge_errors();
        let text = if errors.is_empty() {
            let count = session.letter().1;
            format!("No errors were found. {count} documents can be made.")
        } else {
            errors.join("\n")
        };
        self.tell("Check for Errors", &text);
        true
    }

    /// Shows letters that were merged as a new document.
    pub(crate) fn show_merged(&self, result: Document) -> bool {
        self.leave(move |this| {
            if let Some(session) = this.session() {
                session.open(result.clone(), None);
            }
        })
    }
}
