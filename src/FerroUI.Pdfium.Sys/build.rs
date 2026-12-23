//! Finds the static PDFium library and tells Cargo how to link it.
//!
//! The library is one of the archives FerroUI's CI builds from PDFium's sources with the read-only
//! patch (`.github/workflows/pdfium.yml`, `external/pdfium/README.md`): `lib/` with the library,
//! `include/` with the headers and `pdfium.link` with the system libraries of the target. It is
//! taken from, in this order:
//!
//! 1. `FERROUI_PDFIUM_DIR`: an unpacked archive (or any folder of that shape).
//! 2. `FERROUI_PDFIUM_ARCHIVE`: an archive on disk, checked against `pdfium-archives.txt` and
//!    unpacked into the build folder.
//! 3. A download, by default: the archive of the target from the GitHub release named in
//!    `pdfium-archives.txt` (or below `FERROUI_PDFIUM_URL`), downloaded with `curl`, checked
//!    against its SHA-256 there, and unpacked. It happens when the target has a digest in
//!    `pdfium-archives.txt` and Cargo is online (no `CARGO_NET_OFFLINE`, not on docs.rs).
//!    `FERROUI_PDFIUM_DOWNLOAD=0` turns it off; `FERROUI_PDFIUM_DOWNLOAD=1` requires it, and a
//!    target without a digest or an offline Cargo is then a build error.
//!
//! Without any of them the crate builds without PDFium: the functions are stubs that return
//! nothing (null handles, zeros), `ferroui_pdfium_sys::is_linked()` is false, and the PDF control
//! shows that the build has no PDFium. `FERROUI_PDFIUM_REQUIRED=1` turns that into a build error.
//!
//! PDFium bundles C and C++ libraries (FreeType, libjpeg-turbo, zlib, ICU, lcms2, OpenJPEG, Abseil,
//! PartitionAlloc) that other libraries of the same binary carry too, Skia among them. Two
//! definitions of one global symbol are a link error, or one copy silently replaces the other, so
//! the build script renames every global symbol the library defines, except PDFium's C API, with
//! the prefix `ferroui_pdfium_` (see `seal`) and links the renamed copy. PDFium's code is unchanged:
//! its own references are renamed with its definitions.
//!
//! Only the standard library, plus `curl` and `tar` for a download or an archive, and, for the
//! renaming of ELF and Mach-O libraries, `llvm-objcopy`: the one rustup installs with rustc
//! (`rust-objcopy`), or `FERROUI_PDFIUM_OBJCOPY`. COFF libraries are renamed by the script itself.

use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const DEFAULT_URL: &str = "https://github.com/wieslawsoltes/FerroUI/releases/download";

fn main() {
    println!("cargo::rustc-check-cfg=cfg(ferroui_pdfium_linked)");
    let target = env::var("TARGET").expect("TARGET");
    let target_cxxstdlib = format!("CXXSTDLIB_{}", target.replace('-', "_"));
    for variable in [
        "FERROUI_PDFIUM_DIR",
        "FERROUI_PDFIUM_ARCHIVE",
        "FERROUI_PDFIUM_DOWNLOAD",
        "FERROUI_PDFIUM_URL",
        "FERROUI_PDFIUM_REQUIRED",
        "FERROUI_PDFIUM_OBJCOPY",
        "CARGO_NET_OFFLINE",
        "DOCS_RS",
        "CXXSTDLIB",
        target_cxxstdlib.as_str(),
    ] {
        println!("cargo::rerun-if-env-changed={variable}");
    }
    println!("cargo::rerun-if-changed=pdfium-archives.txt");

    let manifest_dir = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let list = fs::read_to_string(manifest_dir.join("pdfium-archives.txt")).expect("pdfium-archives.txt");
    let archives = Archives::parse(&list);

    let root = match find(&archives, &target, &out_dir) {
        Ok(Some(root)) => root,
        Ok(None) => {
            if flag("FERROUI_PDFIUM_REQUIRED") {
                panic!(
                    "PDFium is required (FERROUI_PDFIUM_REQUIRED) and none was given: set FERROUI_PDFIUM_DIR, \
                     FERROUI_PDFIUM_ARCHIVE, or let it download the archive of a target with a digest in \
                     pdfium-archives.txt"
                );
            }
            println!("cargo::metadata=linked=0");
            return;
        }
        Err(error) => panic!("ferroui-pdfium-sys: {error}"),
    };

    let lib = seal(&root.join("lib"), &target, &out_dir).unwrap_or_else(|error| panic!("ferroui-pdfium-sys: {error}"));
    link(&root, &lib, &target);
    println!("cargo::rustc-cfg=ferroui_pdfium_linked");
    println!("cargo::metadata=linked=1");
    println!("cargo::metadata=root={}", root.display());
}

fn flag(name: &str) -> bool {
    env::var(name).is_ok_and(|value| value == "1" || value.eq_ignore_ascii_case("true"))
}

/// What `FERROUI_PDFIUM_DOWNLOAD` asks for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Download {
    /// Unset: download when the target has a digest and Cargo is online.
    Automatic,
    /// `1` or `true`: download, and fail the build when it cannot.
    Required,
    /// `0` or `false`: never download.
    Off,
}

