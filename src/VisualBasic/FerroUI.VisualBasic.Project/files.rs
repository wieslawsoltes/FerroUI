//! The files of Visual Basic 6: a project (`.vbp`) with a file for each module. The editor of Office
//! exports modules to the same kinds of files.

use crate::designer::{read_head, write_properties, ObjectReference, Property, PropertyValue};
use crate::model::{Designer, ProjectKind, ProjectModule, Reference, ReferenceKind, VisualBasicProject};
use crate::{CodePage, ProjectError};
use ferroui_openxml_encryption::compound::{CompoundFile, CompoundWriter};
use ferroui_visualbasic_runtime::ModuleKind;
use ferroui_visualbasic_syntax::Literal;

/// The property of an exported form of Office with all of its controls.
const BLOB: &str = "OleObjectBlob";

/// A path with slashes, as a `.vbp` file has backslashes.
fn clean(path: &str) -> String {
    path.trim().trim_matches('"').replace('\\', "/")
}

/// The file with the pictures of a form, next to the form.
fn resource_path(path: &str) -> String {
    let (start, end) = path.rsplit_once('.').unwrap_or((path, "frm"));
    let end = match end.to_ascii_lowercase().as_str() {
        "ctl" => "ctx",
        "pag" => "pgx",
        "dob" => "dox",
        "dsr" => "dsx",
        _ => "frx",
    };
    format!("{start}.{end}")
}

/// The name of a file without its folders and its ending.
fn stem(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.rsplit_once('.').map_or(name, |(name, _)| name)
}

impl ProjectModule {
    /// Reads a `.bas`, `.cls`, `.frm` or `.ctl` file. `read` gives the file with its pictures, by its
    /// path.
    pub fn from_file(
        path: &str,
        bytes: &[u8],
        page: CodePage,
        read: &mut dyn FnMut(&str) -> Option<Vec<u8>>,
    ) -> Result<Self, ProjectError> {
        let path = clean(path);
        let ending = path.rsplit_once('.').map(|(_, ending)| ending.to_ascii_lowercase()).unwrap_or_default();
        let text = page.decode(bytes);
        let head = read_head(&text);
        let kind = match ending.as_str() {
            "cls" => ModuleKind::Class,
            "frm" | "ctl" | "pag" | "dob" | "dsr" => ModuleKind::Form,
            _ if head.root.as_ref().is_some_and(|root| !root.class.is_empty()) => ModuleKind::Form,
            _ if head.root.is_some() => ModuleKind::Class,
            _ => ModuleKind::Standard,
        };
        let mut module = Self::new(stem(&path), kind, "");
        module.set_source(&text[head.end..]);
        module.file = Some(path.clone());
        match head.root {
            Some(root) if kind == ModuleKind::Form => {
                let resources = read(&resource_path(&path)).unwrap_or_default();
                let mut designer = Designer { root, objects: head.objects, streams: Vec::new(), resources };
                if designer.root.property(BLOB).is_some() {
                    designer.streams = streams_of(&designer.resources).ok_or(ProjectError::Damaged("the controls of a form"))?;
                    designer.root.set(BLOB, None);
                    designer.resources.clear();
                }
                module.designer = Some(designer);
            }
            Some(root) => module.settings = root.properties,
            None => {}
        }
        // The modules of the documents of Office name what they belong to.
        let is_document = |base: &Literal| matches!(base, Literal::String(base) if base.starts_with("0{000"));
        if kind == ModuleKind::Class && module.attribute("VB_Base").is_some_and(is_document) {
            module.kind = ModuleKind::Document;
        }
        Ok(module)
    }

    /// The ending of the name of its file.
    pub fn ending(&self) -> &'static str {
        match self.kind {
            ModuleKind::Standard => "bas",
            ModuleKind::Class | ModuleKind::Document => "cls",
            ModuleKind::Form => match self.designer.as_ref().map(|designer| designer.root.class.as_str()) {
                Some("VB.UserControl") => "ctl",
                Some("VB.PropertyPage") => "pag",
                Some("VB.UserDocument") => "dob",
                _ => "frm",
            },
        }
    }

    /// The module as a file, and the file with the pictures of a form. `name` is the name of the file
    /// without its ending.
    pub fn to_file(&self, name: &str, page: CodePage) -> (Vec<u8>, Option<Vec<u8>>) {
        let mut text = String::new();
        let mut resources = None;
        match &self.designer {
            Some(designer) => {
                text.push_str("VERSION 5.00\r\n");
                for object in &designer.objects {
                    text.push_str(&format!("Object = \"{}\"; \"{}\"\r\n", object.library, object.file));
                }
                let mut root = designer.root.clone();
                root.name.clone_from(&self.name);
                resources = (!designer.resources.is_empty()).then(|| designer.resources.clone());
                if !designer.streams.is_empty() {
                    resources = blob_of(&designer.streams);
                    let file = resource_path(&format!("{name}.{}", self.ending()));
                    root.properties.push(Property {
                        name: BLOB.to_owned(),
                        value: PropertyValue::Resource { file, place: 0, is_text: false },
                        note: None,
                    });
                }
                text.push_str(&root.to_text());
            }
            None if self.kind != ModuleKind::Standard => {
                text.push_str("VERSION 1.0 CLASS\r\nBEGIN\r\n");
                let usual = [Property::new("MultiUse", PropertyValue::Boolean(true))];
                let settings = if self.settings.is_empty() { &usual[..] } else { &self.settings };
                write_properties(settings, &mut text, 1);
                text.push_str("END\r\n");
            }
            None => {}
        }
        text.push_str(&self.source().replace('\n', "\r\n"));
        (page.encode(&text), resources)
    }
}

