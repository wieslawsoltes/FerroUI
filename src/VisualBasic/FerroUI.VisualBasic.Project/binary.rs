//! `vbaProject.bin` ([MS-OVBA]): a compound file with a list of the modules and a stream for each.

use crate::compress::{compress, decompress};
use crate::designer::DesignerNode;
use crate::model::{Designer, ProjectModule, Reference, ReferenceKind, VisualBasicProject};
use crate::{CodePage, ProjectError, Protection};
use ferroui_openxml_encryption::compound::{CompoundFile, CompoundWriter};
use ferroui_visualbasic_runtime::ModuleKind;
use ferroui_visualbasic_syntax::Literal;
use std::collections::BTreeMap;

const PROJECT: &str = "PROJECT";
const DIRECTORY: &str = "VBA/dir";
/// The stream with the properties of a form as text.
pub(crate) const FRAME: &str = "\u{3}VBFrame";
/// The designer of the forms of Office.
const FORMS_PACKAGE: &str = "{AC9F2F90-E877-11CE-9F68-00AA00574A4F}";
const NO_ID: &str = "{00000000-0000-0000-0000-000000000000}";

/// The numbers of the records of the directory.
mod record {
    pub const SYSTEM: u16 = 0x01;
    pub const LOCALE: u16 = 0x02;
    pub const CODE_PAGE: u16 = 0x03;
    pub const NAME: u16 = 0x04;
    pub const DESCRIPTION: u16 = 0x05;
    pub const HELP_FILE: u16 = 0x06;
    pub const HELP_CONTEXT: u16 = 0x07;
    pub const FLAGS: u16 = 0x08;
    pub const VERSION: u16 = 0x09;
    pub const CONSTANTS: u16 = 0x0C;
    pub const LIBRARY: u16 = 0x0D;
    pub const PROJECT: u16 = 0x0E;
    pub const MODULES: u16 = 0x0F;
    pub const END: u16 = 0x10;
    pub const COOKIE: u16 = 0x13;
    pub const INVOKE_LOCALE: u16 = 0x14;
    pub const REFERENCE: u16 = 0x16;
    pub const MODULE: u16 = 0x19;
    pub const STREAM: u16 = 0x1A;
    pub const MODULE_DESCRIPTION: u16 = 0x1C;
    pub const MODULE_HELP: u16 = 0x1E;
    pub const PROCEDURES: u16 = 0x21;
    pub const OBJECT: u16 = 0x22;
    pub const READ_ONLY: u16 = 0x25;
    pub const PRIVATE: u16 = 0x28;
    pub const MODULE_END: u16 = 0x2B;
    pub const MODULE_COOKIE: u16 = 0x2C;
    pub const CONTROL: u16 = 0x2F;
    pub const EXTENDED: u16 = 0x30;
    pub const OFFSET: u16 = 0x31;
    pub const STREAM_UNICODE: u16 = 0x32;
    pub const ORIGINAL: u16 = 0x33;
    pub const CONSTANTS_UNICODE: u16 = 0x3C;
    pub const HELP_FILE_TWO: u16 = 0x3D;
    pub const REFERENCE_UNICODE: u16 = 0x3E;
    pub const DESCRIPTION_UNICODE: u16 = 0x40;
    pub const MODULE_UNICODE: u16 = 0x47;
    pub const MODULE_DESCRIPTION_UNICODE: u16 = 0x48;
}

struct Records<'a> {
    bytes: &'a [u8],
}

fn take<'a>(bytes: &mut &'a [u8], count: usize) -> Option<&'a [u8]> {
    let (taken, rest) = bytes.split_at_checked(count)?;
    *bytes = rest;
    Some(taken)
}

fn number(bytes: &mut &[u8]) -> Option<u32> {
    take(bytes, 4)?.try_into().ok().map(u32::from_le_bytes)
}

/// Bytes with their count before them.
fn counted<'a>(bytes: &mut &'a [u8]) -> Option<&'a [u8]> {
    let count = number(bytes)? as usize;
    take(bytes, count)
}

