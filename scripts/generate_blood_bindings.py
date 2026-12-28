#!/usr/bin/env python3
"""The Blood backend of the bindings of FerroUI: reads the API model
(`bindings/model/ferroui-api.json`) and writes a complete, modular, pay-for-use trimmable,
contract-verified Blood package over the full C ABI (`ferroui-capi`):

    abi_types.blood        shared value types (`FerroError`, `@repr(C)` structs, fingerprints)
    abi_constants.blood    all `FERRO_*` status/flag/feature constants
    abi_service.blood      `pub extern service FerroAbi` covering all enabled C ABI + v2 symbols
    abi_<area>.blood       granular per-area Blood wrappers covering 100% of `ferroui.h`
                           (424 functions across 27 areas), each backed by its own zero-global-root
                           per-function lazy C11 translation unit (`c/ferro_shim_<area>.c`)
    generated.blood        model-format-2 (`c_model_v2`) `Operation`, `SliceView`, `OpaqueHandle`,
                           `MemorySpan`, `@repr(C)` POD structs, defines, and showcase or
                           manifest-selected `functions` / `generated_areas` across all 150 areas
    enums.blood            typed `@derive(Copy, Eq, Show)` Blood enums with `to_i64` / `from_i64`
    ids.blood              stable type/property/event IDs and `register_types()`
    frame.blood            zero-copy `std.bytes.Bytes` 8-byte little-endian binary frame encoder
                           with `requires`/`ensures` alignment contracts and `VNode` reconciliation
    signals.blood          mapped shared-memory `FerroSignalTable` atomic `SharedSlot` +
                           equality-guarded `Signal<T>` and `BatchScope` coalescing
    controls.blood         custom Blood controls and `DrawContext` (emitted when `controls` enabled)
    handles.blood          zero-cost `@repr(transparent)` typed handles for all classes with
                           compile-time checked trait hierarchy, typed getters/setters/events,
                           attached properties, and zero-cost upcasts
    builders.blood         fluent zero-copy move-chaining `VNode` declarative builders
    verified.blood         contract-verified `pad8`, signal bitset bijection, `History<T>` undo/redo
                           algebra, and `BoundedTimer` (`elapsed_ms <= duration_ms`)

How to run (from the repository root; Python 3, standard library only):

    python3 scripts/generate_blood_bindings.py            # the full bindings and the samples
    python3 scripts/generate_blood_bindings.py --check    # exit 1 if any file is stale
    python3 scripts/generate_blood_bindings.py --select path/to/ferroui.json
"""

from __future__ import annotations

import argparse
import glob
import json
import os
from pathlib import Path
import re
import sys

SCRIPTS_DIR = os.path.dirname(os.path.abspath(__file__))
if SCRIPTS_DIR not in sys.path:
    sys.path.insert(0, SCRIPTS_DIR)
if os.path.join(SCRIPTS_DIR, "capi") not in sys.path:
    sys.path.insert(0, os.path.join(SCRIPTS_DIR, "capi"))

from generate_cpp_bindings import kinds_of, ordered  # noqa: E402
from generate_osprey_bindings import Selection  # noqa: E402
import blood_abi_emit as abi_emit  # noqa: E402

ROOT = os.path.dirname(SCRIPTS_DIR)
MODEL = os.path.join(ROOT, "bindings", "model", "ferroui-api.json")
OVERRIDES_PATH = os.path.join(ROOT, "bindings", "blood", "overrides.json")
OUT = os.path.join(ROOT, "bindings", "blood", "full")
SAMPLE_MANIFESTS = os.path.join(ROOT, "samples", "CApi", "blood", "*", "ferroui.json")

BLOOD_HEADER = abi_emit.BLOOD_GEN_HEADER
KEYWORDS = abi_emit.BLOOD_KEYWORDS

# Methods already defined on `IsObject` or `VNode` that generated properties/events must not collide with.
OBJECT_RESERVED = {
    "raw", "raw_val", "is_null", "create", "from_raw", "to_object", "retain", "release",
    "add_child", "remove_child", "clear", "show", "close", "focus", "raise", "subscribe",
    "subscribe_queued", "find", "as_object", "as_visual", "as_layoutable", "as_control",
    "as_styled_element", "as_content_control", "as_panel", "as_base",
    "set_grid_row", "get_grid_row", "set_grid_column", "get_grid_column",
    "set_canvas_left", "get_canvas_left", "set_canvas_top", "get_canvas_top",
}

VNODE_RESERVED = {
    "element", "reuse", "key", "key_str", "memo", "child", "children", "attr", "bind",
    "on", "encode", "net_balance", "commit",
}


def snake(words: list[str]) -> str:
    return "_".join(w.lower() for w in words if w)


def snake_of(name: str) -> str:
    return re.sub(r"(?<=[a-z0-9])(?=[A-Z])|(?<=[A-Z])(?=[A-Z][a-z])", "_", name).lower()


def scream(words: list[str]) -> str:
    s = "_".join(w.upper() for w in words if w)
    if not s or s[0].isdigit():
        s = "V_" + s
    return s


def pascal_member(name: str) -> str:
    clean = re.sub(r"[^A-Za-z0-9_]", "_", name)
    if not clean:
        return "NoneVal"
    if clean[0].isdigit():
        clean = "V" + clean
    elif clean[0].islower():
        clean = clean[0].upper() + clean[1:]
    if clean in KEYWORDS:
        clean += "Val"
    return clean


def safe_method(name: str, extra_reserved: set[str] | None = None) -> str:
    ident = re.sub(r"[^A-Za-z0-9_]", "_", name or "prop")
    if not ident or ident[0].isdigit():
        ident = "p_" + ident
    if ident in KEYWORDS or (extra_reserved and ident in extra_reserved):
        ident += "_val"
    return ident


def chain_of(cls: dict, by_name: dict[str, dict]) -> list[dict]:
    result, cur, seen = [], cls, set()
    while cur is not None and cur["name"] not in seen:
        seen.add(cur["name"])
        result.append(cur)
        base = cur.get("base")
        cur = by_name.get(base) if base else None
    return result


def blood_kind_info(kind: str) -> tuple[str, str]:
    """Map an API model scalar kind to (Blood type, category)."""
    if kind == "float":
        return ("f64", "number")
    if kind == "int":
        return ("i64", "integer")
    if kind == "bool":
        return ("bool", "bool")
    if kind == "string":
        return ("str", "text")
    if kind == "object":
        return ("u64", "object")
    if kind.startswith("enum:"):
        return (kind[5:], "enum")
    return ("str", "text")


# ---- Package Manifest (`package.blood`) ------------------------------------------------------


def emit_package_blood(c_stems: list[str], pkg_name: str = "ferroui") -> str:
    sources = ", ".join(f'"c/ferro_shim_{stem}.c"' for stem in c_stems)
    return f"""{BLOOD_HEADER}
Package {{
    name: "{pkg_name}"
    caps: []
    ffi: .Some {{ value: Ffi {{
        symbols: ["ferro_blood_*"]
        common: Link {{
            c_sources: [{sources}]
            include_dirs: ["c"]
            c_flags: ["-std=c11", "-O2", "-Wall", "-Wextra"]
        }}
        linux: Link {{
            libs: ["dl"]
        }}
        windows: Link {{
            libs: ["kernel32"]
        }}
    }} }}
}}
"""


def emit_abi_service(service_decls: list[str]) -> str:
    lines = [
        BLOOD_HEADER,
        "// FerroUI C ABI `extern service FerroAbi` (uncalled entries are dead-stripped by Blood).",
        "",
        "namespace ferroui",
        "",
        "pub extern service FerroAbi {",
    ]
    lines.extend(service_decls)
    lines.append("}")
    lines.append("")
    return "\n".join(lines)


# ---- Enumerations (`enums.blood`) ------------------------------------------------------------


def emit_enums(model: dict, used_enums: set[str] | None) -> str:
    lines = [
        BLOOD_HEADER,
        "// FerroUI typed enumerations with `to_i64` and `from_i64` conversions.",
        "",
        "namespace ferroui",
        "",
    ]
    for enum in model["enums"]:
        ename = enum["name"]
        if used_enums is not None and ename not in used_enums:
            continue
        members = enum["members"]
        if not members:
            continue
        used_variants: set[str] = set()
        mapped: list[tuple[str, int]] = []
        for m in members:
            vname = pascal_member(m["name"])
            cand = vname
            k = 2
            while cand in used_variants:
                cand = f"{vname}{k}"
                k += 1
            used_variants.add(cand)
            mapped.append((cand, int(m["value"])))

        lines.append("@derive(Copy, Eq, Show)")
        lines.append(f"pub enum {ename} {{")
        for vname, _ in mapped:
            lines.append(f"    {vname}")
        lines.append("}")
        lines.append("")
        lines.append(f"pub fn {ename}.to_i64(e: {ename}) -> i64 {{")
        lines.append("    match e {")
        for vname, val in mapped:
            lines.append(f"        .{vname} => {abi_emit.blood_i64_lit(val)}")
        lines.append("    }")
        lines.append("}")
        lines.append("")
        lines.append(f"pub fn {ename}.from_i64(v: i64) -> Option<{ename}> {{")
        lines.append("    match v {")
        for vname, val in mapped:
            lines.append(f"        {abi_emit.blood_i64_lit(val)} => .Some(.{vname})")
        lines.append("        _ => .None")
        lines.append("    }")
        lines.append("}")
        lines.append("")
    return "\n".join(lines)


