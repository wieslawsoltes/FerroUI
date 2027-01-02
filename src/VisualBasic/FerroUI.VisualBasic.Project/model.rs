//! A project in memory.

use crate::designer::{DesignerNode, ObjectReference};
use crate::protect::{Protection, StoredPassword};
use crate::{source, CodePage};
use ferroui_visualbasic_compiler as compiler;
use ferroui_visualbasic_runtime::{Library, ModuleKind};
use ferroui_visualbasic_syntax::{
    fold, parse_expression, Attribute, ConstantValue, ExpressionKind, Literal, ParseOptions, UnaryOperator,
};
use std::rc::Rc;

/// What the modules of documents are made of, by the object that they belong to.
pub const WORKBOOK_BASE: &str = "{00020819-0000-0000-C000-000000000046}";
pub const SHEET_BASE: &str = "{00020820-0000-0000-C000-000000000046}";
pub const CHART_BASE: &str = "{00020821-0000-0000-C000-000000000046}";
pub const DOCUMENT_BASE: &str = "{00020906-0000-0000-C000-000000000046}";

/// What a project makes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProjectKind {
    /// The macros of a document.
    #[default]
    Macros,
    /// A program of its own.
    Executable,
    /// Classes for other programs, in their process or in one of their own.
    Library,
    Server,
    /// Controls for forms.
    Controls,
}

/// A project: its modules, its references and its settings.
#[derive(Clone, Debug, PartialEq)]
pub struct VisualBasicProject {
    pub name: String,
    pub kind: ProjectKind,
    pub description: String,
    /// A GUID in braces.
    pub id: String,
    pub code_page: CodePage,
    /// The number of the language of its texts.
    pub locale: u32,
    /// The system that wrote it: 0 for 16-bit Windows, 1 for 32-bit Windows, 2 for macOS and 3 for
    /// 64-bit Windows.
    pub system: u32,
    pub version: (u32, u16),
    pub help_file: String,
    pub help_context: u32,
    /// The constants of `#If`, such as `DEBUG = 1 : TRACE = 0`.
    pub constants: String,
    pub references: Vec<Reference>,
    pub modules: Vec<ProjectModule>,
    pub protection: Protection,
    /// What an executable begins with: `Sub Main`, or the name of a form.
    pub startup: String,
    /// The other lines of a `.vbp` file, in their order.
    pub settings: Vec<(String, String)>,
    /// The controls of other libraries that the forms use.
    pub objects: Vec<ObjectReference>,
    /// Streams of a binary project that this crate does not understand.
    pub(crate) streams: Vec<(String, Vec<u8>)>,
}

/// Something that a project uses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    pub name: String,
    pub kind: ReferenceKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReferenceKind {
    /// A type library, such as `*\G{000204EF-0000-0000-C000-000000000046}#4.2#9#…\VBE7.DLL#Visual
    /// Basic For Applications`.
    Library(String),
    /// Another project, by its path and by its path from this one.
    Project { absolute: String, relative: String, version: (u32, u16) },
    /// A library of controls, with the one that was made for the project.
    Control {
        original: Option<String>,
        twiddled: String,
        extended_name: Option<String>,
        extended: String,
        library: [u8; 16],
        cookie: u32,
    },
}

impl Reference {
    /// A type library.
    pub fn library(name: &str, guid: &str, version: (u16, u16), path: &str, description: &str) -> Self {
        let text = format!("*\\G{guid}#{:x}.{:x}#0#{path}#{description}", version.0, version.1);
        Self { name: name.to_owned(), kind: ReferenceKind::Library(text) }
    }

    fn text(&self) -> &str {
        match &self.kind {
            ReferenceKind::Library(text) => text,
            ReferenceKind::Project { absolute, .. } => absolute,
            ReferenceKind::Control { original, twiddled, .. } => original.as_ref().unwrap_or(twiddled),
        }
    }

