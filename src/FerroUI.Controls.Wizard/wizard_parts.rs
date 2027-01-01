//! The parts of a [`Wizard`]: the header, the instructions of the current step and the footer.
//! Each shows a [`WizardSession`] through read-only properties the control themes bind to.

use crate::wizard::{connect_buttons, disconnect_buttons};
use crate::{Wizard, WizardSession, WizardStatus, WizardStepReadiness};
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::{Interactive, InteractiveImpl, RoutedEventArgs, RoutedEventHandlerToken};
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_properties, ferro_property, instantiate, DirectProperty, FerroObjectImpl,
    FerroObjectImplExt, FerroProperty, FerroPropertyChangedEventArgs, Ref, StyledElementImpl, StyledProperty,
    VisualImpl,
};
use ferroui_controls::primitives::{TemplateAppliedEventArgs, TemplatedControl, TemplatedControlImpl, TemplatedControlImplExt};
use ferroui_controls::{Button, ControlImpl};
use std::cell::{Cell, RefCell};

// --- WizardHeader -----------------------------------------------------------------------------

/// The header of a guide: its title, the progress label and bar, and an optional help button that
/// raises [`Wizard::help_requested_event`].
#[repr(C)]
pub struct WizardHeader {
    base: TemplatedControl,
    title: RefCell<String>,
    progress_text: RefCell<String>,
    progress_value: Cell<f64>,
    progress_maximum: Cell<f64>,
    is_busy: Cell<bool>,
    buttons: RefCell<Vec<(Ref<Button>, RoutedEventHandlerToken)>>,
}

ferro_class!(WizardHeader: TemplatedControl);
ferroui_base::ferro_class_info!(WizardHeader { new: WizardHeader::new });
ferro_impl_classes!(WizardHeader: StyledElementImpl, VisualImpl, LayoutableImpl, InteractiveImpl, InputElementImpl, ControlImpl);


impl WizardHeader {
    /// The session the part shows.
    pub fn session(&self) -> Option<WizardSession> {
        self.get_value(Self::session_property())
    }

    pub fn set_session(&self, value: Option<WizardSession>) {
        self.set_value(Self::session_property(), value);
    }

    /// Whether the part uses its dense presentation.
    pub fn is_compact(&self) -> bool {
        self.get_value(Self::is_compact_property())
    }

    pub fn set_is_compact(&self, value: bool) {
        self.set_value(Self::is_compact_property(), value);
    }
}
impl WizardHeader {
    ferro_property!(for WizardHeader;
        /// Defines the read-only `Title` property.
        pub fn title_property() -> DirectProperty<WizardHeader, String> {
            FerroProperty::register_direct::<WizardHeader, String>("Title", |o| o.title(), None, String::new())
        }
    );

    /// The title of the guide.
    pub fn title(&self) -> String {
        self.title.borrow().clone()
    }
}

impl WizardHeader {
    ferro_property!(for WizardHeader;
        /// Defines the read-only `ProgressText` property.
        pub fn progress_text_property() -> DirectProperty<WizardHeader, String> {
            FerroProperty::register_direct::<WizardHeader, String>("ProgressText", |o| o.progress_text(), None, String::new())
        }
    );

    /// The progress label: the step of the total, or that the guide is complete or closed.
    pub fn progress_text(&self) -> String {
        self.progress_text.borrow().clone()
    }
}

impl WizardHeader {
    ferro_property!(for WizardHeader;
        /// Defines the read-only `ProgressValue` property.
        pub fn progress_value_property() -> DirectProperty<WizardHeader, f64> {
            FerroProperty::register_direct::<WizardHeader, f64>("ProgressValue", |o| o.progress_value(), None, 0.0)
        }
    );

    /// The number of completed steps.
    pub fn progress_value(&self) -> f64 {
        self.progress_value.get()
    }
}

impl WizardHeader {
    ferro_property!(for WizardHeader;
        /// Defines the read-only `ProgressMaximum` property.
        pub fn progress_maximum_property() -> DirectProperty<WizardHeader, f64> {
            FerroProperty::register_direct::<WizardHeader, f64>("ProgressMaximum", |o| o.progress_maximum(), None, 1.0)
        }
    );

    /// The number of steps.
    pub fn progress_maximum(&self) -> f64 {
        self.progress_maximum.get()
    }
}

