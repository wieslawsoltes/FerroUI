//! What makes a file smaller and takes out of it what nobody else needs to have.

use super::dialogs::Questions;
use super::PresentationEditor;
use crate::panes::form::label;
use ferroui_base::media::TextWrapping;
use ferroui_presentation::edit::{CompressOptions, Personal};

/// The resolutions of pictures with their names, in pixels for an inch.
const RESOLUTIONS: [(&str, Option<u32>); 5] = [
    ("Keep all pixels", None),
    ("Large screens (330 ppi)", Some(330)),
    ("Print (220 ppi)", Some(220)),
    ("Web (150 ppi)", Some(150)),
    ("E-mail (96 ppi)", Some(96)),
];

fn name_of(what: Personal) -> &'static str {
    match what {
        Personal::Comments => "Comments",
        Personal::Properties => "Author and other properties",
        Personal::Notes => "Notes of slides",
        Personal::HiddenShapes => "Hidden objects on slides",
        Personal::OutsideShapes => "Objects beside slides",
    }
}

fn note(text: &str) -> ferroui_base::Ref<ferroui_controls::TextBlock> {
    let note = label(text);
    note.set_max_width(400.0);
    note.set_text_wrapping(TextWrapping::Wrap);
    note
}

impl PresentationEditor {
    /// Shows what the file has that its author may not want to give away, and removes what is
    /// chosen of it.
    pub(super) fn ask_to_inspect(&self) -> bool {
        let Some(session) = self.session() else { return false };
        const TITLE: &str = "Inspect Document";
        let found = session.read(|editor| Personal::ALL.map(|what| (what, editor.count_personal(what))));
        if found.iter().all(|(_, count)| *count == 0) {
            self.tell(TITLE, "There are no comments, notes, properties or hidden objects in this presentation.");
            return true;
        }
        let questions = Questions::new();
        questions.add(note("What others may not be meant to see. Choose what is removed from the presentation."));
        let checks = found.map(|(what, count)| {
            let check = questions.check(&format!("{} ({count})", name_of(what)), count > 0);
            check.set_is_enabled(count > 0);
            (what, check)
        });
        self.ask(TITLE, &questions, &[("Remove", false)], None, move |_, _| {
            session.edit(|editor| {
                for (what, check) in &checks {
                    if check.is_checked() == Some(true) {
                        editor.remove_personal(*what);
                    }
                }
            });
            true
        })
    }

    pub(super) fn ask_to_compress(&self) -> bool {
        let Some(session) = self.session() else { return false };
        const TITLE: &str = "Compress Pictures";
        let usual = CompressOptions::default();
        let questions = Questions::new();
        let only = questions.check("Apply only to the selected pictures", !usual.all);
        let cropped = questions.check("Delete cropped areas of pictures", usual.deletes_cropped);
        let index = RESOLUTIONS.iter().position(|(_, resolution)| *resolution == usual.resolution);
        let names = RESOLUTIONS.map(|(name, _)| name);
        let resolution = questions.choice("Resolution", &names, index.unwrap_or(0));
        self.ask(TITLE, &questions, &[("OK", false)], None, move |this, _| {
            let index = usize::try_from(resolution.selected_index()).unwrap_or(0);
            let options = CompressOptions {
                all: only.is_checked() != Some(true),
                resolution: RESOLUTIONS.get(index).and_then(|(_, resolution)| *resolution),
                deletes_cropped: cropped.is_checked() == Some(true),
            };
            match session.edit(|editor| editor.compress_pictures(options)) {
                Some(saved) => {
                    let saved = format!("The pictures need {:.0} kB less.", (saved as f64 / 1_000.0).ceil());
                    this.tell(TITLE, &saved);
                }
                None => this.tell(TITLE, "The pictures have no more pixels than they need."),
            }
            true
        })
    }
}