/// The streams of a form of Office in a `.frx` file: a compound file is behind a short head.
fn streams_of(bytes: &[u8]) -> Option<Vec<(String, Vec<u8>)>> {
    let start = bytes.windows(8).position(CompoundFile::is_compound)?;
    let file = CompoundFile::open(&bytes[start..]).ok()?;
    let paths: Vec<String> = file.streams().map(|(path, _)| path.to_owned()).collect();
    paths.into_iter().map(|path| file.stream(&path).ok().map(|content| (path, content))).collect()
}

fn blob_of(streams: &[(String, Vec<u8>)]) -> Option<Vec<u8>> {
    let mut file = CompoundWriter::new();
    for (path, content) in streams {
        file.add(path, content.clone());
    }
    let file = file.finish().ok()?;
    let mut bytes = (file.len() as u32).to_le_bytes().to_vec();
    bytes.resize(24, 0);
    bytes.extend(file);
    Some(bytes)
}

/// The names of the lines with a module, and of those that name the file only.
fn module_kind(name: &str) -> Option<bool> {
    match name {
        "Module" | "Class" => Some(true),
        "Form" | "UserControl" | "PropertyPage" | "UserDocument" | "Designer" => Some(false),
        _ => None,
    }
}

impl VisualBasicProject {
    /// Reads a `.vbp` file. `read` gives the files of the project by their paths, which have slashes
    /// and begin at the folder of the project.
    pub fn open(bytes: &[u8], read: &mut dyn FnMut(&str) -> Option<Vec<u8>>) -> Result<Self, ProjectError> {
        let mut project = Self::new("Project1");
        let page = match std::str::from_utf8(bytes) {
            Ok(text) if !text.is_ascii() => CodePage(65001),
            _ => CodePage::default(),
        };
        (project.code_page, project.kind, project.system) = (page, ProjectKind::Executable, 1);
        let text = page.decode(bytes);
        let mut has_kind = false;
        for line in text.trim_start_matches('\u{FEFF}').lines() {
            let Some((name, value)) = line.split_once('=') else {
                // `[MS Transaction Server]` begins a part whose lines stay as they are.
                if line.starts_with('[') {
                    project.settings.push((line.to_owned(), String::new()));
                }
                continue;
            };
            let text = || value.trim().trim_matches('"').to_owned();
            if let Some(has_name) = module_kind(name) {
                let (module, path) = value.split_once(';').filter(|_| has_name).unwrap_or(("", value));
                let path = clean(path);
                let content = read(&path).ok_or_else(|| ProjectError::Missing(path.clone()))?;
                let mut own = ProjectModule::from_file(&path, &content, page, read)?;
                // A file without attributes has the name that the project gives it.
                if own.attribute("VB_Name").is_none() && !module.trim().is_empty() {
                    module.trim().clone_into(&mut own.name);
                }
                own.kind = if name == "Module" { ModuleKind::Standard } else { own.kind };
                project.modules.push(own);
                continue;
            }
            match name {
                "Type" => {
                    has_kind = true;
                    project.kind = match value.trim() {
                        "OleDll" => ProjectKind::Library,
                        "OleExe" => ProjectKind::Server,
                        "Control" => ProjectKind::Controls,
                        _ => ProjectKind::Executable,
                    };
                }
                "Reference" => {
                    let parts: Vec<&str> = value.split('#').collect();
                    let description = parts.get(4).or(parts.last()).copied().unwrap_or_default().to_owned();
                    let kind = if value.starts_with("*\\G") {
                        ReferenceKind::Library(value.to_owned())
                    } else {
                        ReferenceKind::Project { absolute: value.to_owned(), relative: value.to_owned(), version: (0, 0) }
                    };
                    project.references.push(Reference { name: description, kind });
                }
                "Object" => project.objects.extend(ObjectReference::parse(value)),
                "Name" => project.name = text(),
                "Startup" => project.startup = text(),
                "Description" => project.description = text(),
                "HelpFile" => project.help_file = text(),
                "HelpContextID" => project.help_context = text().parse().unwrap_or(0),
                "CondComp" => project.constants = text(),
                "MajorVer" => project.version.0 = text().parse().unwrap_or(1),
                "MinorVer" => project.version.1 = text().parse().unwrap_or(0),
                _ => project.settings.push((name.to_owned(), value.to_owned())),
            }
        }
        if !has_kind && project.modules.is_empty() {
            return Err(ProjectError::NotAProject);
        }
        Ok(project)
    }

