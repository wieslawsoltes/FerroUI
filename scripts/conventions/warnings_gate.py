#!/usr/bin/env python3
"""The warnings gate (#2051, docs/ci.md, "Compiler warnings"): every crate of the repository builds
without compiler warnings, except the performance-sensitive ones listed in `docs/warnings/*.md`.

The gate adds no build of its own. A CI job that builds crates runs `setup` once, after its
toolchain and cache steps: it builds the compiler wrapper (`warnings_wrapper.rs`, the standard
library alone) and sets `RUSTC_WORKSPACE_WRAPPER` for the steps after it, so every compilation of
a member of the workspace in that job writes the JSON diagnostics of the compiler to a directory.
Its last step runs `check`, which reads them, matches each warning against the known ones and
fails on any other.

    warnings_gate.py setup [--dir DIR]          build the wrapper; set the variables for the job (in CI) or
                                                print them (`eval "$(warnings_gate.py setup)"` by hand)
    warnings_gate.py check --job NAME [--log-dir DIR] [--cargo-json FILE] [--cargo-stderr FILE]
                           [--report FILE]      fail on a warning that docs/warnings does not list
    warnings_gate.py stale [--expect JOBS] REPORT...  the listed warnings no job of the run reported
    warnings_gate.py validate                   every row of docs/warnings can be read
    warnings_gate.py list                       the known warnings, as the gate reads them

Sources of `check`, any number of each:
- `--log-dir`: the directory of the wrapper (default: `$FERROUI_WARNINGS_DIR`);
- `--cargo-json`: the output of `cargo ... --message-format=json` (`-` for the standard input), for
  a check by hand: `cargo check --message-format=json ... | warnings_gate.py check --cargo-json -`;
- `--cargo-stderr`: the text cargo printed on its standard error, for the warnings of the manifests
  (`cargo::redundant_homepage`, `cargo::unused_workspace_dependencies`), which cargo reports itself
  and the compiler never sees.

The known warnings are the rows of the tables of `docs/warnings/*.md`. A row is read when the first
column of its table is headed `Location`, `Place` or `File:line` and its first cell holds a
location in backticks: `path/to/file.rs:123` (the path from the root of the
repository; more lines of the same file as `:456`; a `*` matches any characters, and
`$OUT_DIR[package]/file.rs` names a file a build script of that package generates). The lint is
the first name in backticks of the column `Lint` (or `Warning`): `dead_code`, `unused_imports`,
`deprecated`, `cargo::redundant_homepage`. A warning is known when a row names its file and its
lint and either its line or the item the warning names first (`notifier` of "method `notifier` is
never used"), so that a known warning stays known when lines above it move.
"""

import argparse
import fnmatch
import json
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DOCS = Path("docs") / "warnings"
WRAPPER_SOURCE = Path(__file__).resolve().with_name("warnings_wrapper.rs")

ANSI = re.compile(r"\x1b\[[0-9;]*[A-Za-z]")
BACKTICKS = re.compile(r"`([^`]+)`")
LINT = re.compile(r"^[a-z][a-z0-9_]*(?:::[a-z0-9_]+)?$")
LOCATION = re.compile(r"^(?P<path>[^\s:`][^:`]*?\.(?:rs|toml|md|txt|in))(?::(?P<line>\d+)(?::\d+)?)?$")
CONTINUATION = re.compile(r"^:(?P<line>\d+)(?::\d+)?$")
OUT_DIR = re.compile(r"(?:^|/)build/(?P<package>[^/]+)-[0-9a-f]{16}/out/(?P<rest>.+)$")
WORD = re.compile(r"[A-Za-z_][A-Za-z0-9_]*")
# The first column of a table of known warnings.
PLACE_HEADERS = ("location", "locations", "place", "places", "file:line", "file", "where")


# ----------------------------------------------------------------------------------------------
# Paths


