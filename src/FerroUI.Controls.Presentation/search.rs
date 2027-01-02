//! The bar above the slide for finding and replacing text.

use crate::panes::flat_button;
use crate::panes::form::{button, label};
use crate::session::PresentationSession;
use crate::util::subscribe;
use ferroui_base::input::{InputElementImpl, InputElementImplExt, Key, KeyEventArgs, KeyModifiers};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::{LayoutableImpl, Orientation};
use ferroui_base::reactive::Subscription;
use ferroui_base::utilities::HandlerList;
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Ref, StyledElementImpl, Thickness, VisualImpl,
};
use ferroui_controls::{CheckBox, Control, ControlImpl, Decorator, StackPanel, TextBlock, TextBox, WrapPanel};
use ferroui_presentation::edit::FindOptions;
use std::cell::RefCell;
use std::rc::Rc;

/// Finds and replaces text in the slides of a session.
#[repr(C)]
pub struct PresentationSearchBar {
    base: Decorator,
    session: RefCell<Option<Rc<PresentationSession>>>,
    text: Ref<TextBox>,
    replacement: Ref<TextBox>,
    replacing: Ref<StackPanel>,
    matches_case: Ref<CheckBox>,
    whole_words: Ref<CheckBox>,
    in_notes: Ref<CheckBox>,
    result: Ref<TextBlock>,
    closed: Rc<HandlerList<dyn Fn()>>,
}

ferro_class!(PresentationSearchBar: Decorator);
ferroui_base::ferro_class_info!(PresentationSearchBar { new: PresentationSearchBar::new });
ferro_impl_classes!(PresentationSearchBar: StyledElementImpl, InteractiveImpl, ControlImpl, LayoutableImpl, FerroObjectImpl);
ferro_impl_classes!(PresentationSearchBar: VisualImpl);

impl InputElementImpl for PresentationSearchBar {
    fn on_key_down(this: &Self, e: &KeyEventArgs) {
        let has_shift = e.key_modifiers.contains(KeyModifiers::SHIFT);
        match e.key {
            Key::Escape => this.close(),
            Key::Enter if this.replacement.is_focused() => this.replace(false),
            Key::Enter | Key::F3 => this.find(has_shift),
            _ => return Self::parent_on_key_down(this, e),
        }
        e.set_handled(true);
    }
}

fn check(text: &str) -> Ref<CheckBox> {
    let check = CheckBox::new();
    check.set_content(Some(Rc::new(text.to_owned())));
    check.set_margin(Thickness::new(4.0, 0.0, 4.0, 0.0));
    check
}

impl PresentationSearchBar {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Decorator::construct(),
            session: RefCell::default(),
            text: TextBox::new(),
            replacement: TextBox::new(),
            replacing: StackPanel::new(),
            matches_case: check("Match case"),
            whole_words: check("Whole words"),
            in_notes: check("Notes"),
            result: label(""),
            closed: Rc::new(HandlerList::new()),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        let panel = WrapPanel::new();
        panel.set_margin(Thickness::uniform(6.0));
        this.text.set_width(180.0);
        this.text.set_placeholder_text(Some("Find"));
        this.replacement.set_width(180.0);
        this.replacement.set_placeholder_text(Some("Replace with"));
        let run = |run: fn(&Self)| {
            let weak = this.downgrade();
            move || {
                if let Some(this) = weak.upgrade() {
                    run(&this);
                }
            }
        };
        let finding = StackPanel::new();
        finding.set_orientation(Orientation::Horizontal);
        finding.set_spacing(4.0);
        finding.set_margin(Thickness::uniform(2.0));
        finding.children().add(this.text.clone());
        for (text, name, back) in [("▲", "Find Previous", true), ("▼", "Find Next", false)] {
            let button = flat_button(text, name);
            let run = run(if back { |this| this.find(true) } else { |this| this.find(false) });
            button.click(move |_, _| run());
            finding.children().add(button);
        }
        for option in [&this.matches_case, &this.whole_words, &this.in_notes] {
            finding.children().add(option.clone());
        }
        panel.children().add(finding);
        this.replacing.set_orientation(Orientation::Horizontal);
        this.replacing.set_spacing(4.0);
        this.replacing.set_margin(Thickness::uniform(2.0));
        this.replacing.children().add(this.replacement.clone());
        this.replacing.children().add(button("Replace", run(|this| this.replace(false))));
        this.replacing.children().add(button("Replace All", run(|this| this.replace(true))));
        panel.children().add(this.replacing.clone());
        let close = flat_button("✕", "Close");
        let closing = run(|this| this.close());
        close.click(move |_, _| closing());
        panel.children().add(close);
        this.result.set_margin(Thickness::new(8.0, 0.0, 0.0, 0.0));
        panel.children().add(this.result.clone());
        this.set_child(Some(panel.upcast::<Control>()));
        this
    }

    pub fn set_session(&self, session: Option<&Rc<PresentationSession>>) {
        *self.session.borrow_mut() = session.cloned();
        self.result.set_text(None);
    }

    pub fn text_box(&self) -> &Ref<TextBox> {
        &self.text
    }

    pub fn replacement_box(&self) -> &Ref<TextBox> {
        &self.replacement
    }

    /// Shows the bar, with the box for the new text when something is to be replaced. It begins
    /// with the text that is selected.
    pub fn open(&self, replaces: bool) -> bool {
        self.set_is_visible(true);
        self.replacing.set_is_visible(replaces);
        self.result.set_text(None);
        let session = self.session.borrow().clone();
        let selected = session.and_then(|session| {
            session.read(|editor| {
                let (_, selection, text) = editor.edited_text()?;
                Some(text.text_in(selection.to_range()))
            })
        });
        if let Some(selected) = selected.filter(|text| !text.is_empty() && !text.contains('\n')) {
            self.text.set_text(Some(&selected));
        }
        self.text.focus();
        self.text.select_all();
        true
    }

    pub fn close(&self) {
        self.set_is_visible(false);
        for (_, handler) in self.closed.snapshot().iter() {
            handler();
        }
    }

    /// Calls a handler when the bar was closed.
    pub fn closed(&self, handler: impl Fn() + 'static) -> Subscription {
        subscribe(&self.closed, Rc::new(handler))
    }

    fn options(&self) -> Option<(Rc<PresentationSession>, FindOptions)> {
        let text = self.text.text().filter(|text| !text.is_empty())?;
        let options = FindOptions {
            text,
            matches_case: self.matches_case.is_checked() == Some(true),
            whole_words: self.whole_words.is_checked() == Some(true),
            in_notes: self.in_notes.is_checked() == Some(true),
        };
        Some((self.session.borrow().clone()?, options))
    }

    /// Goes to the next place with the text, or to the one before.
    pub fn find(&self, backward: bool) {
        let Some((session, options)) = self.options() else { return };
        let is_found = session.edit(|editor| editor.find_next(&options, backward));
        self.result.set_text((!is_found).then_some("Not found"));
    }

    pub fn replace(&self, all: bool) {
        let Some((session, options)) = self.options() else { return };
        let with = self.replacement.text().unwrap_or_default();
        let result = if all {
            match session.edit(|editor| editor.replace_all(&options, &with)) {
                0 => "Not found".to_owned(),
                1 => "1 replacement".to_owned(),
                count => format!("{count} replacements"),
            }
        } else if session.edit(|editor| editor.replace_next(&options, &with)) {
            String::new()
        } else {
            "Not found".to_owned()
        };
        self.result.set_text(Some(&result));
    }
}