fn download_mode() -> Download {
    match env::var("FERROUI_PDFIUM_DOWNLOAD") {
        Ok(value) if value == "1" || value.eq_ignore_ascii_case("true") => Download::Required,
        Ok(value) if value == "0" || value.eq_ignore_ascii_case("false") => Download::Off,
        Ok(value) if value.is_empty() => Download::Automatic,
        Ok(value) => {
            println!("cargo::warning=ferroui-pdfium-sys: FERROUI_PDFIUM_DOWNLOAD={value} is not 0, 1, true or false; downloading as when it is unset");
            Download::Automatic
        }
        Err(_) => Download::Automatic,
    }
}

/// The release and the digests of `pdfium-archives.txt`.
struct Archives {
    release: String,
    digests: Vec<(String, String)>,
}

impl Archives {
    fn parse(text: &str) -> Self {
        let mut release = String::new();
        let mut digests = Vec::new();
        for line in text.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')) {
            if let Some(value) = line.strip_prefix("release=") {
                release = value.trim().to_owned();
            } else if let Some((target, digest)) = line.split_once(char::is_whitespace) {
                digests.push((target.trim().to_owned(), digest.trim().to_ascii_lowercase()));
            }
        }
        assert!(!release.is_empty(), "pdfium-archives.txt names no release");
        Self { release, digests }
    }

    fn digest(&self, target: &str) -> Option<&str> {
        self.digests.iter().find(|(name, _)| name == target).map(|(_, digest)| digest.as_str())
    }

    fn file_name(&self, target: &str) -> String {
        format!("{}-{target}.tar.gz", self.release)
    }
}

fn find(archives: &Archives, target: &str, out_dir: &Path) -> Result<Option<PathBuf>, String> {
    if let Some(dir) = env::var_os("FERROUI_PDFIUM_DIR") {
        let dir = PathBuf::from(dir);
        if !dir.join("lib").is_dir() {
            return Err(format!("FERROUI_PDFIUM_DIR ({}) has no lib folder", dir.display()));
        }
        println!("cargo::rerun-if-changed={}", dir.join("lib").display());
        return Ok(Some(dir));
    }

    let archive = if let Some(path) = env::var_os("FERROUI_PDFIUM_ARCHIVE") {
        let path = PathBuf::from(path);
        println!("cargo::rerun-if-changed={}", path.display());
        path
    } else if let mode @ (Download::Automatic | Download::Required) = download_mode() {
        let offline = flag("CARGO_NET_OFFLINE") || env::var_os("DOCS_RS").is_some();
        let published = archives.digest(target).is_some();
        if mode == Download::Automatic && (offline || !published) {
            return Ok(None);
        }
        if offline {
            return Err("FERROUI_PDFIUM_DOWNLOAD=1 is set but Cargo is offline (CARGO_NET_OFFLINE or docs.rs)".to_owned());
        }
        if !published {
            return Err(format!(
                "FERROUI_PDFIUM_DOWNLOAD=1 is set but pdfium-archives.txt has no digest for {target}: no archive is published for it"
            ));
        }
        let base = env::var("FERROUI_PDFIUM_URL").unwrap_or_else(|_| format!("{DEFAULT_URL}/{}", archives.release));
        let url = format!("{}/{}", base.trim_end_matches('/'), archives.file_name(target));
        let path = out_dir.join(archives.file_name(target));
        if !path.is_file() {
            download(&url, &path)?;
        }
        path
    } else {
        return Ok(None);
    };

    let data = fs::read(&archive).map_err(|e| format!("cannot read {}: {e}", archive.display()))?;
    let actual = sha256_hex(&data);
    match archives.digest(target) {
        Some(expected) if expected == actual => {}
        Some(expected) => {
            let _ = fs::remove_file(out_dir.join(archives.file_name(target)));
            return Err(format!("{} has the SHA-256 {actual}, pdfium-archives.txt expects {expected}", archive.display()));
        }
        None if env::var_os("FERROUI_PDFIUM_ARCHIVE").is_some() => {
            println!(
                "cargo::warning=ferroui-pdfium-sys: pdfium-archives.txt has no digest for {target}; using {} (SHA-256 {actual}) unchecked",
                archive.display()
            );
        }
        None => return Err(format!("pdfium-archives.txt has no digest for {target}: no archive is published for it")),
    }

    let root = out_dir.join("pdfium").join(&actual[..16]);
    if !root.join("lib").is_dir() {
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).map_err(|e| format!("cannot create {}: {e}", root.display()))?;
        let status = Command::new("tar")
            .arg("-xzf")
            .arg(&archive)
            .arg("-C")
            .arg(&root)
            .status()
            .map_err(|e| format!("cannot run tar: {e}"))?;
        if !status.success() {
            return Err(format!("tar could not unpack {}", archive.display()));
        }
    }
    Ok(Some(root))
}

fn download(url: &str, path: &Path) -> Result<(), String> {
    let partial = path.with_extension("partial");
    let status = Command::new("curl")
        .args(["--fail", "--location", "--silent", "--show-error", "--retry", "3", "--output"])
        .arg(&partial)
        .arg(url)
        .status()
        .map_err(|e| format!("cannot run curl to download {url}: {e}"))?;
    if !status.success() {
        let _ = fs::remove_file(&partial);
        return Err(format!("could not download {url}"));
    }
    fs::rename(&partial, path).map_err(|e| format!("cannot move the download to {}: {e}", path.display()))
}

