//! Accessibility peer for [`PdfView`], exposing document identity, page count, current page, and
//! selected text to screen readers and UI automation clients.

use crate::PdfView;
use ferroui_base::{ferro_class, instantiate, FerroObjectImpl, Ref};
use ferroui_controls::automation::peers::{
    AutomationControlType, AutomationPeerImpl, AutomationPeerImplExt, ControlAutomationPeer, ControlAutomationPeerImpl,
};

/// Automation peer representing a [`PdfView`] document viewer.
#[repr(C)]
pub struct PdfViewAutomationPeer {
    base: ControlAutomationPeer,
}

ferro_class!(PdfViewAutomationPeer: ControlAutomationPeer);
ferroui_base::ferro_class_info!(PdfViewAutomationPeer {});

#[ferroui_base::ferro_override]
impl FerroObjectImpl for PdfViewAutomationPeer {}
#[ferroui_base::ferro_override]
impl ControlAutomationPeerImpl for PdfViewAutomationPeer {}

#[ferroui_base::ferro_override]
impl AutomationPeerImpl for PdfViewAutomationPeer {
    fn get_automation_control_type_core(_this: &Self) -> AutomationControlType {
        AutomationControlType::Document
    }

    fn get_class_name_core(_this: &Self) -> String {
        "PdfView".to_owned()
    }

    fn get_name_core(this: &Self) -> Option<String> {
        if let Some(name) = Self::parent_get_name_core(this).filter(|value| !value.is_empty()) {
            return Some(name);
        }
        let owner = this.owner();
        if let Some(title) = owner.metadata().and_then(|meta| meta.title).filter(|value| !value.is_empty()) {
            return Some(title);
        }
        let pages = owner.page_count();
        if pages > 0 {
            Some(format!("PDF document ({pages} pages)"))
        } else {
            Some("PDF document".to_owned())
        }
    }

    fn get_help_text_core(this: &Self) -> Option<String> {
        if let Some(help) = Self::parent_get_help_text_core(this).filter(|value| !value.is_empty()) {
            return Some(help);
        }
        let owner = this.owner();
        let pages = owner.page_count();
        if pages == 0 {
            return None;
        }
        let current = owner.current_page_index().map(|index| index + 1).unwrap_or(1);
        Some(format!("Page {current} of {pages}"))
    }
}

impl PdfViewAutomationPeer {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    pub fn construct(owner: &PdfView) -> Self {
        Self { base: ControlAutomationPeer::construct(owner) }
    }

    /// Initializes a new automation peer for `owner`.
    pub fn new(owner: &PdfView) -> Ref<Self> {
        instantiate(Self::construct(owner))
    }

    /// Gets the owning [`PdfView`].
    pub fn owner(&self) -> Ref<PdfView> {
        ControlAutomationPeer::owner(self).cast().expect("The owner of the peer is a PdfView.")
    }
}
