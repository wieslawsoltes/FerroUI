//! `ManagedPrintDialog`: the print and page setup dialogs FerroUI draws itself, used by the
//! managed print provider on every platform and available to applications.

use crate::print_dialog_model::{PrintDialogError, PrintDialogModel, PrintPageRangeMode};
use crate::print_document_source::IPrintDocumentSource;
use crate::print_preview::PrintPreview;
use crate::print_settings::PrintSettings;
use crate::print_ticket::{Duplexing, OutputColor, PageOrientation, PageScaling};
use ferroui_base::controls::ResourceKey;
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::{InteractiveImpl, RoutedEventHandlerToken};
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::metadata::from_markup_value;
use ferroui_base::reactive::{Disposable, Subscription};
use ferroui_base::utilities::{Decimal, HandlerList};
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_properties, instantiate, FerroObjectImpl, FerroProperty, Ref,
    StyledElementImpl, StyledProperty, VisualImpl, WeakRef,
};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::primitives::{TemplateAppliedEventArgs, TemplatedControl, TemplatedControlImpl, TemplatedControlImplExt};
use ferroui_controls::{
    Button, CheckBox, ComboBox, ComboBoxItem, Control, ControlImpl, NumericUpDown, Panel, StackPanel, TextBlock,
    TextBox,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The strings of the dialogs: the resource key and the English text used when no theme
/// dictionary defines the key. An application translates the dialogs by defining the keys in
/// its resources, as for the managed file chooser.
pub const MANAGED_PRINT_DIALOG_STRINGS: &[(&str, &str)] = &[
    ("StringManagedPrintDialogTitle", "Print"),
    ("StringManagedPrintDialogPageSetupTitle", "Page setup"),
    ("StringManagedPrintDialogPrintText", "Print"),
    ("StringManagedPrintDialogOkText", "OK"),
    ("StringManagedPrintDialogCancelText", "Cancel"),
    ("StringManagedPrintDialogPrinterText", "Printer"),
    ("StringManagedPrintDialogCopiesText", "Copies"),
    ("StringManagedPrintDialogCollateText", "Collate"),
    ("StringManagedPrintDialogPagesText", "Pages"),
    ("StringManagedPrintDialogAllPagesText", "All pages"),
    ("StringManagedPrintDialogCurrentPageText", "Current page"),
    ("StringManagedPrintDialogCustomRangeText", "Custom range"),
    ("StringManagedPrintDialogCustomRangePlaceholder", "e.g. 1-3, 5"),
    ("StringManagedPrintDialogOrientationText", "Orientation"),
    ("StringManagedPrintDialogPortraitText", "Portrait"),
    ("StringManagedPrintDialogLandscapeText", "Landscape"),
    ("StringManagedPrintDialogReversePortraitText", "Portrait, upside down"),
    ("StringManagedPrintDialogReverseLandscapeText", "Landscape, upside down"),
    ("StringManagedPrintDialogPaperSizeText", "Paper size"),
    ("StringManagedPrintDialogTwoSidedText", "Two-sided"),
    ("StringManagedPrintDialogOneSidedText", "One-sided"),
    ("StringManagedPrintDialogLongEdgeText", "Flip on long edge"),
    ("StringManagedPrintDialogShortEdgeText", "Flip on short edge"),
    ("StringManagedPrintDialogColorText", "Color"),
    ("StringManagedPrintDialogColorColorText", "Color"),
    ("StringManagedPrintDialogGrayscaleText", "Grayscale"),
    ("StringManagedPrintDialogMonochromeText", "Black and white"),
    ("StringManagedPrintDialogScalingText", "Scaling"),
    ("StringManagedPrintDialogActualSizeText", "Actual size"),
    ("StringManagedPrintDialogShrinkToFitText", "Shrink to fit"),
    ("StringManagedPrintDialogFitToPageText", "Fit to page"),
    ("StringManagedPrintDialogPagesPerSheetText", "Pages per sheet"),
    ("StringManagedPrintDialogMarginsText", "Margins (mm)"),
    ("StringManagedPrintDialogInvalidRangeText", "'{0}' is not a page or a range of pages"),
    ("StringManagedPrintDialogOutOfRangeText", "Page {0} is past the end of the document ({1} pages)"),
    ("StringManagedPrintDialogNoPrinterText", "There is no printer to print to"),
];

/// The English text of a string key.
pub(crate) fn default_string(key: &str) -> &'static str {
    MANAGED_PRINT_DIALOG_STRINGS.iter().find(|(k, _)| *k == key).map_or("", |(_, text)| text)
}