impl WizardHeader {
    ferro_property!(for WizardHeader;
        /// Defines the read-only `IsBusy` property.
        pub fn is_busy_property() -> DirectProperty<WizardHeader, bool> {
            FerroProperty::register_direct::<WizardHeader, bool>("IsBusy", |o| o.is_busy(), None, false)
        }
    );

    /// Whether an action of the current step is running.
    pub fn is_busy(&self) -> bool {
        self.is_busy.get()
    }
}


ferro_properties! { impl WizardHeader, also [
    WizardHeader::title_property,
    WizardHeader::progress_text_property,
    WizardHeader::progress_value_property,
    WizardHeader::progress_maximum_property,
    WizardHeader::is_busy_property,
] {
        /// Defines the `Session` property.
        pub fn session_property() -> StyledProperty<Option<WizardSession>> {
            FerroProperty::register::<WizardHeader, _>("Session", None)
        }

        /// Defines the `IsCompact` property.
        pub fn is_compact_property() -> StyledProperty<bool> {
            FerroProperty::register::<WizardHeader, _>("IsCompact", false)
        }

        /// Defines the `IsHelpButtonVisible` property.
        pub fn is_help_button_visible_property() -> StyledProperty<bool> {
            FerroProperty::register::<WizardHeader, _>("IsHelpButtonVisible", false)
        }

        /// Defines the `ProgressFormat` property.
        pub fn progress_format_property() -> StyledProperty<String> {
            FerroProperty::register::<WizardHeader, _>("ProgressFormat", "Step {0} of {1}".to_owned())
        }

        /// Defines the `CompletedText` property.
        pub fn completed_text_property() -> StyledProperty<String> {
            FerroProperty::register::<WizardHeader, _>("CompletedText", "Guide complete".to_owned())
        }

        /// Defines the `ClosedText` property.
        pub fn closed_text_property() -> StyledProperty<String> {
            FerroProperty::register::<WizardHeader, _>("ClosedText", "Guide closed".to_owned())
        }
    }
}

#[ferroui_base::ferro_override]
impl FerroObjectImpl for WizardHeader {
    fn constructed(this: &Self) {
        Self::parent_constructed(this);
        this.update();
    }

    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);
        let property = change.property();
        if property == Self::session_property().as_property()
            || property == Self::progress_format_property().as_property()
            || property == Self::completed_text_property().as_property()
            || property == Self::closed_text_property().as_property()
        {
            this.update();
        }
    }
}

#[ferroui_base::ferro_override]
impl TemplatedControlImpl for WizardHeader {
    fn on_apply_template(this: &Self, e: &TemplateAppliedEventArgs) {
        Self::parent_on_apply_template(this, e);
        disconnect_buttons(this.buttons.take());
        let buttons = connect_buttons(this, e, &["PART_HelpButton"], |_, _| Some(Wizard::help_requested_event()));
        *this.buttons.borrow_mut() = buttons;
    }
}

