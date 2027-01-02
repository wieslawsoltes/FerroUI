//! The commands of `ferroui-vb`.

use crate::load::{load, Loaded};
use crate::program::{console_library, start, Failure, Start};
use crate::Terminal;
use ferroui_openxml::Package;
use ferroui_visualbasic_compiler::{compile, macros_of, Compilation};
use ferroui_visualbasic_project::{project_of, set_project, Executable, ModuleKind, VisualBasicProject};
use ferroui_visualbasic_syntax::{arrange_line, ProcedureKind};
use std::path::{Path, PathBuf};
use std::rc::Rc;

const HELP: &str = "ferroui-vb, the command line compiler of Visual Basic for FerroUI

    ferroui-vb check FILES                       compile, and tell every mistake
    ferroui-vb run FILES [--start NAME] [-- …]   run a program, with the arguments behind --
    ferroui-vb build FILES [-o OUTPUT]           make an executable
    ferroui-vb list FILES                        show the modules, procedures and references
    ferroui-vb extract FILE [FOLDER]             write the modules as files
    ferroui-vb pack FILES -o OUTPUT [--into DOCUMENT]
                                                 put modules into a document of Office, or into
                                                 a vbaProject.bin
    ferroui-vb format FILES [--check]            write the lines as the editor of Office does

FILES are a project (.vbp), modules (.bas .cls .frm), a document of Office with macros
(.xlsm .docm .pptm .xls .doc), or a vbaProject.bin.

    -D CONSTANTS    the conditional constants, such as \"DEMO = -1 : LEVEL = 2\"
    --runtime FILE  the program that an executable is made of, for another system";

/// What the command line has.
#[derive(Default)]
struct Options {
    files: Vec<String>,
    output: Option<String>,
    into: Option<String>,
    start: Option<String>,
    runtime: Option<String>,
    constants: Option<String>,
    is_check: bool,
    /// What is behind `--`.
    rest: Vec<String>,
}

fn options(arguments: &[String]) -> Result<Options, String> {
    let mut options = Options::default();
    let mut list = arguments.iter();
    while let Some(own) = list.next() {
        let mut value = || list.next().cloned().ok_or_else(|| format!("{own} needs a value"));
        match own.as_str() {
            "-o" | "--output" => options.output = Some(value()?),
            "--into" => options.into = Some(value()?),
            "--start" => options.start = Some(value()?),
            "--runtime" => options.runtime = Some(value()?),
            "-D" | "--define" => options.constants = Some(value()?),
            "--check" => options.is_check = true,
            "--" => {
                options.rest = list.cloned().collect();
                break;
            }
            own if own.starts_with('-') && own.len() > 1 => return Err(format!("{own} is no option")),
            own => options.files.push(own.to_owned()),
        }
    }
    Ok(options)
}

/// Runs the program with the arguments of a command line, and gives its exit code: 0, 1 for mistakes
/// in what it was given, and 2 for a command that it does not understand.
pub fn run(arguments: &[String], terminal: Rc<dyn Terminal>) -> u8 {
    let Some((command, rest)) = arguments.split_first() else {
        terminal.line(HELP);
        return 2;
    };
    let options = match options(rest) {
        Ok(options) => options,
        Err(message) => {
            terminal.note(&message);
            return 2;
        }
    };
    let result = match command.as_str() {
        "check" => check(&options, &terminal),
        "run" => run_program(&options, &terminal),
        "build" => build(&options, &terminal),
        "list" => list(&options, &terminal),
        "extract" => extract(&options, &terminal),
        "pack" => pack(&options, &terminal),
        "format" => format(&options, &terminal),
        "help" | "--help" | "-h" => {
            terminal.line(HELP);
            Ok(true)
        }
        "--version" | "-V" => {
            terminal.line(&format!("ferroui-vb {}", env!("CARGO_PKG_VERSION")));
            Ok(true)
        }
        other => {
            terminal.note(&format!("{other} is no command; ferroui-vb help tells which there are"));
            return 2;
        }
    };
    match result {
        Ok(true) => 0,
        Ok(false) => 1,
        Err(message) => {
            terminal.note(&message);
            1
        }
    }
}