    /// A part of the text, between `#` signs.
    fn part(&self, at: usize) -> Option<&str> {
        self.text().strip_prefix("*\\")?.split('#').nth(at)
    }

    /// The identifier of the library, in braces.
    pub fn guid(&self) -> Option<&str> {
        let start = self.part(0)?;
        start.get(1..).filter(|guid| guid.starts_with('{'))
    }

    pub fn version(&self) -> Option<(u16, u16)> {
        if let ReferenceKind::Project { version, .. } = &self.kind {
            return Some((version.0 as u16, version.1));
        }
        let (major, minor) = self.part(1)?.split_once('.')?;
        Some((u16::from_str_radix(major, 16).ok()?, u16::from_str_radix(minor, 16).ok()?))
    }

    /// Where the library or the project was.
    pub fn path(&self) -> &str {
        match &self.kind {
            ReferenceKind::Project { absolute, .. } => absolute.get(3..).unwrap_or_default(),
            _ => self.part(3).unwrap_or_default(),
        }
    }

    pub fn description(&self) -> &str {
        match &self.kind {
            ReferenceKind::Project { .. } => &self.name,
            _ => self.part(4).filter(|text| !text.is_empty()).unwrap_or(&self.name),
        }
    }
}

/// A module of a project.
#[derive(Clone, Debug, PartialEq)]
pub struct ProjectModule {
    pub name: String,
    pub kind: ModuleKind,
    /// The code as the editor shows it. Its lines end with `\n`.
    pub code: String,
    /// What the file says of the module and its members.
    pub attributes: Vec<Attribute>,
    pub description: String,
    pub help_context: u32,
    pub is_read_only: bool,
    /// Other projects cannot use it.
    pub is_private: bool,
    /// The path of its own file, from the one of the project.
    pub file: Option<String>,
    /// The form that the module belongs to.
    pub designer: Option<Designer>,
    /// The lines between `BEGIN` and `END` of a file with a class.
    pub settings: Vec<crate::Property>,
    /// The places of its windows in the editor, as the file has them.
    pub window: String,
}

/// A form with its controls.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Designer {
    /// The form itself. The controls of a form of Visual Basic 6 are in it.
    pub root: DesignerNode,
    /// The controls of other libraries that it uses.
    pub objects: Vec<ObjectReference>,
    /// The streams of a form of Office ([MS-OFORMS]), by their paths in its folder.
    pub streams: Vec<(String, Vec<u8>)>,
    /// The `.frx` file, with pictures and long texts.
    pub resources: Vec<u8>,
}

fn flag(name: &str, value: bool) -> Attribute {
    Attribute { of: None, name: name.into(), values: vec![Literal::Boolean(value)] }
}

impl ProjectModule {
    pub fn new(name: &str, kind: ModuleKind, code: &str) -> Self {
        Self {
            name: name.to_owned(),
            kind,
            code: code.to_owned(),
            attributes: Vec::new(),
            description: String::new(),
            help_context: 0,
            is_read_only: false,
            is_private: false,
            file: None,
            designer: None,
            settings: Vec::new(),
            window: String::new(),
        }
    }

    /// A module of procedures.
    pub fn standard(name: &str, code: &str) -> Self {
        Self::new(name, ModuleKind::Standard, code)
    }

    pub fn class(name: &str, code: &str) -> Self {
        let attributes = ["VB_GlobalNameSpace", "VB_Creatable", "VB_PredeclaredId", "VB_Exposed"].map(|name| flag(name, false));
        Self { attributes: attributes.into(), ..Self::new(name, ModuleKind::Class, code) }
    }

    /// The module of an object of a document, such as a sheet. `base` is the GUID of the class of
    /// the object.
    pub fn document(name: &str, base: &str, code: &str) -> Self {
        let base = Attribute { of: None, name: "VB_Base".into(), values: vec![Literal::String(format!("0{base}").into())] };
        let flags = [
            ("VB_GlobalNameSpace", false),
            ("VB_Creatable", false),
            ("VB_PredeclaredId", true),
            ("VB_Exposed", true),
            ("VB_TemplateDerived", false),
            ("VB_Customizable", true),
        ];
        let attributes = [base].into_iter().chain(flags.map(|(name, value)| flag(name, value)));
        Self { attributes: attributes.collect(), ..Self::new(name, ModuleKind::Document, code) }
    }

