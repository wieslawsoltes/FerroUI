#!/usr/bin/env python3
"""Shared model-format-2 header parser and selection helper for all language binding generators
(#2105) and the C ABI reference documentation generator (#2106).

Reads `generated_areas` from `bindings/model/ferroui-api.json` together with the generated C
headers (`src/FerroUI.CApi*/include/*.h`) using the Python standard library only.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[2]

FERRO_OK = 0
FERRO_NOT_SUPPORTED = -12
FERRO_BUFFER_TOO_SMALL = -14
FERRO_CANCELED = -17
FERRO_PENDING = 1

# Curated cross-language showcase of generated model-format-2 functions included in `full`
# bindings alongside the full format-1 surface. Any manifest (`ferroui.json`) can additionally
# select any of the 36,150 generated functions across all 148 areas via `"functions"` or
# `"generated_areas"`.
SHOWCASE_FUNCTIONS: tuple[str, ...] = (
    "ferro_slice_release",
    "ferro_opaque_retain",
    "ferro_opaque_release",
    "ferro_bidi_algorithm_is_left_to_right_text",
    "ferro_color_matrix_apply_to_rgba8",
    "ferro_sharpen_effect_kernel",
    "ferro_sharpen_effect_kernel_view",
    "ferro_border_set_border_thickness",
    "ferro_border_border_thickness",
    "ferro_button_set_click_mode",
    "ferro_button_click_mode",
    "ferro_button_subscribe_click",
    "ferro_text_block_text",
)

SHOWCASE_STRUCTS: tuple[str, ...] = (
    "FerroSlice",
    "FerroBasePoint",
    "FerroBaseSize",
    "FerroBaseRect",
    "FerroBaseThickness",
    "FerroBaseCornerRadius",
    "FerroBaseColorMatrix",
    "FerroBaseSharpenEffect",
)


def not_supported_message(symbol: str) -> str:
    """Standard error message returned with FERRO_NOT_SUPPORTED (-12) when a lazily resolved
    symbol is absent from a trimmed per-application FerroUI library."""
    return (
        f"symbol '{symbol}' is not exported by the loaded FerroUI library; "
        "add its area or function to ferroui.json and rebuild the library"
    )


@dataclass(frozen=True)
class CField:
    name: str
    c_type: str
    base_type: str
    array_dims: tuple[int, ...] = ()
    is_ptr: bool = False
    is_const: bool = False


@dataclass(frozen=True)
class CStruct:
    name: str
    fields: tuple[CField, ...]
    area: str
    doc: str = ""
    is_callback_table: bool = False


@dataclass(frozen=True)
class CDefine:
    name: str
    value: str
    area: str
    doc: str = ""


@dataclass(frozen=True)
class CParam:
    name: str
    c_type: str
    base_type: str
    is_ptr: bool = False
    is_const: bool = False
    is_fn_ptr: bool = False
    raw: str = ""


@dataclass(frozen=True)
class CFunction:
    name: str
    ret_type: str
    params: tuple[CParam, ...]
    area: str
    rust_path: str = ""
    thread: str = "ui"
    doc: str = ""
    is_view: bool = False
    is_event_subscription: bool = False


@dataclass
class AreaHeader:
    area: str
    header_path: str
    defines: list[CDefine] = field(default_factory=list)
    structs: list[CStruct] = field(default_factory=list)
    functions: list[CFunction] = field(default_factory=list)


def _split_top_level(text: str) -> list[str]:
    parts: list[str] = []
    depth = 0
    current: list[str] = []
    for ch in text:
        if ch == "(":
            depth += 1
        elif ch == ")":
            depth -= 1
        if ch == "," and depth == 0:
            parts.append("".join(current).strip())
            current = []
        else:
            current.append(ch)
    tail = "".join(current).strip()
    if tail:
        parts.append(tail)
    return parts


def parse_param(raw: str) -> CParam:
    text = re.sub(r"\s+", " ", raw).strip()
    # Function pointer parameter: `bool (*release)(void*)`
    fn_match = re.match(r"^(.+?)\(\s*\*\s*([A-Za-z_][A-Za-z0-9_]*)\s*\)\s*\((.*)\)$", text)
    if fn_match:
        return CParam(
            name=fn_match.group(2),
            c_type=text,
            base_type="fn_ptr",
            is_ptr=True,
            is_fn_ptr=True,
            raw=text,
        )
    # Normal parameter: `[const] <type>[*] [name]`
    m = re.match(r"^(.*?)([A-Za-z_][A-Za-z0-9_]*)$", text)
    if m and m.group(1).strip():
        type_part = m.group(1).strip()
        name = m.group(2)
    else:
        type_part = text
        name = ""
    is_const = bool(re.search(r"\bconst\b", type_part))
    is_ptr = "*" in type_part
    base = re.sub(r"\bconst\b", "", type_part).replace("*", "").strip()
    return CParam(
        name=name,
        c_type=type_part,
        base_type=base,
        is_ptr=is_ptr,
        is_const=is_const,
        is_fn_ptr=False,
        raw=text,
    )


def parse_field(raw: str) -> CField | None:
    text = re.sub(r"\s+", " ", raw).strip().rstrip(";").strip()
    if not text:
        return None
    # Function pointer field inside a callback table struct.
    fn_match = re.match(r"^(.+?)\(\s*\*\s*([A-Za-z_][A-Za-z0-9_]*)\s*\)\s*\((.*)\)$", text)
    if fn_match:
        return CField(
            name=fn_match.group(2),
            c_type=text,
            base_type="fn_ptr",
            is_ptr=True,
        )
    dims: list[int] = []
    while True:
        arr = re.search(r"\[\s*(\d+)\s*\]$", text)
        if not arr:
            break
        dims.insert(0, int(arr.group(1)))
        text = text[: arr.start()].strip()
    m = re.match(r"^(.*?)([A-Za-z_][A-Za-z0-9_]*)$", text)
    if not m or not m.group(1).strip():
        return None
    type_part = m.group(1).strip()
    name = m.group(2)
    is_const = bool(re.search(r"\bconst\b", type_part))
    is_ptr = "*" in type_part
    base = re.sub(r"\bconst\b", "", type_part).replace("*", "").strip()
    return CField(
        name=name,
        c_type=type_part,
        base_type=base,
        array_dims=tuple(dims),
        is_ptr=is_ptr,
        is_const=is_const,
    )


def parse_header(text: str, area: str, header_path: str = "") -> AreaHeader:
    """Parses all `#define` constants, `typedef struct` declarations, and function prototypes
    from a generated C ABI header (preserving doc comments)."""
    result = AreaHeader(area=area, header_path=header_path)
    lines = text.splitlines()
    n = len(lines)
    i = 0
    pending_doc: list[str] = []

    while i < n:
        stripped = lines[i].strip()
        if not stripped:
            pending_doc.clear()
            i += 1
            continue
        if stripped.startswith("//"):
            pending_doc.append(stripped[2:].strip())
            i += 1
            continue
        if stripped.startswith("/*"):
            block = [stripped]
            while "*/" not in lines[i] and i + 1 < n:
                i += 1
                block.append(lines[i].strip())
            cleaned = re.sub(r"^/\*+|\*+/$", "", " ".join(block)).strip()
            cleaned = re.sub(r"\s*\*\s*", " ", cleaned).strip()
            pending_doc.append(cleaned)
            i += 1
            continue
        if stripped.startswith("#define "):
            m = re.match(r"^#define\s+([A-Za-z_][A-Za-z0-9_]*)\s+(.+)$", stripped)
            if m:
                result.defines.append(
                    CDefine(name=m.group(1), value=m.group(2).strip(), area=area, doc=" ".join(pending_doc))
                )
            i += 1
            continue
        if stripped.startswith("#") or stripped.startswith('extern "C"') or stripped == "}":
            pending_doc.clear()
            i += 1
            continue

        # Collect multi-line statement until top-level `;`
        stmt_lines = [stripped]
        depth = stripped.count("{") - stripped.count("}")
        while not (depth <= 0 and stmt_lines[-1].endswith(";")) and i + 1 < n:
            i += 1
            nxt = lines[i].strip()
            stmt_lines.append(nxt)
            depth += nxt.count("{") - nxt.count("}")
        i += 1
        stmt = re.sub(r"\s+", " ", " ".join(stmt_lines)).strip()
        doc = " ".join(pending_doc)
        pending_doc.clear()

        struct_m = re.match(r"^typedef\s+struct\s+[A-Za-z0-9_]*\s*\{(.*)\}\s*([A-Za-z_][A-Za-z0-9_]*)\s*;$", stmt)
        if struct_m:
            body, name = struct_m.group(1), struct_m.group(2)
            fields: list[CField] = []
            for raw_field in body.split(";"):
                parsed = parse_field(raw_field)
                if parsed is not None:
                    fields.append(parsed)
            is_cb_table = any(f.base_type == "fn_ptr" for f in fields) or name.endswith("Callbacks") or name.endswith("VTable")
            result.structs.append(
                CStruct(name=name, fields=tuple(fields), area=area, doc=doc, is_callback_table=is_cb_table)
            )
            continue

        fn_m = re.match(r"^([A-Za-z_][A-Za-z0-9_\s\*]*?)\s+([A-Za-z_][A-Za-z0-9_]*)\s*\((.*)\)\s*;$", stmt)
        if fn_m:
            ret_type = fn_m.group(1).strip()
            name = fn_m.group(2).strip()
            raw_params = fn_m.group(3).strip()
            params: list[CParam] = []
            if raw_params and raw_params != "void":
                for p in _split_top_level(raw_params):
                    params.append(parse_param(p))
            rust_m = re.search(r"Calls `([^`]+)`", doc)
            rust_path = rust_m.group(1) if rust_m else ""
            thread = "any" if "Any thread." in doc else "ui"
            is_view = name.endswith("_view") and any(p.base_type == "FerroSlice" for p in params)
            is_sub = "_subscribe_" in name and any(p.base_type == "FerroEventDataFn" for p in params)
            result.functions.append(
                CFunction(
                    name=name,
                    ret_type=ret_type,
                    params=tuple(params),
                    area=area,
                    rust_path=rust_path,
                    thread=thread,
                    doc=doc,
                    is_view=is_view,
                    is_event_subscription=is_sub,
                )
            )
    return result


def load_area_headers(root: Path, model: dict, area_names: set[str] | None = None) -> dict[str, AreaHeader]:
    """Loads parsed headers for the requested generated areas (or all areas when `area_names` is None)."""
    loaded: dict[str, AreaHeader] = {}
    for entry in model.get("generated_areas", []):
        name = entry["name"]
        if area_names is not None and name not in area_names:
            continue
        header_rel = Path(entry["dir"]) / "include" / entry["header"]
        header_file = root / header_rel
        if not header_file.is_file():
            continue
        loaded[name] = parse_header(header_file.read_text(encoding="utf-8"), area=name, header_path=str(header_rel))
    return loaded


def select_generated(
    root: Path,
    model: dict,
    *,
    functions: list[str] | None = None,
    areas: list[str] | None = None,
    include_showcase: bool = False,
) -> tuple[list[CStruct], list[CDefine], list[CFunction]]:
    """Selects generated model-format-2 structs, defines, and functions for a manifest or full
    binding, resolving transitive struct dependencies across areas in topological order."""
    area_by_name = {entry["name"]: entry for entry in model.get("generated_areas", [])}
    fn_to_area: dict[str, str] = {}
    for entry in model.get("generated_areas", []):
        for fn_name in entry.get("functions", []):
            fn_to_area[fn_name] = entry["name"]
    fn_to_area.setdefault("ferro_slice_release", "base")
    fn_to_area.setdefault("ferro_opaque_retain", "base")
    fn_to_area.setdefault("ferro_opaque_release", "base")

    wanted_fns: list[str] = []
    wanted_fn_set: set[str] = set()
    for name in (SHOWCASE_FUNCTIONS if include_showcase else ()):
        if name not in wanted_fn_set:
            wanted_fn_set.add(name)
            wanted_fns.append(name)
    for name in (functions or ()):
        if name not in wanted_fn_set:
            wanted_fn_set.add(name)
            wanted_fns.append(name)

    needed_areas: set[str] = set(areas or ())
    for fn_name in wanted_fns:
        area = fn_to_area.get(fn_name)
        if area:
            needed_areas.add(area)
    if include_showcase:
        needed_areas.update({"base", "controls"})

    # Expand transitive `uses` so referenced C structs are always available.
    queue = list(needed_areas)
    while queue:
        cur = queue.pop()
        entry = area_by_name.get(cur)
        if not entry:
            continue
        for dep in entry.get("uses", []):
            if dep not in needed_areas:
                needed_areas.add(dep)
                queue.append(dep)

    headers = load_area_headers(root, model, needed_areas)
    all_structs: dict[str, CStruct] = {}
    all_fns: dict[str, CFunction] = {}
    all_defines: dict[str, CDefine] = {}
    for hdr in headers.values():
        for st in hdr.structs:
            all_structs[st.name] = st
        for fn in hdr.functions:
            all_fns[fn.name] = fn
        for df in hdr.defines:
            all_defines[df.name] = df

    explicit_area_set = set(areas or ())
    selected_fns: list[CFunction] = []
    seen_fn: set[str] = set()
    for fn_name in wanted_fns:
        fn = all_fns.get(fn_name)
        if fn and fn.name not in seen_fn:
            seen_fn.add(fn.name)
            selected_fns.append(fn)
    for area_name in sorted(explicit_area_set):
        hdr = headers.get(area_name)
        if not hdr:
            continue
        for fn in hdr.functions:
            if fn.name not in seen_fn:
                seen_fn.add(fn.name)
                selected_fns.append(fn)

    # Collect required structs transitively from selected functions + showcase structs.
    needed_structs: set[str] = set()
    if include_showcase:
        needed_structs.update(s for s in SHOWCASE_STRUCTS if s in all_structs)
    for fn in selected_fns:
        for param in fn.params:
            if param.base_type in all_structs:
                needed_structs.add(param.base_type)
        if fn.ret_type in all_structs:
            needed_structs.add(fn.ret_type)
    for area_name in explicit_area_set:
        hdr = headers.get(area_name)
        if hdr:
            needed_structs.update(st.name for st in hdr.structs)

    st_queue = list(needed_structs)
    while st_queue:
        st_name = st_queue.pop()
        st = all_structs.get(st_name)
        if not st:
            continue
        for fld in st.fields:
            if fld.base_type in all_structs and fld.base_type not in needed_structs:
                needed_structs.add(fld.base_type)
                st_queue.append(fld.base_type)

    # Topological sort of structs so nested struct fields are declared first.
    ordered_structs: list[CStruct] = []
    visited: set[str] = set()

    def visit(name: str) -> None:
        if name in visited or name not in all_structs:
            return
        visited.add(name)
        st = all_structs[name]
        for fld in st.fields:
            if fld.base_type in needed_structs:
                visit(fld.base_type)
        ordered_structs.append(st)

    for name in sorted(needed_structs):
        visit(name)

    selected_defines: list[CDefine] = []
    if explicit_area_set:
        for area_name in sorted(explicit_area_set):
            hdr = headers.get(area_name)
            if hdr:
                selected_defines.extend(hdr.defines)
    elif include_showcase:
        for prefix in (
            "FERRO_BASE_COLOR_MATRIX_ALPHA_MODE_",
            "FERRO_CONTROLS_CLICK_MODE_",
        ):
            for df_name in sorted(all_defines):
                if df_name.startswith(prefix):
                    selected_defines.append(all_defines[df_name])

    return ordered_structs, selected_defines, selected_fns
