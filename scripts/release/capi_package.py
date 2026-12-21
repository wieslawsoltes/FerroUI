#!/usr/bin/env python3
"""The prebuilt C ABI of a target, as the release ships it (docs/release-components.md, sections 1.2 to 1.6;
#1578).

    python3 scripts/release/capi_package.py --out <dir> [--target <triple>] [--profile dist]
    python3 scripts/release/capi_package.py --out <dir> --libs-from <stage>  # package the libraries of an earlier run
    python3 scripts/release/capi_package.py --out <dir> --universal <arm64 archive> <x86_64 archive>
    python3 scripts/release/capi_package.py --out <dir> --xcframework [--profile dist] [--libs-from <dir>]

Builds `ferroui-capi` twice with the profile:
- the full library (the default features: the desktop platform and the tables of types), whose dynamic
  library carries the ABI version in its name (`libferroui.1.dylib` with that install name,
  `libferroui.so.1` with that SONAME);
- the library by use (`--no-default-features --features desktop`), static only.

Then it writes the archive of the target: `ferroui-capi-<version>-<target>/` with the header, the C++ and
Osprey bindings, the API model, the libraries, the pkg-config and CMake files, the C samples with a
CMakeLists.txt, and the licence and notices (`THIRD-PARTY.md` lists the crates the library links with
their licences, and holds the licence texts of Skia and HarfBuzz). It ends with
`ferroui-capi-<version>-<target>.tar.gz` (`.zip` for Windows) and its SHA-256 file in `--out`.

Without `--target` the host is built, in the target directory of the host (`<target dir>/<profile>`),
which reuses a build made without `--target`. Cargo is `$CARGO` or `cargo`; the target directory is
`$CARGO_TARGET_DIR` or `<repository>/target`.

On macOS the dynamic library is stripped by the linker, not by `strip`, and its string table is checked
for 8-byte alignment: the newest Apple linker refuses to link against a library whose table is not,
which is what Apple's `strip` leaves (docs/release-components.md, section 1.2).

On Windows the libraries keep the crate's names (`ferroui_capi.dll`, its import library
`ferroui_capi.dll.lib` and `ferroui_capi.lib`): an import library names its DLL, so the DLL cannot be
renamed afterwards. The pkg-config and CMake files name the right files on every target.

`--universal` makes `ferroui-capi-<version>-universal-apple-darwin.tar.gz` from the archives of the two
macOS targets (a `.tar.gz` or its unpacked folder): the dynamic library and the static library with the
tables of types, each a `lipo` of the two, with the files of the arm64 archive and pkg-config and
CMake files without the library by use. It builds nothing.

`--xcframework` builds the static library with the tables of types for the iOS device and the two
simulators, without the feature `desktop` (iOS starts through its host, and the ABI has no entry for
it yet: `ferro_app_run` returns `FERRO_NOT_SUPPORTED`), and makes `FerroUI.xcframework` of them with
the headers (`xcodebuild -create-xcframework`; the two simulators are one slice, a `lipo` of both). It
ends with `ferroui-capi-<version>-apple-ios.zip`, which also holds the system libraries a program
links with the library (`share/ferroui/native-libs.txt`), the C tests of the ABI, the API model and
the notices. With `--libs-from` it packages the `stage-<target>` folders of an earlier run in that
folder.
"""

import argparse
import hashlib
import json
import os
import plistlib
import re
import shutil
import subprocess
import sys
import tarfile
import zipfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
CRATE = "ferroui-capi"
NOTICES = os.path.join(os.path.dirname(os.path.abspath(__file__)), "capi-notices")
ABI_RE = re.compile(r"^#define FERRO_ABI_VERSION (\d+)$", re.M)
SAMPLES = ("hello_world.c", "gauge.c", "gauge.h", "pixels.c", "knob.c", "knob.h", "abi_test.c")
BY_USE = ["--no-default-features", "--features", "desktop"]
MACOS_TARGETS = ("aarch64-apple-darwin", "x86_64-apple-darwin")
UNIVERSAL = "universal-apple-darwin"
IOS = "apple-ios"
IOS_TARGETS = ("aarch64-apple-ios", "aarch64-apple-ios-sim", "x86_64-apple-ios")
# Without `desktop`: an iOS application starts through its host, not `ferro_app_run`
# (docs/release-components.md, section 1.2).
IOS_FEATURES = ["--no-default-features", "--features", "type-tables"]
# The C tests of the ABI need no window; the other samples call `ferro_app_run`.
IOS_SAMPLES = ("abi_test.c", "gauge.h")
# Browser WebAssembly (`wasm32-unknown-emscripten`, #2371): static libraries only (no `cdylib`
# because Emscripten `-sSIDE_MODULE=2` clashes with `-sWASM_BINDGEN -sMODULARIZE -sEXPORT_ES6`).
WASM_TARGET = "wasm32-unknown-emscripten"
WASM_FULL_FEATURES = ["--no-default-features", "--features", "browser,type-tables,areas"]
WASM_BY_USE_FEATURES = ["--no-default-features", "--features", "browser"]
# Base Emscripten link flags required to link `libferroui.a` into a browser ES module matching
# `.cargo/config.toml` and `ferroui.js` / `ferroui-loader.js`.
WASM_EMCC_BASE_FLAGS = (
    "-fwasm-exceptions",
    "-mbulk-memory",
    "-mmutable-globals",
    "-msign-ext",
    "-mnontrapping-fptoint",
    "-sWASM_BINDGEN",
    "-sMODULARIZE",
    "-sEXPORT_ES6",
    "-sENVIRONMENT=web",
    "-sALLOW_MEMORY_GROWTH=1",
    "-sSTACK_SIZE=8MB",
    "-sMAX_WEBGL_VERSION=2",
    "-sGL_ENABLE_GET_PROC_ADDRESS=1",
    "-sINVOKE_RUN=0",
    "-sERROR_ON_UNDEFINED_SYMBOLS=0",
)
# The crates whose native libraries are compiled into the library, with the notice of each.
NATIVE_NOTICES = (
    ("skia-bindings", "Skia", "skia-LICENSE",
     "Skia (through `skia-bindings`, with the libraries it builds in: libpng, zlib, libjpeg-turbo, expat, and FreeType "
     "on Linux)"),
    ("harfbuzz-sys", "HarfBuzz", "harfbuzz-COPYING", "HarfBuzz (through `harfbuzz-sys`)"),
)