/// Emits the search path of the renamed library (`lib`), the library and what `pdfium.link` of
/// `root` lists for the target.
fn link(root: &Path, lib: &Path, target: &str) {
    println!("cargo::rustc-link-search=native={}", lib.display());
    println!("cargo::rustc-link-lib=static=pdfium");

    let manifest = root.join("pdfium.link");
    let lines = match fs::read_to_string(&manifest) {
        Ok(text) => text,
        Err(_) => default_link_manifest(target).to_owned(),
    };
    let android_static_cxx = android_uses_static_cxx_stdlib(target);
    for line in lines.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')) {
        if let Some(library) = line.strip_prefix("lib:") {
            // Android APKs built with `CXXSTDLIB_<target>=c++_static` (e.g. `scripts/android/env.sh`)
            // do not ship `libc++_shared.so`; rewrite `dylib=c++_shared` to static libc++ (#2324).
            if android_static_cxx && library == "dylib=c++_shared" {
                println!("cargo::rustc-link-lib=c++_static");
                println!("cargo::rustc-link-lib=c++abi");
            } else {
                println!("cargo::rustc-link-lib={library}");
            }
        } else if let Some(argument) = line.strip_prefix("arg:") {
            println!("cargo::rustc-link-arg={argument}");
        } else {
            println!("cargo::warning=ferroui-pdfium-sys: ignored line of pdfium.link: {line}");
        }
    }
    // The partition allocator of PDFium asks the Security framework whether the process may map
    // JIT pages (`SecTaskCopyValueForEntitlement`); the manifests of release pdfium-7533-ferroui1
    // do not list it.
    if target.contains("apple") && !lines.contains("framework=Security") {
        println!("cargo::rustc-link-lib=framework=Security");
    }
}

/// Whether an Android build requested static libc++ (`c++_static`) via `CXXSTDLIB_<target>` or `CXXSTDLIB`.
fn android_uses_static_cxx_stdlib(target: &str) -> bool {
    if !target.contains("android") {
        return false;
    }
    let key = format!("CXXSTDLIB_{}", target.replace('-', "_"));
    let value = env::var(&key).ok().or_else(|| env::var("CXXSTDLIB").ok());
    value.is_some_and(|v| v == "c++_static" || v == "static")
}

/// The prefix of the renamed symbols (after the leading `_` of Apple targets).
const SYMBOL_PREFIX: &str = "ferroui_pdfium_";

/// The file name of the static library in `lib/`.
fn library_file(target: &str) -> &'static str {
    if target.contains("windows-msvc") { "pdfium.lib" } else { "libpdfium.a" }
}

/// Whether `symbol` (as the object files spell it) is PDFium's C API, which keeps its name: the
/// functions of PDFium's public headers and of the patch all begin with `FPDF`, `FORM_` or `FSDK_`.
fn is_api(symbol: &str, apple: bool) -> bool {
    let name = if apple { symbol.strip_prefix('_').unwrap_or(symbol) } else { symbol };
    name.starts_with("FPDF") || name.starts_with("FORM_") || name.starts_with("FSDK_")
}

fn is_renamed(symbol: &str, apple: bool) -> bool {
    let name = if apple { symbol.strip_prefix('_').unwrap_or(symbol) } else { symbol };
    name.starts_with(SYMBOL_PREFIX)
}

fn renamed(symbol: &str, apple: bool) -> String {
    match symbol.strip_prefix('_') {
        Some(name) if apple => format!("_{SYMBOL_PREFIX}{name}"),
        _ => format!("{SYMBOL_PREFIX}{symbol}"),
    }
}

/// Writes a copy of the library of `lib_dir` in which every global symbol it defines, except
/// PDFium's C API, carries `SYMBOL_PREFIX`, and returns the folder of the copy.
///
/// The names are the global definitions of every object of the archive (read from each object's
/// own symbol table, hidden and C++ ones included, plus the archive's index). They are renamed in
/// every object, definitions and references alike, so PDFium's objects still find each other and
/// nothing outside it can bind to them or clash with them: ELF and Mach-O objects with
/// `llvm-objcopy --redefine-syms`, COFF objects by this script (`rename_coff_archive`), since
/// llvm-objcopy drops the empty file-name record of NASM's objects and leaves their symbol table
/// unreadable. The copy is then read back object by object: a global definition left unrenamed,
/// a renamed name that is referenced and defined nowhere, an object that cannot be read or a
/// changed number of objects is a build error.
///
/// On Windows, a name that a linker directive of an object names (`/INCLUDE:`, `/ALTERNATENAME:`,
/// e.g. the thread callback of the partition allocator) keeps its name, in definitions and
/// references alike: the directive is text the renaming does not reach.
fn seal(lib_dir: &Path, target: &str, out_dir: &Path) -> Result<PathBuf, String> {
    let file = library_file(target);
    let input = lib_dir.join(file);
    let data = fs::read(&input).map_err(|e| format!("cannot read {}: {e}", input.display()))?;
    let apple = target.contains("apple");
    let at = |error: String| format!("{}: {error}", input.display());

    let members = archive_members(&data).map_err(at)?;
    let mut names = std::collections::BTreeSet::new();
    let mut kept = std::collections::BTreeSet::new();
    let mut objects = 0;
    for member in members.iter().filter(|member| !member.special) {
        let symbols = object_symbols(member.body).map_err(|e| at(format!("{}: {e}", member.name)))?;
        names.extend(symbols.defined);
        kept.extend(symbols.directives);
        objects += 1;
    }
    names.extend(archive_symbols(&data).map_err(at)?);
    let renames: std::collections::BTreeMap<String, String> = names
        .iter()
        .filter(|symbol| !is_api(symbol, apple) && !is_renamed(symbol, apple) && !kept.contains(*symbol))
        .map(|symbol| (symbol.clone(), renamed(symbol, apple)))
        .collect();

    let dir = out_dir.join("pdfium-renamed");
    fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let partial = dir.join(format!("{file}.partial"));
    let _ = fs::remove_file(&partial);
    if target.contains("windows") {
        let renamed = rename_coff_archive(&members, &renames).map_err(at)?;
        fs::write(&partial, renamed).map_err(|e| format!("cannot write {}: {e}", partial.display()))?;
    } else {
        rename_with_objcopy(&input, &partial, &dir, target, &renames)?;
    }

    let data = fs::read(&partial).map_err(|e| format!("cannot read {}: {e}", partial.display()))?;
    if let Err(error) = check_renamed(&data, apple, &kept, objects) {
        let _ = fs::remove_file(&partial);
        return Err(format!("the renamed copy of {} is wrong: {error}", input.display()));
    }
    let library = dir.join(file);
    fs::rename(&partial, &library).map_err(|e| format!("cannot move the renamed library to {}: {e}", library.display()))?;
    Ok(dir)
}

