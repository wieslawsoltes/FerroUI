//! The compiler wrapper of the warnings gate (`scripts/conventions/warnings_gate.py`, docs/ci.md,
//! "Compiler warnings").
//!
//! Cargo runs it in place of `rustc` for the members of the workspace
//! (`RUSTC_WORKSPACE_WRAPPER`): its first argument is the compiler, the others are the arguments of
//! the compiler. It runs the compiler with them and hands its output to cargo unchanged, line by
//! line as it comes (cargo reads the JSON messages of the compiler from its standard error, and
//! starts the crates that depend on this one when the metadata is ready). When
//! `FERROUI_WARNINGS_DIR` names a directory, it also writes there, in a file of its own:
//!
//! - one line that describes the invocation: the package, the crate, the target and the files the
//!   compiler read (from the dependency file the compiler writes);
//! - every diagnostic of the compiler, as the JSON line the compiler printed.
//!
//! The gate reads those files when the builds of a job are done. The wrapper uses the standard
//! library alone, so that a job builds it with `rustc` in about a second, on every runner.

use std::env;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{self, Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

fn main() {
    let mut arguments = env::args_os().skip(1);
    let Some(compiler) = arguments.next() else {
        eprintln!("warnings_wrapper: no compiler to run (cargo passes it as the first argument)");
        process::exit(2);
    };
    let arguments: Vec<OsString> = arguments.collect();
    let directory = env::var_os("FERROUI_WARNINGS_DIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);

    let mut child = match Command::new(&compiler)
        .args(&arguments)
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(error) => {
            eprintln!(
                "warnings_wrapper: cannot run {}: {error}",
                Path::new(&compiler).display()
            );
            process::exit(101);
        }
    };
    let mut log = directory.as_deref().and_then(open_log);
    let mut diagnostics = 0usize;
    if let Some(stderr) = child.stderr.take() {
        let mut reader = BufReader::new(stderr);
        let mut line = Vec::new();
        let mut out = io::stderr().lock();
        loop {
            line.clear();
            match reader.read_until(b'\n', &mut line) {
                Ok(0) => break,
                Ok(_) => {}
                Err(_) => break,
            }
            // Cargo sees the output as the compiler wrote it, at once.
            let _ = out.write_all(&line);
            let _ = out.flush();
            if is_diagnostic(&line) {
                if let Some(file) = log.as_mut() {
                    let text = trim_end(&line);
                    if file
                        .write_all(text)
                        .and_then(|_| file.write_all(b"\n"))
                        .is_err()
                    {
                        log = None;
                    } else {
                        diagnostics += 1;
                    }
                }
            }
        }
    }
    let status = match child.wait() {
        Ok(status) => status,
        Err(error) => {
            eprintln!("warnings_wrapper: cannot wait for the compiler: {error}");
            process::exit(101);
        }
    };
    if let Some(file) = log.as_mut() {
        let _ = file.write_all(invocation(&arguments, status.success(), diagnostics).as_bytes());
    }
    process::exit(status.code().unwrap_or(101));
}

/// A new file in `directory`, named after the process and the time so that parallel invocations
/// never share one.
fn open_log(directory: &Path) -> Option<File> {
    let _ = fs::create_dir_all(directory);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|time| time.as_nanos())
        .unwrap_or(0);
    let name = format!("rustc-{}-{nanos}.jsonl", process::id());
    File::create(directory.join(name)).ok()
}

/// A JSON diagnostic of the compiler: `{"$message_type":"diagnostic",...}`.
fn is_diagnostic(line: &[u8]) -> bool {
    line.starts_with(b"{\"$message_type\"")
        && line[..line.len().min(64)]
            .windows(12)
            .any(|window| window == b"\"diagnostic\"")
}

fn trim_end(line: &[u8]) -> &[u8] {
    let mut end = line.len();
    while end > 0 && (line[end - 1] == b'\n' || line[end - 1] == b'\r') {
        end -= 1;
    }
    &line[..end]
}

