#!/usr/bin/env python3
"""Sizes of the C samples of the C ABI (docs/binary-size.md, section 3.7; #978).

    python3 scripts/capi/size_report.py --source <tree> --profile release --json out.json \
        [--markdown summary.md] [--label measured] [--work <dir>]
    python3 scripts/capi/size_report.py --compare measured.json baseline.json [--markdown summary.md] \
        [--gate] [--allow-growth hello_world,gauge]

Builds `ferroui-capi` of the tree `--source` with the profile, in the full mode (the default
features) and, where the tree has it, the by-use mode (`--no-default-features --features
desktop`, docs/c-abi.md, section 16), and links `samples/CApi/hello_world.c` and `gauge.c`
against each library on macOS:

- static: the program with `libferroui_capi.a` and the native libraries rustc names
  (`--print native-static-libs`), `-Wl,-dead_strip`, with a link map;
- dynamic: the program against `libferroui_capi.dylib`, `-Wl,-dead_strip`.

For each it records the size as written and stripped, `size -m` of the stripped static program
(the `__TEXT` segment and the `__text` section), the stripped dynamic library, and the static
program by crate from the link map (`size_by_crate.py`).

A binary of the size gate is measured by the bytes of its sections (`section_bytes`: on Mach-O
the sections of every segment, `__TEXT`, `__DATA_CONST`, `__DATA`; on ELF the allocated
sections), not by its file size: the segments of a Mach-O file on arm64 are padded to pages of
16 KiB, so a few bytes that cross a page boundary would show as 16 KiB of growth, and 16 KiB of
growth inside the slack of a page would show as none. The file size of each binary stays in the
report as information (`dylib_stripped`, `stripped`).

With the by-use library it also measures the cases of the C ABI size gate (docs/c-abi.md, section
17.2; #2119), where the tree has `scripts/capi/app_library.py`:

- the per-application libraries of the sample manifests (`APPS`): the exports of each selection
  (`app_library.py`, which also writes its fingerprint) linked from the by-use archive into a
  stripped shared library with dead stripping and a link map. The archive is built once: a
  selection changes only the value of the fingerprint the library returns, not its size;
- the pay-for-use rows: the hello world classes with the core calls alone, and with each area of
  the model (`areas`) added, and the growth of the library each area adds. An area behind Cargo
  features (`areas[].features`) is linked from a by-use archive built with exactly those features
  (one build per set of features); the core row, the samples and the static programs keep the
  plain by-use archive;
- the root check of each per-application library: its exported `ferro_` symbols (`nm`) are the
  export list of the selection, and its link map names no `ferro_` function outside it (no call
  of an unselected area). `--compare` writes the table of two
reports (the ref against the baseline). With `--gate` it also holds the ref to the rules of the
size gate and exits with 1 when one fails: the per-application libraries and the static by-use
programs at +0 against the baseline (`--allow-growth` names the manifests that use the change,
whose growth is reported); each area within its pay-for-use budget; the root check clean. The
growth of the full library is reported with its crates, not held. The script measures any tree, also one from before it
existed: the workflow runs the copy of its own commit with `--source`.

Cargo is `cargo`, or `$CARGO`; `--cargo-config` adds `--config` values to its builds; the target
directory is `$CARGO_TARGET_DIR`, else `<tree>/target`.
"""

import argparse
import json
import os
import re
import shutil
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import size_by_crate  # noqa: E402

SAMPLES = ("hello_world", "gauge")
# The manifests of the per-application libraries of the size gate, by name.
APPS = {
    "hello_world": "samples/CApi/hello_world.ferroui.json",
    "gauge": "samples/CApi/gauge.ferroui.json",
    "counter": "samples/CApi/osprey-bindings/counter/ferroui.json",
    "temperature_signals": "samples/CApi/osprey-bindings/temperature_signals/ferroui.json",
}
# The manifest the pay-for-use rows add each area to.
PAY_FOR_USE_BASE = "hello_world"
MODES = {
    "full": [],
    "by-use": ["--no-default-features", "--features", "desktop"],
}