def run(command, **kwargs):
    print("+ " + " ".join(command), flush=True)
    return subprocess.run(command, check=True, **kwargs)


def host_triple():
    output = subprocess.run(["rustc", "-vV"], capture_output=True, text=True, check=True).stdout
    return re.search(r"^host: (\S+)$", output, re.M).group(1)


def framework_version():
    return subprocess.run([sys.executable, os.path.join(ROOT, "scripts", "release", "crates.py"), "version"],
                          capture_output=True, text=True, check=True).stdout.strip()


def abi_version():
    header = open(os.path.join(ROOT, "src", "FerroUI.CApi", "include", "ferroui.h"), encoding="utf-8").read()
    return int(ABI_RE.search(header).group(1))


def profile_dir(profile):
    return "debug" if profile == "dev" else profile


def kind(target):
    if "apple-darwin" in target:
        return "macos"
    if "apple-ios" in target:
        return "ios"
    if "windows" in target:
        return "windows"
    if "wasm32" in target:
        return "wasm"
    return "linux"


def build(target, explicit_target, profile, features, link_args, rustc_args=(), crate_type=None):
    """Builds the library with `features`; returns the native libraries rustc names for a static link."""
    cargo = os.environ.get("CARGO", "cargo")
    command = [cargo, "rustc", "--locked", "-p", CRATE, "--profile", profile, "--lib", *features]
    if crate_type:
        command += ["--crate-type", crate_type]
    if explicit_target:
        command += ["--target", target]
    command += ["--", "--print", "native-static-libs", *rustc_args]
    for argument in link_args:
        command += ["-C", f"link-arg={argument}"]
    result = run(command, cwd=ROOT, capture_output=True, text=True, env={**os.environ, "CARGO_TERM_COLOR": "never"})
    sys.stderr.write(result.stderr[-4000:])
    found = re.findall(r"native-static-libs: (.*)", result.stdout + result.stderr)
    if not found:
        raise SystemExit("rustc printed no native-static-libs line")
    return found[-1].split()


def output_dir(target, explicit_target, profile):
    base = os.environ.get("CARGO_TARGET_DIR") or os.path.join(ROOT, "target")
    return os.path.join(base, target, profile_dir(profile)) if explicit_target else os.path.join(base, profile_dir(profile))


def file_names(system):
    """(static library, dynamic library, import library or None) as cargo writes them."""
    if system == "windows":
        return "ferroui_capi.lib", "ferroui_capi.dll", "ferroui_capi.dll.lib"
    if system in ("macos", "ios"):
        return "libferroui_capi.a", "libferroui_capi.dylib", None
    if system == "wasm":
        return "libferroui_capi.a", None, None
    return "libferroui_capi.a", "libferroui_capi.so", None


def dynamic_link_args(system, abi):
    """The link arguments and the other rustc arguments of the dynamic library of the release.

    On macOS the linker drops the local symbols and the debug information itself (`-x`, `-S`), and
    rustc does not run `rust-objcopy` afterwards (`-C strip=none`): LLVM objcopy rewrites the
    link-edit data without the 8-byte padding the linker puts before the string table when the
    indirect symbol count is odd, and the macOS 27 linker and dyld refuse a library whose string
    table is not 8-byte aligned (docs/release-components.md, section 1.2; #2258). The linker's own
    stripping gives the same size."""
    if system == "macos":
        return [f"-Wl,-install_name,@rpath/libferroui.{abi}.dylib", "-Wl,-x", "-Wl,-S"], ["-C", "strip=none"]
    if system == "linux":
        return [f"-Wl,-soname,libferroui.so.{abi}"], []
    return [], []


def lipo_arch(target):
    """The name `lipo` gives the architecture of a target."""
    return {"aarch64": "arm64", "x86_64": "x86_64"}[target.split("-")[0]]


def lipo_archs(path):
    return subprocess.run(["lipo", "-archs", path], capture_output=True, text=True, check=True).stdout.split()


def architecture_problems(name, found, expected):
    """What is wrong with the architectures `lipo` finds in a library, as a list of messages."""
    if sorted(found) == sorted(expected):
        return []
    return [f"{name} has the architectures {' '.join(sorted(found)) or '(none)'}, not {' '.join(sorted(expected))}"]


def macho_string_table_aligned(path):
    """Whether the string table of a Mach-O file starts on 8 bytes (None where otool is missing)."""
    if shutil.which("otool") is None:
        return None
    output = subprocess.run(["otool", "-l", path], capture_output=True, text=True, check=True).stdout
    offsets = [int(value) for value in re.findall(r"^\s*stroff (\d+)$", output, re.M)]
    return all(offset % 8 == 0 for offset in offsets)