impl<'a> Iterator for Records<'a> {
    type Item = (u16, &'a [u8]);

    fn next(&mut self) -> Option<Self::Item> {
        let id = u16::from_le_bytes(take(&mut self.bytes, 2)?.try_into().ok()?);
        let content = counted(&mut self.bytes)?;
        if id == record::VERSION {
            // Its size does not count the last two bytes.
            let _ = take(&mut self.bytes, 2);
        }
        Some((id, content))
    }
}

fn whole(content: &[u8]) -> u32 {
    let mut bytes = [0; 4];
    for (to, from) in bytes.iter_mut().zip(content) {
        *to = *from;
    }
    u32::from_le_bytes(bytes)
}

fn unicode(content: &[u8]) -> String {
    let units: Vec<u16> = content.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect();
    String::from_utf16_lossy(&units)
}

/// What the directory says of a module.
#[derive(Default)]
struct Entry {
    name: String,
    stream: String,
    description: String,
    offset: usize,
    help_context: u32,
    is_object: bool,
    is_read_only: bool,
    is_private: bool,
}

/// A reference to a library of controls comes in several records.
#[derive(Default)]
struct Control {
    original: Option<String>,
    twiddled: String,
    extended_name: Option<String>,
}

fn read_directory(bytes: &[u8], project: &mut VisualBasicProject) -> Option<Vec<Entry>> {
    // The code page is not the first record, but names need it.
    let page = Records { bytes }.find(|(id, _)| *id == record::CODE_PAGE);
    project.code_page = page.map_or_else(CodePage::default, |(_, content)| CodePage(whole(content) as u16));
    let text = |content: &[u8]| project.code_page.decode(content);
    let (mut entries, mut name) = (Vec::<Entry>::new(), None);
    let (mut control, mut is_extended) = (Control::default(), false);
    let mut versions = Vec::new();
    let mut references = Vec::new();
    let mut at = 0;
    let mut records = Records { bytes };
    loop {
        let before = records.bytes.len();
        let Some((id, mut content)) = records.next() else { break };
        if id == record::VERSION {
            let major = whole(content);
            let minor = bytes.get(at + 10..at + 12).map_or(0, |minor| u16::from_le_bytes([minor[0], minor[1]]));
            versions.push((major, minor));
        }
        at += before - records.bytes.len();
        let entry = entries.last_mut();
        match id {
            record::SYSTEM => project.system = whole(content),
            record::LOCALE => project.locale = whole(content),
            record::NAME => project.name = text(content),
            record::DESCRIPTION => project.description = text(content),
            record::DESCRIPTION_UNICODE => project.description = unicode(content),
            record::HELP_FILE => project.help_file = text(content),
            record::HELP_CONTEXT => project.help_context = whole(content),
            record::CONSTANTS => project.constants = text(content),
            record::CONSTANTS_UNICODE => project.constants = unicode(content),

            record::REFERENCE if is_extended => control.extended_name = Some(text(content)),
            record::REFERENCE => name = Some(text(content)),
            record::REFERENCE_UNICODE if is_extended => control.extended_name = Some(unicode(content)),
            record::REFERENCE_UNICODE => name = Some(unicode(content)),
            record::LIBRARY => {
                let kind = ReferenceKind::Library(text(counted(&mut content)?));
                references.push(Reference { name: name.take().unwrap_or_default(), kind });
            }
            record::PROJECT => {
                let absolute = text(counted(&mut content)?);
                let relative = text(counted(&mut content)?);
                let version = (number(&mut content)?, whole(content) as u16);
                let kind = ReferenceKind::Project { absolute, relative, version };
                references.push(Reference { name: name.take().unwrap_or_default(), kind });
            }
            record::ORIGINAL => control.original = Some(text(content)),
            record::CONTROL => {
                control.twiddled = text(counted(&mut content)?);
                is_extended = true;
            }
            record::EXTENDED => {
                let extended = text(counted(&mut content)?);
                let _ = take(&mut content, 6)?;
                let library = take(&mut content, 16)?.try_into().ok()?;
                let cookie = number(&mut content)?;
                let Control { original, twiddled, extended_name } = std::mem::take(&mut control);
                let kind = ReferenceKind::Control { original, twiddled, extended_name, extended, library, cookie };
                references.push(Reference { name: name.take().unwrap_or_default(), kind });
                is_extended = false;
            }

            record::MODULE => {
                let name = text(content);
                entries.push(Entry { stream: name.clone(), name, ..Entry::default() });
            }
            _ => {
                let Some(entry) = entry else { continue };
                match id {
                    record::MODULE_UNICODE => entry.name = unicode(content),
                    record::STREAM => entry.stream = text(content),
                    record::STREAM_UNICODE => entry.stream = unicode(content),
                    record::MODULE_DESCRIPTION => entry.description = text(content),
                    record::MODULE_DESCRIPTION_UNICODE => entry.description = unicode(content),
                    record::OFFSET => entry.offset = whole(content) as usize,
                    record::MODULE_HELP => entry.help_context = whole(content),
                    record::OBJECT => entry.is_object = true,
                    record::READ_ONLY => entry.is_read_only = true,
                    record::PRIVATE => entry.is_private = true,
                    _ => {}
                }
            }
        }
    }
    project.version = versions.first().copied().unwrap_or((1, 0));
    project.references = references;
    Some(entries)
}

/// The lines of the stream `PROJECT`.
#[derive(Default)]
struct Lines {
    values: BTreeMap<String, String>,
    kinds: BTreeMap<String, ModuleKind>,
    windows: BTreeMap<String, String>,
}

fn read_lines(text: &str) -> Lines {
    let (mut lines, mut section) = (Lines::default(), String::new());
    for line in text.lines() {
        if line.starts_with('[') {
            section = line.to_ascii_lowercase();
            continue;
        }
        let Some((name, value)) = line.split_once('=') else { continue };
        if section == "[workspace]" {
            lines.windows.insert(name.to_lowercase(), value.to_owned());
        } else if section.is_empty() {
            let kind = match name {
                "Document" => ModuleKind::Document,
                "Module" => ModuleKind::Standard,
                "Class" => ModuleKind::Class,
                "BaseClass" => ModuleKind::Form,
                _ => {
                    lines.values.insert(name.to_ascii_lowercase(), value.trim_matches('"').to_owned());
                    continue;
                }
            };
            let module = value.split('/').next().unwrap_or(value);
            lines.kinds.insert(module.to_lowercase(), kind);
        }
    }
    lines
}

/// The streams in a folder of a compound file, by their paths in it.
fn streams_in(file: &CompoundFile<'_>, folder: &str) -> Vec<(String, Vec<u8>)> {
    let paths: Vec<&str> = file.streams().map(|(path, _)| path).collect();
    let inside = paths.into_iter().filter_map(|path| {
        let (own, rest) = path.split_at_checked(folder.len())?;
        (own.to_lowercase() == folder.to_lowercase()).then_some((path, rest))
    });
    inside.filter_map(|(path, rest)| Some((rest.to_owned(), file.stream(path).ok()?))).collect()
}

impl VisualBasicProject {
    /// Reads `vbaProject.bin`. The project can also be in a folder of a compound file, as in
    /// documents before Office 2007.
    pub fn from_binary(bytes: &[u8]) -> Result<Self, ProjectError> {
        let file = CompoundFile::open(bytes).map_err(|_| ProjectError::NotAProject)?;
        let folder = file.streams().find_map(|(path, _)| {
            let start = path.len().checked_sub(DIRECTORY.len())?;
            let is_directory = path.get(start..)?.eq_ignore_ascii_case(DIRECTORY);
            path.get(..start).filter(|folder| is_directory && (folder.is_empty() || folder.ends_with('/')))
        });
        let folder = folder.ok_or(ProjectError::NotAProject)?;
        let stream =
            |path: &str| file.stream(&format!("{folder}{path}")).map_err(|_| ProjectError::Damaged("one of its streams"));
        let mut project = Self::new("VBAProject");
        let directory = decompress(&stream(DIRECTORY)?)?;
        let entries = read_directory(&directory, &mut project).ok_or(ProjectError::Damaged("the list of its modules"))?;
        let text = stream(PROJECT).map(|text| project.code_page.decode(&text)).unwrap_or_default();
        let lines = read_lines(&text);
        let value = |name: &str| lines.values.get(name).map_or("", String::as_str);
        project.id = value("id").to_owned();
        project.protection = Protection::from_texts(value("cmg"), value("dpb"), value("gc"));
        for entry in entries {
            let content = stream(&format!("VBA/{}", entry.stream))?;
            let source = decompress(content.get(entry.offset..).unwrap_or_default())?;
            let mut module = ProjectModule::standard(&entry.name, "");
            module.set_source(&project.code_page.decode(&source));
            module.name = entry.name;
            let folded = module.name.to_lowercase();
            let is_form = file.has(&format!("{folder}{}/{FRAME}", entry.stream));
            let kind = lines.kinds.get(&folded).copied().filter(|kind| (*kind != ModuleKind::Standard) == entry.is_object);
            module.kind = kind.unwrap_or_else(|| match module.attribute("VB_Base") {
                _ if !entry.is_object => ModuleKind::Standard,
                _ if is_form => ModuleKind::Form,
                Some(Literal::String(base)) if base.starts_with("0{000") || base.starts_with('1') => ModuleKind::Document,
                _ => ModuleKind::Class,
            });
            if is_form {
                let mut streams = streams_in(&file, &format!("{folder}{}/", entry.stream));
                let frame = streams.iter().position(|(path, _)| path.eq_ignore_ascii_case(FRAME));
                let frame = frame.map(|at| streams.remove(at).1).unwrap_or_default();
                let (root, _) = DesignerNode::parse(&project.code_page.decode(&frame));
                module.designer = Some(Designer { root: root.unwrap_or_default(), streams, ..Designer::default() });
            }
            module.description = entry.description;
            module.help_context = entry.help_context;
            (module.is_read_only, module.is_private) = (entry.is_read_only, entry.is_private);
            module.window = lines.windows.get(&folded).cloned().unwrap_or_default();
            project.modules.push(module);
        }
        // The licenses of controls.
        project.streams = stream("PROJECTlk").ok().map(|content| ("PROJECTlk".to_owned(), content)).into_iter().collect();
        Ok(project)
    }