def link_environment():
    """The environment of the C links: on macOS with `SDKROOT` set (from `xcrun`) when it is not,
    so that `cc` finds the libraries rustc names (`-lm`, `-liconv`) the way rustc's own link does."""
    env = dict(os.environ)
    if sys.platform == "darwin" and not env.get("SDKROOT"):
        sdk = subprocess.run(["xcrun", "--sdk", "macosx", "--show-sdk-path"], text=True, capture_output=True)
        if sdk.returncode == 0 and sdk.stdout.strip():
            env["SDKROOT"] = sdk.stdout.strip()
    return env


LINK_ENV = None


def run(command, cwd=None, capture=False, environment=None):
    global LINK_ENV
    if LINK_ENV is None:
        LINK_ENV = link_environment()
    print("+ " + "".join(f"{name}={value} " for name, value in sorted((environment or {}).items())) + " ".join(command),
          flush=True)
    result = subprocess.run(command, cwd=cwd, env=dict(LINK_ENV, **(environment or {})), text=True, stdout=subprocess.PIPE if capture else None,
                            stderr=subprocess.STDOUT if capture else None, check=False)
    if result.returncode != 0:
        if capture:
            print(result.stdout[-6000:])
        raise SystemExit(f"failed ({result.returncode}): {' '.join(command)}")
    return result.stdout if capture else ""


def has_by_use(source):
    """Whether the tree has the by-use mode (the feature `type-tables` of ferroui-capi)."""
    with open(os.path.join(source, "src", "FerroUI.CApi", "Cargo.toml"), encoding="utf-8") as file:
        return re.search(r"^type-tables\s*=", file.read(), re.M) is not None


def build(source, profile, mode, options, features=None, environment=None):
    """Builds the library of a mode and returns its native libraries (the link line of a static
    program, after the archive). `features` are added to the features of the mode (the features
    of an area, for its pay-for-use row), and `environment` to the variables of the build (those
    of the selection of the row, `selection_environment`)."""
    cargo = os.environ.get("CARGO", "cargo")
    # Touch the root of the crate so that rustc runs and prints the native libraries.
    os.utime(os.path.join(source, "src", "FerroUI.CApi", "lib.rs"))
    flags = with_features(MODES[mode], features or [])
    command = [cargo, "rustc", "--locked", "--profile", profile, "-p", "ferroui-capi", "--lib", *flags]
    for value in options.cargo_config:
        command += ["--config", value]
    command += ["--", "--print", "native-static-libs"]
    output = run(command, cwd=source, capture=True, environment=environment)
    # Without the colours of a terminal (`CARGO_TERM_COLOR=always` on CI), whose escape sequences
    # would end the last library of the line (`-lm` followed by a reset).
    output = re.sub(r"\x1b\[[0-9;]*m", "", output)
    found = re.findall(r"native-static-libs: (.*)", output)
    if not found:
        raise SystemExit("rustc printed no native-static-libs line")
    return found[-1].split()


def with_features(flags, features):
    """Cargo flags with `features` added to their `--features`, or as a `--features` of their own."""
    if not features:
        return list(flags)
    flags = list(flags)
    if "--features" in flags:
        at = flags.index("--features") + 1
        flags[at] = ",".join([*flags[at].split(","), *features])
        return flags
    return [*flags, "--features", ",".join(features)]


def area_features(area):
    """The Cargo features of `ferroui-capi` an area of the model needs (`features`; `feature` in a
    model from before the list), sorted."""
    features = area.get("features")
    if features is None:
        features = [area["feature"]] if area.get("feature") else []
    return sorted(set(features))


def area_archive(source, directory, profile, options, features, cache, environment=None):
    """The by-use archive with `features` added, built once per set of features and variables:
    (archive, native libraries). The plain by-use archive is the one of the libraries of the
    samples, of the static programs and of the core row; an area's row is built with exactly its
    own features, so that its growth is what the area costs, and nothing of another area, and with
    the variables of its selection (`environment`), as the library of a manifest is."""
    key = (tuple(features), tuple(sorted((environment or {}).items()))) if environment else tuple(features)
    if key not in cache:
        native = build(source, profile, "by-use", options, list(features), environment)
        target = os.environ.get("CARGO_TARGET_DIR") or os.path.join(source, "target")
        name = "-".join(features) + (f"-{len(cache)}" if environment else "")
        out = os.path.join(directory, "areas", name)
        os.makedirs(out, exist_ok=True)
        archive = os.path.join(out, "libferroui_capi.a")
        shutil.copy(os.path.join(target, profile, "libferroui_capi.a"), archive)
        cache[key] = (archive, native)
    return cache[key]