def normalize(path, root=ROOT):
    """The path of a file as the gate compares it: from the root of the repository with `/`, or
    `$OUT_DIR[package]/...` for a file of the output directory of a build script."""
    text = str(path).replace("\\", "/")
    root_text = str(root).replace("\\", "/").rstrip("/")
    fold = (lambda value: value.lower()) if os.name == "nt" else (lambda value: value)
    if fold(text).startswith(fold(root_text) + "/"):
        text = text[len(root_text) + 1:]
    elif os.path.isabs(text) or re.match(r"^[A-Za-z]:/", text):
        try:
            text = Path(text).resolve().relative_to(Path(root).resolve()).as_posix()
        except (ValueError, OSError):
            pass
    match = OUT_DIR.search(text)
    if match:
        return f"$OUT_DIR[{match.group('package')}]/{match.group('rest')}"
    while text.startswith("./"):
        text = text[2:]
    return text


def path_matches(pattern, path):
    if "*" in pattern or "?" in pattern:
        return fnmatch.fnmatchcase(path, pattern)
    return pattern == path


# ----------------------------------------------------------------------------------------------
# The known warnings


class Entry:
    def __init__(self, document, line, locations, lint, words, text):
        self.document = document  # docs/warnings/x.md
        self.line = line  # the line of the row in the document
        self.locations = locations  # [(path, set of lines, empty for any line)]
        self.lint = lint
        self.words = words  # the identifiers the row names
        self.text = text

    @property
    def id(self):
        return f"{self.document}:{self.line}"

    @property
    def compiler(self):
        """Whether the compiler or cargo reports the warning: the lints of clippy are listed in the
        same files, but the clippy steps check those (`-D warnings`), not this gate."""
        return not self.lint.startswith("clippy::")

    def matches(self, warning):
        if not self.compiler or self.lint != warning["lint"]:
            return False
        first = warning["names"][0] if warning["names"] else None
        named = first is not None and last_segment(first) in self.words
        for path, lines in self.locations:
            if not path_matches(path, warning["file"]):
                continue
            if not lines or warning["line"] in lines or named:
                return True
        return False

    def describe(self):
        places = ", ".join(path + (":" + ",".join(str(line) for line in sorted(lines)) if lines else "")
                           for path, lines in self.locations)
        return f"{places} ({self.lint})"


def last_segment(name):
    name = name.strip()
    name = re.sub(r"<.*>$", "", name)
    words = WORD.findall(name.split("::")[-1]) if "::" in name else WORD.findall(name)
    return words[0] if words else name


def split_cells(line):
    """The cells of a table row; a `|` inside backticks belongs to its cell."""
    cells, current, quoted = [], [], False
    for character in line.strip().strip("|"):
        if character == "`":
            quoted = not quoted
        if character == "|" and not quoted:
            cells.append("".join(current).strip())
            current = []
        else:
            current.append(character)
    cells.append("".join(current).strip())
    return cells


def package_directories(root=ROOT):
    """The directory of each package of the workspace, by name (from the manifests, no cargo)."""
    directories = {}
    manifest = (root / "Cargo.toml").read_text(encoding="utf-8")
    members = re.search(r"(?ms)^members\s*=\s*\[(.*?)^\]", manifest)
    for member in re.findall(r'"([^"]+)"', members.group(1) if members else ""):
        path = root / member / "Cargo.toml"
        if not path.is_file():
            continue
        name = re.search(r'(?m)^\[package\][^\[]*?^name\s*=\s*"([^"]+)"', path.read_text(encoding="utf-8"))
        if name:
            directories[name.group(1)] = member
    return directories


def heading_directory(text, root, packages):
    """The directory a heading names (a path in the repository, or a package), if any."""
    candidates = BACKTICKS.findall(text) + [text.strip()]
    for candidate in candidates:
        candidate = candidate.strip().strip("/")
        if not candidate:
            continue
        if (root / candidate).is_dir():
            return candidate
        if candidate in packages:
            return packages[candidate]
        # The directory of a package by its last component (`FerroUI.ProGPU`).
        named = [directory for directory in packages.values() if directory.rsplit("/", 1)[-1] == candidate]
        if len(named) == 1:
            return named[0]
    return None


def resolve(path, context, root):
    if "*" in path or path.startswith("$OUT_DIR["):
        return path, True
    if (root / path).is_file():
        return path, True
    if context and (root / context / path).is_file():
        return f"{context}/{path}", True
    return path, False


