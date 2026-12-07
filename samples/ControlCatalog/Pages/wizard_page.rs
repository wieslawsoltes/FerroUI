//! Not from upstream: the page of `Wizard` (ferroui-controls-wizard, docs/wizard.md), the class of
//! `Pages/WizardPage.xaml`. The page keeps the authoritative session: the file name is a live
//! condition, and Export is the host operation whose receipt completes the second step.

use crate::markup::{content_page_class, xaml_class};
use ferroui_base::{ferro_class_info, instantiate, FerroPropertyChangedEventArgs, Ref};
use ferroui_controls::{Button, CheckBox, ContentPage, TextBlock, TextBox};
use ferroui_controls_wizard::{
    Wizard, WizardActionOutcome, WizardDefinition, WizardSession, WizardStepDefinition,
};
use std::cell::RefCell;
use std::rc::Rc;

#[repr(C)]
pub struct WizardPage {
    base: ContentPage,
}

content_page_class!(WizardPage);
ferro_class_info!(WizardPage { new: WizardPage::new });
xaml_class!(WizardPage, "/Pages/WizardPage.xaml");

fn definition() -> WizardDefinition {
    WizardDefinition::new(
        "export-copy",
        "Export a copy",
        vec![
            WizardStepDefinition::condition("name", "Name the copy", "Enter a file name for the copy.", "has-name"),
            WizardStepDefinition::action("write", "Write the copy", "Choose Export to write the copy.", "export.write")
                .requires("has-name", "Enter a file name before exporting."),
            WizardStepDefinition::acknowledge("review", "Review the copy", "Check the copy, then finish the guide."),
        ],
    )
}

impl WizardPage {
    pub fn construct() -> Self {
        Self { base: ContentPage::construct() }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate(Self::construct());
        this.initialize_component();

        let guide = this.get_control::<Wizard>("Guide");
        let session = Rc::new(RefCell::new(WizardSession::start(definition(), "catalog").expect("a valid guide")));
        let event_log = this.get_control::<TextBlock>("EventLog");
        // Every change of the session goes through here: the wizard shows the new state.
        let update = {
            let (guide, session, event_log) = (guide.clone(), session.clone(), event_log.clone());
            Rc::new(move |result: Result<String, String>| {
                guide.set_session(Some(session.borrow().clone()));
                let text = match result {
                    Ok(text) | Err(text) => text,
                };
                event_log.set_text(Some(&text));
            })
        };
        update(Ok(String::new()));

        let file_name = this.get_control::<TextBox>("FileName");
        {
            let (session, update, file_name_box) = (session.clone(), update.clone(), file_name.clone());
            file_name.property_changed(move |e: &FerroPropertyChangedEventArgs<'_>| {
                if e.property() == TextBox::text_property().as_property() {
                    let has_name = file_name_box.text().is_some_and(|text| !text.trim().is_empty());
                    if session.borrow_mut().set_condition("has-name", has_name) {
                        update(Ok(String::new()));
                    }
                }
            }).detach();
        }
        for (name, outcome) in [("ExportButton", None), ("FailButton", Some("The disk is full."))] {
            let (session, update) = (session.clone(), update.clone());
            this.get_control::<Button>(name).click(move |_, _| {
                // The host operation: the receipt is given only after it finished.
                let ticket = session.borrow_mut().begin_action("export.write");
                let result = match ticket {
                    Ok(ticket) => {
                        let outcome = match outcome {
                            None => WizardActionOutcome::Succeeded,
                            Some(message) => WizardActionOutcome::Failed(message.to_owned()),
                        };
                        session.borrow_mut().resolve_action(ticket.token(), outcome).map(|_| "Export finished".to_owned())
                    }
                    Err(error) => Err(error),
                };
                update(result.map_err(|error| error.to_string()));
            });
        }
        {
            let (session, update) = (session.clone(), update.clone());
            guide.next_requested(move |_, _| {
                let result = session.borrow_mut().next().map(|advance| format!("NextRequested: {advance:?}"));
                update(result.map_err(|error| error.to_string()));
            });
        }
        {
            let (session, update) = (session.clone(), update.clone());
            guide.back_requested(move |_, _| {
                let result = session.borrow_mut().back().map(|index| format!("BackRequested: step {}", index + 1));
                update(result.map_err(|error| error.to_string()));
            });
        }
        {
            let (session, update) = (session.clone(), update.clone());
            guide.close_requested(move |_, _| {
                session.borrow_mut().restart();
                update(Ok("CloseRequested: the host would close the guide; the page starts it again".to_owned()));
            });
        }
        {
            let update = update.clone();
            guide.help_requested(move |_, _| update(Ok("HelpRequested: the host would open the help of the step".to_owned())));
        }
        let compact = this.get_control::<CheckBox>("CompactOption");
        {
            let (guide, option) = (guide.clone(), compact.clone());
            compact.is_checked_changed(move |_, _| guide.set_is_compact(option.is_checked() == Some(true)));
        }
        this
    }
}