    /// Writes `vbaProject.bin`. What other programs keep in it to begin faster is not there: they
    /// make it again from the sources.
    pub fn to_binary(&self) -> Result<Vec<u8>, ProjectError> {
        let mut file = CompoundWriter::new();
        let has_hash = matches!(self.protection.password, crate::StoredPassword::Hash { .. });
        let id = if has_hash || self.id.is_empty() { NO_ID } else { &self.id };
        file.add(PROJECT, self.code_page.encode(&self.lines(id)));
        file.add("PROJECTwm", self.names());
        for (path, content) in &self.streams {
            file.add(path, content.clone());
        }
        file.add(DIRECTORY, compress(&self.directory()));
        file.add("VBA/_VBA_PROJECT", vec![0xCC, 0x61, 0xFF, 0xFF, 0, 0, 0]);
        for module in &self.modules {
            let source = module.source().replace('\n', "\r\n");
            file.add(&format!("VBA/{}", module.name), compress(&self.code_page.encode(&source)));
            if let Some(designer) = &module.designer {
                let mut root = designer.root.clone();
                root.name.clone_from(&module.name);
                let frame = format!("VERSION 5.00\r\n{}", root.to_text());
                file.add(&format!("{}/{FRAME}", module.name), self.code_page.encode(&frame));
                for (path, content) in &designer.streams {
                    file.add(&format!("{}/{path}", module.name), content.clone());
                }
            }
        }
        file.finish().map_err(|_| ProjectError::TooLarge)
    }