def place_libraries(system, abi, full_dir, by_use_static, lib):
    """Copies the libraries into `lib` under the names of the release; returns the names for the
    integration files: {"shared", "shared_link", "static", "by_use", "import"}."""
    static, dynamic, import_lib = file_names(system)
    names = {}
    if system == "windows":
        for name in (static, dynamic, import_lib):
            shutil.copy2(os.path.join(full_dir, name), os.path.join(lib, name))
        shutil.copy2(by_use_static, os.path.join(lib, "ferroui_capi-by-use.lib"))
        return {"shared": dynamic, "shared_link": import_lib, "static": static, "by_use": "ferroui_capi-by-use.lib",
                "import": import_lib}
    shutil.copy2(os.path.join(full_dir, static), os.path.join(lib, "libferroui.a"))
    shutil.copy2(by_use_static, os.path.join(lib, "libferroui-by-use.a"))
    names.update(static="libferroui.a", by_use="libferroui-by-use.a")
    if system in ("ios", "wasm"):
        return names
    if system == "macos":
        versioned, plain = f"libferroui.{abi}.dylib", "libferroui.dylib"
    else:
        versioned, plain = f"libferroui.so.{abi}", "libferroui.so"
    shutil.copy2(os.path.join(full_dir, dynamic), os.path.join(lib, versioned))
    os.symlink(versioned, os.path.join(lib, plain))
    names.update(shared=versioned, shared_link=plain)
    return names


def link_flags(libs):
    """rustc's native libraries as linker flags: `-lfoo`, `-framework Foo`, `foo.lib`."""
    flags, index = [], 0
    while index < len(libs):
        item = libs[index]
        if item == "-framework" and index + 1 < len(libs):
            flags.append(f"-framework {libs[index + 1]}")
            index += 2
            continue
        flags.append(item)
        index += 1
    unique = []
    for flag in flags:
        if flag not in unique:
            unique.append(flag)
    return unique


def write_pkgconfig(directory, version, system, names, native):
    os.makedirs(directory, exist_ok=True)
    head = ("prefix=${pcfiledir}/../..\nincludedir=${prefix}/include\nlibdir=${prefix}/lib\n\n"
            f"Version: {version}\nCflags: -I${{includedir}}\n")
    private = " ".join(link_flags(native))
    if system == "windows":
        shared_libs = "${libdir}/" + names["import"]
        static_libs = "${libdir}/" + names["static"]
    else:
        shared_libs = "-L${libdir} -lferroui"
        static_libs = "${libdir}/" + names["static"]
    files = {
        "ferroui.pc": (f"Name: FerroUI\nDescription: The C ABI of FerroUI\nLibs: {shared_libs}\n"),
        "ferroui-static.pc": (f"Name: FerroUI (static)\nDescription: The C ABI of FerroUI, linked statically\n"
                              f"Libs: {static_libs} {private}\n"),
    }
    if system == "ios":
        files.pop("ferroui.pc")
    for name, body in files.items():
        with open(os.path.join(directory, name), "w", encoding="utf-8") as file:
            file.write(head + body)


def write_cmake(directory, version, system, names, native):
    os.makedirs(directory, exist_ok=True)
    flags = link_flags(native)
    # One value: set_target_properties takes pairs of a property and its value, and a list is one
    # string with `;` between its items.
    cmake_libs = '"' + ";".join(flags) + '"' if flags else ""
    lines = [
        "# The C ABI of FerroUI (docs/c-abi.md): find_package(FerroUI CONFIG) with CMAKE_PREFIX_PATH set to the",
        "# folder of the archive. Targets: FerroUI::ferroui (shared), FerroUI::ferroui_static (static, every",
        "# class), FerroUI::ferroui_by_use (static, by use: docs/c-abi.md, section 16).",
        'get_filename_component(_ferroui_prefix "${CMAKE_CURRENT_LIST_DIR}/../../.." ABSOLUTE)',
        "",
    ]
    if "shared" in names:
        lines += [
            "if(NOT TARGET FerroUI::ferroui)",
            "  add_library(FerroUI::ferroui SHARED IMPORTED)",
            "  set_target_properties(FerroUI::ferroui PROPERTIES",
            '    INTERFACE_INCLUDE_DIRECTORIES "${_ferroui_prefix}/include"',
        ]
        if system == "windows":
            lines += [f'    IMPORTED_LOCATION "${{_ferroui_prefix}}/lib/{names["shared"]}"',
                      f'    IMPORTED_IMPLIB "${{_ferroui_prefix}}/lib/{names["import"]}")']
        else:
            # The install name (macOS) or SONAME (Linux) of the library: with `@rpath/` CMake puts the
            # library's folder into the build RPATH of the programs that link it.
            soname = f"@rpath/{names['shared']}" if system == "macos" else names["shared"]
            lines += [f'    IMPORTED_LOCATION "${{_ferroui_prefix}}/lib/{names["shared"]}"',
                      f'    IMPORTED_SONAME "{soname}")']
        lines += ["endif()", ""]
    for target, key in (("ferroui_static", "static"), ("ferroui_by_use", "by_use")):
        if key not in names:
            # The universal macOS archive has no library by use (docs/release-components.md, section 1.2).
            continue
        lines += [
            f"if(NOT TARGET FerroUI::{target})",
            f"  add_library(FerroUI::{target} STATIC IMPORTED)",
            f"  set_target_properties(FerroUI::{target} PROPERTIES",
            '    INTERFACE_INCLUDE_DIRECTORIES "${_ferroui_prefix}/include"',
            f'    IMPORTED_LOCATION "${{_ferroui_prefix}}/lib/{names[key]}"',
            f"    INTERFACE_LINK_LIBRARIES {cmake_libs})" if cmake_libs else "    )",
            "endif()",
            "",
        ]
    lines += ["unset(_ferroui_prefix)", ""]
    with open(os.path.join(directory, "FerroUIConfig.cmake"), "w", encoding="utf-8") as file:
        file.write("\n".join(lines))
    major, minor = version.split(".")[:2]
    with open(os.path.join(directory, "FerroUIConfigVersion.cmake"), "w", encoding="utf-8") as file:
        file.write(f"""# The same major and minor version: before 1.0 a minor version may change the Rust API; the C ABI
# has its own version (ferro_abi_version).
set(PACKAGE_VERSION "{version}")
if(PACKAGE_FIND_VERSION_MAJOR STREQUAL "{major}" AND PACKAGE_FIND_VERSION_MINOR STREQUAL "{minor}")
  set(PACKAGE_VERSION_COMPATIBLE TRUE)
  if(PACKAGE_FIND_VERSION STREQUAL PACKAGE_VERSION)
    set(PACKAGE_VERSION_EXACT TRUE)
  endif()
else()
  set(PACKAGE_VERSION_COMPATIBLE FALSE)
endif()
""")


