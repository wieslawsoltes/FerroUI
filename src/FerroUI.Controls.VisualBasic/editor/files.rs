//! The projects that the editor shows, and the sources of their modules while they are edited.

use super::text::{difference, SourceText};
use ferroui_edit::core::document::{DocumentSubscription, TextAnchor};
use ferroui_edit::TextDocument;
use ferroui_visualbasic_compiler::Compilation;
use ferroui_visualbasic_host::Macros;
use ferroui_visualbasic_project::ModuleKind;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The source of a module. The text here is the newest one; the project gets it when something
/// needs it there.
pub(super) struct CodeFile {
    pub macros: Rc<Macros>,
    name: RefCell<Rc<str>>,
    pub document: TextDocument,
    text: RefCell<Option<Rc<SourceText>>>,
    /// The project has an older text.
    is_newer: Cell<bool>,
    /// Another number after each change.
    revision: Cell<u64>,
    breakpoints: RefCell<Vec<TextAnchor>>,
    bookmarks: RefCell<Vec<TextAnchor>>,
    _changed: RefCell<Option<DocumentSubscription>>,
}

/// The marks at the side of the code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mark {
    Breakpoint,
    Bookmark,
}

impl CodeFile {
    fn new(macros: &Rc<Macros>, name: &str, code: &str) -> Rc<Self> {
        let this = Rc::new(Self {
            macros: macros.clone(),
            name: RefCell::new(name.into()),
            document: TextDocument::from_text(code),
            text: RefCell::default(),
            is_newer: Cell::new(false),
            revision: Cell::new(0),
            breakpoints: RefCell::default(),
            bookmarks: RefCell::default(),
            _changed: RefCell::default(),
        });
        let own = Rc::downgrade(&this);
        let changed = this.document.text_changed(move || {
            if let Some(this) = own.upgrade() {
                this.text.take();
                this.is_newer.set(true);
                this.revision.set(this.revision.get() + 1);
            }
        });
        *this._changed.borrow_mut() = Some(changed);
        this
    }

    pub fn name(&self) -> Rc<str> {
        self.name.borrow().clone()
    }

    pub fn revision(&self) -> u64 {
        self.revision.get()
    }

    /// The text as it is now.
    pub fn text(&self) -> Rc<SourceText> {
        self.text.borrow_mut().get_or_insert_with(|| Rc::new(SourceText::new(self.document.text()))).clone()
    }

    /// The place of the module in its project.
    pub fn index(&self) -> Option<usize> {
        let (project, name) = (self.macros.project(), self.name());
        project.as_ref()?.modules.iter().position(|module| module.name.eq_ignore_ascii_case(&name))
    }

    pub fn kind(&self) -> ModuleKind {
        let project = self.macros.project();
        self.index().and_then(|at| project.as_ref()?.modules.get(at).map(|module| module.kind)).unwrap_or_default()
    }

    fn marks(&self, mark: Mark) -> &RefCell<Vec<TextAnchor>> {
        match mark {
            Mark::Breakpoint => &self.breakpoints,
            Mark::Bookmark => &self.bookmarks,
        }
    }

    /// The lines with a mark, from 1, in their order.
    pub fn lines_with(&self, mark: Mark) -> Vec<usize> {
        self.marks(mark).borrow_mut().retain(|anchor| !anchor.is_deleted());
        let mut lines: Vec<usize> = self.marks(mark).borrow().iter().filter_map(|anchor| anchor.line().ok()).collect();
        lines.sort_unstable();
        lines.dedup();
        lines
    }

    pub fn has_mark(&self, mark: Mark, line: usize) -> bool {
        self.lines_with(mark).binary_search(&line).is_ok()
    }

    pub fn set_mark(&self, mark: Mark, line: usize, is_set: bool) {
        self.marks(mark).borrow_mut().retain(|anchor| !anchor.is_deleted() && anchor.line() != Ok(line));
        if let Some(line) = self.document.get_line_by_number(line).ok().filter(|_| is_set) {
            if let Ok(anchor) = self.document.create_anchor(line.offset) {
                self.marks(mark).borrow_mut().push(anchor);
            }
        }
    }

    pub fn clear_marks(&self, mark: Mark) {
        self.marks(mark).borrow_mut().clear();
    }

    /// Takes a text that the project got otherwise.
    fn take(&self, code: &str) {
        let text = self.text();
        if let Some((range, new)) = difference(&text.text, code) {
            let (start, end) = (text.offset_of(range.start), text.offset_of(range.end));
            _ = self.document.replace(start, end - start, new);
        }
        self.is_newer.set(false);
    }
}

/// A project in the editor.
pub(super) struct OpenProject {
    pub macros: Rc<Macros>,
    title: RefCell<String>,
    files: RefCell<Vec<Rc<CodeFile>>>,
    /// The revision of the project that the files are from.
    seen: Cell<u64>,
    compiled: RefCell<Option<Compiled>>,
    /// The user gave the password of a locked project.
    pub is_unlocked: Cell<bool>,
}

/// What the compiler made, and of which texts.
struct Compiled {
    of: Vec<u64>,
    revision: u64,
    compilation: Rc<Compilation>,
}

