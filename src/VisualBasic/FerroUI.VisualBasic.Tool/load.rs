//! Projects from the files that a command names.

use ferroui_openxml::Package;
use ferroui_visualbasic_project::{project_of, ModuleKind, ProjectError, ProjectKind, ProjectModule, VisualBasicProject};
use std::path::{Path, PathBuf};

/// A project with the files that it came from.
pub(crate) struct Loaded {
    pub project: VisualBasicProject,
    /// The file of each module, and its text with the lines that the editor does not show.
    pub files: Vec<(String, String)>,
    /// Whether the project is a part of a document.
    pub is_document: bool,
}

/// A path as a project names it, in a folder. Names on other systems can have another case.
pub(crate) fn path_in(folder: &Path, path: &str) -> PathBuf {
    let direct = folder.join(path);
    if direct.exists() {
        return direct;
    }
    let mut found = folder.to_path_buf();
    for part in path.split('/') {
        let next = found.join(part);
        if next.exists() {
            found = next;
            continue;
        }
        let same = |entry: &std::fs::DirEntry| entry.file_name().to_string_lossy().eq_ignore_ascii_case(part);
        let entries = std::fs::read_dir(&found).into_iter().flatten().flatten();
        found = entries.into_iter().find(same).map_or(next, |entry| entry.path());
    }
    found
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))
}

fn ending_of(path: &str) -> String {
    Path::new(path).extension().map(|ending| ending.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// The ending of files with one module.
fn is_module(path: &str) -> bool {
    ["bas", "cls", "frm", "ctl", "pag", "dob", "dsr", "txt", "vba", "vb"].contains(&ending_of(path).as_str())
}

/// Reads a project: a `.vbp` file, modules, a document of Office, or `vbaProject.bin`.
pub(crate) fn load(paths: &[String]) -> Result<Loaded, String> {
    let Some(first) = paths.first() else { return Err("no file is named".to_owned()) };
    if is_module(first) {
        return load_modules(paths);
    }
    if let [_, other, ..] = paths {
        return Err(format!("{other}: only modules can be read together"));
    }
    let bytes = read(Path::new(first))?;
    let explain = |error: ProjectError| format!("{first}: {error}");
    if bytes.starts_with(b"PK") {
        let package = Package::open(bytes).map_err(|error| format!("{first}: {error}"))?;
        let project = project_of(&package).map_err(explain)?.ok_or_else(|| format!("{first}: the file has no macros"))?;
        return Ok(of_document(first, project));
    }
    match VisualBasicProject::from_binary(&bytes) {
        Ok(project) => return Ok(of_document(first, project)),
        Err(ProjectError::NotAProject) => {}
        Err(error) => return Err(explain(error)),
    }
    let folder = Path::new(first).parent().unwrap_or(Path::new("")).to_path_buf();
    let project = VisualBasicProject::open(&bytes, &mut |path| std::fs::read(path_in(&folder, path)).ok()).map_err(explain)?;
    let files = project.modules.iter().map(|module| {
        let path = path_in(&folder, module.file.as_deref().unwrap_or_default());
        let text = std::fs::read(&path).map(|bytes| project.code_page.decode(&bytes)).unwrap_or_default();
        (path.to_string_lossy().into_owned(), text)
    });
    Ok(Loaded { files: files.collect(), project, is_document: false })
}

fn of_document(path: &str, project: VisualBasicProject) -> Loaded {
    let files = project.modules.iter().map(|module| (format!("{path}:{}", module.name), module.code.clone()));
    Loaded { files: files.collect(), project, is_document: true }
}

fn load_modules(paths: &[String]) -> Result<Loaded, String> {
    let mut project = VisualBasicProject::new("Project1");
    project.kind = ProjectKind::Executable;
    let mut files = Vec::new();
    for path in paths {
        if !is_module(path) {
            return Err(format!("{path}: only modules can be read together"));
        }
        let bytes = read(Path::new(path))?;
        let folder = Path::new(path).parent().unwrap_or(Path::new("")).to_path_buf();
        let name = Path::new(path).file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        let (page, text) = match std::str::from_utf8(&bytes) {
            // Modules that others than the old editor wrote.
            Ok(text) => (ferroui_visualbasic_project::CodePage::for_text(text), text.trim_start_matches('\u{feff}').to_owned()),
            Err(_) => (project.code_page, project.code_page.decode(&bytes)),
        };
        let mut read = |path: &str| std::fs::read(path_in(&folder, path)).ok();
        let mut module =
            ProjectModule::from_file(&name, &page.encode(&text), page, &mut read).map_err(|error| format!("{path}: {error}"))?;
        if module.attribute("VB_Name").is_none() && module.name.is_empty() {
            module.name = project.free_name("Module");
        }
        if project.module(&module.name).is_some() {
            return Err(format!("{path}: there is a module {} already", module.name));
        }
        if project.modules.is_empty() || page != ferroui_visualbasic_project::CodePage::default() {
            project.code_page = page;
        }
        if module.kind == ModuleKind::Form && project.startup.is_empty() && files.is_empty() {
            project.startup.clone_from(&module.name);
        }
        project.modules.push(module);
        files.push((path.clone(), text));
    }
    Ok(Loaded { project, files, is_document: false })
}

impl Loaded {
    /// The place in the file of a place in the code of a module: the file, the line and the column.
    pub fn place(&self, module: usize, at: u32) -> (String, usize, usize) {
        let Some((file, text)) = self.files.get(module) else { return (String::new(), 0, 0) };
        let code = &self.project.modules[module].code;
        let (line, column) = ferroui_visualbasic_compiler::line_of(code, at);
        (file.clone(), line_in_file(text, code, line), column)
    }
}

/// The line of a file with a line of its code. A file has lines that the editor does not show, and
/// the others follow each other in the same order.
fn line_in_file(text: &str, code: &str, line: usize) -> usize {
    let hidden = text.lines().count().saturating_sub(code.lines().count());
    if hidden == 0 {
        return line;
    }
    let mut code = code.lines().take(line).peekable();
    let mut found = line;
    // The form before the code ends with the first attribute of the module.
    let start = text.lines().position(|line| line.starts_with("Attribute VB_")).unwrap_or(0);
    for (at, own) in text.lines().enumerate().skip(start) {
        let Some(next) = code.peek() else { break };
        if *next == own.trim_end_matches('\r') {
            code.next();
            found = at + 1;
        }
    }
    found
}