SAMPLE_CMAKE = """# The C samples against the archive: cmake -S . -B build -DCMAKE_PREFIX_PATH=<archive folder>
cmake_minimum_required(VERSION 3.20)
project(ferroui_samples C)
find_package(FerroUI CONFIG REQUIRED)

# A program linked statically keeps only what it reaches when the linker drops the rest.
function(ferroui_sample name source library)
  add_executable(${name} ${source})
  target_link_libraries(${name} PRIVATE ${library})
  if(APPLE)
    target_link_options(${name} PRIVATE "-Wl,-dead_strip")
  elseif(UNIX)
    target_link_options(${name} PRIVATE "-Wl,--gc-sections")
  endif()
endfunction()

if(TARGET FerroUI::ferroui)
  ferroui_sample(hello_world hello_world.c FerroUI::ferroui)
  ferroui_sample(abi_test abi_test.c FerroUI::ferroui)
endif()
ferroui_sample(hello_world_static hello_world.c FerroUI::ferroui_static)
ferroui_sample(abi_test_static abi_test.c FerroUI::ferroui_static)
# By use: the program registers the classes it uses (docs/c-abi.md, section 16). The universal macOS
# archive has no library by use.
if(TARGET FerroUI::ferroui_by_use)
  ferroui_sample(hello_world_by_use hello_world.c FerroUI::ferroui_by_use)
endif()
"""


def parse_tree(output):
    """{(crate, version): licence} from the lines of `cargo tree` (`<crate> v<version> ...<tab><licence>`)."""
    crates = {}
    for line in output.splitlines():
        if "\t" not in line:
            continue
        package, licence = line.split("\t", 1)
        parts = package.split()
        if len(parts) >= 2:
            crates[(parts[0], parts[1].lstrip("v"))] = licence.strip() or "(none stated)"
    return crates


def third_party_crates(target, explicit_target, features=()):
    """The crates the library links with their licences, for the target and the features of the build."""
    # `cargo tree` builds nothing: the plain cargo, not a wrapper of builds that `$CARGO` may name.
    command = ["cargo", "tree", "--locked", "-p", CRATE, "-e", "normal", "--prefix", "none", "-f", "{p}\t{l}",
               *features]
    if explicit_target:
        command += ["--target", target]
    return parse_tree(subprocess.run(command, cwd=ROOT, capture_output=True, text=True, check=True).stdout)


ROW_RE = re.compile(r"^\| `([^`]+)` \| (\S+) \| (.*) \|$")


def crates_from_third_party(text):
    """The crates of the table of a `THIRD-PARTY.md` that `third_party_text` wrote."""
    return {(match.group(1), match.group(2)): match.group(3)
            for match in map(ROW_RE.match, text.splitlines()) if match}


def third_party_text(crates):
    """`THIRD-PARTY.md`: the crates with their licences, and the licence texts of the native libraries
    that are compiled in (Skia and HarfBuzz with the desktop platform; none without it)."""
    lines = [
        "# Third-party software in the prebuilt C ABI of FerroUI",
        "",
        "The library links the crates below, each under the licence its metadata states (the licence of the",
        "FerroUI crates is MIT; the notices of the code they port are in NOTICE.md). No font is part of the",
        "library: it uses the fonts of the system.",
        "",
        "| Crate | Version | Licence |",
        "| --- | --- | --- |",
    ]
    lines += [f"| `{name}` | {version} | {licence} |" for (name, version), licence in sorted(crates.items())]
    names = {name for name, _ in crates}
    native = [notice for notice in NATIVE_NOTICES if notice[0] in names]
    if native:
        what = " and ".join(description for _, _, _, description in native)
        verb, texts = ("are", "Their licence texts follow.") if len(native) > 1 else ("is", "Its licence text follows.")
        lines += ["", "## Native libraries", "", f"{what} {verb} compiled into the library. {texts}", ""]
        for _, title, name, _ in native:
            with open(os.path.join(NOTICES, name), encoding="utf-8") as notice_file:
                text = notice_file.read().rstrip()
            lines += [f"### {title}", "", "```text", text, "```", ""]
    return "\n".join(lines)


def write_third_party(path, target, explicit_target):
    with open(path, "w", encoding="utf-8") as file:
        file.write(third_party_text(third_party_crates(target, explicit_target)))


def write_archive(out, folder, name, system):
    """`.zip` for Windows and for the iOS xcframework, `.tar.gz` for the others; with its SHA-256 file."""
    if system in ("windows", "ios"):
        archive = os.path.join(out, name + ".zip")
        with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as packed:
            for directory, _, files in os.walk(folder):
                for file in sorted(files):
                    full = os.path.join(directory, file)
                    packed.write(full, os.path.relpath(full, out))
    else:
        archive = os.path.join(out, name + ".tar.gz")
        with tarfile.open(archive, "w:gz") as packed:
            packed.add(folder, arcname=name)
    with open(archive, "rb") as archive_file:
        digest = hashlib.sha256(archive_file.read()).hexdigest()
    with open(archive + ".sha256", "w", encoding="utf-8") as file:
        file.write(f"{digest}  {os.path.basename(archive)}\n")
    return archive


def report(lib, archive):
    """Prints the size of each library of `lib` and of the archive."""
    for entry in sorted(os.listdir(lib)):
        path = os.path.join(lib, entry)
        if os.path.isfile(path) and not os.path.islink(path):
            print(f"{entry}: {os.path.getsize(path) / 1e6:.1f} MB")
    print(f"{os.path.basename(archive)}: {os.path.getsize(archive) / 1e6:.1f} MB")