impl WizardHeader {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: TemplatedControl::construct(),
            title: RefCell::new(String::new()),
            progress_text: RefCell::new(String::new()),
            progress_value: Cell::new(0.0),
            progress_maximum: Cell::new(1.0),
            is_busy: Cell::new(false),
            buttons: RefCell::new(Vec::new()),
        }
    }

    /// Creates a header without a session.
    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    /// Whether the help button is shown.
    pub fn is_help_button_visible(&self) -> bool {
        self.get_value(Self::is_help_button_visible_property())
    }

    pub fn set_is_help_button_visible(&self, value: bool) {
        self.set_value(Self::is_help_button_visible_property(), value);
    }

    /// The progress label of an active guide: `{0}` is the number of the current step, `{1}` the
    /// number of steps.
    pub fn progress_format(&self) -> String {
        self.get_value(Self::progress_format_property())
    }

    pub fn set_progress_format(&self, value: impl Into<String>) {
        self.set_value(Self::progress_format_property(), value.into());
    }

    /// The progress label of a completed guide.
    pub fn completed_text(&self) -> String {
        self.get_value(Self::completed_text_property())
    }

    pub fn set_completed_text(&self, value: impl Into<String>) {
        self.set_value(Self::completed_text_property(), value.into());
    }

    /// The progress label of a closed guide.
    pub fn closed_text(&self) -> String {
        self.get_value(Self::closed_text_property())
    }

    pub fn set_closed_text(&self, value: impl Into<String>) {
        self.set_value(Self::closed_text_property(), value.into());
    }

    /// Raised by the help button.
    pub fn help_requested(&self, handler: impl Fn(&Interactive, &RoutedEventArgs) + 'static) -> RoutedEventHandlerToken {
        self.add_handler(Wizard::help_requested_event(), handler)
    }

    fn update(&self) {
        let session = self.session();
        let (title, progress, value, maximum, busy) = match &session {
            Some(session) => (
                session.definition().title.clone(),
                match session.status() {
                    WizardStatus::Active => self
                        .progress_format()
                        .replace("{0}", &(session.current_index() + 1).to_string())
                        .replace("{1}", &session.total_steps().to_string()),
                    WizardStatus::Completed => self.completed_text(),
                    WizardStatus::Cancelled => self.closed_text(),
                },
                session.completed_count() as f64,
                session.total_steps() as f64,
                session.pending_action().is_some(),
            ),
            None => (String::new(), String::new(), 0.0, 1.0, false),
        };
        self.set_and_raise(Self::title_property(), &self.title, title);
        self.set_and_raise(Self::progress_text_property(), &self.progress_text, progress);
        self.set_and_raise_cell(Self::progress_value_property(), &self.progress_value, value);
        self.set_and_raise_cell(Self::progress_maximum_property(), &self.progress_maximum, maximum);
        self.set_and_raise_cell(Self::is_busy_property(), &self.is_busy, busy);
    }
}

// --- WizardStepView ---------------------------------------------------------------------------

/// The instructions of the current step: its title and instruction, the error of a failed action
/// and what the step still needs. Put it in the host's scrollable area above its feature controls.
#[repr(C)]
pub struct WizardStepView {
    base: TemplatedControl,
    step_title: RefCell<String>,
    instruction: RefCell<String>,
    error_text: RefCell<String>,
    status_text: RefCell<String>,
    has_error: Cell<bool>,
    has_status: Cell<bool>,
}

ferro_class!(WizardStepView: TemplatedControl);
ferroui_base::ferro_class_info!(WizardStepView { new: WizardStepView::new });
ferro_impl_classes!(
    WizardStepView: StyledElementImpl,
    VisualImpl,
    LayoutableImpl,
    InteractiveImpl,
    InputElementImpl,
    ControlImpl,
    TemplatedControlImpl
);


impl WizardStepView {
    /// The session the part shows.
    pub fn session(&self) -> Option<WizardSession> {
        self.get_value(Self::session_property())
    }

    pub fn set_session(&self, value: Option<WizardSession>) {
        self.set_value(Self::session_property(), value);
    }

    /// Whether the part uses its dense presentation.
    pub fn is_compact(&self) -> bool {
        self.get_value(Self::is_compact_property())
    }

    pub fn set_is_compact(&self, value: bool) {
        self.set_value(Self::is_compact_property(), value);
    }
}
impl WizardStepView {
    ferro_property!(for WizardStepView;
        /// Defines the read-only `StepTitle` property.
        pub fn step_title_property() -> DirectProperty<WizardStepView, String> {
            FerroProperty::register_direct::<WizardStepView, String>("StepTitle", |o| o.step_title(), None, String::new())
        }
    );

    /// The title of the current step.
    pub fn step_title(&self) -> String {
        self.step_title.borrow().clone()
    }
}

impl WizardStepView {
    ferro_property!(for WizardStepView;
        /// Defines the read-only `Instruction` property.
        pub fn instruction_property() -> DirectProperty<WizardStepView, String> {
            FerroProperty::register_direct::<WizardStepView, String>("Instruction", |o| o.instruction(), None, String::new())
        }
    );

    /// The instruction of the current step.
    pub fn instruction(&self) -> String {
        self.instruction.borrow().clone()
    }
}

impl WizardStepView {
    ferro_property!(for WizardStepView;
        /// Defines the read-only `ErrorText` property.
        pub fn error_text_property() -> DirectProperty<WizardStepView, String> {
            FerroProperty::register_direct::<WizardStepView, String>("ErrorText", |o| o.error_text(), None, String::new())
        }
    );

    /// The error of the last action of the step; empty without one.
    pub fn error_text(&self) -> String {
        self.error_text.borrow().clone()
    }
}

