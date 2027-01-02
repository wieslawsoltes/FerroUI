//! The pages of the File page that only documents have.

mod export;
mod new;

use crate::host::Word;
use ferroui_base::Ref;
use ferroui_controls::Window;
use ferroui_controls_word::{Markup, WordPrintOptions};
use ferroui_printing::PageRange;
use std::rc::Rc;
use studio_support::backstage::{Backstage, Context, Entry, PrintChoices, PrintPage, PrintSetup};
use studio_support::ribbon::StudioRibbon;

/// The options of a print for what was chosen on the page.
fn options(word: &Word, choices: &PrintChoices) -> WordPrintOptions {
    let (page, _) = word.page();
    let chosen = |index: usize| choices.lists.get(index).copied().unwrap_or(0);
    let pages = match chosen(0) {
        1 => Some(vec![page - 1]),
        2 => {
            let text = choices
                .texts
                .first()
                .map(String::as_str)
                .unwrap_or_default();
            let ranges = PageRange::parse_list(text)
                .ok()
                .filter(|ranges| !ranges.is_empty());
            // Without a number everything is printed, and not nothing.
            ranges.map(|ranges| {
                let count = word.session().layout(|layout, _| {
                    layout.finish();
                    layout.page_count()
                });
                let is_meant = |page: &usize| ranges.iter().any(|range| range.contains(page + 1));
                (0..count).filter(is_meant).collect()
            })
        }
        _ => None,
    };
    WordPrintOptions {
        pages,
        markup: (chosen(1) == 1).then_some(Markup::Final),
        with_background: choices.checks.first() == Some(&true),
        ..WordPrintOptions::default()
    }
}

const PRINT: PrintSetup<Word> = PrintSetup {
    lists: &[
        ("Pages", &["All Pages", "Current Page", "Custom Range"]),
        ("Changes", &["As Shown", "Without Markup"]),
    ],
    texts: &[("Range", "1-3, 5")],
    checks: &["Print the color of the pages"],
    has_paper: false,
    usual: |_| PrintChoices {
        lists: vec![0, 0],
        texts: vec![String::new()],
        checks: vec![false],
    },
    ticket: |word, choices| options(word, choices).ticket(word.session()),
    pages: |word, choices| word.session().print_pages(options(word, choices)),
    print: |word, choices, ticket| {
        word.editor().set_print_options(options(word, choices));
        word.editor().print(Some(ticket));
    },
};

/// Makes the File page.
pub(crate) fn build(
    word: &Rc<Word>,
    ribbon: &StudioRibbon<Word>,
    window: &Ref<Window>,
) -> Backstage<Word> {
    let context = Context::new(word, ribbon);
    let (new, new_content) = new::NewPage::new(&context);
    let (print, print_content) = PrintPage::new(&context, PRINT);
    let (export, export_content) = export::ExportPage::new(&context);
    let before = vec![Entry {
        name: "New",
        icon: "New",
        key_tip: "N",
        page: new,
        content: new_content,
    }];
    let after = vec![
        Entry {
            name: "Print",
            icon: "Print",
            key_tip: "P",
            page: print,
            content: print_content,
        },
        Entry {
            name: "Export",
            icon: "Export",
            key_tip: "E",
            page: export,
            content: export_content,
        },
    ];
    Backstage::new(ribbon, &context, window, before, after)
}
