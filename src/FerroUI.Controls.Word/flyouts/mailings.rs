//! The menus of a mail merge.

use super::menus::groups;
use crate::commands::WordCommand as C;
use crate::menus::{commands, Entry};
use crate::session::WordSession;
use crate::word_editor::WordEditor;
use ferroui_word_model::merge::{AddressPart, MergeKind};
use std::rc::Rc;

fn run(name: impl Into<String>, is_on: bool, run: impl Fn(&WordEditor) + 'static) -> Entry {
    Entry::Other(name.into(), is_on, Rc::new(run))
}

/// The kinds of documents.
pub(super) fn kinds(session: &WordSession) -> Vec<Entry> {
    let now = session.merge_kind();
    let kind = |kind: Option<MergeKind>, name: &str| {
        run(name, now == kind, move |this| {
            if let Some(session) = this.session() {
                session.set_merge_kind(kind);
            }
        })
    };
    groups([
        vec![
            kind(Some(MergeKind::Letters), MergeKind::Letters.title()),
            kind(Some(MergeKind::Email), MergeKind::Email.title()),
            C::EnvelopeDialog.into(),
            C::LabelDialog.into(),
            kind(Some(MergeKind::Directory), MergeKind::Directory.title()),
        ],
        vec![kind(None, "Normal Document")],
    ])
}

/// Where the people come from.
pub(super) fn recipients(session: &WordSession) -> Vec<Entry> {
    let path = session.recipients_path();
    let path = path.filter(|_| session.recipients().is_none());
    let name = path.as_ref().and_then(|path| path.file_name());
    let known = name.map(|name| {
        let name = format!("Use \u{201C}{}\u{201D}", name.to_string_lossy());
        run(name, false, |this| {
            this.run(C::RecipientsOfDocument);
        })
    });
    groups([
        known.into_iter().collect(),
        commands(&[C::RecipientsFromFile, C::NewRecipientsDialog]),
    ])
}

/// The columns of the list, and the parts of addresses that they stand for.
pub(super) fn fields(session: &WordSession) -> Vec<Entry> {
    let insert = |name: &str| {
        let column = name.to_owned();
        run(name, false, move |this| {
            if let Some(session) = this.session() {
                session.edit_merge(|editor| editor.insert_merge_field(&column));
                this.canvas().focus();
            }
        })
    };
    let Some(merge) = session.recipients() else {
        // The usual names, until there is a list.
        return AddressPart::ALL
            .iter()
            .take(12)
            .map(|part| insert(part.title()))
            .collect();
    };
    merge.data.columns.iter().map(|name| insert(name)).collect()
}

pub(super) fn rules() -> Vec<Entry> {
    groups([
        commands(&[C::AskDialog, C::FillInDialog, C::IfRuleDialog]),
        commands(&[C::MergeRecordNumber, C::MergeSequenceNumber]),
        commands(&[
            C::NextRecordRule,
            C::NextRecordIfDialog,
            C::SkipRecordIfDialog,
        ]),
        commands(&[C::SetBookmarkDialog]),
    ])
}

pub(super) fn endings() -> Vec<Entry> {
    commands(&[
        C::MergeToDocumentDialog,
        C::MergeToPrinterDialog,
        C::MergeToPdfDialog,
    ])
}
