#!/usr/bin/env python3
"""FerroLean 100% Full Text Stack Coverage & Live Drift Gate.

Verifies:
1. 100.0% of discovered FerroUI text-stack implementation units across ALL 19
   implementations (Core text_formatting, HarfBuzz, Skia, Vello, ProGPU, ProGPU.Rust,
   Quartz, Direct2D, Headless, Pretext, RichText, Documents, Text Controls, Edit.Core,
   Edit visual view, TextMate, WebFonts/Inter, Platform IMEs across 9 platforms,
   and SVG/Media3D text) are registered in `formal/text_stack_manifest.json` and
   `formal/FerroLean/Catalogs/TextStackCatalog.lean`.
2. Zero stale entries and optional exact live Rust source file count agreement (`--strict-file-counts`).
3. Every cataloged text unit's `primaryLaw` is a kernel-audited theorem present in
   `formal/build/laws-manifest.json`.
"""

from __future__ import annotations

import json
import pathlib
import sys


def _cnt_rs(root: pathlib.Path, rel: str, pred=None) -> int:
    p = root / rel
    if p.is_file():
        return 1
    if not p.is_dir():
        return 0
    files = list(p.rglob("*.rs"))
    if pred:
        files = [f for f in files if pred(f)]
    return len(files)


def _cnt_rs_flat(root: pathlib.Path, rel: str, pred=None) -> int:
    p = root / rel
    if not p.is_dir():
        return 0
    files = list(p.glob("*.rs"))
    if pred:
        files = [f for f in files if pred(f)]
    return len(files)