fn write(path: &Path, content: &[u8]) -> Result<(), String> {
    std::fs::write(path, content).map_err(|error| format!("{}: {error}", path.display()))
}

fn load_with(options: &Options) -> Result<Loaded, String> {
    let mut loaded = load(&options.files)?;
    if let Some(constants) = &options.constants {
        loaded.project.constants.clone_from(constants);
    }
    Ok(loaded)
}

fn compiled(loaded: &Loaded) -> Compilation {
    let library = console_library();
    compile(&loaded.project.to_compiler(&[library]))
}

/// Tells the mistakes, and gives how many there are.
fn tell_problems(loaded: &Loaded, compilation: &Compilation, terminal: &dyn Terminal) -> usize {
    for problem in &compilation.problems {
        let (file, line, column) = loaded.place(problem.module, problem.span.start);
        let word = if problem.is_warning { "warning" } else { "error" };
        terminal.note(&format!("{file}:{line}:{column}: {word}: {}", problem.message));
    }
    compilation.problems.iter().filter(|problem| !problem.is_warning).count()
}

fn check(options: &Options, terminal: &Rc<dyn Terminal>) -> Result<bool, String> {
    let loaded = load_with(options)?;
    let count = tell_problems(&loaded, &compiled(&loaded), &**terminal);
    let modules = loaded.project.modules.len();
    terminal.note(&match count {
        0 => format!("{}: {modules} modules without mistakes", loaded.project.name),
        1 => format!("{}: 1 mistake", loaded.project.name),
        count => format!("{}: {count} mistakes", loaded.project.name),
    });
    Ok(count == 0)
}

/// The names of the procedures that a user can start.
fn macros(loaded: &Loaded) -> Vec<String> {
    let options = loaded.project.parse_options();
    let own = loaded.project.modules.iter().filter(|module| module.kind == ModuleKind::Standard);
    own.flat_map(|module| {
        let names = macros_of(&module.to_compiler(&options));
        names.into_iter().map(|name| format!("{}.{name}", module.name)).collect::<Vec<_>>()
    })
    .collect()
}

fn run_program(options: &Options, terminal: &Rc<dyn Terminal>) -> Result<bool, String> {
    let loaded = load_with(options)?;
    let compilation = compiled(&loaded);
    if tell_problems(&loaded, &compilation, &**terminal) > 0 {
        return Ok(false);
    }
    if loaded.is_document && options.start.is_none() {
        let names = macros(&loaded);
        let list = if names.is_empty() { "it has none".to_owned() } else { format!("--start {}", names.join(", --start ")) };
        return Err(format!("name the macro to run: {list}"));
    }
    let folder = Path::new(&options.files[0]).parent().unwrap_or(Path::new(""));
    let folder = std::fs::canonicalize(if folder.as_os_str().is_empty() { Path::new(".") } else { folder }).unwrap_or_default();
    let own = Start {
        executable: &Executable::new(&loaded.project, &compilation.program),
        program: compilation.program.clone(),
        folder: &folder.to_string_lossy(),
        arguments: &options.rest,
        procedure: options.start.as_deref(),
    };
    match start(&own, terminal) {
        Ok(()) => Ok(true),
        Err(failure) => {
            tell_failure(&loaded, &failure, &**terminal);
            Ok(false)
        }
    }
}

fn tell_failure(loaded: &Loaded, failure: &Failure, terminal: &dyn Terminal) {
    terminal.note(&failure.message());
    for call in failure.calls.iter().take(20) {
        let module = usize::from(call.module);
        let name = loaded.project.modules.get(module).map_or("", |module| module.name.as_str());
        let place = call.statement.map(|statement| loaded.place(module, statement.start));
        let place = place.map(|(file, line, _)| format!(" ({file}:{line})")).unwrap_or_default();
        terminal.note(&format!("    in {name}.{}{place}", call.name));
    }
}