/// Renames with `llvm-objcopy --redefine-syms` (ELF and Mach-O archives).
fn rename_with_objcopy(
    input: &Path,
    output: &Path,
    dir: &Path,
    target: &str,
    renames: &std::collections::BTreeMap<String, String>,
) -> Result<(), String> {
    let mut map = String::from("# The symbols of PDFium's bundled libraries and internals, renamed (build.rs, seal).\n");
    let mut arguments = Vec::new();
    for (old, new) in renames {
        // The map file separates names with white space and starts comments with `#`.
        if old.contains(|c: char| c.is_whitespace() || c == '#') {
            arguments.push(format!("--redefine-sym={old}={new}"));
        } else {
            writeln!(map, "{old} {new}").expect("write to a string");
        }
    }
    let map_path = dir.join("symbols.txt");
    fs::write(&map_path, map).map_err(|e| format!("cannot write {}: {e}", map_path.display()))?;
    let tool = objcopy(target)?;
    let result = Command::new(&tool)
        .arg(format!("--redefine-syms={}", map_path.display()))
        .args(&arguments)
        .arg(input)
        .arg(output)
        .output()
        .map_err(|e| format!("cannot run {}: {e}", tool.display()))?;
    if result.status.success() {
        return Ok(());
    }
    let _ = fs::remove_file(output);
    Err(format!(
        "{} could not rename the symbols of {}: {}",
        tool.display(),
        input.display(),
        String::from_utf8_lossy(&result.stderr).trim()
    ))
}

/// Reads the renamed archive back: every object must be readable, every global definition PDFium's
/// API, renamed or kept, every renamed reference defined by an object of the archive, the index
/// renamed too, and the number of objects unchanged.
fn check_renamed(
    data: &[u8],
    apple: bool,
    kept: &std::collections::BTreeSet<String>,
    objects: usize,
) -> Result<(), String> {
    let members = archive_members(data)?;
    let mut defined = std::collections::BTreeSet::new();
    let mut referenced = std::collections::BTreeSet::new();
    let mut count = 0;
    for member in members.iter().filter(|member| !member.special) {
        let symbols = object_symbols(member.body).map_err(|e| format!("{}: {e}", member.name))?;
        defined.extend(symbols.defined);
        referenced.extend(symbols.undefined);
        count += 1;
    }
    if count != objects {
        return Err(format!("{count} objects instead of {objects}"));
    }
    let sample = |names: Vec<&String>| names.iter().take(5).map(|name| name.as_str()).collect::<Vec<_>>().join(", ");
    let index = archive_symbols(data)?;
    let left: Vec<&String> = defined
        .iter()
        .chain(index.iter().filter(|name| !defined.contains(*name)))
        .filter(|name| !is_api(name, apple) && !is_renamed(name, apple) && !kept.contains(*name))
        .collect();
    if !left.is_empty() {
        return Err(format!("{} global definitions left unrenamed, e.g. {}", left.len(), sample(left)));
    }
    let missing: Vec<&String> =
        referenced.iter().filter(|name| is_renamed(name, apple) && !defined.contains(*name)).collect();
    if !missing.is_empty() {
        return Err(format!("{} renamed names referenced but defined nowhere, e.g. {}", missing.len(), sample(missing)));
    }
    Ok(())
}

/// `llvm-objcopy`: `FERROUI_PDFIUM_OBJCOPY`, else the copy rustup installs with rustc
/// (`<sysroot>/lib/rustlib/<host>/bin/rust-objcopy`), else `llvm-objcopy` on the `PATH`, else, for
/// ELF targets, GNU `objcopy`.
fn objcopy(target: &str) -> Result<PathBuf, String> {
    if let Some(tool) = env::var_os("FERROUI_PDFIUM_OBJCOPY") {
        return Ok(PathBuf::from(tool));
    }
    let host = env::var("HOST").unwrap_or_default();
    let exe = if host.contains("windows") { ".exe" } else { "" };
    if let Some(rustc) = env::var_os("RUSTC") {
        if let Ok(output) = Command::new(rustc).args(["--print", "sysroot"]).output() {
            if output.status.success() {
                let sysroot = PathBuf::from(String::from_utf8_lossy(&output.stdout).trim());
                let tool = sysroot.join("lib").join("rustlib").join(&host).join("bin").join(format!("rust-objcopy{exe}"));
                if tool.is_file() {
                    return Ok(tool);
                }
            }
        }
    }
    let elf = !target.contains("apple") && !target.contains("windows");
    for name in ["llvm-objcopy", "objcopy"] {
        if name == "objcopy" && !elf {
            continue;
        }
        let tool = PathBuf::from(format!("{name}{exe}"));
        if Command::new(&tool).arg("--version").output().is_ok_and(|output| output.status.success()) {
            return Ok(tool);
        }
    }
    Err("cannot rename the symbols of PDFium's bundled libraries: no llvm-objcopy (rustup's rust-objcopy, \
         llvm-objcopy on the PATH, or FERROUI_PDFIUM_OBJCOPY)"
        .to_owned())
}

