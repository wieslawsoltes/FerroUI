//! The dialogs of the editor, and what shows them.
//!
//! [`WordEditor::open_dialog`] opens the dialog for a command. A dialog is shown over the window
//! of the editor, so it works on every platform. Its fields show what the selection has, and only
//! fields that were changed change the document, so text with several fonts keeps them when only
//! its size is set.

mod asian;
mod background;
pub(crate) mod borders;
mod compare;
pub(crate) mod contents;
mod control;
mod document;
mod font;
pub(crate) mod form;
mod form_field;
mod insert;
pub(crate) mod list;
mod mailings;
pub(crate) mod measure;
mod merge;
mod notes;
pub(crate) mod object;
pub(crate) mod page;
mod paragraph;
pub(crate) mod password;
mod preview;
mod recipients;
pub(crate) mod search;
mod sources;
mod style;
mod table;
mod table_style;
mod watermark;

use crate::commands::WordCommand;
use crate::word_editor::WordEditor;
use ferroui_base::input::{InputElement, InputElementImpl, InputElementImplExt, Key};
use ferroui_base::interactivity::{InteractiveImpl, RoutingStrategies};
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::DrawingContext;
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Rect, Ref, StyledElementImpl,
    VisualImpl,
};
use ferroui_controls::primitives::{TemplatedControlImpl, ToggleButton};
use ferroui_controls::{
    ComboBox, ComboBoxItem, ContentControlImpl, ContentDialog, ContentDialogButton, Control,
    ControlImpl, ListBoxItem, TextBox,
};
use form::{boxed, Form, View};
pub(crate) use object::WrapStyle;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The names of the buttons under a dialog.
#[derive(Clone, Copy)]
pub(crate) struct DialogButtons<'a> {
    pub accept: Option<&'a str>,
    /// The one in the middle.
    pub other: Option<&'a str>,
    pub cancel: &'a str,
}

impl Default for DialogButtons<'_> {
    fn default() -> Self {
        Self {
            accept: Some("OK"),
            other: None,
            cancel: "Cancel",
        }
    }
}

/// A dialog of the editor: a dialog of the framework that is as wide as its fields need. It has a
/// theme of its own, because not every theme of the framework has one for dialogs.
#[repr(C)]
pub struct WordDialog {
    base: ContentDialog,
}

ferro_class!(WordDialog: ContentDialog);
ferroui_base::ferro_class_info!(WordDialog {
    new: WordDialog::new,
    markup: { namespace: "FerroUI.Controls" },
});
ferro_impl_classes!(WordDialog: StyledElementImpl, InteractiveImpl, LayoutableImpl, VisualImpl);
ferro_impl_classes!(WordDialog: ControlImpl, InputElementImpl, FerroObjectImpl);
ferro_impl_classes!(WordDialog: TemplatedControlImpl, ContentControlImpl);

impl WordDialog {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: ContentDialog::construct(),
        }
    }

    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    pub(crate) fn set_up(&self, title: &str, view: View, buttons: DialogButtons<'_>) {
        // Enter is the first button everywhere, also where it would turn something on or open
        // a list, so the dialog takes it before the fields do.
        self.add_handler_with(
            InputElement::key_down_event(),
            |dialog, e| {
                let source = e.source();
                // The box with the text of a list that is closed.
                let is_in_list = |source: &TextBox| {
                    let list = source.find_ancestor_of_type::<ComboBox>(false);
                    list.is_some_and(|list| !list.is_drop_down_open())
                };
                let is_field = source.is_some_and(|source| {
                    source.downcast_ref::<ToggleButton>().is_some()
                        || source.downcast_ref::<TextBox>().is_some_and(is_in_list)
                        || (source.downcast_ref::<ListBoxItem>().is_some()
                            && source.downcast_ref::<ComboBoxItem>().is_none())
                        || source
                            .downcast_ref::<ComboBox>()
                            .is_some_and(|list| !list.is_drop_down_open())
                });
                if let (Key::Enter, true, Some(dialog)) =
                    (e.key, is_field, dialog.downcast_ref::<WordDialog>())
                {
                    Self::parent_on_key_down(dialog, e);
                }
            },
            RoutingStrategies::TUNNEL,
            false,
        );
        self.set_title(Some(boxed(title)));
        self.set_content(Some(Control::boxed(&view)));
        self.set_primary_button_text(buttons.accept);
        self.set_secondary_button_text(buttons.other);
        self.set_close_button_text(Some(buttons.cancel));
        self.set_default_button(match buttons.accept {
            Some(_) => ContentDialogButton::Primary,
            None => ContentDialogButton::Close,
        });
    }

    /// Opens the dialog over the window of an editor, which has the focus again after it.
    pub(crate) fn open(&self, editor: &Ref<WordEditor>) -> bool {
        let weak = editor.downgrade();
        self.closed(move |_| {
            if let Some(editor) = weak.upgrade() {
                editor.count_dialog(false);
                editor.canvas().focus();
            }
        })
        .detach();
        let is_open = self.show_async(editor).is_ok();
        if is_open {
            editor.count_dialog(true);
        }
        is_open
    }
}