impl WizardStepView {
    ferro_property!(for WizardStepView;
        /// Defines the read-only `StatusText` property.
        pub fn status_text_property() -> DirectProperty<WizardStepView, String> {
            FerroProperty::register_direct::<WizardStepView, String>("StatusText", |o| o.status_text(), None, String::new())
        }
    );

    /// What the step still needs, or that it is done; empty when there is nothing to say.
    pub fn status_text(&self) -> String {
        self.status_text.borrow().clone()
    }
}

impl WizardStepView {
    ferro_property!(for WizardStepView;
        /// Defines the read-only `HasError` property.
        pub fn has_error_property() -> DirectProperty<WizardStepView, bool> {
            FerroProperty::register_direct::<WizardStepView, bool>("HasError", |o| o.has_error(), None, false)
        }
    );

    /// Whether the step shows an error.
    pub fn has_error(&self) -> bool {
        self.has_error.get()
    }
}

impl WizardStepView {
    ferro_property!(for WizardStepView;
        /// Defines the read-only `HasStatus` property.
        pub fn has_status_property() -> DirectProperty<WizardStepView, bool> {
            FerroProperty::register_direct::<WizardStepView, bool>("HasStatus", |o| o.has_status(), None, false)
        }
    );

    /// Whether the step shows a status.
    pub fn has_status(&self) -> bool {
        self.has_status.get()
    }
}


ferro_properties! { impl WizardStepView, also [
    WizardStepView::step_title_property,
    WizardStepView::instruction_property,
    WizardStepView::error_text_property,
    WizardStepView::status_text_property,
    WizardStepView::has_error_property,
    WizardStepView::has_status_property,
] {
        /// Defines the `Session` property.
        pub fn session_property() -> StyledProperty<Option<WizardSession>> {
            FerroProperty::register::<WizardStepView, _>("Session", None)
        }

        /// Defines the `IsCompact` property.
        pub fn is_compact_property() -> StyledProperty<bool> {
            FerroProperty::register::<WizardStepView, _>("IsCompact", false)
        }

        /// Defines the `ActionCompletedText` property.
        pub fn action_completed_text_property() -> StyledProperty<String> {
            FerroProperty::register::<WizardStepView, _>(
                "ActionCompletedText",
                "Action completed. Continue when you are ready.".to_owned(),
            )
        }

        /// Defines the `CompletedText` property.
        pub fn completed_text_property() -> StyledProperty<String> {
            FerroProperty::register::<WizardStepView, _>(
                "CompletedText",
                "You have completed this guide. Review your result or close the guide.".to_owned(),
            )
        }

        /// Defines the `ClosedText` property.
        pub fn closed_text_property() -> StyledProperty<String> {
            FerroProperty::register::<WizardStepView, _>("ClosedText", "The guide is closed.".to_owned())
        }
    }
}

#[ferroui_base::ferro_override]
impl FerroObjectImpl for WizardStepView {
    fn constructed(this: &Self) {
        Self::parent_constructed(this);
        this.update();
    }

    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);
        let property = change.property();
        if property == Self::session_property().as_property()
            || property == Self::action_completed_text_property().as_property()
            || property == Self::completed_text_property().as_property()
            || property == Self::closed_text_property().as_property()
        {
            this.update();
        }
    }
}

