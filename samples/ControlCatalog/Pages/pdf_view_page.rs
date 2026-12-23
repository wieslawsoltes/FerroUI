//! Not from upstream: the page of the PDF control of `ferroui-controls-pdf`, the class of
//! `Pages/PdfViewPage.xaml`.

use crate::markup::{content_page_class, xaml_class};
use ferroui_base::{ferro_class_info, instantiate, BoxedValue, Ref};
use ferroui_controls::primitives::RangeBase;
use ferroui_controls::{Button, ComboBox, ContentPage, Slider, TextBlock, TextBox};
use ferroui_controls_pdf::{testing, PdfLinkTarget, PdfSearchOptions, PdfView};
use std::rc::Rc;

#[repr(C)]
pub struct PdfViewPage {
    base: ContentPage,
}

content_page_class!(PdfViewPage);
ferro_class_info!(PdfViewPage { new: PdfViewPage::new });
xaml_class!(PdfViewPage, "/Pages/PdfViewPage.xaml");

impl PdfViewPage {
    pub fn construct() -> Self {
        Self { base: ContentPage::construct() }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate(Self::construct());
        this.initialize_component();
        let viewer = this.find_control::<PdfView>("Viewer").expect("PdfViewPage Viewer");
        let picker = this.find_control::<ComboBox>("DocumentPicker").expect("PdfViewPage DocumentPicker");
        let zoom_slider = this.find_control::<Slider>("ZoomSlider").expect("PdfViewPage ZoomSlider");
        let fit_width = this.find_control::<Button>("FitWidthButton").expect("PdfViewPage FitWidthButton");
        let fit_page = this.find_control::<Button>("FitPageButton").expect("PdfViewPage FitPageButton");
        let search_box = this.find_control::<TextBox>("SearchBox").expect("PdfViewPage SearchBox");
        let search_btn = this.find_control::<Button>("SearchButton").expect("PdfViewPage SearchButton");
        let prev_btn = this.find_control::<Button>("PrevMatchButton").expect("PdfViewPage PrevMatchButton");
        let next_btn = this.find_control::<Button>("NextMatchButton").expect("PdfViewPage NextMatchButton");
        let copy_btn = this.find_control::<Button>("CopyButton").expect("PdfViewPage CopyButton");
        let page_status = this.find_control::<TextBlock>("PageStatus").expect("PdfViewPage PageStatus");
        let search_status = this.find_control::<TextBlock>("SearchStatus").expect("PdfViewPage SearchStatus");
        let link_status = this.find_control::<TextBlock>("LinkStatus").expect("PdfViewPage LinkStatus");

        let documents: Rc<Vec<(&'static str, Vec<u8>)>> = Rc::new(testing::corpus());
        for (name, _) in documents.iter() {
            let item: BoxedValue = Rc::new((*name).to_owned());
            picker.items().add(Some(item));
        }
        let update_search_status = {
            let viewer = viewer.clone();
            let search_status = search_status.clone();
            move || {
                let total = viewer.search_matches().len();
                let text = match (total, viewer.active_search_match_index()) {
                    (0, _) => String::new(),
                    (n, Some(idx)) => format!("Match {} of {n}", idx + 1),
                    (n, None) => format!("{n} matches"),
                };
                search_status.set_text(Some(&text));
            }
        };
        let show = {
            let viewer = viewer.clone();
            let documents = documents.clone();
            let search_status = search_status.clone();
            move |index: usize| {
                let Some((name, pdf)) = documents.get(index) else { return };
                let text = match viewer.load_from_bytes(pdf.clone(), None) {
                    Ok(()) => {
                        let bookmarks = viewer.bookmarks().len();
                        let title = viewer.metadata().and_then(|m| m.title);
                        match (title, bookmarks) {
                            (Some(title), b) if b > 0 => format!("{title}: {} pages, {b} bookmarks", viewer.page_count()),
                            (Some(title), _) => format!("{title}: {} pages", viewer.page_count()),
                            (None, b) if b > 0 => format!("{name}: {} pages, {b} bookmarks", viewer.page_count()),
                            (None, _) => format!("{name}: {} pages", viewer.page_count()),
                        }
                    }
                    Err(error) => format!("{name}: {error}"),
                };
                page_status.set_text(Some(&text));
                search_status.set_text(Some(""));
            }
        };
        show(0);
        picker.set_selected_index(0);
        let weak_picker = picker.downgrade();
        picker.selection_changed(move |_, _| {
            let Some(picker) = weak_picker.upgrade() else { return };
            if let Ok(index) = usize::try_from(picker.selected_index()) {
                show(index);
            }
        });
        {
            let viewer = viewer.clone();
            let zoom_slider = zoom_slider.clone();
            let _ = fit_width.click(move |_, _| {
                viewer.fit_width();
                zoom_slider.set_value(RangeBase::value_property(), viewer.zoom_factor());
            });
        }
        {
            let viewer = viewer.clone();
            let zoom_slider = zoom_slider.clone();
            let _ = fit_page.click(move |_, _| {
                viewer.fit_page();
                zoom_slider.set_value(RangeBase::value_property(), viewer.zoom_factor());
            });
        }
        {
            let viewer = viewer.clone();
            let search_box = search_box.clone();
            let update_search_status = update_search_status.clone();
            let _ = search_btn.click(move |_, _| {
                let query = search_box.text().unwrap_or_default();
                if query.is_empty() {
                    viewer.clear_search();
                } else {
                    viewer.search(&query, PdfSearchOptions::default());
                }
                update_search_status();
            });
        }
        {
            let viewer = viewer.clone();
            let update_search_status = update_search_status.clone();
            let _ = prev_btn.click(move |_, _| {
                let _ = viewer.previous_search_match();
                update_search_status();
            });
        }
        {
            let viewer = viewer.clone();
            let update_search_status = update_search_status.clone();
            let _ = next_btn.click(move |_, _| {
                let _ = viewer.next_search_match();
                update_search_status();
            });
        }
        {
            let viewer = viewer.clone();
            let link_status = link_status.clone();
            let _ = copy_btn.click(move |_, _| {
                if viewer.copy_selected_text() {
                    link_status.set_text(Some("Copied selected PDF text to clipboard."));
                } else {
                    link_status.set_text(Some("No PDF text selected."));
                }
            });
        }
        viewer
            .link_clicked(move |args| {
                let text = match &args.link.target {
                    PdfLinkTarget::Uri(address) => {
                        // The control never opens an address; the page shows it.
                        args.set_handled(true);
                        format!("Address: {address}")
                    }
                    PdfLinkTarget::Page { index, .. } => format!("Page {}", index + 1),
                    PdfLinkTarget::Other => "A link the control does not follow".to_owned(),
                };
                link_status.set_text(Some(&text));
            })
            .detach();
        this
    }
}