# ---- Stable IDs (`ids.blood`) ----------------------------------------------------------------


def emit_ids(classes: list[dict], props: list[dict], events: list[dict]) -> str:
    lines = [
        BLOOD_HEADER,
        "// Stable FerroUI numeric IDs for classes, properties, and routed events.",
        "",
        "namespace ferroui.types",
        "",
    ]
    seen_t: set[str] = set()
    for cls in classes:
        cname = scream(cls["words"])
        if cname in seen_t:
            continue
        seen_t.add(cname)
        lines.append(f"pub const {cname}: i64 = {abi_emit.blood_i64_lit(int(cls['id']))}")

    lines.extend([
        "",
        "/// Registers every creatable class in this selection (for by-use / trimmed libraries).",
        "pub fn register_all() needs { ferroui.FerroAbi } {",
    ])
    creatable_entries = [cls["entry"] for cls in classes if cls.get("creatable") and cls.get("entry")]
    if creatable_entries:
        for entry in creatable_entries:
            lines.append(f'    let _ = ferroui.abi.register_type_entry("{entry}")')
    else:
        lines.append("    ()")
    lines.append("}")

    lines.extend(["", "namespace ferroui.props", ""])
    seen_p: set[str] = set()
    for prop in props:
        pname = scream(prop["words"])
        if pname in seen_p:
            continue
        seen_p.add(pname)
        lines.append(f"pub const {pname}: i64 = {abi_emit.blood_i64_lit(int(prop['id']))}")

    lines.extend(["", "namespace ferroui.events", ""])
    seen_e: set[str] = set()
    for ev in events:
        ename = scream(ev["words"])
        if ename in seen_e:
            continue
        seen_e.add(ename)
        lines.append(f"pub const {ename}: i64 = {abi_emit.blood_i64_lit(int(ev['id']))}")
    lines.append("")
    return "\n".join(lines)


# ---- Zero-Copy Binary Frame Encoder (`frame.blood`) ------------------------------------------


def emit_frame() -> str:
    return f"""{BLOOD_HEADER}
// Zero-copy little-endian 8-byte aligned binary frame encoder (`ferro_frame_commit_bytes`).
// Wire opcodes match `bindings/model/ferroui-api.json` (`frame.records`, opcodes 1..12).

namespace ferroui

pub const FRAME_OP_OPEN: u32 = 1u32
pub const FRAME_OP_CLOSE: u32 = 2u32
pub const FRAME_OP_TEXT: u32 = 3u32
pub const FRAME_OP_NUMBER: u32 = 4u32
pub const FRAME_OP_INTEGER: u32 = 5u32
pub const FRAME_OP_BOOL: u32 = 6u32
pub const FRAME_OP_ON: u32 = 7u32
pub const FRAME_OP_TEXT16: u32 = 8u32
pub const FRAME_OP_KEY_TEXT: u32 = 9u32
pub const FRAME_OP_MEMO: u32 = 10u32
pub const FRAME_OP_REUSE: u32 = 11u32
pub const FRAME_OP_BIND: u32 = 12u32

/// Rounds a byte length up to an 8-byte wire boundary.
pub fn frame_pad8(n: u64) -> u64 ensures {{ r => r >= n && r % 8u64 == 0u64 }} {{
    ((n + 7u64) / 8u64) * 8u64
}}

/// Declarative attribute attached to a `VNode` element.
@derive(Eq, Show)
pub enum Attr {{
    Text {{ prop: i64, value: str }}
    Number {{ prop: i64, value: f64 }}
    Integer {{ prop: i64, value: i64 }}
    Bool {{ prop: i64, value: bool }}
    On {{ event: i64, tag: i64, value_prop: i64 }}
    Bind {{ prop: i64, slot: i64 }}
}}

/// Declarative virtual UI node encoded into a single zero-copy 8-byte aligned binary frame.
@derive(Eq, Show)
pub struct VNode {{
    pub type_id: i64
    pub key_id: i64 = 0i64
    pub key_text: str = ""
    pub is_memo: bool = false
    pub memo_version: i64 = 0i64
    pub memo_tag_base: i64 = 0i64
    pub is_reuse: bool = false
    pub attrs: Vec<Attr> = []
    pub children: Vec<VNode> = []
}}

pub fn VNode.element(type_id: i64) -> VNode {{
    VNode {{ type_id }}
}}

pub fn VNode.reuse(key_id: i64, version: i64, tag_base: i64) -> VNode {{
    VNode {{ type_id: 0i64, key_id, is_reuse: true, memo_version: version, memo_tag_base: tag_base }}
}}

pub fn VNode.key(move v: VNode, k: i64) -> VNode {{
    v.key_id = k
    move v
}}

pub fn VNode.key_str(move v: VNode, s: str) -> VNode {{
    v.key_text = s.clone()
    move v
}}

pub fn VNode.memo(move v: VNode, version: i64, tag_base: i64) -> VNode {{
    v.is_memo = true
    v.memo_version = version
    v.memo_tag_base = tag_base
    move v
}}

pub fn VNode.attr(move v: VNode, move a: Attr) -> VNode {{
    v.attrs.push(move a)
    move v
}}

pub fn VNode.bind(move v: VNode, prop: i64, slot: i64) -> VNode {{
    v.attrs.push(.Bind {{ prop, slot }})
    move v
}}

pub fn VNode.on(move v: VNode, event: i64, tag: i64, value_prop: i64) -> VNode {{
    v.attrs.push(.On {{ event, tag, value_prop }})
    move v
}}

pub fn VNode.child(move v: VNode, move c: VNode) -> VNode {{
    v.children.push(move c)
    move v
}}

/// Returns the net open/close wire record balance for `v` (always `0` for valid trees).
pub fn VNode.net_balance(v: VNode) -> i64 ensures {{ r => r == 0i64 }} {{
    if v.is_reuse {{ return 0i64 }}
    let bal: i64 = 1i64
    for c in v.children {{
        bal += c.net_balance()
    }}
    bal - 1i64
}}

/// Little-endian 8-byte aligned binary frame encoder backed by `std.bytes.Bytes`.
pub struct FrameEncoder {{
    pub buf: std.bytes.Bytes
    pub depth: i64 = 0i64
}}

pub fn FrameEncoder.new() -> FrameEncoder {{
    FrameEncoder {{ buf: std.bytes.Bytes.with_capacity(512u64), depth: 0i64 }}
}}

pub fn FrameEncoder.with_capacity(cap: u64) -> FrameEncoder {{
    FrameEncoder {{ buf: std.bytes.Bytes.with_capacity(cap), depth: 0i64 }}
}}

pub fn FrameEncoder.clear(mut enc: FrameEncoder) {{
    enc.buf.clear()
    enc.depth = 0i64
}}

pub fn FrameEncoder.len(enc: FrameEncoder) -> u64 {{
    enc.buf.len()
}}

pub fn FrameEncoder.open(mut enc: FrameEncoder, type_id: i64, key_id: i64) {{
    enc.buf.push_u32_le(FRAME_OP_OPEN)
    enc.buf.push_u32_le(24u32)
    enc.buf.push_u64_le(type_id.to_u64())
    enc.buf.push_u64_le(key_id.to_u64())
    enc.depth += 1i64
}}

pub fn FrameEncoder.close(mut enc: FrameEncoder) requires enc.depth > 0i64 {{
    enc.buf.push_u32_le(FRAME_OP_CLOSE)
    enc.buf.push_u32_le(8u32)
    enc.depth -= 1i64
}}

pub fn FrameEncoder.key_text(mut enc: FrameEncoder, key: str) {{
    let bytes: [u8] = key
    let n = bytes.len()
    let padded = frame_pad8(n)
    enc.buf.push_u32_le(FRAME_OP_KEY_TEXT)
    enc.buf.push_u32_le((16u64 + padded).to_u32())
    enc.buf.push_u64_le(n)
    enc.buf.push_bytes(bytes)
    let pad = padded - n
    for _ in 0u64..pad {{ enc.buf.push_byte(0u8) }}
}}

pub fn FrameEncoder.memo(mut enc: FrameEncoder, version: i64, tag_base: i64) {{
    enc.buf.push_u32_le(FRAME_OP_MEMO)
    enc.buf.push_u32_le(24u32)
    enc.buf.push_u64_le(version.to_u64())
    enc.buf.push_u64_le(tag_base.to_u64())
}}

pub fn FrameEncoder.reuse(mut enc: FrameEncoder, key_id: i64, version: i64, tag_base: i64) {{
    enc.buf.push_u32_le(FRAME_OP_REUSE)
    enc.buf.push_u32_le(32u32)
    enc.buf.push_u64_le(key_id.to_u64())
    enc.buf.push_u64_le(version.to_u64())
    enc.buf.push_u64_le(tag_base.to_u64())
}}

pub fn FrameEncoder.text(mut enc: FrameEncoder, prop: i64, value: str) {{
    let bytes: [u8] = value
    let n = bytes.len()
    let padded = frame_pad8(n)
    enc.buf.push_u32_le(FRAME_OP_TEXT)
    enc.buf.push_u32_le((24u64 + padded).to_u32())
    enc.buf.push_u64_le(prop.to_u64())
    enc.buf.push_u64_le(n)
    enc.buf.push_bytes(bytes)
    let pad = padded - n
    for _ in 0u64..pad {{ enc.buf.push_byte(0u8) }}
}}

pub fn FrameEncoder.number(mut enc: FrameEncoder, prop: i64, value: f64) {{
    enc.buf.push_u32_le(FRAME_OP_NUMBER)
    enc.buf.push_u32_le(24u32)
    enc.buf.push_u64_le(prop.to_u64())
    enc.buf.push_u64_le(value.to_bits())
}}

pub fn FrameEncoder.integer(mut enc: FrameEncoder, prop: i64, value: i64) {{
    enc.buf.push_u32_le(FRAME_OP_INTEGER)
    enc.buf.push_u32_le(24u32)
    enc.buf.push_u64_le(prop.to_u64())
    enc.buf.push_u64_le(value.to_u64())
}}

pub fn FrameEncoder.bool_attr(mut enc: FrameEncoder, prop: i64, value: bool) {{
    enc.buf.push_u32_le(FRAME_OP_BOOL)
    enc.buf.push_u32_le(24u32)
    enc.buf.push_u64_le(prop.to_u64())
    enc.buf.push_u64_le(if value {{ 1u64 }} else {{ 0u64 }})
}}

pub fn FrameEncoder.on(mut enc: FrameEncoder, event: i64, tag: i64, value_prop: i64) {{
    enc.buf.push_u32_le(FRAME_OP_ON)
    enc.buf.push_u32_le(32u32)
    enc.buf.push_u64_le(event.to_u64())
    enc.buf.push_u64_le(tag.to_u64())
    enc.buf.push_u64_le(value_prop.to_u64())
}}

pub fn FrameEncoder.bind(mut enc: FrameEncoder, prop: i64, slot: i64) {{
    enc.buf.push_u32_le(FRAME_OP_BIND)
    enc.buf.push_u32_le(24u32)
    enc.buf.push_u64_le(prop.to_u64())
    enc.buf.push_u64_le(slot.to_u64())
}}

pub fn FrameEncoder.encode_node(mut enc: FrameEncoder, node: VNode) {{
    if node.is_reuse {{
        enc.reuse(node.key_id, node.memo_version, node.memo_tag_base)
        return
    }}
    enc.open(node.type_id, node.key_id)
    if !node.key_text.is_empty() {{
        enc.key_text(node.key_text)
    }}
    if node.is_memo {{
        enc.memo(node.memo_version, node.memo_tag_base)
    }}
    for a in node.attrs {{
        match a {{
            .Text {{ prop, value }} => enc.text(prop, value)
            .Number {{ prop, value }} => enc.number(prop, value)
            .Integer {{ prop, value }} => enc.integer(prop, value)
            .Bool {{ prop, value }} => enc.bool_attr(prop, value)
            .On {{ event, tag, value_prop }} => enc.on(event, tag, value_prop)
            .Bind {{ prop, slot }} => enc.bind(prop, slot)
        }}
    }}
    for c in node.children {{
        enc.encode_node(c)
    }}
    enc.close()
}}

pub fn FrameEncoder.encode(node: VNode) -> std.bytes.Bytes {{
    let enc = FrameEncoder.new()
    enc.encode_node(node)
    move enc.buf
}}

pub fn FrameEncoder.commit(enc: FrameEncoder, root: u64) needs {{ FerroAbi }} fails {{ FerroError }} {{
    let view = enc.buf.view_of()
    ferroui.abi.check(FerroAbi.frame_commit_bytes(root, view, view.len().to_i64()))?
}}

/// Encodes `node` into an 8-byte aligned binary buffer and commits it in one C ABI call.
pub fn commit_vnode(root: u64, node: VNode) needs {{ FerroAbi }} fails {{ FerroError }} {{
    let enc = FrameEncoder.new()
    enc.encode_node(node)
    enc.commit(root)?
}}
"""