fn build(options: &Options, terminal: &Rc<dyn Terminal>) -> Result<bool, String> {
    let loaded = load_with(options)?;
    let compilation = compiled(&loaded);
    if tell_problems(&loaded, &compilation, &**terminal) > 0 {
        return Ok(false);
    }
    let executable = Executable::new(&loaded.project, &compilation.program);
    if executable.form.is_none() && compilation.program.procedure_named("Main").is_none() {
        return Err("the program has no Sub Main to begin with".to_owned());
    }
    let runtime = match &options.runtime {
        Some(path) => PathBuf::from(path),
        None => std::env::current_exe().map_err(|error| error.to_string())?,
    };
    let bytes = std::fs::read(&runtime).map_err(|error| format!("{}: {error}", runtime.display()))?;
    let is_windows = bytes.starts_with(b"MZ");
    let output = options.output.clone().unwrap_or_else(|| {
        let named = loaded.project.setting("ExeName32").map(|name| name.trim_matches('"')).filter(|name| !name.is_empty());
        let name = named.map_or(loaded.project.name.as_str(), |name| name.trim_end_matches(".exe"));
        if is_windows {
            format!("{name}.exe")
        } else {
            name.to_owned()
        }
    });
    let path = Path::new(&output);
    // A program that runs cannot be written to, but another file can take its name.
    let _ = std::fs::remove_file(path);
    write(path, &executable.join_to(&bytes))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let rights = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(path, rights).map_err(|error| format!("{output}: {error}"))?;
    }
    terminal.note(&format!("{output} is made"));
    Ok(true)
}

fn list(options: &Options, terminal: &Rc<dyn Terminal>) -> Result<bool, String> {
    let loaded = load_with(options)?;
    let project = &loaded.project;
    terminal.line(&format!("Project {}", project.name));
    if project.protection.is_locked() {
        terminal.line("  locked with a password for viewing");
    }
    for reference in &project.references {
        let version = reference.version().map(|(major, minor)| format!(" {major}.{minor}")).unwrap_or_default();
        terminal.line(
            &format!("  Reference {}{version} {}", reference.name, reference.description())
                .replace("  ", " ")
                .replacen(' ', "  ", 1),
        );
    }
    let keys = project.shortcuts();
    for module in &project.modules {
        let words = match module.kind {
            ModuleKind::Standard => "Module",
            ModuleKind::Class => "Class",
            ModuleKind::Form => "Form",
            ModuleKind::Document => "Document",
        };
        terminal.line(&format!("  {words} {}, {} lines", module.name, module.code.lines().count()));
        for procedure in module.to_compiler(&project.parse_options()).module.procedures() {
            let name = format!("{}.{}", module.name, procedure.name.text);
            let key = keys.iter().find(|(own, _)| *own == name).map(|(_, key)| match key {
                key if key.is_uppercase() => format!(" (Ctrl+Shift+{key})"),
                key => format!(" (Ctrl+{})", key.to_uppercase()),
            });
            let words = if procedure.kind == ProcedureKind::Sub { "Sub" } else { procedure.kind.text() };
            terminal.line(&format!("    {words} {}{}", procedure.name.text, key.unwrap_or_default()));
        }
    }
    Ok(true)
}

