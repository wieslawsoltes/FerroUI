#!/usr/bin/env python3
"""Builds the static PDFium library of one target and packages it (#285).

Run by `.github/workflows/pdfium.yml`, one job a target; never on a developer machine by default
(the checkout and the build take tens of gigabytes):

    build.py targets                         the targets, as JSON, for the workflow matrix
    build.py checkout <work> <target>        depot_tools' gclient: the pinned PDFium and its deps
    build.py build <work> <target>           apply the patch, gn gen, ninja pdfium
    build.py package <work> <target> <out>   the archive of the target and its SHA-256

`<work>` holds the `.gclient` file and the checkout (`<work>/pdfium`); depot_tools must be on the
PATH. The archive is `<release>-<rust target>.tar.gz` (`release` from external/pdfium/REVISION):

    lib/          libpdfium.a, or pdfium.lib on Windows
    include/      PDFium's public headers, with fpdf_ferroui.h of the patch
    pdfium.link   the system libraries and link arguments of the target (read by the build
                  script of ferroui-pdfium-sys)
    REVISION      the revision file it was built from
    LICENSE       PDFium's license

PDFium is built without V8 and without XFA, as one static library (`pdf_is_complete_lib`), with
the C++ library of the platform rather than Chromium's own, so that it links into a Rust binary.

Only the standard library, git and depot_tools.
"""

import gzip
import hashlib
import io
import json
import os
import subprocess
import sys
import tarfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from pdfium_revision import ROOT, read_revision  # noqa: E402

PDFIUM_URL = "https://pdfium.googlesource.com/pdfium.git"

# Every build: no JavaScript engine, no XFA forms, one static library, release, no symbols.
COMMON_ARGS = {
    "pdf_enable_v8": False,
    "pdf_enable_xfa": False,
    "is_component_build": False,
    "pdf_is_standalone": True,
    "pdf_is_complete_lib": True,
    "pdf_use_skia": False,
    "is_debug": False,
    "symbol_level": 0,
    "treat_warnings_as_errors": False,
    "clang_use_chrome_plugins": False,
    # The C++ library of the platform, as the Rust binary links it: Chromium's own libc++ lives in
    # its own namespace and would need its runtime linked beside it.
    "use_custom_libcxx": False,
    # Clang modules are built from Chromium's libc++ headers and the SDK's module maps; with the
    # platform's C++ library they do not build (Linux), and the runners' macOS SDK lacks module
    # maps they name.
    "use_clang_modules": False,
}

# The targets: the Rust target triple, the runner, gn's target_os and target_cpu, extra gn
# arguments, the gclient target_os, and the link manifest (`pdfium.link`).
APPLE_LINK = ["lib:dylib=c++", "lib:framework=CoreFoundation", "lib:framework=CoreGraphics",
              "lib:framework=CoreText", "lib:framework=Security"]
LINUX_LINK = ["lib:dylib=stdc++", "lib:dylib=m", "lib:dylib=pthread"]
ANDROID_LINK = ["lib:dylib=c++_shared", "lib:dylib=log"]
# The library is built with the dynamic C runtime (/MD), as Rust binaries are (see
# `use_dynamic_crt`), so it links no runtime of its own.
WINDOWS_LINK = ["lib:dylib=gdi32", "lib:dylib=user32", "lib:dylib=advapi32"]

TARGETS = {
    "aarch64-apple-darwin": {"runner": "macos-15", "os": "mac", "cpu": "arm64", "link": APPLE_LINK},
    "x86_64-apple-darwin": {"runner": "macos-15", "os": "mac", "cpu": "x64", "link": APPLE_LINK},
    "aarch64-apple-ios": {
        "runner": "macos-15", "os": "ios", "cpu": "arm64", "gclient_os": "ios", "link": APPLE_LINK,
        "args": {"ios_enable_code_signing": False, "target_environment": "device", "use_blink": True,
                 "use_allocator_shim": False, "use_partition_alloc_as_malloc": False},
    },
    "aarch64-apple-ios-sim": {
        "runner": "macos-15", "os": "ios", "cpu": "arm64", "gclient_os": "ios", "link": APPLE_LINK,
        "args": {"ios_enable_code_signing": False, "target_environment": "simulator", "use_blink": True,
                 "use_allocator_shim": False, "use_partition_alloc_as_malloc": False},
    },
    "x86_64-pc-windows-msvc": {"runner": "windows-2022", "os": "win", "cpu": "x64", "link": WINDOWS_LINK},
    "aarch64-pc-windows-msvc": {"runner": "windows-2022", "os": "win", "cpu": "arm64", "link": WINDOWS_LINK},
    "x86_64-unknown-linux-gnu": {"runner": "ubuntu-22.04", "os": "linux", "cpu": "x64", "link": LINUX_LINK},
    "aarch64-unknown-linux-gnu": {
        "runner": "ubuntu-22.04", "os": "linux", "cpu": "arm64", "link": LINUX_LINK, "sysroot": "arm64",
    },
    "aarch64-linux-android": {
        "runner": "ubuntu-22.04", "os": "android", "cpu": "arm64", "gclient_os": "android",
        "link": ANDROID_LINK,
    },
    "x86_64-linux-android": {
        "runner": "ubuntu-22.04", "os": "android", "cpu": "x64", "gclient_os": "android",
        "link": ANDROID_LINK,
    },
}


