#!/usr/bin/env python3
"""The C ABI coverage gate (docs/c-abi.md, section 20.4; #2103): reports per-crate coverage of the
public Rust API by the C ABI and fails when any public item has neither a C path (generic or
generated) nor a documented exclusion with a reason in `bindings/model/exclusions.json`, or when
the model, headers or bindings are stale.

    python3 scripts/capi/coverage_gate.py
    python3 scripts/capi/coverage_gate.py --coverage-json target/capi-coverage.json
    python3 scripts/capi/coverage_gate.py --check-stale --markdown-out report.md --json-out report.json

Rules enforced:
- Every public item in every public workspace crate is either reached by the C ABI (`generated` or
  `covered`), intrinsically excluded with a non-empty reason (`excluded`), or accounted for by an
  entry in `bindings/model/exclusions.json` (`items`, `crates`, or `rules`).
- Every entry in `bindings/model/exclusions.json` carries a non-empty `reason`.
- The exclusions file only shrinks: any crate, rule, or item entry matching 0 uncovered items fails
  as stale, and any rule matching more than its `max_items` ceiling fails so new uncovered public
  API cannot enter silently.
- With `--check-stale`, verifies that generated C ABI files, headers, ID tables, the API model,
  the function table, and all 8 language bindings are up to date.
"""

from __future__ import annotations

import argparse
from collections import Counter
from dataclasses import dataclass, field
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
EXCLUSIONS = Path("bindings/model/exclusions.json")

VALID_RULE_STATUSES = frozenset({"exportable", "pending"})
VALID_MATCH_KEYS = frozenset(
    {
        "kind",
        "deprecated",
        "has_cfg",
        "crate",
        "path_prefix",
        "reason_prefix",
        "reason_contains",
        "reason_exact",
    }
)

BINDING_GENERATORS = (
    "scripts/generate_osprey_bindings.py",
    "scripts/generate_cpp_bindings.py",
    "scripts/generate_go_bindings.py",
    "scripts/generate_dart_bindings.py",
    "scripts/generate_csharp_bindings.py",
    "scripts/generate_python_bindings.py",
    "scripts/generate_swift_bindings.py",
    "scripts/generate_zig_bindings.py",
    "scripts/generate_lean4_bindings.py",
    "scripts/generate_lua_bindings.py",
    "scripts/generate_blood_bindings.py",
)


@dataclass
class CrateRow:
    crate: str
    package: str
    dir: str
    items: int
    generated: int
    covered: int
    exportable: int
    pending: int
    excluded: int
    documented: int = 0
    unaccounted: int = 0

    @property
    def c_path(self) -> int:
        return self.generated + self.covered

    @property
    def reached_percent(self) -> str:
        return format_percent(self.c_path, self.items - self.excluded)

    @property
    def exportable_percent(self) -> str:
        return format_percent(self.c_path, self.items - self.excluded - self.documented)


@dataclass
class Evaluation:
    totals: dict[str, int]
    by_kind: dict[str, dict[str, int]]
    crates: list[CrateRow]
    crate_matches: dict[str, int] = field(default_factory=dict)
    rule_matches: dict[str, int] = field(default_factory=dict)
    item_matches: dict[tuple[str, str | None], int] = field(default_factory=dict)
    unaccounted_items: list[dict] = field(default_factory=list)
    problems: list[str] = field(default_factory=list)
    exclusions: dict = field(default_factory=dict)

    @property
    def documented_total(self) -> int:
        return sum(row.documented for row in self.crates)

    @property
    def unaccounted_total(self) -> int:
        return len(self.unaccounted_items)

    @property
    def c_path_total(self) -> int:
        return self.totals["generated"] + self.totals["covered"]

    @property
    def reached_percent(self) -> str:
        return format_percent(self.c_path_total, self.totals["items"] - self.totals["excluded"])

    @property
    def exportable_percent(self) -> str:
        denom = self.totals["items"] - self.totals["excluded"] - self.documented_total
        return format_percent(self.c_path_total, denom)


def format_percent(numerator: int, denominator: int) -> str:
    if denominator <= 0:
        return "100.0"
    return f"{numerator * 100.0 / denominator:.1f}"