def text_sizes(path):
    """`__TEXT` and `__text` of a Mach-O file, from `size -m`."""
    output = subprocess.run(["size", "-m", path], text=True, capture_output=True, check=True).stdout
    segment = re.search(r"Segment __TEXT: (\d+)", output)
    section = re.search(r"Section __text: (\d+)", output)
    return int(segment.group(1)) if segment else 0, int(section.group(1)) if section else 0


def stripped_copy(path, keep_exports=False):
    out = path + ".stripped"
    subprocess.run(["strip", *(["-x"] if keep_exports else []), "-o", out, path], check=True)
    return os.path.getsize(out)


# Mach-O (64-bit, little endian) and ELF constants of `section_bytes`.
MH_MAGIC_64 = 0xFEEDFACF
LC_SEGMENT_64 = 0x19
SHF_ALLOC = 0x2


def section_bytes(path):
    """The bytes of the sections of a binary: on Mach-O the sizes of the sections of every
    segment (`__TEXT`, `__DATA_CONST`, `__DATA`, ...; `__LINKEDIT` has none), on ELF the sizes of
    the allocated sections (`SHF_ALLOC`). Unlike the file size, it does not move in pages: the
    measure of the size gate (docs/c-abi.md, section 17.2)."""
    with open(path, "rb") as file:
        data = file.read()
    if int.from_bytes(data[:4], "little") == MH_MAGIC_64:
        return macho_section_bytes(data)
    if data[:4] == b"\x7fELF":
        return elf_section_bytes(data)
    raise SystemExit(f"{path}: neither a 64-bit Mach-O file nor an ELF file")


def macho_section_bytes(data):
    """The sum of the `size` of every `section_64` of the `LC_SEGMENT_64` load commands."""
    commands = int.from_bytes(data[16:20], "little")
    offset, total = 32, 0  # after `mach_header_64`
    for _ in range(commands):
        command, size = int.from_bytes(data[offset:offset + 4], "little"), int.from_bytes(data[offset + 4:offset + 8], "little")
        if command == LC_SEGMENT_64:
            sections = int.from_bytes(data[offset + 64:offset + 68], "little")
            for index in range(sections):
                section = offset + 72 + 80 * index  # `segment_command_64`, then `section_64` each
                total += int.from_bytes(data[section + 40:section + 48], "little")
        offset += size
    return total


def elf_section_bytes(data):
    """The sum of `sh_size` of the sections with `SHF_ALLOC` (what is loaded; not the symbol
    table or debugging information)."""
    wide, order = data[4] == 2, "little" if data[5] == 1 else "big"
    number = lambda start, width: int.from_bytes(data[start:start + width], order)  # noqa: E731
    if wide:
        table, entry, count = number(0x28, 8), number(0x3A, 2), number(0x3C, 2)
        flags, size, width = 8, 32, 8
    else:
        table, entry, count = number(0x20, 4), number(0x2E, 2), number(0x30, 2)
        flags, size, width = 8, 20, 4
    total = 0
    for index in range(count):
        header = table + entry * index
        if number(header + flags, width) & SHF_ALLOC:
            total += number(header + size, width)
    return total


def measured_bytes(data, key="sections", fallback="dylib_stripped"):
    """The bytes the gate compares: the section bytes, or the file size in a report from before
    them."""
    if data is None:
        return None
    return data.get(key, data.get(fallback))