# ---- Shared-Memory Atomic Signals & Reactive Signal<T> (`signals.blood`) ---------------------


def emit_signals() -> str:
    return f"""{BLOOD_HEADER}
// Shared-memory atomic `FerroSignalTable` slots + equality-guarded reactive `Signal<T>` & `BatchScope`.

namespace ferroui

pub const SIGNAL_KIND_I64: i32 = 1i32
pub const SIGNAL_KIND_F64: i32 = 2i32
pub const SIGNAL_KIND_BOOL: i32 = 3i32
pub const SIGNAL_KIND_HANDLE: i32 = 4i32
pub const SIGNAL_KIND_STR: i32 = 5i32

/// Initializes and maps the shared-memory `FerroSignalTable` with `capacity` slots.
pub fn init_signals(capacity: i64) needs {{ FerroAbi }} fails {{ FerroError }} {{
    ferroui.abi.check(FerroAbi.signals_init(capacity))?
}}

/// Flushes all dirty shared-memory signal slots into bound FerroUI properties.
pub fn apply_signals() -> i64 needs {{ FerroAbi }} {{
    FerroAbi.signals_apply()
}}

/// A slot inside the mapped shared-memory `FerroSignalTable` (direct C11 acquire/release atomics).
@derive(Copy, Eq, Show)
pub struct SharedSlot {{
    pub slot: i64
    pub kind: i32
}}

pub fn SharedSlot.new_f64(initial: f64) -> SharedSlot needs {{ FerroAbi }} fails {{ FerroError }} {{
    let s = FerroAbi.signal_new(SIGNAL_KIND_F64)
    if s < 0i64 {{ fail FerroError {{ code: s.to_i32(), message: ferroui.abi.last_error_message() }} }}
    ferroui.abi.check(FerroAbi.signal_set_f64(s, initial))?
    SharedSlot {{ slot: s, kind: SIGNAL_KIND_F64 }}
}}

pub fn SharedSlot.new_i64(initial: i64) -> SharedSlot needs {{ FerroAbi }} fails {{ FerroError }} {{
    let s = FerroAbi.signal_new(SIGNAL_KIND_I64)
    if s < 0i64 {{ fail FerroError {{ code: s.to_i32(), message: ferroui.abi.last_error_message() }} }}
    ferroui.abi.check(FerroAbi.signal_set_i64(s, initial))?
    SharedSlot {{ slot: s, kind: SIGNAL_KIND_I64 }}
}}

pub fn SharedSlot.new_bool(initial: bool) -> SharedSlot needs {{ FerroAbi }} fails {{ FerroError }} {{
    let s = FerroAbi.signal_new(SIGNAL_KIND_BOOL)
    if s < 0i64 {{ fail FerroError {{ code: s.to_i32(), message: ferroui.abi.last_error_message() }} }}
    ferroui.abi.check(FerroAbi.signal_set_bool(s, initial))?
    SharedSlot {{ slot: s, kind: SIGNAL_KIND_BOOL }}
}}

pub fn SharedSlot.new_str(initial: str) -> SharedSlot needs {{ FerroAbi }} fails {{ FerroError }} {{
    let s = FerroAbi.signal_new(SIGNAL_KIND_STR)
    if s < 0i64 {{ fail FerroError {{ code: s.to_i32(), message: ferroui.abi.last_error_message() }} }}
    ferroui.abi.check(FerroAbi.signal_set_str(s, initial, initial.len().to_i64()))?
    SharedSlot {{ slot: s, kind: SIGNAL_KIND_STR }}
}}

pub fn SharedSlot.set_f64(s: SharedSlot, value: f64) needs {{ FerroAbi }} fails {{ FerroError }} {{
    ferroui.abi.check(FerroAbi.signal_set_f64(s.slot, value))?
}}

pub fn SharedSlot.get_f64(s: SharedSlot) -> f64 needs {{ FerroAbi }} {{
    FerroAbi.signal_get_f64(s.slot)
}}

pub fn SharedSlot.set_i64(s: SharedSlot, value: i64) needs {{ FerroAbi }} fails {{ FerroError }} {{
    ferroui.abi.check(FerroAbi.signal_set_i64(s.slot, value))?
}}

pub fn SharedSlot.get_i64(s: SharedSlot) -> i64 needs {{ FerroAbi }} {{
    FerroAbi.signal_get_i64(s.slot)
}}

pub fn SharedSlot.set_bool(s: SharedSlot, value: bool) needs {{ FerroAbi }} fails {{ FerroError }} {{
    ferroui.abi.check(FerroAbi.signal_set_bool(s.slot, value))?
}}

pub fn SharedSlot.get_bool(s: SharedSlot) -> bool needs {{ FerroAbi }} {{
    FerroAbi.signal_get_bool(s.slot)
}}

pub fn SharedSlot.set_str(s: SharedSlot, value: str) needs {{ FerroAbi }} fails {{ FerroError }} {{
    ferroui.abi.check(FerroAbi.signal_set_str(s.slot, value, value.len().to_i64()))?
}}

pub fn SharedSlot.get_str(s: SharedSlot) -> str needs {{ FerroAbi }} {{
    ferroui.abi.signal_get_cstr(s.slot)
}}

pub fn SharedSlot.version(s: SharedSlot) -> i64 needs {{ FerroAbi }} {{
    FerroAbi.signal_version(s.slot)
}}

pub fn SharedSlot.take_changed(s: SharedSlot) -> bool needs {{ FerroAbi }} {{
    FerroAbi.signal_take_changed(s.slot)
}}

pub fn SharedSlot.bind_to(s: SharedSlot, object: u64, property: i64) -> i64 needs {{ FerroAbi }} fails {{ FerroError }} {{
    let id = FerroAbi.signal_bind(s.slot, object, property)
    if id <= 0i64 {{ fail FerroError {{ code: id.to_i32(), message: ferroui.abi.last_error_message() }} }}
    id
}}

pub fn SharedSlot.watch(s: SharedSlot, object: u64, property: i64) -> i64 needs {{ FerroAbi }} fails {{ FerroError }} {{
    let id = FerroAbi.signal_watch(s.slot, object, property)
    if id <= 0i64 {{ fail FerroError {{ code: id.to_i32(), message: ferroui.abi.last_error_message() }} }}
    id
}}

pub fn SharedSlot.free(s: SharedSlot) needs {{ FerroAbi }} fails {{ FerroError }} {{
    ferroui.abi.check(FerroAbi.signal_free(s.slot))?
}}

/// Coalesces multiple reactive signal writes into a single flush notification.
@derive(Copy, Eq, Show)
pub struct BatchScope {{
    pub depth: u64 = 0u64
    pub dirty: bool = false
    pub flushes: u64 = 0u64
}}

pub fn BatchScope.new() -> BatchScope {{ BatchScope {{}} }}

pub fn BatchScope.begin(mut b: BatchScope) {{
    b.depth += 1u64
}}

pub fn BatchScope.mark_dirty(mut b: BatchScope) -> bool {{
    if b.depth > 0u64 {{
        b.dirty = true
        false
    }} else {{
        b.flushes += 1u64
        true
    }}
}}

pub fn BatchScope.end(mut b: BatchScope) -> bool {{
    if b.depth > 0u64 {{ b.depth -= 1u64 }}
    if b.depth == 0u64 && b.dirty {{
        b.dirty = false
        b.flushes += 1u64
        true
    }} else {{
        false
    }}
}}

/// Equality-guarded fine-grained reactive signal (`set_if_changed` short-circuits equal writes).
pub struct Signal<T: std.Eq> {{
    pub value: T
    pub version: u64 = 0u64
}}

pub fn Signal.new<T: std.Eq>(move initial: T) -> Signal<T> {{
    Signal {{ value: move initial, version: 0u64 }}
}}

pub fn Signal.set_if_changed<T: std.Eq>(mut s: Signal<T>, move next: T) -> bool {{
    if s.value == next {{
        false
    }} else {{
        s.value = move next
        s.version += 1u64
        true
    }}
}}

pub fn Signal.set_batched<T: std.Eq>(mut s: Signal<T>, move next: T, mut batch: BatchScope) -> bool {{
    if s.set_if_changed(move next) {{
        batch.mark_dirty()
    }} else {{
        false
    }}
}}
"""


