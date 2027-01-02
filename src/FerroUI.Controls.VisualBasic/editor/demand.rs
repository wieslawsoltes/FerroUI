//! The editor of an application that is made when it is needed first.

use super::{EditorHost, VisualBasicEditor};
use crate::list::Act;
use crate::runner::{MacroDebugger, MacroRunner};
use ferroui_visualbasic_host::{MacroError, Macros};
use ferroui_visualbasic_runtime::ErrorInfo;
use std::cell::{OnceCell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

/// The lines of `Debug.Print` that are kept for an editor that is not there yet.
const MOST_LINES: usize = 200;

/// The editor of an application whose macros run without it until somebody wants to see them: with
/// [`Self::editor`], or when a macro stops at an error or at `Stop`.
pub struct EditorOnDemand {
    own: Weak<Self>,
    runner: Rc<MacroRunner>,
    host: Rc<dyn EditorHost>,
    editor: OnceCell<Rc<VisualBasicEditor>>,
    lines: RefCell<VecDeque<String>>,
}

impl EditorOnDemand {
    /// The place for the editor of an application. Errors of the macros offer it.
    pub fn new(runner: &Rc<MacroRunner>, host: Rc<dyn EditorHost>) -> Rc<Self> {
        let this = Rc::new_cyclic(|own| Self {
            own: own.clone(),
            runner: runner.clone(),
            host,
            editor: OnceCell::new(),
            lines: RefCell::default(),
        });
        runner.set_debugger(Some(Rc::new(Waiting(this.own.clone()))));
        this
    }

    /// The editor, where there is one already.
    pub fn made(&self) -> Option<&Rc<VisualBasicEditor>> {
        self.editor.get()
    }

    /// The editor, which is made now where there is none.
    pub fn editor(&self) -> &Rc<VisualBasicEditor> {
        self.editor.get_or_init(|| {
            let editor = VisualBasicEditor::new(&self.runner, self.host.clone());
            self.host.editor_made(&editor);
            for line in self.lines.take() {
                editor.print(&line);
            }
            editor
        })
    }

    /// Lets an editor that can be seen follow the documents of the application.
    pub fn refresh(&self) {
        if let Some(editor) = self.made().filter(|editor| editor.is_shown()) {
            editor.refresh();
        }
    }

    /// What the buttons Edit, Step Into and Create of a list of macros do, for
    /// [`MacroListOptions::act`](crate::MacroListOptions::act).
    pub fn actions(&self) -> Act {
        let own = self.own.clone();
        Rc::new(move |action, macros, name| {
            if let Some(this) = own.upgrade() {
                this.editor().act(action, macros, name);
            }
        })
    }
}

/// Stands for the editor in the runner until it is there.
struct Waiting(Weak<EditorOnDemand>);

impl Waiting {
    /// The debugger of the editor, which takes the place of this one.
    fn debugger(&self) -> Option<Rc<dyn MacroDebugger>> {
        Some(self.0.upgrade()?.editor().debugger())
    }
}

impl MacroDebugger for Waiting {
    fn can_show(&self, macros: &Rc<Macros>) -> bool {
        self.0.strong_count() > 0 && macros.project().as_ref().is_some_and(|project| !project.protection.is_locked())
    }

    fn paused(&self, macros: &Rc<Macros>) {
        if let Some(debugger) = self.debugger() {
            debugger.paused(macros);
        }
    }

    fn failed(&self, macros: &Rc<Macros>, error: &ErrorInfo) {
        if let Some(debugger) = self.debugger() {
            debugger.failed(macros, error);
        }
    }

    fn has_problem(&self, macros: &Rc<Macros>, error: &MacroError) {
        if let Some(debugger) = self.debugger() {
            debugger.has_problem(macros, error);
        }
    }

    fn print(&self, _: &Rc<Macros>, text: &str) {
        let Some(own) = self.0.upgrade() else { return };
        let mut lines = own.lines.borrow_mut();
        if lines.len() == MOST_LINES {
            lines.pop_front();
        }
        lines.push_back(text.to_owned());
    }
}