    /// The text of the stream `PROJECT`.
    fn lines(&self, id: &str) -> String {
        let quoted = |text: &str| format!("\"{}\"", text.replace('"', "\"\""));
        let mut lines = vec![format!("ID=\"{id}\"")];
        for module in &self.modules {
            let name = &module.name;
            match module.kind {
                ModuleKind::Document => lines.push(format!("Document={name}/&H00000000")),
                ModuleKind::Standard => lines.push(format!("Module={name}")),
                ModuleKind::Class => lines.push(format!("Class={name}")),
                ModuleKind::Form => {
                    lines.push(format!("Package={FORMS_PACKAGE}"));
                    lines.push(format!("BaseClass={name}"));
                }
            }
        }
        if !self.help_file.is_empty() {
            lines.push(format!("HelpFile={}", quoted(&self.help_file)));
        }
        lines.push(format!("Name={}", quoted(&self.name)));
        lines.push(format!("HelpContextID=\"{}\"", self.help_context));
        if !self.description.is_empty() {
            lines.push(format!("Description={}", quoted(&self.description)));
        }
        lines.push("VersionCompatible32=\"393222000\"".to_owned());
        let [state, password, visible] = self.protection.to_texts(id);
        lines.push(format!("CMG=\"{state}\"\r\nDPB=\"{password}\"\r\nGC=\"{visible}\"\r\n"));
        lines.push("[Host Extender Info]".to_owned());
        lines.push("&H00000001={3832D640-CF90-11CF-8E43-00A0C911005A};VBE;&H00000000\r\n".to_owned());
        lines.push("[Workspace]".to_owned());
        for module in &self.modules {
            let none = if module.kind == ModuleKind::Form { "0, 0, 0, 0, C, 0, 0, 0, 0, C" } else { "0, 0, 0, 0, C" };
            let window = if module.window.is_empty() { none } else { &module.window };
            lines.push(format!("{}={window}", module.name));
        }
        lines.push(String::new());
        lines.join("\r\n")
    }