# ---- Custom Controls & Drawing Context (`controls.blood`) ------------------------------------


def emit_controls(has_drawing: bool) -> str:
    draw_block = ""
    if has_drawing:
        draw_block = """
/// Safe vector drawing wrapper over a FerroUI `render` callback drawing context ID.
@derive(Copy, Eq, Show)
pub struct DrawContext {
    pub id: i64
}

pub fn DrawContext.from_raw(id: i64) -> DrawContext { DrawContext { id } }

pub fn DrawContext.fill_rect(dc: DrawContext, x: f64, y: f64, w: f64, h: f64, argb: i64) needs { FerroAbi } fails { FerroError } {
    let brush = FerroAbi.draw_brush(argb)
    ferroui.abi.check(FerroAbi.draw_rect(dc.id, x, y, w, h, 0.0, 0.0, brush, 0i64))?
}

pub fn DrawContext.fill_rounded_rect(dc: DrawContext, x: f64, y: f64, w: f64, h: f64, radius: f64, argb: i64) needs { FerroAbi } fails { FerroError } {
    let brush = FerroAbi.draw_brush(argb)
    ferroui.abi.check(FerroAbi.draw_rect(dc.id, x, y, w, h, radius, radius, brush, 0i64))?
}

pub fn DrawContext.stroke_rect(dc: DrawContext, x: f64, y: f64, w: f64, h: f64, argb: i64, thickness: f64) needs { FerroAbi } fails { FerroError } {
    let pen = FerroAbi.draw_pen(argb, thickness)
    ferroui.abi.check(FerroAbi.draw_rect(dc.id, x, y, w, h, 0.0, 0.0, 0i64, pen))?
}

pub fn DrawContext.fill_ellipse(dc: DrawContext, x: f64, y: f64, w: f64, h: f64, argb: i64) needs { FerroAbi } fails { FerroError } {
    let brush = FerroAbi.draw_brush(argb)
    ferroui.abi.check(FerroAbi.draw_ellipse(dc.id, x, y, w, h, brush, 0i64))?
}

pub fn DrawContext.stroke_ellipse(dc: DrawContext, x: f64, y: f64, w: f64, h: f64, argb: i64, thickness: f64) needs { FerroAbi } fails { FerroError } {
    let pen = FerroAbi.draw_pen(argb, thickness)
    ferroui.abi.check(FerroAbi.draw_ellipse(dc.id, x, y, w, h, 0i64, pen))?
}

pub fn DrawContext.line(dc: DrawContext, x1: f64, y1: f64, x2: f64, y2: f64, argb: i64, thickness: f64) needs { FerroAbi } fails { FerroError } {
    let pen = FerroAbi.draw_pen(argb, thickness)
    ferroui.abi.check(FerroAbi.draw_line(dc.id, x1, y1, x2, y2, pen))?
}

pub fn DrawContext.text(dc: DrawContext, text: str, x: f64, y: f64, size: f64, argb: i64) needs { FerroAbi } fails { FerroError } {
    let brush = FerroAbi.draw_brush(argb)
    ferroui.abi.check(FerroAbi.draw_text(dc.id, text, text.len().to_i64(), x, y, size, brush))?
}

pub fn DrawContext.push_clip(dc: DrawContext, x: f64, y: f64, w: f64, h: f64) needs { FerroAbi } fails { FerroError } {
    ferroui.abi.check(FerroAbi.draw_push_clip(dc.id, x, y, w, h))?
}

pub fn DrawContext.pop(dc: DrawContext) needs { FerroAbi } fails { FerroError } {
    ferroui.abi.check(FerroAbi.draw_pop(dc.id))?
}
"""
    return f"""{BLOOD_HEADER}
// Custom controls authored in Blood (`ferro_class_*`) and vector `DrawContext`.

namespace ferroui

pub const CONTROL_BASE_CONTROL: i32 = 1i32
pub const CONTROL_BASE_PANEL: i32 = 2i32
pub const CONTROL_BASE_DECORATOR: i32 = 3i32
pub const CONTROL_BASE_CONTENT: i32 = 4i32

/// Registers a new custom FerroUI control class and returns its positive type ID.
pub fn register_custom_class(name: str, base_kind: i32) -> i64 needs {{ FerroAbi }} fails {{ FerroError }} {{
    let id = FerroAbi.class_register(name, name.len().to_i64(), base_kind)
    if id <= 0i64 {{ fail FerroError {{ code: id.to_i32(), message: ferroui.abi.last_error_message() }} }}
    id
}}

/// Registers a custom styled property on a custom control class and returns its positive property ID.
pub fn register_custom_property(class_id: i64, name: str, kind: i32, default_f64: f64, default_text: str, flags: i64) -> i64 needs {{ FerroAbi }} fails {{ FerroError }} {{
    let id = FerroAbi.property_register(class_id, name, name.len().to_i64(), kind, default_f64, default_text, default_text.len().to_i64(), flags)
    if id <= 0i64 {{ fail FerroError {{ code: id.to_i32(), message: ferroui.abi.last_error_message() }} }}
    id
}}
{draw_block}"""


# ---- Verified Domain Models (`verified.blood`) -----------------------------------------------