    /// The files of the project: first the `.vbp` file with this name, then its modules.
    pub fn to_files(&self, name: &str) -> Vec<(String, Vec<u8>)> {
        let kind = match self.kind {
            ProjectKind::Macros | ProjectKind::Executable => "Exe",
            ProjectKind::Library => "OleDll",
            ProjectKind::Server => "OleExe",
            ProjectKind::Controls => "Control",
        };
        let mut lines = vec![format!("Type={kind}")];
        for reference in &self.references {
            lines.push(match &reference.kind {
                ReferenceKind::Library(text) => format!("Reference={text}"),
                ReferenceKind::Project { relative, .. } => format!("Reference={relative}"),
                ReferenceKind::Control { original, twiddled, .. } => {
                    format!("Reference={}", original.as_ref().unwrap_or(twiddled))
                }
            });
        }
        lines.extend(self.objects.iter().map(|object| format!("Object={}; {}", object.library, object.file)));
        let mut files = Vec::new();
        for module in &self.modules {
            let path = module.file.clone().unwrap_or_else(|| format!("{}.{}", module.name, module.ending()));
            let own = path.replace('/', "\\");
            lines.push(match (module.kind, module.ending()) {
                (ModuleKind::Standard, _) => format!("Module={}; {own}", module.name),
                (ModuleKind::Class | ModuleKind::Document, _) => format!("Class={}; {own}", module.name),
                (_, "ctl") => format!("UserControl={own}"),
                (_, "pag") => format!("PropertyPage={own}"),
                (_, "dob") => format!("UserDocument={own}"),
                _ => format!("Form={own}"),
            });
            let (content, resources) = module.to_file(stem(&path), self.code_page);
            files.extend(resources.map(|resources| (resource_path(&path), resources)));
            files.push((path, content));
        }
        let (parts, settings): (Vec<_>, Vec<_>) = {
            let at = self.settings.iter().position(|(name, _)| name.starts_with('[')).unwrap_or(self.settings.len());
            (self.settings[at..].iter().collect(), self.settings[..at].iter().collect())
        };
        let startup = if self.startup.is_empty() { "Sub Main" } else { &self.startup };
        lines.push(format!("Startup=\"{startup}\""));
        lines.push(format!("Name=\"{}\"", self.name));
        lines.push(format!("HelpFile=\"{}\"", self.help_file));
        lines.push(format!("HelpContextID=\"{}\"", self.help_context));
        if !self.description.is_empty() {
            lines.push(format!("Description=\"{}\"", self.description));
        }
        if !self.constants.is_empty() {
            lines.push(format!("CondComp=\"{}\"", self.constants));
        }
        lines.push(format!("MajorVer={}\r\nMinorVer={}", self.version.0, self.version.1));
        for (name, value) in settings.iter().chain(&parts) {
            lines.push(if name.starts_with('[') { format!("\r\n{name}") } else { format!("{name}={value}") });
        }
        lines.push(String::new());
        files.insert(0, (format!("{name}.vbp"), self.code_page.encode(&lines.join("\r\n"))));
        files
    }

    /// The caption of a form, for lists of the editor.
    pub fn caption_of(module: &ProjectModule) -> Option<&str> {
        match module.designer.as_ref()?.root.property("Caption") {
            Some(PropertyValue::Text(text)) => Some(text),
            _ => None,
        }
    }

    /// The names of the macros that a key runs, with the key: `m` for Ctrl+m and `M` for Ctrl+Shift+M.
    pub fn shortcuts(&self) -> Vec<(String, char)> {
        let mut list = Vec::new();
        for module in self.modules.iter().filter(|module| module.kind == ModuleKind::Standard) {
            for attribute in &module.attributes {
                let (Some(of), Some(Literal::String(text))) = (&attribute.of, attribute.values.first()) else { continue };
                if !attribute.name.eq_ignore_ascii_case("VB_ProcData.VB_Invoke_Func") {
                    continue;
                }
                let key = text.split("\\n").next().and_then(|key| key.chars().next());
                list.extend(key.filter(|key| !key.is_whitespace()).map(|key| (format!("{}.{of}", module.name), key)));
            }
        }
        list
    }
}
