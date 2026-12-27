#!/usr/bin/env python3
"""Scope .github/workflows/capi.yml jobs to the changed binding(s) on pull requests.

When a pull request touches the C ABI crates, headers, API model, shared scripts,
C samples, or the workflow itself, every job runs (`scope_all=true`).

When a pull request touches only one or more language bindings (their generated
trees under `bindings/<lang>/`, generator `scripts/generate_<lang>_bindings.py`,
samples under `samples/CApi/<lang>/`, or docs/tests), only the fast gates
(`quality`, `size`, `coverage`) and the build/test jobs that actually exercise
those language(s) run.
"""

import argparse
import os
import sys

BINDINGS = ("cpp", "go", "dart", "csharp", "python", "swift", "zig", "osprey", "lean4", "blood")

# Files that never require running every C ABI platform job on their own.
BENIGN_PREFIXES = (
    "docs/",
    "formal/",
)
BENIGN_EXACT = {
    "bindings/README.md",
    "scripts/test_generate_bindings.py",
    "CONTRIBUTING.md",
}

LANGUAGE_RULES = {
    "cpp": (
        ("bindings/cpp/", "samples/CApi/cpp/"),
        {"scripts/generate_cpp_bindings.py"},
    ),
    "go": (
        ("bindings/go/", "samples/CApi/go/"),
        {"scripts/generate_go_bindings.py"},
    ),
    "dart": (
        ("bindings/dart/", "samples/CApi/dart/"),
        {"scripts/generate_dart_bindings.py"},
    ),
    "csharp": (
        ("bindings/csharp/", "bindings/avalonia/", "samples/CApi/csharp/"),
        {"scripts/generate_csharp_bindings.py"},
    ),
    "python": (
        ("bindings/python/", "samples/CApi/python/"),
        {"scripts/generate_python_bindings.py"},
    ),
    "swift": (
        ("bindings/swift/", "samples/CApi/swift/"),
        {"scripts/generate_swift_bindings.py"},
    ),
    "zig": (
        ("bindings/zig/", "samples/CApi/zig/"),
        {"scripts/generate_zig_bindings.py"},
    ),
    "osprey": (
        ("bindings/osprey/", "samples/CApi/osprey/", "samples/CApi/osprey-bindings/"),
        {"scripts/generate_osprey_bindings.py"},
    ),
    "lean4": (
        ("bindings/lean4/", "samples/CApi/lean4/"),
        {"scripts/generate_lean4_bindings.py", "scripts/capi/lean4_abi_emit.py"},
    ),
    "blood": (
        ("bindings/blood/", "samples/CApi/blood/"),
        {"scripts/generate_blood_bindings.py", "scripts/capi/blood_abi_emit.py", "workspace.blood"},
    ),
}


def classify_file(path):
    """Return a language name, 'benign', or 'all'."""
    for lang, (prefixes, exact) in LANGUAGE_RULES.items():
        if path in exact or any(path.startswith(p) for p in prefixes):
            return lang
    if path in BENIGN_EXACT or any(path.startswith(p) for p in BENIGN_PREFIXES) or path.endswith(".md"):
        return "benign"
    return "all"


def decide(files, event="pull_request", complete=True):
    """Return the dictionary of boolean outputs for capi.yml's gate job."""
    all_on = {
        "scope_all": True,
        "run_abi": True,
        "run_sample_linux": True,
        "run_sample_macos": True,
        "run_hosts": True,
        "run_hosts_browser": True,
        "run_headless_windows": True,
    }
    for lang in BINDINGS:
        all_on[f"scope_{lang}"] = True

    if event != "pull_request" or not complete or not files:
        return all_on

    touched_langs = set()
    for path in files:
        kind = classify_file(path)
        if kind == "all":
            return all_on
        if kind != "benign":
            touched_langs.add(kind)

    out = {
        "scope_all": False,
        "run_abi": bool(touched_langs & {"cpp", "python", "swift", "csharp"}),
        "run_sample_linux": bool(touched_langs & {"cpp", "python", "swift", "zig", "go", "dart", "csharp", "blood"}),
        "run_sample_macos": bool(touched_langs & {"osprey"}),
        "run_hosts": False,
        "run_hosts_browser": False,
        "run_headless_windows": False,
    }
    for lang in BINDINGS:
        out[f"scope_{lang}"] = lang in touched_langs
    return out


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--files", required=True, help="Changed files, one per line ('-' for stdin)")
    parser.add_argument("--event", default="pull_request", help="github.event_name")
    parser.add_argument("--incomplete", action="store_true", help="File list is truncated/incomplete")
    parser.add_argument("--output", help="Path to $GITHUB_OUTPUT")
    parser.add_argument("--summary", help="Path to $GITHUB_STEP_SUMMARY")
    args = parser.parse_args()

    handle = sys.stdin if args.files == "-" else open(args.files, encoding="utf-8")
    files = sorted({line.strip() for line in handle if line.strip()})
    if handle is not sys.stdin:
        handle.close()

    result = decide(files, event=args.event, complete=not args.incomplete)
    lines = [f"{k}={'true' if v else 'false'}" for k, v in result.items()]
    print("\n".join(lines))
    if args.output:
        with open(args.output, "a", encoding="utf-8") as fh:
            fh.write("\n".join(lines) + "\n")
    if args.summary:
        active = [k for k, v in result.items() if v]
        with open(args.summary, "a", encoding="utf-8") as fh:
            fh.write(
                f"### C ABI workflow scope ({len(files)} changed files)\n\n"
                f"Active scopes/jobs: `{'`, `'.join(active) if active else 'fast gates only'}`\n"
            )


if __name__ == "__main__":
    main()