def emit_verified() -> str:
    return f"""{BLOOD_HEADER}
// Contract-verified domain models for FerroUI Blood applications (`requires`/`ensures`).

namespace ferroui

/// 8-byte alignment helper with Blood postcondition contract.
pub fn pad8(n: u64) -> u64 ensures {{ r => r >= n && r % 8u64 == 0u64 }} {{
    ((n + 7u64) / 8u64) * 8u64
}}

/// Shared-memory `FerroSignalTable` 64-bit bitset word index (`slot / 64`).
pub fn signal_bit_word(slot: u64) -> u64 {{
    slot / 64u64
}}

/// Shared-memory `FerroSignalTable` 64-bit bit position (`slot % 64 < 64`).
pub fn signal_bit_pos(slot: u64) -> u64 ensures {{ r => r < 64u64 }} {{
    slot % 64u64
}}

/// Verified Undo/Redo history stack preserving exact inverse algebra:
/// `undo(push(h, x)).current == h.current` and `redo(undo(push(h, x))) == push(h, x)`.
pub struct History<T> {{
    pub current: T
    pub past: Vec<T> = []
    pub future: Vec<T> = []
}}

pub fn History.new<T>(move initial: T) -> History<T> {{
    History {{ current: move initial, past: [], future: [] }}
}}

pub fn History.can_undo<T>(h: History<T>) -> bool {{ h.past.len() > 0u64 }}
pub fn History.can_redo<T>(h: History<T>) -> bool {{ h.future.len() > 0u64 }}

pub fn History.push<T: std.Storable>(mut h: History<T>, move next: T) {{
    let prev = std.mem.replace(mut h.current, move next)
    h.past.push(move prev)
    h.future.clear()
}}

pub fn History.undo<T: std.Storable>(mut h: History<T>) -> bool {{
    let prev = try {{ h.past.pop()? }} catch {{ std.NotFound {{ .. }} => return false }}
    let cur = std.mem.replace(mut h.current, move prev)
    h.future.push(move cur)
    true
}}

pub fn History.redo<T: std.Storable>(mut h: History<T>) -> bool {{
    let next = try {{ h.future.pop()? }} catch {{ std.NotFound {{ .. }} => return false }}
    let cur = std.mem.replace(mut h.current, move next)
    h.past.push(move cur)
    true
}}

/// Contract-verified bounded timer enforcing `elapsed_ms <= duration_ms` on every transition.
@derive(Copy, Eq, Show)
pub struct BoundedTimer {{
    pub elapsed_ms: u64
    pub duration_ms: u64
}}

pub fn BoundedTimer.create(duration_ms: u64) -> BoundedTimer
    ensures {{ t => t.elapsed_ms == 0u64 && t.elapsed_ms <= t.duration_ms }}
{{
    BoundedTimer {{ elapsed_ms: 0u64, duration_ms }}
}}

pub fn BoundedTimer.tick(t: BoundedTimer, delta_ms: u64) -> BoundedTimer
    requires t.elapsed_ms <= t.duration_ms
    ensures {{ r => r.elapsed_ms >= t.elapsed_ms && r.elapsed_ms <= r.duration_ms }}
{{
    let rem = t.duration_ms - t.elapsed_ms
    let added = if delta_ms > rem {{ rem }} else {{ delta_ms }}
    BoundedTimer {{ elapsed_ms: t.elapsed_ms + added, duration_ms: t.duration_ms }}
}}

pub fn BoundedTimer.set_duration(t: BoundedTimer, new_duration_ms: u64) -> BoundedTimer
    requires t.elapsed_ms <= t.duration_ms
    ensures {{ r => r.duration_ms == new_duration_ms && r.elapsed_ms <= r.duration_ms }}
{{
    let clamped = if t.elapsed_ms > new_duration_ms {{ new_duration_ms }} else {{ t.elapsed_ms }}
    BoundedTimer {{ elapsed_ms: clamped, duration_ms: new_duration_ms }}
}}

pub fn BoundedTimer.reset(t: BoundedTimer) -> BoundedTimer
    ensures {{ r => r.elapsed_ms == 0u64 && r.duration_ms == t.duration_ms && r.elapsed_ms <= r.duration_ms }}
{{
    BoundedTimer {{ elapsed_ms: 0u64, duration_ms: t.duration_ms }}
}}

pub fn BoundedTimer.ratio(t: BoundedTimer) -> f64 requires t.elapsed_ms <= t.duration_ms {{
    if t.duration_ms == 0u64 {{ 1.0 }} else {{ t.elapsed_ms.to_f64() / t.duration_ms.to_f64() }}
}}
"""


# ---- Typed Zero-Cost Handles & Compile-Time Trait Hierarchy (`handles.blood`) ----------------


def collect_properties(model: dict, selection: Selection, classes: list[dict], by_name: dict[str, dict]):
    """Collect deduplicated, ranked property descriptors for the current selection."""
    in_selection = {cls["name"] for cls in classes}
    chains = {cls["name"]: {c["name"] for c in chain_of(cls, by_name)} for cls in classes}

    def reach(declarations):
        owners = {d["owner"] for d in declarations}
        return sum(1 for ch in chains.values() if ch & owners)

    used_enums: set[str] = set()
    props_out: list[dict] = []
    seen_names: set[str] = set()
    suffixes = {
        "float": "_num",
        "int": "_int",
        "bool": "_bool",
        "string": "_str",
        "object": "_obj",
    }

    for prop in model["properties"]:
        if not selection.prop(prop):
            continue
        groups: dict[tuple[str, ...], list[dict]] = {}
        for decl in prop["declarations"]:
            if decl["owner"] in in_selection and kinds_of(decl):
                groups.setdefault(tuple(kinds_of(decl)), []).append(decl)
        ranked = sorted(groups.items(), key=lambda item: (-reach(item[1]), "string" in item[0]))
        for rank, (kinds, same) in enumerate(ranked):
            scalar = [k for k in kinds if k != "object"]
            kind = scalar[0] if scalar else "object"
            if kind.startswith("enum:"):
                used_enums.add(kind[5:])
            base = snake(prop["words"])
            if rank:
                if kind.startswith("enum:"):
                    base += "_" + snake_of(kind[5:])
                else:
                    base += suffixes.get(kind, "_enum")
            ident = safe_method(base)
            if ident in seen_names:
                continue
            seen_names.add(ident)
            first = same[0]
            owners = [d["owner"] for d in same if d["owner"] in by_name]
            attached = first["kind"] == "attached"
            read_only = all(d["read_only"] for d in same)
            props_out.append({
                "id": int(prop["id"]),
                "name": prop["name"],
                "words": prop["words"],
                "ident": ident,
                "kind": kind,
                "owners": owners,
                "attached": attached,
                "read_only": read_only,
            })
    return props_out, used_enums


def _emit_prop_setter_body(raw_expr: str, pid: int, cat: str) -> str:
    if cat == "number":
        return f"ferroui.abi.check(FerroAbi.set_f64({raw_expr}, {pid}i64, value))?"
    if cat == "integer":
        return f"ferroui.abi.check(FerroAbi.set_i64({raw_expr}, {pid}i64, value))?"
    if cat == "bool":
        return f"ferroui.abi.check(FerroAbi.set_bool({raw_expr}, {pid}i64, value))?"
    if cat == "enum":
        return f"ferroui.abi.check(FerroAbi.set_i64({raw_expr}, {pid}i64, value.to_i64()))?"
    if cat == "object":
        return f"ferroui.abi.check(FerroAbi.set_handle({raw_expr}, {pid}i64, value))?"
    return f"ferroui.abi.check(FerroAbi.set_str({raw_expr}, {pid}i64, value, value.len().to_i64()))?"


def _emit_prop_getter_sig_body(raw_expr: str, pid: int, b_ty: str, cat: str) -> tuple[str, str]:
    if cat == "number":
        return "f64", f"FerroAbi.get_f64_or({raw_expr}, {pid}i64, 0.0)"
    if cat == "integer":
        return "i64", f"FerroAbi.get_i64_or({raw_expr}, {pid}i64, 0i64)"
    if cat == "bool":
        return "bool", f"FerroAbi.get_bool_or({raw_expr}, {pid}i64, false)"
    if cat == "enum":
        return f"Option<{b_ty}>", f"{b_ty}.from_i64(FerroAbi.get_i64_or({raw_expr}, {pid}i64, 0i64))"
    if cat == "object":
        return "u64", f"let out = 0u64; let _ = FerroAbi.get_handle({raw_expr}, {pid}i64, mut out); out"
    return "str", f"ferroui.abi.get_str({raw_expr}, {pid}i64)"


