#!/usr/bin/env python3
"""The check of the C ABI's compatibility (docs/release-components.md, section 1.4; #1578).

    python3 scripts/release/capi_abi_check.py <old ferroui.h> <new ferroui.h>
    python3 scripts/release/capi_abi_check.py --git <ref> [<new ferroui.h>]

Compares two versions of the header the ABI is generated into (src/FerroUI.CApi/include/ferroui.h):
the header of the last release (or of `main`) and the header of this tree. Every declaration of the
old header must be in the new one unchanged:
- a `#define` with its value;
- a `typedef` (of a scalar, of a function pointer, of a structure with its fields in order);
- a function with its return type and parameters.

A declaration that is only in the new header is an addition, which keeps the ABI version. A
declaration that is gone or changed breaks the ABI, which is allowed only when `FERRO_ABI_VERSION` of
the new header is larger than that of the old one. The exit status is 1 when the ABI is broken
without the version raised, else 0, with the additions and the breaks listed.

`--git <ref>` takes the old header from that commit (`git show <ref>:<path>`); the new one is the
file of the working tree unless it is given.

The parser reads what cbindgen writes for this crate (cbindgen.toml): C declarations one statement
each, comments, the include guard and the `extern "C"` block of C++. It compares the declarations as
text with their spacing and parameter names made uniform: a parameter that is renamed is not a break,
and anything else that changes the text is.
"""

import argparse
import os
import re
import subprocess
import sys

HEADER = "src/FerroUI.CApi/include/ferroui.h"
VERSION = "FERRO_ABI_VERSION"


def strip_comments(text):
    text = re.sub(r"/\*.*?\*/", " ", text, flags=re.S)
    return re.sub(r"//[^\n]*", " ", text)


def normalize(text):
    text = re.sub(r"\s+", " ", text).strip()
    return re.sub(r"\s*([(),;{}*])\s*", r"\1", text)


def unnamed_parameters(parameters):
    """The parameter list without the parameter names: `int64_t token, void *data` becomes
    `int64_t,void*`. A parameter of a function pointer type keeps its whole text."""
    if parameters.strip() in ("", "void"):
        return "void"
    result = []
    for parameter in split_top_level(parameters):
        parameter = parameter.strip()
        if "(" in parameter:
            result.append(normalize(parameter))
            continue
        match = re.match(r"^(.*?)([A-Za-z_][A-Za-z0-9_]*)(\s*\[[^\]]*\])?$", parameter)
        if match and match.group(1).strip():
            result.append(normalize(match.group(1) + (match.group(3) or "")))
        else:
            result.append(normalize(parameter))
    return ",".join(result)


def split_top_level(text):
    parts, depth, current = [], 0, ""
    for character in text:
        if character == "(":
            depth += 1
        elif character == ")":
            depth -= 1
        if character == "," and depth == 0:
            parts.append(current)
            current = ""
        else:
            current += character
    parts.append(current)
    return parts


def declarations(text):
    """The declarations of a header: {name: (kind, signature)}."""
    result = {}
    text = strip_comments(text)
    for match in re.finditer(r"^\s*#\s*define\s+([A-Za-z_][A-Za-z0-9_]*)[ \t]+([^\n]+)$", text, flags=re.M):
        result[match.group(1)] = ("define", normalize(match.group(2)))
    # Preprocessor lines and the extern "C" block of C++ are not declarations.
    body = re.sub(r"^\s*#[^\n]*$", " ", text, flags=re.M)
    body = re.sub(r'extern\s+"C"\s*\{', " ", body)
    for statement in split_statements(body):
        statement = statement.strip()
        if not statement or statement == "}":
            continue
        kind, name, signature = classify(statement)
        if name:
            result[name] = (kind, signature)
    return result


def split_statements(body):
    """Statements at the top level, ended by `;` outside braces."""
    statements, depth, current = [], 0, ""
    for character in body:
        if character == "{":
            depth += 1
        elif character == "}":
            depth -= 1
            if depth < 0:
                depth = 0
                current = ""
                continue
        if character == ";" and depth == 0:
            statements.append(current)
            current = ""
        else:
            current += character
    if current.strip():
        statements.append(current)
    return statements


