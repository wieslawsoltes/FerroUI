//! The pages as they will be printed.

use super::{action, choice, heading, row, stack, Context, Page};
use crate::File;
use ferroui_base::layout::{HorizontalAlignment, Orientation};
use ferroui_base::{Ref, Thickness};
use ferroui_controls::{CheckBox, ColumnDefinitions, ComboBox, Control, Grid, TextBox, TopLevel};
use ferroui_printing::{
    IPrintDocumentSource, OutputColor, PageMediaSizeName, PageOrientation, PrintPreview,
    PrintPreviewZoomMode, PrintTicket,
};
use std::cell::Cell;
use std::rc::{Rc, Weak};

const PAPERS: [(&str, PageMediaSizeName); 5] = [
    ("A4", PageMediaSizeName::IsoA4),
    ("A3", PageMediaSizeName::IsoA3),
    ("A5", PageMediaSizeName::IsoA5),
    ("Letter", PageMediaSizeName::NorthAmericaLetter),
    ("Legal", PageMediaSizeName::NorthAmericaLegal),
];
const COLORS: [(&str, OutputColor); 3] = [
    ("Color", OutputColor::Color),
    ("Grayscale", OutputColor::Grayscale),
    ("Black and White", OutputColor::Monochrome),
];

/// What was chosen on the page: an index for each list, a text for each field and whether each box
/// is checked, in the order of [`PrintPage::new`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PrintChoices {
    pub lists: Vec<usize>,
    pub texts: Vec<String>,
    pub checks: Vec<bool>,
}

/// What an application says about its settings, and how it prints with them.
pub struct PrintSetup<H: File> {
    pub lists: &'static [(&'static str, &'static [&'static str])],
    pub texts: &'static [(&'static str, &'static str)],
    pub checks: &'static [&'static str],
    /// Whether the paper is chosen here. Otherwise it is that of the document.
    pub has_paper: bool,
    /// The choices that are made at first, and after the document changed.
    pub usual: fn(&H) -> PrintChoices,
    /// The paper that suits the choices, turned as it suits them.
    pub ticket: fn(&H, &PrintChoices) -> PrintTicket,
    pub pages: fn(&H, &PrintChoices) -> Rc<dyn IPrintDocumentSource>,
    /// Asks for a printer, and prints.
    pub print: fn(&H, &PrintChoices, PrintTicket),
}

/// A page with a preview of what is printed.
pub struct PrintPage<H: File> {
    context: Context<H>,
    setup: PrintSetup<H>,
    lists: Vec<Ref<ComboBox>>,
    texts: Vec<Ref<TextBox>>,
    checks: Vec<Ref<CheckBox>>,
    paper: Ref<ComboBox>,
    orientation: Ref<ComboBox>,
    color: Ref<ComboBox>,
    preview: Ref<PrintPreview>,
    is_shown: Cell<bool>,
}

fn index(choice: &ComboBox) -> usize {
    usize::try_from(choice.selected_index()).unwrap_or(0)
}