def measure_mode(source, profile, mode, work, options):
    native = build(source, profile, mode, options)
    target = os.environ.get("CARGO_TARGET_DIR") or os.path.join(source, "target")
    built = os.path.join(target, profile)
    directory = os.path.join(work, mode)
    dynamic_dir = os.path.join(directory, "dynamic")
    os.makedirs(dynamic_dir, exist_ok=True)
    archive = os.path.join(directory, "libferroui_capi.a")
    dylib = os.path.join(dynamic_dir, "libferroui_capi.dylib")
    shutil.copy(os.path.join(built, "libferroui_capi.a"), archive)
    shutil.copy(os.path.join(built, "libferroui_capi.dylib"), dylib)
    subprocess.run(["install_name_tool", "-id", "@rpath/libferroui_capi.dylib", dylib], check=True)
    result = {
        "library": {
            "archive": os.path.getsize(archive),
            "dylib": os.path.getsize(dylib),
            "dylib_stripped": stripped_copy(dylib, keep_exports=True),
            "sections": section_bytes(dylib + ".stripped"),
        },
        "native_libs": " ".join(native),
        "samples": {},
    }
    include = ["-I", os.path.join(source, "src", "FerroUI.CApi", "include"), "-I", os.path.join(source, "samples", "CApi")]
    for sample in SAMPLES:
        program = os.path.join(source, "samples", "CApi", f"{sample}.c")
        if not os.path.exists(program):
            continue  # a tree from before the sample
        static = os.path.join(directory, f"{sample}-static")
        link_map = static + ".map"
        run(["cc", "-std=c11", "-O2", *include, program, archive, *native, "-Wl,-dead_strip", f"-Wl,-map,{link_map}",
             "-o", static])
        stripped = stripped_copy(static)
        segment, section = text_sizes(static + ".stripped")
        with open(link_map, encoding="utf-8", errors="replace") as file:
            crates = size_by_crate.read_ld64(file)
        dynamic = os.path.join(dynamic_dir, sample)
        run(["cc", "-std=c11", "-O2", *include, program, "-L", dynamic_dir, "-lferroui_capi", "-Wl,-dead_strip",
             "-Wl,-rpath,@executable_path", "-o", dynamic])
        dynamic_stripped = stripped_copy(dynamic)
        result["samples"][sample] = {
            "static": {
                "raw": os.path.getsize(static),
                "stripped": stripped,
                "sections": section_bytes(static + ".stripped"),
                "text_segment": segment,
                "text_section": section,
                "crates": dict(sorted(crates.items(), key=lambda item: -item[1])),
            },
            "dynamic": {
                "raw": os.path.getsize(dynamic),
                "stripped": dynamic_stripped,
                "with_library": dynamic_stripped + result["library"]["dylib_stripped"],
            },
        }
        os.remove(link_map)
    if mode == "by-use":
        apps = measure_apps(source, directory, archive, native,
                            lambda features, cache, environment=None: area_archive(
                                source, directory, profile, options, features, cache, environment))
        if apps:
            result["apps"] = apps
    return result


def defined_exports(path):
    """The `ferro_` symbols a shared library exports (`nm -gU`), without the leading underscore."""
    output = subprocess.run(["nm", "-gU", path], text=True, capture_output=True, check=True).stdout
    return sorted({line.split()[-1][1:] for line in output.splitlines()
                   if line.split() and line.split()[-1].startswith("_ferro_")})


def abi_functions(source):
    """The functions of the ABI of a tree: the calls of its model and the entries of its classes.
    Other `ferro_` symbols of the native code a library links (the glue of a renderer) are not
    calls of the ABI and are not selected."""
    with open(os.path.join(source, "bindings", "model", "ferroui-api.json"), encoding="utf-8") as file:
        model = json.load(file)
    return ({function["name"] for function in model["abi"]["functions"]}
            | {cls["entry"] for cls in model["classes"] if cls.get("entry")})


def linked_functions(link_map, functions=None):
    """The `ferro_` functions of the ABI a link map has in its symbol table (exact C names, not the
    mangled names of Rust), of `functions` when it is given."""
    found, live = set(), False
    with open(link_map, encoding="utf-8", errors="replace") as file:
        for line in file:
            if line.startswith("# Symbols:"):
                live = True
            elif line.startswith("# Dead Stripped Symbols:"):
                break
            elif live:
                match = re.match(r"0x[0-9A-Fa-f]+\s+0x[0-9A-Fa-f]+\s+\[\s*\d+\]\s+_(ferro_[a-z0-9_]+)\s*$", line)
                if match and (functions is None or match.group(1) in functions):
                    found.add(match.group(1))
    return sorted(found)