fn extract(options: &Options, terminal: &Rc<dyn Terminal>) -> Result<bool, String> {
    let (file, folder) = match options.files.as_slice() {
        [file] => (file, "."),
        [file, folder] => (file, folder.as_str()),
        _ => return Err("extract takes a file and a folder".to_owned()),
    };
    let loaded = load(std::slice::from_ref(file))?;
    let folder = Path::new(folder);
    std::fs::create_dir_all(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    for (name, content) in loaded.project.to_files(&loaded.project.name) {
        // The names are those of a file from somewhere else.
        let name = name.replace(['/', '\\', ':'], "_");
        let path = folder.join(name.trim_start_matches('.'));
        write(&path, &content)?;
        terminal.line(&path.to_string_lossy());
    }
    Ok(true)
}

/// Puts the modules of a project into another one. Modules of documents stay, with the new code.
fn merge(into: &mut VisualBasicProject, from: VisualBasicProject, is_whole: bool) {
    if is_whole {
        into.modules.retain(|own| own.kind == ModuleKind::Document || from.module(&own.name).is_some());
        for reference in from.references {
            if !into.references.iter().any(|own| own.name.eq_ignore_ascii_case(&reference.name)) {
                into.references.push(reference);
            }
        }
        into.constants = from.constants;
        into.description = from.description;
    }
    for module in from.modules {
        match into.module_mut(&module.name) {
            Some(own) if own.kind == ModuleKind::Document => own.code = module.code,
            Some(own) => *own = module,
            None => into.modules.push(module),
        }
    }
}

fn pack(options: &Options, terminal: &Rc<dyn Terminal>) -> Result<bool, String> {
    let loaded = load_with(options)?;
    let output = options.output.as_deref().ok_or("pack needs -o with the file to write")?;
    let is_whole =
        loaded.is_document || options.files.len() == 1 && loaded.files.first().is_none_or(|(file, _)| *file != options.files[0]);
    let Some(into) = &options.into else {
        if !output.to_lowercase().ends_with(".bin") {
            return Err("pack needs --into with the document to put the modules in, or an output that ends with .bin".to_owned());
        }
        let bytes = loaded.project.to_binary().map_err(|error| error.to_string())?;
        write(Path::new(output), &bytes)?;
        terminal.note(&format!("{output} is made"));
        return Ok(true);
    };
    let bytes = std::fs::read(into).map_err(|error| format!("{into}: {error}"))?;
    let explain = |error: &dyn std::fmt::Display| format!("{into}: {error}");
    let mut package = Package::open(bytes).map_err(|error| explain(&error))?;
    let mut project =
        project_of(&package).map_err(|error| explain(&error))?.unwrap_or_else(|| VisualBasicProject::new("VBAProject"));
    project.code_page = loaded.project.code_page;
    merge(&mut project, loaded.project, is_whole);
    project.add_document_modules(&mut package).map_err(|error| explain(&error))?;
    project.add_usual_references(&package);
    set_project(&mut package, Some(&project)).map_err(|error| explain(&error))?;
    let bytes = package.save().map_err(|error| explain(&error))?;
    write(Path::new(output), &bytes)?;
    terminal.note(&format!("{output} is made"));
    Ok(true)
}

fn format(options: &Options, terminal: &Rc<dyn Terminal>) -> Result<bool, String> {
    let loaded = load_with(options)?;
    if loaded.is_document {
        return Err("only files with modules can be written anew".to_owned());
    }
    let compilation = compiled(&loaded);
    let mut is_same = true;
    for (module, (file, text)) in loaded.project.modules.iter().zip(&loaded.files) {
        let lines = module.code.lines().map(|line| arrange_line(line, &|name| compilation.spelling(name)));
        let mut code = lines.collect::<Vec<_>>().join("\n");
        if module.code.ends_with('\n') {
            code.push('\n');
        }
        if code == module.code {
            continue;
        }
        is_same = false;
        if options.is_check {
            terminal.line(&format!("{file} would change"));
            continue;
        }
        let mut changed = module.clone();
        changed.code = code;
        let name = Path::new(file).file_stem().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        let (bytes, _) = changed.to_file(&name, loaded.project.code_page);
        // A file stays in the encoding that it had.
        let was = std::fs::read(file).unwrap_or_default();
        let bytes = if !was.is_ascii() && std::str::from_utf8(&was).is_ok() {
            loaded.project.code_page.decode(&bytes).into_bytes()
        } else {
            bytes
        };
        let bytes = if text.contains('\r') { bytes } else { bytes.into_iter().filter(|byte| *byte != b'\r').collect() };
        write(Path::new(file), &bytes)?;
        terminal.line(file);
    }
    Ok(is_same || !options.is_check)
}
