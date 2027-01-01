//! The pages as they will be printed.

use super::{action, heading, row, stack, Context, Page};
use ferroui_base::layout::{HorizontalAlignment, Orientation};
use ferroui_base::{Ref, Thickness};
use ferroui_controls::{CheckBox, ColumnDefinitions, ComboBox, Control, Grid, TopLevel};
use ferroui_controls_presentation::{PresentationPrintOptions, PrintLayout};
use ferroui_printing::{
    OutputColor, PageMediaSizeName, PageOrientation, PrintPreview, PrintPreviewZoomMode, PrintTicket,
};
use std::cell::Cell;
use std::rc::{Rc, Weak};

const LAYOUTS: [(&str, PrintLayout); 9] = [
    ("Full Page Slides", PrintLayout::Slides),
    ("Notes Pages", PrintLayout::NotesPages),
    ("Outline", PrintLayout::Outline),
    ("Handout: 1 Slide", PrintLayout::Handouts(1)),
    ("Handout: 2 Slides", PrintLayout::Handouts(2)),
    ("Handout: 3 Slides and Lines", PrintLayout::Handouts(3)),
    ("Handout: 4 Slides", PrintLayout::Handouts(4)),
    ("Handout: 6 Slides", PrintLayout::Handouts(6)),
    ("Handout: 9 Slides", PrintLayout::Handouts(9)),
];
const RANGES: [&str; 3] = ["All Slides", "Selected Slides", "Current Slide"];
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

pub(super) struct PrintPage {
    context: Context,
    layout: Ref<ComboBox>,
    range: Ref<ComboBox>,
    paper: Ref<ComboBox>,
    orientation: Ref<ComboBox>,
    color: Ref<ComboBox>,
    with_hidden: Ref<CheckBox>,
    with_frames: Ref<CheckBox>,
    preview: Ref<PrintPreview>,
    is_shown: Cell<bool>,
}

fn choice(names: impl Iterator<Item = &'static str>) -> Ref<ComboBox> {
    let choice = ComboBox::new();
    for name in names {
        choice.items().add(Some(Rc::new(name.to_owned())));
    }
    choice.set_selected_index(0);
    choice.set_width(210.0);
    choice
}

fn index(choice: &ComboBox) -> usize {
    usize::try_from(choice.selected_index()).unwrap_or(0)
}

impl PrintPage {
    pub fn new(context: &Context) -> (Rc<Self>, Ref<Control>) {
        let check = |label: &str| {
            let check = CheckBox::new();
            check.set_content(Some(Rc::new(label.to_owned())));
            check
        };
        let preview = PrintPreview::new();
        preview.set_zoom_mode(PrintPreviewZoomMode::FitPage);
        preview.set_show_thumbnails(false);
        let this = Rc::new(Self {
            context: context.clone(),
            layout: choice(LAYOUTS.iter().map(|(name, _)| *name)),
            range: choice(RANGES.into_iter()),
            paper: choice(PAPERS.iter().map(|(name, _)| *name)),
            orientation: choice(["Portrait", "Landscape"].into_iter()),
            color: choice(COLORS.iter().map(|(name, _)| *name)),
            with_hidden: check("Print hidden slides"),
            with_frames: check("Frame slides"),
            preview,
            is_shown: Cell::new(false),
        });
        let settings = stack(Orientation::Vertical, 8.0);
        settings.set_margin(Thickness::new(0.0, 0.0, 24.0, 24.0));
        let weak = Rc::downgrade(&this);
        let print = action("Print", "Print", "Asks for the printer and the number of copies.", move || {
            let Some(this) = weak.upgrade() else { return };
            let (options, ticket) = (this.options(), this.ticket());
            this.context.leave(|editor| {
                editor.set_print_options(options);
                editor.print(Some(ticket));
            });
        });
        print.set_min_width(330.0);
        settings.children().add(print);
        settings.children().add(heading("Settings"));
        let choices = [
            ("Slides", &this.range),
            ("Layout", &this.layout),
            ("Paper", &this.paper),
            ("Orientation", &this.orientation),
            ("Color", &this.color),
        ];
        for (name, choice) in choices {
            settings.children().add(row(name, choice.clone()));
            let (weak, is_layout) = (Rc::downgrade(&this), name == "Layout");
            choice.selection_changed(move |_, _| changed(&weak, is_layout));
        }
        for check in [&this.with_hidden, &this.with_frames] {
            settings.children().add(check.clone());
            let weak = Rc::downgrade(&this);
            check.is_checked_changed(move |_, _| changed(&weak, false));
        }
        settings.set_horizontal_alignment(HorizontalAlignment::Left);
        // The pages are scrolled as a whole, so the preview has to be told how high the window is.
        let weak = Rc::downgrade(&this);
        context.editor.size_changed(move |_, _| weak.upgrade().iter().for_each(|this| this.fit()));
        let grid = Grid::new();
        grid.set_column_definitions(ColumnDefinitions::parse("Auto,*").expect("two columns"));
        Grid::set_column(&this.preview, 1);
        grid.children().add(settings);
        grid.children().add(this.preview.clone());
        (this, grid.upcast())
    }

    fn options(&self) -> PresentationPrintOptions {
        let chosen = self.context.session.read(|editor| match index(&self.range) {
            1 => Some(editor.chosen_slides()),
            2 => editor.slide().map(|slide| vec![slide]),
            _ => None,
        });
        PresentationPrintOptions {
            layout: LAYOUTS[index(&self.layout).min(LAYOUTS.len() - 1)].1,
            slides: chosen,
            with_hidden: self.with_hidden.is_checked() == Some(true),
            with_frames: self.with_frames.is_checked() == Some(true),
        }
    }

    fn ticket(&self) -> PrintTicket {
        let orientation = [PageOrientation::Portrait, PageOrientation::Landscape][index(&self.orientation).min(1)];
        let mut ticket = PrintTicket::new()
            .with_page_media_size(PAPERS[index(&self.paper).min(PAPERS.len() - 1)].1)
            .with_page_orientation(orientation);
        ticket.output_color = COLORS[index(&self.color).min(COLORS.len() - 1)].1;
        ticket
    }

    fn fit(&self) {
        let window = TopLevel::get_top_level(Some(&*self.context.editor));
        let height = window.map_or(0.0, |window| window.client_size().height);
        self.preview.set_height((height - 150.0).max(320.0));
    }

    /// Turns the paper as it suits the layout.
    fn turn(&self) {
        let usual = self.options().ticket(&self.context.session).page_orientation;
        self.orientation.set_selected_index(i32::from(usual.is_landscape()));
    }

    fn preview(&self) {
        self.preview.set_print_ticket(self.ticket());
        self.preview.set_document_source(Some(self.context.session.print_pages(self.options())));
    }
}

fn changed(page: &Weak<PrintPage>, is_layout: bool) {
    let Some(page) = page.upgrade().filter(|page| page.is_shown.get()) else { return };
    if is_layout {
        page.is_shown.set(false);
        page.turn();
        page.is_shown.set(true);
    }
    page.preview();
}

impl Page for PrintPage {
    fn show(&self) {
        let options = self.context.editor.print_options();
        let layout = LAYOUTS.iter().position(|(_, layout)| *layout == options.layout).unwrap_or(0);
        self.layout.set_selected_index(layout as i32);
        self.with_hidden.set_is_checked(Some(options.with_hidden));
        self.with_frames.set_is_checked(Some(options.with_frames));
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
