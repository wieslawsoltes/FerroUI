#!/usr/bin/env python3
"""Checks that every element is made where it stays, and none on the stack first.

An element is about a kilobyte. `construct` gives its data by value: it is made on the stack, the data of each base class
within a copy of the next one, and copied to the object. The attribute `ferroui_base::constructor` writes `construct_in`
beside it, which writes the fields to where the object stays, and the macro `instantiate!` calls that
(docs/performance-review.md). A class that forgets one of the two still works, only slower, so this check looks for them:

- every function `construct` or `construct_*` of a class below `StyledElement` has the attribute;
- its objects are made with `instantiate!(..)`, not with the function `instantiate(..)`.

It reads the sources of `src`, `components` and `bindings/avalonia/native` without the tests, examples and samples.

Usage: python3 scripts/check_constructors.py [--write]     (--write adds what is missing)
"""

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ELEMENT = "StyledElement"
# The root of all classes writes `construct_in` itself, and none of these macros are used where they are defined.
SKIPPED = re.compile(r"(^|/)(tests?|testing|examples|benches|samples|target|third_party|FerroUI\.Ident\.Macros)/|_tests?\.rs$|_tests_\w+\.rs$|/tests_\w+\.rs$|/tests\.rs$|/test_support\w*\.rs$|_test_control\.rs$")
CLASS = re.compile(r"\bferro_(?:model_)?class!\s*[({]\s*(?:pub(?:\([a-z]+\))? )?(\w+)(?:<[^>]*>)?\s*:\s*([\w:]+)")
CONSTRUCTOR = re.compile(r"^([ \t]*)(?:pub(?:\([a-z]+\))? )?fn (construct(?:_\w+)?)(?:<[^(]*>)?\((?!&?(?:mut )?self\b)")
IMPL = re.compile(r"^([ \t]*)impl(?:<.*?>)?\s+(?:[\w:<>, ]+ for )?([\w:]+?)(?:<.*>)?\s*(?:where\b.*)?\{?$")
MADE = re.compile(r"(?<![\w!])instantiate\((?:(?!Self\b)([A-Z]\w*)(?:::| ?\{))?")


def is_below(name, bases):
    seen = set()
    while name not in seen:
        if name == ELEMENT:
            return True
        seen.add(name)
        name = bases.get(name)
    return False


def without_tests(lines):
    """The numbers and texts of the lines that are not in a `#[cfg(test)] mod x { .. }`."""
    skipped = None
    for number, line in enumerate(lines):
        if skipped is None and line.strip().startswith("#[cfg(test)]"):
            following = next((text for text in lines[number + 1:] if not text.strip().startswith("#[")), "")
            if re.match(r"\s*(pub(\([a-z]+\))? )?mod \w+ \{", following):
                skipped = line[:len(line) - len(line.lstrip())] + "}"
        if skipped is None:
            yield number, line
        elif line.rstrip() == skipped:
            skipped = None


def findings(text, bases):
    """What is missing in a file: the number of the line, the class, and `attribute` or `macro`."""
    lines = text.split("\n")
    impls = []
    for number, line in without_tests(lines):
        indent = len(line) - len(line.lstrip())
        if line.strip():
            while impls and indent <= impls[-1][0] and not line.lstrip().startswith(("//", "}", "where")):
                impls.pop()
        block = IMPL.match(line)
        if block:
            impls.append((indent, block.group(2).split("::")[-1]))
        owner = impls[-1][1] if impls else ""
        if line.lstrip().startswith("//"):
            continue
        made = MADE.search(line)
        if made and is_below(made.group(1) or owner, bases):
            yield number, made.group(1) or owner, "macro"
        if CONSTRUCTOR.match(line) and is_below(owner, bases):
            above = number - 1
            while above >= 0 and lines[above].strip().startswith(("#[", "///")):
                if re.search(r"\bconstructor\]", lines[above]):
                    break
                above -= 1
            else:
                yield number, owner, "attribute"


def sources():
    for folder in ("src", "components", "bindings/avalonia/native"):
        for path in sorted((ROOT / folder).rglob("*.rs")):
            name = path.relative_to(ROOT).as_posix()
            if not SKIPPED.search(name):
                yield name, path


def main():
    write = "--write" in sys.argv[1:]
    texts = {name: path.read_text(encoding="utf-8") for name, path in sources()}
    bases = {}
    for text in texts.values():
        for name, base in CLASS.findall(text):
            bases.setdefault(name, base.split("::")[-1])
    missing = 0
    for name, text in texts.items():
        found = list(findings(text, bases))
        missing += len(found)
        lines = text.split("\n")
        for number, owner, what in reversed(found):
            if what == "attribute":
                path = "crate" if name.startswith("src/FerroUI.Base/") else "ferroui_base"
                attribute = f"#[{path}::constructor]"
                print(f"{name}:{number + 1}: {owner}: `{attribute}` is missing before the constructor")
                lines.insert(number, lines[number][:len(lines[number]) - len(lines[number].lstrip())] + attribute)
            else:
                print(f"{name}:{number + 1}: {owner}: the object is made on the stack: `instantiate!(..)` makes it where it stays")
                lines[number] = re.sub(r"(?<![\w!])instantiate\(", "instantiate!(", lines[number])
        if write and found:
            (ROOT / name).write_text("\n".join(lines), encoding="utf-8")
    elements = sum(is_below(name, bases) for name in bases)
    if missing and not write:
        sys.exit(f"{missing} places make an element on the stack first; `python3 scripts/check_constructors.py --write` changes them")
    print(f"{elements} classes of elements are made where they stay" if not missing else f"{missing} places written")


if __name__ == "__main__":
    main()
