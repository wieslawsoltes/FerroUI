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
//! Only the standard library, plus `curl` and `tar` for a download or an archive.

use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const DEFAULT_URL: &str = "https://github.com/wieslawsoltes/FerroUI/releases/download";

fn main() {
    println!("cargo::rustc-check-cfg=cfg(ferroui_pdfium_linked)");
    for variable in [
        "FERROUI_PDFIUM_DIR",
        "FERROUI_PDFIUM_ARCHIVE",
        "FERROUI_PDFIUM_DOWNLOAD",
        "FERROUI_PDFIUM_URL",
        "FERROUI_PDFIUM_REQUIRED",
        "CARGO_NET_OFFLINE",
        "DOCS_RS",
    ] {
        println!("cargo::rerun-if-env-changed={variable}");
    }
    println!("cargo::rerun-if-changed=pdfium-archives.txt");

    let manifest_dir = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let target = env::var("TARGET").expect("TARGET");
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

    link(&root, &target);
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

/// Emits the search path, the library and what `pdfium.link` lists for the target.
fn link(root: &Path, target: &str) {
    let lib = root.join("lib");
    println!("cargo::rustc-link-search=native={}", lib.display());
    println!("cargo::rustc-link-lib=static=pdfium");

    let manifest = root.join("pdfium.link");
    let lines = match fs::read_to_string(&manifest) {
        Ok(text) => text,
        Err(_) => default_link_manifest(target).to_owned(),
    };
    for line in lines.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')) {
        if let Some(library) = line.strip_prefix("lib:") {
            println!("cargo::rustc-link-lib={library}");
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