impl WizardStepView {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: TemplatedControl::construct(),
            step_title: RefCell::new(String::new()),
            instruction: RefCell::new(String::new()),
            error_text: RefCell::new(String::new()),
            status_text: RefCell::new(String::new()),
            has_error: Cell::new(false),
            has_status: Cell::new(false),
        }
    }

    /// Creates a step view without a session.
    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    /// The status of a step whose action succeeded.
    pub fn action_completed_text(&self) -> String {
        self.get_value(Self::action_completed_text_property())
    }

    pub fn set_action_completed_text(&self, value: impl Into<String>) {
        self.set_value(Self::action_completed_text_property(), value.into());
    }

    /// The status of a completed guide.
    pub fn completed_text(&self) -> String {
        self.get_value(Self::completed_text_property())
    }

    pub fn set_completed_text(&self, value: impl Into<String>) {
        self.set_value(Self::completed_text_property(), value.into());
    }

    /// The status of a closed guide.
    pub fn closed_text(&self) -> String {
        self.get_value(Self::closed_text_property())
    }

    pub fn set_closed_text(&self, value: impl Into<String>) {
        self.set_value(Self::closed_text_property(), value.into());
    }

    /// The status a session shows, with the texts `action_completed`, `completed` and `closed`
    /// for the states that have no message of their own.
    pub(crate) fn status_of(session: &WizardSession, action_completed: &str, completed: &str, closed: &str) -> String {
        match session.status() {
            WizardStatus::Completed => completed.to_owned(),
            WizardStatus::Cancelled => closed.to_owned(),
            WizardStatus::Active => match session.readiness() {
                WizardStepReadiness::Ready if session.has_action_proof(&session.current_step().id) => {
                    action_completed.to_owned()
                }
                WizardStepReadiness::Ready => String::new(),
                _ => session.blocking_reasons().join("\n"),
            },
        }
    }

    fn update(&self) {
        let session = self.session();
        let (title, instruction, error, status) = match &session {
            Some(session) => (
                session.current_step().title.clone(),
                session.current_step().instruction.clone(),
                session.last_error().unwrap_or_default().to_owned(),
                Self::status_of(session, &self.action_completed_text(), &self.completed_text(), &self.closed_text()),
            ),
            None => Default::default(),
        };
        let (has_error, has_status) = (!error.is_empty(), !status.is_empty());
        self.set_and_raise(Self::step_title_property(), &self.step_title, title);
        self.set_and_raise(Self::instruction_property(), &self.instruction, instruction);
        self.set_and_raise(Self::error_text_property(), &self.error_text, error);
        self.set_and_raise(Self::status_text_property(), &self.status_text, status);
        self.set_and_raise_cell(Self::has_error_property(), &self.has_error, has_error);
        self.set_and_raise_cell(Self::has_status_property(), &self.has_status, has_status);
    }
}

// --- WizardFooter -----------------------------------------------------------------------------

/// The navigation of a guide: Back, Next (Finish on the last step, Done once complete) and Exit.
/// It raises [`Wizard::back_requested_event`], [`Wizard::next_requested_event`] and
/// [`Wizard::close_requested_event`]; Done of a finished guide raises the close event.
#[repr(C)]
pub struct WizardFooter {
    base: TemplatedControl,
    can_go_back: Cell<bool>,
    can_go_next: Cell<bool>,
    is_finished: Cell<bool>,
    next_button_text: RefCell<String>,
    next_button_help_text: RefCell<String>,
    buttons: RefCell<Vec<(Ref<Button>, RoutedEventHandlerToken)>>,
}

ferro_class!(WizardFooter: TemplatedControl);
ferroui_base::ferro_class_info!(WizardFooter { new: WizardFooter::new });
ferro_impl_classes!(WizardFooter: StyledElementImpl, VisualImpl, LayoutableImpl, InteractiveImpl, InputElementImpl, ControlImpl);


impl WizardFooter {
    /// The session the part shows.
    pub fn session(&self) -> Option<WizardSession> {
        self.get_value(Self::session_property())
    }

    pub fn set_session(&self, value: Option<WizardSession>) {
        self.set_value(Self::session_property(), value);
    }

    /// Whether the part uses its dense presentation.
    pub fn is_compact(&self) -> bool {
        self.get_value(Self::is_compact_property())
    }

    pub fn set_is_compact(&self, value: bool) {
        self.set_value(Self::is_compact_property(), value);
    }
}
impl WizardFooter {
    ferro_property!(for WizardFooter;
        /// Defines the read-only `CanGoBack` property.
        pub fn can_go_back_property() -> DirectProperty<WizardFooter, bool> {
            FerroProperty::register_direct::<WizardFooter, bool>("CanGoBack", |o| o.can_go_back(), None, false)
        }
    );

    /// Whether Back is enabled.
    pub fn can_go_back(&self) -> bool {
        self.can_go_back.get()
    }
}

impl WizardFooter {
    ferro_property!(for WizardFooter;
        /// Defines the read-only `CanGoNext` property.
        pub fn can_go_next_property() -> DirectProperty<WizardFooter, bool> {
            FerroProperty::register_direct::<WizardFooter, bool>("CanGoNext", |o| o.can_go_next(), None, false)
        }
    );

    /// Whether Next (or Finish, or Done) is enabled.
    pub fn can_go_next(&self) -> bool {
        self.can_go_next.get()
    }
}

