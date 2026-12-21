#!/usr/bin/env python3
"""Generate the C ABI reference documentation from API model format 2 (#2106).

Reads `bindings/model/ferroui-api.json`, the hand-written header
`src/FerroUI.CApi/include/ferroui.h`, all generated area headers
(`src/FerroUI.CApi.*/include/ferroui_*.h`), and optionally the full-model
directory emitted by `ferroui-capi-gen extract --full-model <dir>` (containing
Rust doc comments, source locations, feature gates, and threading metadata).

Outputs:
  1. Committed reference index and guide hub (`docs/c-abi-reference.md`,
     checked by `--check` in CI).
  2. Complete documentation-site corpus when `--out <dir>` is passed:
     - `<dir>/index.md`        site landing page with area directory and links
     - `<dir>/manifest.json`   machine-readable catalog for FerroUI/docs
     - `<dir>/core.md`         hand-written core functions, statuses, callbacks, structs
     - `<dir>/areas/<area>.md` every generated area (every function, struct,
                               enum/constant group, callback table, Rust docs,
                               ownership/threading rules, memory-sharing shape,
                               and C + 8-language usage examples)

Standard library only.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import sys
from collections import defaultdict
from dataclasses import dataclass
from pathlib import Path
from typing import Iterable

SCRIPT_DIR = Path(__file__).resolve().parent
if str(SCRIPT_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIR))

import c_model_v2 as cm2  # noqa: E402

ROOT = SCRIPT_DIR.parent.parent
MODEL_PATH = ROOT / "bindings" / "model" / "ferroui-api.json"
CORE_HEADER_PATH = ROOT / "src" / "FerroUI.CApi" / "include" / "ferroui.h"
DEFAULT_INDEX_OUT = ROOT / "docs" / "c-abi-reference.md"

GUIDE_LINKS = (
    ("Concepts, handles, errors, and core ABI", "docs/c-abi.md"),
    ("Language bindings, callbacks, and benchmarks", "docs/c-abi-languages.md"),
    ("C ABI generator, model format 2, and memory shapes", "docs/c-abi-generator.md"),
    ("Binding design rules", "docs/bindings-design.md"),
    ("Osprey bindings guide", "docs/osprey.md"),
)

LANGUAGES = ("C", "C++", "C#", "Dart", "Go", "Osprey", "Python", "Swift", "Zig")

RUST_PATH_RE = re.compile(r"`([A-Za-z0-9_]+(?:::[A-Za-z0-9_]+)+)`")
CALLBACK_TYPEDEF_RE = re.compile(
    r"typedef\s+([A-Za-z_][A-Za-z0-9_\s\*]*?)\(\s*\*\s*(Ferro[A-Za-z0-9_]+)\s*\)\s*\(([^;]*)\)\s*;",
    re.MULTILINE,
)


@dataclass(frozen=True)
class CCallbackTypedef:
    name: str
    ret_type: str
    params: str
    doc: str


def parse_callback_typedefs(header_text: str) -> list[CCallbackTypedef]:
    """Extracts `typedef <ret> (*Ferro...Fn)(<params>);` callback declarations with preceding doc comments."""
    results: list[CCallbackTypedef] = []
    lines = header_text.splitlines()
    for match in CALLBACK_TYPEDEF_RE.finditer(header_text):
        line_idx = header_text[: match.start()].count("\n")
        doc_lines: list[str] = []
        k = line_idx - 1
        while k >= 0:
            s = lines[k].strip()
            if s.startswith("//"):
                doc_lines.append(s[2:].strip())
                k -= 1
            elif s.startswith("/*") or s.startswith("*") or s.endswith("*/"):
                cleaned = re.sub(r"^/\*+|\*+/$|^\*\s?", "", s).strip()
                if cleaned:
                    doc_lines.append(cleaned)
                k -= 1
            else:
                break
        doc_lines.reverse()
        ret = re.sub(r"\s+", " ", match.group(1)).strip()
        name = match.group(2).strip()
        params = re.sub(r"\s+", " ", match.group(3)).strip()
        results.append(CCallbackTypedef(name=name, ret_type=ret, params=params, doc=" ".join(doc_lines)))
    return results


@dataclass(frozen=True)
class FullModelItem:
    crate: str
    kind: str
    name: str
    path: str
    thread: str
    doc: str
    location: str
    cfg: str
    features: tuple[str, ...]
    deprecated: bool


def load_full_model(directory: Path) -> dict[str, FullModelItem]:
    """Loads `<dir>/*.json` from `ferroui-capi-gen extract --full-model <dir>`
    indexed by public Rust path (shortest path and all alternate public paths)."""
    index: dict[str, FullModelItem] = {}
    if not directory.is_dir():
        raise FileNotFoundError(f"full-model directory not found: {directory}")
    for entry in sorted(directory.glob("*.json")):
        data = json.loads(entry.read_text(encoding="utf-8"))
        crate = data.get("crate", entry.stem)
        for raw in data.get("items", ()):
            path = raw.get("path", "")
            if not path:
                continue
            item = FullModelItem(
                crate=crate,
                kind=raw.get("kind", ""),
                name=raw.get("name", ""),
                path=path,
                thread=raw.get("thread", ""),
                doc=(raw.get("doc") or "").strip(),
                location=raw.get("location", ""),
                cfg=raw.get("cfg", ""),
                features=tuple(raw.get("features") or ()),
                deprecated=bool(raw.get("deprecated", False)),
            )
            index[path] = item
            for alt in raw.get("paths", ()):
                index.setdefault(alt, item)
    return index


def extract_rust_path(doc: str) -> str:
    m = RUST_PATH_RE.search(doc or "")
    return m.group(1) if m else ""


def classify_threading(fn: cm2.CFunction, full_item: FullModelItem | None) -> str:
    doc_lower = (fn.doc or "").lower()
    if "any thread" in doc_lower:
        return "Any thread"
    if "ui thread only" in doc_lower or "ui thread" in doc_lower:
        return "UI thread only"
    if full_item and full_item.thread == "any":
        return "Any thread"
    if full_item and full_item.thread == "ui":
        return "UI thread only"
    if fn.name.startswith(("ferro_opaque_", "ferro_signal_set_", "ferro_signal_get_", "ferro_release_any")):
        return "Any thread"
    if any(p.base_type == "FerroHandle" for p in fn.params):
        return "UI thread only"
    return "Any thread"


def classify_memory_shape(fn: cm2.CFunction) -> str:
    pnames = [p.name for p in fn.params]
    ptypes = [p.base_type for p in fn.params]
    if fn.name.endswith("_view") or any(p.base_type == "FerroSlice" for p in fn.params):
        return "Zero-copy FerroSlice view (`_view` + `ferro_slice_release`)"
    if fn.name.startswith("ferro_buffer_") or any(p.base_type == "FerroBuffer" for p in fn.params):
        return "Shared buffer lock (`FerroBuffer`, zero-copy)"
    if fn.name.startswith("ferro_operation_"):
        return "Asynchronous operation (`FerroOperation`)"
    if any(p.is_fn_ptr or p.base_type in ("FerroEventDataFn", "FerroEventFn", "FerroReleaseFn") for p in fn.params):
        return "Callback / event subscription"
    if any(n == "capacity" for n in pnames) and any(n in ("count", "length") for n in pnames):
        if any(p.base_type == "char" and p.is_ptr and not p.is_const for p in fn.params):
            return "Caller-buffer UTF-8 text out (`buffer`, `capacity`, `length`)"
        return "Caller-buffer sequence out (`buffer`, `capacity`, `count`)"
    for idx, p in enumerate(fn.params):
        if p.is_ptr and idx + 1 < len(fn.params) and pnames[idx + 1].endswith(("_count", "count", "_len", "length")):
            if p.base_type == "char" and p.is_const:
                return "UTF-8 string with length (`const char*`, `length`)"
            if p.is_const:
                return "Borrowed slice in (`const T*`, `count`)"
            return "In-place mutable buffer (`T*`, `count`)"
    if any(t.startswith("Ferro") and t not in ("FerroHandle", "FerroStatus") for t in ptypes):
        return "Value struct (`#[repr(C)]`)"
    return "Scalar / handle"


def classify_ownership(fn: cm2.CFunction) -> str:
    rules: list[str] = []
    if fn.name == "ferro_slice_release":
        return "Consumes and frees a `FerroSlice.token` returned by a `*_view` function."
    if fn.name == "ferro_opaque_release":
        return "Decrements the opaque handle reference count; frees the underlying value at zero."
    if fn.name == "ferro_opaque_retain":
        return "Increments the opaque handle reference count; pair with `ferro_opaque_release`."
    if fn.name == "ferro_release" or fn.name == "ferro_release_any":
        return "Decrements the UI object handle reference count."
    if fn.name.startswith("ferro_operation_new"):
        return "Caller owns the returned operation ID and releases it with `ferro_operation_release`."
    if fn.ret_type == "FerroHandle":
        rules.append("Returns a new `FerroHandle` with one reference counted (release with `ferro_release`).")
    for p in fn.params:
        if p.base_type == "FerroSlice" and p.is_ptr and not p.is_const:
            rules.append("Writes a `FerroSlice` owned by the ABI until `ferro_slice_release(out.token)`.")
        elif p.base_type == "FerroHandle" and p.is_ptr and not p.is_const:
            rules.append(
                f"`{p.name}` receives a counted handle (release with `ferro_release` or `ferro_opaque_release`)."
            )
        elif p.base_type == "FerroReleaseFn":
            rules.append("Library invokes `release(user_data)` once on unsubscribe or registration failure.")
        elif p.is_ptr and p.is_const and p.base_type == "char":
            rules.append(f"`{p.name}` is borrowed UTF-8 for the duration of the call.")
        elif p.is_ptr and p.is_const and p.base_type != "void":
            rules.append(f"`{p.name}` is borrowed read-only for the duration of the call.")
        elif p.is_ptr and not p.is_const and p.name not in ("out", "length", "count", "present", "subscription"):
            rules.append(f"`{p.name}` is mutated in place for the duration of the call.")
    if not rules:
        if any(p.base_type == "FerroHandle" and not p.is_ptr for p in fn.params):
            rules.append("Input `FerroHandle` parameters are borrowed for the duration of the call.")
        else:
            rules.append("No heap ownership transferred across the boundary.")
    return " ".join(rules)


def _example_arg_c(p: cm2.CParam) -> str:
    if p.name in ("out", "length", "count", "present", "subscription"):
        return f"&{p.name}"
    if p.base_type == "FerroHandle" and not p.is_ptr:
        return "handle"
    if p.base_type == "FerroHandle" and p.is_ptr:
        return f"&{p.name}"
    if p.base_type == "FerroSlice" and p.is_ptr:
        return "&slice"
    if p.is_fn_ptr or p.base_type in ("FerroEventDataFn", "FerroEventFn"):
        return "on_event"
    if p.base_type == "FerroReleaseFn":
        return "on_release"
    if p.base_type == "void" and p.is_ptr:
        return "NULL"
    if p.base_type == "char" and p.is_ptr and p.is_const:
        return '"value"'
    if p.base_type == "char" and p.is_ptr:
        return "buf"
    if p.is_ptr:
        return f"&{p.name}" if not p.name.endswith("s") else p.name
    if p.base_type == "bool":
        return "true"
    if p.base_type in ("double", "float"):
        return "1.0"
    if p.base_type.startswith("Ferro"):
        return f"{p.name}_val"
    return "0"


def render_multilang_examples(fn: cm2.CFunction, is_core: bool = False) -> dict[str, str]:
    """Generates idiomatic C and 8-binding-language call snippets for `fn`."""
    c_args = ", ".join(_example_arg_c(p) for p in fn.params)
    c_call = f"FerroStatus status = {fn.name}({c_args});" if fn.ret_type == "FerroStatus" else f"{fn.name}({c_args});"
    py_args = ", ".join(p.name or f"arg{i}" for i, p in enumerate(fn.params))
    swift_args = ", ".join(p.name or f"arg{i}" for i, p in enumerate(fn.params))
    dart_args = py_args
    cs_prefix = "Native." if is_core else "GeneratedApi."
    cpp_prefix = "" if is_core else "ferroui::generated::"
    zig_prefix = "ui." if is_core else "ui.generated."
    osp_args = ", ".join(f"{p.name or f'arg{i}'}: {p.name or f'arg{i}'}" for i, p in enumerate(fn.params))

    return {
        "C": c_call,
        "C++": f"FerroStatus status = {cpp_prefix}{fn.name}({c_args});",
        "C#": f"int status = {cs_prefix}{fn.name}({py_args}); // throws FerroException(-12) naming ferroui.json if absent",
        "Dart": f"final status = {fn.name}({dart_args}); // throws FerroError(-12) naming ferroui.json if absent",
        "Go": (
            f'sym, err := ferroui.RequireGeneratedSymbol("{fn.name}") // *ferroui.Error(-12) naming ferroui.json if absent'
            if not is_core
            else f"// cgo / ferroui package wrapper for {fn.name}({py_args})"
        ),
        "Osprey": f'let available = requireAvailable(symbol: "{fn.name}", available: hasSelectedSymbol(symbol: "{fn.name}"))\n// extern call when selected in ferroui.json: {fn.name}({osp_args})',
        "Python": f"status = ferroui.{fn.name}({py_args})  # raises FerroError(-12) naming ferroui.json if absent",
        "Swift": f"let status = try {fn.name}({swift_args}) // throws FerroError(-12) naming ferroui.json if absent",
        "Zig": f"const status = try {zig_prefix}{fn.name}({py_args}); // Error.NotSupported + lastNotSupportedMessage() naming ferroui.json",
    }


def _first_sentence(text: str, limit: int = 200) -> str:
    clean = " ".join((text or "").split())
    if len(clean) <= limit:
        return clean
    return clean[: limit - 3].rstrip() + "..."


def _escape_md_cell(text: str) -> str:
    return (text or "").replace("|", "\\|").replace("\n", " ").strip()


def _group_enums(defines: Iterable[cm2.CDefine]) -> list[tuple[str, str, list[cm2.CDefine]]]:
    """Groups `#define` constants by their Rust enum path (or prefix when standalone)."""
    groups: dict[str, list[cm2.CDefine]] = defaultdict(list)
    order: list[str] = []
    for df in defines:
        rpath = extract_rust_path(df.doc)
        key = rpath if rpath else (df.name.rsplit("_", 1)[0] if "_" in df.name else df.name)
        if key not in groups:
            order.append(key)
        groups[key].append(df)
    return [(k, groups[k][0].doc, groups[k]) for k in order]


def render_core_page(
    model: dict,
    core_header: cm2.AreaHeader,
    callback_typedefs: list[CCallbackTypedef],
) -> str:
    """Renders `core.md` covering every hand-written function, status, struct, callback table, and area."""
    lines = [
        "# FerroUI Core C ABI Reference (`ferroui.h`)",
        "",
        "Generated from `bindings/model/ferroui-api.json` and `src/FerroUI.CApi/include/ferroui.h`.",
        "",
        "Related guides:",
    ]
    for title, path in GUIDE_LINKS:
        lines.append(f"- [{title}]({path})")
    lines.append("")

    # Status constants
    statuses = model.get("abi", {}).get("statuses", [])
    lines += [
        "## Status Codes (`FerroStatus`)",
        "",
        "| Constant | Value | Meaning |",
        "| --- | ---: | --- |",
    ]
    for st in statuses:
        lines.append(f"| `{st['name']}` | `{st['value']}` | {_escape_md_cell(st.get('doc', ''))} |")
    lines.append("")

    # Structs & callback tables
    cb_tables = [st for st in core_header.structs if st.is_callback_table]
    val_structs = [st for st in core_header.structs if not st.is_callback_table]

    lines += [f"## Callback Tables ({len(cb_tables)})", ""]
    if cb_tables:
        for st in cb_tables:
            lines.append(f"### `{st.name}`")
            if st.doc:
                lines.append("")
                lines.append(st.doc)
            lines += ["", "| Field | C Type |", "| --- | --- |"]
            for fld in st.fields:
                dims = "".join(f"[{d}]" for d in fld.array_dims)
                lines.append(f"| `{fld.name}` | `{fld.c_type}{dims}` |")
            lines.append("")
    else:
        lines += ["None in core header.", ""]

    if callback_typedefs:
        lines += [
            f"## Callback Signatures ({len(callback_typedefs)})",
            "",
            "| Typedef | C Signature | Description |",
            "| --- | --- | --- |",
        ]
        for cb in callback_typedefs:
            sig = f"{cb.ret_type} (*{cb.name})({cb.params})"
            lines.append(f"| `{cb.name}` | `{_escape_md_cell(sig)}` | {_escape_md_cell(cb.doc)} |")
        lines.append("")

    lines += [f"## Core Structs ({len(val_structs)})", ""]
    for st in val_structs:
        lines.append(f"### `{st.name}`")
        if st.doc:
            lines.append("")
            lines.append(st.doc)
        lines += ["", "| Field | C Type |", "| --- | --- |"]
        for fld in st.fields:
            dims = "".join(f"[{d}]" for d in fld.array_dims)
            lines.append(f"| `{fld.name}` | `{fld.c_type}{dims}` |")
        lines.append("")

    # Constants / defines
    if core_header.defines:
        lines += [f"## Core Constants ({len(core_header.defines)})", "", "| Constant | Value |", "| --- | --- |"]
        for df in core_header.defines:
            lines.append(f"| `{df.name}` | `{_escape_md_cell(df.value)}` |")
        lines.append("")

    # Core functions
    model_fn_docs = {f["name"]: f for f in model.get("abi", {}).get("functions", [])}
    lines += [f"## Core Functions ({len(core_header.functions)})", ""]
    for fn in core_header.functions:
        meta = model_fn_docs.get(fn.name, {})
        doc = fn.doc or meta.get("doc", "")
        threading = classify_threading(fn, None)
        ownership = classify_ownership(fn)
        shape = classify_memory_shape(fn)
        params_sig = ", ".join(p.raw for p in fn.params) if fn.params else "void"
        lines += [
            f"### `{fn.name}`",
            "",
            "```c",
            f"{fn.ret_type} {fn.name}({params_sig});",
            "```",
            "",
        ]
        if doc:
            lines += [doc, ""]
        lines += [
            f"- **Threading:** {threading}",
            f"- **Ownership:** {ownership}",
            f"- **Memory-sharing shape:** {shape}",
            "",
        ]
        examples = render_multilang_examples(fn, is_core=True)
        lines.append("<details><summary>Examples (C and all 8 binding languages)</summary>")
        lines.append("")
        for lang in LANGUAGES:
            fence = {
                "C": "c",
                "C++": "cpp",
                "C#": "csharp",
                "Dart": "dart",
                "Go": "go",
                "Osprey": "osprey",
                "Python": "python",
                "Swift": "swift",
                "Zig": "zig",
            }[lang]
            lines += [f"**{lang}**", f"```{fence}", examples[lang], "```", ""]
        lines += ["</details>", ""]

    return "\n".join(lines).rstrip("\n") + "\n"


def render_area_page(
    area_meta: dict,
    header: cm2.AreaHeader,
    full_model: dict[str, FullModelItem],
) -> str:
    """Renders `areas/<area>.md` covering every struct, callback table, enum/constant, and function."""
    name = area_meta["name"]
    crate = area_meta["crate"]
    feature = area_meta["feature"]
    hdr_path = str(Path(area_meta["dir"]) / "include" / area_meta["header"])
    uses = area_meta.get("uses", [])

    cb_tables = [st for st in header.structs if st.is_callback_table]
    val_structs = [st for st in header.structs if not st.is_callback_table]
    enum_groups = _group_enums(header.defines)

    lines = [
        f"# Area `{name}` (`{crate}`)",
        "",
        f"- **Crate:** `{crate}`",
        f"- **Cargo feature (`ferroui-capi-app`):** `{feature}`",
        f"- **C header:** `{hdr_path}`",
        f"- **Depends on areas:** {', '.join(f'`{u}`' for u in uses) if uses else 'none'}",
        f"- **Surface:** {len(header.functions)} functions, {len(val_structs)} value structs, "
        f"{len(cb_tables)} callback tables, {len(enum_groups)} enum/constant groups ({len(header.defines)} constants)",
        "",
        "Enable this area in `ferroui.json` under `\"generated_areas\": [\""
        + name
        + "\"]` or list individual symbols under `\"functions\"`.",
        "",
    ]

    # Representative 8-language example for the area
    if header.functions:
        rep = header.functions[0]
        examples = render_multilang_examples(rep, is_core=False)
        lines += [
            f"## Quick Examples (`{rep.name}` across C and all 8 binding languages)",
            "",
        ]
        for lang in LANGUAGES:
            fence = {
                "C": "c",
                "C++": "cpp",
                "C#": "csharp",
                "Dart": "dart",
                "Go": "go",
                "Osprey": "osprey",
                "Python": "python",
                "Swift": "swift",
                "Zig": "zig",
            }[lang]
            lines += [f"**{lang}**", f"```{fence}", examples[lang], "```", ""]

    # Enums & Constants
    if enum_groups:
        lines += [f"## Enums and Constants ({len(enum_groups)} groups, {len(header.defines)} constants)", ""]
        for rpath, hdoc, defs in enum_groups:
            full_item = full_model.get(rpath)
            lines.append(f"### `{rpath}`")
            doc = (full_item.doc if full_item and full_item.doc else hdoc).strip()
            if doc:
                lines += ["", doc]
            lines += ["", "| Constant | Value |", "| --- | ---: |"]
            for df in defs:
                lines.append(f"| `{df.name}` | `{_escape_md_cell(df.value)}` |")
            lines.append("")

    # Callback tables
    if cb_tables:
        lines += [f"## Callback Tables ({len(cb_tables)})", ""]
        for st in cb_tables:
            rpath = extract_rust_path(st.doc)
            full_item = full_model.get(rpath) if rpath else None
            lines.append(f"### `{st.name}`")
            doc = (full_item.doc if full_item and full_item.doc else st.doc).strip()
            if doc:
                lines += ["", doc]
            lines += ["", "| Field | C Type |", "| --- | --- |"]
            for fld in st.fields:
                dims = "".join(f"[{d}]" for d in fld.array_dims)
                lines.append(f"| `{fld.name}` | `{fld.c_type}{dims}` |")
            lines.append("")

    # Value structs
    if val_structs:
        lines += [f"## Value Structs ({len(val_structs)})", ""]
        for st in val_structs:
            rpath = extract_rust_path(st.doc)
            full_item = full_model.get(rpath) if rpath else None
            lines.append(f"### `{st.name}`")
            if rpath:
                lines.append(f"- **Rust type:** `{rpath}`")
            doc = (full_item.doc if full_item and full_item.doc else st.doc).strip()
            if doc:
                lines += ["", doc]
            lines += ["", "| Field | C Type |", "| --- | --- |"]
            for fld in st.fields:
                dims = "".join(f"[{d}]" for d in fld.array_dims)
                lines.append(f"| `{fld.name}` | `{fld.c_type}{dims}` |")
            lines.append("")

    # Functions
    lines += [f"## Functions ({len(header.functions)})", ""]
    for fn in header.functions:
        rpath = extract_rust_path(fn.doc)
        full_item = full_model.get(rpath) if rpath else None
        threading = classify_threading(fn, full_item)
        ownership = classify_ownership(fn)
        shape = classify_memory_shape(fn)
        params_sig = ", ".join(p.raw for p in fn.params) if fn.params else "void"
        lines += [
            f"### `{fn.name}`",
            "",
            "```c",
            f"{fn.ret_type} {fn.name}({params_sig});",
            "```",
            "",
        ]
        if rpath:
            loc = f" (`{full_item.location}`)" if full_item and full_item.location else ""
            lines.append(f"- **Rust item:** `{rpath}`{loc}")
        if full_item and full_item.cfg:
            lines.append(f"- **Platform / feature gate:** `{full_item.cfg}`")
        lines += [
            f"- **Threading:** {threading}",
            f"- **Ownership:** {ownership}",
            f"- **Memory-sharing shape:** {shape}",
        ]
        doc = (full_item.doc if full_item and full_item.doc else fn.doc).strip()
        if doc:
            lines += ["", doc]
        examples = render_multilang_examples(fn, is_core=False)
        lines += [
            "",
            "**C:** `" + examples["C"] + "`",
            "",
            "| Language | Call |",
            "| --- | --- |",
        ]
        for lang in LANGUAGES[1:]:
            one_line = examples[lang].splitlines()[0]
            lines.append(f"| {lang} | `{_escape_md_cell(one_line)}` |")
        lines.append("")

    return "\n".join(lines).rstrip("\n") + "\n"


def render_site_index(
    model: dict,
    core_header: cm2.AreaHeader,
    callback_typedefs: list[CCallbackTypedef],
    area_stats: list[dict],
    full_model_loaded: bool,
) -> str:
    """Renders the reference overview page (used for both `<out>/index.md` and `docs/c-abi-reference.md`)."""
    total_gen_fns = sum(a["functions"] for a in area_stats)
    total_gen_structs = sum(a["structs"] for a in area_stats)
    total_gen_cbs = sum(a["callback_tables"] for a in area_stats)
    total_gen_defines = sum(a["constants"] for a in area_stats)
    core_cb_tables = sum(1 for st in core_header.structs if st.is_callback_table)
    core_val_structs = len(core_header.structs) - core_cb_tables
    total_fns = len(core_header.functions) + total_gen_fns
    total_structs = core_val_structs + total_gen_structs

    lines = [
        "# FerroUI C ABI Reference",
        "",
        "<!-- Generated by scripts/capi/generate_reference_docs.py from bindings/model/ferroui-api.json and generated area headers. Do not edit by hand. -->",
        "",
        f"Reference catalog generated from **API model format {model.get('format', 2)}** "
        f"(ABI version `{model.get('abi_version', 1)}`, "
        f"API fingerprint `{model.get('fingerprint', 0)}`, "
        f"model fingerprint `{model.get('model_fingerprint', 0)}`).",
        "",
        f"- **Core hand-written header (`ferroui.h`):** {len(core_header.functions)} functions, "
        f"{core_val_structs} value structs, {core_cb_tables} function/callback table (`FerroApi`), "
        f"{len(callback_typedefs)} callback signatures, {len(core_header.defines)} constants",
        f"- **Generated area headers ({len(area_stats)} areas):** {total_gen_fns} functions, "
        f"{total_gen_structs} value structs, {total_gen_cbs} callback tables, {total_gen_defines} enum constants",
        f"- **Combined C ABI surface:** {total_fns} functions, {total_structs} value structs, "
        f"{core_cb_tables + total_gen_cbs} callback/API tables, {len(callback_typedefs)} callback signatures",
        "",
        "## Regenerating the Full Documentation Site Corpus",
        "",
        "The committed index page stays lightweight; generate the complete multi-page Markdown corpus "
        "(including Rust doc comments from `--full-model` for every function, struct, enum, callback table, "
        "and constant) on demand or consume the `capi-reference-docs` CI artifact:",
        "",
        "```sh",
        "cargo run --locked --profile fast-release -p ferroui-capi-gen -- extract --full-model target/capi-full-model",
        "python3 scripts/capi/generate_reference_docs.py --full-model target/capi-full-model --out target/capi-reference-docs",
        "```",
        "",
        "Verify that the committed index is current:",
        "",
        "```sh",
        "python3 scripts/capi/generate_reference_docs.py --check",
        "```",
        "",
        "## Hand-Written Guides",
        "",
        "Start with the hand-written guides for concepts, architecture, and performance, then use this reference for exact signatures and per-area catalogs:",
        "",
        "| Topic | Guide |",
        "| --- | --- |",
    ]
    for title, path in GUIDE_LINKS:
        lines.append(f"| {title} | `{path}` |")

    lines += [
        "",
        "## Threading and Ownership Rules",
        "",
        "| Rule | Contract |",
        "| --- | --- |",
        "| **UI thread** | UI object handles (`FerroHandle` for controls/elements/windows) and `ferro_slice_release` run on the UI thread initialized by `ferro_init` / `ferro_app_run` / `ferro_app_init_hosted`. Calling from another thread returns `FERRO_WRONG_THREAD` (`-7`). |",
        "| **Any thread** | Pure value functions, `ferro_opaque_retain`/`ferro_opaque_release`, `ferro_release_any`, `ferro_post_data`, and numeric signal slot stores/loads are safe from any thread. |",
        "| **Counted handles** | Functions returning a `FerroHandle` (or writing `FerroHandle* out`) transfer one strong reference to the caller. Release UI handles with `ferro_release` (or `ferro_release_any` from a finalizer) and opaque handles with `ferro_opaque_release`. |",
        "| **Borrowed buffers** | `const T*` / `T*` slice arguments and `const char*` UTF-8 strings (with explicit byte length or `-1` for NUL-terminated) are borrowed only for the duration of the call. |",
        "| **Zero-copy views** | Functions ending in `_view` write a `FerroSlice` whose memory stays valid until the caller passes `slice.token` to `ferro_slice_release`. |",
        "| **Callbacks** | Every callback taking `user_data` accepts a `FerroReleaseFn` called exactly once when the subscription is cancelled, the target is destroyed, or registration fails. Exceptions/panics must never cross `extern \"C\"`. |",
        "| **Trimmed libraries** | All 8 bindings resolve optional and generated symbols lazily. Missing symbols return `FERRO_NOT_SUPPORTED` (`-12`) with a message naming `ferroui.json`. |",
        "",
        "## Memory-Sharing Shapes Across All 8 Binding Languages",
        "",
        "| Shape | C Pattern | C++ | C# | Dart | Go | Osprey | Python | Swift | Zig |",
        "| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |",
        "| Borrowed slice in | `(const T* ptr, int64_t count)` | `MemorySpan<const T>` / `std::span` | `ReadOnlySpan<T>` | `TypedData` / `Pointer<T>` | `[]T` (`unsafe.SliceData`) | manifest `extern fn` | `memoryview` / `ctypes` | `UnsafeBufferPointer<T>` | `[]const T` |",
        "| In-place mutable buffer | `(T* ptr, int64_t count)` | `MemorySpan<T>` / `std::span` | `Span<T>` | `Uint8List` / `Pointer<T>` | `[]T` | manifest `extern fn` | `memoryview` / buffer protocol | `UnsafeMutableBufferPointer<T>` | `[]T` |",
        "| Sequence out (caller buffer) | `(T* buf, int64_t cap, int64_t* count)` | `std::vector<T>` / `MemorySpan<T>` | `Span<T>` | `Pointer<T>` | `[]T` | manifest `extern fn` | `ctypes` array | `UnsafeMutableBufferPointer<T>` | `[]T` |",
        "| Sequence out (zero-copy view) | `(*_view(..., FerroSlice* out))` + `ferro_slice_release` | `SliceView<T>` | `SliceView<T>.AsSpan()` | `SliceView` (`asUint8List` / `asFloat32List`) | `SliceView[T].Slice()` | `ferro_slice_release` | `SliceView.view` (`memoryview`) | `SliceView<Element>.elements` | `SliceView(T).slice()` |",
        "| Shared pixel buffer | `ferro_buffer_lock` -> `FerroBuffer` -> `ferro_buffer_release` | `BufferLock::span()` | `BufferLock` (`Span<byte>`) | `BufferLock.memory` (`Uint8List`) | `BufferLock.Memory` (`[]byte`) | `ferro_buffer_lock` | `BufferLock.view` + `__buffer__` | `BufferLock` (`UnsafeMutableRawBufferPointer`) | `BufferLock.memory` (`[]u8`) |",
        "| Async completion | `ferro_operation_*` (`FERRO_PENDING` -> `FERRO_OK` / `FERRO_CANCELED`) | `ferroui::Operation` | `FerroOperation` | `FerroOperation` | `ferroui.Operation` | `ferro_operation_*` | `Operation` | `FerroOperation` | `ui.Operation` |",
        "",
        "## Cross-Language Example (C + 8 Bindings)",
        "",
        "Setting a typed value struct (`FerroBaseThickness`) on a `Border` using generated area function `ferro_border_set_border_thickness` (area `controls`, feature `area-controls`):",
        "",
        "```c",
        "/* C */",
        "FerroBaseThickness t = { 1.0, 2.0, 3.0, 4.0 };",
        "FerroStatus st = ferro_border_set_border_thickness(border, t);",
        "```",
        "",
        "```cpp",
        "// C++ (lazy symbol resolution; throws ferroui::Error(FERRO_NOT_SUPPORTED) naming ferroui.json if omitted)",
        "ferroui::generated::FerroBaseThickness t{1.0, 2.0, 3.0, 4.0};",
        "FerroStatus st = ferroui::generated::ferro_border_set_border_thickness(border.handle(), t);",
        "```",
        "",
        "```csharp",
        "// C# (.NET 8/10 ReadyToRun & NativeAOT safe; throws FerroException(-12) naming ferroui.json if omitted)",
        "var t = new FerroBaseThickness { left = 1, top = 2, right = 3, bottom = 4 };",
        "int st = GeneratedApi.ferro_border_set_border_thickness(border.Handle, t);",
        "```",
        "",
        "```dart",
        "// Dart (lazy _requireLib check; throws FerroError(ferroNotSupported) naming ferroui.json if omitted)",
        "final st = ferro_button_click_mode(button.handle, outModePtr);",
        "```",
        "",
        "```go",
        "// Go (cgo lazy dlsym/GetProcAddress; returns *ferroui.Error{Status: StatusNotSupported} naming ferroui.json)",
        'sym, err := ferroui.RequireGeneratedSymbol("ferro_border_set_border_thickness")',
        "```",
        "",
        "```osprey",
        "// Osprey (compile-time selection check via hasSelectedSymbol + requireAvailable)",
        'let check = requireAvailable(symbol: "ferro_border_set_border_thickness", available: hasSelectedSymbol(symbol: "ferro_border_set_border_thickness"))',
        "```",
        "",
        "```python",
        "# Python (_LazyFn; raises FerroError(FERRO_NOT_SUPPORTED) naming ferroui.json if omitted)",
        "t = FerroBaseThickness(1.0, 2.0, 3.0, 4.0)",
        "st = ferro_border_set_border_thickness(border.handle, t)",
        "```",
        "",
        "```swift",
        "// Swift (Library.require; throws FerroError(status: ferroNotSupported) naming ferroui.json if omitted)",
        "let st = try ferro_sharpen_effect_kernel_view(&sharpen, &slice)",
        "```",
        "",
        "```zig",
        "// Zig (requireSymbol; returns Error.NotSupported with lastNotSupportedMessage() naming ferroui.json)",
        "const t = ui.generated.FerroBaseThickness{ .left = 1, .top = 2, .right = 3, .bottom = 4 };",
        "const st = try ui.generated.ferro_border_set_border_thickness(border.handle, t);",
        "```",
        "",
        f"## Generated Areas Catalog ({len(area_stats)} areas)",
        "",
        "| Area | Crate | Feature | Header | Functions | Structs | Callback Tables | Constants | Uses |",
        "| --- | --- | --- | --- | ---: | ---: | ---: | ---: | --- |",
    ]
    for stat in area_stats:
        uses_str = ", ".join(f"`{u}`" for u in stat["uses"]) if stat["uses"] else "-"
        area_link = f"[`{stat['name']}`](areas/{stat['name']}.md)" if full_model_loaded else f"`{stat['name']}`"
        lines.append(
            f"| {area_link} | `{stat['crate']}` | `{stat['feature']}` | `{stat['header']}` "
            f"| {stat['functions']} | {stat['structs']} | {stat['callback_tables']} | {stat['constants']} | {uses_str} |"
        )
    lines.append("")
    return "\n".join(lines).rstrip("\n") + "\n"


def generate_reference(
    root: Path,
    full_model_dir: Path | None = None,
    out_dir: Path | None = None,
    index_out: Path | None = None,
    only_area: str | None = None,
    check: bool = False,
) -> tuple[bool, dict]:
    model_path = root / "bindings" / "model" / "ferroui-api.json"
    core_header_path = root / "src" / "FerroUI.CApi" / "include" / "ferroui.h"
    model = json.loads(model_path.read_text(encoding="utf-8"))
    core_text = core_header_path.read_text(encoding="utf-8")
    core_header = cm2.parse_header(core_text, area="core", header_path=str(core_header_path.relative_to(root)))
    callback_typedefs = parse_callback_typedefs(core_text)

    full_model: dict[str, FullModelItem] = {}
    if full_model_dir is not None:
        full_model = load_full_model(full_model_dir)

    areas_meta = model.get("generated_areas", [])
    if only_area:
        areas_meta = [a for a in areas_meta if a["name"] == only_area]
        if not areas_meta:
            raise ValueError(f"unknown generated area: {only_area}")

    area_stats: list[dict] = []
    parsed_headers: dict[str, cm2.AreaHeader] = {}
    for area in areas_meta:
        hdr_rel = str(Path(area["dir"]) / "include" / area["header"])
        hdr_abs = root / hdr_rel
        if not hdr_abs.is_file():
            raise FileNotFoundError(f"missing header for area '{area['name']}': {hdr_rel}")
        hdr = cm2.parse_header(hdr_abs.read_text(encoding="utf-8"), area=area["name"], header_path=hdr_rel)
        parsed_headers[area["name"]] = hdr
        cb_count = sum(1 for st in hdr.structs if st.is_callback_table)
        val_count = len(hdr.structs) - cb_count
        area_stats.append(
            {
                "name": area["name"],
                "crate": area["crate"],
                "feature": area["feature"],
                "header": hdr_rel,
                "uses": area.get("uses", []),
                "functions": len(hdr.functions),
                "structs": val_count,
                "callback_tables": cb_count,
                "constants": len(hdr.defines),
                "doc_matches": sum(
                    1
                    for fn in hdr.functions
                    if (rp := extract_rust_path(fn.doc)) and rp in full_model and full_model[rp].doc
                ),
            }
        )

    stale = False
    if index_out is not None and only_area is None:
        index_md = render_site_index(model, core_header, callback_typedefs, area_stats, full_model_loaded=False)
        existing = index_out.read_text(encoding="utf-8") if index_out.is_file() else None
        if existing != index_md:
            if check:
                print(f"stale: {index_out.relative_to(root) if index_out.is_relative_to(root) else index_out}", file=sys.stderr)
                stale = True
            else:
                index_out.parent.mkdir(parents=True, exist_ok=True)
                index_out.write_text(index_md, encoding="utf-8", newline="\n")

    if out_dir is not None:
        areas_out = out_dir / "areas"
        areas_out.mkdir(parents=True, exist_ok=True)
        (out_dir / "index.md").write_text(
            render_site_index(model, core_header, callback_typedefs, area_stats, full_model_loaded=True),
            encoding="utf-8",
            newline="\n",
        )
        (out_dir / "core.md").write_text(
            render_core_page(model, core_header, callback_typedefs),
            encoding="utf-8",
            newline="\n",
        )
        for area in areas_meta:
            page = render_area_page(area, parsed_headers[area["name"]], full_model)
            (areas_out / f"{area['name']}.md").write_text(page, encoding="utf-8", newline="\n")
        manifest = {
            "format": 1,
            "api_model_format": model.get("format", 2),
            "abi_version": model.get("abi_version", 1),
            "api_fingerprint": model.get("fingerprint", 0),
            "model_fingerprint": model.get("model_fingerprint", 0),
            "full_model_items_loaded": len(full_model),
            "guides": [{"title": t, "path": p} for t, p in GUIDE_LINKS],
            "languages": list(LANGUAGES),
            "core": {
                "page": "core.md",
                "header": "src/FerroUI.CApi/include/ferroui.h",
                "functions": len(core_header.functions),
                "structs": len(core_header.structs),
                "callback_typedefs": len(callback_typedefs),
                "constants": len(core_header.defines),
            },
            "areas": [
                {**stat, "page": f"areas/{stat['name']}.md"}
                for stat in area_stats
            ],
        }
        (out_dir / "manifest.json").write_text(
            json.dumps(manifest, indent=2, ensure_ascii=False) + "\n",
            encoding="utf-8",
            newline="\n",
        )

    summary = {
        "areas": len(area_stats),
        "core_functions": len(core_header.functions),
        "generated_functions": sum(a["functions"] for a in area_stats),
        "generated_structs": sum(a["structs"] for a in area_stats),
        "generated_callback_tables": sum(a["callback_tables"] for a in area_stats),
        "generated_constants": sum(a["constants"] for a in area_stats),
        "full_model_items": len(full_model),
        "doc_matches": sum(a["doc_matches"] for a in area_stats),
    }
    return (not stale), summary


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path, default=ROOT, help="Repository root directory")
    parser.add_argument(
        "--full-model",
        type=Path,
        default=None,
        help="Optional directory written by `ferroui-capi-gen extract --full-model <dir>`",
    )
    parser.add_argument(
        "--out",
        type=Path,
        default=None,
        help="Optional output directory for the full multi-page documentation site corpus",
    )
    parser.add_argument(
        "--index-out",
        type=Path,
        default=None,
        help="Committed reference index Markdown path (default: <root>/docs/c-abi-reference.md)",
    )
    parser.add_argument("--area", default=None, help="Generate only one named area (for testing)")
    parser.add_argument("--check", action="store_true", help="Fail if the committed index is stale")
    args = parser.parse_args(argv)

    root = args.root.resolve()
    index_out = args.index_out if args.index_out is not None else (root / "docs" / "c-abi-reference.md")
    ok, summary = generate_reference(
        root=root,
        full_model_dir=args.full_model,
        out_dir=args.out,
        index_out=index_out,
        only_area=args.area,
        check=args.check,
    )
    print(
        f"C ABI reference docs: {summary['areas']} areas, "
        f"{summary['core_functions']} core + {summary['generated_functions']} generated functions, "
        f"{summary['generated_structs']} structs, {summary['generated_callback_tables']} callback tables, "
        f"{summary['generated_constants']} constants"
        + (f", {summary['doc_matches']} Rust doc matches ({summary['full_model_items']} full-model items)" if summary["full_model_items"] else "")
    )
    if not ok:
        print("Run: python3 scripts/capi/generate_reference_docs.py", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