def parse_document(path, root=ROOT, packages=None):
    """The entries of one document, and the problems of the rows that cannot be read."""
    if packages is None:
        packages = package_directories(root)
    document = path.relative_to(root).as_posix() if path.is_absolute() else path.as_posix()
    lines = (root / document).read_text(encoding="utf-8").splitlines()
    entries, problems = [], []
    contexts = []  # [(level, directory)] of the headings above
    header = None
    for index, line in enumerate(lines):
        number = index + 1
        heading = re.match(r"^(#+)\s+(.*)$", line)
        if heading:
            level = len(heading.group(1))
            contexts = [(lvl, directory) for lvl, directory in contexts if lvl < level]
            directory = heading_directory(heading.group(2), root, packages)
            if directory:
                contexts.append((level, directory))
            header = None
            continue
        if not line.lstrip().startswith("|"):
            header = None
            continue
        cells = split_cells(line)
        if all(re.fullmatch(r":?-{3,}:?", cell) for cell in cells if cell):
            continue
        following = lines[index + 1] if index + 1 < len(lines) else ""
        if header is None and re.match(r"^\s*\|[\s:|-]+\|\s*$", following):
            header = [cell.lower() for cell in cells]
            continue
        # Only the tables of known warnings: their first column is the place of the warning.
        if not header or header[0] not in PLACE_HEADERS:
            continue
        context = contexts[-1][1] if contexts else None
        locations, current = [], None
        for token in BACKTICKS.findall(cells[0] if cells else ""):
            token = token.strip()
            continuation = CONTINUATION.match(token)
            if continuation and current is not None:
                current[1].add(int(continuation.group("line")))
                continue
            location = LOCATION.match(token)
            if not location:
                continue
            resolved, found = resolve(location.group("path"), context, root)
            if not found:
                problems.append(f"{document}:{number}: `{token}`: no such file in the repository")
            current = (resolved, set())
            if location.group("line"):
                current[1].add(int(location.group("line")))
            locations.append(current)
        if not locations:
            continue
        column = 1
        for position, name in enumerate(header or []):
            if name in ("lint", "warning") or name.startswith("lint "):
                column = position
                break
        lint = None
        if column < len(cells):
            lint = next((token for token in BACKTICKS.findall(cells[column]) if LINT.match(token)), None)
        if lint is None:
            problems.append(f"{document}:{number}: no lint in backticks in the column of the lint")
            continue
        words = set()
        for token in BACKTICKS.findall(line):
            words.update(WORD.findall(token))
        entries.append(Entry(document, number, [(p, frozenset(l)) for p, l in locations], lint, words, line))
    return entries, problems


def known_warnings(root=ROOT):
    entries, problems = [], []
    packages = package_directories(root)
    directory = root / DOCS
    for path in sorted(directory.glob("*.md")) if directory.is_dir() else []:
        found, issues = parse_document(path.relative_to(root), root, packages)
        entries.extend(found)
        problems.extend(issues)
    return entries, problems


# ----------------------------------------------------------------------------------------------
# The warnings of a build


def warning_of(message, root=ROOT):
    """A warning of the compiler from its JSON diagnostic, or None for anything else (an error, a
    note, the count of the warnings of a crate)."""
    if message.get("level") != "warning":
        return None
    spans = message.get("spans") or []
    primary = next((span for span in spans if span.get("is_primary")), spans[0] if spans else None)
    if primary is None:
        return None
    code = (message.get("code") or {}).get("code") or "warnings"
    text = message.get("message", "")
    return {
        "file": normalize(primary.get("file_name", ""), root),
        "line": int(primary.get("line_start") or 0),
        "column": int(primary.get("column_start") or 0),
        "lint": code,
        "message": text,
        "names": BACKTICKS.findall(text),
        "rendered": ANSI.sub("", message.get("rendered") or text),
    }


def read_wrapper_logs(directory, root=ROOT):
    """The warnings and the compiled files the wrapper wrote, and the number of invocations."""
    warnings, files, invocations = [], set(), 0
    directory = Path(directory)
    for path in sorted(directory.glob("*.jsonl")) if directory.is_dir() else []:
        for line in path.read_text(encoding="utf-8", errors="replace").splitlines():
            try:
                value = json.loads(line)
            except json.JSONDecodeError:
                continue
            if "ferroui_invocation" in value:
                invocations += 1
                for file in value["ferroui_invocation"].get("files", []):
                    normalized = normalize(file, root)
                    if not normalized.startswith("/") and ":" not in normalized[:2]:
                        files.add(normalized)
                continue
            warning = warning_of(value, root)
            if warning:
                warnings.append(warning)
    return warnings, files, invocations