def fresh(path):
    if os.path.exists(path):
        shutil.rmtree(path)
    os.makedirs(path)
    return path


ARCHIVE_RE = re.compile(r"ferroui-capi-(.+)-(" + "|".join(re.escape(target) for target in MACOS_TARGETS) + ")")


def universal_inputs(paths):
    """The version and {target: path} of the archives of the two macOS targets, given in any order."""
    found = {}
    for path in paths:
        base = os.path.basename(os.path.normpath(path))
        if base.endswith(".tar.gz"):
            base = base[:-len(".tar.gz")]
        match = ARCHIVE_RE.fullmatch(base)
        if match is None:
            raise SystemExit(f"{path}: not the archive of a macOS target (ferroui-capi-<version>-<target>)")
        found[match.group(2)] = (match.group(1), path)
    if sorted(found) != sorted(MACOS_TARGETS):
        raise SystemExit("--universal takes the archives of " + " and ".join(MACOS_TARGETS))
    versions = sorted({version for version, _ in found.values()})
    if len(versions) != 1:
        raise SystemExit("the macOS archives have different versions: " + ", ".join(versions))
    return versions[0], {target: path for target, (_, path) in found.items()}


def unpack(path, into):
    """The folder of an archive: `path` itself when it is a folder, else the archive unpacked into `into`."""
    if os.path.isdir(path):
        return path
    with tarfile.open(path) as packed:
        if hasattr(tarfile, "data_filter"):
            packed.extractall(into, filter="data")
        else:
            packed.extractall(into)
    return os.path.join(into, os.path.basename(path)[:-len(".tar.gz")])


def native_from_pkgconfig(text):
    """The native libraries of a `ferroui-static.pc` (its `Libs` line after the library itself)."""
    for line in text.splitlines():
        if line.startswith("Libs: "):
            return line[len("Libs: "):].split()[1:]
    return []


def universal_names(abi):
    """The libraries of the universal macOS archive: the dynamic one and the static one with the tables of
    types, no library by use (docs/release-components.md, section 1.2)."""
    return {"shared": f"libferroui.{abi}.dylib", "shared_link": "libferroui.dylib", "static": "libferroui.a"}


def package_universal(out, paths):
    """`ferroui-capi-<version>-universal-apple-darwin.tar.gz` from the archives of the two macOS targets."""
    version, inputs = universal_inputs(paths)
    abi = abi_version()
    name = f"ferroui-capi-{version}-{UNIVERSAL}"
    out = os.path.abspath(out)
    folder = fresh(os.path.join(out, name))
    stage = fresh(os.path.join(out, "stage-" + UNIVERSAL))
    folders = {target: unpack(path, stage) for target, path in inputs.items()}
    names = universal_names(abi)

    lib = os.path.join(folder, "lib")
    os.makedirs(lib)
    for key in ("shared", "static"):
        parts = [os.path.join(folders[target], "lib", names[key]) for target in MACOS_TARGETS]
        for part in parts:
            if not os.path.isfile(part):
                raise SystemExit(f"{part}: missing from the archive")
            if key == "shared" and macho_string_table_aligned(part) is False:
                raise SystemExit(f"{part}: the string table is not 8-byte aligned (docs/release-components.md, "
                                 "section 1.2)")
        merged = os.path.join(lib, names[key])
        run(["lipo", "-create", *parts, "-output", merged])
        problems = architecture_problems(names[key], lipo_archs(merged), [lipo_arch(t) for t in MACOS_TARGETS])
        if problems:
            raise SystemExit("\n".join(problems))
    os.symlink(names["shared"], os.path.join(lib, names["shared_link"]))

    # The header, the bindings, the samples and the licence of the arm64 archive: the same files in both.
    base = folders[MACOS_TARGETS[0]]
    for entry in ("include", "share"):
        shutil.copytree(os.path.join(base, entry), os.path.join(folder, entry), symlinks=True)
    for entry in ("LICENSE", "NOTICE.md"):
        shutil.copy2(os.path.join(base, entry), folder)
    with open(os.path.join(folder, "share", "ferroui", "samples", "CMakeLists.txt"), "w", encoding="utf-8") as file:
        file.write(SAMPLE_CMAKE)

    native, crates = [], {}
    for target in MACOS_TARGETS:
        with open(os.path.join(folders[target], "lib", "pkgconfig", "ferroui-static.pc"), encoding="utf-8") as file:
            native += native_from_pkgconfig(file.read())
        with open(os.path.join(folders[target], "THIRD-PARTY.md"), encoding="utf-8") as file:
            crates.update(crates_from_third_party(file.read()))
    write_pkgconfig(os.path.join(lib, "pkgconfig"), version, "macos", names, native)
    write_cmake(os.path.join(lib, "cmake", "FerroUI"), version, "macos", names, native)
    with open(os.path.join(folder, "THIRD-PARTY.md"), "w", encoding="utf-8") as file:
        file.write(third_party_text(crates))
    report(lib, write_archive(out, folder, name, "macos"))
    return 0


def ios_slices(targets):
    """The slices of the xcframework: {"device": [targets], "simulator": [targets]}. A simulator target
    ends in `-sim`, or is x86_64 (an Intel iOS target is a simulator)."""
    slices = {"device": [], "simulator": []}
    for target in targets:
        simulator = target.endswith("-sim") or target.startswith("x86_64-")
        slices["simulator" if simulator else "device"].append(target)
    return slices


def expected_xcframework(slices):
    """{platform variant ("" for a device): architectures} of the libraries of the xcframework."""
    return {("" if slice_name == "device" else slice_name): sorted(lipo_arch(target) for target in targets)
            for slice_name, targets in slices.items() if targets}


