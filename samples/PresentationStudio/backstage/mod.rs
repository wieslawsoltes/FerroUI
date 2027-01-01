//! The File page of the ribbon: what one does with a presentation as a whole.

mod export;
mod info;
mod open;
mod print;

use crate::ribbon::{handler, StudioRibbon};
use ferroribbon::controls::{RibbonBackstage, RibbonBackstageItem};
use ferroribbon_core::RibbonBackstagePlacement;
use ferroui_base::layout::{HorizontalAlignment, Orientation, VerticalAlignment};
use ferroui_base::media::{FontWeight, TextWrapping};
use ferroui_base::metadata::MarkupDelegate;
use ferroui_base::{IntoRef, Ref, Thickness};
use ferroui_controls::{Button, Control, StackPanel, TextBlock, TextBox, ToolTip, Window};
use ferroui_controls_office::{icon_text, OfficeIcon};
use ferroui_controls_presentation::{EditorCommand, PresentationEditor, PresentationSession};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// A page that shows what is in the presentation when it is opened.
trait Page {
    fn show(&self);
    /// The File page is left.
    fn leave(&self) {}
}

/// What the pages work with.
#[derive(Clone)]
struct Context {
    editor: Ref<PresentationEditor>,
    session: Rc<PresentationSession>,
    close: Rc<dyn Fn()>,
}

impl Context {
    /// Leaves the File page, and does something that can ask a question in the editor.
    fn leave(&self, then: impl FnOnce(&PresentationEditor)) {
        (self.close)();
        then(&self.editor);
    }

    fn run(&self, command: EditorCommand) {
        self.leave(|editor| {
            editor.execute(command);
        });
    }
}

struct Inner {
    backstage: Ref<RibbonBackstage>,
    pages: Vec<(Ref<RibbonBackstageItem>, Rc<dyn Page>)>,
    shown: RefCell<Option<Rc<dyn Page>>>,
    open: Rc<open::OpenPage>,
}

/// The File page.
#[derive(Clone)]
pub struct Backstage(Rc<Inner>);

impl Inner {
    fn show(&self, item: Option<&Ref<RibbonBackstageItem>>) {
        let page = item.and_then(|item| self.pages.iter().find(|(known, _)| known.ptr_eq(item)));
        let left = std::mem::replace(&mut *self.shown.borrow_mut(), page.map(|(_, page)| Rc::clone(page)));
        if let Some(left) = left {
            left.leave();
        }
        if let Some((_, page)) = page {
            page.show();
        }
    }
}

// How the pages look

fn text(value: &str) -> Ref<TextBlock> {
    let text = TextBlock::new();
    text.set_text(Some(value));
    text.set_text_wrapping(TextWrapping::Wrap);
    text
}

fn heading(value: &str) -> Ref<TextBlock> {
    let text = text(value);
    text.set_font_size(18.0);
    text.set_font_weight(FontWeight::SemiBold);
    text.set_margin(Thickness::new(0.0, 12.0, 0.0, 2.0));
    text
}

fn stack(orientation: Orientation, spacing: f64) -> Ref<StackPanel> {
    let stack = StackPanel::new();
    stack.set_orientation(orientation);
    stack.set_spacing(spacing);
    stack
}

/// A name with something to edit beside it.
fn row(name: &str, control: impl IntoRef<Control>) -> Ref<StackPanel> {
    let row = stack(Orientation::Horizontal, 12.0);
    let label = text(name);
    label.set_width(110.0);
    label.set_vertical_alignment(VerticalAlignment::Center);
    row.children().add(label);
    row.children().add(control.into_ref());
    row
}

fn input(name: &str) -> Ref<TextBox> {
    let input = TextBox::new();
    input.set_width(340.0);
    input.set_placeholder_text(Some(&format!("Add {}", name.to_lowercase())));
    input
}

/// A button with an icon and a line that says what it does.
fn action(icon: &str, label: &str, about: &str, run: impl Fn() + 'static) -> Ref<Button> {
    let content = stack(Orientation::Horizontal, 14.0);
    if let Some(icon) = OfficeIcon::of(icon) {
        icon.set_width(28.0);
        icon.set_height(28.0);
        icon.set_vertical_alignment(VerticalAlignment::Center);
        content.children().add(icon);
    }
    let lines = stack(Orientation::Vertical, 2.0);
    let name = text(label);
    name.set_font_weight(FontWeight::SemiBold);
    lines.children().add(name);
    if !about.is_empty() {
        let about = text(about);
        about.set_font_size(12.0);
        about.set_max_width(360.0);
        lines.children().add(about);
    }
    content.children().add(lines);
    let button = Button::new();
    button.set_content(Some(Control::boxed(&content)));
    button.set_min_width(440.0);
    button.set_padding(Thickness::new(14.0, 10.0, 14.0, 10.0));
    button.set_horizontal_content_alignment(HorizontalAlignment::Left);
    ToolTip::set_tip(&button, Some(Rc::new(label.to_owned())));
    button.click(move |_, _| run());
    button
}