def link_app(name, manifest, source, directory, archive, native):
    """The library of one manifest: its exports from the tree's `app_library.py`, linked from the
    by-use archive. Returns its sizes, its exports and what the root check found."""
    out = os.path.join(directory, "apps", name)
    os.makedirs(out, exist_ok=True)
    run([sys.executable, os.path.join(source, "scripts", "capi", "app_library.py"), manifest, "--out", out], cwd=source,
        capture=True)
    with open(os.path.join(out, "selection.json"), encoding="utf-8") as file:
        selection = json.load(file)
    with open(os.path.join(out, "exports.txt"), encoding="utf-8") as file:
        exports = sorted(line.strip()[1:] for line in file if line.strip())
    dylib = os.path.join(out, "libferroui_capi.dylib")
    link_map = dylib + ".map"
    run(["cc", "-dynamiclib", "-o", dylib, "-install_name", "@rpath/libferroui_capi.dylib",
         f"-Wl,-exported_symbols_list,{os.path.join(out, 'exports.txt')}", "-Wl,-dead_strip",
         *[f"-Wl,-u,_{export}" for export in exports], archive, *native, f"-Wl,-map,{link_map}"])
    exported = defined_exports(dylib)
    linked = linked_functions(link_map, abi_functions(source))
    os.remove(link_map)
    problems = []
    if exported != exports:
        missing, extra = sorted(set(exports) - set(exported)), sorted(set(exported) - set(exports))
        problems.append(f"exports differ from the selection: {len(missing)} missing {missing[:5]}, "
                        f"{len(extra)} extra {extra[:5]}")
    outside = sorted(set(linked) - set(exports))
    if outside:
        problems.append(f"the link map has {len(outside)} functions outside the selection: {outside[:8]}")
    return {
        "manifest": os.path.relpath(manifest, source),
        "fingerprint": selection.get("fingerprint"),
        "exports": len(exports),
        "dylib": os.path.getsize(dylib),
        "dylib_stripped": stripped_copy(dylib, keep_exports=True),
        "sections": section_bytes(dylib + ".stripped"),
        "root_problems": problems,
    }


def selection_environment(source, manifest, directory, name):
    """The variables a library of `manifest` is built with (`environment` of the `selection.json`
    the tree's `app_library.py` writes, its function table `table.txt` as a path), when they name
    a function table (docs/c-abi.md, section 28): an area row built with the features of the table
    holds the calls of its selection, as the library of an application does, not every call. Empty
    for a tree without tables, whose area rows build as before."""
    out = os.path.join(directory, "apps", name)
    os.makedirs(out, exist_ok=True)
    run([sys.executable, os.path.join(source, "scripts", "capi", "app_library.py"), manifest, "--out", out], cwd=source,
        capture=True)
    path = os.path.join(out, "selection.json")
    if not os.path.exists(path):
        return {}
    with open(path, encoding="utf-8") as file:
        environment = json.load(file).get("environment", {})
    if "FERROUI_CAPI_TABLE" not in environment:
        return {}
    return {name: os.path.join(out, value) if name in ("FERROUI_CAPI_TABLE", "FERROUI_CAPI_EVENTS") else value
            for name, value in environment.items()}