def create_xcframework_command(libraries, headers, output):
    command = ["xcodebuild", "-create-xcframework"]
    for library in libraries:
        command += ["-library", library, "-headers", headers]
    return command + ["-output", output]


def xcframework_problems(info, expected):
    """What does not match in the `Info.plist` of the xcframework, as a list of messages: an iOS library
    named `libferroui.a` with its headers per slice, and the architectures of each slice."""
    problems = []
    if info.get("CFBundlePackageType") != "XFWK":
        problems.append(f"the package type is {info.get('CFBundlePackageType')}, not XFWK")
    found = {}
    for library in info.get("AvailableLibraries", []):
        identifier = library.get("LibraryIdentifier", "?")
        if library.get("SupportedPlatform") != "ios":
            problems.append(f"{identifier}: the platform is {library.get('SupportedPlatform')}, not ios")
        if library.get("LibraryPath") != "libferroui.a":
            problems.append(f"{identifier}: the library is {library.get('LibraryPath')}, not libferroui.a")
        if library.get("HeadersPath") != "Headers":
            problems.append(f"{identifier}: no headers")
        found[library.get("SupportedPlatformVariant", "")] = sorted(library.get("SupportedArchitectures", []))
    for variant, architectures in sorted(expected.items()):
        slice_name = variant or "device"
        if variant not in found:
            problems.append(f"no {slice_name} slice")
        elif found[variant] != sorted(architectures):
            problems.append(f"the {slice_name} slice has {' '.join(found[variant])}, not {' '.join(sorted(architectures))}")
    for variant in sorted(found.keys() - expected.keys()):
        problems.append(f"an unexpected slice: {variant or 'device'}")
    return problems


def package_xcframework(out, profile, libs_from):
    """`ferroui-capi-<version>-apple-ios.zip` with `FerroUI.xcframework` of the static libraries."""
    version = framework_version()
    name = f"ferroui-capi-{version}-{IOS}"
    out = os.path.abspath(out)
    folder = fresh(os.path.join(out, name))
    static = file_names("ios")[0]
    staged, native, crates = {}, [], {}
    for target in IOS_TARGETS:
        stage = os.path.join(os.path.abspath(libs_from or out), "stage-" + target)
        library = os.path.join(stage, "full", static)
        if libs_from:
            with open(os.path.join(stage, "native-libs.json"), encoding="utf-8") as file:
                libs = json.load(file)
        else:
            os.makedirs(os.path.join(stage, "full"), exist_ok=True)
            # The static library alone: an iOS application links statically.
            libs = build(target, True, profile, IOS_FEATURES, [], crate_type="staticlib")
            shutil.copy2(os.path.join(output_dir(target, True, profile), static), library)
            with open(os.path.join(stage, "native-libs.json"), "w", encoding="utf-8") as file:
                json.dump(libs, file)
        staged[target] = library
        native += libs
        crates.update(third_party_crates(target, True, IOS_FEATURES))
    if any(crate == "ferroui-desktop" for crate, _ in crates):
        raise SystemExit("the iOS library links ferroui-desktop; it is built without the feature desktop")

    work = fresh(os.path.join(out, "stage-" + IOS))
    headers = os.path.join(work, "Headers")
    os.makedirs(headers)
    shutil.copy2(os.path.join(ROOT, "src", "FerroUI.CApi", "include", "ferroui.h"), headers)
    shutil.copy2(os.path.join(ROOT, "bindings", "cpp", "full", "ferroui.hpp"), headers)
    slices = ios_slices(IOS_TARGETS)
    libraries = []
    for slice_name, targets in slices.items():
        library = os.path.join(work, slice_name, "libferroui.a")
        os.makedirs(os.path.dirname(library))
        if len(targets) == 1:
            shutil.copy2(staged[targets[0]], library)
        else:
            run(["lipo", "-create", *[staged[target] for target in targets], "-output", library])
        problems = architecture_problems(f"the {slice_name} library", lipo_archs(library),
                                         [lipo_arch(target) for target in targets])
        if problems:
            raise SystemExit("\n".join(problems))
        libraries.append(library)
    xcframework = os.path.join(folder, "FerroUI.xcframework")
    run(create_xcframework_command(libraries, headers, xcframework))
    with open(os.path.join(xcframework, "Info.plist"), "rb") as file:
        info = plistlib.load(file)
    problems = xcframework_problems(info, expected_xcframework(slices))
    for library in info.get("AvailableLibraries", []):
        directory = os.path.join(xcframework, library.get("LibraryIdentifier", "?"))
        for entry in ("libferroui.a", os.path.join("Headers", "ferroui.h"), os.path.join("Headers", "ferroui.hpp")):
            if not os.path.isfile(os.path.join(directory, entry)):
                problems.append(f"{library.get('LibraryIdentifier')}: {entry} is missing")
    if problems:
        raise SystemExit("FerroUI.xcframework:\n  " + "\n  ".join(problems))

    share = os.path.join(folder, "share", "ferroui")
    os.makedirs(os.path.join(share, "model"))
    shutil.copy2(os.path.join(ROOT, "bindings", "model", "ferroui-api.json"), os.path.join(share, "model"))
    samples = os.path.join(share, "samples")
    os.makedirs(samples)
    for sample in IOS_SAMPLES:
        shutil.copy2(os.path.join(ROOT, "samples", "CApi", sample), samples)
    # The system libraries a program that links the library links too (rustc's native-static-libs).
    with open(os.path.join(share, "native-libs.txt"), "w", encoding="utf-8") as file:
        file.write(" ".join(link_flags(native)) + "\n")
    shutil.copy2(os.path.join(ROOT, "LICENSE"), folder)
    shutil.copy2(os.path.join(ROOT, "NOTICE.md"), folder)
    with open(os.path.join(folder, "THIRD-PARTY.md"), "w", encoding="utf-8") as file:
        file.write(third_party_text(crates))
    archive = write_archive(out, folder, name, "ios")
    for slice_name in slices:
        library = os.path.join(work, slice_name, "libferroui.a")
        print(f"{slice_name} libferroui.a: {os.path.getsize(library) / 1e6:.1f} MB")
    print(f"{os.path.basename(archive)}: {os.path.getsize(archive) / 1e6:.1f} MB")
    return 0