impl Backstage {
    /// Makes the page and gives it to the ribbon. `window` is closed by its last item.
    pub fn new(ribbon: &StudioRibbon, editor: &Ref<PresentationEditor>, window: &Ref<Window>) -> Self {
        let session = editor.session().expect("the editor has a session");
        let weak = ribbon.ribbon().downgrade();
        let close: Rc<dyn Fn()> = Rc::new(move || {
            if let Some(ribbon) = weak.upgrade() {
                ribbon.set_is_backstage_open(false);
            }
        });
        let context = Context { editor: editor.clone(), session, close };
        let backstage = RibbonBackstage::new();
        backstage.set_title(Some("File".to_owned()));
        let item = |id: &str, label: &str, icon: &str, key: &str| {
            let item = RibbonBackstageItem::new();
            item.set_id(Some(id.to_owned()));
            item.set_header(Some(label.to_owned()));
            item.set_icon(icon_text(icon).map(|icon| Rc::new(icon) as _));
            item.set_key_tip(Some(key.to_owned()));
            backstage.items().add(Some(item.clone()));
            item
        };
        let mut pages: Vec<(Ref<RibbonBackstageItem>, Rc<dyn Page>)> = Vec::new();
        let mut page = |item: Ref<RibbonBackstageItem>, content: Ref<Control>, page: Rc<dyn Page>| {
            item.set_content(Some(Rc::new(content)));
            pages.push((item, page));
        };
        let (new, new_content) = open::NewPage::new(&context);
        page(item("New", "New", "New", "N"), new_content, new);
        let (open, open_content) = open::OpenPage::new(&context);
        page(item("Open", "Open", "Open", "O"), open_content, Rc::clone(&open) as _);
        let info_item = item("Info", "Info", "Info", "I");
        info_item.set_has_separator_before(true);
        let (info, info_content) = info::InfoPage::new(&context);
        page(info_item, info_content, info);
        item("Save", "Save", "Save", "S");
        item("SaveAs", "Save As", "SaveAs", "A");
        let (print, print_content) = print::PrintPage::new(&context);
        page(item("Print", "Print", "Print", "P"), print_content, print);
        let (export, export_content) = export::ExportPage::new(&context);
        page(item("Export", "Export", "Export", "E"), export_content, export);
        let last = item("Close", "Close", "Close", "C");
        last.set_placement(RibbonBackstagePlacement::Bottom);

        let this = Self(Rc::new(Inner { backstage: backstage.clone(), pages, shown: RefCell::default(), open }));
        let window = window.downgrade();
        let weak = Rc::downgrade(&this.0);
        backstage.add_item_invoked(handler(move |item: Ref<RibbonBackstageItem>| match item.id().as_deref() {
            Some("Save") => context.run(EditorCommand::Save),
            Some("SaveAs") => context.run(EditorCommand::SaveAs),
            Some("Close") => {
                (context.close)();
                window.upgrade().iter().for_each(|window| window.close());
            }
            _ => weak.upgrade().iter().for_each(|inner| inner.show(Some(&item))),
        }));
        // The pages show what the presentation is when they are seen.
        let weak = Rc::downgrade(&this.0);
        ribbon.ribbon().add_backstage_opened(Some(MarkupDelegate::new(move |_| {
            if let Some(inner) = weak.upgrade() {
                inner.show(inner.backstage.selected_item().as_ref());
            }
            None
        })));
        let weak = Rc::downgrade(&this.0);
        let editor = editor.downgrade();
        ribbon.ribbon().add_backstage_closed(Some(MarkupDelegate::new(move |_| {
            if let Some(inner) = weak.upgrade() {
                inner.show(None);
            }
            // Keys go to the slide again.
            if let Some(editor) = editor.upgrade().filter(|editor| !editor.has_dialog()) {
                editor.focus_slide();
            }
            None
        })));
        ribbon.ribbon().set_backstage(Some(backstage));
        this
    }

    /// Keeps the list of the files that were opened last in a file.
    pub fn keep_recent_files(&self, path: &Path) {
        self.0.open.keep(path);
    }

    /// Adds a file to the ones that were opened last.
    pub fn remember(&self, path: PathBuf) {
        self.0.open.remember(path);
    }

    /// The files that were opened last, the last one first.
    pub fn recent_files(&self) -> Vec<PathBuf> {
        self.0.open.files()
    }

    /// Shows a page of the File page, as a click on its name does.
    pub fn select(&self, id: &str) {
        let item = self.0.pages.iter().map(|(item, _)| item).find(|item| item.id().as_deref() == Some(id));
        if let Some(item) = item {
            self.0.backstage.invoke(Some(item.clone()));
        }
    }
}