def measure_apps(source, directory, archive, native, archive_with=None):
    """The cases of the size gate on the by-use archive of the tree: the libraries of `APPS`, and
    the pay-for-use rows of the areas of its model. Nothing for a tree without
    `scripts/capi/app_library.py`. `archive_with(features, cache)` builds the by-use archive with
    the features of an area (`area_archive`); an area without features is linked from the plain
    archive."""
    if not os.path.exists(os.path.join(source, "scripts", "capi", "app_library.py")):
        return {}
    apps = {}
    for name, manifest in APPS.items():
        path = os.path.join(source, manifest)
        if os.path.exists(path):
            apps[name] = link_app(name, path, source, directory, archive, native)
    with open(os.path.join(source, "bindings", "model", "ferroui-api.json"), encoding="utf-8") as file:
        areas = json.load(file).get("areas", [])
    with open(os.path.join(source, APPS[PAY_FOR_USE_BASE]), encoding="utf-8") as file:
        classes = json.load(file).get("classes", [])
    variants = os.path.join(directory, "pay-for-use")
    os.makedirs(variants, exist_ok=True)
    pay_for_use = {}
    cache = {}
    for area in [None, *areas]:
        label = "core" if area is None else area["name"]
        features = [] if area is None else area_features(area)
        manifest = os.path.join(variants, f"{label}.ferroui.json")
        with open(manifest, "w", encoding="utf-8") as file:
            json.dump({"classes": classes, "abi": [] if area is None else [area["name"]]}, file)
        row_archive, row_native = archive, native
        if features and archive_with is not None:
            environment = selection_environment(source, manifest, directory, f"pay-for-use-{label}")
            if environment:
                row_archive, row_native = archive_with(features, cache, environment)
            else:
                row_archive, row_native = archive_with(features, cache)
        linked = link_app(f"pay-for-use-{label}", manifest, source, directory, row_archive, row_native)
        pay_for_use[label] = {"dylib_stripped": linked["dylib_stripped"], "sections": linked.get("sections"),
                              "exports": linked["exports"],
                              "budget_bytes": None if area is None else area.get("budget_bytes"),
                              "features": features, "root_problems": linked["root_problems"]}
    return {"libraries": apps, "pay_for_use": pay_for_use}


def mb(value):
    return f"{value / 1e6:.2f}" if isinstance(value, (int, float)) else "n/a"


def report_markdown(report):
    lines = [f"### C samples: `{report['label']}` at `{report['commit'][:12]}`, profile `{report['profile']}`", ""]
    lines.append("| Sample | Mode | Static, stripped | `__TEXT` | `__text` | Dynamic, stripped (with the library) |")
    lines.append("| --- | --- | ---: | ---: | ---: | ---: |")
    for mode, data in report["modes"].items():
        for sample, sizes in data["samples"].items():
            static, dynamic = sizes["static"], sizes["dynamic"]
            lines.append(f"| `{sample}.c` | {mode} | {mb(static['stripped'])} | {mb(static['text_segment'])} | "
                         f"{mb(static['text_section'])} | {mb(dynamic['stripped'])} ({mb(dynamic['with_library'])}) |")
    lines.append("")
    lines.append("MB. Libraries: " + "; ".join(
        f"{mode}: archive {mb(data['library']['archive'])}, dylib {mb(data['library']['dylib'])}, "
        f"stripped {mb(data['library']['dylib_stripped'])}" for mode, data in report["modes"].items()))
    lines.append("")
    for mode, data in report["modes"].items():
        if "hello_world" not in data["samples"]:
            continue
        crates = data["samples"]["hello_world"]["static"]["crates"]
        top = list(crates.items())[:10]
        lines.append(f"`hello_world.c`, {mode}, static, by crate (MB of symbols, total "
                     f"{mb(sum(crates.values()))}): " + ", ".join(f"{name} {mb(size)}" for name, size in top))
        lines.append("")
    apps = report["modes"].get("by-use", {}).get("apps")
    if apps:
        lines.append("Per-application libraries (by use, stripped): " + ", ".join(
            f"`{name}` {mb(data['dylib_stripped'])} ({data['exports']} exports)" for name, data in apps["libraries"].items()))
        core = apps["pay_for_use"].get("core")
        lines.append("")
        lines.append("Pay for use, the hello world classes with one area added (bytes of the sections; of the file): " + ", ".join(
            f"{label} {measured_bytes(data) - measured_bytes(core):+,} bytes "
            f"(file {data['dylib_stripped'] - core['dylib_stripped']:+,})"
            + (f" (budget {data['budget_bytes']:,})" if data["budget_bytes"] else "")
            for label, data in apps["pay_for_use"].items() if label != "core" and core))
        lines.append("")
        problems = [f"`{name}`: {problem}" for name, data in [*apps["libraries"].items(), *apps["pay_for_use"].items()]
                    for problem in data["root_problems"]]
        lines.append("Root check: " + ("; ".join(problems) if problems else "every library exports its selection and links no call outside it"))
        lines.append("")
    if "by-use" not in report["modes"]:
        lines.append("The tree has no by-use mode (the feature `type-tables` of ferroui-capi).")
        lines.append("")
    return "\n".join(lines) + "\n"