impl<H: File> PrintPage<H> {
    pub fn new(context: &Context<H>, setup: PrintSetup<H>) -> (Rc<Self>, Ref<Control>) {
        let check = |label: &&str| {
            let check = CheckBox::new();
            check.set_content(Some(Rc::new((*label).to_owned())));
            check
        };
        let field = |(_, placeholder): &(&str, &str)| {
            let field = TextBox::new();
            field.set_width(210.0);
            field.set_placeholder_text(Some(placeholder));
            field
        };
        let preview = PrintPreview::new();
        preview.set_zoom_mode(PrintPreviewZoomMode::FitPage);
        preview.set_show_thumbnails(false);
        let this = Rc::new(Self {
            context: context.clone(),
            lists: setup.lists.iter().map(|(_, names)| choice(names)).collect(),
            texts: setup.texts.iter().map(field).collect(),
            checks: setup.checks.iter().map(check).collect(),
            paper: choice(&PAPERS.map(|(name, _)| name)),
            orientation: choice(&["Portrait", "Landscape"]),
            color: choice(&COLORS.map(|(name, _)| name)),
            setup,
            preview,
            is_shown: Cell::new(false),
        });
        let settings = stack(Orientation::Vertical, 8.0);
        settings.set_margin(Thickness::new(0.0, 0.0, 24.0, 24.0));
        settings.set_horizontal_alignment(HorizontalAlignment::Left);
        let weak = Rc::downgrade(&this);
        let about = "Asks for the printer and the number of copies.";
        let print = action("Print", "Print", about, move || {
            let Some(this) = weak.upgrade() else { return };
            let (choices, ticket) = (this.choices(), this.ticket());
            this.context
                .leave(|host| (this.setup.print)(host, &choices, ticket));
        });
        print.set_min_width(330.0);
        settings.children().add(print);
        settings.children().add(heading("Settings"));
        let own = this.setup.lists.iter().map(|(name, _)| *name);
        let mut lists: Vec<_> = own.zip(&this.lists).map(|list| (list, true)).collect();
        if this.setup.has_paper {
            lists.push((("Paper", &this.paper), false));
            lists.push((("Orientation", &this.orientation), false));
        }
        lists.push((("Color", &this.color), false));
        for ((name, list), is_own) in lists {
            settings.children().add(row(name, list.clone()));
            let weak = Rc::downgrade(&this);
            list.selection_changed(move |_, _| changed(&weak, is_own));
        }
        for ((name, _), field) in this.setup.texts.iter().zip(&this.texts) {
            settings.children().add(row(name, field.clone()));
            let weak = Rc::downgrade(&this);
            field.text_changed(move |_, _| changed(&weak, false));
        }
        for check in &this.checks {
            settings.children().add(check.clone());
            let weak = Rc::downgrade(&this);
            check.is_checked_changed(move |_, _| changed(&weak, false));
        }
        // The pages are scrolled as a whole, so the preview has to be told how high the window is.
        let weak = Rc::downgrade(&this);
        let editor = context.host.control();
        editor.size_changed(move |_, _| weak.upgrade().iter().for_each(|this| this.fit()));
        let grid = Grid::new();
        grid.set_column_definitions(ColumnDefinitions::parse("Auto,*").expect("two columns"));
        Grid::set_column(&this.preview, 1);
        grid.children().add(settings);
        grid.children().add(this.preview.clone());
        (this, grid.upcast())
    }

    pub fn choices(&self) -> PrintChoices {
        PrintChoices {
            lists: self.lists.iter().map(|list| index(list)).collect(),
            texts: self
                .texts
                .iter()
                .map(|field| field.text().unwrap_or_default())
                .collect(),
            checks: self
                .checks
                .iter()
                .map(|check| check.is_checked() == Some(true))
                .collect(),
        }
    }

    fn ticket(&self) -> PrintTicket {
        let mut ticket = (self.setup.ticket)(&self.context.host, &self.choices());
        if self.setup.has_paper {
            let orientations = [PageOrientation::Portrait, PageOrientation::Landscape];
            let paper = PAPERS[index(&self.paper).min(PAPERS.len() - 1)].1;
            ticket = ticket
                .with_page_media_size(paper)
                .with_page_orientation(orientations[index(&self.orientation).min(1)]);
        }
        ticket.output_color = COLORS[index(&self.color).min(COLORS.len() - 1)].1;
        ticket
    }

    fn fit(&self) {
        let window = TopLevel::get_top_level(Some(&*self.context.host.control()));
        let height = window.map_or(0.0, |window| window.client_size().height);
        self.preview.set_height((height - 150.0).max(320.0));
    }

    /// Turns the paper as it suits the choices.
    fn turn(&self) {
        let usual = (self.setup.ticket)(&self.context.host, &self.choices()).page_orientation;
        self.orientation
            .set_selected_index(i32::from(usual.is_landscape()));
    }

    fn preview(&self) {
        let pages = (self.setup.pages)(&self.context.host, &self.choices());
        self.preview.set_print_ticket(self.ticket());
        self.preview.set_document_source(Some(pages));
    }
}

fn changed<H: File>(page: &Weak<PrintPage<H>>, turns: bool) {
    let Some(page) = page.upgrade().filter(|page| page.is_shown.get()) else {
        return;
    };
    if turns {
        page.is_shown.set(false);
        page.turn();
        page.is_shown.set(true);
    }
    page.preview();
}

impl<H: File> Page for PrintPage<H> {
    fn show(&self) {
        let usual = (self.setup.usual)(&self.context.host);
        for (list, index) in self.lists.iter().zip(usual.lists) {
            list.set_selected_index(index as i32);
        }
        for (field, text) in self.texts.iter().zip(usual.texts) {
            field.set_text(Some(&text));
        }
        for (check, is_checked) in self.checks.iter().zip(usual.checks) {
            check.set_is_checked(Some(is_checked));
        }
        self.turn();
        self.fit();
        self.preview();
        self.is_shown.set(true);
    }

    fn leave(&self) {
        self.is_shown.set(false);
        self.preview.set_document_source(None);
    }
}