/// The template parts of a dialog.
#[derive(Default)]
struct Parts {
    options: Option<Ref<Panel>>,
    preview: Option<Ref<PrintPreview>>,
    error: Option<Ref<TextBlock>>,
    buttons: Vec<(Ref<Button>, RoutedEventHandlerToken)>,
}

/// The print dialog FerroUI draws (and, made with [`page_setup`](Self::page_setup), the page
/// setup dialog): the printer, copies and collation, the pages (all, current or a custom range),
/// orientation, paper size, two-sided printing, color, scaling, pages per sheet and margins,
/// each offered as the printer can do it, beside a [`PrintPreview`] of the document with the
/// edited ticket.
///
/// The options are built from the controls of the application's theme; the frame comes from
/// the control themes of the crate (Fluent, Simple and WinUI). The strings are resources
/// ([`MANAGED_PRINT_DIALOG_STRINGS`]), translated by defining their keys.
///
/// Template parts (all optional): `PART_Options` (a panel the options are added to),
/// `PART_Preview` (a `PrintPreview`), `PART_ErrorText` (a `TextBlock`), `PART_PrintButton` and
/// `PART_CancelButton`.
#[repr(C)]
pub struct ManagedPrintDialog {
    base: TemplatedControl,
    model: RefCell<PrintDialogModel>,
    document: RefCell<Option<Rc<dyn IPrintDocumentSource>>>,
    parts: RefCell<Parts>,
    result: RefCell<Option<Option<PrintSettings>>>,
    completed_handlers: HandlerList<dyn Fn(Option<&PrintSettings>)>,
    building: Cell<bool>,
}

ferro_class!(ManagedPrintDialog: TemplatedControl);
ferroui_base::ferro_class_info!(ManagedPrintDialog { new: ManagedPrintDialog::new });
ferro_impl_classes!(
    ManagedPrintDialog: FerroObjectImpl,
    StyledElementImpl,
    VisualImpl,
    LayoutableImpl,
    InteractiveImpl,
    InputElementImpl,
    ControlImpl
);

ferro_properties! {
    impl ManagedPrintDialog {
        /// Defines the `Title` property: the heading of the dialog.
        pub fn title_property() -> StyledProperty<String> {
            FerroProperty::register::<ManagedPrintDialog, _>("Title", String::new())
        }
    }
}

#[ferroui_base::ferro_override]
impl TemplatedControlImpl for ManagedPrintDialog {
    fn on_apply_template(this: &Self, e: &TemplateAppliedEventArgs) {
        Self::parent_on_apply_template(this, e);
        for (button, token) in std::mem::take(&mut this.parts.borrow_mut().buttons) {
            button.remove_handler(Button::click_event(), token);
        }
        let scope = e.name_scope();
        let weak: WeakRef<ManagedPrintDialog> = this.to_ref().downgrade();
        let mut buttons = Vec::new();
        if let Some(button) = scope.find_as::<Button>("PART_PrintButton") {
            let key = if this.model.borrow().is_page_setup() {
                "StringManagedPrintDialogOkText"
            } else {
                "StringManagedPrintDialogPrintText"
            };
            button.set_content(Some(Control::boxed(&text(&this.string(key)))));
            button.set_is_default(true);
            let weak = weak.clone();
            let token = button.click(move |_, args| {
                if let Some(dialog) = weak.upgrade() {
                    args.set_handled(true);
                    dialog.accept();
                }
            });
            buttons.push((button, token));
        }
        if let Some(button) = scope.find_as::<Button>("PART_CancelButton") {
            button.set_content(Some(Control::boxed(&text(&this.string("StringManagedPrintDialogCancelText")))));
            button.set_is_cancel(true);
            let weak = weak.clone();
            let token = button.click(move |_, args| {
                if let Some(dialog) = weak.upgrade() {
                    args.set_handled(true);
                    dialog.cancel();
                }
            });
            buttons.push((button, token));
        }
        {
            let mut parts = this.parts.borrow_mut();
            parts.options = scope.find_as::<Panel>("PART_Options");
            parts.preview = scope.find_as::<PrintPreview>("PART_Preview");
            parts.error = scope.find_as::<TextBlock>("PART_ErrorText");
            parts.buttons = buttons;
        }
        if this.title().is_empty() {
            let key = if this.model.borrow().is_page_setup() {
                "StringManagedPrintDialogPageSetupTitle"
            } else {
                "StringManagedPrintDialogTitle"
            };
            this.set_title(this.string(key));
        }
        this.build_options();
        this.update_preview();
    }
}