def archive_name(target, revision=None):
    revision = revision or read_revision()
    return f"{revision['release']}-{target}.tar.gz"


def library_name(target):
    return "pdfium.lib" if TARGETS[target]["os"] == "win" else "libpdfium.a"


def gn_value(value):
    if isinstance(value, bool):
        return "true" if value else "false"
    if isinstance(value, int):
        return str(value)
    return json.dumps(value)


def gn_args(target):
    spec = TARGETS[target]
    args = dict(COMMON_ARGS)
    args["target_os"] = spec["os"]
    args["target_cpu"] = spec["cpu"]
    if spec["os"] == "linux":
        args["use_glib"] = False
    args.update(spec.get("args", {}))
    return "".join(f"{key} = {gn_value(value)}\n" for key, value in args.items())


def gclient_file(target):
    spec = TARGETS[target]
    solution = (
        "solutions = [{\n"
        '  "name": "pdfium",\n'
        f'  "url": "{PDFIUM_URL}",\n'
        '  "managed": False,\n'
        '  "custom_deps": {},\n'
        '  "custom_vars": {"checkout_configuration": "minimal"},\n'
        "}]\n"
    )
    if spec.get("gclient_os"):
        solution += f'target_os = ["{spec["gclient_os"]}"]\n'
    return solution


def run(arguments, cwd=None):
    print("+ " + " ".join(arguments), flush=True)
    subprocess.run(arguments, cwd=cwd, check=True, shell=os.name == "nt")


def checkout(work, target):
    revision = read_revision()
    os.makedirs(work, exist_ok=True)
    with open(os.path.join(work, ".gclient"), "w", encoding="utf-8") as handle:
        handle.write(gclient_file(target))
    run(["gclient", "sync", "--no-history", "--shallow", "-r", f"pdfium@{revision['commit']}"], cwd=work)
    sysroot = TARGETS[target].get("sysroot")
    if sysroot:
        run([sys.executable, "build/linux/sysroot_scripts/install-sysroot.py", f"--arch={sysroot}"],
            cwd=os.path.join(work, "pdfium"))


# PDFium's test template reads `ios_automatically_manage_certs`, which no `declare_args()` of its
# pinned build tree declares, so `gn gen` fails for iOS before it reaches the library (#1710). The
# library does not use the template; the guard makes the variable read as unset, the default.
# On iOS Chromium turns `use_blink` off, and PDFium's third_party then refuses libjpeg-turbo (an
# assertion in its BUILD.gn): the iOS targets turn it on, which only picks the third-party
# libraries PDFium builds everywhere else; PDFium has no Blink.
# The allocator shim of PartitionAlloc redeclares `operator new` and `delete` with another
# visibility than the libc++ of the iOS SDK, which these builds use (`use_custom_libcxx` is off):
# the iOS targets build without the shim and without PartitionAlloc as malloc. A library does not
# replace the allocator of the application; PDFium's own partitions stay.
IOS_TEST_TEMPLATE = os.path.join("testing", "test.gni")
IOS_CERTS_USE = "if (ios_automatically_manage_certs) {"
IOS_CERTS_GUARD = "if (defined(ios_automatically_manage_certs) && ios_automatically_manage_certs) {"


def guard_ios_test_template(pdfium):
    """Guards the undeclared iOS variable in PDFium's test template; a no-op when already guarded."""
    path = os.path.join(pdfium, IOS_TEST_TEMPLATE)
    with open(path, encoding="utf-8") as handle:
        text = handle.read()
    if IOS_CERTS_GUARD in text:
        return
    if text.count(IOS_CERTS_USE) != 1:
        raise SystemExit(f"{IOS_TEST_TEMPLATE}: expected one `{IOS_CERTS_USE}`; PDFium changed, see #1710")
    with open(path, "w", encoding="utf-8", newline="") as handle:
        handle.write(text.replace(IOS_CERTS_USE, IOS_CERTS_GUARD))