def _as_str_list(value: str | list[str]) -> list[str]:
    if isinstance(value, str):
        return [value]
    return list(value)


def validate_exclusions_schema(exclusions: dict) -> list[str]:
    problems: list[str] = []
    if not isinstance(exclusions, dict):
        return ["exclusions.json: top-level value must be a JSON object"]
    if exclusions.get("format") != 1:
        problems.append(f"exclusions.json: expected format 1, got {exclusions.get('format')!r}")

    seen_crates: set[str] = set()
    crates = exclusions.get("crates", [])
    if not isinstance(crates, list):
        problems.append("exclusions.json: `crates` must be an array")
    else:
        for index, entry in enumerate(crates):
            if not isinstance(entry, dict):
                problems.append(f"exclusions.json: crates[{index}] must be an object")
                continue
            name = entry.get("crate")
            reason = entry.get("reason")
            if not isinstance(name, str) or not name.strip():
                problems.append(f"exclusions.json: crates[{index}] is missing a crate name")
            elif name in seen_crates:
                problems.append(f"exclusions.json: duplicate excluded crate `{name}`")
            else:
                seen_crates.add(name)
            if not isinstance(reason, str) or not reason.strip():
                problems.append(f"exclusions.json: excluded crate `{name}` has an empty reason")

    seen_rules: set[str] = set()
    rules = exclusions.get("rules", [])
    if not isinstance(rules, list):
        problems.append("exclusions.json: `rules` must be an array")
    else:
        for index, rule in enumerate(rules):
            if not isinstance(rule, dict):
                problems.append(f"exclusions.json: rules[{index}] must be an object")
                continue
            rule_id = rule.get("id")
            if not isinstance(rule_id, str) or not rule_id.strip():
                problems.append(f"exclusions.json: rules[{index}] is missing an `id`")
                rule_id = f"rules[{index}]"
            elif rule_id in seen_rules:
                problems.append(f"exclusions.json: duplicate rule id `{rule_id}`")
            else:
                seen_rules.add(rule_id)

            status = rule.get("status")
            if status not in VALID_RULE_STATUSES:
                problems.append(
                    f"exclusions.json: rule `{rule_id}` status must be one of {sorted(VALID_RULE_STATUSES)}, got {status!r}"
                )

            reason = rule.get("reason")
            if not isinstance(reason, str) or not reason.strip():
                problems.append(f"exclusions.json: rule `{rule_id}` has an empty reason")

            max_items = rule.get("max_items")
            if not isinstance(max_items, int) or isinstance(max_items, bool) or max_items < 1:
                problems.append(f"exclusions.json: rule `{rule_id}` requires a positive integer `max_items`")

            match = rule.get("match")
            if not isinstance(match, dict) or not match:
                problems.append(f"exclusions.json: rule `{rule_id}` requires a non-empty `match` object")
            else:
                unknown = sorted(set(match) - VALID_MATCH_KEYS)
                if unknown:
                    problems.append(f"exclusions.json: rule `{rule_id}` has unknown match keys: {', '.join(unknown)}")

    seen_items: set[tuple[str, str | None]] = set()
    items = exclusions.get("items", [])
    if not isinstance(items, list):
        problems.append("exclusions.json: `items` must be an array")
    else:
        for index, entry in enumerate(items):
            if not isinstance(entry, dict):
                problems.append(f"exclusions.json: items[{index}] must be an object")
                continue
            path = entry.get("path")
            kind = entry.get("kind")
            reason = entry.get("reason")
            if not isinstance(path, str) or not path.strip():
                problems.append(f"exclusions.json: items[{index}] is missing a `path`")
                continue
            if kind is not None and (not isinstance(kind, str) or not kind.strip()):
                problems.append(f"exclusions.json: item `{path}` has invalid `kind`")
            key = (path, kind)
            if key in seen_items:
                problems.append(f"exclusions.json: duplicate item exclusion `{path}` ({kind or 'any kind'})")
            else:
                seen_items.add(key)
            if not isinstance(reason, str) or not reason.strip():
                problems.append(f"exclusions.json: item `{path}` has an empty reason")

    return problems


