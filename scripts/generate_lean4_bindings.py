#!/usr/bin/env python3
"""The Lean 4 backend of the bindings of FerroUI: reads the API model
(`bindings/model/ferroui-api.json`) and writes a complete, modular, pay-for-use trimmable,
kernel-verified Lean 4.36.0 Lake package over the full C ABI (`ferroui-capi`):

    FerroUI.Abi.Types        shared value types (`Handle`, `Status`, `FerroRect`, `FerroBuffer`,
                             `FerroValue`, `GradientStop`, `FerroTextMetrics`, `FerroTextLine`)
    FerroUI.Abi.Constants    all 316 `FERRO_*` status/flag/feature constants as zero-runtime `abbrev`s
    FerroUI.Abi.<Area>       granular per-area `@[extern]` FFI modules covering 100% of `ferroui.h`
                             (401 functions across 26 areas), each backed by its own zero-global-root
                             per-function lazy C11 translation unit (`c/ferro_shim_<area>.c`)
    FerroUI.Generated        model-format-2 (`c_model_v2`) `Operation`, `SliceView`, `OpaqueHandle`,
                             `MemorySpan`, structs, defines, and showcase or manifest-selected
                             `functions` / `generated_areas` across all 148 generated areas
    FerroUI.Abi              umbrella re-exporting core + enabled areas for ergonomic imports
    FerroUI.Enums            typed Lean 4 inductive enumerations with `toInt64` / `ofInt64?`
    FerroUI.Ids              stable type/property/event IDs, ancestor chains, and decidable kernel
                             membership predicates (`ClassIds.hasProp`, `ClassIds.hasEvent`,
                             `ClassIds.isSubclassOf`) — 100% erased from runtime code!
    FerroUI.Frame            zero-copy `ByteArray` 8-byte little-endian binary frame encoder with
                             machine-checked wire alignment and open/close nesting balance proofs
    FerroUI.Signals          mapped shared-memory `FerroSignalTable` atomic slots + `BEq`-guarded
                             batched reactive `Signal`/`Memo`
    FerroUI.Controls         custom Lean 4 controls (`CustomControlSpec`, `DrawContext`), emitted
                             only when the `controls` area is selected
    FerroUI.Handles          zero-cost typed `HandleOf cls` wrappers with raw constant-folded IDs and
                             compile-time kernel-checked getters, setters, events, and upcasts
    FerroUI.Builders         fluent declarative `Builder cls` API matching Rust `ferroui-view` builders
    FerroUI.View             React-like `HookContext` (`useSignal`, `useState`, `useRef`, `useMemo`,
                             `useMountEffect`, `batch`), declarative `App.runDeclarative` /
                             `App.runComponent` / `App.runReactive`
    FerroUI.Syntax           hygienic Lean 4 macros for Rust-style `rsx! { ... }` and JSX `ui! { <.../> }`
    FerroUI.Verified         kernel-verified ABI, frame, undo/redo history, bounded timer, cycle-safe
                             DAG evaluator, and trimming theorems (zero `sorry`, zero custom axioms)

Pay-for-use trimming guarantees:
  1. Zero monolithic global symbol table (`FERRO_RESOLVE` per-function lazy resolution in C11).
  2. One `.c` -> `.o` static archive member per ABI area compiled with `-ffunction-sections -fdata-sections`.
  3. `moreLeancArgs := #["-ffunction-sections", "-fdata-sections"]` + `-Wl,-dead_strip` (macOS) /
     `-Wl,--gc-sections` (Linux/Windows) strips every uncalled Lean def, C wrapper, and symbol string.
  4. Raw constant-folded property/event IDs in `Handles`/`Builders` keep `Props.*`/`Events.*`/
     `ClassIds.ancestors` strictly inside erased `Prop` proofs (0 bytes in compiled binaries).
  5. `--select <ferroui.json>` emits ONLY selected classes, properties, events, ABI areas, and
     model-format-2 `functions` / `generated_areas`.

How to run (from the repository root; Python 3, standard library only):

    python3 scripts/generate_lean4_bindings.py            # the full bindings and the samples
    python3 scripts/generate_lean4_bindings.py --check    # exit 1 if any file is stale
    python3 scripts/generate_lean4_bindings.py --select path/to/ferroui.json
"""

from __future__ import annotations

import argparse
import glob
import json
import os
from pathlib import Path
import sys

SCRIPTS_DIR = os.path.dirname(os.path.abspath(__file__))
if SCRIPTS_DIR not in sys.path:
    sys.path.insert(0, SCRIPTS_DIR)
if os.path.join(SCRIPTS_DIR, "capi") not in sys.path:
    sys.path.insert(0, os.path.join(SCRIPTS_DIR, "capi"))

from generate_cpp_bindings import kinds_of, ordered  # noqa: E402
from generate_dart_bindings import camel, pascal  # noqa: E402
from generate_osprey_bindings import Selection  # noqa: E402
import lean4_abi_emit as abi_emit  # noqa: E402

ROOT = os.path.dirname(SCRIPTS_DIR)
MODEL = os.path.join(ROOT, "bindings", "model", "ferroui-api.json")
RUNTIME_DIR = os.path.join(ROOT, "bindings", "lean4", "runtime")
OVERRIDES_PATH = os.path.join(ROOT, "bindings", "lean4", "overrides.json")
OUT = os.path.join(ROOT, "bindings", "lean4", "full")
SAMPLE_MANIFESTS = os.path.join(ROOT, "samples", "CApi", "lean4", "*", "ferroui.json")
LEAN_TOOLCHAIN = "leanprover/lean4:v4.36.0\n"

LEAN_HEADER = """/- @generated by scripts/generate_lean4_bindings.py from bindings/model/ferroui-api.json:
   do not edit. Regenerate with: python3 scripts/generate_lean4_bindings.py -/"""

C_HEADER = """/* @generated by scripts/generate_lean4_bindings.py from bindings/lean4/runtime/c/:
 * do not edit. Regenerate with: python3 scripts/generate_lean4_bindings.py. */"""