impl WizardFooter {
    ferro_property!(for WizardFooter;
        /// Defines the read-only `IsFinished` property.
        pub fn is_finished_property() -> DirectProperty<WizardFooter, bool> {
            FerroProperty::register_direct::<WizardFooter, bool>("IsFinished", |o| o.is_finished(), None, false)
        }
    );

    /// Whether the guide is complete or closed: Next is Done.
    pub fn is_finished(&self) -> bool {
        self.is_finished.get()
    }
}

impl WizardFooter {
    ferro_property!(for WizardFooter;
        /// Defines the read-only `NextButtonText` property.
        pub fn next_button_text_property() -> DirectProperty<WizardFooter, String> {
            FerroProperty::register_direct::<WizardFooter, String>("NextButtonText", |o| o.next_button_text(), None, String::new())
        }
    );

    /// The label of the Next button for the state of the guide.
    pub fn next_button_text(&self) -> String {
        self.next_button_text.borrow().clone()
    }
}

impl WizardFooter {
    ferro_property!(for WizardFooter;
        /// Defines the read-only `NextButtonHelpText` property.
        pub fn next_button_help_text_property() -> DirectProperty<WizardFooter, String> {
            FerroProperty::register_direct::<WizardFooter, String>("NextButtonHelpText", |o| o.next_button_help_text(), None, String::new())
        }
    );

    /// What the Next button does, or why it is disabled.
    pub fn next_button_help_text(&self) -> String {
        self.next_button_help_text.borrow().clone()
    }
}


ferro_properties! { impl WizardFooter, also [
    WizardFooter::can_go_back_property,
    WizardFooter::can_go_next_property,
    WizardFooter::is_finished_property,
    WizardFooter::next_button_text_property,
    WizardFooter::next_button_help_text_property,
] {
        /// Defines the `Session` property.
        pub fn session_property() -> StyledProperty<Option<WizardSession>> {
            FerroProperty::register::<WizardFooter, _>("Session", None)
        }

        /// Defines the `IsCompact` property.
        pub fn is_compact_property() -> StyledProperty<bool> {
            FerroProperty::register::<WizardFooter, _>("IsCompact", false)
        }

        /// Defines the `IsCancelButtonVisible` property.
        pub fn is_cancel_button_visible_property() -> StyledProperty<bool> {
            FerroProperty::register::<WizardFooter, _>("IsCancelButtonVisible", true)
        }

        /// Defines the `BackText` property.
        pub fn back_text_property() -> StyledProperty<String> {
            FerroProperty::register::<WizardFooter, _>("BackText", "Back".to_owned())
        }

        /// Defines the `NextText` property.
        pub fn next_text_property() -> StyledProperty<String> {
            FerroProperty::register::<WizardFooter, _>("NextText", "Next".to_owned())
        }

        /// Defines the `FinishText` property.
        pub fn finish_text_property() -> StyledProperty<String> {
            FerroProperty::register::<WizardFooter, _>("FinishText", "Finish".to_owned())
        }

        /// Defines the `DoneText` property.
        pub fn done_text_property() -> StyledProperty<String> {
            FerroProperty::register::<WizardFooter, _>("DoneText", "Done".to_owned())
        }

        /// Defines the `CancelText` property.
        pub fn cancel_text_property() -> StyledProperty<String> {
            FerroProperty::register::<WizardFooter, _>("CancelText", "Exit".to_owned())
        }
    }
}

#[ferroui_base::ferro_override]
impl FerroObjectImpl for WizardFooter {
    fn constructed(this: &Self) {
        Self::parent_constructed(this);
        this.update();
    }

    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);
        let property = change.property();
        if property == Self::session_property().as_property()
            || property == Self::next_text_property().as_property()
            || property == Self::finish_text_property().as_property()
            || property == Self::done_text_property().as_property()
        {
            this.update();
        }
    }
}

#[ferroui_base::ferro_override]
impl TemplatedControlImpl for WizardFooter {
    fn on_apply_template(this: &Self, e: &TemplateAppliedEventArgs) {
        Self::parent_on_apply_template(this, e);
        disconnect_buttons(this.buttons.take());
        let buttons = connect_buttons(
            this,
            e,
            &["PART_BackButton", "PART_NextButton", "PART_CancelButton"],
            |owner, name| {
                let footer = owner.cast::<WizardFooter>()?;
                Some(match name {
                    "PART_BackButton" => Wizard::back_requested_event(),
                    "PART_NextButton" if footer.is_finished() => Wizard::close_requested_event(),
                    "PART_NextButton" => Wizard::next_requested_event(),
                    _ => Wizard::close_requested_event(),
                })
            },
        );
        *this.buttons.borrow_mut() = buttons;
    }
}