def compare_markdown(measured, baseline):
    lines = [f"### C samples: `{measured['label']}` against `{baseline['label']}`, profile `{measured['profile']}`", "",
             "| Sample | Mode | Link | Ref | Baseline | Change |", "| --- | --- | --- | ---: | ---: | ---: |"]
    for mode in MODES:
        for sample in SAMPLES:
            for link, key in (("static", "stripped"), ("dynamic + library", "with_library")):
                group = "static" if link == "static" else "dynamic"
                values = []
                for report in (measured, baseline):
                    found = report["modes"].get(mode, {}).get("samples", {}).get(sample)
                    values.append(found[group][key] if found else None)
                ref, base = values
                change = f"{(ref - base) / 1e6:+.2f} ({100 * (ref - base) / base:+.1f} %)" if ref and base else "n/a"
                lines.append(f"| `{sample}.c` | {mode} | {link} | {mb(ref)} | {mb(base)} | {change} |")
    # The full mode of the baseline is the before of the by-use mode of the ref.
    full, by_use = baseline["modes"].get("full"), measured["modes"].get("by-use")
    if full and by_use:
        common = [sample for sample in SAMPLES if sample in full["samples"] and sample in by_use["samples"]]
        lines += ["", "By use (ref) against the full mode (baseline), static, stripped: " + ", ".join(
            f"`{sample}.c` {mb(by_use['samples'][sample]['static']['stripped'])} against "
            f"{mb(full['samples'][sample]['static']['stripped'])}" for sample in common)]
    return "\n".join(lines) + "\n"