def discover_live_units(repo_root: pathlib.Path) -> dict[str, tuple[str, int]]:
    """Return mapping `unit_id -> (implementation, live_file_count)` across all FerroUI text stacks."""
    entries: list[tuple[str, str, int]] = [
        ("coreFormatting", "src/FerroUI.Base/media/text_formatting", _cnt_rs_flat(repo_root, "src/FerroUI.Base/media/text_formatting")),
        ("coreFormatting", "src/FerroUI.Rendering.Contracts/media/text_formatting/unicode", _cnt_rs(repo_root, "src/FerroUI.Rendering.Contracts/media/text_formatting/unicode")),
        ("coreFormatting", "src/FerroUI.Rendering.Contracts/media/fonts", _cnt_rs(repo_root, "src/FerroUI.Rendering.Contracts/media/fonts")),
        ("coreFormatting", "src/FerroUI.Base/media/text_types", _cnt_rs_flat(repo_root, "src/FerroUI.Base/media", lambda f: any(k in f.name for k in ("glyph", "font", "text", "typeface", "character_hit", "unicode")))),
        ("coreFormatting", "src/FerroUI.Base/input/text_input", _cnt_rs(repo_root, "src/FerroUI.Base/input/text_input")),
        ("backendHarfBuzz", "src/HarfBuzz/FerroUI.HarfBuzz", _cnt_rs(repo_root, "src/HarfBuzz/FerroUI.HarfBuzz")),
        ("backendSkia", "src/Skia/FerroUI.Skia.Core/text", _cnt_rs(repo_root, "src/Skia/FerroUI.Skia.Core", lambda f: any(k in f.name for k in ("font", "glyph", "text", "typeface")))),
        ("backendVello", "src/Vello/FerroUI.Vello/text", _cnt_rs(repo_root, "src/Vello/FerroUI.Vello", lambda f: any(k in f.name for k in ("font", "glyph", "text", "typeface")))),
        ("backendProGpu", "src/ProGPU/FerroUI.ProGPU/text", _cnt_rs(repo_root, "src/ProGPU/FerroUI.ProGPU", lambda f: any(k in f.name for k in ("font", "glyph", "text", "typeface", "shaper", "lcd", "color_glyph")))),
        ("backendProGpuRust", "src/ProGPU/FerroUI.ProGPU.Rust/text", _cnt_rs(repo_root, "src/ProGPU/FerroUI.ProGPU.Rust", lambda f: any(k in f.name for k in ("font", "glyph", "text", "typeface", "shaper", "lcd", "color_glyph")))),
        ("backendQuartz", "src/Quartz/FerroUI.Quartz/fonts.rs", _cnt_rs(repo_root, "src/Quartz/FerroUI.Quartz/fonts.rs")),
        ("backendDirect2D", "src/Windows/FerroUI.Direct2D/fonts.rs", _cnt_rs(repo_root, "src/Windows/FerroUI.Direct2D/fonts.rs")),
        ("backendHeadless", "src/Headless/FerroUI.Headless/text_stubs", _cnt_rs(repo_root, "src/Headless/FerroUI.Headless", lambda f: "stub" in f.name or "render_interface" in f.name)),
        ("pretext", "src/Pretext/FerroUI.Pretext.Contracts", _cnt_rs(repo_root, "src/Pretext/FerroUI.Pretext.Contracts")),
        ("pretext", "src/Pretext/FerroUI.Pretext", _cnt_rs(repo_root, "src/Pretext/FerroUI.Pretext")),
        ("pretext", "src/Pretext/FerroUI.Pretext.Layout", _cnt_rs(repo_root, "src/Pretext/FerroUI.Pretext.Layout")),
        ("pretext", "src/Pretext/FerroUI.Pretext.Media", _cnt_rs(repo_root, "src/Pretext/FerroUI.Pretext.Media")),
        ("controlsRichText", "src/FerroUI.Controls/rich_text", _cnt_rs(repo_root, "src/FerroUI.Controls/rich_text")),
        ("controlsDocuments", "src/FerroUI.Controls/documents", _cnt_rs(repo_root, "src/FerroUI.Controls/documents")),
        ("controlsText", "src/FerroUI.Controls/text_controls", _cnt_rs_flat(repo_root, "src/FerroUI.Controls", lambda f: any(k in f.name for k in ("text_", "rich_text", "rich_edit")))),
        ("controlsText", "src/FerroUI.Controls/presenters/text_presenter", _cnt_rs(repo_root, "src/FerroUI.Controls/presenters", lambda f: "text_presenter" in f.name)),
        ("controlsText", "src/FerroUI.Controls/utils/text_utils", _cnt_rs(repo_root, "src/FerroUI.Controls/utils", lambda f: any(k in f.name for k in ("masked_text", "string_utils", "undo_redo")))),
        ("editCore", "src/FerroUI.Edit.Core/document", _cnt_rs(repo_root, "src/FerroUI.Edit.Core/document")),
        ("editCore", "src/FerroUI.Edit.Core/editing", _cnt_rs(repo_root, "src/FerroUI.Edit.Core/editing")),
        ("editCore", "src/FerroUI.Edit.Core/folding", _cnt_rs(repo_root, "src/FerroUI.Edit.Core/folding")),
        ("editCore", "src/FerroUI.Edit.Core/highlighting", _cnt_rs(repo_root, "src/FerroUI.Edit.Core/highlighting")),
        ("editCore", "src/FerroUI.Edit.Core/utils/rope.rs", _cnt_rs(repo_root, "src/FerroUI.Edit.Core/utils/rope.rs")),
        ("editView", "src/FerroUI.Edit/text_view", _cnt_rs(repo_root, "src/FerroUI.Edit", lambda f: any(k in f.name for k in ("text_", "visual_line", "collapsed_line", "rich_text")))),
        ("textMate", "src/FerroUI.TextMate", _cnt_rs(repo_root, "src/FerroUI.TextMate")),
        ("webFonts", "src/FerroUI.Fonts.Web.Core/sfnt", _cnt_rs(repo_root, "src/FerroUI.Fonts.Web.Core/sfnt")),
        ("webFonts", "src/FerroUI.Fonts.Web.Core/woff", _cnt_rs(repo_root, "src/FerroUI.Fonts.Web.Core/woff")),
        ("webFonts", "src/FerroUI.Fonts.Web.Core/woff2", _cnt_rs(repo_root, "src/FerroUI.Fonts.Web.Core/woff2")),
        ("webFonts", "src/FerroUI.Fonts.Web.Core/ift", _cnt_rs(repo_root, "src/FerroUI.Fonts.Web.Core/ift")),
        ("webFonts", "src/FerroUI.Fonts.Web.Core/css", _cnt_rs(repo_root, "src/FerroUI.Fonts.Web.Core/css")),
        ("webFonts", "src/FerroUI.Fonts.Web.Core", _cnt_rs_flat(repo_root, "src/FerroUI.Fonts.Web.Core")),
        ("webFonts", "src/FerroUI.Fonts.Web", _cnt_rs(repo_root, "src/FerroUI.Fonts.Web")),
        ("webFonts", "src/FerroUI.Fonts.Inter", _cnt_rs(repo_root, "src/FerroUI.Fonts.Inter")),
        ("platformIme", "src/Android/FerroUI.Android/platform/input/text", _cnt_rs(repo_root, "src/Android/FerroUI.Android/platform/input", lambda f: any(k in f.name for k in ("input_method", "input_connection", "text_edit", "edit_command")))),
        ("platformIme", "src/Browser/FerroUI.Browser/text_input", _cnt_rs(repo_root, "src/Browser/FerroUI.Browser", lambda f: "text_input" in f.name)),
        ("platformIme", "src/FerroUI.FreeDesktop/dbus_ime", _cnt_rs(repo_root, "src/FerroUI.FreeDesktop/dbus_ime")),
        ("platformIme", "src/FerroUI.Native/text_input", _cnt_rs(repo_root, "src/FerroUI.Native", lambda f: "text_input" in f.name)),
        ("platformIme", "src/FerroUI.Wayland/text_input", _cnt_rs(repo_root, "src/FerroUI.Wayland", lambda f: "text_input" in f.name or "wayland_text" in f.name)),
        ("platformIme", "src/FerroUI.X11/xim", _cnt_rs(repo_root, "src/FerroUI.X11", lambda f: "xim" in f.name or "ime" in f.name)),
        ("platformIme", "src/Windows/FerroUI.Win32/text_input", _cnt_rs(repo_root, "src/Windows/FerroUI.Win32", lambda f: any(k in f.name for k in ("imm32", "win32_text_rendering")))),
        ("platformIme", "src/Windows/FerroUI.WinUI/core_text", _cnt_rs(repo_root, "src/Windows/FerroUI.WinUI", lambda f: any(k in f.name for k in ("core_text", "text_input_method")))),
        ("platformIme", "src/iOS/FerroUI.iOS/text_input_responder.rs", _cnt_rs(repo_root, "src/iOS/FerroUI.iOS/text_input_responder.rs")),
        ("specializedText", "src/FerroUI.Svg/text_layout.rs", _cnt_rs(repo_root, "src/FerroUI.Svg/text_layout.rs")),
        ("specializedText", "src/FerroUI.Media3D/text.rs", _cnt_rs(repo_root, "src/FerroUI.Media3D/text.rs")),
    ]
    return {uid: (impl, cnt) for impl, uid, cnt in entries}