# Lean 4 reserved keywords and reserved member names on HandleOf / Builder.
RESERVED = {
    "abbrev", "at", "attribute", "axiom", "begin", "by", "calc", "catch", "class",
    "coinductive", "def", "deriving", "do", "else", "end", "enum", "example", "export",
    "extends", "false", "for", "forall", "from", "fun", "have", "hiding", "if", "import",
    "in", "inductive", "infix", "infixl", "infixr", "instance", "let", "macro",
    "macro_rules", "match", "mut", "mutual", "namespace", "nomatch", "noncomputable",
    "notation", "opaque", "open", "partial", "postfix", "precedence", "prefix", "private",
    "protected", "rec", "renaming", "return", "section", "set_option", "show", "structure",
    "syntax", "termination_by", "then", "theorem", "true", "try", "type", "universe",
    "unless", "unsafe", "using", "variable", "where", "with", "without", "initialize",
    "builtin_initialize", "local", "scoped", "nonrec", "of",
    # Base methods on HandleOf / Builder that generated property names must not collide with
    "raw", "typeId", "key", "keyStr", "memo", "child", "children", "textChild", "toVNode",
    "attrs", "node", "create", "retain", "release", "addChild", "removeChild", "clear",
    "close", "focus", "raise", "upcast", "capturePng", "bind", "bindSlot", "set", "get",
    "build", "toInt64", "ofInt64", "ofInt64?",
}


def safe_ident(name: str) -> str:
    if not name:
        return "none_"
    if name[0].isdigit():
        name = "v" + name
    if name in RESERVED:
        return name + "_"
    return name


def safe_ctor(name: str) -> str:
    if not name:
        return "noneVal"
    if name[0].isdigit():
        name = "v" + name
    if name in RESERVED:
        return name + "Val"
    return name


def safe_doc(text: str) -> str:
    if not text:
        return ""
    return " ".join(text.replace("/-", "/ -").replace("-/", "- /").split())


def chain_of(cls: dict, by_name: dict[str, dict]) -> list[dict]:
    result, cur, seen = [], cls, set()
    while cur is not None and cur["name"] not in seen:
        seen.add(cur["name"])
        result.append(cur)
        base = cur.get("base")
        cur = by_name.get(base) if base else None
    return result


def lean_i64(n: int) -> str:
    if n < 0:
        return f"Int64.ofInt ({n})"
    return f"Int64.ofNat {n}"


def lean_kind(kind: str) -> tuple[str, str]:
    """Map an API model scalar kind to (Lean type, value category)."""
    if kind == "float":
        return ("Float", "number")
    if kind == "int":
        return ("Int64", "integer")
    if kind == "bool":
        return ("Bool", "bool")
    if kind == "string":
        return ("String", "text")
    if kind == "object":
        return ("Handle", "object")
    if kind.startswith("enum:"):
        return (kind[5:], "enum")
    return ("String", "text")


def emit_lakefile(c_stems: list[str], pkg_name: str = "ferroui") -> str:
    targets_lines: list[str] = []
    fetch_lines: list[str] = []
    job_vars: list[str] = []
    for stem in c_stems:
        tgt = f"ferro_shim_{stem}.o"
        var = f"o_{stem}"
        targets_lines.append(f"""target {tgt} pkg : System.FilePath := do
  let oFile := pkg.buildDir / "c" / "{tgt}"
  let srcJob ← inputTextFile <| pkg.dir / "c" / "ferro_shim_{stem}.c"
  let cDir := (pkg.dir / "c").toString
  if System.Platform.isWindows then
    buildLeanO oFile srcJob #["-I", cDir] #["-std=c11", "-O2", "-ffunction-sections", "-fdata-sections", "-Wall", "-Wextra"]
  else
    let leanInc := (← getLeanIncludeDir).toString
    buildO oFile srcJob #["-I", leanInc, "-I", cDir] #["-std=c11", "-O2", "-fPIC", "-fvisibility=hidden", "-ffunction-sections", "-fdata-sections", "-Wall", "-Wextra", "-Werror"] "cc" getLeanTrace
""")
        fetch_lines.append(f"  let {var} ← {tgt}.fetch")
        job_vars.append(var)

    return f"""{LEAN_HEADER}
import Lake
open Lake DSL

package {pkg_name} where
  leanOptions := #[
    ⟨`autoImplicit, false⟩,
    ⟨`relaxedAutoImplicit, false⟩,
    ⟨`warningAsError, true⟩,
    ⟨`warn.sorry, true⟩
  ]
  moreLeancArgs := #["-ffunction-sections", "-fdata-sections"]

{chr(10).join(targets_lines)}
extern_lib libferro_lean_shim pkg := do
  let name := nameToStaticLib "ferro_lean_shim"
{chr(10).join(fetch_lines)}
  buildStaticLib (pkg.staticLibDir / name) #[{", ".join(job_vars)}]

@[default_target]
lean_lib FerroUI where
  moreLinkArgs :=
    if System.Platform.isOSX then #["-Wl,-dead_strip"]
    else if System.Platform.isWindows then #["-Wl,--gc-sections"]
    else #["-ldl", "-Wl,--gc-sections"]
"""


def emit_abi_umbrella(area_mods: list[str], has_generated: bool) -> str:
    lines = [
        LEAN_HEADER,
        "import FerroUI.Abi.Types",
    ]
    for mod in area_mods:
        lines.append(f"import FerroUI.Abi.{mod}")
    if has_generated:
        lines.append("import FerroUI.Generated")
    lines.append("")
    return "\n".join(lines)


def emit_umbrella(has_frames: bool, has_signals: bool, has_controls: bool, has_generated: bool) -> str:
    lines = [
        LEAN_HEADER,
        "import FerroUI.Abi",
        "import FerroUI.Enums",
        "import FerroUI.Ids",
    ]
    if has_frames:
        lines.append("import FerroUI.Frame")
    if has_signals:
        lines.append("import FerroUI.Signals")
    if has_controls:
        lines.append("import FerroUI.Controls")
    lines.append("import FerroUI.Handles")
    if has_frames:
        lines.append("import FerroUI.Builders")
        lines.append("import FerroUI.View")
        lines.append("import FerroUI.Syntax")
    if has_frames and has_signals:
        lines.append("import FerroUI.Verified")
    if has_generated:
        lines.append("import FerroUI.Generated")
    return "\n".join(lines) + "\n"