/// A member of an archive.
struct Member<'a> {
    /// The 60-byte header.
    header: &'a [u8],
    /// The name, for messages (the header's field, or a BSD long name).
    name: String,
    /// The contents after a BSD long name: the object itself.
    body: &'a [u8],
    /// A symbol index or the long-name table rather than an object.
    special: bool,
}

fn archive_members(data: &[u8]) -> Result<Vec<Member<'_>>, String> {
    if data.starts_with(b"!<thin>\n") {
        return Err("a thin archive; the library must contain its objects".to_owned());
    }
    if !data.starts_with(b"!<arch>\n") {
        return Err("not a static library (no archive signature)".to_owned());
    }
    let mut members = Vec::new();
    let mut offset = 8;
    while offset < data.len() {
        let header = data.get(offset..offset + 60).ok_or_else(|| format!("the member header at {offset} is cut off"))?;
        if &header[58..60] != b"`\n" {
            return Err(format!("the member header at {offset} is malformed"));
        }
        let size = std::str::from_utf8(&header[48..58])
            .ok()
            .and_then(|text| text.trim().parse::<usize>().ok())
            .ok_or_else(|| format!("the member header at {offset} has no size"))?;
        let body = data.get(offset + 60..offset + 60 + size).ok_or_else(|| format!("the member at {offset} is cut off"))?;
        let field = String::from_utf8_lossy(&header[..16]).trim_end().to_owned();
        let (name, body) = match field.strip_prefix("#1/") {
            Some(length) => {
                let length: usize = length.parse().map_err(|_| format!("the member name at {offset} is malformed"))?;
                let name = body.get(..length).ok_or_else(|| format!("the member name at {offset} is cut off"))?;
                (String::from_utf8_lossy(name).trim_end_matches('\0').to_owned(), &body[length..])
            }
            None => (field, body),
        };
        let special = matches!(name.as_str(), "/" | "//" | "/SYM64/") || name.starts_with("__.SYMDEF");
        members.push(Member { header, name, body, special });
        offset += 60 + size + (size & 1);
    }
    Ok(members)
}

/// The names of an archive's symbol index: GNU and COFF (`/`, `/SYM64/`) or BSD (`__.SYMDEF`,
/// `__.SYMDEF_64`, sorted or not).
fn archive_symbols(data: &[u8]) -> Result<Vec<String>, String> {
    // The index is the first member; a COFF library's second linker member repeats it.
    let members = archive_members(data)?;
    let first = members.first().ok_or("no symbol index (the library is empty)")?;
    let symbols = match first.name.as_str() {
        "/" => gnu_symbols(first.body, 4),
        "/SYM64/" => gnu_symbols(first.body, 8),
        "__.SYMDEF" | "__.SYMDEF SORTED" => bsd_symbols(first.body, 4),
        "__.SYMDEF_64" | "__.SYMDEF_64 SORTED" => bsd_symbols(first.body, 8),
        _ => return Err("no symbol index (run ranlib on the library)".to_owned()),
    };
    symbols.ok_or_else(|| format!("the symbol index `{}` is malformed", first.name))
}

fn read_uint(data: &[u8], at: usize, width: usize, big_endian: bool) -> Option<usize> {
    let bytes = data.get(at..at.checked_add(width)?)?;
    let fold = |value: u64, byte: &u8| (value << 8) | u64::from(*byte);
    let value = if big_endian { bytes.iter().fold(0, fold) } else { bytes.iter().rev().fold(0, fold) };
    usize::try_from(value).ok()
}

fn le(data: &[u8], at: usize, width: usize) -> Result<usize, String> {
    read_uint(data, at, width, false).ok_or_else(|| format!("cut off at {at}"))
}

/// The NUL-terminated name at `at`, and its length in bytes.
fn c_string(data: &[u8], at: usize) -> Option<(String, usize)> {
    let rest = data.get(at..)?;
    let end = rest.iter().position(|&byte| byte == 0).unwrap_or(rest.len());
    Some((String::from_utf8_lossy(&rest[..end]).into_owned(), end))
}

/// GNU and COFF: the count, the member offsets (big-endian), then the names, NUL-terminated.
fn gnu_symbols(body: &[u8], width: usize) -> Option<Vec<String>> {
    let count = read_uint(body, 0, width, true)?;
    let mut at = width.checked_add(count.checked_mul(width)?)?;
    let mut names = Vec::with_capacity(count);
    for _ in 0..count {
        let (name, length) = c_string(body, at)?;
        at += length + 1;
        names.push(name);
    }
    Some(names)
}