def emit_handles(
    model: dict,
    topo_classes: list[dict],
    by_name: dict[str, dict],
    props: list[dict],
    events: list[dict],
    has_controls: bool,
    has_markup: bool,
) -> str:
    classes = topo_classes
    props_by_owner: dict[str, list[dict]] = {}
    attached_by_owner: dict[str, list[dict]] = {}
    for p in props:
        if p["attached"]:
            owner = p["name"].split(".", 1)[0]
            attached_by_owner.setdefault(owner, []).append(p)
        else:
            for owner in p["owners"]:
                props_by_owner.setdefault(owner, []).append(p)

    events_by_owner: dict[str, list[dict]] = {}
    in_selection = {c["name"] for c in classes}
    for ev in events:
        ev_ident = safe_method(snake(ev["words"]))
        ev_owners = sorted({d["owner"] for d in ev["declarations"] if d["owner"] in in_selection})
        ev_raisable = any(d.get("raisable", False) for d in ev["declarations"])
        for owner in ev_owners:
            events_by_owner.setdefault(owner, []).append({
                "id": int(ev["id"]),
                "name": ev["name"],
                "ident": ev_ident,
                "raisable": ev_raisable,
            })

    prop_id_by_name = {p["name"]: int(p["id"]) for p in model["properties"]}
    grid_row_id = prop_id_by_name.get("Grid.Row")
    grid_col_id = prop_id_by_name.get("Grid.Column")
    canvas_left_id = prop_id_by_name.get("Canvas.Left")
    canvas_top_id = prop_id_by_name.get("Canvas.Top")

    # Determine which classes act as bases or declare properties/events (need pure marker traits).
    is_base_of_some: set[str] = set()
    for c in classes:
        b = c.get("base")
        if b and b in by_name:
            is_base_of_some.add(b)
    has_trait: set[str] = {
        c["name"] for c in classes
        if c["name"] in is_base_of_some
        or c["name"] in props_by_owner
        or c["name"] in events_by_owner
    }

    lines = [
        BLOOD_HEADER,
        "// Zero-cost `@repr(transparent)` typed handles with pure compile-time marker traits",
        "// (`IsObject`, `Is<Class>`), direct typed methods, and trait-bounded hierarchy helpers.",
        "",
        "namespace ferroui",
        "",
        "/// Base FerroUI object handle wrapper (`u64`). `0` is null.",
        "@repr(transparent)",
        "@derive(Copy, Eq, Show)",
        "pub struct FerroObject {",
        "    priv raw_val: u64",
        "}",
        "",
        "pub fn FerroObject.from_raw(raw: u64) -> FerroObject { FerroObject { raw_val: raw } }",
        "pub fn FerroObject.null() -> FerroObject { FerroObject { raw_val: 0u64 } }",
        "pub fn FerroObject.retain(h: FerroObject) needs { FerroAbi } fails { FerroError } { ferroui.abi.check(FerroAbi.retain(h.raw_val))? }",
        "pub fn FerroObject.release(h: FerroObject) needs { FerroAbi } fails { FerroError } { ferroui.abi.check(FerroAbi.release(h.raw_val))? }",
        "pub fn FerroObject.add_child(h: FerroObject, child_raw: u64) needs { FerroAbi } fails { FerroError } { ferroui.abi.check(FerroAbi.add_child(h.raw_val, child_raw))? }",
        "pub fn FerroObject.remove_child(h: FerroObject, child_raw: u64) needs { FerroAbi } fails { FerroError } { ferroui.abi.check(FerroAbi.remove_child(h.raw_val, child_raw))? }",
        "pub fn FerroObject.clear(h: FerroObject, property: i64) needs { FerroAbi } fails { FerroError } { ferroui.abi.check(FerroAbi.clear(h.raw_val, property))? }",
        "pub fn FerroObject.show(h: FerroObject) needs { FerroAbi } fails { FerroError } { ferroui.abi.check(FerroAbi.show(h.raw_val))? }",
        "pub fn FerroObject.close(h: FerroObject) needs { FerroAbi } fails { FerroError } { ferroui.abi.check(FerroAbi.close(h.raw_val))? }",
        "pub fn FerroObject.focus(h: FerroObject) needs { FerroAbi } fails { FerroError } { ferroui.abi.check(FerroAbi.focus(h.raw_val))? }",
        "",
        "/// Pure marker trait implemented by every FerroUI object handle wrapper.",
        "pub trait IsObject {",
        "    fn raw(h: Self) -> u64",
        "    fn is_null(h: Self) -> bool { h.raw() == 0u64 }",
        "    fn to_object(h: Self) -> FerroObject { FerroObject { raw_val: h.raw() } }",
        "}",
        "",
        "impl IsObject for FerroObject { fn raw(h: FerroObject) -> u64 { h.raw_val } }",
        "",
        "/// Generic object-level operations checked via the pure `IsObject` marker trait.",
        "pub fn retain_obj<T: IsObject>(h: T) needs { FerroAbi } fails { FerroError } { ferroui.abi.check(FerroAbi.retain(h.raw()))? }",
        "pub fn release_obj<T: IsObject>(h: T) needs { FerroAbi } fails { FerroError } { ferroui.abi.check(FerroAbi.release(h.raw()))? }",
        "pub fn add_child_obj<P: IsObject, C: IsObject>(parent: P, child: C) needs { FerroAbi } fails { FerroError } { ferroui.abi.check(FerroAbi.add_child(parent.raw(), child.raw()))? }",
        "pub fn remove_child_obj<P: IsObject, C: IsObject>(parent: P, child: C) needs { FerroAbi } fails { FerroError } { ferroui.abi.check(FerroAbi.remove_child(parent.raw(), child.raw()))? }",
        "pub fn clear_prop<T: IsObject>(h: T, property: i64) needs { FerroAbi } fails { FerroError } { ferroui.abi.check(FerroAbi.clear(h.raw(), property))? }",
        "pub fn show_window<T: IsObject>(h: T) needs { FerroAbi } fails { FerroError } { ferroui.abi.check(FerroAbi.show(h.raw()))? }",
        "pub fn close_window<T: IsObject>(h: T) needs { FerroAbi } fails { FerroError } { ferroui.abi.check(FerroAbi.close(h.raw()))? }",
        "pub fn focus_obj<T: IsObject>(h: T) needs { FerroAbi } fails { FerroError } { ferroui.abi.check(FerroAbi.focus(h.raw()))? }",
    ]
    if has_controls:
        lines.append("pub fn raise_event<T: IsObject>(h: T, event: i64) needs { FerroAbi } fails { FerroError } { ferroui.abi.check(FerroAbi.raise(h.raw(), event))? }")
    if has_markup:
        lines.extend([
            "pub fn find_named<T: IsObject>(h: T, name: str) -> FerroObject needs { FerroAbi } fails { FerroError } {",
            "    let found = FerroAbi.markup_find(h.raw(), name, name.len().to_i64())",
            "    if found == 0u64 { fail FerroError { code: STATUS_ERROR, message: ferroui.abi.last_error_message() } }",
            "    FerroObject { raw_val: found }",
            "}",
            "pub fn FerroObject.find(h: FerroObject, name: str) -> FerroObject needs { FerroAbi } fails { FerroError } { find_named(h, name)? }",
        ])
    if grid_row_id is not None:
        lines.append(f"pub fn set_grid_row<T: IsObject>(h: T, value: i64) needs {{ FerroAbi }} fails {{ FerroError }} {{ ferroui.abi.check(FerroAbi.set_i64(h.raw(), {grid_row_id}i64, value))? }}")
        lines.append(f"pub fn get_grid_row<T: IsObject>(h: T) -> i64 needs {{ FerroAbi }} {{ FerroAbi.get_i64_or(h.raw(), {grid_row_id}i64, 0i64) }}")
    if grid_col_id is not None:
        lines.append(f"pub fn set_grid_column<T: IsObject>(h: T, value: i64) needs {{ FerroAbi }} fails {{ FerroError }} {{ ferroui.abi.check(FerroAbi.set_i64(h.raw(), {grid_col_id}i64, value))? }}")
        lines.append(f"pub fn get_grid_column<T: IsObject>(h: T) -> i64 needs {{ FerroAbi }} {{ FerroAbi.get_i64_or(h.raw(), {grid_col_id}i64, 0i64) }}")
    if canvas_left_id is not None:
        lines.append(f"pub fn set_canvas_left<T: IsObject>(h: T, value: f64) needs {{ FerroAbi }} fails {{ FerroError }} {{ ferroui.abi.check(FerroAbi.set_f64(h.raw(), {canvas_left_id}i64, value))? }}")
        lines.append(f"pub fn get_canvas_left<T: IsObject>(h: T) -> f64 needs {{ FerroAbi }} {{ FerroAbi.get_f64_or(h.raw(), {canvas_left_id}i64, 0.0) }}")
    if canvas_top_id is not None:
        lines.append(f"pub fn set_canvas_top<T: IsObject>(h: T, value: f64) needs {{ FerroAbi }} fails {{ FerroError }} {{ ferroui.abi.check(FerroAbi.set_f64(h.raw(), {canvas_top_id}i64, value))? }}")
        lines.append(f"pub fn get_canvas_top<T: IsObject>(h: T) -> f64 needs {{ FerroAbi }} {{ FerroAbi.get_f64_or(h.raw(), {canvas_top_id}i64, 0.0) }}")
    lines.append("")

    # Emit pure marker traits `Is<Class>`
    for cls in topo_classes:
        cname = cls["name"]
        if cname not in has_trait:
            continue
        raw_fn = f"raw_{snake_of(cname)}"
        lines.append(f"pub trait Is{cname} {{ fn {raw_fn}(h: Self) -> u64 }}")
    lines.append("")

    # Emit handle structs, pure trait impls, zero-cost upcasts, direct object ops, and own property/event methods
    for cls in topo_classes:
        cname = cls["name"]
        cid = int(cls["id"])
        lines.append("@repr(transparent)")
        lines.append("@derive(Copy, Eq, Show)")
        lines.append(f"pub struct {cname} {{ priv raw_val: u64 }}")
        lines.append(f"pub fn {cname}.from_raw(raw: u64) -> {cname} {{ {cname} {{ raw_val: raw }} }}")
        if cls.get("creatable"):
            lines.append(f"pub fn {cname}.create() -> {cname} needs {{ FerroAbi }} fails {{ FerroError }} {{")
            lines.append(f"    let h = FerroAbi.create({cid}i64)")
            lines.append(f"    if h == 0u64 {{ fail FerroError {{ code: STATUS_ERROR, message: ferroui.abi.last_error_message() }} }}")
            lines.append(f"    {cname} {{ raw_val: h }}")
            lines.append("}")

        # Pure marker trait impls across entire ancestor chain
        lines.append(f"impl IsObject for {cname} {{ fn raw(h: {cname}) -> u64 {{ h.raw_val }} }}")
        for anc in chain_of(cls, by_name):
            aname = anc["name"]
            if aname in has_trait:
                araw = f"raw_{snake_of(aname)}"
                lines.append(f"impl Is{aname} for {cname} {{ fn {araw}(h: {cname}) -> u64 {{ h.raw_val }} }}")

        # Direct object lifecycle methods
        lines.append(f"pub fn {cname}.retain(h: {cname}) needs {{ FerroAbi }} fails {{ FerroError }} {{ ferroui.abi.check(FerroAbi.retain(h.raw_val))? }}")
        lines.append(f"pub fn {cname}.release(h: {cname}) needs {{ FerroAbi }} fails {{ FerroError }} {{ ferroui.abi.check(FerroAbi.release(h.raw_val))? }}")
        lines.append(f"pub fn {cname}.add_child(h: {cname}, child_raw: u64) needs {{ FerroAbi }} fails {{ FerroError }} {{ ferroui.abi.check(FerroAbi.add_child(h.raw_val, child_raw))? }}")
        lines.append(f"pub fn {cname}.remove_child(h: {cname}, child_raw: u64) needs {{ FerroAbi }} fails {{ FerroError }} {{ ferroui.abi.check(FerroAbi.remove_child(h.raw_val, child_raw))? }}")
        lines.append(f"pub fn {cname}.clear(h: {cname}, property: i64) needs {{ FerroAbi }} fails {{ FerroError }} {{ ferroui.abi.check(FerroAbi.clear(h.raw_val, property))? }}")
        lines.append(f"pub fn {cname}.show(h: {cname}) needs {{ FerroAbi }} fails {{ FerroError }} {{ ferroui.abi.check(FerroAbi.show(h.raw_val))? }}")
        lines.append(f"pub fn {cname}.close(h: {cname}) needs {{ FerroAbi }} fails {{ FerroError }} {{ ferroui.abi.check(FerroAbi.close(h.raw_val))? }}")
        lines.append(f"pub fn {cname}.focus(h: {cname}) needs {{ FerroAbi }} fails {{ FerroError }} {{ ferroui.abi.check(FerroAbi.focus(h.raw_val))? }}")
        if has_controls:
            lines.append(f"pub fn {cname}.raise(h: {cname}, event: i64) needs {{ FerroAbi }} fails {{ FerroError }} {{ ferroui.abi.check(FerroAbi.raise(h.raw_val, event))? }}")
        if has_markup:
            lines.append(f"pub fn {cname}.find(h: {cname}, name: str) -> FerroObject needs {{ FerroAbi }} fails {{ FerroError }} {{ find_named(h, name)? }}")

        # Typed zero-cost upcasts to key ancestors & direct base
        ancestors = chain_of(cls, by_name)[1:]
        anc_names = {a["name"] for a in ancestors}
        for key_base, fn_name in (
            ("Control", "as_control"),
            ("Layoutable", "as_layoutable"),
            ("Visual", "as_visual"),
            ("StyledElement", "as_styled_element"),
            ("ContentControl", "as_content_control"),
            ("Panel", "as_panel"),
        ):
            if key_base in anc_names:
                lines.append(f"pub fn {cname}.{fn_name}(h: {cname}) -> {key_base} {{ {key_base} {{ raw_val: h.raw_val }} }}")
        base_name = cls.get("base")
        if base_name and base_name in by_name:
            lines.append(f"pub fn {cname}.as_base(h: {cname}) -> {base_name} {{ {base_name} {{ raw_val: h.raw_val }} }}")

        # Own declared properties & events directly on `cname`
        seen_here: set[str] = set(OBJECT_RESERVED)
        for p in props_by_owner.get(cname, []):
            pid = p["id"]
            b_ty, cat = blood_kind_info(p["kind"])
            set_n = safe_method(f"set_{p['ident']}", OBJECT_RESERVED)
            get_n = safe_method(f"get_{p['ident']}", OBJECT_RESERVED)
            if not p["read_only"] and set_n not in seen_here:
                seen_here.add(set_n)
                body = _emit_prop_setter_body("h.raw_val", pid, cat)
                lines.append(f"pub fn {cname}.{set_n}(h: {cname}, value: {b_ty}) needs {{ FerroAbi }} fails {{ FerroError }} {{ {body} }}")
            if get_n not in seen_here:
                seen_here.add(get_n)
                ret_ty, body = _emit_prop_getter_sig_body("h.raw_val", pid, b_ty, cat)
                lines.append(f"pub fn {cname}.{get_n}(h: {cname}) -> {ret_ty} needs {{ FerroAbi }} {{ {body} }}")

        for ev in events_by_owner.get(cname, []):
            eid = ev["id"]
            on_n = safe_method(f"on_{ev['ident']}", OBJECT_RESERVED)
            on_q = safe_method(f"on_{ev['ident']}_queued", OBJECT_RESERVED)
            raise_n = safe_method(f"raise_{ev['ident']}", OBJECT_RESERVED)
            if on_n not in seen_here:
                seen_here.add(on_n)
                lines.append(
                    f"pub fn {cname}.{on_n}(h: {cname}, cb: Option<std.ffi.CFn<fn(i64, u64, i64) -> i64>>, token: i64) -> i64 needs {{ FerroAbi }} fails {{ FerroError }} {{\n"
                    f"    let sub = FerroAbi.subscribe(h.raw_val, {eid}i64, cb, token)\n"
                    f"    if sub <= 0i64 {{ fail FerroError {{ code: sub.to_i32(), message: ferroui.abi.last_error_message() }} }}\n"
                    f"    sub\n"
                    f"}}"
                )
            if on_q not in seen_here:
                seen_here.add(on_q)
                lines.append(
                    f"pub fn {cname}.{on_q}(h: {cname}, token: i64) -> i64 needs {{ FerroAbi }} fails {{ FerroError }} {{\n"
                    f"    let sub = FerroAbi.subscribe_queued(h.raw_val, {eid}i64, token)\n"
                    f"    if sub <= 0i64 {{ fail FerroError {{ code: sub.to_i32(), message: ferroui.abi.last_error_message() }} }}\n"
                    f"    sub\n"
                    f"}}"
                )
            if has_controls and ev["raisable"] and raise_n not in seen_here:
                seen_here.add(raise_n)
                lines.append(f"pub fn {cname}.{raise_n}(h: {cname}) needs {{ FerroAbi }} fails {{ FerroError }} {{ ferroui.abi.check(FerroAbi.raise(h.raw_val, {eid}i64))? }}")

        # Attached property static helpers on owner class
        for ap in attached_by_owner.get(cname, []):
            short = snake_of(ap["name"].split(".", 1)[1])
            b_ty, cat = blood_kind_info(ap["kind"])
            pid = ap["id"]
            setter_n = safe_method(f"set_{short}", OBJECT_RESERVED)
            getter_n = safe_method(f"get_{short}", OBJECT_RESERVED)
            if not ap["read_only"] and setter_n not in seen_here:
                seen_here.add(setter_n)
                body = _emit_prop_setter_body("target", pid, cat)
                lines.append(f"pub fn {cname}.{setter_n}(target: u64, value: {b_ty}) needs {{ FerroAbi }} fails {{ FerroError }} {{ {body} }}")
            if getter_n not in seen_here:
                seen_here.add(getter_n)
                ret_ty, body = _emit_prop_getter_sig_body("target", pid, b_ty, cat)
                lines.append(f"pub fn {cname}.{getter_n}(target: u64) -> {ret_ty} needs {{ FerroAbi }} {{ {body} }}")
        lines.append("")

    # Emit compile-time hierarchy-checked generic functions for single-owner properties & events!
    # Example: `ferroui.set_width(btn, 120.0)?` works for any `T: IsLayoutable`, while
    # `ferroui.set_spacing(btn, 8.0)` is rejected at compile time because `Button` is not `IsStackPanel`!
    emitted_generics: set[str] = {
        "retain_obj", "release_obj", "add_child_obj", "remove_child_obj", "clear_prop",
        "show_window", "close_window", "focus_obj", "raise_event", "find_named",
        "set_grid_row", "get_grid_row", "set_grid_column", "get_grid_column",
        "set_canvas_left", "get_canvas_left", "set_canvas_top", "get_canvas_top",
        "init_signals", "apply_signals", "commit_vnode", "frame_pad8", "pad8",
        "signal_bit_word", "signal_bit_pos", "register_custom_class", "register_custom_property",
    }
    lines.append("// Compile-time hierarchy-checked generic property & event functions (`T: Is<Owner>`).")
    primary_ui_owners = (
        "Visual", "Layoutable", "InputElement", "StyledElement", "Control",
        "TemplatedControl", "ContentControl", "Panel", "ItemsControl",
        "SelectingItemsControl", "ToggleButton", "RangeBase", "Button",
        "TextBox", "Shape", "TextBlock",
    )
    for p in props:
        if p["attached"]:
            continue
        owners_list = p["owners"]
        if len(owners_list) == 1:
            owner = owners_list[0]
        elif len(owners_list) > 1:
            owner = next((cand for cand in primary_ui_owners if cand in owners_list and cand in has_trait), "")
            if not owner:
                continue
        else:
            continue
        if owner not in has_trait:
            continue
        raw_fn = f"raw_{snake_of(owner)}"
        pid = p["id"]
        b_ty, cat = blood_kind_info(p["kind"])
        set_fn = safe_method(f"set_{p['ident']}", emitted_generics)
        get_fn = safe_method(f"get_{p['ident']}", emitted_generics)
        if not p["read_only"] and set_fn not in emitted_generics:
            emitted_generics.add(set_fn)
            body = _emit_prop_setter_body(f"h.{raw_fn}()", pid, cat)
            lines.append(f"pub fn {set_fn}<T: Is{owner}>(h: T, value: {b_ty}) needs {{ FerroAbi }} fails {{ FerroError }} {{ {body} }}")
        if get_fn not in emitted_generics:
            emitted_generics.add(get_fn)
            ret_ty, body = _emit_prop_getter_sig_body(f"h.{raw_fn}()", pid, b_ty, cat)
            lines.append(f"pub fn {get_fn}<T: Is{owner}>(h: T) -> {ret_ty} needs {{ FerroAbi }} {{ {body} }}")

    for ev in events:
        ev_owners = sorted({d["owner"] for d in ev["declarations"] if d["owner"] in in_selection})
        if len(ev_owners) != 1:
            continue
        owner = ev_owners[0]
        if owner not in has_trait:
            continue
        raw_fn = f"raw_{snake_of(owner)}"
        eid = int(ev["id"])
        ev_ident = safe_method(snake(ev["words"]))
        on_fn = safe_method(f"on_{ev_ident}", emitted_generics)
        if on_fn not in emitted_generics:
            emitted_generics.add(on_fn)
            lines.append(
                f"pub fn {on_fn}<T: Is{owner}>(h: T, cb: Option<std.ffi.CFn<fn(i64, u64, i64) -> i64>>, token: i64) -> i64 needs {{ FerroAbi }} fails {{ FerroError }} {{\n"
                f"    let sub = FerroAbi.subscribe(h.{raw_fn}(), {eid}i64, cb, token)\n"
                f"    if sub <= 0i64 {{ fail FerroError {{ code: sub.to_i32(), message: ferroui.abi.last_error_message() }} }}\n"
                f"    sub\n"
                f"}}"
            )
    lines.append("")

    return "\n".join(lines)


