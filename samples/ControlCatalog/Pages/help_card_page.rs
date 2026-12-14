//! Not from upstream: the page of `HelpCard` (ferroui-controls-context-help,
//! docs/context-help.md), the class of `Pages/HelpCardPage.xaml`. The page keeps a help session
//! over a small catalog and follows the events of the card.

use crate::markup::{content_page_class, xaml_class};
use ferroui_base::{ferro_class_info, instantiate, Ref};
use ferroui_controls::{CheckBox, ContentPage, TextBlock};
use ferroui_controls_context_help::{HelpCard, HelpCatalog, HelpSession, HelpTopic};
use std::cell::RefCell;
use std::rc::Rc;

/// The catalog of the help pages of the catalog.
pub(crate) fn sample_catalog() -> HelpCatalog {
    HelpCatalog::new(vec![
        HelpTopic::new("export", "Export", "Save a copy of the document in the format you need.")
            .category("Files")
            .anchor("ExportButton")
            .keywords(["save", "download", "format"])
            .section("Choose a format", "Pick the format and the destination before you save.")
            .shortcut("Ctrl+Shift+S", "Save a copy")
            .related("print"),
        HelpTopic::new("print", "Print", "Send the document to a printer.")
            .category("Files")
            .anchor("PrintButton")
            .section("Pages", "Print every page, the current page or a range.")
            .related("export"),
        HelpTopic::new("search", "Search", "Find text in the document.")
            .category("Editing")
            .anchor("SearchBox")
            .shortcut("Ctrl+F", "Start a search"),
    ])
    .expect("the sample catalog is valid")
}

#[repr(C)]
pub struct HelpCardPage {
    base: ContentPage,
}

content_page_class!(HelpCardPage);
ferro_class_info!(HelpCardPage { new: HelpCardPage::new });
xaml_class!(HelpCardPage, "/Pages/HelpCardPage.xaml");

impl HelpCardPage {
    pub fn construct() -> Self {
        Self { base: ContentPage::construct() }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate(Self::construct());
        this.initialize_component();

        let catalog = Rc::new(sample_catalog());
        let session = Rc::new(RefCell::new(HelpSession::default()));
        session.borrow_mut().open(&catalog, "export");
        let card = this.get_control::<HelpCard>("Card");
        card.set_catalog(Some(catalog.clone()));
        let show = {
            let (card, catalog, session) = (card.clone(), catalog.clone(), session.clone());
            Rc::new(move || {
                let session = session.borrow();
                card.set_topic(session.current_id().and_then(|id| catalog.get(id)).cloned());
                card.set_can_go_back(session.can_go_back());
                card.set_can_go_forward(session.can_go_forward());
            })
        };
        show();

        let log = {
            let event_log = this.get_control::<TextBlock>("EventLog");
            move |text: String| event_log.set_text(Some(&text))
        };
        let log = Rc::new(log);
        {
            let (session, catalog, show, log) = (session.clone(), catalog.clone(), show.clone(), log.clone());
            card.back_requested(move |_, _| {
                session.borrow_mut().back(&catalog);
                show();
                log("BackRequested".into());
            });
        }
        {
            let (session, catalog, show, log) = (session.clone(), catalog.clone(), show.clone(), log.clone());
            card.forward_requested(move |_, _| {
                session.borrow_mut().forward(&catalog);
                show();
                log("ForwardRequested".into());
            });
        }
        {
            let (session, catalog, show, log) = (session.clone(), catalog.clone(), show.clone(), log.clone());
            card.related_topic_requested(move |_, args| {
                session.borrow_mut().open(&catalog, args.topic_id());
                show();
                log(format!("RelatedTopicRequested: {}", args.topic_id()));
            });
        }
        {
            let log = log.clone();
            card.close_requested(move |_, _| log("CloseRequested: the host would close help and restore focus".into()));
        }
        {
            let log = log.clone();
            card.show_target_requested(move |_, _| log("ShowTargetRequested: the host would reveal the control".into()));
        }
        card.start_guide_requested(move |_, _| log("StartGuideRequested: the host would open a guide".into()));

        let options = [("ShowTargetOption", true), ("StartGuideOption", false)];
        for (name, show_target) in options {
            let option = this.get_control::<CheckBox>(name);
            let apply = {
                let (card, option) = (card.clone(), option.clone());
                move || {
                    let checked = option.is_checked().unwrap_or(false);
                    if show_target {
                        card.set_is_show_target_button_visible(checked);
                    } else {
                        card.set_is_start_guide_button_visible(checked);
                    }
                }
            };
            apply();
            option.is_checked_changed(move |_, _| apply());
        }
        this
    }
}