# PDFium's `core/fxge/cfx_font.cpp` and `core/fxge/agg/cfx_agg_devicedriver.cpp` guard Apple
# platform methods with `BUILDFLAG(IS_APPLE)`, so iOS object files reference
# `CFX_GEModule::PlatformIface::Create()`, `CFX_Font::ReleasePlatformResource()`, and
# `CFX_AggDeviceDriver::{InitPlatform,DestroyPlatform,DrawDeviceText}`. However,
# `core/fxge/BUILD.gn` only compiles `apple/fx_apple_{impl,platform}.cpp` and
# `apple/fx_quartz_device.cpp` (which use only CoreGraphics) under `if (is_mac)`, leaving those
# symbols undefined when linking an iOS binary (#2299). Switching that block to `if (is_apple)`
# compiles the CoreGraphics platform glue for both iOS device and simulator archives.
IOS_FXGE_BUILD_GN = os.path.join("core", "fxge", "BUILD.gn")
IOS_FXGE_MAC_BLOCK = (
    "  if (is_mac) {\n"
    "    sources += [\n"
    '      "apple/fx_apple_impl.cpp",\n'
    '      "apple/fx_apple_platform.cpp",\n'
    '      "apple/fx_apple_platform.h",\n'
    '      "apple/fx_quartz_device.cpp",\n'
    '      "apple/fx_quartz_device.h",\n'
    "    ]\n"
    '    frameworks = [ "CoreGraphics.framework" ]\n'
    "  }"
)
IOS_FXGE_APPLE_BLOCK = IOS_FXGE_MAC_BLOCK.replace("  if (is_mac) {", "  if (is_apple) {", 1)

APPLE_REQUIRED_DEFINED_SYMBOLS = (
    "__ZN12CFX_GEModule13PlatformIface6CreateEv",
    "__ZN8CFX_Font23ReleasePlatformResourceEv",
    "__ZN6pdfium19CFX_AggDeviceDriver12InitPlatformEv",
    "__ZN6pdfium19CFX_AggDeviceDriver15DestroyPlatformEv",
)


def enable_ios_apple_fxge(pdfium):
    """Includes PDFium's Apple FXGE platform sources for iOS targets; idempotent (#2299)."""
    path = os.path.join(pdfium, IOS_FXGE_BUILD_GN)
    with open(path, encoding="utf-8", newline="") as handle:
        text = handle.read()
    normalized = text.replace("\r\n", "\n")
    if IOS_FXGE_APPLE_BLOCK in normalized:
        return
    newline = "\r\n" if "\r\n" in text else "\n"
    mac_block = IOS_FXGE_MAC_BLOCK.replace("\n", newline)
    if text.count(mac_block) != 1:
        raise SystemExit(f"{IOS_FXGE_BUILD_GN}: expected one `if (is_mac)` Apple FXGE block; PDFium changed, see #2299")
    with open(path, "w", encoding="utf-8", newline="") as handle:
        handle.write(text.replace(mac_block, IOS_FXGE_APPLE_BLOCK.replace("\n", newline)))


def verify_apple_library_symbols(library, nm_output=None):
    """Checks that required Apple FXGE symbols are defined in a static Mach-O PDFium archive (#2299)."""
    if nm_output is None:
        nm_output = subprocess.check_output(["nm", "-gU", library], text=True, stderr=subprocess.DEVNULL)
    defined = set()
    for line in nm_output.splitlines():
        parts = line.split()
        if len(parts) >= 3 and parts[1] in ("T", "D", "S", "B", "R"):
            defined.add(parts[2])
    missing = [symbol for symbol in APPLE_REQUIRED_DEFINED_SYMBOLS if symbol not in defined]
    if missing:
        raise SystemExit(
            f"{library}: missing required Apple FXGE symbol(s): {', '.join(missing)} (see #2299)"
        )


# Chromium's build gives desktop Windows the static C runtime (/MT) outside component builds. A Rust
# binary links the dynamic one (/MD, msvcrt and msvcprt, in debug builds too), and objects of both
# in one link fail (LNK2038 for `RuntimeLibrary`, LNK2005 for the C++ library). The Windows targets
# switch the default to the dynamic runtime in Chromium's build configuration (not in PDFium's
# sources), which also gives the release /MD to every object; nothing else of the build changes.
WIN_CRT_CONFIG = os.path.join("build", "config", "win", "BUILD.gn")
WIN_STATIC_CRT = '      # Desktop Windows: static CRT.\n      configs = [ ":static_crt" ]'
WIN_DYNAMIC_CRT = '      # Desktop Windows: the dynamic CRT, as Rust binaries link it (FerroUI).\n      configs = [ ":dynamic_crt" ]'


