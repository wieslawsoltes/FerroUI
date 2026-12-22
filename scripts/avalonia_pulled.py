#!/usr/bin/env python3
"""The upstream C# that is compiled into FerroUI.Avalonia: it only becomes less, and each file that stays has a reason.

    python3 scripts/avalonia_pulled.py             what there is, by project, and how much of it has no reason yet
    python3 scripts/avalonia_pulled.py --files     every file without a reason, the largest first
    python3 scripts/avalonia_pulled.py --check     fails when there is more than `bindings/avalonia/pulled.json` says
    python3 scripts/avalonia_pulled.py --unused    pulled files with internal types only that nothing uses any more: they go with their last user
    python3 scripts/avalonia_pulled.py --write     records less; more is recorded with `--because <reason>` only

Counted are the files that `bindings/avalonia/links.props` compiles unchanged and the members the generator takes from upstream files
(`Generated/Originals`). `kept` in the record maps a pattern of paths to the reason these files are .NET code: applications implement or
derive from the type, hand it functions, or the generated form would be slower. What has another owner is generated from the model of the
C ABI or runs in FerroUI (docs/avalonia-shim-architecture.md, section 2.1).
"""

import argparse
import fnmatch
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SHIM = ROOT / "bindings" / "avalonia"
UPSTREAM = ROOT / "third_party" / "Avalonia" / "src"
RECORD = SHIM / "pulled.json"
LINKED = re.compile(r'<Linked\s+Include="([^"]+\.cs)"')
ASIDE = re.compile(r'/\*.*?\*/|(?<!:)//[^\n]*|"[^"\n{}]*"|^[ \t]*#[^\n]*', re.S | re.M)
TYPE = re.compile(r'^([ \t]*)((?:(?:public|internal|private|protected|static|sealed|abstract|partial|readonly|ref|unsafe|file|new)\s+)*)'
                  r'(?:record\s+struct|record\s+class|class|struct|interface|enum|record|delegate\s+[\w.<>?\[\]]+)\s+(\w+)', re.M)
EXTENSION = re.compile(r'\bstatic\s[^;{}=]*?\b(\w+)\s*(?:<[^()<>]*>)?\(\s*this\s')


def lines(path):
    return path.read_text(encoding="utf-8-sig", errors="replace").count("\n")


def sources():
    """Every pulled file with its path; a file with taken members is `<project>/taken/<name>`."""
    files = {name: UPSTREAM / name for name in linked_files()}
    for path in SHIM.glob("src/*/Generated/Originals/*.g.cs"):
        files[f"{path.parents[2].name}/taken/{path.name[:-5]}"] = path
    return files


def pulled():
    return {name: lines(path) for name, path in sources().items()}


def linked_files():
    return {name.replace("\\", "/") for name in LINKED.findall((SHIM / "links.props").read_text(encoding="utf-8"))}


def unused():
    """Pulled files whose types are all internal, and which no file names that is generated, written here or has a public type."""
    def text_of(path):
        return ASIDE.sub("", path.read_text(encoding="utf-8-sig", errors="replace"))

    texts = {name: text_of(path) for name, path in sources().items()}
    waiting, words = {}, set()
    for name, text in texts.items():
        found = TYPE.findall(text)
        outer = min((len(indent) for indent, _, _ in found), default=0)
        types = [(modifiers, type_name) for indent, modifiers, type_name in found if len(indent) == outer]
        if types and not any("public" in modifiers.split() for modifiers, _ in types):
            waiting[name] = {form for _, type_name in types for form in (type_name, type_name.removesuffix("Attribute"))} | set(EXTENSION.findall(text))
    reached = [text for name, text in texts.items() if name not in waiting]
    reached += [text_of(path) for path in SHIM.glob("src/**/*.cs") if not {"bin", "obj", "Originals"} & set(path.parts)]
    while reached:
        for text in reached:
            words.update(re.findall(r"\w+", text))
        found = [name for name, names in waiting.items() if names & words]
        reached = [texts[name] for name in found]
        for name in found:
            del waiting[name]
    return sorted(waiting)


def without_reason(files, kept):
    return {name: number for name, number in files.items() if not any(fnmatch.fnmatchcase(name, pattern) for pattern in kept)}


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    for option in ("--files", "--unused", "--check", "--write"):
        parser.add_argument(option, action="store_true")
    parser.add_argument("--because", default="")
    options = parser.parse_args()
    if not UPSTREAM.is_dir():
        print("the upstream source is not there: git submodule update --init third_party/Avalonia")
        return 0 if options.check else 1
    record = json.loads(RECORD.read_text(encoding="utf-8")) if RECORD.is_file() else {"lines": 0, "unexplained": 0, "kept": {}, "more": []}
    files = pulled()
    open_files = without_reason(files, record["kept"])
    now = {"lines": sum(files.values()), "unexplained": sum(open_files.values())}
    idle = [pattern for pattern in record["kept"] if not any(fnmatch.fnmatchcase(name, pattern) for name in files)]
    if options.unused:
        for name in unused():
            print(f"{files[name]:7} {name}")
    elif options.files:
        for name, number in sorted(open_files.items(), key=lambda item: (-item[1], item[0])):
            print(f"{number:7} {name}")
    else:
        projects = {}
        for name, number in files.items():
            head = name.split("/")
            project = head[1] if head[0] in ("Headless", "Linux", "Markup", "Skia", "Windows", "tools") else head[0]
            projects[project] = projects.get(project, 0) + number
        for project, number in sorted(projects.items(), key=lambda item: -item[1]):
            print(f"{number:7} {project}")
    print(f"{now['lines']:7} lines in {len(files)} files, {now['unexplained']} of them without a reason")
    if options.check:
        faults = [f"  {name}: {now[name]}, recorded are {record[name]}" for name in now if now[name] > record[name]]
        faults += [f"  the reason for '{pattern}' has no file" for pattern in idle]
        faults += [f"  {name} is pulled and nothing uses it" for name in unused()]
        if faults:
            print("\nFerroUI.Avalonia compiles more upstream C# than before (docs/avalonia-shim-architecture.md, section 2.1)")
            print("\n".join(faults))
            print("Generate it from the C ABI, or run it in FerroUI. Where neither is possible: --write --because <reason>.")
            return 1
    if options.write:
        if RECORD.is_file() and now["lines"] > record["lines"]:
            if not options.because:
                print(f"\n{now['lines']} lines are more than the recorded {record['lines']}: --because <reason> is needed")
                return 1
            record["more"].append({"lines": now["lines"] - record["lines"], "because": options.because})
        record.update(now)
        RECORD.write_text(json.dumps(record, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main())