impl WizardFooter {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: TemplatedControl::construct(),
            can_go_back: Cell::new(false),
            can_go_next: Cell::new(false),
            is_finished: Cell::new(false),
            next_button_text: RefCell::new(String::new()),
            next_button_help_text: RefCell::new(String::new()),
            buttons: RefCell::new(Vec::new()),
        }
    }

    /// Creates a footer without a session.
    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    /// Whether the Exit button is shown.
    pub fn is_cancel_button_visible(&self) -> bool {
        self.get_value(Self::is_cancel_button_visible_property())
    }

    pub fn set_is_cancel_button_visible(&self, value: bool) {
        self.set_value(Self::is_cancel_button_visible_property(), value);
    }

    /// The label of the Back button.
    pub fn back_text(&self) -> String {
        self.get_value(Self::back_text_property())
    }

    pub fn set_back_text(&self, value: impl Into<String>) {
        self.set_value(Self::back_text_property(), value.into());
    }

    /// The label of the Next button before the last step.
    pub fn next_text(&self) -> String {
        self.get_value(Self::next_text_property())
    }

    pub fn set_next_text(&self, value: impl Into<String>) {
        self.set_value(Self::next_text_property(), value.into());
    }

    /// The label of the Next button on the last step.
    pub fn finish_text(&self) -> String {
        self.get_value(Self::finish_text_property())
    }

    pub fn set_finish_text(&self, value: impl Into<String>) {
        self.set_value(Self::finish_text_property(), value.into());
    }

    /// The label of the Next button of a finished guide, which closes it.
    pub fn done_text(&self) -> String {
        self.get_value(Self::done_text_property())
    }

    pub fn set_done_text(&self, value: impl Into<String>) {
        self.set_value(Self::done_text_property(), value.into());
    }

    /// The label of the Exit button.
    pub fn cancel_text(&self) -> String {
        self.get_value(Self::cancel_text_property())
    }

    pub fn set_cancel_text(&self, value: impl Into<String>) {
        self.set_value(Self::cancel_text_property(), value.into());
    }

    /// Raised by Back.
    pub fn back_requested(&self, handler: impl Fn(&Interactive, &RoutedEventArgs) + 'static) -> RoutedEventHandlerToken {
        self.add_handler(Wizard::back_requested_event(), handler)
    }

    /// Raised by Next and Finish.
    pub fn next_requested(&self, handler: impl Fn(&Interactive, &RoutedEventArgs) + 'static) -> RoutedEventHandlerToken {
        self.add_handler(Wizard::next_requested_event(), handler)
    }

    /// Raised by Exit and by Done of a finished guide.
    pub fn close_requested(&self, handler: impl Fn(&Interactive, &RoutedEventArgs) + 'static) -> RoutedEventHandlerToken {
        self.add_handler(Wizard::close_requested_event(), handler)
    }

    fn update(&self) {
        let session = self.session();
        let (back, next, finished, label, help) = match &session {
            Some(session) => {
                let finished = session.status() != WizardStatus::Active;
                let last = session.current_index() + 1 == session.total_steps();
                let label = if finished {
                    self.done_text()
                } else if last {
                    self.finish_text()
                } else {
                    self.next_text()
                };
                let help = if finished {
                    "Close the guide".to_owned()
                } else if session.can_advance() {
                    if last { "Finish the guide" } else { "Go to the next step" }.to_owned()
                } else {
                    session.blocking_reasons().join(" ")
                };
                (session.can_go_back(), finished || session.can_advance(), finished, label, help)
            }
            None => (false, false, false, self.next_text(), String::new()),
        };
        self.set_and_raise_cell(Self::can_go_back_property(), &self.can_go_back, back);
        self.set_and_raise_cell(Self::can_go_next_property(), &self.can_go_next, next);
        self.set_and_raise_cell(Self::is_finished_property(), &self.is_finished, finished);
        self.set_and_raise(Self::next_button_text_property(), &self.next_button_text, label);
        self.set_and_raise(Self::next_button_help_text_property(), &self.next_button_help_text, help);
    }
}
