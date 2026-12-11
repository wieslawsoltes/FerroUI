//! Not from upstream: the page of the PDF control of `ferroui-controls-pdf`, the class of
//! `Pages/PdfViewPage.xaml`.

use crate::markup::{content_page_class, xaml_class};
use ferroui_base::{ferro_class_info, instantiate, BoxedValue, Ref};
use ferroui_controls::{ComboBox, ContentPage, TextBlock};
use ferroui_controls_pdf::{testing, PdfLinkTarget, PdfView};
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
        let page_status = this.find_control::<TextBlock>("PageStatus").expect("PdfViewPage PageStatus");
        let link_status = this.find_control::<TextBlock>("LinkStatus").expect("PdfViewPage LinkStatus");

        let documents: Rc<Vec<(&'static str, Vec<u8>)>> = Rc::new(testing::corpus());
        for (name, _) in documents.iter() {
            let item: BoxedValue = Rc::new((*name).to_owned());
            picker.items().add(Some(item));
        }
        let show = {
            let viewer = viewer.clone();
            let documents = documents.clone();
            move |index: usize| {
                let Some((name, pdf)) = documents.get(index) else { return };
                let text = match viewer.load_from_bytes(pdf.clone(), None) {
                    Ok(()) => format!("{name}: {} pages", viewer.page_count()),
                    Err(error) => format!("{name}: {error}"),
                };
                page_status.set_text(Some(&text));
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