/// A text block of `value`.
fn text(value: &str) -> Ref<TextBlock> {
    let block = TextBlock::new();
    block.set_text(Some(value));
    block
}

impl ManagedPrintDialog {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: TemplatedControl::construct(),
            model: RefCell::new(PrintDialogModel::new(Vec::new(), &Default::default())),
            document: RefCell::new(None),
            parts: RefCell::new(Parts::default()),
            result: RefCell::new(None),
            completed_handlers: HandlerList::new(),
            building: Cell::new(false),
        }
    }

    /// A print dialog without printers (see [`with_model`](Self::with_model)).
    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    /// A print dialog (or a page setup dialog, by the model) of `model`, previewing `document`.
    pub fn with_model(model: PrintDialogModel, document: Option<Rc<dyn IPrintDocumentSource>>) -> Ref<Self> {
        let dialog = Self::new();
        *dialog.model.borrow_mut() = model;
        *dialog.document.borrow_mut() = document;
        dialog
    }

    /// The title of the dialog.
    pub fn title(&self) -> String {
        self.get_value(Self::title_property())
    }

    pub fn set_title(&self, value: impl Into<String>) {
        self.set_value(Self::title_property(), value.into());
    }

    /// The model as edited.
    pub fn model(&self) -> PrintDialogModel {
        self.model.borrow().clone()
    }

    /// Changes the model (the controls follow).
    pub fn edit(&self, change: impl FnOnce(&mut PrintDialogModel)) {
        change(&mut self.model.borrow_mut());
        self.build_options();
        self.update_preview();
    }

    /// The result once the dialog completed: the settings, or `None` when it was canceled.
    pub fn result(&self) -> Option<Option<PrintSettings>> {
        self.result.borrow().clone()
    }

    /// Raised once, when the dialog is accepted (with the settings) or canceled (`None`).
    pub fn completed(&self, handler: impl Fn(Option<&PrintSettings>) + 'static) -> Subscription {
        let token = self.completed_handlers.add(Rc::new(handler));
        let weak: WeakRef<ManagedPrintDialog> = self.to_ref().downgrade();
        Subscription::new(Disposable::create(move || {
            if let Some(dialog) = weak.upgrade() {
                dialog.completed_handlers.remove(token);
            }
        }))
    }

    /// Accepts the dialog: completes it with the settings, or shows why they cannot be used.
    pub fn accept(&self) {
        let settings = self.model.borrow().settings();
        match settings {
            Ok(settings) => self.complete(Some(settings)),
            Err(error) => self.show_error(Some(self.error_text(&error))),
        }
    }

    /// Cancels the dialog.
    pub fn cancel(&self) {
        self.complete(None);
    }

    fn complete(&self, result: Option<PrintSettings>) {
        if self.result.borrow().is_some() {
            return;
        }
        *self.result.borrow_mut() = Some(result.clone());
        for (_, handler) in self.completed_handlers.snapshot().iter() {
            handler(result.as_ref());
        }
    }

    /// A string of the dialog: the resource of `key`, else its English text.
    pub fn string(&self, key: &str) -> String {
        self.try_find_resource(&ResourceKey::from(key), self.actual_theme_variant().as_ref())
            .and_then(|value| from_markup_value::<String>(&value))
            .unwrap_or_else(|| default_string(key).to_string())
    }

    /// The message of an error of the settings.
    pub fn error_text(&self, error: &PrintDialogError) -> String {
        match error {
            PrintDialogError::InvalidPageRange(part) => {
                self.string("StringManagedPrintDialogInvalidRangeText").replace("{0}", part)
            }
            PrintDialogError::PageOutOfRange { page, page_count } => self
                .string("StringManagedPrintDialogOutOfRangeText")
                .replace("{0}", &page.to_string())
                .replace("{1}", &page_count.to_string()),
            PrintDialogError::NoPrinter => self.string("StringManagedPrintDialogNoPrinterText"),
        }
    }

    fn show_error(&self, message: Option<String>) {
        if let Some(error) = self.parts.borrow().error.clone() {
            error.set_text(message.as_deref());
            error.set_is_visible(message.is_some());
        }
    }

    /// The preview follows the edited ticket.
    fn update_preview(&self) {
        let preview = self.parts.borrow().preview.clone();
        if let Some(preview) = preview {
            if preview.document_source().is_none() {
                preview.set_document_source(self.document.borrow().clone());
            }
            preview.set_print_ticket(self.model.borrow().preview_ticket());
        }
        let error = self.model.borrow().settings().err();
        self.show_error(error.map(|error| self.error_text(&error)));
    }

    /// A change of the user: the model is changed, the preview follows; a new printer offers
    /// other choices, so the options are built again.
    fn changed(&self, rebuild: bool, change: impl FnOnce(&mut PrintDialogModel)) {
        if self.building.get() {
            return;
        }
        change(&mut self.model.borrow_mut());
        if rebuild {
            self.build_options();
        }
        self.update_preview();
    }

    /// Builds the options in `PART_Options`.
    fn build_options(&self) {
        let Some(panel) = self.parts.borrow().options.clone() else { return };
        self.building.set(true);
        let children = panel.children();
        children.clear();
        let model = self.model.borrow().clone();
        let weak: WeakRef<ManagedPrintDialog> = self.to_ref().downgrade();

        if !model.is_page_setup() {
            let printers: Vec<String> = model.printers().iter().map(|printer| printer.display_name.clone()).collect();
            let choices: Vec<usize> = (0..printers.len()).collect();
            let combo = self.combo(&weak, choices, model.selected_printer_index(), move |index| printers[index].clone(), true, |model, index| {
                model.select_printer(index)
            });
            children.add(self.row("StringManagedPrintDialogPrinterText", combo.upcast()));

            let copies = NumericUpDown::new();
            copies.set_minimum(Decimal::from(1u32));
            copies.set_maximum(Decimal::from(model.max_copy_count()));
            copies.set_increment(Decimal::from(1u32));
            copies.set_numeric_value(Some(Decimal::from(model.ticket().copy_count)));
            {
                let weak = weak.clone();
                let _token = copies.value_changed(move |sender, _| {
                    let (Some(dialog), Some(copies)) = (weak.upgrade(), sender.to_ref().cast::<NumericUpDown>()) else { return };
                    let value = copies.value().map_or(1.0, |value| value.to_f64()).round().max(1.0) as u32;
                    dialog.changed(false, |model| model.set_copy_count(value));
                });
            }
            children.add(self.row("StringManagedPrintDialogCopiesText", copies.upcast()));

            if model.can_collate() {
                let collate = CheckBox::new();
                collate.set_content(Some(Control::boxed(&text(&self.string("StringManagedPrintDialogCollateText")))));
                collate.set_is_checked(Some(model.ticket().collation == crate::Collation::Collated));
                let weak = weak.clone();
                let _token = collate.is_checked_changed(move |sender, _| {
                    let (Some(dialog), Some(collate)) = (weak.upgrade(), sender.to_ref().cast::<CheckBox>()) else { return };
                    let value = collate.is_checked() == Some(true);
                    dialog.changed(false, |model| model.set_collated(value));
                });
                children.add(collate);
            }

            let mut modes = vec![PrintPageRangeMode::AllPages];
            if model.has_current_page() {
                modes.push(PrintPageRangeMode::CurrentPage);
            }
            modes.push(PrintPageRangeMode::CustomRange);
            let labels: Vec<String> = modes
                .iter()
                .map(|mode| {
                    self.string(match mode {
                        PrintPageRangeMode::AllPages => "StringManagedPrintDialogAllPagesText",
                        PrintPageRangeMode::CurrentPage => "StringManagedPrintDialogCurrentPageText",
                        PrintPageRangeMode::CustomRange => "StringManagedPrintDialogCustomRangeText",
                    })
                })
                .collect();
            let current = modes.iter().position(|mode| *mode == model.range_mode()).unwrap_or(0);
            let range_modes = modes.clone();
            let combo = self.combo(&weak, modes, current, move |mode| {
                labels[range_modes.iter().position(|m| *m == mode).unwrap_or(0)].clone()
            }, false, |model, mode| model.set_range_mode(mode));
            let pages = StackPanel::new();
            pages.set_spacing(4.0);
            pages.children().add(combo);
            let range = TextBox::new();
            range.set_text(Some(model.custom_range()));
            range.set_placeholder_text(Some(&self.string("StringManagedPrintDialogCustomRangePlaceholder")));
            AutomationProperties::set_name(&range, Some(&self.string("StringManagedPrintDialogCustomRangeText")));
            {
                let weak = weak.clone();
                let _token = range.text_changed(move |sender, _| {
                    let (Some(dialog), Some(range)) = (weak.upgrade(), sender.to_ref().cast::<TextBox>()) else { return };
                    let value = range.text().unwrap_or_default();
                    // The text set when the options are built is no edit.
                    if dialog.model.borrow().custom_range() != value {
                        dialog.changed(false, |model| model.set_custom_range(value));
                    }
                });
            }
            pages.children().add(range);
            children.add(self.row("StringManagedPrintDialogPagesText", pages.upcast()));
        }

        let orientations = model.orientation_choices();
        let current = orientations.iter().position(|o| *o == model.ticket().page_orientation).unwrap_or(0);
        let strings: Vec<String> = orientations.iter().map(|o| self.string(orientation_key(*o))).collect();
        let keys = orientations.clone();
        let combo = self.combo(&weak, orientations, current, move |o| strings[keys.iter().position(|k| *k == o).unwrap_or(0)].clone(), false, |model, o| {
            model.set_page_orientation(o)
        });
        children.add(self.row("StringManagedPrintDialogOrientationText", combo.upcast()));

        let media = model.media_choices();
        let current = media.iter().position(|m| m.same_size(&model.ticket().page_media_size)).unwrap_or(0);
        let names: Vec<String> = media.iter().map(|m| m.display_name()).collect();
        let indices: Vec<usize> = (0..media.len()).collect();
        let combo = self.combo(&weak, indices, current, move |index| names[index].clone(), false, move |model, index| {
            model.set_page_media_size(media[index])
        });
        children.add(self.row("StringManagedPrintDialogPaperSizeText", combo.upcast()));

        if !model.is_page_setup() {
            let duplexing = model.duplexing_choices();
            if duplexing.len() > 1 {
                let current = duplexing.iter().position(|d| *d == model.ticket().duplexing).unwrap_or(0);
                let strings: Vec<String> = duplexing.iter().map(|d| self.string(duplexing_key(*d))).collect();
                let keys = duplexing.clone();
                let combo = self.combo(&weak, duplexing, current, move |d| strings[keys.iter().position(|k| *k == d).unwrap_or(0)].clone(), false, |model, d| {
                    model.set_duplexing(d)
                });
                children.add(self.row("StringManagedPrintDialogTwoSidedText", combo.upcast()));
            }

            let colors = model.output_color_choices();
            if colors.len() > 1 {
                let current = colors.iter().position(|c| *c == model.ticket().output_color).unwrap_or(0);
                let strings: Vec<String> = colors.iter().map(|c| self.string(color_key(*c))).collect();
                let keys = colors.clone();
                let combo = self.combo(&weak, colors, current, move |c| strings[keys.iter().position(|k| *k == c).unwrap_or(0)].clone(), false, |model, c| {
                    model.set_output_color(c)
                });
                children.add(self.row("StringManagedPrintDialogColorText", combo.upcast()));
            }

            let scalings = model.scaling_choices();
            let current = scalings.iter().position(|s| *s == model.ticket().page_scaling).unwrap_or(0);
            let strings: Vec<String> = scalings.iter().map(|s| self.string(scaling_key(*s))).collect();
            let indices: Vec<usize> = (0..scalings.len()).collect();
            let combo = self.combo(&weak, indices, current, move |index| strings[index].clone(), false, move |model, index| {
                model.set_page_scaling(scalings[index])
            });
            children.add(self.row("StringManagedPrintDialogScalingText", combo.upcast()));

            let sheets = model.pages_per_sheet_choices();
            if sheets.len() > 1 {
                let current = sheets.iter().position(|s| *s == model.ticket().pages_per_sheet).unwrap_or(0);
                let combo = self.combo(&weak, sheets, current, |s| s.to_string(), false, |model, s| model.set_pages_per_sheet(s));
                children.add(self.row("StringManagedPrintDialogPagesPerSheetText", combo.upcast()));
            }
        }

        let margins = NumericUpDown::new();
        margins.set_minimum(Decimal::from(0u32));
        margins.set_maximum(Decimal::from(100u32));
        margins.set_increment(Decimal::from(1u32));
        margins.set_numeric_value(Some(Decimal::from_f64(model.margin_millimeters())));
        {
            let weak = weak.clone();
            let _token = margins.value_changed(move |sender, _| {
                let (Some(dialog), Some(margins)) = (weak.upgrade(), sender.to_ref().cast::<NumericUpDown>()) else { return };
                let value = margins.value().map_or(0.0, |value| value.to_f64());
                dialog.changed(false, |model| model.set_margin_millimeters(value));
            });
        }
        children.add(self.row("StringManagedPrintDialogMarginsText", margins.upcast()));
        self.building.set(false);
    }

    /// A labelled option: the label above the control, which gets the label as its name for
    /// screen readers.
    fn row(&self, key: &str, control: Ref<Control>) -> Ref<StackPanel> {
        let label = self.string(key);
        AutomationProperties::set_name(&control, Some(&label));
        let row = StackPanel::new();
        row.set_spacing(4.0);
        row.children().add(text(&label));
        row.children().add(control);
        row
    }

    /// A combo box of `choices` showing `label` of each, with `current` selected; a selection
    /// changes the model with `apply` (building the options again when `rebuild`).
    fn combo<T: Copy + 'static>(
        &self,
        weak: &WeakRef<ManagedPrintDialog>,
        choices: Vec<T>,
        current: usize,
        label: impl Fn(T) -> String,
        rebuild: bool,
        apply: impl Fn(&mut PrintDialogModel, T) + 'static,
    ) -> Ref<ComboBox> {
        let combo = ComboBox::new();
        for &choice in &choices {
            let item = ComboBoxItem::new();
            item.set_content(Some(Control::boxed(&text(&label(choice)))));
            combo.items().add(Some(Control::boxed(&item)));
        }
        combo.set_selected_index(current.min(choices.len().saturating_sub(1)) as i32);
        let weak = weak.clone();
        let _token = combo.selection_changed(move |sender, _| {
            let (Some(dialog), Some(combo)) = (weak.upgrade(), sender.to_ref().cast::<ComboBox>()) else { return };
            let Ok(index) = usize::try_from(combo.selected_index()) else { return };
            let Some(&choice) = choices.get(index) else { return };
            dialog.changed(rebuild, |model| apply(model, choice));
        });
        combo
    }
}