/// BSD: the size of the entries (name offset, member offset), the entries, the size of the names,
/// the names; little-endian, as on Apple's platforms.
fn bsd_symbols(body: &[u8], width: usize) -> Option<Vec<String>> {
    let entries = read_uint(body, 0, width, false)?;
    let strings_at = width.checked_add(entries)?.checked_add(width)?;
    let strings_size = read_uint(body, width + entries, width, false)?;
    let strings = body.get(strings_at..strings_at.checked_add(strings_size)?)?;
    let mut names = Vec::with_capacity(entries / (2 * width));
    for entry in (0..entries / (2 * width)).map(|index| width + index * 2 * width) {
        let name_at = read_uint(body, entry, width, false)?;
        names.push(c_string(strings, name_at)?.0);
    }
    Some(names)
}

/// The global symbols of one object.
#[derive(Default)]
struct ObjectSymbols {
    /// Defined (or common) global symbols, weak ones included.
    defined: Vec<String>,
    /// Strong references to symbols the object does not define.
    undefined: Vec<String>,
    /// COFF: the names its linker directives (`.drectve`) name.
    directives: Vec<String>,
}

/// Reads the symbol table of a 64-bit little-endian ELF, Mach-O or COFF object.
fn object_symbols(object: &[u8]) -> Result<ObjectSymbols, String> {
    if object.starts_with(b"\x7fELF") {
        elf_symbols(object)
    } else if object.starts_with(&[0xcf, 0xfa, 0xed, 0xfe]) {
        macho_symbols(object)
    } else {
        let coff = Coff::parse(object)?;
        coff.symbols(object)
    }
}

fn elf_symbols(object: &[u8]) -> Result<ObjectSymbols, String> {
    if object.get(4..6) != Some(&[2, 1][..]) {
        return Err("not a 64-bit little-endian ELF object".to_owned());
    }
    let section_headers = le(object, 0x28, 8)?;
    let entry_size = le(object, 0x3a, 2)?;
    let mut count = le(object, 0x3c, 2)?;
    if count == 0 && section_headers != 0 {
        count = le(object, section_headers + 0x20, 8)?;
    }
    let mut symbols = ObjectSymbols::default();
    for index in 0..count {
        let header = section_headers + index * entry_size;
        if le(object, header + 4, 4)? != 2 {
            continue; // SHT_SYMTAB only
        }
        let (table, size) = (le(object, header + 0x18, 8)?, le(object, header + 0x20, 8)?);
        let strings_header = section_headers + le(object, header + 0x28, 4)? * entry_size;
        let strings = le(object, strings_header + 0x18, 8)?;
        let strings_size = le(object, strings_header + 0x20, 8)?;
        let strings = object.get(strings..strings + strings_size).ok_or("the string table is cut off")?;
        for symbol in (table..table + size).step_by(24).skip(1) {
            let name = c_string(strings, le(object, symbol, 4)?).ok_or("a symbol name is out of range")?.0;
            let info = le(object, symbol + 4, 1)?;
            let section = le(object, symbol + 6, 2)?;
            let binding = info >> 4;
            if binding == 0 || name.is_empty() {
                continue; // STB_LOCAL
            }
            if section != 0 {
                symbols.defined.push(name);
            } else if binding == 1 {
                symbols.undefined.push(name);
            }
        }
    }
    Ok(symbols)
}

fn macho_symbols(object: &[u8]) -> Result<ObjectSymbols, String> {
    let commands = le(object, 16, 4)?;
    let mut symbols = ObjectSymbols::default();
    let mut at = 32;
    for _ in 0..commands {
        let (command, size) = (le(object, at, 4)?, le(object, at + 4, 4)?);
        if command == 2 {
            // LC_SYMTAB
            let (table, count) = (le(object, at + 8, 4)?, le(object, at + 12, 4)?);
            let (strings, strings_size) = (le(object, at + 16, 4)?, le(object, at + 20, 4)?);
            let strings = object.get(strings..strings + strings_size).ok_or("the string table is cut off")?;
            for symbol in (0..count).map(|index| table + index * 16) {
                let kind = le(object, symbol + 4, 1)?;
                if kind & 0xe0 != 0 || kind & 0x01 == 0 {
                    continue; // debugging entries and non-external symbols
                }
                let name = c_string(strings, le(object, symbol, 4)?).ok_or("a symbol name is out of range")?.0;
                let weak_reference = le(object, symbol + 6, 2)? & 0x40 != 0;
                if kind & 0x0e != 0 || le(object, symbol + 8, 8)? != 0 {
                    symbols.defined.push(name);
                } else if !weak_reference {
                    symbols.undefined.push(name);
                }
            }
        }
        if size == 0 {
            return Err("a load command has no size".to_owned());
        }
        at += size;
    }
    Ok(symbols)
}

/// The layout of a COFF object: regular, or `/bigobj` (more than 65,279 sections).
struct Coff {
    sections_at: usize,
    sections: usize,
    table: usize,
    count: usize,
    /// The size of a symbol record: 18, or 20 in a `/bigobj` object.
    record: usize,
    /// The section number's width in a record: 2, or 4 in a `/bigobj` object.
    section_width: usize,
}

const BIGOBJ_CLASS: [u8; 16] =
    [0xc7, 0xa1, 0xba, 0xd1, 0xee, 0xba, 0xa9, 0x4b, 0xaf, 0x20, 0xfa, 0xf6, 0x6a, 0xa4, 0xdc, 0xb8];

