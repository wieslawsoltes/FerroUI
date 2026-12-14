#!/usr/bin/env python3
"""The prebuilt C ABI of a target, as the release ships it (docs/release-components.md, sections 1.2 to 1.6;
#1578).

    python3 scripts/release/capi_package.py --out <dir> [--target <triple>] [--profile dist]
    python3 scripts/release/capi_package.py --out <dir> --libs-from <stage>  # package the libraries of an earlier run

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
"""

import argparse
import hashlib
import json
import os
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
    return "linux"


def build(target, explicit_target, profile, features, link_args, rustc_args=()):
    """Builds the library with `features`; returns the native libraries rustc names for a static link."""
    cargo = os.environ.get("CARGO", "cargo")
    command = [cargo, "rustc", "--locked", "-p", CRATE, "--profile", profile, "--lib", *features]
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
    if system == "ios":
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
# By use: the program registers the classes it uses (docs/c-abi.md, section 16).
ferroui_sample(hello_world_by_use hello_world.c FerroUI::ferroui_by_use)
"""


def write_third_party(path, target, explicit_target):
    # `cargo tree` builds nothing: the plain cargo, not a wrapper of builds that `$CARGO` may name.
    command = ["cargo", "tree", "--locked", "-p", CRATE, "-e", "normal", "--prefix", "none", "-f", "{p}\t{l}"]
    if explicit_target:
        command += ["--target", target]
    output = subprocess.run(command, cwd=ROOT, capture_output=True, text=True, check=True).stdout
    crates = {}
    for line in output.splitlines():
        if "\t" not in line:
            continue
        package, licence = line.split("\t", 1)
        parts = package.split()
        if len(parts) >= 2:
            crates[(parts[0], parts[1].lstrip("v"))] = licence.strip() or "(none stated)"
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
    lines += ["", "## Native libraries", "",
              "Skia (through `skia-bindings`, with the libraries it builds in: libpng, zlib, libjpeg-turbo, expat,",
              "and FreeType on Linux) and HarfBuzz (through `harfbuzz-sys`) are compiled into the library. Their",
              "licence texts follow.", ""]
    for title, name in (("Skia", "skia-LICENSE"), ("HarfBuzz", "harfbuzz-COPYING")):
        text = open(os.path.join(NOTICES, name), encoding="utf-8").read().rstrip()
        lines += [f"### {title}", "", "```text", text, "```", ""]
    with open(path, "w", encoding="utf-8") as file:
        file.write("\n".join(lines))


def write_archive(out, folder, name, system):
    if system == "windows":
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
    digest = hashlib.sha256(open(archive, "rb").read()).hexdigest()
    with open(archive + ".sha256", "w", encoding="utf-8") as file:
        file.write(f"{digest}  {os.path.basename(archive)}\n")
    return archive


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--out", required=True, help="where the folder and the archive go")
    parser.add_argument("--target", help="the target triple (default: the host, built without --target)")
    parser.add_argument("--profile", default="dist")
    parser.add_argument("--libs-from", help="the stage folder of an earlier run (full/, by-use-<static library>, native-libs.json)")
    options = parser.parse_args()

    target = options.target or host_triple()
    explicit = options.target is not None
    system = kind(target)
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
    archive = write_archive(out, folder, name, system)
    sizes = {entry: os.path.getsize(os.path.join(folder, "lib", entry))
             for entry in sorted(os.listdir(os.path.join(folder, "lib")))
             if os.path.isfile(os.path.join(folder, "lib", entry)) and not os.path.islink(os.path.join(folder, "lib", entry))}
    for entry, size in sizes.items():
        print(f"{entry}: {size / 1e6:.1f} MB")
    print(f"{os.path.basename(archive)}: {os.path.getsize(archive) / 1e6:.1f} MB")
    return 0


if __name__ == "__main__":
    sys.exit(main())
