//! The File page of the ribbon: what one does with a document as a whole.

mod info;
mod open;
mod parts;
mod print;

pub use info::InfoPage;
pub use open::OpenPage;
pub use parts::{action, choice, heading, input, row, stack, text};
pub use print::{PrintChoices, PrintPage, PrintSetup};

use crate::ribbon::{handler, StudioRibbon};
use crate::File;
use ferroribbon::controls::{Ribbon, RibbonBackstage, RibbonBackstageItem};
use ferroribbon_core::RibbonBackstagePlacement;
use ferroui_base::metadata::MarkupDelegate;
use ferroui_base::{Ref, WeakRef};
use ferroui_controls::{Control, Window};
use ferroui_controls_office::icon_text;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// A page that shows what is in the document when it is opened.
pub trait Page {
    fn show(&self) {}
    /// The File page is left.
    fn leave(&self) {}
}

/// What the pages work with.
pub struct Context<H: File> {
    pub host: Rc<H>,
    ribbon: WeakRef<Ribbon>,
}

impl<H: File> Clone for Context<H> {
    fn clone(&self) -> Self {
        Self {
            host: Rc::clone(&self.host),
            ribbon: self.ribbon.clone(),
        }
    }
}

impl<H: File> Context<H> {
    pub fn new(host: &Rc<H>, ribbon: &StudioRibbon<H>) -> Self {
        Self {
            host: Rc::clone(host),
            ribbon: ribbon.ribbon().downgrade(),
        }
    }

    /// Leaves the File page, and does something that can ask a question in the editor.
    pub fn leave(&self, then: impl FnOnce(&H)) {
        if let Some(ribbon) = self.ribbon.upgrade() {
            ribbon.set_is_backstage_open(false);
        }
        then(&self.host);
    }

    pub fn run(&self, command: H::Command) {
        self.leave(|host| host.run(command));
    }
}

/// A page with its name in the list on the left.
pub struct Entry {
    pub name: &'static str,
    pub icon: &'static str,
    pub key_tip: &'static str,
    pub page: Rc<dyn Page>,
    pub content: Ref<Control>,
}

struct Inner {
    backstage: Ref<RibbonBackstage>,
    pages: Vec<(Ref<RibbonBackstageItem>, Rc<dyn Page>)>,
    shown: RefCell<Option<Rc<dyn Page>>>,
}

impl Inner {
    fn show(&self, item: Option<&Ref<RibbonBackstageItem>>) {
        let page = item.and_then(|item| self.pages.iter().find(|(known, _)| known.ptr_eq(item)));
        let next = page.map(|(_, page)| Rc::clone(page));
        let left = std::mem::replace(&mut *self.shown.borrow_mut(), next);
        if let Some(left) = left {
            left.leave();
        }
        if let Some((_, page)) = page {
            page.show();
        }
    }
}

/// The File page.
pub struct Backstage<H: File> {
    inner: Rc<Inner>,
    open: Rc<OpenPage<H>>,
}

impl<H: File> Backstage<H> {
    /// Makes the page and gives it to the ribbon: first the pages of the application for new
    /// documents, then the files, what is known about the document, and its other pages. `window`
    /// is closed by the last item.
    pub fn new(
        ribbon: &StudioRibbon<H>,
        context: &Context<H>,
        window: &Ref<Window>,
        before: Vec<Entry>,
        after: Vec<Entry>,
    ) -> Self {
        let backstage = RibbonBackstage::new();
        backstage.set_title(Some("File".to_owned()));
        let item = |label: &str, icon: &str, key: &str| {
            let item = RibbonBackstageItem::new();
            item.set_id(Some(label.replace(' ', "")));
            item.set_header(Some(label.to_owned()));
            item.set_icon(icon_text(icon).map(|icon| Rc::new(icon) as _));
            item.set_key_tip(Some(key.to_owned()));
            backstage.items().add(Some(item.clone()));
            item
        };
        let mut pages: Vec<(Ref<RibbonBackstageItem>, Rc<dyn Page>)> = Vec::new();
        let mut add = |entry: Entry| {
            let item = item(entry.name, entry.icon, entry.key_tip);
            item.set_content(Some(Rc::new(entry.content)));
            pages.push((item.clone(), entry.page));
            item
        };
        for entry in before {
            add(entry);
        }
        let (open, content) = OpenPage::new(context);
        add(Entry {
            name: "Open",
            icon: "Open",
            key_tip: "O",
            page: Rc::clone(&open) as _,
            content,
        });
        let (info, content) = InfoPage::new(context);
        let info = add(Entry {
            name: "Info",
            icon: "Info",
            key_tip: "I",
            page: info,
            content,
        });
        info.set_has_separator_before(true);
        item("Save", "Save", "S");
        item("Save As", "SaveAs", "A");
        for entry in after {
            let item = item(entry.name, entry.icon, entry.key_tip);
            item.set_content(Some(Rc::new(entry.content)));
            pages.push((item, entry.page));
        }
        let last = item("Close", "Close", "C");
        last.set_placement(RibbonBackstagePlacement::Bottom);

        let inner = Rc::new(Inner {
            backstage: backstage.clone(),
            pages,
            shown: RefCell::default(),
        });
        let (window, weak, context) = (window.downgrade(), Rc::downgrade(&inner), context.clone());
        let host = Rc::clone(&context.host);
        backstage.add_item_invoked(handler(move |item: Ref<RibbonBackstageItem>| {
            match item.id().as_deref() {
                Some("Save") => context.run(H::SAVE),
                Some("SaveAs") => context.run(H::SAVE_AS),
                Some("Close") => {
                    context.leave(|_| {});
                    window.upgrade().iter().for_each(|window| window.close());
                }
                _ => weak
                    .upgrade()
                    .iter()
                    .for_each(|inner| inner.show(Some(&item))),
            }
        }));
        // The pages show what the document is when they are seen.
        let weak = Rc::downgrade(&inner);
        let ribbon = ribbon.ribbon();
        ribbon.add_backstage_opened(Some(MarkupDelegate::new(move |_| {
            if let Some(inner) = weak.upgrade() {
                inner.show(inner.backstage.selected_item().as_ref());
            }
            None
        })));
        let weak = Rc::downgrade(&inner);
        ribbon.add_backstage_closed(Some(MarkupDelegate::new(move |_| {
            if let Some(inner) = weak.upgrade() {
                inner.show(None);
            }
            // Keys go to the document again.
            host.focus();
            None
        })));
        ribbon.set_backstage(Some(backstage));
        Self { inner, open }
    }

    /// Keeps the list of the files that were opened last in a file.
    pub fn keep_recent_files(&self, path: &Path) {
        self.open.keep(path);
    }

    /// Adds a file to the ones that were opened last.
    pub fn remember(&self, path: PathBuf) {
        self.open.remember(path);
    }

    /// The files that were opened last, the last one first.
    pub fn recent_files(&self) -> Vec<PathBuf> {
        self.open.files()
    }

    /// Shows a page, as a click on its name does.
    pub fn select(&self, name: &str) {
        let mut items = self.inner.pages.iter().map(|(item, _)| item);
        if let Some(item) = items.find(|item| item.header().as_deref() == Some(name)) {
            self.inner.backstage.invoke(Some(item.clone()));
        }
    }

    /// The names of the pages.
    pub fn pages(&self) -> Vec<String> {
        let pages = self.inner.pages.iter();
        pages.filter_map(|(item, _)| item.header()).collect()
    }
}
