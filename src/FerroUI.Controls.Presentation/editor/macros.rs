//! What the editor has of the macros: commands for them, a bar above the slide, and what they have a say
//! in. Without the feature `macros` there are none.

use super::PresentationEditor;
use crate::commands::EditorCommand;

#[cfg(feature = "macros")]
impl PresentationEditor {
    /// The macros that the presentation of this editor takes part in.
    pub fn macros(&self) -> Option<std::rc::Rc<crate::PresentationMacros>> {
        self.macros.borrow().upgrade()
    }

    pub(crate) fn set_macros(&self, macros: Option<&std::rc::Rc<crate::PresentationMacros>>) {
        *self.macros.borrow_mut() = macros.map(std::rc::Rc::downgrade).unwrap_or_default();
        self.post_status();
    }

    /// Shows a bar above the slide.
    pub(crate) fn add_bar(&self, bar: &ferroui_base::Ref<ferroui_controls::Border>) {
        self.bars.children().insert(0, bar);
    }

    pub(crate) fn remove_bar(&self, bar: &ferroui_base::Ref<ferroui_controls::Border>) {
        self.bars.children().remove(bar);
    }

    /// Starts a show at a slide, for a macro.
    pub(crate) fn start_show_from(&self, slide: usize) -> bool {
        self.start_show_at(Some(slide), super::preview::ShowWay::Screen)
    }

    /// The session is another one.
    pub(super) fn follow_macros(&self) {
        if let Some(macros) = self.macros() {
            macros.follow(&self.to_ref());
        }
    }

    /// Runs a macro of the presentation by its name.
    pub(super) fn run_macro(&self, name: &str) -> bool {
        self.macros().is_some_and(|macros| macros.run_of(self, name))
    }

    /// The names of the macros that a shape can run; `None` where no macros run.
    pub(super) fn macro_names(&self) -> Option<Vec<String>> {
        Some(self.macros()?.names_of(self))
    }

    pub(super) fn run_for_macros(&self, command: EditorCommand) -> bool {
        let Some(macros) = self.macros() else { return false };
        match command {
            #[cfg(feature = "visual-basic-editor")]
            EditorCommand::VisualBasic => macros.show_visual_basic(),
            EditorCommand::ShowMacros => macros.show_list(),
            EditorCommand::MacroSecurity => {
                macros.show_security();
                true
            }
            _ => macros.enable_content(self),
        }
    }

    /// Whether macros can run here, and whether those of the presentation wait for the user.
    pub(super) fn macro_status(&self) -> (bool, bool) {
        self.macros().map_or((false, false), |macros| (true, macros.is_blocked(self)))
    }

    /// Goes on when no macro cancels what the user wants to do.
    pub(super) fn ask_macros(&self, event: &str, then: impl FnOnce(&Self) + 'static) {
        match self.macros() {
            Some(macros) => macros.ask_before(self, event, then),
            None => then(self),
        }
    }

    pub(super) fn tell_macros(&self, event: &'static str) {
        if let Some(macros) = self.macros() {
            macros.tell_of(self, event);
        }
    }
}

#[cfg(not(feature = "macros"))]
impl PresentationEditor {
    pub(super) fn follow_macros(&self) {}

    pub(super) fn macro_names(&self) -> Option<Vec<String>> {
        None
    }

    pub(super) fn run_for_macros(&self, _command: EditorCommand) -> bool {
        false
    }

    pub(super) fn macro_status(&self) -> (bool, bool) {
        (false, false)
    }

    pub(super) fn ask_macros(&self, _event: &str, then: impl FnOnce(&Self) + 'static) {
        then(self);
    }

    pub(super) fn tell_macros(&self, _event: &'static str) {}
}