impl OpenProject {
    pub fn new(title: &str, macros: &Rc<Macros>) -> Rc<Self> {
        Rc::new(Self {
            macros: macros.clone(),
            title: RefCell::new(title.to_owned()),
            files: RefCell::default(),
            seen: Cell::new(0),
            compiled: RefCell::default(),
            is_unlocked: Cell::new(false),
        })
    }

    /// The name of the document.
    pub fn title(&self) -> String {
        self.title.borrow().clone()
    }

    pub fn set_title(&self, title: &str) -> bool {
        self.title.replace(title.to_owned()) != title
    }

    /// The name of the project.
    pub fn name(&self) -> String {
        self.macros.project().as_ref().map_or_else(|| "VBAProject".to_owned(), |project| project.name.clone())
    }

    /// Whether the user has to give a password first.
    pub fn is_locked(&self) -> bool {
        !self.is_unlocked.get() && self.macros.project().as_ref().is_some_and(|project| project.protection.is_locked())
    }

    /// The source of a module.
    pub fn file(&self, name: &str) -> Option<Rc<CodeFile>> {
        let known = self.files.borrow().iter().find(|file| file.name().eq_ignore_ascii_case(name)).cloned();
        if known.is_some() {
            return known;
        }
        let file = {
            let project = self.macros.project();
            let module = project.as_ref()?.modules.iter().find(|module| module.name.eq_ignore_ascii_case(name))?;
            CodeFile::new(&self.macros, &module.name, &module.code)
        };
        self.files.borrow_mut().push(file.clone());
        Some(file)
    }

    /// Whether a module has a form that can be designed.
    pub fn is_form(&self, name: &str) -> bool {
        let project = self.macros.project();
        let module = project.as_ref().and_then(|own| own.module(name));
        module.is_some_and(|own| own.kind == ModuleKind::Form && own.designer.is_some())
    }

    /// The sources that are open.
    pub fn files(&self) -> Vec<Rc<CodeFile>> {
        self.files.borrow().clone()
    }

    /// Whether the project has changes that the editor does not know.
    pub fn is_behind(&self) -> bool {
        self.seen.get() != self.macros.revision()
    }

    /// Takes changes of the project that the editor did not make. Says whether there were any.
    pub fn follow(&self) -> bool {
        let revision = self.macros.revision();
        if self.seen.replace(revision) == revision {
            return false;
        }
        let codes: Vec<(Rc<CodeFile>, Option<String>)> = {
            let project = self.macros.project();
            let code_of = |file: &Rc<CodeFile>| {
                let module = project.as_ref()?.modules.iter().find(|module| module.name.eq_ignore_ascii_case(&file.name()))?;
                Some(module.code.clone())
            };
            self.files.borrow().iter().map(|file| (file.clone(), code_of(file))).collect()
        };
        for (file, code) in codes {
            match code {
                // What is written here and not given yet is newer.
                Some(code) if !file.is_newer.get() => file.take(&code),
                Some(_) => {}
                None => self.files.borrow_mut().retain(|own| !Rc::ptr_eq(own, &file)),
            }
        }
        true
    }

    /// Whether the project does not have all texts yet.
    pub fn is_newer(&self) -> bool {
        self.files.borrow().iter().any(|file| file.is_newer.get())
    }

    /// Gives the texts to the project.
    pub fn apply(&self) {
        let newer: Vec<Rc<CodeFile>> = self.files.borrow().iter().filter(|file| file.is_newer.get()).cloned().collect();
        let mut codes: Vec<(Rc<str>, Rc<SourceText>)> = Vec::new();
        for file in newer {
            file.is_newer.set(false);
            codes.push((file.name(), file.text()));
        }
        codes.retain(|(name, text)| {
            let project = self.macros.project();
            let module = project.as_ref().and_then(|own| own.modules.iter().find(|own| own.name.eq_ignore_ascii_case(name)));
            module.is_some_and(|module| module.code != text.text)
        });
        if codes.is_empty() {
            return;
        }
        self.macros.change_project(|project| {
            for (name, text) in codes {
                if let Some(module) = project.modules.iter_mut().find(|own| own.name.eq_ignore_ascii_case(&name)) {
                    module.code.clone_from(&text.text);
                }
            }
        });
    }

    /// The project with the texts as they are now, for the help while writing.
    pub fn compilation(&self) -> Rc<Compilation> {
        if !self.is_newer() {
            return self.macros.compilation();
        }
        let files = self.files();
        let (of, revision) = (files.iter().map(|file| file.revision()).collect(), self.macros.revision());
        if let Some(own) = self.compiled.borrow().as_ref().filter(|own| own.of == of && own.revision == revision) {
            return own.compilation.clone();
        }
        let texts: Vec<_> = files.iter().filter(|file| file.is_newer.get()).map(|file| (file.name(), file.text())).collect();
        let newer: Vec<(&str, &str)> = texts.iter().map(|(name, text)| (&**name, text.text.as_str())).collect();
        let compilation = self.macros.compile_with(&newer);
        *self.compiled.borrow_mut() = Some(Compiled { of, revision, compilation: compilation.clone() });
        compilation
    }

    /// Gives a module another name.
    pub fn rename(&self, old: &str, new: &str) {
        let file = self.files.borrow().iter().find(|file| file.name().eq_ignore_ascii_case(old)).cloned();
        if let Some(file) = file {
            *file.name.borrow_mut() = new.into();
        }
    }
}
