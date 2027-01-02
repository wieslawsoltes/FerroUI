//! The document as a file of another kind.

use crate::host::Word;
use ferroui_base::layout::Orientation;
use ferroui_base::Ref;
use ferroui_controls::{CheckBox, Control};
use ferroui_controls_word::{Markup, WordCommand, WordPrintOptions};
use std::rc::Rc;
use studio_support::backstage::{action, heading, stack, Context, Page};

/// What a PDF document has in it, and the button that writes it.
pub struct ExportPage {
    markup: Ref<CheckBox>,
    background: Ref<CheckBox>,
    archival: Ref<CheckBox>,
}

fn check(label: &str, is_on: bool) -> Ref<CheckBox> {
    let check = CheckBox::new();
    check.set_content(Some(Rc::new(label.to_owned())));
    check.set_is_checked(Some(is_on));
    check
}

impl ExportPage {
    pub fn new(context: &Context<Word>) -> (Rc<Self>, Ref<Control>) {
        let content = stack(Orientation::Vertical, 8.0);
        content.children().add(heading("PDF Document"));
        let this = Rc::new(Self {
            markup: check("Show changes and their authors", true),
            background: check("Color of the pages", true),
            archival: check("For archives (PDF/A)", false),
        });
        content.children().add(this.markup.clone());
        content.children().add(this.background.clone());
        content.children().add(this.archival.clone());
        let (context, weak) = (context.clone(), Rc::downgrade(&this));
        let about = "Keeps the pages, the fonts and the text. Everybody can read it.";
        content.children().add(action(
            "Export",
            "Create a PDF Document",
            about,
            move || {
                let Some(this) = weak.upgrade() else { return };
                let options = this.options();
                context.leave(|word| {
                    word.editor().set_print_options(options);
                    word.editor().run(WordCommand::ExportPdf);
                });
            },
        ));
        (this, content.upcast())
    }

    fn options(&self) -> WordPrintOptions {
        WordPrintOptions {
            markup: (self.markup.is_checked() != Some(true)).then_some(Markup::Final),
            with_background: self.background.is_checked() == Some(true),
            is_archival: self.archival.is_checked() == Some(true),
            ..WordPrintOptions::default()
        }
    }
}

impl Page for ExportPage {}