impl Coff {
    fn parse(object: &[u8]) -> Result<Self, String> {
        let (first, second) = (le(object, 0, 2)?, le(object, 2, 2)?);
        if first == 0 && second == 0xffff {
            if le(object, 4, 2)? >= 2 && object.get(12..28) == Some(&BIGOBJ_CLASS[..]) {
                return Ok(Self {
                    sections_at: 56,
                    sections: le(object, 44, 4)?,
                    table: le(object, 48, 4)?,
                    count: le(object, 52, 4)?,
                    record: 20,
                    section_width: 4,
                });
            }
            return Err("an import object or another anonymous object, which PDFium's library does not have".to_owned());
        }
        // x64, ARM64, ARM64EC, ARM64X, x86, ARMv7
        if !matches!(first, 0x8664 | 0xaa64 | 0xa641 | 0xa64e | 0x14c | 0x1c4) {
            return Err(format!("not an object file of a known format (first bytes {first:#06x})"));
        }
        Ok(Self {
            sections_at: 20 + le(object, 16, 2)?,
            sections: second,
            table: le(object, 8, 4)?,
            count: le(object, 12, 4)?,
            record: 18,
            section_width: 2,
        })
    }

    fn strings(&self) -> usize {
        self.table + self.count * self.record
    }

    /// The name of the symbol record at `at`: inline, or an offset into the string table.
    fn name(&self, object: &[u8], at: usize) -> Result<String, String> {
        let field = object.get(at..at + 8).ok_or("a symbol record is cut off")?;
        if field[..4] == [0, 0, 0, 0] {
            let offset = le(field, 4, 4)?;
            return Ok(c_string(object, self.strings() + offset).ok_or("a symbol name is out of range")?.0);
        }
        let end = field.iter().position(|&byte| byte == 0).unwrap_or(8);
        Ok(String::from_utf8_lossy(&field[..end]).into_owned())
    }

    /// Visits every symbol record (not the auxiliary ones): its offset, section number and storage class.
    fn records(&self, object: &[u8], mut visit: impl FnMut(usize, i64, usize) -> Result<(), String>) -> Result<(), String> {
        let mut index = 0;
        while index < self.count {
            let at = self.table + index * self.record;
            let section = le(object, at + 12, self.section_width)?;
            let section = if self.section_width == 2 { i64::from(section as u16 as i16) } else { i64::from(section as u32 as i32) };
            let class = le(object, at + 12 + self.section_width + 2, 1)?;
            let auxiliary = le(object, at + 12 + self.section_width + 3, 1)?;
            visit(at, section, class)?;
            index += 1 + auxiliary;
        }
        Ok(())
    }

    fn symbols(&self, object: &[u8]) -> Result<ObjectSymbols, String> {
        if self.strings() + 4 > object.len() && self.count > 0 {
            return Err("the symbol table is cut off".to_owned());
        }
        let mut symbols = ObjectSymbols::default();
        self.records(object, |at, section, class| {
            // IMAGE_SYM_CLASS_EXTERNAL, and IMAGE_SYM_CLASS_WEAK_EXTERNAL: a weak definition, which
            // names its default in an auxiliary record.
            if class == 2 {
                let name = self.name(object, at)?;
                if section != 0 || le(object, at + 8, 4)? != 0 {
                    symbols.defined.push(name);
                } else {
                    symbols.undefined.push(name);
                }
            } else if class == 105 {
                symbols.defined.push(self.name(object, at)?);
            }
            Ok(())
        })?;
        for index in 0..self.sections {
            let header = self.sections_at + index * 40;
            if object.get(header..header + 8) == Some(&b".drectve"[..]) {
                let (size, at) = (le(object, header + 16, 4)?, le(object, header + 20, 4)?);
                let text = object.get(at..at + size).ok_or("the .drectve section is cut off")?;
                symbols.directives.extend(directive_symbols(&String::from_utf8_lossy(text)));
            }
        }
        Ok(symbols)
    }

    /// The object with the symbols of `renames` renamed: the new names are appended to the string
    /// table, which COFF places at the end of the object.
    fn rename(&self, object: &[u8], renames: &std::collections::BTreeMap<String, String>) -> Result<Vec<u8>, String> {
        let strings = self.strings();
        let mut output = object.to_vec();
        let mut table = if strings == object.len() {
            4u32.to_le_bytes().to_vec()
        } else {
            if strings + le(object, strings, 4)? != object.len() {
                return Err("data after the string table".to_owned());
            }
            output.split_off(strings)
        };
        self.records(object, |at, _, _| {
            if let Some(new) = renames.get(&self.name(object, at)?) {
                let offset = u32::try_from(table.len()).map_err(|_| "the string table is too large".to_owned())?;
                table.extend_from_slice(new.as_bytes());
                table.push(0);
                output[at..at + 4].copy_from_slice(&[0; 4]);
                output[at + 4..at + 8].copy_from_slice(&offset.to_le_bytes());
            }
            Ok(())
        })?;
        let length = u32::try_from(table.len()).map_err(|_| "the string table is too large".to_owned())?;
        table[..4].copy_from_slice(&length.to_le_bytes());
        output.extend_from_slice(&table);
        Ok(output)
    }
}

/// The symbols that linker directives name (`/INCLUDE:x`, `/ALTERNATENAME:x=y`, in either `/` or
/// `-` form, any case, names quoted or not).
fn directive_symbols(text: &str) -> Vec<String> {
    let mut names = Vec::new();
    for token in text.split(|c: char| c.is_whitespace() || c == '\0') {
        let token = token.trim_matches('"');
        let lower = token.to_ascii_lowercase();
        let Some(option) = lower.strip_prefix('/').or_else(|| lower.strip_prefix('-')) else { continue };
        let value = &token[token.len() - option.len()..];
        let value = if option.starts_with("include:") {
            &value["include:".len()..]
        } else if option.starts_with("alternatename:") {
            &value["alternatename:".len()..]
        } else {
            continue;
        };
        names.extend(value.split('=').map(|name| name.trim_matches('"')).filter(|name| !name.is_empty()).map(str::to_owned));
    }
    names
}