fn orientation_key(value: PageOrientation) -> &'static str {
    match value {
        PageOrientation::Portrait => "StringManagedPrintDialogPortraitText",
        PageOrientation::Landscape => "StringManagedPrintDialogLandscapeText",
        PageOrientation::ReversePortrait => "StringManagedPrintDialogReversePortraitText",
        PageOrientation::ReverseLandscape => "StringManagedPrintDialogReverseLandscapeText",
    }
}

fn duplexing_key(value: Duplexing) -> &'static str {
    match value {
        Duplexing::OneSided => "StringManagedPrintDialogOneSidedText",
        Duplexing::TwoSidedLongEdge => "StringManagedPrintDialogLongEdgeText",
        Duplexing::TwoSidedShortEdge => "StringManagedPrintDialogShortEdgeText",
    }
}

fn color_key(value: OutputColor) -> &'static str {
    match value {
        OutputColor::Color => "StringManagedPrintDialogColorColorText",
        OutputColor::Grayscale => "StringManagedPrintDialogGrayscaleText",
        OutputColor::Monochrome => "StringManagedPrintDialogMonochromeText",
    }
}

fn scaling_key(value: PageScaling) -> &'static str {
    match value {
        PageScaling::None | PageScaling::Custom(_) => "StringManagedPrintDialogActualSizeText",
        PageScaling::ShrinkToFit => "StringManagedPrintDialogShrinkToFitText",
        PageScaling::FitToPage => "StringManagedPrintDialogFitToPageText",
    }
}