# ---- Fluent Declarative `VNode` Builders (`builders.blood`) ----------------------------------


def emit_builders(classes: list[dict], props: list[dict], events: list[dict], prop_id_by_name: dict[str, int]) -> str:
    lines = [
        BLOOD_HEADER,
        "// Fluent zero-copy move-chaining declarative `VNode` constructors and attribute builders.",
        "",
        "namespace ferroui",
        "",
    ]

    used_vnode_methods: set[str] = set(VNODE_RESERVED)

    # Constructors for every creatable class: `VNode.stack_panel()`, `VNode.button()`, ...
    for cls in classes:
        if not cls.get("creatable"):
            continue
        mname = safe_method(snake(cls["words"]), used_vnode_methods)
        if mname in used_vnode_methods:
            continue
        used_vnode_methods.add(mname)
        lines.append(f"pub fn VNode.{mname}() -> VNode {{ VNode.element({int(cls['id'])}i64) }}")

    lines.append("")

    # Property builders on `VNode`
    for p in props:
        if p["read_only"]:
            continue
        b_ty, cat = blood_kind_info(p["kind"])
        if cat == "object":
            continue
        mname = safe_method(p["ident"], used_vnode_methods)
        if mname in used_vnode_methods:
            continue
        used_vnode_methods.add(mname)
        pid = p["id"]
        if cat == "number":
            lines.append(f"pub fn VNode.{mname}(move v: VNode, value: f64) -> VNode {{ v.attrs.push(.Number {{ prop: {pid}i64, value }}); move v }}")
        elif cat == "integer":
            lines.append(f"pub fn VNode.{mname}(move v: VNode, value: i64) -> VNode {{ v.attrs.push(.Integer {{ prop: {pid}i64, value }}); move v }}")
        elif cat == "bool":
            lines.append(f"pub fn VNode.{mname}(move v: VNode, value: bool) -> VNode {{ v.attrs.push(.Bool {{ prop: {pid}i64, value }}); move v }}")
        elif cat == "enum":
            lines.append(f"pub fn VNode.{mname}(move v: VNode, value: {b_ty}) -> VNode {{ v.attrs.push(.Integer {{ prop: {pid}i64, value: value.to_i64() }}); move v }}")
        else:
            lines.append(f"pub fn VNode.{mname}(move v: VNode, value: str) -> VNode {{ v.attrs.push(.Text {{ prop: {pid}i64, value: value.clone() }}); move v }}")

    lines.append("")

    # Event builders on `VNode`
    for ev in events:
        mname = safe_method(f"on_{snake(ev['words'])}", used_vnode_methods)
        if mname in used_vnode_methods:
            continue
        used_vnode_methods.add(mname)
        eid = int(ev["id"])
        vp_name = ev.get("value_property")
        vp_id = prop_id_by_name.get(vp_name, 0) if vp_name else 0
        lines.append(f"pub fn VNode.{mname}(move v: VNode, tag: i64) -> VNode {{ v.attrs.push(.On {{ event: {eid}i64, tag, value_prop: {vp_id}i64 }}); move v }}")

    lines.append("")
    return "\n".join(lines)


