#!/usr/bin/env python3
"""Writes the function table of the C ABI (`src/FerroUI.CApi/api_table.rs`, docs/c-abi.md,
section 28; #2111) from the header: the `FerroApi` structure, one function pointer per call of the
ABI, and the code that fills it.

The table is append-only: the order of the entries is the one of the file as it is, and a call
that is new in the header is added at the end. A call that the header no longer declares is an
error (an entry is never removed or reordered, so a binding compiled against an older table reads
the same offsets). The class entries (`ferro_type_<class>`, `api_types.rs`) are not in the table:
a binding of a selection calls the few it needs by name.

Each entry is filled only when the call is compiled (a call of an optional group carries the
`#[cfg(feature)]` of its area, `ferroui_selection.AREAS`, or of any of the areas that extend it) and
selected: a library built
for one application (`scripts/capi/app_library.py`) lists its calls in `FERROUI_CAPI_TABLE`, and
the entries of the others are null, so the table roots only what the application exports.

    python3 scripts/capi/generate_api_table.py          # write the file
    python3 scripts/capi/generate_api_table.py --check  # fail when it is out of date
"""

import argparse
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, os.path.dirname(HERE))
from ferroui_selection import AREAS, area_features, group_of  # noqa: E402

CRATE = os.path.join(ROOT, "src", "FerroUI.CApi")
HEADER = os.path.join(CRATE, "include", "ferroui.h")
TABLE = os.path.join(CRATE, "api_table.rs")
ENTRIES = os.path.join(CRATE, "api_types.rs")

# The calls that are not entries of the table: the table itself.
NOT_IN_TABLE = {"ferro_get_api"}

SCALARS = {
    "void": "()",
    "bool": "bool",
    "int32_t": "i32",
    "int64_t": "i64",
    "uint32_t": "u32",
    "uint64_t": "u64",
    "uint16_t": "u16",
    "uint8_t": "u8",
    "double": "f64",
    "size_t": "usize",
    "char": "c_char",
}


def rust_type(text):
    """The Rust type of a C type of the header: `const char *` is `*const c_char`, and a `const`
    after a `*` makes the pointer itself const, which is what the next level points at
    (`const char *const *` is `*const *const c_char`)."""
    tokens = text.replace("*", " * ").split()
    base, base_const, index = None, False, 0
    while index < len(tokens) and tokens[index] != "*":
        if tokens[index] == "const":
            base_const = True
        else:
            base = tokens[index]
        index += 1
    if base is None:
        raise SystemExit(f"cannot map the C type {text!r}")
    stars = tokens[index:].count("*")
    name = SCALARS.get(base, base)
    if name == "()" and stars:
        name = "c_void"
    pointee_const = base_const
    while index < len(tokens):
        if tokens[index] == "*":
            name = ("*const " if pointee_const else "*mut ") + name
            pointee_const = index + 1 < len(tokens) and tokens[index + 1] == "const"
        index += 1
    return name


def declarations(header):
    """The functions of the header in their order: (name, return type, [(parameter, type)])."""
    text = re.sub(r"//[^\n]*", "", header)
    found = []
    for match in re.finditer(r"^([A-Za-z_][\w \*]*?)\s*\b(ferro_\w+)\(([^;]*?)\);", text, re.M | re.S):
        returns, name, params = match.group(1).strip(), match.group(2), match.group(3)
        if returns.startswith("typedef") or returns.startswith("#"):
            continue
        parsed = []
        for param in [part.strip() for part in params.split(",") if part.strip() and part.strip() != "void"]:
            field = re.match(r"^(.*?)(\w+)$", " ".join(param.split()))
            parsed.append((field.group(2), rust_type(field.group(1))))
        found.append((name, rust_type(returns), parsed))
    return found


def entries():
    with open(ENTRIES, encoding="utf-8") as file:
        return set(re.findall(r"pub extern \"C\" fn (ferro_type_\w+)\(\)", file.read()))


def existing_order():
    if not os.path.exists(TABLE):
        return []
    with open(TABLE, encoding="utf-8") as file:
        text = file.read()
    body = text.split("// ---- entries ----", 1)[-1].split("// ---- end of the entries ----", 1)[0]
    return re.findall(r"pub (\w+): Option<", body)


def feature_of(name):
    """The Cargo feature an entry is compiled with: the feature of its area when the area is not a
    default one (`ferroui_selection.AREAS`, `default`), else none."""
    area = next((area for area in AREAS if area["name"] == group_of(name)), None)
    if area is None or area.get("default"):
        return None
    features = area_features(area)
    return features[0] if features else None


def cfg_of(name):
    """The `cfg` predicate an entry is compiled with: the feature of its area (`feature_of`), or any
    of it and the features of the areas that extend the call (`extends`), else none."""
    feature = feature_of(name)
    if feature is None:
        return None
    features = [feature] + [area_features(area)[0] for area in AREAS
                            if name in area.get("extends", []) and area_features(area)]
    if len(features) == 1:
        return f'feature = "{feature}"'
    return "any(" + ", ".join(f'feature = "{feature}"' for feature in features) + ")"