/// The line that describes the invocation:
/// `{"ferroui_invocation":{"package":..,"crate":..,"target":..,"test":..,"success":..,"diagnostics":..,"files":[..]}}`.
fn invocation(arguments: &[OsString], success: bool, diagnostics: usize) -> String {
    // Cargo passes the arguments in a file (`@path`, one argument per line) when the command line
    // would be too long for the system (Windows).
    let mut text: Vec<String> = Vec::new();
    for argument in arguments
        .iter()
        .map(|argument| argument.to_string_lossy().into_owned())
    {
        match argument.strip_prefix('@').map(fs::read_to_string) {
            Some(Ok(content)) => text.extend(content.lines().map(str::to_string)),
            _ => text.push(argument),
        }
    }
    let value = |name: &str| -> Option<String> {
        let prefix = format!("{name}=");
        text.iter().enumerate().find_map(|(index, argument)| {
            if argument == name {
                text.get(index + 1).cloned()
            } else {
                argument.strip_prefix(&prefix).map(str::to_string)
            }
        })
    };
    let crate_name = value("--crate-name").unwrap_or_default();
    let target = value("--target").unwrap_or_default();
    let test = text.iter().any(|argument| argument == "--test");
    let package = env::var("CARGO_PKG_NAME").unwrap_or_default();
    let manifest = env::var("CARGO_MANIFEST_DIR").unwrap_or_default();
    // The dependency file: `<out-dir>/<crate name><extra filename>.d` (cargo asks for it with
    // `--emit=dep-info,...` and `-C extra-filename=...`).
    let extra = text
        .iter()
        .enumerate()
        .find_map(|(index, argument)| {
            let option = if argument == "-C" {
                text.get(index + 1)?.as_str()
            } else {
                argument.strip_prefix("-C")?
            };
            option.strip_prefix("extra-filename=").map(str::to_string)
        })
        .unwrap_or_default();
    let mut files = Vec::new();
    if let Some(out_dir) = value("--out-dir") {
        let path = Path::new(&out_dir).join(format!("{crate_name}{extra}.d"));
        if let Ok(content) = fs::read_to_string(path) {
            files = dependency_files(&content);
        }
    }
    let mut line = String::from("{\"ferroui_invocation\":{");
    line.push_str(&format!(
        "\"package\":{},\"manifest_dir\":{},\"crate\":{},\"target\":{},\"test\":{test},\"success\":{success},\"diagnostics\":{diagnostics},\"files\":[",
        json_string(&package),
        json_string(&manifest),
        json_string(&crate_name),
        json_string(&target)
    ));
    for (index, file) in files.iter().enumerate() {
        if index > 0 {
            line.push(',');
        }
        line.push_str(&json_string(file));
    }
    line.push_str("]}}\n");
    line
}

/// The files of the first rule of a dependency file (`target: file file ...`), with the escaped
/// spaces of make (`\ `) read back.
fn dependency_files(content: &str) -> Vec<String> {
    let Some(first) = content.lines().find(|line| !line.trim().is_empty()) else {
        return Vec::new();
    };
    // The target ends at the first `: ` (a drive letter of Windows has no space after it).
    let Some(position) = first.find(": ") else {
        return Vec::new();
    };
    let mut files = Vec::new();
    let mut current = String::new();
    let mut characters = first[position + 2..].chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '\\' if characters.peek() == Some(&' ') => {
                current.push(' ');
                characters.next();
            }
            ' ' => {
                if !current.is_empty() {
                    files.push(std::mem::take(&mut current));
                }
            }
            _ => current.push(character),
        }
    }
    if !current.is_empty() {
        files.push(current);
    }
    files
}

fn json_string(value: &str) -> String {
    let mut text = String::with_capacity(value.len() + 2);
    text.push('"');
    for character in value.chars() {
        match character {
            '"' => text.push_str("\\\""),
            '\\' => text.push_str("\\\\"),
            '\n' => text.push_str("\\n"),
            '\r' => text.push_str("\\r"),
            '\t' => text.push_str("\\t"),
            character if (character as u32) < 0x20 => {
                text.push_str(&format!("\\u{:04x}", character as u32))
            }
            character => text.push(character),
        }
    }
    text.push('"');
    text
}
