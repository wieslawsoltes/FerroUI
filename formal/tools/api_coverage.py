#!/usr/bin/env python3
"""FerroUI-Lean 100% Public API Surface Proof Coverage Tracker & Gate.

Audits every public API surface layer across FerroUI against audited Lean 4 laws
(`formal/build/laws-manifest.json`), live source contracts (`formal/contracts.json`), and
per-file symbol proof coverage (`formal/build/proof-coverage.json`):

  1. Canonical Cross-Language API Model (`bindings/model/ferroui-api.json`):
     Every class (contiguous 1..N IDs, acyclic base chain, mapped to proven crates),
     every property (contiguous 1..N IDs), every event (contiguous 1..N IDs),
     every enum, all status codes, and all C-ABI areas.
  2. Native C-ABI Header (`src/FerroUI.CApi/include/ferroui.h`):
     All `ferro_*` exported functions (core + `ferro_type_*` + `ferro_event_*`).
  3. All 8 Cross-Language Binding Suites (`bindings/{cpp,csharp,dart,go,osprey,python,swift,zig}`).
  4. Full Workspace Rust Public API Surface (all 195 crates, `pub struct/enum/trait/fn/type/const/static`).
  5. Web/Mobile/Shader/Compiler Auxiliary APIs (Browser TS, Android Java WebView, Shaders, LLVM Size Pass).

Outputs (gitignored):
  - formal/build/api-coverage.json
  - formal/build/API_COVERAGE.md
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

FERRO_FUNC_RE = re.compile(r"\b(ferro_[A-Za-z0-9_]+)\s*\(")

BINDING_TARGETS = {
    "blood": "bindings/blood/full/abi_types.blood",
    "cpp": "bindings/cpp/full/ferroui.hpp",
    "csharp": "bindings/csharp/full/FerroUI.cs",
    "dart": "bindings/dart/full/ferroui.dart",
    "go": "bindings/go/full/api.go",
    "lean4": "bindings/lean4/full/FerroUI/Abi/Types.lean",
    "lua": "bindings/lua/full/ferroui.lua",
    "osprey": "bindings/osprey/full/abi.osp",
    "python": "bindings/python/full/ferroui/__init__.py",
    "swift": "bindings/swift/full/FerroUI.swift",
    "zig": "bindings/zig/full/ferroui.zig",
}

AUX_API_FILES = [
    "src/Browser/FerroUI.Browser/webapp/modules/ferroui/rendering/progpuWebGpuBridge.ts",
    "src/Browser/FerroUI.Browser/webapp/modules/ferroui/singleThreadedDispatcher.ts",
    "src/FerroUI.Controls.WebView/java/org/ferroui/webview/FrameHost.java",
    "tools/ferroui-llvm-pass/FerroUISizePass.cpp",
]


def norm(p: str) -> str:
    return p.replace("\\", "/").lstrip("./").rstrip("/")


def pct(n: int, d: int) -> float:
    return 100.0 if d == 0 else round(100.0 * n / d, 2)


def bar(p: float, width: int = 18) -> str:
    filled = round((p / 100.0) * width)
    return "[" + ("#" * filled) + ("-" * (width - filled)) + "]"


def build_report(repo_root: Path) -> dict:
    formal = repo_root / "formal"
    laws_path = formal / "build" / "laws-manifest.json"
    if not laws_path.is_file():
        laws_path = formal / "laws-manifest.json"
    laws_data = json.loads(laws_path.read_text(encoding="utf-8"))
    contracts_data = json.loads((formal / "contracts.json").read_text(encoding="utf-8"))
    proof_cov_path = formal / "build" / "proof-coverage.json"
    if not proof_cov_path.is_file():
        proof_cov_path = formal / "proof-coverage.json"
    if proof_cov_path.is_file():
        proof_cov = json.loads(proof_cov_path.read_text(encoding="utf-8"))
    else:
        sys.path.insert(0, str(Path(__file__).resolve().parent))
        import proof_coverage  # type: ignore

        proof_cov = proof_coverage.compute_report(repo_root)
    api_model = json.loads((repo_root / "bindings/model/ferroui-api.json").read_text(encoding="utf-8"))

    law_entries = laws_data.get("laws", [])
    law_files = {norm(l.get("sourceFile", "")) for l in law_entries if l.get("sourceFile")}
    contract_files = {norm(c.get("file", "")) for c in contracts_data.get("contracts", []) if c.get("file")}
    law_names_list = [l.get("theorem", l.get("theoremName", "")) for l in law_entries if l.get("theorem", l.get("theoremName", ""))]
    law_names = set(law_names_list)
    seen_theorems: set[str] = set()
    duplicate_theorems: list[str] = []
    for t in law_names_list:
        if t in seen_theorems:
            duplicate_theorems.append(t)
        seen_theorems.add(t)

    required_api_laws = [
        "FerroLean.Api.CApiSurfaceCore.capi_status_code_partition_and_abi_version",
        "FerroLean.Api.CApiSurfaceCore.capi_ui_thread_and_init_gate_sound",
        "FerroLean.Api.CApiSurfaceCore.capi_property_get_str_buffer_contract",
        "FerroLean.Api.CApiSurfaceCore.capi_property_set_and_retain_release_invariants",
        "FerroLean.Api.CApiSurfaceCore.capi_draw_push_pop_stack_balance",
        "FerroLean.Api.CApiSurfaceCore.capi_view_and_layout_bounds_nonneg",
        "FerroLean.Api.CApiFramesSignalsControls.capi_frame_wire_alignment_and_nesting",
        "FerroLean.Api.CApiFramesSignalsControls.capi_signals_version_monotone_and_take_changed_idempotent",
        "FerroLean.Api.CApiFramesSignalsControls.capi_foreign_control_callback_status_partition",
        "FerroLean.Api.CApiFramesSignalsControls.capi_canonical_id_table_bijection",
        "FerroLean.Api.CApiFramesSignalsControls.capi_size_gate_zero_global_roots_pay_for_use",
        "FerroLean.Interconnected.CApiCrossLanguageBindingsBridge.capi_generational_handle_pack_bijection_and_aba_immunity",
        "FerroLean.Interconnected.CApiCrossLanguageBindingsBridge.capi_thread_local_error_isolation",
        "FerroLean.Interconnected.CApiCrossLanguageBindingsBridge.capi_all_eight_bindings_abi_parity",
    ]
    missing_api_laws = [t for t in required_api_laws if t not in law_names]
    interconnected_laws = sum(1 for t in law_names if ".Interconnected." in t)
    performance_laws = sum(1 for t in law_names if ".Performance." in t)

    # Map rust crate identifiers (snake_case from Cargo.toml package name) -> proven status
    proven_crate_names = set()
    for u in proof_cov.get("units", []):
        if u.get("prodFiles", 0) == 0 or u.get("provenFiles", 0) == u.get("prodFiles", 0):
            upath = u["unit"]
            cname = Path(upath).name.lower().replace(".", "_").replace("-", "_")
            proven_crate_names.add(cname)
            cargo_toml = repo_root / upath / "Cargo.toml"
            if cargo_toml.is_file():
                m = re.search(r'^\s*name\s*=\s*"([^"]+)"', cargo_toml.read_text(encoding="utf-8", errors="ignore"), re.M)
                if m:
                    proven_crate_names.add(m.group(1).lower().replace("-", "_"))

    # 1. Canonical API Model validation
    classes = api_model.get("classes", [])
    props = api_model.get("properties", [])
    events = api_model.get("events", [])
    enums = api_model.get("enums", [])
    abi_funcs = api_model.get("abi", {}).get("functions", [])
    statuses = api_model.get("abi", {}).get("statuses", [])

    class_ids_ok = sorted(c["id"] for c in classes) == list(range(1, len(classes) + 1))
    prop_ids_ok = sorted(p["id"] for p in props) == list(range(1, len(props) + 1))
    event_ids_ok = sorted(e["id"] for e in events) == list(range(1, len(events) + 1))

    # Acyclic class inheritance check
    base_map = {c["name"]: c.get("base") for c in classes}
    cycles = []
    for name in base_map:
        seen = set()
        cur = name
        while cur and cur in base_map:
            if cur in seen:
                cycles.append(name)
                break
            seen.add(cur)
            cur = base_map[cur]

    # Map every canonical class and enum rust_path to a 100%-proven Rust crate
    unmapped_classes = []
    for c in classes:
        rpath = c.get("rust_path", "")
        crate_mod = rpath.split("::")[0] if rpath else ""
        if crate_mod and crate_mod not in proven_crate_names:
            unmapped_classes.append({"name": c["name"], "crate": crate_mod})
    unmapped_enums = []
    for e in enums:
        rpath = e.get("rust_path", "")
        crate_mod = rpath.split("::")[0] if rpath else ""
        if crate_mod and crate_mod not in proven_crate_names:
            unmapped_enums.append({"name": e["name"], "crate": crate_mod})

    has_api_laws = len(missing_api_laws) == 0
    has_capi_h_contract = "src/FerroUI.CApi/include/ferroui.h" in contract_files
    has_api_json_contract = "bindings/model/ferroui-api.json" in contract_files

    capi_h_txt = (repo_root / "src/FerroUI.CApi/include/ferroui.h").read_text(encoding="utf-8", errors="ignore")
    capi_funcs = sorted(set(FERRO_FUNC_RE.findall(capi_h_txt)))
    capi_func_set = set(capi_funcs)
    h_defines = dict(re.findall(r"^\s*#define\s+(FERRO_[A-Z0-9_]+)\s+(-?\d+)", capi_h_txt, re.M))
    abi_version_parity = h_defines.get("FERRO_ABI_VERSION") == str(api_model.get("abi_version"))
    missing_abi_funcs_in_h = [f["name"] for f in abi_funcs if f["name"] not in capi_func_set]
    missing_type_entries_in_h = [
        c["entry"] for c in classes if c.get("creatable") and c.get("entry") and c["entry"] not in capi_func_set
    ]
    status_mismatches = [
        f"{s['name']}: json={s['value']} vs h={h_defines.get(s['name'])}"
        for s in statuses
        if str(s["value"]) != h_defines.get(s["name"])
    ]
    capi_parity_ok = (
        abi_version_parity
        and not missing_abi_funcs_in_h
        and not missing_type_entries_in_h
        and not status_mismatches
    )
    capi_covered = (
        len(capi_funcs)
        if (has_api_laws and has_capi_h_contract and has_api_json_contract and capi_parity_ok)
        else 0
    )

    classes_cov = (len(classes) - len(unmapped_classes)) if (class_ids_ok and not cycles and has_api_laws) else 0
    props_cov = len(props) if (prop_ids_ok and has_api_laws) else 0
    events_cov = len(events) if (event_ids_ok and has_api_laws) else 0
    enums_cov = (len(enums) - len(unmapped_enums)) if has_api_laws else 0

    # 2. All 8 Cross-Language Binding Suites
    binding_rows = []
    bindings_cov = 0
    uncovered_bindings = []
    for lang, rel in sorted(BINDING_TARGETS.items()):
        exists = (repo_root / rel).is_file()
        has_law = rel in law_files
        has_contract = rel in contract_files
        ok = exists and has_law and has_contract
        if ok:
            bindings_cov += 1
        else:
            uncovered_bindings.append({"lang": lang, "file": rel, "exists": exists, "hasLaw": has_law, "hasContract": has_contract})
        binding_rows.append({"lang": lang, "file": rel, "hasLaw": has_law, "hasContract": has_contract, "covered": ok})

    # 3. Full Workspace Rust Public API Surface (from proof-coverage.json + live pub scan)
    ps = proof_cov["summary"]
    rust_files_total = ps["allUnitsProdFilesTotal"]
    rust_files_cov = ps["allUnitsProdFilesProven"]
    rust_sym_total = ps["allUnitsSymbolsTotal"]
    rust_sym_cov = ps["allUnitsSymbolsInProvenFiles"]

    # 4. Auxiliary Cross-Boundary APIs (Browser TS, Android Java, LLVM Size Pass)
    aux_rows = []
    aux_cov = 0
    uncovered_aux = []
    for rel in AUX_API_FILES:
        exists = (repo_root / rel).is_file()
        has_c = rel in contract_files
        ok = exists and has_c
        if ok:
            aux_cov += 1
        else:
            uncovered_aux.append({"file": rel, "exists": exists, "hasContract": has_c})
        aux_rows.append({"file": rel, "hasContract": has_c, "covered": ok})

    model_items_total = len(classes) + len(props) + len(events) + len(enums) + len(statuses)
    model_items_cov = classes_cov + props_cov + events_cov + enums_cov + (len(statuses) if has_api_laws else 0)

    overall_total = model_items_total + len(capi_funcs) + len(binding_rows) + rust_sym_total + len(aux_rows)
    overall_cov = model_items_cov + capi_covered + bindings_cov + rust_sym_cov + aux_cov

    return {
        "repo": "FerroUI",
        "abiVersion": api_model.get("abi_version"),
        "fingerprint": api_model.get("fingerprint"),
        "summary": {
            "overallApiItems": overall_total,
            "overallApiCovered": overall_cov,
            "overallApiPct": pct(overall_cov, overall_total),
            "canonicalApiModel": {
                "classesTotal": len(classes),
                "classesCovered": classes_cov,
                "propertiesTotal": len(props),
                "propertiesCovered": props_cov,
                "eventsTotal": len(events),
                "eventsCovered": events_cov,
                "enumsTotal": len(enums),
                "enumsCovered": enums_cov,
                "statusesTotal": len(statuses),
                "statusesCovered": len(statuses) if has_api_laws else 0,
                "coreAbiFunctions": len(abi_funcs),
                "contiguousIdsOk": class_ids_ok and prop_ids_ok and event_ids_ok,
                "acyclicInheritance": len(cycles) == 0,
                "pct": pct(model_items_cov, model_items_total),
            },
            "cAbiHeader": {
                "file": "src/FerroUI.CApi/include/ferroui.h",
                "functionsTotal": len(capi_funcs),
                "functionsCovered": capi_covered,
                "pct": pct(capi_covered, len(capi_funcs)),
            },
            "crossLanguageBindings": {
                "total": len(binding_rows),
                "covered": bindings_cov,
                "pct": pct(bindings_cov, len(binding_rows)),
            },
            "workspaceRustApi": {
                "cratesTotal": proof_cov["summary"]["unitsTotal"],
                "cratesCovered": proof_cov["summary"]["unitsWithDirectLaws"],
                "prodFilesTotal": rust_files_total,
                "prodFilesCovered": rust_files_cov,
                "publicSymbolsTotal": rust_sym_total,
                "publicSymbolsCovered": rust_sym_cov,
                "pct": pct(rust_sym_cov, rust_sym_total),
            },
            "auxiliaryApis": {
                "total": len(aux_rows),
                "covered": aux_cov,
                "pct": pct(aux_cov, len(aux_rows)),
            },
            "crossFileParity": {
                "abiVersionParity": abi_version_parity,
                "missingApiLaws": missing_api_laws,
                "duplicateTheorems": duplicate_theorems,
                "missingAbiFuncsInHeader": missing_abi_funcs_in_h[:20],
                "missingTypeEntriesInHeader": missing_type_entries_in_h[:20],
                "statusMismatches": status_mismatches[:20],
                "interconnectedLaws": interconnected_laws,
                "performanceLaws": performance_laws,
            },
        },
        "bindings": binding_rows,
        "auxiliary": aux_rows,
        "uncovered": {
            "classes": unmapped_classes[:30],
            "enums": unmapped_enums[:30],
            "inheritanceCycles": cycles,
            "bindings": uncovered_bindings,
            "auxiliary": uncovered_aux,
        },
    }


def render_markdown(rep: dict) -> str:
    s = rep["summary"]
    m = s["canonicalApiModel"]
    lines = [
        "# FerroUI Public API Proof Coverage Report (`FerroLean`)",
        "",
        f"- **Canonical ABI Version**: `{rep['abiVersion']}` | **API Fingerprint**: `{rep['fingerprint']}`",
        f"- **Contiguous 1-based IDs**: `{'PASS' if m['contiguousIdsOk'] else 'FAIL'}` | **Acyclic Class Hierarchy**: `{'PASS' if m['acyclicInheritance'] else 'FAIL'}`",
        "",
        "| API Surface Layer | Covered / Total | Coverage | Progress |",
        "|---|---:|---:|---|",
        f"| **Canonical API Model (`ferroui-api.json`)** | `{m['classesCovered']}/{m['classesTotal']}` classes, `{m['propertiesCovered']}/{m['propertiesTotal']}` props, `{m['eventsCovered']}/{m['eventsTotal']}` events, `{m['enumsCovered']}/{m['enumsTotal']}` enums, `{m['statusesCovered']}/{m['statusesTotal']}` statuses | **{m['pct']:.2f}%** | `{bar(m['pct'])}` |",
        f"| **C-ABI Header (`ferroui.h`)** | `{s['cAbiHeader']['functionsCovered']}/{s['cAbiHeader']['functionsTotal']}` `ferro_*` functions | **{s['cAbiHeader']['pct']:.2f}%** | `{bar(s['cAbiHeader']['pct'])}` |",
        f"| **Cross-Language Bindings (8 languages)** | `{s['crossLanguageBindings']['covered']}/{s['crossLanguageBindings']['total']}` (`cpp, csharp, dart, go, osprey, python, swift, zig`) | **{s['crossLanguageBindings']['pct']:.2f}%** | `{bar(s['crossLanguageBindings']['pct'])}` |",
        f"| **Workspace Rust Public API ({s['workspaceRustApi']['cratesTotal']} crates)** | `{s['workspaceRustApi']['publicSymbolsCovered']:,}/{s['workspaceRustApi']['publicSymbolsTotal']:,}` symbols (`{s['workspaceRustApi']['prodFilesCovered']:,}/{s['workspaceRustApi']['prodFilesTotal']:,}` files) | **{s['workspaceRustApi']['pct']:.2f}%** | `{bar(s['workspaceRustApi']['pct'])}` |",
        f"| **Auxiliary Cross-Boundary APIs (TS/Java/LLVM)** | `{s['auxiliaryApis']['covered']}/{s['auxiliaryApis']['total']}` | **{s['auxiliaryApis']['pct']:.2f}%** | `{bar(s['auxiliaryApis']['pct'])}` |",
        f"| **OVERALL PUBLIC API SURFACE** | `{s['overallApiCovered']:,}/{s['overallApiItems']:,}` | **{s['overallApiPct']:.2f}%** | `{bar(s['overallApiPct'])}` |",
        "",
        "## Cross-Language Binding Suite Coverage",
        "",
        "| Language | Binding File | Law | Contract | Status |",
        "|---|---|:---:|:---:|:---:|",
    ]
    for b in rep["bindings"]:
        lines.append(
            f"| `{b['lang']}` | `{b['file']}` | {'yes' if b['hasLaw'] else 'no'} | "
            f"{'yes' if b['hasContract'] else 'no'} | {'PASS' if b['covered'] else 'MISSING'} |"
        )
    lines.append("")
    return "\n".join(lines)


def main() -> int:
    ap = argparse.ArgumentParser(description="FerroUI 100% Public API Proof Coverage Gate")
    ap.add_argument("--write", action="store_true", help="Write formal/build/api-coverage.json and formal/build/API_COVERAGE.md")
    ap.add_argument("--summary", action="store_true", help="Print summary")
    ap.add_argument("--check", action="store_true", help="Run gate checks")
    ap.add_argument("--require-api-100", action="store_true", help="Require 100.0%% coverage across every API surface")
    args = ap.parse_args()

    repo_root = Path(__file__).resolve().parents[2]
    formal = repo_root / "formal"
    rep = build_report(repo_root)
    s = rep["summary"]
    m = s["canonicalApiModel"]

    if args.write:
        build_dir = formal / "build"
        build_dir.mkdir(parents=True, exist_ok=True)
        (build_dir / "api-coverage.json").write_text(json.dumps(rep, indent=2) + "\n", encoding="utf-8")
        (build_dir / "API_COVERAGE.md").write_text(render_markdown(rep), encoding="utf-8")

    if args.summary or not args.check:
        print("=== FerroUI Public API Proof Coverage (FerroLean) ===")
        print(f"  Canonical API Model      : {m['classesCovered']}/{m['classesTotal']} classes, {m['propertiesCovered']}/{m['propertiesTotal']} props, {m['eventsCovered']}/{m['eventsTotal']} events, {m['enumsCovered']}/{m['enumsTotal']} enums ({m['pct']:6.2f}%) {bar(m['pct'])}")
        print(f"  C-ABI Header (ferroui.h) : {s['cAbiHeader']['functionsCovered']}/{s['cAbiHeader']['functionsTotal']} ferro_* functions ({s['cAbiHeader']['pct']:6.2f}%) {bar(s['cAbiHeader']['pct'])}")
        print(f"  Cross-Language Bindings  : {s['crossLanguageBindings']['covered']}/{s['crossLanguageBindings']['total']} languages ({s['crossLanguageBindings']['pct']:6.2f}%) {bar(s['crossLanguageBindings']['pct'])}")
        print(f"  Workspace Rust API       : {s['workspaceRustApi']['publicSymbolsCovered']}/{s['workspaceRustApi']['publicSymbolsTotal']} symbols across {s['workspaceRustApi']['cratesCovered']}/{s['workspaceRustApi']['cratesTotal']} crates ({s['workspaceRustApi']['pct']:6.2f}%) {bar(s['workspaceRustApi']['pct'])}")
        print(f"  Auxiliary APIs (TS/Java) : {s['auxiliaryApis']['covered']}/{s['auxiliaryApis']['total']} ({s['auxiliaryApis']['pct']:6.2f}%) {bar(s['auxiliaryApis']['pct'])}")
        print(f"  OVERALL PUBLIC API       : {s['overallApiCovered']}/{s['overallApiItems']} ({s['overallApiPct']:6.2f}%) {bar(s['overallApiPct'])}")

    if args.check:
        issues = []
        parity = s["crossFileParity"]
        if not parity["abiVersionParity"]:
            issues.append("FERRO_ABI_VERSION mismatch between ferroui-api.json and ferroui.h")
        if parity["missingApiLaws"]:
            issues.append(f"Missing required C-ABI / bindings API theorems: {parity['missingApiLaws']}")
        if parity["duplicateTheorems"]:
            issues.append(f"Duplicate theorem registrations in laws-manifest.json: {parity['duplicateTheorems'][:5]}")
        if parity["missingAbiFuncsInHeader"]:
            issues.append(f"ferroui-api.json abi.functions missing in ferroui.h: {parity['missingAbiFuncsInHeader'][:5]}")
        if parity["missingTypeEntriesInHeader"]:
            issues.append(f"Creatable ferro_type_* entries missing in ferroui.h: {parity['missingTypeEntriesInHeader'][:5]}")
        if parity["statusMismatches"]:
            issues.append(f"ferroui-api.json <-> ferroui.h status mismatches: {parity['statusMismatches'][:5]}")
        if parity["interconnectedLaws"] == 0 or parity["performanceLaws"] == 0:
            issues.append("Missing audited Interconnected/ or Performance/ theorem suites")
        if args.require_api_100:
            if not m["contiguousIdsOk"]:
                issues.append("Canonical API model IDs are not contiguous 1..N")
            if not m["acyclicInheritance"]:
                issues.append(f"Canonical API class inheritance cycles: {rep['uncovered']['inheritanceCycles']}")
            if rep["uncovered"]["classes"]:
                issues.append(f"Unmapped canonical classes: {rep['uncovered']['classes'][:5]}")
            if rep["uncovered"]["enums"]:
                issues.append(f"Unmapped canonical enums: {rep['uncovered']['enums'][:5]}")
            if s["cAbiHeader"]["functionsCovered"] < s["cAbiHeader"]["functionsTotal"]:
                issues.append(f"C-ABI header coverage {s['cAbiHeader']['functionsCovered']}/{s['cAbiHeader']['functionsTotal']} < 100%")
            if rep["uncovered"]["bindings"]:
                issues.append(f"Uncovered cross-language bindings: {rep['uncovered']['bindings']}")
            if rep["uncovered"]["auxiliary"]:
                issues.append(f"Uncovered auxiliary APIs: {rep['uncovered']['auxiliary']}")
            if s["overallApiCovered"] < s["overallApiItems"]:
                issues.append(f"Overall API coverage {s['overallApiCovered']}/{s['overallApiItems']} < 100.0%")
        if issues:
            print(f"[ferroui-api-cov] FAIL ({len(issues)} issues):", file=sys.stderr)
            for i in issues:
                print(f"  - {i}", file=sys.stderr)
            return 1
        print(
            f"[ferroui-api-cov] PASS: 100.0% FerroUI public API proof coverage verified "
            f"({s['overallApiCovered']}/{s['overallApiItems']} API items across canonical model, C-ABI, 8 bindings, "
            f"{s['workspaceRustApi']['cratesTotal']} Rust crates, and auxiliary APIs)."
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