def collect_properties(model: dict, selection: Selection, classes: list[dict], by_name: dict[str, dict]):
    """Collect deduplicated, ranked property descriptors for the current selection.
    Multi-enum properties (e.g. `DisplayMode`) get distinct enum-name suffixes so zero
    declarations are ever dropped."""
    in_selection = {cls["name"] for cls in classes}
    chains = {cls["name"]: {c["name"] for c in chain_of(cls, by_name)} for cls in classes}

    def reach(declarations):
        owners = {d["owner"] for d in declarations}
        return sum(1 for ch in chains.values() if ch & owners)

    used_enums: set[str] = set()
    props_out: list[dict] = []
    seen_names: set[str] = set()
    suffixes = {
        "float": "Num",
        "int": "Int",
        "bool": "Bool",
        "string": "Str",
        "object": "Obj",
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
            base = camel(prop["words"])
            if rank:
                if kind.startswith("enum:"):
                    base += kind[5:]
                else:
                    base += suffixes.get(kind, "Enum")
            ident_name = safe_ident(base)
            if ident_name in seen_names:
                continue
            seen_names.add(ident_name)
            first = same[0]
            owners = sorted({by_name[d["owner"]]["id"] for d in same if d["owner"] in by_name})
            attached = first["kind"] == "attached"
            read_only = all(d["read_only"] for d in same)
            lean_ty, cat = lean_kind(kind)
            props_out.append({
                "ident": ident_name,
                "raw_name": prop["name"],
                "id": prop["id"],
                "kind": kind,
                "lean_ty": lean_ty,
                "cat": cat,
                "owners": owners,
                "attached": attached,
                "read_only": read_only,
                "doc": safe_doc(first.get("doc", "")),
            })
            if "object" in kinds and scalar:
                obj_ident = safe_ident(base + "Obj")
                if obj_ident not in seen_names:
                    seen_names.add(obj_ident)
                    props_out.append({
                        "ident": obj_ident,
                        "raw_name": prop["name"],
                        "id": prop["id"],
                        "kind": "object",
                        "lean_ty": "Handle",
                        "cat": "object",
                        "owners": owners,
                        "attached": attached,
                        "read_only": read_only,
                        "doc": safe_doc(first.get("doc", "")),
                    })
    return props_out, used_enums


def collect_events(model: dict, selection: Selection, classes: list[dict], by_name: dict[str, dict]):
    in_selection = {cls["name"] for cls in classes}
    prop_ids = {p["name"]: p["id"] for p in model["properties"]}
    events_out: list[dict] = []
    seen_names: set[str] = set()
    for ev in model["events"]:
        if not selection.event(ev):
            continue
        decls = [d for d in ev["declarations"] if d["owner"] in in_selection]
        if not decls:
            continue
        ident_name = safe_ident(camel(ev["words"]))
        if ident_name in seen_names:
            continue
        seen_names.add(ident_name)
        owners = sorted({by_name[d["owner"]]["id"] for d in decls if d["owner"] in by_name})
        val_prop = ev.get("value_property")
        val_prop_id = prop_ids.get(val_prop, 0) if val_prop else 0
        raisable = any(d.get("raisable", False) for d in decls)
        events_out.append({
            "ident": ident_name,
            "pascal": pascal(ev["words"]),
            "raw_name": ev["name"],
            "id": ev["id"],
            "owners": owners,
            "value_prop_id": val_prop_id,
            "raisable": raisable,
            "doc": safe_doc(decls[0].get("doc", "")),
        })
    return events_out


def emit_enums(model: dict, used_enums: set[str]) -> str:
    lines = [LEAN_HEADER, "", "namespace FerroUI", ""]
    emitted_count = 0
    for enum in model["enums"]:
        if enum["name"] not in used_enums:
            continue
        emitted_count += 1
        doc = safe_doc(enum.get("doc", ""))
        if doc:
            lines.append(f"/-- {doc} -/")
        ename = enum["name"]
        members = []
        seen_ctors: set[str] = set()
        seen_vals: set[int] = set()
        for m in enum["members"]:
            if m["value"] in seen_vals:
                continue
            seen_vals.add(m["value"])
            cname = safe_ctor(camel(m["words"]))
            while cname in seen_ctors:
                cname += "Val"
            seen_ctors.add(cname)
            members.append((cname, m["value"]))
        if not members:
            members = [("noneVal", 0)]
        lines.append(f"inductive {ename} where")
        for cname, _ in members:
            lines.append(f"  | {cname}")
        if len(members) <= 32:
            lines.append("  deriving BEq, DecidableEq, Repr, Inhabited")
        else:
            lines.append("  deriving BEq, Repr, Inhabited")
        lines.append("")
        lines.append(f"def {ename}.toInt64 : {ename} → Int64")
        for cname, val in members:
            lines.append(f"  | .{cname} => {lean_i64(val)}")
        lines.append("")
        lines.append(f"def {ename}.ofInt64? (v : Int64) : Option {ename} := match v.toInt with")
        for cname, val in members:
            lines.append(f"  | {val} => some .{cname}")
        lines.append("  | _ => none")
        lines.append("")
    if emitted_count == 0:
        lines.append("-- No enumerations selected in this manifest.")
        lines.append("")
    lines.append("end FerroUI")
    return "\n".join(lines) + "\n"


def emit_ids(classes: list[dict], by_name: dict[str, dict], props_out: list[dict], events_out: list[dict]) -> str:
    lines = [
        LEAN_HEADER,
        "import FerroUI.Abi.Types",
        "import FerroUI.Enums",
        "",
        "namespace FerroUI",
        "",
        "/-- Stable numeric FerroUI class ID from `bindings/model/ferroui-api.json`. -/",
        "abbrev ClassId := Nat",
        "",
        "/-- Where a class places child controls (`children`, `items`, `content`, `child`, `none`). -/",
        "inductive ChildrenKind where",
        "  | children",
        "  | items",
        "  | content",
        "  | child",
        "  | none",
        "  deriving BEq, DecidableEq, Repr, Inhabited",
        "",
        "namespace ClassIds",
        "",
    ]
    for cls in classes:
        lines.append(f"abbrev {cls['name']} : ClassId := {cls['id']}")
    lines.append("")
    lines.append("/-- Single shared `by decide` tactic anchor so all typed property/event methods emit ZERO")
    lines.append("    per-method `___auto__1` runtime syntax initializers in C codegen. -/")
    lines.append("def decideAnchor (_ : True := by decide) : Unit := ()")
    lines.append("")
    lines.append("/-- Complete ancestor chain `[self, base, ..., FerroObject]` (compile-time only; 0 bytes in binary). -/")
    lines.append("noncomputable def ancestors (c : ClassId) : List ClassId := match c with")
    for cls in classes:
        ch = ", ".join(str(x["id"]) for x in chain_of(cls, by_name))
        lines.append(f"  | {cls['id']} => [{ch}]")
    lines.append("  | _ => [c]")
    lines.append("")
    lines.append("/-- Decidable subclass predicate verified at compile time (0 bytes in binary). -/")
    lines.append("noncomputable def isSubclassOf (sub base : ClassId) : Bool := (ancestors sub).contains base")
    lines.append("")
    lines.append("/-- Decidable property-ownership predicate verified at compile time (0 bytes in binary). -/")
    lines.append("noncomputable def hasProp (cls : ClassId) (owners : List ClassId) (attached : Bool) : Bool :=")
    lines.append("  attached || (ancestors cls).any (fun a => owners.contains a)")
    lines.append("")
    lines.append("/-- Decidable event-ownership predicate verified at compile time (0 bytes in binary). -/")
    lines.append("noncomputable def hasEvent (cls : ClassId) (owners : List ClassId) : Bool :=")
    lines.append("  (ancestors cls).any (fun a => owners.contains a)")
    lines.append("")
    lines.append("/-- Children placement kind for each class (drives `rsx!` / `ui!` string-child semantics). -/")
    lines.append("def childrenKind (c : ClassId) : ChildrenKind := match c with")
    for cls in classes:
        ck = cls.get("children", "none")
        if ck not in ("children", "items", "content", "child", "none"):
            ck = "none"
        if ck != "none":
            lines.append(f"  | {cls['id']} => .{ck}")
    lines.append("  | _ => .none")
    lines.append("")
    lines.append("end ClassIds")
    lines.append("")
    lines.append("/-- Zero-overhead typed property descriptor: `owners` and `attached` live purely as erased")
    lines.append("    type indices; at runtime `PropDef` unboxes to a single `Int64` ID (0 heap allocations). -/")
    lines.append("structure PropDef (α : Type) (owners : List ClassId := []) (attached : Bool := false) where")
    lines.append("  id : Int64")
    lines.append("")
    lines.append("/-- Zero-overhead routed event descriptor: `owners` is an erased type index. -/")
    lines.append("structure EventDef (owners : List ClassId := []) where")
    lines.append("  id : Int64")
    lines.append("  valuePropId : Int64 := 0")
    lines.append("")
    lines.append("namespace Props")
    lines.append("")
    for p in props_out:
        owners_str = ", ".join(str(x) for x in p["owners"])
        att_str = "true" if p["attached"] else "false"
        lines.append(
            f'abbrev {p["ident"]} : PropDef {p["lean_ty"]} [{owners_str}] {att_str} := '
            f'⟨{lean_i64(p["id"])}⟩'
        )
    prop_idents = {p["ident"] for p in props_out}
    for req_ident in ("title", "width", "height", "content", "text"):
        if req_ident not in prop_idents:
            lines.append(f'abbrev {req_ident} : PropDef String [] false := ⟨0⟩')
    lines.append("")
    lines.append("end Props")
    lines.append("")
    lines.append("namespace Events")
    lines.append("")
    for ev in events_out:
        owners_str = ", ".join(str(x) for x in ev["owners"])
        lines.append(
            f'abbrev {ev["ident"]} : EventDef [{owners_str}] := '
            f'⟨{lean_i64(ev["id"])}, {lean_i64(ev["value_prop_id"])}⟩'
        )
    lines.append("")
    lines.append("end Events")
    lines.append("")
    lines.append("end FerroUI")
    return "\n".join(lines) + "\n"


def emit_handles(
    classes: list[dict],
    props_out: list[dict],
    events_out: list[dict],
    has_controls: bool,
    has_capture: bool,
) -> str:
    imports = [
        "import FerroUI.Abi.Types",
        "import FerroUI.Abi.Core",
        "import FerroUI.Enums",
        "import FerroUI.Ids",
    ]
    if has_controls:
        imports.append("import FerroUI.Abi.Controls")
    if has_capture:
        imports.append("import FerroUI.Abi.Headless" if has_capture == "headless" else "import FerroUI.Abi.Capture")

    lines = [
        LEAN_HEADER,
        *imports,
        "",
        "/-!",
        "  # FerroUI Zero-Cost Typed Handle Wrappers (Layer 1)",
        "",
        "  `HandleOf (cls : ClassId)` erases at runtime to a single unboxed `UInt64` handle.",
        "  Property/event IDs are constant-folded directly into `@[inline]` bodies so `Props.*`,",
        "  `Events.*`, and `ClassIds.ancestors` exist ONLY in erased `Prop` proofs (0 bytes in binaries).",
        "-/",
        "",
        "namespace FerroUI",
        "",
        "/-- Zero-cost typed wrapper around a 64-bit `FerroHandle` for class `cls`. -/",
        "structure HandleOf (cls : ClassId) where",
        "  raw : Handle",
        "  deriving BEq, Repr, Inhabited",
        "",
        "namespace HandleOf",
        "",
        "def create (cls : ClassId) : IO (HandleOf cls) := do",
        "  let h ← Abi.create cls.toInt64",
        "  if h == 0 then throw (← Abi.lastError)",
        "  pure ⟨h⟩",
        "",
        "@[inline] def retain {cls : ClassId} (h : HandleOf cls) : IO Unit := do",
        "  Abi.check (← Abi.retain h.raw)",
        "",
        "@[inline] def release {cls : ClassId} (h : HandleOf cls) : IO Unit := do",
        "  Abi.check (← Abi.release h.raw)",
        "",
        "@[inline] def addChild {p c : ClassId} (parent : HandleOf p) (child : HandleOf c) : IO Unit := do",
        "  Abi.check (← Abi.addChild parent.raw child.raw)",
        "",
        "@[inline] def removeChild {p c : ClassId} (parent : HandleOf p) (child : HandleOf c) : IO Unit := do",
        "  Abi.check (← Abi.removeChild parent.raw child.raw)",
        "",
        "@[inline] def clearProp {cls : ClassId} {α : Type} {owners : List ClassId} {attached : Bool} (h : HandleOf cls) (p : PropDef α owners attached)",
        "    (_hValid : autoParam (ClassIds.hasProp cls owners attached = true) ClassIds.decideAnchor._auto_1) : IO Unit := do",
        "  Abi.check (← Abi.clear h.raw p.id)",
        "",
        "@[inline] def showWindow {cls : ClassId} (h : HandleOf cls) : IO Unit := do",
        "  Abi.check (← Abi.showWindow h.raw)",
        "",
        "@[inline] def close {cls : ClassId} (h : HandleOf cls) : IO Unit := do",
        "  Abi.check (← Abi.close h.raw)",
        "",
        "@[inline] def focus {cls : ClassId} (h : HandleOf cls) : IO Unit := do",
        "  Abi.check (← Abi.focus h.raw)",
        "",
    ]
    if has_capture:
        lines.extend([
            "@[inline] def capturePng {cls : ClassId} (h : HandleOf cls) (path : String) : IO Unit := do",
            "  Abi.check (← Abi.windowCapturePng h.raw path)",
            "",
        ])
    lines.extend([
        "/-- Zero-cost verified upcast to any ancestor class in the inheritance chain. -/",
        "@[inline] def upcast {cls : ClassId} (h : HandleOf cls) (target : ClassId)",
        "    (_hSub : autoParam (ClassIds.isSubclassOf cls target = true) ClassIds.decideAnchor._auto_1) : HandleOf target :=",
        "  ⟨h.raw⟩",
        "",
        "/-- Typed property accessors (raw constant-folded IDs; compile-time verified via `ClassIds.hasProp`). -/",
        "",
    ])

    for p in props_out:
        pid = p["ident"]
        prop_id_lit = lean_i64(p["id"])
        owners_str = ", ".join(str(x) for x in p["owners"])
        att_str = "true" if p["attached"] else "false"
        cap = pid[:1].upper() + pid[1:]
        ty = p["lean_ty"]
        cat = p["cat"]
        if not p["read_only"]:
            if cat == "number":
                body = f"Abi.check (← Abi.setF64 h.raw ({prop_id_lit}) value)"
            elif cat == "integer":
                body = f"Abi.check (← Abi.setI64 h.raw ({prop_id_lit}) value)"
            elif cat == "bool":
                body = f"Abi.check (← Abi.setBool h.raw ({prop_id_lit}) value)"
            elif cat == "text":
                body = f"Abi.check (← Abi.setStr h.raw ({prop_id_lit}) value)"
            elif cat == "object":
                body = f"Abi.check (← Abi.setHandle h.raw ({prop_id_lit}) value)"
            elif cat == "enum":
                body = f"Abi.check (← Abi.setI64 h.raw ({prop_id_lit}) value.toInt64)"
            else:
                body = f"Abi.check (← Abi.setStr h.raw ({prop_id_lit}) value)"
            lines.append(
                f"@[inline] def set{cap} {{cls : ClassId}} (h : HandleOf cls) (value : {ty}) "
                f"(_hValid : autoParam (ClassIds.hasProp cls [{owners_str}] {att_str} = true) ClassIds.decideAnchor._auto_1) : IO Unit := do "
                f"{body}"
            )
        if cat == "number":
            gbody = f"Abi.getF64Or h.raw ({prop_id_lit}) 0.0"
            rty = "Float"
        elif cat == "integer":
            gbody = f"Abi.getI64Or h.raw ({prop_id_lit}) 0"
            rty = "Int64"
        elif cat == "bool":
            gbody = f"Abi.getBoolOr h.raw ({prop_id_lit}) false"
            rty = "Bool"
        elif cat == "text":
            gbody = f"Abi.getStr h.raw ({prop_id_lit})"
            rty = "String"
        elif cat == "object":
            gbody = f"Abi.getHandle h.raw ({prop_id_lit})"
            rty = "Handle"
        elif cat == "enum":
            gbody = f"do pure ({ty}.ofInt64? (← Abi.getI64Or h.raw ({prop_id_lit}) 0))"
            rty = f"Option {ty}"
        else:
            gbody = f"Abi.getStr h.raw ({prop_id_lit})"
            rty = "String"
        lines.append(
            f"@[inline] def get{cap} {{cls : ClassId}} (h : HandleOf cls) "
            f"(_hValid : autoParam (ClassIds.hasProp cls [{owners_str}] {att_str} = true) ClassIds.decideAnchor._auto_1) : IO ({rty}) := "
            f"{gbody}"
        )

    lines.append("")
    lines.append("/-- Typed event subscriptions and raisers (raw constant-folded IDs; verified via `ClassIds.hasEvent`). -/")
    lines.append("")
    for ev in events_out:
        eid = ev["ident"]
        ev_id_lit = lean_i64(ev["id"])
        owners_str = ", ".join(str(x) for x in ev["owners"])
        epascal = ev["pascal"]
        lines.append(
            f"@[inline] def on{epascal} {{cls : ClassId}} (h : HandleOf cls) (cb : Handle → Int64 → IO Int64) "
            f"(_hValid : autoParam (ClassIds.hasEvent cls [{owners_str}] = true) ClassIds.decideAnchor._auto_1) : IO Int64 := do "
            f"let id ← Abi.subscribe h.raw ({ev_id_lit}) cb; if id < 0 then throw (← Abi.lastError) else pure id"
        )
        if ev["raisable"] and has_controls:
            lines.append(
                f"@[inline] def raise{epascal} {{cls : ClassId}} (h : HandleOf cls) "
                f"(_hValid : autoParam (ClassIds.hasEvent cls [{owners_str}] = true) ClassIds.decideAnchor._auto_1) : IO Unit := do "
                f"Abi.check (← Abi.raise h.raw ({ev_id_lit}))"
            )

    lines.append("")
    lines.append("end HandleOf")
    lines.append("")
    lines.append("/-- Per-class typed handle aliases and constructors. -/")
    lines.append("")
    for cls in classes:
        cname = cls["name"]
        lines.append(f"abbrev {cname} := HandleOf ClassIds.{cname}")
        if cls.get("creatable"):
            lines.append(f"def {cname}.create : IO {cname} := HandleOf.create ClassIds.{cname}")

    lines.append("")
    lines.append("end FerroUI")
    return "\n".join(lines) + "\n"


def emit_builders(classes: list[dict], props_out: list[dict], events_out: list[dict], has_signals: bool) -> str:
    cls_names = {c["name"] for c in classes}
    prop_by_ident = {p["ident"]: p for p in props_out}
    has_text_block = "TextBlock" in cls_names
    has_text_box = "TextBox" in cls_names
    content_prop = prop_by_ident.get("content")
    text_prop = prop_by_ident.get("text")

    text_child_lines = [
        "/-- Place a string literal child inside `rsx!` or `ui!` (e.g. `Button { \"Count\" }`):",
        "    sets `Content` on content controls, `Text` on text controls, or adds a `TextBlock` child. -/",
        "def textChild {cls : ClassId} (b : Builder cls) (s : String) : Builder cls :=",
    ]
    if content_prop:
        text_child_lines.append("  if ClassIds.childrenKind cls == .content then")
        text_child_lines.append(f"    {{ b with attrs := b.attrs.push (.text ({lean_i64(content_prop['id'])}) s) }}")
    else:
        text_child_lines.append("  if false then b")
    if text_prop and (has_text_block or has_text_box):
        cond_parts = []
        if has_text_block:
            cond_parts.append("cls == ClassIds.TextBlock")
        if has_text_box:
            cond_parts.append("cls == ClassIds.TextBox")
        text_child_lines.append(f"  else if {' || '.join(cond_parts)} then")
        text_child_lines.append(f"    {{ b with attrs := b.attrs.push (.text ({lean_i64(text_prop['id'])}) s) }}")
    if has_text_block and text_prop:
        text_child_lines.append("  else")
        text_child_lines.append(
            f"    {{ b with childrenArr := b.childrenArr.push (VNode.element ClassIds.TextBlock.toInt64 0 #[.text ({lean_i64(text_prop['id'])}) s] #[]) }}"
        )
    else:
        text_child_lines.append("  else b")

    imports = [
        "import FerroUI.Abi.Types",
        "import FerroUI.Enums",
        "import FerroUI.Ids",
        "import FerroUI.Frame",
    ]
    if has_signals:
        imports.append("import FerroUI.Signals")
    imports.append("import FerroUI.Handles")

    lines = [
        LEAN_HEADER,
        *imports,
        "",
        "/-!",
        "  # FerroUI Fluent Declarative Builders (Layer 2)",
        "",
        "  Mirrors Rust `ferroui-view` builders (`samples/SevenGuis/Builders`) and backs `rsx!` / `ui!`.",
        "  Property/event IDs are constant-folded directly into `@[inline]` bodies so `Props.*` and",
        "  `Events.*` stay strictly inside erased `Prop` proofs (0 bytes in compiled binaries).",
        "-/",
        "",
        "namespace FerroUI",
        "",
        "structure Builder (cls : ClassId) where",
        "  keyVal : Int64 := 0",
        "  attrs : Array VAttr := #[]",
        "  childrenArr : Array VNode := #[]",
        "",
        "namespace Builder",
        "",
        "@[inline] def of (cls : ClassId) : Builder cls := {}",
        "",
        "@[inline] def key {cls : ClassId} (b : Builder cls) (k : Int64) : Builder cls :=",
        "  { b with keyVal := k }",
        "",
        "@[inline] def keyStr {cls : ClassId} (b : Builder cls) (k : String) : Builder cls :=",
        "  { b with attrs := b.attrs.push (.keyText k) }",
        "",
        "@[inline] def memo {cls : ClassId} (b : Builder cls) (version : Int64) (tagBase : Int64 := 0) : Builder cls :=",
        "  { b with attrs := b.attrs.push (.memo version tagBase) }",
        "",
    ]
    if has_signals:
        lines.extend([
            "@[inline] def bindSlot {cls : ClassId} {α : Type} {owners : List ClassId} {attached : Bool} (b : Builder cls) (p : PropDef α owners attached) (slot : SharedSlot α)",
            "    (_hValid : autoParam (ClassIds.hasProp cls owners attached = true) ClassIds.decideAnchor._auto_1) : Builder cls :=",
            "  { b with attrs := b.attrs.push (.bind p.id slot.slot) }",
            "",
        ])
    lines.extend([
        "@[inline] def child {cls : ClassId} (b : Builder cls) (c : VNode) : Builder cls :=",
        "  { b with childrenArr := b.childrenArr.push c }",
        "",
        "@[inline] def children {cls : ClassId} (b : Builder cls) (cs : Array VNode) : Builder cls :=",
        "  { b with childrenArr := b.childrenArr ++ cs }",
        "",
        "@[inline] def toVNode {cls : ClassId} (b : Builder cls) : VNode :=",
        "  VNode.element cls.toInt64 b.keyVal b.attrs b.childrenArr",
        "",
        "instance {cls : ClassId} : CoeHead (Builder cls) VNode where",
        "  coe := Builder.toVNode",
        "",
    ])
    lines += text_child_lines
    lines.append("")
    lines.append("/-- Typed declarative property builders (raw constant-folded IDs; verified via `ClassIds.hasProp`). -/")
    lines.append("")

    for p in props_out:
        if p["read_only"]:
            continue
        pid = p["ident"]
        prop_id_lit = lean_i64(p["id"])
        owners_str = ", ".join(str(x) for x in p["owners"])
        att_str = "true" if p["attached"] else "false"
        ty = p["lean_ty"]
        cat = p["cat"]
        if cat == "number":
            attr = f".number ({prop_id_lit}) value"
        elif cat == "integer":
            attr = f".integer ({prop_id_lit}) value"
        elif cat == "bool":
            attr = f".bool ({prop_id_lit}) value"
        elif cat == "text":
            attr = f".text ({prop_id_lit}) value"
        elif cat == "enum":
            attr = f".integer ({prop_id_lit}) value.toInt64"
        elif cat == "object":
            attr = f".integer ({prop_id_lit}) value.toInt64"
        else:
            attr = f".text ({prop_id_lit}) value"
        lines.append(
            f"@[inline] def {pid} {{cls : ClassId}} (b : Builder cls) (value : {ty}) "
            f"(_hValid : autoParam (ClassIds.hasProp cls [{owners_str}] {att_str} = true) ClassIds.decideAnchor._auto_1) : Builder cls := "
            f"{{ b with attrs := b.attrs.push ({attr}) }}"
        )

    lines.append("")
    lines.append("/-- Typed declarative event builders (raw constant-folded IDs; verified via `ClassIds.hasEvent`). -/")
    lines.append("")
    for ev in events_out:
        eid = ev["ident"]
        ev_id_lit = lean_i64(ev["id"])
        vp_id_lit = lean_i64(ev["value_prop_id"])
        owners_str = ", ".join(str(x) for x in ev["owners"])
        epascal = ev["pascal"]
        lines.append(
            f"@[inline] def on{epascal} {{cls : ClassId}} (b : Builder cls) (handler : EventHandler) "
            f"(_hValid : autoParam (ClassIds.hasEvent cls [{owners_str}] = true) ClassIds.decideAnchor._auto_1) : Builder cls := "
            f"{{ b with attrs := b.attrs.push (.on ({ev_id_lit}) ({vp_id_lit}) handler) }}"
        )

    lines.append("")
    lines.append("end Builder")
    lines.append("")
    lines.append("/-- Fluent builder entry points (`StackPanel.build`, `Button.build`, ...) for every creatable class. -/")
    lines.append("")
    for cls in classes:
        if cls.get("creatable"):
            cname = cls["name"]
            lines.append(f"abbrev {cname}.build : Builder ClassIds.{cname} := Builder.of ClassIds.{cname}")

    lines.append("")
    lines.append("end FerroUI")
    return "\n".join(lines) + "\n"


def emit_view(has_app_name: bool, has_capture: str | bool, has_signals: bool) -> str:
    """Emit `FerroUI/View.lean` trimmed cleanly to the enabled areas of the selection."""
    src = read_runtime("View.lean", LEAN_HEADER)
    extra_imports: list[str] = []
    if has_app_name:
        extra_imports.append("import FerroUI.Abi.AppName")
    if has_capture == "headless":
        extra_imports.append("import FerroUI.Abi.Headless")
    elif has_capture == "capture":
        extra_imports.append("import FerroUI.Abi.Capture")
    if extra_imports:
        src = src.replace("import FerroUI.Abi.Frames\n", "import FerroUI.Abi.Frames\n" + "\n".join(extra_imports) + "\n", 1)
    if not has_signals:
        # Minimal selections without signals still compile by omitting Signal hooks if needed
        src = src.replace("import FerroUI.Signals\n", "", 1)
    if not has_app_name:
        src = src.replace("  let _ ← Abi.appSetName opts.appName\n", "")
        src = src.replace("  let _ ← Abi.appSetName appName\n", "  let _ := appName\n")
    if not has_capture:
        src = src.replace(
            "def captureWindowPng (win : Handle) (path : String) : IO Unit := do\n  Abi.check (← Abi.windowCapturePng win path)",
            "def captureWindowPng (_win : Handle) (_path : String) : IO Unit := pure ()",
        )
    return src


def read_runtime(rel_path: str, header: str) -> str:
    with open(os.path.join(RUNTIME_DIR, rel_path), encoding="utf-8") as f:
        src = f.read()
    return f"{header}\n{src}"


def generate_files(model: dict, manifest: dict | None = None, pkg_name: str = "ferroui") -> dict[str, str]:
    selection = Selection(model, manifest)
    by_name = {cls["name"]: cls for cls in model["classes"]}
    classes = ordered(model, selection)
    props_out, used_enums = collect_properties(model, selection, classes, by_name)
    events_out = collect_events(model, selection, classes, by_name)

    # Partition all 401 `abi.functions` by canonical area
    by_area: dict[str, list[dict]] = {}
    for fn in model["abi"]["functions"]:
        by_area.setdefault(abi_emit.area_of_fn(fn["name"]), []).append(fn)

    # Determine which ABI areas are active in this build (full = all 26; selection = core + manifest groups)
    if selection.full:
        active_areas = [a for a in abi_emit.AREA_META if a in by_area]
        # Self-verification: 100% of `abi.functions` covered!
        covered = {fn["name"] for a in active_areas for fn in by_area[a]}
        expected = {fn["name"] for fn in model["abi"]["functions"]}
        if covered != expected:
            raise AssertionError(f"Missing ABI functions in Lean 4 generator: {sorted(expected - covered)}")
    else:
        active_areas = ["core"]
        for a in abi_emit.AREA_META:
            if a == "core":
                continue
            if a in selection.groups and a in by_area:
                active_areas.append(a)
        if "capture" in selection.groups and "headless" not in selection.groups:
            active_areas.append("capture")
        if manifest and (manifest.get("markup") or manifest.get("enable_markup")):
            if "markup" not in active_areas:
                active_areas.append("markup")

    has_frames = "frames" in active_areas
    has_signals = "signals" in active_areas
    has_controls = "controls" in active_areas
    has_app_name = "app-name" in active_areas
    has_capture: str | bool = "headless" if "headless" in active_areas else ("capture" if "capture" in active_areas else False)

    register_entries = [] if selection.full else [
        cls["entry"] for cls in model["classes"]
        if cls.get("entry") and selection.cls(cls)
    ]

    files: dict[str, str] = {
        "lean-toolchain": LEAN_TOOLCHAIN,
        "c/ferro_shim_common.h": read_runtime(os.path.join("c", "ferro_shim_common.h"), C_HEADER),
        "c/ferro_shim_common.c": read_runtime(os.path.join("c", "ferro_shim_common.c"), C_HEADER),
        "FerroUI/Abi/Types.lean": abi_emit.emit_abi_types(model, selection.fingerprint),
        "FerroUI/Abi/Constants.lean": abi_emit.emit_abi_constants(model),
    }

    c_stems: list[str] = ["common"]
    area_mods: list[str] = []

    for area in active_areas:
        mod_name, stem = abi_emit.AREA_META[area]
        if area == "capture":
            # `capture` extends `ferro_window_capture_png` and `ferro_window_compare_frame` without headless
            fns = [fn for fn in by_area.get("headless", [])
                   if fn["name"] in ("ferro_window_capture_png", "ferro_window_compare_frame")]
        else:
            fns = by_area.get(area, [])
        c_src, lean_src = abi_emit.emit_area_pair(
            area,
            fns,
            model,
            register_entries=register_entries if area == "core" else None,
        )
        files[f"c/ferro_shim_{stem}.c"] = c_src
        files[f"FerroUI/Abi/{mod_name}.lean"] = lean_src
        c_stems.append(stem)
        area_mods.append(mod_name)

    # Model format 2 (`c_model_v2`): showcase in full, or manifest `functions` / `generated_areas`
    v2_pair = abi_emit.emit_model_v2(Path(ROOT), model, manifest)
    has_generated = v2_pair is not None
    if v2_pair is not None:
        v2_c, v2_lean = v2_pair
        files["c/ferro_shim_generated.c"] = v2_c
        files["FerroUI/Generated.lean"] = v2_lean
        c_stems.append("generated")

    files["lakefile.lean"] = emit_lakefile(c_stems, pkg_name=pkg_name)
    files["FerroUI/Abi.lean"] = emit_abi_umbrella(area_mods, has_generated)
    files["FerroUI/Enums.lean"] = emit_enums(model, used_enums)
    files["FerroUI/Ids.lean"] = emit_ids(classes, by_name, props_out, events_out)
    if has_frames:
        files["FerroUI/Frame.lean"] = read_runtime("Frame.lean", LEAN_HEADER)
    if has_signals:
        files["FerroUI/Signals.lean"] = read_runtime("Signals.lean", LEAN_HEADER)
    if has_controls:
        files["FerroUI/Controls.lean"] = read_runtime("Controls.lean", LEAN_HEADER)
    files["FerroUI/Handles.lean"] = emit_handles(classes, props_out, events_out, has_controls, has_capture)
    if has_frames:
        files["FerroUI/Builders.lean"] = emit_builders(classes, props_out, events_out, has_signals)
        files["FerroUI/View.lean"] = emit_view(has_app_name, has_capture, has_signals)
        files["FerroUI/Syntax.lean"] = read_runtime("Syntax.lean", LEAN_HEADER)
    if has_frames and has_signals:
        files["FerroUI/Verified.lean"] = read_runtime("Verified.lean", LEAN_HEADER)
    files["FerroUI.lean"] = emit_umbrella(has_frames, has_signals, has_controls, has_generated)

    return files


def generate(model: dict, manifest: dict | None = None) -> str:
    """Convenience helper returning the primary `FerroUI/Abi/Core.lean` text."""
    return generate_files(model, manifest)["FerroUI/Abi/Core.lean"]


def targets(selected: str | None = None) -> list[tuple[str, str | None]]:
    if selected:
        return [(os.path.join(os.path.dirname(os.path.abspath(selected)), "ferroui"), selected)]
    return [(OUT, None)] + [
        (os.path.join(os.path.dirname(path), "ferroui"), path)
        for path in sorted(glob.glob(SAMPLE_MANIFESTS))
    ]


def _stale_generated_files(directory: str, expected_rel_paths: set[str]) -> list[str]:
    """Find previously @generated files under `directory` that are no longer emitted."""
    if not os.path.isdir(directory):
        return []
    extras: list[str] = []
    for root_dir, dirs, filenames in os.walk(directory):
        dirs[:] = [d for d in dirs if d != ".lake"]
        for fname in filenames:
            full = os.path.join(root_dir, fname)
            rel = os.path.relpath(full, directory).replace(os.sep, "/")
            if rel in expected_rel_paths:
                continue
            if not rel.endswith((".lean", ".c", ".h")):
                continue
            try:
                with open(full, encoding="utf-8") as f:
                    head = f.readline()
                if "@generated" in head:
                    extras.append(rel)
            except OSError:
                pass
    return sorted(extras)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.split("\n", maxsplit=1)[0])
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--select", help="a manifest (ferroui.json): write its selection beside it, in ferroui/")
    options = parser.parse_args()

    with open(MODEL, encoding="utf-8") as file:
        model = json.load(file)

    stale = False
    for directory, manifest_path in targets(options.select):
        manifest = None
        pkg_name = "ferroui"
        if manifest_path:
            with open(manifest_path, encoding="utf-8") as file:
                manifest = json.load(file)
            pkg_name = "ferroui_sel"
        files = generate_files(model, manifest, pkg_name=pkg_name)
        expected_set = set(files.keys())

        for extra_rel in _stale_generated_files(directory, expected_set):
            extra_path = os.path.join(directory, extra_rel)
            if options.check:
                print(f"stale extra: {os.path.relpath(extra_path, ROOT)}")
                stale = True
            else:
                os.remove(extra_path)
                print(f"removed stale {os.path.relpath(extra_path, ROOT)}")

        for rel_path, content in sorted(files.items()):
            out_path = os.path.join(directory, rel_path)
            current = None
            if os.path.exists(out_path):
                with open(out_path, encoding="utf-8") as file:
                    current = file.read()
            if current == content:
                continue
            if options.check:
                print(f"stale: {os.path.relpath(out_path, ROOT)}")
                stale = True
                continue
            os.makedirs(os.path.dirname(out_path), exist_ok=True)
            with open(out_path, "w", encoding="utf-8", newline="\n") as file:
                file.write(content)
            print(f"wrote {os.path.relpath(out_path, ROOT)} ({len(content.encode('utf-8'))} bytes)")
    if stale:
        sys.exit(1)


if __name__ == "__main__":
    main()