def use_dynamic_crt(pdfium):
    """Makes the dynamic C runtime the default of the Windows build; a no-op when already done."""
    path = os.path.join(pdfium, WIN_CRT_CONFIG)
    with open(path, encoding="utf-8", newline="") as handle:
        text = handle.read()
    if WIN_DYNAMIC_CRT in text.replace("\r\n", "\n"):
        return
    newline = "\r\n" if "\r\n" in text else "\n"
    static = WIN_STATIC_CRT.replace("\n", newline)
    if text.count(static) != 1:
        raise SystemExit(f"{WIN_CRT_CONFIG}: expected one desktop `static_crt` default; Chromium's build changed")
    with open(path, "w", encoding="utf-8", newline="") as handle:
        handle.write(text.replace(static, WIN_DYNAMIC_CRT.replace("\n", newline)))


def build(work, target):
    pdfium = os.path.join(work, "pdfium")
    run([sys.executable, os.path.join(ROOT, "scripts", "pdfium", "apply_patch.py"), pdfium])
    if TARGETS[target]["os"] == "ios":
        guard_ios_test_template(pdfium)
        enable_ios_apple_fxge(pdfium)
    if TARGETS[target]["os"] == "win":
        use_dynamic_crt(pdfium)
    out = os.path.join(pdfium, "out", target)
    os.makedirs(out, exist_ok=True)
    with open(os.path.join(out, "args.gn"), "w", encoding="utf-8") as handle:
        handle.write(gn_args(target))
    run(["gn", "gen", os.path.join("out", target)], cwd=pdfium)
    run(["ninja", "-C", os.path.join("out", target), "pdfium"], cwd=pdfium)


def _add_bytes(archive, name, data, mtime):
    info = tarfile.TarInfo(name)
    info.size = len(data)
    info.mtime = mtime
    info.mode = 0o644
    archive.addfile(info, io.BytesIO(data))


def package(work, target, out_dir, mtime=0):
    """Writes the archive and `<archive>.sha256`; returns the archive's path."""
    pdfium = os.path.join(work, "pdfium")
    library = os.path.join(pdfium, "out", target, "obj", library_name(target))
    if TARGETS[target]["os"] in ("mac", "ios") and os.path.getsize(library) > 64:
        verify_apple_library_symbols(library)
    entries = [(f"lib/{library_name(target)}", library)]
    public = os.path.join(pdfium, "public")
    for name in sorted(os.listdir(public)):
        if name.endswith(".h"):
            entries.append((f"include/{name}", os.path.join(public, name)))
    entries.append(("include/cpp/fpdf_scopers.h", os.path.join(public, "cpp", "fpdf_scopers.h")))
    entries.append(("include/cpp/fpdf_deleters.h", os.path.join(public, "cpp", "fpdf_deleters.h")))
    entries.append(("LICENSE", os.path.join(pdfium, "LICENSE")))
    entries.append(("REVISION", os.path.join(ROOT, "external", "pdfium", "REVISION")))

    os.makedirs(out_dir, exist_ok=True)
    path = os.path.join(out_dir, archive_name(target))
    raw = io.BytesIO()
    with tarfile.open(fileobj=raw, mode="w", format=tarfile.PAX_FORMAT) as archive:
        for name, source in entries:
            with open(source, "rb") as handle:
                _add_bytes(archive, name, handle.read(), mtime)
        manifest = "# Link inputs of the static PDFium library (ferroui-pdfium-sys reads them).\n"
        manifest += "".join(line + "\n" for line in TARGETS[target]["link"])
        _add_bytes(archive, "pdfium.link", manifest.encode(), mtime)
    with open(path, "wb") as handle:
        with gzip.GzipFile(fileobj=handle, mode="wb", mtime=0, filename="") as compressed:
            compressed.write(raw.getvalue())
    with open(path, "rb") as handle:
        digest = hashlib.sha256(handle.read()).hexdigest()
    with open(path + ".sha256", "w", encoding="utf-8") as handle:
        handle.write(f"{digest}  {os.path.basename(path)}\n")
    print(f"{os.path.basename(path)} {digest}")
    return path


def main(argv=None):
    argv = list(sys.argv[1:] if argv is None else argv)
    if not argv:
        print(__doc__)
        return 2
    command, rest = argv[0], argv[1:]
    if command == "targets":
        matrix = [{"target": name, "runner": spec["runner"]} for name, spec in TARGETS.items()]
        print(json.dumps({"include": matrix}))
        return 0
    if command in ("checkout", "build") and len(rest) == 2:
        if rest[1] not in TARGETS:
            print(f"error: unknown target {rest[1]}", file=sys.stderr)
            return 2
        (checkout if command == "checkout" else build)(rest[0], rest[1])
        return 0
    if command == "package" and len(rest) == 3:
        package(rest[0], rest[1], rest[2])
        return 0
    if command == "gn-args" and len(rest) == 1:
        sys.stdout.write(gn_args(rest[0]))
        return 0
    print(__doc__)
    return 2


if __name__ == "__main__":
    sys.exit(main())