def rule_matches(rule: dict, item: dict) -> bool:
    if item.get("status") != rule.get("status"):
        return False
    match = rule["match"]
    for key, expected in match.items():
        if key == "kind":
            if item.get("kind") not in _as_str_list(expected):
                return False
        elif key == "deprecated":
            if bool(item.get("deprecated", False)) != bool(expected):
                return False
        elif key == "has_cfg":
            if bool(item.get("cfg")) != bool(expected):
                return False
        elif key == "crate":
            if item.get("crate") not in _as_str_list(expected):
                return False
        elif key == "path_prefix":
            path = item.get("path", "")
            if not any(path.startswith(prefix) for prefix in _as_str_list(expected)):
                return False
        elif key == "reason_prefix":
            reason = item.get("reason", "")
            if not any(reason.startswith(prefix) for prefix in _as_str_list(expected)):
                return False
        elif key == "reason_contains":
            reason = item.get("reason", "")
            if not any(needle in reason for needle in _as_str_list(expected)):
                return False
        elif key == "reason_exact":
            reason = item.get("reason", "")
            if reason not in _as_str_list(expected):
                return False
    return True


def evaluate_coverage(report: dict, exclusions: dict) -> Evaluation:
    problems = validate_exclusions_schema(exclusions)

    crate_rows: list[CrateRow] = []
    crate_by_name: dict[str, CrateRow] = {}
    for entry in report.get("crates", []):
        row = CrateRow(
            crate=entry["crate"],
            package=entry.get("package", entry["crate"]),
            dir=entry.get("dir", ""),
            items=int(entry["items"]),
            generated=int(entry["generated"]),
            covered=int(entry["covered"]),
            exportable=int(entry["exportable"]),
            pending=int(entry["pending"]),
            excluded=int(entry["excluded"]),
        )
        crate_rows.append(row)
        crate_by_name[row.crate] = row

    totals = {
        "items": int(report["totals"]["items"]),
        "generated": int(report["totals"]["generated"]),
        "covered": int(report["totals"]["covered"]),
        "exportable": int(report["totals"]["exportable"]),
        "pending": int(report["totals"]["pending"]),
        "excluded": int(report["totals"]["excluded"]),
    }

    evaluation = Evaluation(
        totals=totals,
        by_kind=dict(report.get("by_kind", {})),
        crates=crate_rows,
        problems=problems,
        exclusions=exclusions,
    )
    if problems:
        return evaluation

    for missing in report.get("excluded_without_reason", []):
        problems.append(
            f"intrinsic exclusion without reason: {missing.get('kind')} {missing.get('path')} ({missing.get('crate')})"
        )

    excluded_crates = {entry["crate"]: entry for entry in exclusions.get("crates", [])}
    rules = list(exclusions.get("rules", []))
    explicit_items: dict[tuple[str, str | None], dict] = {
        (entry["path"], entry.get("kind")): entry for entry in exclusions.get("items", [])
    }

    crate_matches: dict[str, int] = {name: 0 for name in excluded_crates}
    rule_matches_count: dict[str, int] = {rule["id"]: 0 for rule in rules}
    rule_samples: dict[str, list[str]] = {rule["id"]: [] for rule in rules}
    rule_crates: dict[str, Counter[str]] = {rule["id"]: Counter() for rule in rules}
    item_matches: dict[tuple[str, str | None], int] = {key: 0 for key in explicit_items}
    unaccounted: list[dict] = []

    for item in report.get("uncovered", []):
        crate_name = item["crate"]
        path = item["path"]
        kind = item["kind"]
        row = crate_by_name.get(crate_name)

        matched = False
        for key in ((path, kind), (path, None)):
            if key in explicit_items:
                item_matches[key] += 1
                matched = True
                break

        if not matched and crate_name in excluded_crates:
            crate_matches[crate_name] += 1
            matched = True

        if not matched:
            for rule in rules:
                if rule_matches(rule, item):
                    rule_id = rule["id"]
                    rule_matches_count[rule_id] += 1
                    rule_crates[rule_id][crate_name] += 1
                    if len(rule_samples[rule_id]) < 5:
                        rule_samples[rule_id].append(f"{kind} {path}")
                    matched = True
                    break

        if matched:
            if row is not None:
                row.documented += 1
        else:
            unaccounted.append(item)
            if row is not None:
                row.unaccounted += 1

    evaluation.crate_matches = crate_matches
    evaluation.rule_matches = rule_matches_count
    evaluation.item_matches = item_matches
    evaluation.unaccounted_items = unaccounted

    # Unaccounted public items: neither C path nor exclusion.
    for item in unaccounted[:25]:
        reason = item.get("reason") or "no exclusion rule matched"
        problems.append(
            f"uncovered item without C path or exclusion: [{item['status']}] {item['kind']} {item['path']} ({reason}); "
            "give it a C path via ferroui-capi-gen or add an entry with a reason to bindings/model/exclusions.json"
        )
    if len(unaccounted) > 25:
        problems.append(f"... and {len(unaccounted) - 25} more uncovered items without a C path or exclusion")

    # Stale exclusions: the file only shrinks.
    for crate_name, count in crate_matches.items():
        if crate_name not in crate_by_name:
            problems.append(f"stale excluded crate `{crate_name}`: crate not found in workspace")
        elif count == 0:
            problems.append(f"stale excluded crate `{crate_name}`: matches 0 uncovered items; remove it from exclusions.json")

    for (path, kind), count in item_matches.items():
        if count == 0:
            label = f"{kind} {path}" if kind else path
            problems.append(f"stale item exclusion `{label}`: matches 0 uncovered items; remove it from exclusions.json")

    for rule in rules:
        rule_id = rule["id"]
        count = rule_matches_count[rule_id]
        max_items = rule["max_items"]
        if count == 0:
            problems.append(f"stale exclusion rule `{rule_id}`: matches 0 uncovered items; remove it from exclusions.json")
        elif count > max_items:
            top_crates = ", ".join(f"{name}={n}" for name, n in rule_crates[rule_id].most_common(4))
            samples = ", ".join(rule_samples[rule_id])
            problems.append(
                f"exclusion rule `{rule_id}` grew above max_items ({count} > {max_items}; top crates: {top_crates}; "
                f"samples: {samples}): give new public items a C path or add explicit `items` entries with reasons in "
                "bindings/model/exclusions.json"
            )

    return evaluation