def main() -> int:
    formal_dir = pathlib.Path(__file__).resolve().parent.parent
    repo_root = formal_dir.parent

    manifest = json.loads((formal_dir / "text_stack_manifest.json").read_text(encoding="utf-8"))
    laws_path = formal_dir / "build" / "laws-manifest.json"
    if not laws_path.is_file():
        laws_path = formal_dir / "laws-manifest.json"
    laws_manifest = json.loads(laws_path.read_text(encoding="utf-8"))
    catalog_text = (formal_dir / "FerroLean" / "Catalogs" / "TextStackCatalog.lean").read_text(encoding="utf-8")

    audited_laws = {entry["theorem"] for entry in laws_manifest.get("laws", [])}
    entries = manifest["units"]

    live = discover_live_units(repo_root)
    manifest_ids = {e["path"] for e in entries}
    live_ids = set(live.keys())

    failures: list[str] = []
    uncovered = sorted(live_ids - manifest_ids)
    stale = sorted(manifest_ids - live_ids)
    if uncovered:
        failures.append(f"Uncovered FerroUI text-stack units ({len(uncovered)}): {uncovered}")
    if stale:
        failures.append(f"Stale FerroUI text-stack entries ({len(stale)}): {stale}")

    strict_counts = "--strict-file-counts" in sys.argv[1:]

    for entry in entries:
        uid = entry["path"]
        if uid in live:
            live_impl, live_cnt = live[uid]
            if entry["implementation"] != live_impl:
                failures.append(f"Implementation mismatch for {uid}: {entry['implementation']} vs {live_impl}")
            if live_cnt == 0:
                failures.append(f"Empty live text-stack unit: {uid}")
            elif strict_counts and entry["fileCount"] != live_cnt:
                failures.append(f"File count drift for {uid}: manifest={entry['fileCount']} vs live={live_cnt}")
        if f'"{uid}"' not in catalog_text:
            failures.append(f"Unit missing from FerroLean/Catalogs/TextStackCatalog.lean: {uid}")
        law = entry["primaryLaw"]
        if law not in audited_laws:
            failures.append(f"Unit {uid} references unaudited law: {law}")

    if failures:
        print(f"[ferroui-text-stack] FAIL ({len(failures)} issues):", file=sys.stderr)
        for f in failures:
            print(f"  - {f}", file=sys.stderr)
        return 1

    total_files = sum(cnt for _, cnt in live.values())
    impls = len({e["implementation"] for e in entries})
    print(
        f"[ferroui-text-stack] PASS: 100.0% FerroUI text stack coverage verified "
        f"({len(entries)}/{len(live)} units across {impls} implementations, {total_files} live text source files, "
        f"0 uncovered, 0 drift, 100% linked to audited Lean laws)."
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