type Draw = Rc<dyn Fn(&mut DrawingContext, Rect)>;

/// A small picture, such as a line in a list of lines.
#[repr(C)]
pub struct Drawn {
    base: Control,
    draw: RefCell<Option<Draw>>,
}

ferro_class!(Drawn: Control);
ferroui_base::ferro_class_info!(Drawn { new: Drawn::new });
ferro_impl_classes!(Drawn: StyledElementImpl, InteractiveImpl, ControlImpl, LayoutableImpl);
ferro_impl_classes!(Drawn: InputElementImpl, FerroObjectImpl);

impl VisualImpl for Drawn {
    fn render(this: &Self, context: &mut DrawingContext) {
        let draw = this.draw.borrow().clone();
        if let Some(draw) = draw {
            draw(context, Rect::from_size(this.bounds().size()));
        }
    }
}

impl Drawn {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Control::construct(),
            draw: RefCell::default(),
        }
    }

    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    pub(crate) fn set_draw(&self, draw: impl Fn(&mut DrawingContext, Rect) + 'static) {
        *self.draw.borrow_mut() = Some(Rc::new(draw));
        self.invalidate_visual();
    }
}

impl WordEditor {
    /// Opens the dialog for a command. Returns whether there is one and it could be opened.
    pub fn open_dialog(&self, command: WordCommand) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let form = Form::new(&self.to_ref(), &session);
        match command {
            WordCommand::FontDialog => font::open(&form),
            WordCommand::ParagraphDialog => paragraph::open(&form),
            WordCommand::TabsDialog => paragraph::open_tabs(&form),
            WordCommand::PageSetupDialog => page::open(&form),
            WordCommand::ColumnsDialog => page::open_columns(&form),
            WordCommand::LineNumbersDialog => page::open_line_numbers(&form),
            WordCommand::PageNumberDialog => page::open_page_numbers(&form),
            WordCommand::PageBordersDialog => borders::open(&form, true),
            WordCommand::BordersDialog => borders::open(&form, false),
            WordCommand::InsertTableDialog => table::open_insert(&form),
            WordCommand::TableDialog => table::open_properties(&form),
            WordCommand::SplitCellsDialog => table::open_split(&form),
            WordCommand::InsertCellsDialog => table::open_cells(&form, false),
            WordCommand::DeleteCellsDialog => table::open_cells(&form, true),
            WordCommand::SortDialog => table::open_sort(&form),
            WordCommand::TextToTableDialog => table::open_convert(&form, false),
            WordCommand::TableToText => table::open_convert(&form, true),
            WordCommand::LinkDialog => insert::open_link(&form),
            WordCommand::BookmarkDialog => insert::open_bookmark(&form),
            WordCommand::CrossReferenceDialog => insert::open_reference(&form),
            WordCommand::CaptionDialog => insert::open_caption(&form),
            WordCommand::SymbolDialog => insert::open_symbol(&form),
            WordCommand::FieldDialog => insert::open_field(&form),
            WordCommand::DateDialog => insert::open_date(&form),
            WordCommand::FormFieldDialog => form_field::open(&form),
            WordCommand::FormulaDialog => form_field::open_formula(&form),
            WordCommand::DropCapDialog => insert::open_drop_cap(&form),
            WordCommand::PhoneticDialog => asian::open_phonetic(&form),
            WordCommand::EncloseDialog => asian::open_enclose(&form),
            WordCommand::CombineCharactersDialog => asian::open_combine(&form),
            WordCommand::TwoLinesDialog => asian::open_two_lines(&form),
            WordCommand::LevelTextDialog => asian::open_level(&form),
            WordCommand::FitTextDialog => asian::open_fit(&form),
            WordCommand::ContentsDialog => contents::open(&form, false),
            WordCommand::FiguresDialog => contents::open(&form, true),
            WordCommand::IndexDialog => contents::open_index(&form),
            WordCommand::IndexEntryDialog => contents::open_entry(&form),
            WordCommand::SourceDialog => sources::open_new(&form),
            WordCommand::SourcesDialog => sources::open_all(&form),
            WordCommand::PlaceholderDialog => sources::open_placeholder(&form),
            WordCommand::CitationDialog => sources::open_citation(&form),
            WordCommand::AuthorityDialog => sources::open_authority(&form),
            WordCommand::AuthoritiesDialog => sources::open_authorities(&form),
            WordCommand::EnvelopeDialog => mailings::open_envelope(&form),
            WordCommand::LabelDialog => mailings::open_labels(&form),
            WordCommand::NewRecipientsDialog => recipients::open(&form, true),
            WordCommand::RecipientsDialog => recipients::open(&form, false),
            WordCommand::MatchFieldsDialog => recipients::open_match(&form),
            WordCommand::FindRecipientDialog => recipients::open_find(&form),
            WordCommand::AddressBlockDialog => merge::open_address(&form),
            WordCommand::GreetingLineDialog => merge::open_greeting(&form),
            WordCommand::IfRuleDialog
            | WordCommand::NextRecordIfDialog
            | WordCommand::SkipRecordIfDialog => merge::open_rule(&form, command),
            WordCommand::AskDialog | WordCommand::FillInDialog | WordCommand::SetBookmarkDialog => {
                merge::open_question(&form, command)
            }
            WordCommand::MergeToDocumentDialog
            | WordCommand::MergeToPrinterDialog
            | WordCommand::MergeToPdfDialog => merge::open_finish(&form, command),
            WordCommand::NotesDialog => notes::open(&form),
            WordCommand::WatermarkDialog => watermark::open(&form),
            WordCommand::BulletDialog => list::open_bullet(&form),
            WordCommand::NumberDialog => list::open_levels(&form, false),
            WordCommand::MultilevelDialog => list::open_levels(&form, true),
            WordCommand::NumberValueDialog => list::open_start(&form),
            WordCommand::NewStyleDialog => style::open(&form, None),
            WordCommand::NewTableStyleDialog => table_style::open(&form, None),
            WordCommand::ModifyTableStyleDialog => table_style::open_current(&form),
            WordCommand::ObjectDialog => object::open_layout(&form),
            WordCommand::AltTextDialog => object::open_text(&form),
            WordCommand::ControlDialog => control::open(&form),
            WordCommand::PageColorDialog => background::open(&form),
            WordCommand::WordCount => document::open_count(&form),
            WordCommand::LanguageDialog => font::open_language(&form),
            WordCommand::PropertiesDialog => document::open_properties(&form),
            WordCommand::ProtectDialog => document::open_protect(&form),
            WordCommand::InspectDialog => document::open_inspect(&form),
            WordCommand::PasswordDialog => password::open(&form),
            WordCommand::CompareDialog => compare::open(&form, false),
            WordCommand::CombineDialog => compare::open(&form, true),
            WordCommand::OptionsDialog => document::open_options(&form),
            _ => false,
        }
    }

    /// Says something in a dialog.
    pub(crate) fn tell(&self, title: &str, text: &str) {
        let dialog = WordDialog::new();
        let buttons = DialogButtons {
            accept: None,
            other: None,
            cancel: "OK",
        };
        dialog.set_up(title, form::wide(form::text(text), 340.0), buttons);
        dialog.open(&self.to_ref());
    }

    /// Asks whether to do something, which `accept` names.
    pub(crate) fn confirm(
        &self,
        title: &str,
        text: &str,
        accept: &str,
        go_on: impl FnOnce(&WordEditor) + 'static,
    ) {
        let dialog = WordDialog::new();
        let buttons = DialogButtons {
            accept: Some(accept),
            ..DialogButtons::default()
        };
        dialog.set_up(title, form::wide(form::text(text), 340.0), buttons);
        let (weak, go_on) = (self.to_ref().downgrade(), Cell::new(Some(go_on)));
        dialog
            .primary_button_click(move |_| {
                if let (Some(this), Some(go_on)) = (weak.upgrade(), go_on.take()) {
                    go_on(&this);
                }
            })
            .detach();
        dialog.open(&self.to_ref());
    }

    /// Goes on with something after which the changes of the document are lost, when they are
    /// saved or when they are not wanted.
    pub fn leave(&self, go_on: impl Fn(&WordEditor) + 'static) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        if !session.read(|editor| editor.is_changed()) {
            go_on(self);
            return true;
        }
        let dialog = WordDialog::new();
        let buttons = DialogButtons {
            accept: Some("Save"),
            other: Some("Don't Save"),
            cancel: "Cancel",
        };
        let name = session.path().and_then(|path| {
            let name = path.file_name()?;
            Some(name.to_string_lossy().into_owned())
        });
        let question = match name {
            Some(name) => format!("Do you want to save the changes to {name}?"),
            None => "Do you want to save the changes to this document?".to_owned(),
        };
        let question = form::text(&question);
        dialog.set_up("Unsaved Changes", form::wide(question, 340.0), buttons);
        dialog.set_default_button(ContentDialogButton::Primary);
        let (weak, go_on) = (self.to_ref().downgrade(), Rc::new(go_on));
        let (own, then) = (weak.clone(), Rc::clone(&go_on));
        dialog
            .primary_button_click(move |_| {
                if let Some(this) = own.upgrade() {
                    let then = Rc::clone(&then);
                    this.save_and(false, move |this| then(this));
                }
            })
            .detach();
        dialog
            .secondary_button_click(move |_| {
                if let Some(this) = weak.upgrade() {
                    go_on(&this);
                }
            })
            .detach();
        dialog.open(&self.to_ref())
    }

    /// Opens the dialog that changes a style.
    pub fn open_style_dialog(&self, style: &str) -> bool {
        self.session()
            .is_some_and(|session| style::open(&Form::new(&self.to_ref(), &session), Some(style)))
    }
}