def render_markdown(evaluation: Evaluation) -> str:
    t = evaluation.totals
    lines = [
        "# C ABI Coverage Report",
        "",
        "| Metric | Count |",
        "| --- | ---: |",
        f"| Public API items (all public crates) | {t['items']:,} |",
        f"| Reached by generated C ABI (`generated`) | {t['generated']:,} |",
        f"| Reached by generic/hand-written C ABI (`covered`) | {t['covered']:,} |",
        f"| Total with C ABI path (`generated + covered`) | {evaluation.c_path_total:,} |",
        f"| Intrinsic C-boundary exclusions (`excluded`) | {t['excluded']:,} |",
        f"| Documented exclusions (`bindings/model/exclusions.json`) | {evaluation.documented_total:,} |",
        f"| Unaccounted public items | {evaluation.unaccounted_total:,} |",
        f"| Raw C-path reach (`(generated + covered) / (items - excluded)`) | {evaluation.reached_percent}% |",
        f"| Exportable surface coverage (excluding documented exclusions) | {evaluation.exportable_percent}% |",
        "",
    ]

    excluded_crates = evaluation.exclusions.get("crates", [])
    if excluded_crates:
        lines += [
            "## Excluded crates (`bindings/model/exclusions.json`)",
            "",
            "| Crate | Uncovered items | Reason |",
            "| --- | ---: | --- |",
        ]
        for entry in excluded_crates:
            name = entry["crate"]
            lines.append(f"| `{name}` | {evaluation.crate_matches.get(name, 0):,} | {entry['reason']} |")
        lines.append("")

    rules = evaluation.exclusions.get("rules", [])
    if rules:
        lines += [
            "## Exclusion rules (`bindings/model/exclusions.json`)",
            "",
            "| Rule | Status | Matched | Cap | Reason |",
            "| --- | --- | ---: | ---: | --- |",
        ]
        for rule in rules:
            rule_id = rule["id"]
            lines.append(
                f"| `{rule_id}` | `{rule['status']}` | {evaluation.rule_matches.get(rule_id, 0):,} | "
                f"{rule['max_items']:,} | {rule['reason']} |"
            )
        lines.append("")

    explicit_items = evaluation.exclusions.get("items", [])
    if explicit_items:
        lines += [
            "## Explicit item exclusions (`bindings/model/exclusions.json`)",
            "",
            "| Path | Kind | Reason |",
            "| --- | --- | --- |",
        ]
        for entry in explicit_items:
            lines.append(f"| `{entry['path']}` | `{entry.get('kind') or '*'}` | {entry['reason']} |")
        lines.append("")

    lines += [
        "## Per-crate coverage",
        "",
        "| Crate | Items | Generated | Covered | Excluded | Documented | Unaccounted | C-path | Exportable |",
        "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |",
    ]
    for row in sorted(evaluation.crates, key=lambda r: r.crate):
        lines.append(
            f"| `{row.crate}` | {row.items:,} | {row.generated:,} | {row.covered:,} | {row.excluded:,} | "
            f"{row.documented:,} | {row.unaccounted:,} | {row.reached_percent}% | {row.exportable_percent}% |"
        )
    lines.append(
        f"| **total** | **{t['items']:,}** | **{t['generated']:,}** | **{t['covered']:,}** | **{t['excluded']:,}** | "
        f"**{evaluation.documented_total:,}** | **{evaluation.unaccounted_total:,}** | "
        f"**{evaluation.reached_percent}%** | **{evaluation.exportable_percent}%** |"
    )
    lines.append("")
    return "\n".join(lines)