def generate():
    with open(HEADER, encoding="utf-8") as file:
        header = file.read()
    skip = entries() | NOT_IN_TABLE
    functions = {name: (returns, params) for name, returns, params in declarations(header) if name not in skip}
    declared = [name for name, _, _ in declarations(header) if name not in skip]
    order = existing_order()
    missing = [field for field in order if "ferro_" + field not in functions]
    if missing:
        raise SystemExit(f"the header no longer declares {missing}: entries of the table are never removed")
    order += [name[len("ferro_"):] for name in declared if name[len("ferro_"):] not in order]
    lines = [HEAD]
    lines.append("/// The function table of the ABI ([`ferro_get_api`]): one pointer per call, in an order that only")
    lines.append("/// grows. An entry is null when the library does not have the call (a call of an optional group")
    lines.append("/// the library was built without, a call a library for one application does not export). A")
    lines.append("/// binding reads an entry only below `size` bytes, so a table of an older library is read as far as")
    lines.append("/// it goes.")
    lines.append("#[repr(C)]")
    lines.append("#[derive(Default)]")
    lines.append("pub struct FerroApi {")
    lines.append("    /// The size of the table in bytes: the offset of the first entry the library does not have.")
    lines.append("    pub size: u32,")
    lines.append("    /// [`FERRO_ABI_VERSION`](crate::FERRO_ABI_VERSION).")
    lines.append("    pub version: i32,")
    lines.append("    /// [`ferro_api_fingerprint`](crate::ferro_api_fingerprint).")
    lines.append("    pub fingerprint: i64,")
    lines.append("    /// [`ferro_selection_fingerprint`](crate::ferro_selection_fingerprint): `0` for a library of every")
    lines.append("    /// class and call.")
    lines.append("    pub selection: i64,")
    lines.append("    /// The optional parts the library was built with (`FERRO_FEATURE_*`).")
    lines.append("    pub features: u64,")
    lines.append("    /// The groups of calls the library has (`FERRO_GROUP_*`).")
    lines.append("    pub groups: u64,")
    lines.append("    /// The platform the library was built for (`FERRO_PLATFORM_*`).")
    lines.append("    pub platform: i32,")
    lines.append("    /// The number of entries of this table.")
    lines.append("    pub count: i32,")
    lines.append("    // ---- entries ----")
    for field in order:
        returns, params = functions["ferro_" + field]
        args = ", ".join(f"{name}: {kind}" for name, kind in params)
        result = "" if returns == "()" else f" -> {returns}"
        lines.append(f"    /// [`ferro_{field}`](crate::ferro_{field}).")
        lines.append(f"    pub {field}: Option<unsafe extern \"C\" fn({args}){result}>,")
    lines.append("    // ---- end of the entries ----")
    lines.append("}")
    lines.append("")
    lines.append("/// The number of entries of [`FerroApi`].")
    lines.append("#[cfg(feature = \"api-table\")]")
    lines.append(f"pub(crate) const ENTRIES: i32 = {len(order)};")
    lines.append("")
    lines.append("/// Fills the entries of the calls this library has and selects.")
    lines.append("#[cfg(feature = \"api-table\")]")
    lines.append("pub(crate) fn fill(table: &mut FerroApi) {")
    for field in order:
        predicate = cfg_of("ferro_" + field)
        if predicate:
            lines.append(f"    #[cfg({predicate})]")
        lines.append(f"    entry!(table, {field}, ferro_{field});")
    lines.append("}")
    lines.append("")
    return "\n".join(lines)


HEAD = """//! The function table of the ABI (#2111, docs/c-abi.md, section 28), written by
//! `scripts/capi/generate_api_table.py` from the header: do not edit. The entries are append-only.

#![allow(clippy::type_complexity)]

use crate::*;
#[allow(unused_imports)]
use std::ffi::{c_char, c_void};

/// Sets an entry when the call is selected for the table of this library (all of them, unless a
/// library for one application lists its calls): an unselected call is not named, so the linker
/// keeps none of it.
#[cfg(feature = "api-table")]
macro_rules! entry {
    ($table:ident, $field:ident, $function:ident) => {
        if const { crate::api_table_selection::selected(stringify!($function)) } {
            $table.$field = Some($function);
        }
    };
}
"""


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--check", action="store_true")
    options = parser.parse_args()
    text = generate()
    current = open(TABLE, encoding="utf-8").read() if os.path.exists(TABLE) else ""
    if options.check:
        if current != text:
            raise SystemExit(f"{os.path.relpath(TABLE, ROOT)} is out of date: python3 scripts/capi/generate_api_table.py")
        return
    if current != text:
        with open(TABLE, "w", encoding="utf-8") as file:
            file.write(text)
    print(f"wrote {os.path.relpath(TABLE, ROOT)}")


if __name__ == "__main__":
    main()