    /// The stream `PROJECTwm`: the names of the modules in both encodings.
    fn names(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        for module in &self.modules {
            bytes.extend(self.code_page.encode(&module.name));
            bytes.push(0);
            bytes.extend(module.name.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
        }
        bytes.extend([0, 0]);
        bytes
    }

    fn directory(&self) -> Vec<u8> {
        let mut records = Writer { bytes: Vec::new(), page: self.code_page };
        records.number(record::SYSTEM, self.system);
        records.number(record::LOCALE, self.locale);
        records.number(record::INVOKE_LOCALE, self.locale);
        records.short(record::CODE_PAGE, self.code_page.0);
        records.text(record::NAME, &self.name);
        records.texts(record::DESCRIPTION, record::DESCRIPTION_UNICODE, &self.description);
        records.text(record::HELP_FILE, &self.help_file);
        records.text(record::HELP_FILE_TWO, &self.help_file);
        records.number(record::HELP_CONTEXT, self.help_context);
        records.number(record::FLAGS, 0);
        records.number(record::VERSION, self.version.0);
        records.bytes.extend(self.version.1.to_le_bytes());
        records.texts(record::CONSTANTS, record::CONSTANTS_UNICODE, &self.constants);
        self.references.iter().for_each(|reference| records.reference(reference));
        records.short(record::MODULES, self.modules.len() as u16);
        records.short(record::COOKIE, 0xFFFF);
        for module in &self.modules {
            records.texts(record::MODULE, record::MODULE_UNICODE, &module.name);
            records.texts(record::STREAM, record::STREAM_UNICODE, &module.name);
            records.texts(record::MODULE_DESCRIPTION, record::MODULE_DESCRIPTION_UNICODE, &module.description);
            records.number(record::OFFSET, 0);
            records.number(record::MODULE_HELP, module.help_context);
            records.short(record::MODULE_COOKIE, 0xFFFF);
            let kind = if module.kind == ModuleKind::Standard { record::PROCEDURES } else { record::OBJECT };
            records.add(kind, &[]);
            if module.is_read_only {
                records.add(record::READ_ONLY, &[]);
            }
            if module.is_private {
                records.add(record::PRIVATE, &[]);
            }
            records.add(record::MODULE_END, &[]);
        }
        records.add(record::END, &[]);
        records.bytes
    }
}

struct Writer {
    bytes: Vec<u8>,
    page: CodePage,
}

/// Bytes with their count before them.
fn with_count(content: &[u8]) -> Vec<u8> {
    let count = (content.len() as u32).to_le_bytes();
    count.iter().chain(content).copied().collect()
}

impl Writer {
    fn add(&mut self, id: u16, content: &[u8]) {
        self.bytes.extend(id.to_le_bytes());
        self.bytes.extend(with_count(content));
    }

    fn number(&mut self, id: u16, value: u32) {
        self.add(id, &value.to_le_bytes());
    }

    fn short(&mut self, id: u16, value: u16) {
        self.add(id, &value.to_le_bytes());
    }

    fn text(&mut self, id: u16, text: &str) {
        self.add(id, &self.page.encode(text));
    }

    /// A text in the code page of the project, and again in UTF-16.
    fn texts(&mut self, id: u16, unicode: u16, text: &str) {
        self.text(id, text);
        self.add(unicode, &text.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>());
    }

    fn reference(&mut self, reference: &Reference) {
        self.texts(record::REFERENCE, record::REFERENCE_UNICODE, &reference.name);
        let text = |text: &str| with_count(&self.page.encode(text));
        match &reference.kind {
            ReferenceKind::Library(library) => {
                let content = [text(library), vec![0; 6]].concat();
                self.add(record::LIBRARY, &content);
            }
            ReferenceKind::Project { absolute, relative, version } => {
                let version = [&version.0.to_le_bytes()[..], &version.1.to_le_bytes()].concat();
                let content = [text(absolute), text(relative), version].concat();
                self.add(record::PROJECT, &content);
            }
            ReferenceKind::Control { original, twiddled, extended_name, extended, library, cookie } => {
                let twiddled = [text(twiddled), vec![0; 6]].concat();
                let extended = [text(extended), vec![0; 6], library.to_vec(), cookie.to_le_bytes().to_vec()].concat();
                if let Some(original) = original {
                    self.text(record::ORIGINAL, original);
                }
                self.add(record::CONTROL, &twiddled);
                if let Some(name) = extended_name {
                    self.texts(record::REFERENCE, record::REFERENCE_UNICODE, name);
                }
                self.add(record::EXTENDED, &extended);
            }
        }
    }
}