def render_json(evaluation: Evaluation) -> dict:
    return {
        "format": 1,
        "ok": not evaluation.problems,
        "totals": {
            **evaluation.totals,
            "c_path": evaluation.c_path_total,
            "documented_exclusions": evaluation.documented_total,
            "unaccounted": evaluation.unaccounted_total,
            "reached_percent": evaluation.reached_percent,
            "exportable_percent": evaluation.exportable_percent,
        },
        "by_kind": evaluation.by_kind,
        "exclusions": {
            "crates": [
                {
                    "crate": entry["crate"],
                    "matched": evaluation.crate_matches.get(entry["crate"], 0),
                    "reason": entry["reason"],
                }
                for entry in evaluation.exclusions.get("crates", [])
            ],
            "rules": [
                {
                    "id": rule["id"],
                    "status": rule["status"],
                    "matched": evaluation.rule_matches.get(rule["id"], 0),
                    "max_items": rule["max_items"],
                    "reason": rule["reason"],
                }
                for rule in evaluation.exclusions.get("rules", [])
            ],
            "items": [
                {
                    "path": entry["path"],
                    "kind": entry.get("kind"),
                    "matched": evaluation.item_matches.get((entry["path"], entry.get("kind")), 0),
                    "reason": entry["reason"],
                }
                for entry in evaluation.exclusions.get("items", [])
            ],
        },
        "crates": [
            {
                "crate": row.crate,
                "package": row.package,
                "dir": row.dir,
                "items": row.items,
                "generated": row.generated,
                "covered": row.covered,
                "c_path": row.c_path,
                "exportable": row.exportable,
                "pending": row.pending,
                "excluded": row.excluded,
                "documented_exclusions": row.documented,
                "unaccounted": row.unaccounted,
                "reached_percent": row.reached_percent,
                "exportable_percent": row.exportable_percent,
            }
            for row in sorted(evaluation.crates, key=lambda r: r.crate)
        ],
        "problems": evaluation.problems,
    }


def run_generator_coverage(root: Path, output_json: Path) -> None:
    cargo = os.environ.get("CARGO", "cargo")
    command = [
        cargo,
        "run",
        "--locked",
        "--quiet",
        "--profile",
        "fast-release",
        "-p",
        "ferroui-capi-gen",
        "--",
        "coverage",
        "--root",
        str(root),
        "--json",
        str(output_json),
    ]
    result = subprocess.run(command, cwd=root, text=True, capture_output=True)
    if result.returncode != 0:
        raise SystemExit(f"{' '.join(command)} failed:\n{result.stdout}\n{result.stderr}")