    /// The source with its attributes, as a file has it. The first one is the name.
    pub fn source(&self) -> String {
        let name = Attribute { of: None, name: "VB_Name".into(), values: vec![Literal::String(self.name.as_str().into())] };
        let others = self.attributes.iter().filter(|own| own.of.is_some() || !own.name.eq_ignore_ascii_case("VB_Name"));
        let attributes: Vec<Attribute> = [name].into_iter().chain(others.cloned()).collect();
        source::join(&self.code, &attributes)
    }

    /// Takes the source of a file with its attributes.
    pub fn set_source(&mut self, text: &str) {
        (self.code, self.attributes) = source::split(text);
        if let Some(Literal::String(name)) = self.attribute("VB_Name") {
            self.name = name.to_string();
        }
    }

    /// An attribute of the module itself.
    pub fn attribute(&self, name: &str) -> Option<&Literal> {
        let found = self.attributes.iter().find(|own| own.of.is_none() && own.name.eq_ignore_ascii_case(name));
        found.and_then(|own| own.values.first())
    }

    /// What a module of a document is made of, such as [`SHEET_BASE`].
    pub fn base(&self) -> Option<String> {
        let Some(Literal::String(text)) = self.attribute("VB_Base") else { return None };
        Some(text.to_string().trim_start_matches('0').to_uppercase())
    }

    /// An attribute of one of its members, such as the key of a macro.
    pub fn member_attribute(&self, member: &str, name: &str) -> Option<&Literal> {
        let is_of = |own: &Attribute| own.of.as_ref().is_some_and(|of| fold(of) == fold(member));
        let found = self.attributes.iter().find(|own| is_of(own) && own.name.eq_ignore_ascii_case(name));
        found.and_then(|own| own.values.first())
    }

    /// Sets an attribute of the module or of one of its members, or removes it.
    pub fn set_attribute(&mut self, member: Option<&str>, name: &str, value: Option<Literal>) {
        let folded = member.map(fold);
        let is_same = |own: &Attribute| own.of.as_ref().map(|of| fold(of)) == folded && own.name.eq_ignore_ascii_case(name);
        let at = self.attributes.iter().position(is_same);
        match (at, value) {
            (Some(at), Some(value)) => self.attributes[at].values = vec![value],
            (Some(at), None) => drop(self.attributes.remove(at)),
            (None, Some(value)) => {
                self.attributes.push(Attribute { of: member.map(Into::into), name: name.into(), values: vec![value] });
            }
            (None, None) => {}
        }
    }

    /// The source for the compiler, with the places of [`Self::code`].
    pub fn to_compiler(&self, options: &ParseOptions) -> compiler::Source {
        compiler::Source::with_options(&self.name, self.kind, &self.code, options).with_attributes(&self.attributes)
    }
}