def read_cargo_json(stream, root=ROOT):
    warnings = []
    for line in stream:
        try:
            value = json.loads(line)
        except json.JSONDecodeError:
            continue
        if value.get("reason") == "compiler-message":
            warning = warning_of(value.get("message") or {}, root)
            if warning:
                warnings.append(warning)
    return warnings


def read_cargo_stderr(text, root=ROOT):
    """The warnings cargo reports about the manifests, from its standard error: a `warning:` line,
    a ` --> Cargo.toml:line:column` line, and the name of the lint in a `= note:` line, which cargo
    prints for the first warning of each lint only."""
    lines = [ANSI.sub("", line) for line in text.splitlines()]
    lints = {}  # the message with the names left out -> the lint
    blocks = []
    for index, line in enumerate(lines):
        header = re.match(r"^warning: (.*)$", line)
        if not header:
            continue
        message = header.group(1)
        block = [line]
        location = None
        lint = None
        for following in lines[index + 1:index + 30]:
            if re.match(r"^(warning|error)(\[\w+\])?: ", following):
                break
            block.append(following)
            place = re.match(r"^\s*--> (.+?):(\d+):(\d+)\s*$", following)
            if place and location is None:
                location = place.groups()
            note = re.search(r"= note: `(cargo::[a-z0-9_]+)` is set to", following)
            if note:
                lint = note.group(1)
        if location is None or not location[0].replace("\\", "/").endswith("Cargo.toml"):
            continue
        shape = BACKTICKS.sub("`_`", message)
        if lint:
            lints[shape] = lint
        blocks.append((message, shape, location, lint, "\n".join(block)))
    warnings = []
    for message, shape, location, lint, rendered in blocks:
        warnings.append({
            "file": normalize(location[0], root),
            "line": int(location[1]),
            "column": int(location[2]),
            "lint": lint or lints.get(shape, "cargo"),
            "message": message,
            "names": BACKTICKS.findall(message),
            "rendered": rendered,
        })
    return warnings


def deduplicate(warnings):
    seen, unique = set(), []
    for warning in warnings:
        key = (warning["file"], warning["line"], warning["column"], warning["lint"], warning["message"])
        if key not in seen:
            seen.add(key)
            unique.append(warning)
    return unique


# ----------------------------------------------------------------------------------------------
# Commands


def github(name):
    value = os.environ.get(name)
    return Path(value) if value else None


def append(path, text):
    if path:
        with open(path, "a", encoding="utf-8") as file:
            file.write(text)


def escape(text):
    return text.replace("%", "%25").replace("\r", "%0D").replace("\n", "%0A")


def command_setup(arguments):
    if os.environ.get("RUSTC_WORKSPACE_WRAPPER"):
        print(f"::error::RUSTC_WORKSPACE_WRAPPER is set already ({os.environ['RUSTC_WORKSPACE_WRAPPER']})")
        return 1
    if arguments.dir:
        directory = Path(arguments.dir).resolve()
    else:
        directory = (Path(os.environ.get("RUNNER_TEMP") or ROOT / "target") / "ferroui-warnings").resolve()
    log = directory / "log"
    if log.exists():
        shutil.rmtree(log)
    log.mkdir(parents=True)
    executable = directory / ("warnings_wrapper.exe" if os.name == "nt" else "warnings_wrapper")
    rustc = os.environ.get("RUSTC", "rustc")
    command = [rustc, "--edition", "2021", "-O", "-o", str(executable), str(WRAPPER_SOURCE)]
    # The standard output holds the `export` lines alone (`eval "$(warnings_gate.py setup)"`).
    print("$ " + " ".join(command), file=sys.stderr, flush=True)
    if subprocess.run(command, stdout=sys.stderr).returncode != 0:
        print("::error::the compiler wrapper of the warnings gate does not build")
        return 1
    variables = {"RUSTC_WORKSPACE_WRAPPER": str(executable), "FERROUI_WARNINGS_DIR": str(log)}
    environment = github("GITHUB_ENV")
    for name, value in variables.items():
        if environment:
            append(environment, f"{name}={value}\n")
        print(f"export {name}='{value}'")
    if environment:
        print("The steps after this one compile the members of the workspace through the wrapper.", file=sys.stderr)
    return 0