/// Renames the symbols of every object of a COFF library (`Coff::rename`) and writes the library
/// again: both linker members built from the renamed objects, the long-name table and the objects
/// with their headers, only their sizes changed.
fn rename_coff_archive(members: &[Member<'_>], renames: &std::collections::BTreeMap<String, String>) -> Result<Vec<u8>, String> {
    let linker = members.first().filter(|member| member.name == "/").ok_or("no linker member")?;
    let long_names = members.iter().find(|member| member.name == "//");
    let mut objects = Vec::new();
    for member in members.iter().filter(|member| !member.special) {
        let renamed = Coff::parse(member.body).and_then(|coff| coff.rename(member.body, renames));
        let body = renamed.map_err(|e| format!("{}: {e}", member.name))?;
        let defined = object_symbols(&body).map_err(|e| format!("{} (renamed): {e}", member.name))?.defined;
        objects.push((member.header, body, defined));
    }

    let symbols: Vec<(usize, &String)> =
        objects.iter().enumerate().flat_map(|(index, (_, _, defined))| defined.iter().map(move |name| (index, name))).collect();
    let names_size: usize = symbols.iter().map(|(_, name)| name.len() + 1).sum();
    let first_size = 4 + 4 * symbols.len() + names_size;
    let second_size = 4 + 4 * objects.len() + 4 + 2 * symbols.len() + names_size;
    let padded = |size: usize| 60 + size + (size & 1);
    let mut offset = 8 + padded(first_size) + padded(second_size) + long_names.map_or(0, |member| padded(member.body.len()));
    let mut offsets = Vec::with_capacity(objects.len());
    for (_, body, _) in &objects {
        offsets.push(offset);
        offset += padded(body.len());
    }
    let offset_u32 = |value: usize| u32::try_from(value).map_err(|_| "the library is larger than 4 GiB".to_owned());

    let mut output = Vec::with_capacity(offset);
    output.extend_from_slice(b"!<arch>\n");
    let mut first = Vec::with_capacity(first_size);
    first.extend_from_slice(&offset_u32(symbols.len())?.to_be_bytes());
    for (index, _) in &symbols {
        first.extend_from_slice(&offset_u32(offsets[*index])?.to_be_bytes());
    }
    for (_, name) in &symbols {
        first.extend_from_slice(name.as_bytes());
        first.push(0);
    }
    push_member(&mut output, linker.header, &first);

    let mut sorted = symbols.clone();
    sorted.sort_by(|left, right| left.1.as_bytes().cmp(right.1.as_bytes()));
    let mut second = Vec::with_capacity(second_size);
    second.extend_from_slice(&offset_u32(objects.len())?.to_le_bytes());
    for value in &offsets {
        second.extend_from_slice(&offset_u32(*value)?.to_le_bytes());
    }
    second.extend_from_slice(&offset_u32(sorted.len())?.to_le_bytes());
    for (index, _) in &sorted {
        let member = u16::try_from(index + 1).map_err(|_| "more than 65,535 objects".to_owned())?;
        second.extend_from_slice(&member.to_le_bytes());
    }
    for (_, name) in &sorted {
        second.extend_from_slice(name.as_bytes());
        second.push(0);
    }
    push_member(&mut output, linker.header, &second);
    if let Some(member) = long_names {
        push_member(&mut output, member.header, member.body);
    }
    for (header, body, _) in &objects {
        push_member(&mut output, header, body);
    }
    Ok(output)
}

/// Appends a member: `header` with the size of `body`, `body`, and the padding to an even offset.
fn push_member(output: &mut Vec<u8>, header: &[u8], body: &[u8]) {
    output.extend_from_slice(&header[..48]);
    output.extend_from_slice(format!("{:<10}", body.len()).as_bytes());
    output.extend_from_slice(b"`\n");
    output.extend_from_slice(body);
    if body.len() % 2 == 1 {
        output.push(b'\n');
    }
}

/// What a folder without `pdfium.link` links: the libraries `scripts/pdfium/build.py` writes.
fn default_link_manifest(target: &str) -> &'static str {
    if target.contains("apple") {
        "lib:dylib=c++\nlib:framework=CoreFoundation\nlib:framework=CoreGraphics\nlib:framework=CoreText\nlib:framework=Security\n"
    } else if target.contains("android") {
        "lib:dylib=c++_shared\nlib:dylib=log\n"
    } else if target.contains("windows") {
        "lib:dylib=gdi32\nlib:dylib=user32\nlib:dylib=advapi32\n"
    } else {
        "lib:dylib=stdc++\nlib:dylib=m\nlib:dylib=pthread\n"
    }
}

/// SHA-256 (FIPS 180-4) of `data` as lowercase hexadecimal: the build script checks archives
/// without a dependency.
fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98,
        0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786,
        0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8,
        0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
        0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819,
        0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a,
        0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] =
        [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut message = data.to_vec();
    let bit_length = (data.len() as u64).wrapping_mul(8);
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_length.to_be_bytes());
    for block in message.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (i, word) in block.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (state, value) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *state = state.wrapping_add(value);
        }
    }
    let mut hex = String::with_capacity(64);
    for word in h {
        write!(hex, "{word:08x}").expect("write to a string");
    }
    hex
}
