//! What the compiler is given.

use ferroui_visualbasic_runtime::{standard_library, Library, ModuleKind};
use ferroui_visualbasic_syntax::{parse, Attribute, Literal, Module, ParseOptions, Span};
use std::rc::Rc;

/// A project: its modules, and the libraries that they use.
#[derive(Clone)]
pub struct Project {
    pub name: Rc<str>,
    pub modules: Vec<Rc<Source>>,
    /// In the order of the list of references: a name belongs to the first library that has it.
    pub libraries: Vec<Rc<Library>>,
    /// The procedure or the form that an executable begins with.
    pub start: Option<Rc<str>>,
}

impl Project {
    /// A project without modules, which uses the standard library.
    pub fn new(name: &str) -> Self {
        Self { name: name.into(), modules: Vec::new(), libraries: standard_library(), start: None }
    }

    /// Adds a module.
    pub fn with(mut self, source: Source) -> Self {
        self.modules.push(Rc::new(source));
        self
    }

    /// Adds a library, such as the object model of an application. It is used after the standard
    /// library and before those for dictionaries and patterns.
    pub fn with_library(mut self, library: Rc<Library>) -> Self {
        let at = self.libraries.iter().position(|own| &*own.name == "Scripting").unwrap_or(self.libraries.len());
        self.libraries.insert(at, library);
        self
    }
}

/// A module of a project.
#[derive(Clone, Debug)]
pub struct Source {
    pub name: Rc<str>,
    pub kind: ModuleKind,
    pub text: Rc<str>,
    pub module: Module,
    /// The library and the class of the object of the host that the module belongs to, such as
    /// `Excel` and `Worksheet`.
    pub host: Option<(Rc<str>, Rc<str>)>,
    /// The objects that the host's object has by their names, such as the controls of a form.
    pub parts: Vec<Part>,
    /// Whether the class has an object of itself that its name stands for.
    pub is_predeclared: bool,
}

/// A control of a form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub name: Rc<str>,
    pub library: Rc<str>,
    pub class: Rc<str>,
}

impl Source {
    pub fn new(name: &str, kind: ModuleKind, text: &str) -> Self {
        Self::with_options(name, kind, text, &ParseOptions::default())
    }

    /// A module that is parsed with other constants for `#If`.
    pub fn with_options(name: &str, kind: ModuleKind, text: &str, options: &ParseOptions) -> Self {
        let module = parse(text, options);
        let says_so = matches!(module.attribute("VB_PredeclaredId"), Some(Literal::Boolean(true)));
        let is_predeclared = matches!(kind, ModuleKind::Form | ModuleKind::Document) || kind == ModuleKind::Class && says_so;
        Self { name: name.into(), kind, text: text.into(), module, host: None, parts: Vec::new(), is_predeclared }
    }

    /// Attributes that the text does not have, as an editor does not show them.
    pub fn with_attributes(mut self, attributes: &[Attribute]) -> Self {
        self.module.attributes.extend_from_slice(attributes);
        if self.kind == ModuleKind::Class {
            self.is_predeclared = matches!(self.module.attribute("VB_PredeclaredId"), Some(Literal::Boolean(true)));
        }
        self
    }

    /// A standard module.
    pub fn standard(name: &str, text: &str) -> Self {
        Self::new(name, ModuleKind::Standard, text)
    }

    /// A class.
    pub fn class(name: &str, text: &str) -> Self {
        Self::new(name, ModuleKind::Class, text)
    }

    /// The module belongs to an object of this class of a library.
    pub fn with_host(mut self, library: &str, class: &str) -> Self {
        self.host = Some((library.into(), class.into()));
        self
    }

    /// The object of the host has another one by this name.
    pub fn with_part(mut self, name: &str, library: &str, class: &str) -> Self {
        self.parts.push(Part { name: name.into(), library: library.into(), class: class.into() });
        self
    }

    /// Whether there can be objects of the module.
    pub fn is_class(&self) -> bool {
        self.kind != ModuleKind::Standard
    }
}

/// A mistake in a module, or something that will fail while the program runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// The place of the module in the project.
    pub module: usize,
    pub span: Span,
    pub message: String,
    /// The program can run, and fails only where it comes to this place.
    pub is_warning: bool,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Problem {}

/// The line and the column of a place in a source, both from 1.
pub fn line_of(source: &str, place: u32) -> (usize, usize) {
    let before = source.get(..place as usize).unwrap_or(source);
    let line = before.matches('\n').count() + 1;
    let start = before.rfind('\n').map_or(0, |at| at + 1);
    (line, before[start..].chars().count() + 1)
}