def command_check(arguments):
    entries, problems = known_warnings()
    for problem in problems:
        print(f"::warning::{escape(problem)}")
    warnings, files, invocations = [], set(), 0
    log_directory = arguments.log_dir or os.environ.get("FERROUI_WARNINGS_DIR")
    if log_directory:
        found, files, invocations = read_wrapper_logs(log_directory)
        warnings.extend(found)
        if invocations == 0 and arguments.require_compilations:
            print(f"::error::the warnings gate saw no compilation in {log_directory}: the steps of this job "
                  "did not run the compiler through its wrapper (RUSTC_WORKSPACE_WRAPPER)")
            return 1
    for name in arguments.cargo_json or []:
        if name == "-":
            warnings.extend(read_cargo_json(sys.stdin))
        else:
            with open(name, encoding="utf-8", errors="replace") as stream:
                warnings.extend(read_cargo_json(stream))
    for name in arguments.cargo_stderr or []:
        warnings.extend(read_cargo_stderr(Path(name).read_text(encoding="utf-8", errors="replace")))
    warnings = deduplicate(warnings)

    unknown, matched = [], {}
    for warning in warnings:
        entry = next((entry for entry in entries if entry.matches(warning)), None)
        if entry:
            matched.setdefault(entry.id, []).append(warning)
        else:
            unknown.append(warning)

    job = arguments.job or "local"
    print(f"Warnings gate ({job}): {invocations} compilations through the wrapper, {len(warnings)} distinct "
          f"warnings, {sum(len(found) for found in matched.values())} of them listed in {DOCS.as_posix()}, "
          f"{len(unknown)} not listed.")
    for entry in entries:
        if entry.id in matched:
            print(f"  known: {entry.describe()} [{entry.id}]")
    for warning in unknown:
        place = f"{warning['file']}:{warning['line']}:{warning['column']}"
        title = f"warning ({warning['lint']})"
        if (ROOT / warning["file"]).is_file():
            print(f"::error file={warning['file']},line={warning['line']},col={warning['column']},title={title}::"
                  f"{escape(warning['message'])}")
        else:
            print(f"::error title={title}::{escape(place + ': ' + warning['message'])}")
        # The runner shows an annotation without its place: the place and the lint, plainly.
        print(f"unlisted: {place} [{warning['lint']}] {warning['message']}")
        print(warning["rendered"].rstrip())
        print()

    summary = [f"### Compiler warnings: {job}", ""]
    if unknown:
        summary += [f"{len(unknown)} warning(s) not listed in `{DOCS.as_posix()}`: fix them "
                    "(CONTRIBUTING.md, \"No compiler warnings\").", "", "| Place | Lint | Warning |", "|---|---|---|"]
        for warning in unknown:
            message = warning["message"].replace("|", "\\|")
            summary.append(f"| `{warning['file']}:{warning['line']}` | `{warning['lint']}` | {message} |")
    else:
        summary.append(f"No warning beyond the {len(matched)} known ones ({invocations} compilations).")
    append(github("GITHUB_STEP_SUMMARY"), "\n".join(summary) + "\n")

    if arguments.report:
        report = {
            "job": job,
            "invocations": invocations,
            "warnings": warnings,
            "unknown": unknown,
            "matched": sorted(matched),
            "files": sorted(files),
        }
        Path(arguments.report).parent.mkdir(parents=True, exist_ok=True)
        Path(arguments.report).write_text(json.dumps(report, indent=1), encoding="utf-8")
    return 1 if unknown else 0


