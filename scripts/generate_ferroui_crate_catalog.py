#!/usr/bin/env python3
"""Extracts the complete catalog of every Rust crate in FerroUI (`src/**`) for
the FerroUI.Avalonia .NET 11 shim and crate-bridge generator.

Aligned with the C ABI generator model format 2 (#2095-#2153) without modifying
format-1 `bindings/model/ferroui-api.json`.

Usage:
    python3 scripts/generate_ferroui_crate_catalog.py
    python3 scripts/generate_ferroui_crate_catalog.py --check
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "bindings" / "avalonia" / "model" / "ferroui-crates.json"

PUB_TYPE_RE = re.compile(
    r"^\s*pub\s+(?:(?:struct|enum|trait|type)\s+([A-Z][A-Za-z0-9_]*))",
    re.M,
)
PUB_FN_RE = re.compile(
    r"^\s*pub\s+(?:unsafe\s+)?(?:async\s+)?(?:extern\s+\"C\"\s+)?fn\s+([a-z][a-z0-9_]*)",
    re.M,
)
FERRO_CLASS_RE = re.compile(r"ferro_class!\s*\{[^}]*?(?:pub\s+)?(?:struct|class)\s+([A-Z][A-Za-z0-9_]*)", re.S)
FERRO_PROP_RE = re.compile(r"(?:styled|direct|attached)_property!\s*\(\s*([A-Z][A-Za-z0-9_]*)", re.S)


def classify_crate(name: str, rel_dir: str) -> tuple[str, str]:
    """Return (category, nuget_package) for a FerroUI crate."""
    if name in ("ferroui-skia", "ferroui-vello", "ferroui-progpu", "ferroui-progpu-rust",
                "ferroui-quartz", "ferroui-direct2d", "ferroui-vulkan", "ferroui-metal",
                "ferroui-opengl", "ferroui-harfbuzz"):
        return "rendering-backend", "FerroUI.Avalonia.Backends"
    if name in ("ferroui-desktop", "ferroui-win32", "ferroui-x11", "ferroui-wayland",
                "ferroui-native", "ferroui-freedesktop", "ferroui-linuxframebuffer",
                "ferroui-android", "ferroui-ios", "ferroui-browser", "ferroui-winui",
                "ferroui-headless", "ferroui-headless-vnc", "ferroui-headless-nunit",
                "ferroui-headless-xunit"):
        if "headless" in name:
            return "windowing-backend", "FerroUI.Avalonia.Headless"
        if name in ("ferroui-desktop", "ferroui-win32", "ferroui-x11", "ferroui-wayland",
                    "ferroui-native", "ferroui-freedesktop"):
            return "windowing-backend", "FerroUI.Avalonia.Desktop"
        return "windowing-backend", "FerroUI.Avalonia.Backends"
    if name.startswith("ferroui-themes-"):
        if name == "ferroui-themes-fluent":
            return "theme", "FerroUI.Avalonia.Themes.Fluent"
        if name == "ferroui-themes-simple":
            return "theme", "FerroUI.Avalonia.Themes.Simple"
        return "theme", "FerroUI.Avalonia.Themes.Extras"
    if name == "ferroui-controls-color-picker":
        return "controls", "FerroUI.Avalonia.Controls.ColorPicker"
    if name.startswith("ferroui-fonts-"):
        return "fonts", "FerroUI.Avalonia.Fonts.Inter"
    if name in ("ferroui", "ferroui-base", "ferroui-controls", "ferroui-markup",
                "ferroui-markup-syntax", "ferroui-markup-xaml", "ferroui-markup-xaml-loader",
                "ferroui-markup-xaml-winui", "ferroui-dialogs", "ferroui-designer-support",
                "ferroui-microcom", "ferroui-system", "ferroui-capi", "ferroui-remote-protocol"):
        return "core", "FerroUI.Avalonia"
    if name.startswith("ferroui-controls-") or name.startswith("ferroui-dock") or name.startswith("ferrodock") or "treedatagrid" in name or "livecharts" in name:
        return "controls-extra", "FerroUI.Avalonia.Crates"
    if name.startswith("ferroui-media") or name.startswith("ferroui-render3d") or name.startswith("ferroui-rendering3d") or name.startswith("ferroui-pretext") or name.startswith("ferroui-protranslate") or name.startswith("ferroui-svg") or name.startswith("ferroui-pdf") or name.startswith("ferroui-motion") or name.startswith("ferroui-animated-visuals"):
        return "media-and-text", "FerroUI.Avalonia.Crates"
    if name.startswith("ferroui-reactive") or name.startswith("ferroui-dynamic-data") or name.startswith("ferroui-splat") or name.startswith("ferroui-behaviors") or name.startswith("ferroui-dependency-injection") or name.startswith("ferroui-view") or name.startswith("ferroui-static-view-locator"):
        return "framework", "FerroUI.Avalonia.Crates"
    if name.startswith("ferroui-edit") or name.startswith("ferroedit") or name.startswith("ferroui-textmate"):
        return "editor", "FerroUI.Avalonia.Crates"
    if name.startswith("ferroui-designer") or name.startswith("ferroui-devtools") or name.startswith("ferroui-diagnostics") or name.startswith("ferroui-hot") or name.startswith("ferroui-inspect") or name.startswith("ferroui-mcp") or name.startswith("ferroui-reload"):
        return "tooling-and-diagnostics", "FerroUI.Avalonia.Crates"
    if "build" in name or "macro" in name or "codegen" in name or "oracle" in name:
        return "build-and-macros", "FerroUI.Avalonia.Crates"
    return "other", "FerroUI.Avalonia.Crates"


def scan_crate_sources(crate_dir: Path) -> tuple[list[str], list[str], int, int]:
    pub_types: set[str] = set()
    pub_fns: set[str] = set()
    rs_files = 0
    total_lines = 0
    for rs in sorted(crate_dir.rglob("*.rs")):
        rel = rs.relative_to(crate_dir)
        if any(part in ("target", "tests", "unit_tests", "benches", "examples") for part in rel.parts):
            continue
        rs_files += 1
        try:
            text = rs.read_text(encoding="utf-8", errors="ignore")
        except OSError:
            continue
        total_lines += text.count("\n") + 1
        for m in PUB_TYPE_RE.finditer(text):
            pub_types.add(m.group(1))
        for m in FERRO_CLASS_RE.finditer(text):
            pub_types.add(m.group(1))
        for m in PUB_FN_RE.finditer(text):
            pub_fns.add(m.group(1))
    return sorted(pub_types), sorted(pub_fns), rs_files, total_lines


def to_pascal(crate_name: str) -> str:
    parts = re.split(r"[-_.]", crate_name)
    out = []
    for p in parts:
        if not p:
            continue
        low = p.lower()
        mapping = {
            "ferroui": "FerroUI",
            "capi": "CApi",
            "x11": "X11",
            "win32": "Win32",
            "winui": "WinUI",
            "macos": "MacOS",
            "ios": "IOS",
            "opengl": "OpenGL",
            "progpu": "ProGPU",
            "direct2d": "Direct2D",
            "harfbuzz": "HarfBuzz",
            "microcom": "MicroCom",
            "xaml": "Xaml",
            "mcp": "Mcp",
            "pdf": "Pdf",
            "pdfium": "Pdfium",
            "qr": "Qr",
            "svg": "Svg",
            "ui": "UI",
            "3d": "3D",
            "media3d": "Media3D",
            "rendering3d": "Rendering3D",
            "render3d": "Render3D",
            "treedatagrid": "TreeDataGrid",
            "livecharts": "LiveCharts",
            "textmate": "TextMate",
            "devtools": "DevTools",
            "webview": "WebView",
            "rsx": "Rsx",
            "vnc": "Vnc",
            "nunit": "NUnit",
            "xunit": "XUnit",
            "reactiveui": "ReactiveUI",
            "freedesktop": "FreeDesktop",
            "linuxframebuffer": "LinuxFramebuffer",
            "osprey": "Osprey",
            "protranslate": "ProTranslate",
            "pretext": "Pretext",
            "xamlx": "XamlX",
        }
        out.append(mapping.get(low, p[0].upper() + p[1:]))
    return "".join(out)


# The groups an application asks for by name: the crates of a category, or those whose names begin with a text or have one in them.
GROUPS = {
    "DockCrates": ("begins", "ferrodock", "ferroui-dock"),
    "EditorCrates": ("category", "editor"),
    "TreeDataGridCrates": ("has", "treedatagrid"),
    "ChartCrates": ("has", "chart"),
    "ThemeCrates": ("begins", "ferroui-themes"),
    "RenderingCrates": ("category", "rendering-backend"),
    "PlatformCrates": ("category", "windowing-backend"),
    "ReactiveCrates": ("has", "reactive", "dynamic"),
    "DiagnosticsCrates": ("category", "tooling-and-diagnostics"),
}


def is_in(crate: dict, how: str, texts: tuple) -> bool:
    """Whether a crate is in a group of `GROUPS`."""
    return any(crate["category"] == text if how == "category" else crate["name"].startswith(text) if how == "begins" else text in crate["name"] for text in texts)


def build_catalog() -> dict:
    crates = []
    search_roots = [ROOT / "src", ROOT / "external" / "XamlX"]
    seen_names: set[str] = set()
    for base in search_roots:
        if not base.exists():
            continue
        for manifest in sorted(base.rglob("Cargo.toml")):
            rel_dir = manifest.parent.relative_to(ROOT).as_posix()
            if "/target/" in f"/{rel_dir}/":
                continue
            try:
                data = tomllib.loads(manifest.read_text(encoding="utf-8"))
            except Exception:
                continue
            pkg = data.get("package")
            if not pkg or "name" not in pkg:
                continue
            name = pkg["name"]
            if name in seen_names:
                continue
            seen_names.add(name)
            category, nuget_pkg = classify_crate(name, rel_dir)
            features = sorted((data.get("features") or {}).keys())
            pub_types, pub_fns, rs_files, total_lines = scan_crate_sources(manifest.parent)
            crates.append({
                "name": name,
                "pascal_name": to_pascal(name),
                "path": rel_dir,
                "description": pkg.get("description", ""),
                "category": category,
                "nuget_package": nuget_pkg,
                "features": features,
                "rs_files": rs_files,
                "source_lines": total_lines,
                "public_type_count": len(pub_types),
                "public_fn_count": len(pub_fns),
                "sample_types": pub_types[:40],
                "sample_functions": pub_fns[:24],
            })

    crates.sort(key=lambda c: c["name"])
    by_category: dict[str, int] = {}
    by_package: dict[str, int] = {}
    total_types = 0
    total_fns = 0
    for c in crates:
        by_category[c["category"]] = by_category.get(c["category"], 0) + 1
        by_package[c["nuget_package"]] = by_package.get(c["nuget_package"], 0) + 1
        total_types += c["public_type_count"]
        total_fns += c["public_fn_count"]

    payload = {
        "format": 1,
        "generated_by": "scripts/generate_ferroui_crate_catalog.py",
        "crate_count": len(crates),
        "total_public_types": total_types,
        "total_public_functions": total_fns,
        "categories": dict(sorted(by_category.items())),
        "packages": dict(sorted(by_package.items())),
        "groups": {group: [crate["name"] for crate in crates if is_in(crate, how, texts)] for group, (how, *texts) in GROUPS.items()},
        "crates": crates,
    }
    digest = hashlib.sha256(json.dumps(payload, sort_keys=True).encode("utf-8")).hexdigest()[:16]
    payload["catalog_fingerprint"] = digest
    return payload


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--check", action="store_true", help="Exit 1 if output is out of date")
    args = parser.parse_args()

    catalog = build_catalog()
    rendered = json.dumps(catalog, indent=2) + "\n"
    if args.check:
        if not OUT.is_file() or OUT.read_text(encoding="utf-8") != rendered:
            print(f"{OUT.relative_to(ROOT)} is out of date; run python3 scripts/generate_ferroui_crate_catalog.py", file=sys.stderr)
            return 1
        print(f"ferroui-crates.json up to date ({catalog['crate_count']} crates, {catalog['total_public_types']} pub types)")
        return 0

    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text(rendered, encoding="utf-8")
    print(f"Wrote {OUT.relative_to(ROOT)}: {catalog['crate_count']} crates, {catalog['total_public_types']} pub types, {catalog['total_public_functions']} pub fns")
    return 0


if __name__ == "__main__":
    sys.exit(main())