def gate(measured, baseline, allowed):
    """The rules of the size gate on the ref (`measured`) against the baseline: the lines of its
    table and the failures."""
    lines = [f"### C ABI size gate: `{measured['label']}` against `{baseline['label']}`, profile `{measured['profile']}`", "",
             "| Case | Ref | Baseline | Change | Rule | Verdict |", "| --- | ---: | ---: | ---: | --- | --- |"]
    failures = []

    def row(case, ref_data, base_data, rule, held, key="sections", fallback="dylib_stripped"):
        # The bytes of the sections, held; the change of the file size, reported in the rule.
        ref, base = measured_bytes(ref_data, key, fallback), measured_bytes(base_data, key, fallback)
        files = [data.get(fallback) if data else None for data in (ref_data, base_data)]
        if None not in files and files[0] != files[1]:
            rule = f"{rule} (file {files[0] - files[1]:+,})"
        change = ref - base if ref is not None and base is not None else None
        if ref is None:
            verdict = "missing"
            failures.append(f"{case}: missing in the ref")
        elif base is None:
            verdict = "new"
        elif change > 0 and held:
            verdict = "FAILED"
            failures.append(f"{case}: {change:+,} bytes")
        elif change > 0:
            verdict = "grows (reported)"
        else:
            verdict = "ok"
        cell = lambda value: f"{value:,}" if value is not None else "-"  # noqa: E731
        lines.append(f"| {case} | {cell(ref)} | {cell(base)} | {f'{change:+,}' if change is not None else ''} | {rule} | {verdict} |")

    ref_use, base_use = measured["modes"].get("by-use", {}), baseline["modes"].get("by-use", {})
    ref_apps = ref_use.get("apps", {}).get("libraries", {})
    base_apps = base_use.get("apps", {}).get("libraries", {})
    for name in APPS:
        if name not in ref_apps and name not in base_apps:
            continue
        held = name not in allowed
        row(f"`{name}` library", ref_apps.get(name), base_apps.get(name), "+0" if held else "uses the change", held)
    for sample in SAMPLES:
        found = [report.get("samples", {}).get(sample, {}).get("static") for report in (ref_use, base_use)]
        held = sample not in allowed
        row(f"`{sample}.c` static, by use", found[0], found[1], "+0" if held else "uses the change", held,
            fallback="stripped")
    ref_full, base_full = measured["modes"].get("full", {}), baseline["modes"].get("full", {})
    row("full library", ref_full.get("library"), base_full.get("library"), "reported", False)
    row("by-use library", ref_use.get("library"), base_use.get("library"), "reported", False)
    pay = ref_use.get("apps", {}).get("pay_for_use", {})
    core = measured_bytes(pay.get("core"))
    for label, data in pay.items():
        if label == "core" or core is None:
            continue
        growth, budget = measured_bytes(data) - core, data.get("budget_bytes")
        file_growth = data["dylib_stripped"] - pay["core"]["dylib_stripped"]
        if budget is None:
            verdict = "no budget yet (reported)"
        elif growth > budget:
            verdict = "FAILED"
            failures.append(f"pay for use, {label}: {growth:+,} bytes over its budget of {budget:,}")
        else:
            verdict = "ok"
        rule = (f"budget {budget:,}" if budget is not None else "no budget") + f" (file {file_growth:+,})"
        lines.append(f"| pay for use: {label} | {growth:+,} | | | {rule} | {verdict} |")
    for name, data in [*ref_apps.items(), *pay.items()]:
        for problem in data.get("root_problems", []):
            failures.append(f"root check, {name}: {problem}")
    crates_ref = ref_full.get("samples", {}).get("hello_world", {}).get("static", {}).get("crates", {})
    crates_base = base_full.get("samples", {}).get("hello_world", {}).get("static", {}).get("crates", {})
    moved = sorted(((name, crates_ref.get(name, 0) - crates_base.get(name, 0)) for name in set(crates_ref) | set(crates_base)),
                   key=lambda item: -abs(item[1]))
    moved = [(name, change) for name, change in moved if change][:10]
    lines.append("")
    if moved:
        lines.append("Full mode, `hello_world.c` static, by crate: " + ", ".join(f"{name} {change:+,}" for name, change in moved))
        lines.append("")
    lines.append("Size gate: " + ("FAILED: " + "; ".join(failures) if failures else "passed") + ".")
    return "\n".join(lines) + "\n", failures


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--source", help="the tree to measure")
    parser.add_argument("--profile", default="release")
    parser.add_argument("--label", default="measured")
    parser.add_argument("--work", help="where the libraries and programs go (default: <tree>/capi-size)")
    parser.add_argument("--json", help="write the report here")
    parser.add_argument("--markdown", help="append the table here")
    parser.add_argument("--cargo-config", action="append", default=[], help="a --config value for cargo")
    parser.add_argument("--compare", nargs=2, metavar=("REF", "BASELINE"), help="compare two reports")
    parser.add_argument("--gate", action="store_true", help="with --compare, hold the ref to the rules of the size gate")
    parser.add_argument("--allow-growth", default="",
                        help="with --gate, the manifests and samples that use the change (comma separated), whose growth is reported")
    options = parser.parse_args()
    failures = []
    if options.compare:
        reports = []
        for path in options.compare:
            with open(path, encoding="utf-8") as file:
                reports.append(json.load(file))
        text = compare_markdown(*reports)
        if options.gate:
            allowed = {name.strip() for name in options.allow_growth.split(",") if name.strip()}
            table, failures = gate(reports[0], reports[1], allowed)
            text += "\n" + table
    else:
        if not options.source:
            parser.error("--source is required")
        source = os.path.abspath(options.source)
        work = os.path.abspath(options.work or os.path.join(source, "capi-size"))
        commit = subprocess.run(["git", "-C", source, "rev-parse", "HEAD"], text=True, capture_output=True).stdout.strip()
        modes = [mode for mode in MODES if mode == "full" or has_by_use(source)]
        report = {"label": options.label, "commit": commit, "profile": options.profile,
                  "modes": {mode: measure_mode(source, options.profile, mode, work, options) for mode in modes}}
        if options.json:
            with open(options.json, "w", encoding="utf-8") as file:
                json.dump(report, file, indent=1)
        text = report_markdown(report)
    print(text)
    if options.markdown:
        with open(options.markdown, "a", encoding="utf-8") as file:
            file.write(text + "\n")
    if failures:
        sys.exit(1)


if __name__ == "__main__":
    main()