# ---- Whole Package Generation ----------------------------------------------------------------


def generate_package(
    model: dict,
    manifest: dict | None = None,
    pkg_name: str = "ferroui",
) -> dict[str, str]:
    """Generate a map of `{relative_path: content}` for a complete Blood package."""
    selection = Selection(model, manifest)
    classes = ordered(model, selection)
    by_name = {cls["name"]: cls for cls in classes}
    props, used_enums = collect_properties(model, selection, classes, by_name)
    events = [ev for ev in model["events"] if selection.event(ev)]
    prop_id_by_name = {p["name"]: int(p["id"]) for p in model["properties"]}

    # Determine enabled ABI areas
    all_areas = {abi_emit.area_of_fn(fn["name"]) for fn in model["abi"]["functions"]}
    if manifest is None:
        enabled_areas = set(all_areas)
    else:
        enabled_areas = {"core"} | set(manifest.get("abi", []))
        # Filter to known areas
        enabled_areas &= all_areas

    has_frames = "frames" in enabled_areas
    has_signals = "signals" in enabled_areas
    has_controls = "controls" in enabled_areas
    has_drawing = "drawing" in enabled_areas
    has_markup = "markup" in enabled_areas

    sel_fp = int(selection.fingerprint) if hasattr(selection, "fingerprint") else int(model["fingerprint"])

    files: dict[str, str] = {}

    c_files, abi_blood_files, c_stems, service_decls = abi_emit.emit_areas(model, enabled_areas, sel_fp)
    for cname, content in c_files.items():
        files[f"c/{cname}"] = content
    for bname, content in abi_blood_files.items():
        files[bname] = content

    v2 = abi_emit.emit_model_v2(Path(ROOT), model, manifest)
    if v2 is not None:
        v2_c, v2_blood, v2_svc = v2
        c_stems.append("generated")
        files["c/ferro_shim_generated.c"] = v2_c
        files["generated.blood"] = v2_blood
        service_decls.extend(v2_svc)

    files["package.blood"] = emit_package_blood(c_stems, pkg_name=pkg_name)
    files["abi_types.blood"] = abi_emit.emit_abi_types(model, sel_fp)
    files["abi_constants.blood"] = abi_emit.emit_abi_constants(model)
    files["abi_service.blood"] = emit_abi_service(service_decls)
    files["enums.blood"] = emit_enums(model, None if manifest is None else used_enums)
    files["ids.blood"] = emit_ids(classes, props, events)
    if has_frames:
        files["frame.blood"] = emit_frame()
        files["builders.blood"] = emit_builders(classes, props, events, prop_id_by_name)
    if has_signals:
        files["signals.blood"] = emit_signals()
    if has_controls:
        files["controls.blood"] = emit_controls(has_drawing)
    files["handles.blood"] = emit_handles(model, classes, by_name, props, events, has_controls, has_markup)
    files["verified.blood"] = emit_verified()

    return files


def targets() -> list[tuple[str, str | None]]:
    result: list[tuple[str, str | None]] = [(OUT, None)]
    for manifest_path in sorted(glob.glob(SAMPLE_MANIFESTS)):
        out_dir = os.path.join(os.path.dirname(manifest_path), "ferroui")
        result.append((out_dir, manifest_path))
    return result


def write_or_check(directory: str, files: dict[str, str], check: bool) -> list[str]:
    stale: list[str] = []
    root_p = Path(directory)
    expected_rels = set(files.keys())

    if not check:
        root_p.mkdir(parents=True, exist_ok=True)
        # Remove obsolete generated files if any
        for existing in list(root_p.rglob("*")):
            if existing.is_file():
                rel = existing.relative_to(root_p).as_posix()
                if rel not in expected_rels and (rel.endswith(".blood") or rel.endswith(".c") or rel.endswith(".h")):
                    existing.unlink()
        for rel, content in sorted(files.items()):
            p = root_p / rel
            p.parent.mkdir(parents=True, exist_ok=True)
            if not p.exists() or p.read_text(encoding="utf-8") != content:
                p.write_text(content, encoding="utf-8")
        return stale

    if not root_p.is_dir():
        stale.append(f"{directory}: directory missing")
        return stale
    for existing in sorted(root_p.rglob("*")):
        if existing.is_file():
            rel = existing.relative_to(root_p).as_posix()
            if (rel.endswith(".blood") or rel.endswith(".c") or rel.endswith(".h")) and rel not in expected_rels:
                stale.append(f"{directory}/{rel}: unexpected generated file")
    for rel, content in sorted(files.items()):
        p = root_p / rel
        if not p.is_file():
            stale.append(f"{directory}/{rel}: missing")
        elif p.read_text(encoding="utf-8") != content:
            stale.append(f"{directory}/{rel}: stale")
    return stale


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--check", action="store_true", help="Exit 1 if any generated file is stale")
    parser.add_argument("--select", help="Generate a trimmed selection for one ferroui.json manifest")
    parser.add_argument("--out", help="Output directory when --select is given (default: <manifest_dir>/ferroui)")
    args = parser.parse_args()

    with open(MODEL, encoding="utf-8") as fh:
        model = json.load(fh)

    if args.select:
        manifest_path = os.path.abspath(args.select)
        with open(manifest_path, encoding="utf-8") as fh:
            manifest = json.load(fh)
        out_dir = os.path.abspath(args.out) if args.out else os.path.join(os.path.dirname(manifest_path), "ferroui")
        files = generate_package(model, manifest)
        stale = write_or_check(out_dir, files, args.check)
        if stale:
            for item in stale[:20]:
                print(item, file=sys.stderr)
            return 1
        return 0

    all_stale: list[str] = []
    for directory, manifest_path in targets():
        manifest = None
        if manifest_path:
            with open(manifest_path, encoding="utf-8") as fh:
                manifest = json.load(fh)
        files = generate_package(model, manifest)
        all_stale.extend(write_or_check(directory, files, args.check))

    if all_stale:
        for item in all_stale[:30]:
            print(item, file=sys.stderr)
        print(f"Blood bindings stale ({len(all_stale)} files): run python3 scripts/generate_blood_bindings.py", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