impl VisualBasicProject {
    /// A project without modules.
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            kind: ProjectKind::Macros,
            description: String::new(),
            id: "{00000000-0000-0000-0000-000000000000}".to_owned(),
            code_page: CodePage::default(),
            locale: 0x409,
            system: 3,
            version: (1, 0),
            help_file: String::new(),
            help_context: 0,
            constants: String::new(),
            references: Vec::new(),
            modules: Vec::new(),
            protection: Protection::default(),
            startup: String::new(),
            settings: Vec::new(),
            objects: Vec::new(),
            streams: Vec::new(),
        }
    }

    pub fn module(&self, name: &str) -> Option<&ProjectModule> {
        let folded = fold(name);
        self.modules.iter().find(|module| fold(&module.name) == folded)
    }

    pub fn module_mut(&mut self, name: &str) -> Option<&mut ProjectModule> {
        let folded = fold(name);
        self.modules.iter_mut().find(|module| fold(&module.name) == folded)
    }

    /// A name for a new module: `Module1`, `Module2` and so on.
    pub fn free_name(&self, start: &str) -> String {
        let mut names = (1_u32..).map(|number| format!("{start}{number}"));
        names.find(|name| self.module(name).is_none()).unwrap_or_else(|| start.to_owned())
    }

    /// A line of a `.vbp` file, without the quotation marks around it.
    pub fn setting(&self, name: &str) -> Option<&str> {
        let found = self.settings.iter().find(|(own, _)| own.eq_ignore_ascii_case(name));
        found.map(|(_, value)| value.trim_matches('"'))
    }

    /// Whether there are macros to run. A document has modules even if no one wrote in them.
    pub fn has_code(&self) -> bool {
        self.modules.iter().any(|module| {
            let lines = module.code.lines().map(str::trim);
            lines.into_iter().any(|line| !line.is_empty() && !line.to_ascii_lowercase().starts_with("option "))
        })
    }

    /// Locks the project: the editor asks for the password before it shows the sources.
    pub fn lock(&mut self, password: &str) {
        let password = self.code_page.encode(password);
        // Any key will do. This one gives the same file each time.
        let key = self
            .name
            .bytes()
            .chain(password.iter().copied())
            .fold(0x811C_9DC5_u32, |sum, byte| (sum ^ u32::from(byte)).wrapping_mul(0x0100_0193));
        self.protection = Protection {
            by_user: true,
            by_editor: true,
            password: StoredPassword::new(&password, key.to_le_bytes()),
            is_visible: false,
            ..Protection::default()
        };
    }

    pub fn unlock(&mut self) {
        self.protection = Protection::default();
    }

    /// Whether a password opens the project.
    pub fn is_password(&self, password: &str) -> bool {
        self.protection.password.fits(&self.code_page.encode(password))
    }

    /// What `#If` knows: the constants of the system and those of the project.
    pub fn parse_options(&self) -> ParseOptions {
        let mut options = ParseOptions::default();
        if self.kind != ProjectKind::Macros {
            options.constants.retain(|(name, _)| !matches!(&**name, "VBA7" | "Win64"));
        }
        for part in self.constants.split(':') {
            let Some((name, value)) = part.split_once('=') else { continue };
            let Ok(expression) = parse_expression(value.trim()) else { continue };
            let (expression, sign) = match &expression.kind {
                ExpressionKind::Unary(UnaryOperator::Negate, inner) => (&**inner, -1.0),
                _ => (&expression, 1.0),
            };
            let value = match &expression.kind {
                ExpressionKind::Literal(Literal::Boolean(value)) => ConstantValue::Boolean(*value),
                ExpressionKind::Literal(Literal::Integer(value)) => ConstantValue::Number(sign * f64::from(*value)),
                ExpressionKind::Literal(Literal::Long(value)) => ConstantValue::Number(sign * f64::from(*value)),
                ExpressionKind::Literal(Literal::Double(value)) => ConstantValue::Number(sign * value),
                ExpressionKind::Literal(Literal::String(text)) => ConstantValue::Text(text.clone()),
                _ => continue,
            };
            options.constants.push((name.trim().into(), value));
        }
        options
    }

    /// The project for the compiler, with the libraries of its host beside the standard ones. The
    /// host still tells which objects the modules of documents and forms belong to.
    pub fn to_compiler(&self, libraries: &[Rc<Library>]) -> compiler::Project {
        let options = self.parse_options();
        let mut project = compiler::Project::new(&self.name);
        for library in libraries {
            project = project.with_library(library.clone());
        }
        project.modules = self.modules.iter().map(|module| Rc::new(module.to_compiler(&options))).collect();
        if !self.startup.is_empty() {
            project.start = Some(self.startup.as_str().into());
        }
        project
    }
}