def check_staleness(root: Path, summary_path: Path | None) -> list[str]:
    problems: list[str] = []
    cargo = os.environ.get("CARGO", "cargo")
    python = sys.executable

    with tempfile.TemporaryDirectory(prefix="ferroui-capi-stale-") as tmp:
        summary = summary_path if summary_path is not None else Path(tmp) / "api-summary.json"
        steps: list[tuple[str, list[str]]] = [
            (
                "generated C ABI headers, crates and ID tables",
                [
                    cargo,
                    "run",
                    "--locked",
                    "--quiet",
                    "--profile",
                    "fast-release",
                    "-p",
                    "ferroui-capi-gen",
                    "--",
                    "extract",
                    "--root",
                    str(root),
                    "--check",
                    "--summary",
                    str(summary),
                ],
            ),
            (
                "API model (bindings/model/ferroui-api.json and api_ids.rs)",
                [python, str(root / "scripts/generate_api_model.py"), "--check", "--summary", str(summary)],
            ),
            (
                "C ABI function table (api_table.rs)",
                [python, str(root / "scripts/capi/generate_api_table.py"), "--check"],
            ),
        ]
        for script in BINDING_GENERATORS:
            steps.append((script, [python, str(root / script), "--check"]))

        for label, command in steps:
            result = subprocess.run(command, cwd=root, text=True, capture_output=True)
            if result.returncode != 0:
                detail = (result.stderr or result.stdout).strip().splitlines()
                tail = " | ".join(detail[-4:]) if detail else f"exit code {result.returncode}"
                problems.append(f"stale {label}: {tail}")
    return problems


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--root", default=str(ROOT), help="the checkout (default: the one of this script)")
    parser.add_argument("--coverage-json", type=Path, help="precomputed JSON from `ferroui-capi-gen coverage --json`")
    parser.add_argument("--exclusions", type=Path, help="path to exclusions.json (default: bindings/model/exclusions.json)")
    parser.add_argument("--markdown-out", type=Path, help="write the per-crate Markdown report to this file")
    parser.add_argument("--json-out", type=Path, help="write the per-crate JSON report to this file")
    parser.add_argument("--check-stale", action="store_true", help="also verify model, headers, function table and bindings are up to date")
    parser.add_argument("--summary", type=Path, help="optional summary path to pass through when --check-stale runs")
    options = parser.parse_args()

    root = Path(options.root).resolve()
    exclusions_path = options.exclusions or (root / EXCLUSIONS)
    exclusions = json.loads(exclusions_path.read_text(encoding="utf-8"))

    if options.coverage_json is not None:
        raw_report = json.loads(options.coverage_json.read_text(encoding="utf-8"))
    else:
        with tempfile.TemporaryDirectory(prefix="ferroui-capi-cov-") as tmp:
            cov_path = Path(tmp) / "coverage.json"
            run_generator_coverage(root, cov_path)
            raw_report = json.loads(cov_path.read_text(encoding="utf-8"))

    evaluation = evaluate_coverage(raw_report, exclusions)
    if options.check_stale:
        evaluation.problems.extend(check_staleness(root, options.summary))

    if options.markdown_out is not None:
        options.markdown_out.parent.mkdir(parents=True, exist_ok=True)
        options.markdown_out.write_text(render_markdown(evaluation), encoding="utf-8")

    if options.json_out is not None:
        options.json_out.parent.mkdir(parents=True, exist_ok=True)
        options.json_out.write_text(json.dumps(render_json(evaluation), indent=2) + "\n", encoding="utf-8")

    print(
        f"C ABI coverage gate: {len(evaluation.crates)} crates, "
        f"{evaluation.c_path_total}/{evaluation.totals['items'] - evaluation.totals['excluded']} C-path "
        f"({evaluation.reached_percent}%), "
        f"{evaluation.documented_total} documented exclusions, "
        f"{evaluation.unaccounted_total} unaccounted ({evaluation.exportable_percent}% exportable), "
        f"{len(evaluation.problems)} problems"
    )
    for problem in evaluation.problems:
        print(f"  {problem}")
    return 1 if evaluation.problems else 0


if __name__ == "__main__":
    sys.exit(main())
