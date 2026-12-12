//! Not from upstream: the page of `PrintPreview` (ferroui-printing, docs/printing.md), the class
//! of `Pages/PrintPreviewDemoPage.xaml`. The preview shows the sales report of the PrintReport
//! sample; the boxes of the page set its zoom, its layout, the paper and the thumbnails.

use crate::markup::{content_page_class, xaml_class};
use ferroui_base::{ferro_class_info, instantiate, Ref};
use ferroui_controls::primitives::RangeBaseValueChangedEventArgs;
use ferroui_controls::{CheckBox, ComboBox, ContentPage, Slider};
use ferroui_printing::{
    PageMediaSize, PageMediaSizeName, PageOrientation, PrintPreview, PrintPreviewLayout, PrintPreviewZoomMode,
    PrintTicket,
};

#[repr(C)]
pub struct PrintPreviewDemoPage {
    base: ContentPage,
}

content_page_class!(PrintPreviewDemoPage);
ferro_class_info!(PrintPreviewDemoPage { new: PrintPreviewDemoPage::new });
xaml_class!(PrintPreviewDemoPage, "/Pages/PrintPreviewDemoPage.xaml");

/// The zoom mode of an index of the `ZoomModeChoice` box.
fn zoom_mode(index: i32) -> PrintPreviewZoomMode {
    match index {
        1 => PrintPreviewZoomMode::FitWidth,
        2 => PrintPreviewZoomMode::Percent,
        _ => PrintPreviewZoomMode::FitPage,
    }
}

/// The layout of an index of the `LayoutChoice` box, with the grid it shows.
fn layout(index: i32) -> (PrintPreviewLayout, i32, i32) {
    match index {
        1 => (PrintPreviewLayout::TwoPages, 2, 1),
        2 => (PrintPreviewLayout::Grid, 3, 2),
        _ => (PrintPreviewLayout::SinglePage, 1, 1),
    }
}

/// The ticket of an index of the `PaperChoice` box.
fn paper(index: i32) -> PrintTicket {
    let (name, orientation) = match index {
        1 => (PageMediaSizeName::IsoA4, PageOrientation::Landscape),
        2 => (PageMediaSizeName::NorthAmericaLetter, PageOrientation::Portrait),
        3 => (PageMediaSizeName::IsoA5, PageOrientation::Portrait),
        _ => (PageMediaSizeName::IsoA4, PageOrientation::Portrait),
    };
    PrintTicket::new().with_page_media_size(PageMediaSize::new(name)).with_page_orientation(orientation)
}

impl PrintPreviewDemoPage {
    pub fn construct() -> Self {
        Self { base: ContentPage::construct() }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate(Self::construct());
        this.initialize_component();

        let preview = this.get_control::<PrintPreview>("Preview");
        preview.set_print_ticket(paper(0));
        preview.set_document_source(Some(print_report::ReportPaginator::document(print_report::sales_report(
            &print_report::sample_sales(print_report::SALE_COUNT),
        ))));

        let zoom_choice = this.get_control::<ComboBox>("ZoomModeChoice");
        let zoom_slider = this.get_control::<Slider>("ZoomSlider");
        {
            let (preview, choice, slider) = (preview.clone(), zoom_choice.clone(), zoom_slider.clone());
            zoom_choice.selection_changed(move |_, _| {
                let mode = zoom_mode(choice.selected_index());
                if mode == PrintPreviewZoomMode::Percent {
                    preview.set_zoom(slider.value());
                }
                preview.set_zoom_mode(mode);
            });
        }
        {
            let (preview, choice) = (preview.clone(), zoom_choice.clone());
            zoom_slider.value_changed(move |_, e: &RangeBaseValueChangedEventArgs| {
                preview.set_zoom(e.new_value());
                choice.set_selected_index(2);
            });
        }

        let layout_choice = this.get_control::<ComboBox>("LayoutChoice");
        {
            let (preview, choice) = (preview.clone(), layout_choice.clone());
            layout_choice.selection_changed(move |_, _| {
                let (layout, columns, rows) = layout(choice.selected_index());
                preview.set_grid_columns(columns);
                preview.set_grid_rows(rows);
                preview.set_layout(layout);
            });
        }

        let paper_choice = this.get_control::<ComboBox>("PaperChoice");
        {
            let (preview, choice) = (preview.clone(), paper_choice.clone());
            paper_choice.selection_changed(move |_, _| preview.set_print_ticket(paper(choice.selected_index())));
        }

        let thumbnails = this.get_control::<CheckBox>("ThumbnailsOption");
        {
            let (preview, option) = (preview.clone(), thumbnails.clone());
            thumbnails.is_checked_changed(move |_, _| preview.set_show_thumbnails(option.is_checked().unwrap_or(false)));
        }
        this
    }
}