def classify(statement):
    text = re.sub(r"\s+", " ", statement).strip()
    # typedef struct { ... } Name / typedef enum { ... } Name
    match = re.match(r"^typedef (struct|enum|union)\s*[A-Za-z0-9_]*\s*\{(.*)\}\s*([A-Za-z_][A-Za-z0-9_]*)$", text)
    if match:
        return match.group(1), match.group(3), normalize(match.group(2))
    # typedef ret (*Name)(parameters)
    match = re.match(r"^typedef (.+?)\(\s*\*\s*([A-Za-z_][A-Za-z0-9_]*)\s*\)\s*\((.*)\)$", text)
    if match:
        return "function pointer", match.group(2), normalize(match.group(1)) + "(" + unnamed_parameters(match.group(3)) + ")"
    # typedef type Name
    match = re.match(r"^typedef (.+?)\s*([A-Za-z_][A-Za-z0-9_]*)$", text)
    if match:
        return "typedef", match.group(2), normalize(match.group(1))
    # enum Name { ... } / struct Name { ... }
    match = re.match(r"^(struct|enum|union) ([A-Za-z_][A-Za-z0-9_]*)\s*\{(.*)\}$", text)
    if match:
        return match.group(1), match.group(2), normalize(match.group(3))
    # ret name(parameters)
    match = re.match(r"^(.+?)\b([A-Za-z_][A-Za-z0-9_]*)\s*\((.*)\)$", text)
    if match:
        return "function", match.group(2), normalize(match.group(1)) + "(" + unnamed_parameters(match.group(3)) + ")"
    return None, None, None


def version(found):
    value = found.get(VERSION, (None, None))[1]
    try:
        return int(value)
    except (TypeError, ValueError):
        return None


def compare(old_text, new_text):
    """(additions, breaks, old version, new version)."""
    old, new = declarations(old_text), declarations(new_text)
    additions = sorted(name for name in new if name not in old and name != VERSION)
    breaks = []
    for name, (kind, signature) in sorted(old.items()):
        if name == VERSION:
            continue
        if name not in new:
            breaks.append(f"removed {kind} {name}")
        elif new[name] != (kind, signature):
            breaks.append(f"changed {kind} {name}: {signature} -> {new[name][1]}")
    return additions, breaks, version(old), version(new)


def git_show(ref, path):
    root = subprocess.run(["git", "rev-parse", "--show-toplevel"], capture_output=True, text=True, check=True).stdout.strip()
    return subprocess.run(["git", "show", f"{ref}:{path}"], capture_output=True, text=True, check=True, cwd=root).stdout


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("headers", nargs="*", help="<old header> <new header>, or <new header> with --git")
    parser.add_argument("--git", metavar="REF", help="take the old header from this commit")
    options = parser.parse_args()
    if options.git:
        if len(options.headers) > 1:
            parser.error("with --git, give at most the new header")
        old_text = git_show(options.git, HEADER)
        root = subprocess.run(["git", "rev-parse", "--show-toplevel"], capture_output=True, text=True, check=True).stdout.strip()
        new_path = options.headers[0] if options.headers else os.path.join(root, HEADER)
        old_name = f"{options.git}:{HEADER}"
    else:
        if len(options.headers) != 2:
            parser.error("give the old and the new header")
        old_text = open(options.headers[0], encoding="utf-8").read()
        new_path = options.headers[1]
        old_name = options.headers[0]
    new_text = open(new_path, encoding="utf-8").read()
    additions, breaks, old_version, new_version = compare(old_text, new_text)
    if old_version is None or new_version is None:
        print(f"error: {VERSION} not found in both headers", file=sys.stderr)
        return 1
    print(f"ABI {old_version} ({old_name}) -> {new_version} ({new_path}): "
          f"{len(additions)} additions, {len(breaks)} breaks")
    for name in additions:
        print(f"  added {name}")
    for line in breaks:
        print(f"  {line}")
    if new_version < old_version:
        print(f"error: {VERSION} went down", file=sys.stderr)
        return 1
    if breaks and new_version == old_version:
        print(f"error: the ABI is broken without raising {VERSION} (docs/release-components.md, section 1.4)",
              file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
