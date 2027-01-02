//! What the application does for the macros of its presentations.

use crate::Studio;
use ferroui_base::Ref;
use ferroui_controls_presentation::{PresentationApplication, PresentationEditor, PresentationMacros};
use ferroui_controls_visualbasic::MacroSecurity;
use ferroui_presentation_automation::Appearance;
use ferroui_visualbasic_runtime::Environment;
use std::cell::{Cell, OnceCell, RefCell};
use std::path::Path;
use std::rc::{Rc, Weak};

const NAME: &str = "Presentation Studio";

/// The windows of the application, and the macros that see all of them.
pub(crate) struct Windows {
    own: Weak<Self>,
    macros: OnceCell<Rc<PresentationMacros>>,
    studios: RefCell<Vec<Weak<Studio>>>,
    /// The name that a macro gave the application.
    caption: RefCell<Option<String>>,
    prepare: Box<dyn Fn(&Studio)>,
}

impl Windows {
    pub fn new(environment: Rc<dyn Environment>, prepare: impl Fn(&Studio) + 'static) -> Rc<Self> {
        let this = Rc::new_cyclic(|own| Self {
            own: own.clone(),
            macros: OnceCell::new(),
            studios: RefCell::default(),
            caption: RefCell::default(),
            prepare: Box::new(prepare),
        });
        let _ = this.macros.set(PresentationMacros::new(Rc::new(Link(this.own.clone())), environment));
        this
    }

    pub fn macros(&self) -> &Rc<PresentationMacros> {
        self.macros.get().expect("they are made with the windows")
    }

    pub fn caption(&self) -> String {
        self.caption.borrow().clone().unwrap_or_else(|| NAME.to_owned())
    }

    /// Takes a window that was made.
    pub fn take(&self, studio: &Rc<Studio>) {
        self.studios.borrow_mut().push(Rc::downgrade(studio));
        (self.prepare)(studio);
    }

    /// Lets go of a window that is closed.
    pub fn forget(&self, studio: &Rc<Studio>) {
        self.studios.borrow_mut().retain(|own| !std::ptr::eq(own.as_ptr(), Rc::as_ptr(studio)));
        self.macros().remove(studio.editor());
    }

    fn studios(&self) -> Vec<Rc<Studio>> {
        self.studios.borrow().iter().filter_map(Weak::upgrade).collect()
    }
}

/// The macros know the windows, which own them.
struct Link(Weak<Windows>);

impl PresentationApplication for Link {
    fn title(&self) -> String {
        self.0.upgrade().map_or_else(|| NAME.to_owned(), |windows| windows.caption())
    }

    fn create(&self) -> Option<Ref<PresentationEditor>> {
        let studio = Studio::within(&self.0.upgrade()?);
        studio.window().show();
        Some(studio.editor().clone())
    }

    fn close(&self, editor: &PresentationEditor) {
        let studios = self.0.upgrade().map(|windows| windows.studios()).unwrap_or_default();
        if let Some(studio) = studios.iter().find(|studio| std::ptr::eq(&**studio.editor(), editor)) {
            studio.close();
        }
    }

    fn changed(&self, what: &Appearance) {
        if let Some(windows) = self.0.upgrade() {
            windows.caption.borrow_mut().clone_from(&what.caption);
            windows.studios().iter().for_each(|studio| studio.show_title());
        }
    }

    /// Each window asks whether its presentation is saved.
    fn quit(&self) {
        let studios = self.0.upgrade().map(|windows| windows.studios()).unwrap_or_default();
        studios.iter().for_each(|studio| studio.window().close());
    }
}

/// The setting for the macros of files, and how it is written.
const SECURITY: [(&str, MacroSecurity); 3] =
    [("disabled", MacroSecurity::Disabled), ("ask", MacroSecurity::Ask), ("enabled", MacroSecurity::Enabled)];

/// Reads the setting from a file, and writes it when the user chooses another one.
pub(crate) fn keep_security(macros: &Rc<PresentationMacros>, path: &Path) {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    if let Some((_, security)) = SECURITY.iter().find(|(name, _)| *name == text.trim()) {
        macros.set_security(*security);
    }
    let (written, path, weak) = (Cell::new(macros.security()), path.to_owned(), Rc::downgrade(macros));
    let changed = macros.changed(move || {
        let Some(security) = weak.upgrade().map(|macros| macros.security()) else { return };
        if written.replace(security) == security {
            return;
        }
        let name = SECURITY.iter().find(|(_, own)| *own == security).map_or("ask", |(name, _)| name);
        let folder = path.parent().map_or(Ok(()), std::fs::create_dir_all);
        if let Err(error) = folder.and_then(|()| std::fs::write(&path, name)) {
            eprintln!("The setting for macros cannot be kept: {error}");
        }
    });
    changed.detach();
}
