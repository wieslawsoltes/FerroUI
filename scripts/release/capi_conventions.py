#!/usr/bin/env python3
"""The conventions of the C ABI and its hand-written core (docs/c-abi.md, section 20; #2109).

    python3 scripts/release/capi_conventions.py            # the header, the model, the core
    python3 scripts/release/capi_conventions.py --list     # every finding, baseline included

Lints every declaration of the header the ABI is generated into (`src/FerroUI.CApi/include/ferroui.h`),
of the headers of the generated areas (`src/FerroUI.CApi.<Area>/include/*.h`, #2107), and every
function of the API model (`bindings/model/ferroui-api.json`, `abi.functions`, and the
functions of any other section that a generator marks `"generated": true`), hand-written and
generated alike:

- `doc`: every function and callback type has a documentation comment;
- `threading`: the comment of a function says on which thread it may be called (`UI thread
  only.` or `Any thread.`);
- `ownership`: a function that returns a handle says whether it is counted (`reference counted`,
  released by the caller) or `borrowed`; one that returns a pointer says who owns it and for how
  long (`owned by`, `valid until`, `until the next`, `for the process`);
- `status`: a function returns `FerroStatus`, or its comment says what it returns on a failure (`a
  negative status`, `on a failure`, `recorded`) or that it `never fails`;
- `string-length`: a string or a block of bytes given to a function comes with its length (the
  next parameter, an `int64_t`);
- `out-last`: out-parameters (a pointer the function writes through, a buffer of the caller of
  any element type) come after every other parameter; the capacity or length of a buffer may
  follow its pointer directly (`float *buffer, int64_t capacity`, #2097);
- `callback-user-data`: a callback type carries the user data of its caller (its first parameter
  is a `void *` or an `int64_t` token or tag);
- `naming`: functions are `ferro_<area>_<verb>` in lower case (two words or more after `ferro_`),
  types `Ferro<Name>` (callback types `Ferro<Name>Fn`), constants `FERRO_<NAME>`.

A finding that is on purpose is listed, with its reason, in `bindings/model/conventions-baseline.json`;
every other finding fails the check, and so does an entry of the baseline that finds nothing any
more (the list only shrinks) or has no reason.

The hand-written core (`bindings/model/hand-written.json`) lists the functions, types and
constants that are written by hand: a generator never emits, shadows or changes them, and
generated code may call them. The check fails when
- a name of the core is declared by a generated Rust file of the C ABI crates (`src/FerroUI.CApi*`,
  a file whose first line says `@generated`) or by a model entry marked `"generated": true`;
- a name of the core is not in the header, or is defined in a generated file only;
- a function, type or constant of the header is in neither the core nor a generated file (a new
  hand-written function is added to the core in the pull request that adds it);
- the ABI version of the model is not the one of the header.

The exit status is 1 when a check fails, else 0. Only the Python standard library is used.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from dataclasses import dataclass, field
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
HEADER = Path("src/FerroUI.CApi/include/ferroui.h")
CRATE = Path("src/FerroUI.CApi")
# The capacity or length of a buffer of the caller, by the name of the parameter that follows the
# pointer (`buffer, capacity`; `values, count`; `text, length`).
BUFFER_SIZE = re.compile(r"capacity|length|count|size|len|units|elements|items", re.I)
MODEL = Path("bindings/model/ferroui-api.json")
CORE = Path("bindings/model/hand-written.json")
BASELINE = Path("bindings/model/conventions-baseline.json")

RULES = ("doc", "threading", "ownership", "status", "string-length", "out-last", "callback-user-data", "naming")

THREADING = re.compile(r"\bUI thread only\b|\bany thread\b|makes the calling thread the UI thread", re.I)
OWNERSHIP_HANDLE = re.compile(r"reference counted|\bborrowed\b")
OWNERSHIP_POINTER = re.compile(r"owned by|valid until|until the next|for the process|the process ends|the caller'?s?\b")
# What a comment says when a function that does not return `FerroStatus` fails; an error code of
# the header (a `#define FERRO_...` with a negative value) named in the comment says it as well.
FAILURE = re.compile(
    r"negative (?:status|result)|on a failure|\brecorded\b|[Nn]ever fails|cannot fail|\bfallback\b|`(?:0|NULL)` (?:with|on|for)"
)
FUNCTION_NAME = re.compile(r"^ferro_[a-z][a-z0-9]*(?:_[a-z0-9]+)+$")
TYPE_NAME = re.compile(r"^Ferro[A-Z][A-Za-z0-9]*$")
CALLBACK_NAME = re.compile(r"^Ferro[A-Z][A-Za-z0-9]*Fn$")
CONSTANT_NAME = re.compile(r"^FERRO_[A-Z0-9_]+$")


@dataclass
class Parameter:
    name: str
    # What the parameter is to the rules: `string` (text or bytes the function reads, which
    # needs a length), `length` (an `int64_t`), `out` (a pointer the function writes through),
    # `buffer` (a block the function writes, with its capacity next), `user-data` (`void *`),
    # `callback`, or `value`.
    kind: str
    text: str = ""


@dataclass
class Declaration:
    kind: str  # "function", "callback", "type", "struct", "constant"
    name: str
    doc: str = ""
    returns: str = ""
    parameters: list[Parameter] = field(default_factory=list)
    # Where it was read: the header or the model.
    origin: str = "header"


@dataclass(frozen=True)
class Finding:
    name: str
    rule: str
    message: str

    def __str__(self) -> str:
        return f"{self.name}: {self.rule}: {self.message}"


# --- reading -------------------------------------------------------------------------------------


SCALARS = {"int8_t", "int16_t", "int32_t", "int64_t", "uint8_t", "uint16_t", "uint32_t", "uint64_t", "double", "float", "bool",
           "FerroHandle", "FerroStatus", "size_t", "intptr_t", "uintptr_t", "char"}


def c_parameter(text: str) -> Parameter:
    """A parameter of the header (`const char *name`, `int64_t *length`, `FerroEventFn function`)."""
    text = " ".join(text.split())
    match = re.match(r"^(.*?)([A-Za-z_][A-Za-z0-9_]*)$", text)
    if not match or not match.group(1).strip():
        return Parameter(text, "value", text)
    type_, name = match.group(1).strip(), match.group(2)
    stars = type_.count("*")
    base = type_.replace("*", " ").replace("const", " ").split()
    base_type = base[-1] if base else ""
    constant = type_.startswith("const ")
    if stars == 0:
        if re.match(r"^Ferro\w*Fn$", base_type):
            return Parameter(name, "callback", text)
        return Parameter(name, "length" if base_type == "int64_t" else "value", text)
    if stars >= 2:
        return Parameter(name, "value" if constant else "out", text)
    if base_type == "void":
        return Parameter(name, "user-data", text)
    if base_type in ("char", "uint8_t", "uint16_t"):
        return Parameter(name, "string" if constant else "buffer", text)
    if not constant and (base_type in SCALARS or (base_type.startswith("Ferro") and name != "this")):
        return Parameter(name, "out", text)
    return Parameter(name, "value", text)


MODEL_KINDS = {"utf8": "string", "utf16": "string", "bytes": "string", "utf8_buffer": "buffer", "pointer": "user-data", "void**": "out"}


def model_parameter(parameter: dict) -> Parameter:
    """A parameter of the API model (`{"name": "text", "type": "utf8"}`)."""
    type_ = str(parameter.get("type", ""))
    name = str(parameter.get("name", ""))
    if type_ in MODEL_KINDS:
        kind = MODEL_KINDS[type_]
    elif type_.startswith("out_"):
        kind = "out"
    elif type_.startswith("callback:") or re.match(r"^Ferro\w*Fn$", type_):
        kind = "callback"
    elif type_ == "i64":
        kind = "length"
    else:
        kind = "value"
    return Parameter(name, kind, f"{type_} {name}")


def split_parameters(text: str) -> list[str]:
    parts, depth, current = [], 0, ""
    for character in text:
        depth += character == "("
        depth -= character == ")"
        if character == "," and depth == 0:
            parts.append(current)
            current = ""
        else:
            current += character
    parts.append(current)
    return [part.strip() for part in parts if part.strip() and part.strip() != "void"]


def read_header(text: str) -> tuple[list[Declaration], list[str]]:
    """The declarations of the header with their documentation comments, and the statements it
    could not read (which the check reports: a new kind of declaration is read, not skipped)."""
    declarations: list[Declaration] = []
    unread: list[str] = []
    doc: list[str] = []
    statement: list[str] = []
    depth = 0
    in_block_comment = False
    for raw in text.splitlines():
        line = raw.strip()
        if in_block_comment:
            in_block_comment = "*/" not in line
            continue
        if statement:
            statement.append(line)
            depth += line.count("{") - line.count("}")
            if depth <= 0 and line.endswith(";"):
                declarations_of(" ".join(statement), " ".join(doc), declarations, unread)
                statement, doc, depth = [], [], 0
            continue
        if line.startswith("/*"):
            in_block_comment = "*/" not in line
            doc = []
            continue
        if line.startswith("//"):
            doc.append(line[2:].strip())
            continue
        if not line:
            doc = []
            continue
        if line.startswith("#"):
            match = re.match(r"^#\s*define\s+([A-Za-z_][A-Za-z0-9_]*)\s+\S", line)
            if match and match.group(1) != "FERROUI_H":
                declarations.append(Declaration("constant", match.group(1), " ".join(doc)))
            doc = []
            continue
        if line in ('extern "C" {', '}  // extern "C"', "}"):
            doc = []
            continue
        statement = [line]
        depth = line.count("{") - line.count("}")
        if depth <= 0 and line.endswith(";"):
            declarations_of(line, " ".join(doc), declarations, unread)
            statement, doc, depth = [], [], 0
    return declarations, unread


def declarations_of(statement: str, doc: str, declarations: list[Declaration], unread: list[str]) -> None:
    text = " ".join(statement.split()).rstrip(";").strip()
    match = re.match(r"^typedef (.+?)\(\s*\*\s*([A-Za-z_]\w*)\s*\)\s*\((.*)\)$", text)
    if match:
        parameters = [c_parameter(part) for part in split_parameters(match.group(3))]
        declarations.append(Declaration("callback", match.group(2), doc, match.group(1).strip(), parameters))
        return
    match = re.match(r"^typedef (?:struct|enum|union)\s*\w*\s*\{.*\}\s*([A-Za-z_]\w*)$", text)
    if match:
        declarations.append(Declaration("struct", match.group(1), doc))
        return
    match = re.match(r"^typedef [^()]+?\b([A-Za-z_]\w*)$", text)
    if match:
        declarations.append(Declaration("type", match.group(1), doc))
        return
    match = re.match(r"^([^()]+?)\b([A-Za-z_]\w*)\s*\((.*)\)$", text)
    if match:
        parameters = [c_parameter(part) for part in split_parameters(match.group(3))]
        declarations.append(Declaration("function", match.group(2), doc, match.group(1).strip(), parameters))
        return
    unread.append(text)


C_RETURNS = {"status": "FerroStatus", "void": "void", "handle": "FerroHandle", "utf8": "const char *", "pointer": "void *"}


def read_model(model: dict) -> list[Declaration]:
    """The functions of the API model: the hand-written ones of `abi.functions`, and every entry of
    another section with `"name"`, `"params"` and `"generated": true` (what a generator adds)."""
    found: list[Declaration] = []

    def function(entry: dict, origin: str) -> Declaration:
        returns = str(entry.get("returns", "void"))
        returns = C_RETURNS.get(returns, "const void *" if returns.endswith("*") else returns)
        parameters = [model_parameter(parameter) for parameter in entry.get("params", [])]
        return Declaration("function", str(entry.get("name", "")), str(entry.get("doc", "")), returns, parameters, origin)

    for entry in model.get("abi", {}).get("functions", []):
        found.append(function(entry, "model-generated" if entry.get("generated") is True else "model"))

    def walk(value: object) -> None:
        if isinstance(value, dict):
            if value.get("generated") is True and "name" in value and "params" in value:
                found.append(function(value, "model-generated"))
            for item in value.values():
                walk(item)
        elif isinstance(value, list):
            for item in value:
                walk(item)

    walk({key: value for key, value in model.items() if key != "abi"})
    return found


# --- the rules -----------------------------------------------------------------------------------


def error_codes(header_text: str) -> frozenset[str]:
    """The error codes of the header: the constants `FERRO_...` with a negative value."""
    return frozenset(re.findall(r"(?m)^#define (FERRO_[A-Z0-9_]+) -\d+\s*$", header_text))


def lint(declaration: Declaration, errors: frozenset[str] = frozenset()) -> list[Finding]:
    """The findings of one declaration; `errors` are the error codes of the header."""
    found: list[Finding] = []
    name, doc = declaration.name, declaration.doc

    def finding(rule: str, message: str) -> None:
        found.append(Finding(name, rule, message))

    if declaration.kind == "constant":
        if not CONSTANT_NAME.match(name):
            finding("naming", "a constant is FERRO_<NAME>")
        return found
    if declaration.kind in ("type", "struct"):
        if not TYPE_NAME.match(name):
            finding("naming", "a type is Ferro<Name>")
        return found
    if declaration.kind == "callback":
        if not CALLBACK_NAME.match(name):
            finding("naming", "a callback type is Ferro<Name>Fn")
        if not doc:
            finding("doc", "no documentation comment")
        first = declaration.parameters[0] if declaration.parameters else None
        carries = first is not None and (
            first.kind == "user-data" or (first.kind == "length" and re.search(r"token|tag", first.name) is not None)
        )
        if not carries:
            finding("callback-user-data", "the first parameter is not a `void *` or an `int64_t` token or tag")
        return found

    if not FUNCTION_NAME.match(name):
        finding("naming", "a function is ferro_<area>_<verb> in lower case")
    if not doc:
        finding("doc", "no documentation comment")
    else:
        if not THREADING.search(doc):
            finding("threading", "the comment does not say `UI thread only.` or `Any thread.`")
        returns = " ".join(declaration.returns.split())
        names_an_error = any(re.search(rf"\b{code}\b", doc) for code in errors)
        if returns != "FerroStatus" and returns != "void" and not FAILURE.search(doc) and not names_an_error:
            finding("status", f"returns `{returns}`, not FerroStatus, and the comment does not say what a failure returns or that it never fails")
        if returns == "FerroHandle" and not OWNERSHIP_HANDLE.search(doc):
            finding("ownership", "returns a handle and does not say whether it is `reference counted` or `borrowed`")
        if "*" in returns and not OWNERSHIP_POINTER.search(doc):
            finding("ownership", "returns a pointer and does not say who owns it and until when")
    parameters = declaration.parameters
    for index, parameter in enumerate(parameters):
        if parameter.kind == "string":
            following = parameters[index + 1] if index + 1 < len(parameters) else None
            if following is None or following.kind != "length":
                finding("string-length", f"`{parameter.name}` is not followed by its length (an `int64_t`)")
    seen_out = False
    for index, parameter in enumerate(parameters):
        if parameter.kind in ("out", "buffer"):
            seen_out = True
            continue
        # The capacity or length right after a buffer of the caller, of any element type.
        sized = (
            parameter.kind == "length"
            and index > 0
            and parameters[index - 1].kind in ("out", "buffer")
            and BUFFER_SIZE.search(parameter.name) is not None
        )
        if seen_out and not sized:
            finding("out-last", f"`{parameter.name}` comes after an out-parameter")
            break
    return found


def lint_all(declarations: list[Declaration], errors: frozenset[str] = frozenset()) -> list[Finding]:
    findings: list[Finding] = []
    for declaration in declarations:
        findings.extend(lint(declaration, errors))
    return sorted(set(findings), key=lambda finding: (finding.name, finding.rule, finding.message))


def apply_baseline(findings: list[Finding], baseline: dict) -> tuple[list[Finding], list[str]]:
    """The findings the baseline does not list, and the problems of the baseline itself: an entry
    without a reason, with an unknown rule, or that finds nothing (the list only shrinks)."""
    allowed: dict[tuple[str, str], str] = {}
    problems: list[str] = []
    for entry in baseline.get("entries", []):
        name, reason = str(entry.get("name", "")), str(entry.get("reason", "")).strip()
        for rule in entry.get("rules", []):
            if rule not in RULES:
                problems.append(f"{name}: the baseline names an unknown rule {rule!r}")
            allowed[name, rule] = reason
        if not reason:
            problems.append(f"{name}: the baseline entry has no reason")
    used = {(finding.name, finding.rule) for finding in findings}
    for key in sorted(allowed):
        if key not in used:
            problems.append(f"{key[0]}: {key[1]}: listed in the baseline but no longer found; remove it from {BASELINE}")
    return [finding for finding in findings if (finding.name, finding.rule) not in allowed], problems


# --- the hand-written core -----------------------------------------------------------------------


EXPORT = re.compile(
    r"#\[no_mangle\]\s*(?:#\[[^\]]*\]\s*)*pub\s+(?:unsafe\s+)?extern\s+\"C\"\s+fn\s+([A-Za-z_]\w*)"
    r"|^\s*pub\s+(?:const|static)\s+([A-Z][A-Z0-9_]*)\s*:"
    r"|^\s*pub\s+(?:type|struct|enum|union)\s+([A-Za-z_]\w*)",
    re.M,
)
CORE_SECTIONS = ("functions", "types", "constants")


def capi_crates(root: Path) -> list[Path]:
    """The crates of the C ABI: `src/FerroUI.CApi` and the crates of its areas
    (`src/FerroUI.CApi.<Area>`)."""
    return [path for path in sorted((root / "src").glob("FerroUI.CApi*")) if (path / "Cargo.toml").is_file()]


def headers(root: Path) -> list[Path]:
    """The C headers of the ABI: `ferroui.h` first, then those of the areas."""
    found = [root / HEADER]
    for crate in capi_crates(root):
        found += [path for path in sorted((crate / "include").glob("*.h")) if path != root / HEADER]
    return found


def rust_files(root: Path) -> dict[Path, str]:
    """The Rust files of the libraries of the C ABI crates (not their tests and benchmarks), by
    path, with their text."""
    files: dict[Path, str] = {}
    for crate in capi_crates(root):
        for path in sorted(crate.rglob("*.rs")):
            relative = path.relative_to(crate)
            if relative.parts[0] in ("tests", "benches", "examples", "target") or path.name == "build.rs":
                continue
            files[path] = path.read_text(encoding="utf-8")
    return files


def is_generated(text: str) -> bool:
    """Whether a Rust file is generated output: `@generated` in its first line."""
    return "@generated" in text.split("\n", 1)[0]


def rust_exports(text: str) -> set[str]:
    """The names a Rust file exports to C or declares as public items."""
    return {next(group for group in match.groups() if group) for match in EXPORT.finditer(text)}


def core_names(core: dict) -> tuple[set[str], list[str]]:
    """The names of the hand-written core, and the names it lists twice."""
    names: set[str] = set()
    twice: list[str] = []
    for section in CORE_SECTIONS:
        for entry in core.get(section, []):
            name = entry if isinstance(entry, str) else str(entry.get("name", ""))
            if name in names:
                twice.append(name)
            names.add(name)
    return names, twice


def check_core(core: dict, header: list[Declaration], files: dict[Path, str], model: list[Declaration]) -> list[str]:
    """The problems of the hand-written core (see the documentation of the module)."""
    names, twice = core_names(core)
    problems = [f"{name}: listed twice in {CORE}" for name in twice]
    hand_written: set[str] = set()
    generated: dict[str, list[str]] = {}
    for path, text in files.items():
        exports = rust_exports(text)
        if is_generated(text):
            for name in exports:
                generated.setdefault(name, []).append(path.name)
        else:
            hand_written |= exports
    for name in sorted(names & set(generated)):
        problems.append(f"{name}: hand-written, and generated output declares it ({', '.join(generated[name])})")
    for declaration in model:
        if declaration.origin == "model-generated" and declaration.name in names:
            problems.append(f"{declaration.name}: hand-written, and the model has a generated entry of it")
    declared = {declaration.name for declaration in header}
    for name in sorted(names - declared):
        problems.append(f"{name}: listed in {CORE} but not declared in {HEADER}")
    for name in sorted((names & declared) - hand_written - set(generated)):
        kind = next(declaration.kind for declaration in header if declaration.name == name)
        if kind in ("function", "constant"):
            problems.append(f"{name}: listed in {CORE} but defined in no hand-written file of the crate")
    for declaration in header:
        if declaration.name in names or declaration.name in generated:
            continue
        # A generated area header declares what its generator writes there (the constants of the
        # enumerations, the structures of its views); what a hand-written file defines is not
        # generated, wherever it is declared.
        if declaration.origin == "area header" and declaration.name not in hand_written:
            continue
        problems.append(
            f"{declaration.name}: a {declaration.kind} of the header in neither {CORE} nor a generated file "
            "(add a hand-written one to the core)"
        )
    return problems


def header_version(text: str) -> int | None:
    match = re.search(r"(?m)^#define FERRO_ABI_VERSION (\d+)\s*$", text)
    return int(match.group(1)) if match else None


# --- main ----------------------------------------------------------------------------------------


def check(root: Path, list_all: bool = False) -> int:
    header_text = (root / HEADER).read_text(encoding="utf-8")
    header: list[Declaration] = []
    unread: list[str] = []
    errors: frozenset[str] = frozenset()
    for path in headers(root):
        text = path.read_text(encoding="utf-8")
        found, not_read = read_header(text)
        if path != root / HEADER:
            for declaration in found:
                declaration.origin = "area header"
        header += found
        unread += [f"{path.relative_to(root)}: {statement}" for statement in not_read]
        errors |= error_codes(text)
    model_json = json.loads((root / MODEL).read_text(encoding="utf-8"))
    model = read_model(model_json)
    core = json.loads((root / CORE).read_text(encoding="utf-8"))
    baseline = json.loads((root / BASELINE).read_text(encoding="utf-8")) if (root / BASELINE).is_file() else {}

    findings = lint_all(header + model, errors)
    if list_all:
        for finding in findings:
            print(finding)
        return 0
    new, baseline_problems = apply_baseline(findings, baseline)
    problems = [f"a statement of the header that is not read: {statement}" for statement in unread]
    problems += [str(finding) for finding in new] + baseline_problems
    problems += check_core(core, header, rust_files(root), model)
    if model_json.get("abi_version") != header_version(header_text):
        problems.append(f"the ABI version of {MODEL} ({model_json.get('abi_version')}) is not FERRO_ABI_VERSION of {HEADER}")
    functions = sum(1 for declaration in header if declaration.kind == "function")
    files = len(headers(root))
    names, _ = core_names(core)
    print(
        f"C ABI conventions: {functions} functions in {files} headers, {len(model)} in the model, {len(names)} names in the "
        f"hand-written core; {len(findings) - len(new)} findings kept by the baseline, {len(problems)} problems"
    )
    for problem in problems:
        print(f"  {problem}")
    return 1 if problems else 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--root", default=str(ROOT), help="the checkout (default: the one of this script)")
    parser.add_argument("--list", action="store_true", help="list every finding, those of the baseline included, and stop")
    options = parser.parse_args()
    return check(Path(options.root), options.list)


if __name__ == "__main__":
    sys.exit(main())