def wasm_emcc_flags(native_libs):
    """Link flags for linking a C/C++ program with `em++` against the prebuilt browser archive (#2371)."""
    flags = list(WASM_EMCC_BASE_FLAGS)
    for flag in link_flags(native_libs):
        if flag not in flags:
            flags.append(flag)
    return flags


def command_version(command):
    """First line of `<command> --version`, or `(not found)` if unavailable."""
    try:
        out = subprocess.run([command, "--version"], capture_output=True, text=True, check=True).stdout
        return out.strip().splitlines()[0] if out.strip() else ""
    except (FileNotFoundError, subprocess.CalledProcessError):
        return "(not found)"


def wasm_toolchain_info(target, profile):
    """Exact toolchain versions used to produce static wasm32-unknown-emscripten archives (#2371)."""
    return {
        "target": target,
        "profile": profile,
        "rustc": command_version("rustc"),
        "emcc": command_version("emcc"),
        "wasm_bindgen": command_version("wasm-bindgen"),
    }


def package_wasm(out, target, profile, libs_from):
    """Builds and packages `ferroui-capi-<version>-wasm32-unknown-emscripten.tar.gz` (#2371)."""
    version = framework_version()
    name = f"ferroui-capi-{version}-{target}"
    out = os.path.abspath(out)
    folder = fresh(os.path.join(out, name))
    os.makedirs(os.path.join(folder, "lib"))
    stage = os.path.join(out, "stage-" + target)
    os.makedirs(stage, exist_ok=True)
    static, _, _ = file_names("wasm")

    if libs_from:
        full_dir = os.path.join(libs_from, "full")
        by_use_static = os.path.join(libs_from, "by-use-" + static)
        native = json.load(open(os.path.join(libs_from, "native-libs.json"), encoding="utf-8"))
    else:
        built = output_dir(target, True, profile)
        # Build staticlib only (`--crate-type staticlib`) so Cargo never links `cdylib` (`-sSIDE_MODULE=2`).
        build(target, True, profile, WASM_BY_USE_FEATURES, [], crate_type="staticlib")
        by_use_static = os.path.join(stage, "by-use-" + static)
        shutil.copy2(os.path.join(built, static), by_use_static)
        native = build(target, True, profile, WASM_FULL_FEATURES, [], crate_type="staticlib")
        full_dir = os.path.join(stage, "full")
        os.makedirs(full_dir, exist_ok=True)
        shutil.copy2(os.path.join(built, static), os.path.join(full_dir, static))

    with open(os.path.join(stage, "native-libs.json"), "w", encoding="utf-8") as file:
        json.dump(native, file)
    place_libraries("wasm", abi_version(), full_dir, by_use_static, os.path.join(folder, "lib"))

    include = os.path.join(folder, "include")
    os.makedirs(include)
    shutil.copy2(os.path.join(ROOT, "src", "FerroUI.CApi", "include", "ferroui.h"), include)
    shutil.copy2(os.path.join(ROOT, "src", "FerroUI.CApi", "include", "ferroui_helpers.h"), include)
    shutil.copy2(os.path.join(ROOT, "bindings", "cpp", "full", "ferroui.hpp"), include)

    # Build/bundle the browser host JS assets (`ferroui.js`, `storage.js`, `ferroui-sw.js`, `ferroui-loader.js`).
    # `src/Browser/FerroUI.Browser/webapp/build.js` emits bundled assets to `src/Browser/FerroUI.Browser/dist`.
    run(["node", os.path.join(ROOT, "scripts", "browser", "build-webapp.mjs"), "build"], cwd=ROOT)
    web = os.path.join(folder, "web")
    os.makedirs(web)
    webapp_dist = os.path.join(ROOT, "src", "Browser", "FerroUI.Browser", "dist")
    for js_file in ("ferroui.js", "storage.js", "ferroui-sw.js"):
        src = os.path.join(webapp_dist, js_file)
        if not os.path.isfile(src):
            raise SystemExit(f"missing built browser host script: {src}")
        shutil.copy2(src, os.path.join(web, js_file))
    loader_src = os.path.join(ROOT, "scripts", "browser", "threads", "ferroui-loader.js")
    if not os.path.isfile(loader_src):
        raise SystemExit(f"missing browser module loader script: {loader_src}")
    shutil.copy2(loader_src, os.path.join(web, "ferroui-loader.js"))

    share = os.path.join(folder, "share", "ferroui")
    shutil.copytree(os.path.join(ROOT, "bindings", "osprey", "full"), os.path.join(share, "osprey"))
    shutil.copytree(os.path.join(ROOT, "bindings", "osprey", "runtime"), os.path.join(share, "osprey", "runtime"))
    os.makedirs(os.path.join(share, "model"))
    shutil.copy2(os.path.join(ROOT, "bindings", "model", "ferroui-api.json"), os.path.join(share, "model"))

    with open(os.path.join(share, "emcc-flags.txt"), "w", encoding="utf-8") as file:
        file.write("\n".join(wasm_emcc_flags(native)) + "\n")
    with open(os.path.join(share, "toolchain.json"), "w", encoding="utf-8") as file:
        json.dump(wasm_toolchain_info(target, profile), file, indent=2)
        file.write("\n")

    samples = os.path.join(share, "samples")
    os.makedirs(samples)
    shutil.copy2(os.path.join(ROOT, "samples", "CApi", "browser_hello.c"), samples)
    shutil.copy2(os.path.join(ROOT, "samples", "CApi", "browser", "index.html"), samples)
    shutil.copy2(os.path.join(ROOT, "samples", "CApi", "browser", "build.sh"), samples)
    os.chmod(os.path.join(samples, "build.sh"), 0o755)

    shutil.copy2(os.path.join(ROOT, "LICENSE"), folder)
    shutil.copy2(os.path.join(ROOT, "NOTICE.md"), folder)
    with open(os.path.join(folder, "THIRD-PARTY.md"), "w", encoding="utf-8") as file:
        file.write(third_party_text(third_party_crates(target, True, WASM_FULL_FEATURES)))
    report(os.path.join(folder, "lib"), write_archive(out, folder, name, "wasm"))
    return 0


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--out", required=True, help="where the folder and the archive go")
    parser.add_argument("--target", help="the target triple (default: the host, built without --target)")
    parser.add_argument("--profile", default="dist")
    parser.add_argument("--libs-from", help="the stage folder of an earlier run (full/, by-use-<static library>, native-libs.json); "
                                            "with --xcframework the folder of its stage-<target> folders")
    parser.add_argument("--universal", nargs=2, metavar="ARCHIVE",
                        help="make the universal macOS archive from the archives (or their folders) of the two macOS targets")
    parser.add_argument("--xcframework", action="store_true", help="build the iOS targets and make the xcframework")
    options = parser.parse_args()
    if options.universal:
        return package_universal(options.out, options.universal)
    if options.xcframework:
        return package_xcframework(options.out, options.profile, options.libs_from)

    target = options.target or host_triple()
    explicit = options.target is not None
    system = kind(target)
    if system == "ios":
        raise SystemExit("the iOS targets are packaged together: --xcframework")
    if system == "wasm":
        wasm_profile = "browser" if options.profile == "dist" else options.profile
        return package_wasm(options.out, target, wasm_profile, options.libs_from)
    version, abi = framework_version(), abi_version()
    name = f"ferroui-capi-{version}-{target}"
    out = os.path.abspath(options.out)
    folder = os.path.join(out, name)
    if os.path.exists(folder):
        shutil.rmtree(folder)
    os.makedirs(os.path.join(folder, "lib"))
    stage = os.path.join(out, "stage-" + target)
    os.makedirs(stage, exist_ok=True)
    static, dynamic, import_lib = file_names(system)

    if options.libs_from:
        full_dir = os.path.join(options.libs_from, "full")
        by_use_static = os.path.join(options.libs_from, "by-use-" + static)
        native = json.load(open(os.path.join(options.libs_from, "native-libs.json"), encoding="utf-8"))
    else:
        built = output_dir(target, explicit, options.profile)
        # By use first: the full build is the last one in the target directory, so its dynamic library
        # (with the versioned name inside) is the one copied.
        build(target, explicit, options.profile, BY_USE, [])
        by_use_static = os.path.join(stage, "by-use-" + static)
        shutil.copy2(os.path.join(built, static), by_use_static)
        link_args, rustc_args = dynamic_link_args(system, abi)
        native = build(target, explicit, options.profile, [], link_args, rustc_args)
        full_dir = os.path.join(stage, "full")
        os.makedirs(full_dir, exist_ok=True)
        for file in (static, dynamic, import_lib):
            if file and os.path.exists(os.path.join(built, file)):
                shutil.copy2(os.path.join(built, file), os.path.join(full_dir, file))

    # Written at once, so that a failed check below leaves a stage `--libs-from` can package again.
    with open(os.path.join(stage, "native-libs.json"), "w", encoding="utf-8") as file:
        json.dump(native, file)
    names = place_libraries(system, abi, full_dir, by_use_static, os.path.join(folder, "lib"))
    if system == "macos" and "shared" in names:
        aligned = macho_string_table_aligned(os.path.join(folder, "lib", names["shared"]))
        if aligned is False:
            raise SystemExit(f"{names['shared']}: the string table is not 8-byte aligned; the newest Apple linker "
                             "refuses to link against it (docs/release-components.md, section 1.2)")

    include = os.path.join(folder, "include")
    os.makedirs(include)
    shutil.copy2(os.path.join(ROOT, "src", "FerroUI.CApi", "include", "ferroui.h"), include)
    shutil.copy2(os.path.join(ROOT, "src", "FerroUI.CApi", "include", "ferroui_helpers.h"), include)
    shutil.copy2(os.path.join(ROOT, "bindings", "cpp", "full", "ferroui.hpp"), include)
    share = os.path.join(folder, "share", "ferroui")
    shutil.copytree(os.path.join(ROOT, "bindings", "osprey", "full"), os.path.join(share, "osprey"))
    shutil.copytree(os.path.join(ROOT, "bindings", "osprey", "runtime"), os.path.join(share, "osprey", "runtime"))
    os.makedirs(os.path.join(share, "model"))
    shutil.copy2(os.path.join(ROOT, "bindings", "model", "ferroui-api.json"), os.path.join(share, "model"))
    samples = os.path.join(share, "samples")
    os.makedirs(samples)
    for sample in SAMPLES:
        shutil.copy2(os.path.join(ROOT, "samples", "CApi", sample), samples)
    with open(os.path.join(samples, "CMakeLists.txt"), "w", encoding="utf-8") as file:
        file.write(SAMPLE_CMAKE)

    write_pkgconfig(os.path.join(folder, "lib", "pkgconfig"), version, system, names, native)
    write_cmake(os.path.join(folder, "lib", "cmake", "FerroUI"), version, system, names, native)
    shutil.copy2(os.path.join(ROOT, "LICENSE"), folder)
    shutil.copy2(os.path.join(ROOT, "NOTICE.md"), folder)
    write_third_party(os.path.join(folder, "THIRD-PARTY.md"), target, explicit)
    report(os.path.join(folder, "lib"), write_archive(out, folder, name, system))
    return 0


if __name__ == "__main__":
    sys.exit(main())