def command_stale(arguments):
    entries, _ = known_warnings()
    matched, files, jobs = set(), set(), []
    for name in arguments.reports:
        report = json.loads(Path(name).read_text(encoding="utf-8"))
        jobs.append(report.get("job", name))
        matched.update(report.get("matched", []))
        files.update(report.get("files", []))
    missing = [job for job in (arguments.expect or "").split(",") if job and job not in jobs]
    if missing:
        text = (f"Not every job of the run built ({', '.join(missing)} did not report): the listed warnings "
                "are checked against a run of every job (a push to main, the nightly run, a run by hand).")
        print(text)
        append(github("GITHUB_STEP_SUMMARY"), f"### Listed warnings\n\n{text}\n")
        return 0
    stale = []
    for entry in entries:
        if entry.id in matched or not entry.compiler:
            continue
        built = [path for path, _ in entry.locations if any(path_matches(path, file) for file in files)]
        if built:
            stale.append(entry)
    print(f"Listed warnings not reported by any of the jobs {', '.join(jobs) or '(none)'}, "
          f"although their files were compiled: {len(stale)}")
    lines = [f"### Listed warnings no job reported ({', '.join(jobs)})", ""]
    for entry in stale:
        message = (f"{entry.describe()} is listed in {entry.document} but no job of this run reported it, "
                   "although the file was compiled: remove the row if the warning is gone")
        print(f"::warning file={entry.document},line={entry.line},title=listed warning not reported::{escape(message)}")
        lines.append(f"- `{entry.id}`: {entry.describe()}")
    if not stale:
        lines.append("None: every listed warning whose file was compiled was reported.")
    append(github("GITHUB_STEP_SUMMARY"), "\n".join(lines) + "\n")
    return 1 if stale and arguments.strict else 0


def compiler_lints():
    """The names of the lints and lint groups of the compiler (`rustc -W help`), or None without a
    compiler."""
    try:
        output = subprocess.run([os.environ.get("RUSTC", "rustc"), "-W", "help"], capture_output=True, text=True,
                                timeout=60).stdout
    except (OSError, subprocess.SubprocessError):
        return None
    names = set()
    for line in output.splitlines():
        match = re.match(r"^\s+([a-z][a-z0-9-]*)\s+(allow|warn|deny|forbid|[a-z0-9-]+(?:, [a-z0-9-]+)*)\b", line)
        if match:
            names.add(match.group(1).replace("-", "_"))
    return names or None


def command_validate(arguments):
    entries, problems = known_warnings()
    lints = compiler_lints()
    if lints is None:
        print("No compiler here: the names of the lints are not checked.")
    else:
        for entry in entries:
            if entry.compiler and not entry.lint.startswith("cargo::") and entry.lint not in lints:
                problems.append(f"{entry.id}: `{entry.lint}` is not a lint of the compiler (`rustc -W help`)")
    for problem in problems:
        print(f"::error::{escape(problem)}")
    print(f"{len(entries)} known warnings in {DOCS.as_posix()}, {len(problems)} rows that cannot be read")
    return 1 if problems else 0


def command_list(arguments):
    entries, problems = known_warnings()
    for entry in entries:
        print(f"{entry.id}: {entry.describe()}")
    for problem in problems:
        print(f"problem: {problem}")
    return 0


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    commands = parser.add_subparsers(dest="command", required=True)
    setup = commands.add_parser("setup", help="build the wrapper and set the variables of the job")
    setup.add_argument("--dir", help="where the wrapper and its log go (default: $RUNNER_TEMP/ferroui-warnings)")
    check = commands.add_parser("check", help="fail on a warning that docs/warnings does not list")
    check.add_argument("--job", help="the name of the job, for the report")
    check.add_argument("--log-dir", help="the directory of the wrapper (default: $FERROUI_WARNINGS_DIR)")
    check.add_argument("--cargo-json", action="append", help="output of cargo with --message-format=json ('-': stdin)")
    check.add_argument("--cargo-stderr", action="append", help="the standard error of cargo (manifest warnings)")
    check.add_argument("--report", help="write the warnings and the compiled files of the job to this JSON file")
    check.add_argument("--require-compilations", action="store_true",
                       help="fail when the wrapper saw no compilation (a job whose wrapper was not used)")
    stale = commands.add_parser("stale", help="the listed warnings that no job of the run reported")
    stale.add_argument("reports", nargs="*")
    stale.add_argument("--strict", action="store_true", help="fail when a listed warning was not reported")
    stale.add_argument("--expect", help="the jobs that must have reported (comma separated); with one missing the "
                                        "run is partial and nothing is checked")
    commands.add_parser("validate", help="every row of docs/warnings can be read")
    commands.add_parser("list", help="the known warnings as the gate reads them")
    arguments = parser.parse_args(argv)
    return {
        "setup": command_setup,
        "check": command_check,
        "stale": command_stale,
        "validate": command_validate,
        "list": command_list,
    }[arguments.command](arguments)


if __name__ == "__main__":
    sys.exit(main())
