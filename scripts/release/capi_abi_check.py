#!/usr/bin/env python3
"""The check of the C ABI's compatibility (docs/release-components.md, section 1.4; #1578).

    python3 scripts/release/capi_abi_check.py <old ferroui.h> <new ferroui.h>
    python3 scripts/release/capi_abi_check.py --git <ref>                  # every C ABI header
    python3 scripts/release/capi_abi_check.py --git <ref> <new ferroui.h>  # ferroui.h alone

Compares two versions of the header the ABI is generated into (src/FerroUI.CApi/include/ferroui.h):
the header of the last release (or of `main`) and the header of this tree. Every declaration of the
old header must be in the new one unchanged:
- a `#define` with its value;
- a `typedef` (of a scalar, of a function pointer, of a structure with its fields in order);
- a function with its return type and parameters.

A declaration that is only in the new header is an addition, which keeps the ABI version, and so
are fields appended at the end of the function table `FerroApi` (`APPEND_ONLY`: size-prefixed, a
program reads only the fields of its own header). A
declaration that is gone or changed breaks the ABI, which needs `FERRO_ABI_VERSION` of the new header
to be the old one plus one. The check is strict (#2109):
- a break without the version raised fails;
- a version raised without a break fails (additions keep it), and so does one raised by more than
  one or lowered;
- a statement of either header that the parser does not read as a declaration fails, so that a new
  kind of declaration is compared, not skipped.
The exit status is 1 when one of these fails, else 0, with the additions and the breaks listed. The
conventions of the declarations and the hand-written core are checked by `capi_conventions.py`.

`--git <ref>` compares every header of the C ABI: `ferroui.h` and the headers of the generated
areas (`src/FerroUI.CApi*/include/*.h`) that exist at that commit (`git show <ref>:<path>`) or in
the working tree. Their declarations are one namespace, as C's is: a declaration of an area
header that is gone or changed is a break as one of `ferroui.h` is, a header that is new is all
additions, and a declaration that moves from one header to another is no change. The version is
the `FERRO_ABI_VERSION` of `ferroui.h`. With a new header given, `ferroui.h` alone is compared
with it.

The parser reads what cbindgen writes for this crate (cbindgen.toml): C declarations one statement
each, comments, the include guard and the `extern "C"` block of C++. It compares the declarations as
text with their spacing and parameter names made uniform: a parameter that is renamed is not a break,
and anything else that changes the text is.
"""

import argparse
import glob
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


def declarations(text, unread=None):
    """The declarations of a header: {name: (kind, signature)}. The statements that are not
    declarations are added to `unread` when it is a list."""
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
        elif unread is not None:
            unread.append(normalize(statement))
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


def unread_statements(text):
    """The statements of a header that the parser does not read as declarations."""
    unread = []
    declarations(text, unread)
    return unread


def verdict(breaks, old_version, new_version):
    """The error of a comparison, or None: see the documentation of the module."""
    if old_version is None or new_version is None:
        return f"{VERSION} not found in both headers"
    if new_version < old_version:
        return f"{VERSION} went down ({old_version} -> {new_version})"
    if breaks and new_version == old_version:
        return f"the ABI is broken without raising {VERSION} (docs/release-components.md, section 1.4)"
    if not breaks and new_version != old_version:
        return f"{VERSION} was raised without a break: additions keep the version"
    if new_version > old_version + 1:
        return f"{VERSION} was raised by more than one ({old_version} -> {new_version})"
    return None


# Structures that grow at their end without a break: the function table `FerroApi` (#2111,
# docs/c-abi.md, section 28) starts with its size and its version, and a program reads only the
# fields its own header has, at the same offsets, so a field appended after all the others is an
# addition. A field that is removed, changed, reordered or inserted before the end is still a break,
# and so is a structure without the size first.
APPEND_ONLY = {"FerroApi"}


def fields(signature):
    return [field for field in signature.split(";") if field]


def appended(name, kind, old_signature, new_signature):
    """The fields appended to the end of a structure of `APPEND_ONLY`, or None when the change is
    not an append (or the structure is not one of them)."""
    if name not in APPEND_ONLY or kind != "struct":
        return None
    old, new = fields(old_signature), fields(new_signature)
    if not old or old[0] != "uint32_t size" or len(new) <= len(old) or new[: len(old)] != old:
        return None
    return new[len(old):]


def differences(old, new):
    """(additions, breaks) between two sets of declarations, {name: (kind, signature)}."""
    additions = [name for name in new if name not in old and name != VERSION]
    breaks = []
    for name, (kind, signature) in sorted(old.items()):
        if name == VERSION:
            continue
        if name not in new:
            breaks.append(f"removed {kind} {name}")
        elif new[name] != (kind, signature):
            grown = appended(name, kind, signature, new[name][1]) if new[name][0] == kind else None
            if grown:
                additions.append(f"{name} (+{len(grown)} fields at its end)")
            else:
                breaks.append(f"changed {kind} {name}: {signature} -> {new[name][1]}")
    return sorted(additions), breaks


def compare(old_text, new_text):
    """(additions, breaks, old version, new version)."""
    old, new = declarations(old_text), declarations(new_text)
    return (*differences(old, new), version(old), version(new))


# The headers of the generated areas, beside `HEADER` (#2107).
AREA_HEADERS = re.compile(r"^src/FerroUI\.CApi[^/]*/include/[^/]+\.h$")


def git_root(cwd=None):
    return subprocess.run(["git", "rev-parse", "--show-toplevel"], capture_output=True, text=True, check=True,
                          cwd=cwd).stdout.strip()


def git_show(ref, path, root=None):
    root = root or git_root()
    return subprocess.run(["git", "show", f"{ref}:{path}"], capture_output=True, text=True, check=True, cwd=root).stdout


def headers_at(ref, root):
    """The C ABI headers of a commit, by path."""
    listed = subprocess.run(["git", "ls-tree", "-r", "--name-only", ref, "--", "src"], capture_output=True, text=True,
                            check=True, cwd=root).stdout.split()
    return sorted(path for path in listed if path == HEADER or AREA_HEADERS.match(path))


def headers_in(root):
    """The C ABI headers of the working tree, by path."""
    found = []
    for crate in sorted(glob.glob(os.path.join(root, "src", "FerroUI.CApi*"))):
        for path in sorted(glob.glob(os.path.join(crate, "include", "*.h"))):
            found.append(os.path.relpath(path, root).replace(os.sep, "/"))
    return found


def merged(texts):
    """The declarations of several headers as one namespace: {name: (kind, signature)}."""
    result = {}
    for text in texts:
        result.update(declarations(text))
    return result


def compare_headers(old, new):
    """`compare` over every header: `old` and `new` are {path: text}, a header missing on a side
    has no declarations there. (additions, breaks, old version, new version)."""
    additions, breaks = differences(merged(old.values()), merged(new.values()))
    return additions, breaks, version(declarations(old.get(HEADER, ""))), version(declarations(new.get(HEADER, "")))


def check_git(ref, root):
    """Every header of the working tree at `root` against those of `ref`: (old {path: text},
    new {path: text})."""
    old = {path: git_show(ref, path, root) for path in headers_at(ref, root)}
    new = {}
    for path in headers_in(root):
        with open(os.path.join(root, path), encoding="utf-8") as file:
            new[path] = file.read()
    return old, new


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("headers", nargs="*", help="<old header> <new header>, or <new header> with --git")
    parser.add_argument("--git", metavar="REF", help="take the old header from this commit")
    options = parser.parse_args()
    if options.git and not options.headers:
        old, new = check_git(options.git, git_root())
        return report(compare_headers(old, new), {**{f"{options.git}:{path}": text for path, text in old.items()}, **new},
                      f"{options.git} ({len(old)} headers)", f"the working tree ({len(new)} headers)")
    if options.git:
        if len(options.headers) > 1:
            parser.error("with --git, give at most the new header")
        old_text = git_show(options.git, HEADER)
        new_path = options.headers[0]
        old_name = f"{options.git}:{HEADER}"
    else:
        if len(options.headers) != 2:
            parser.error("give the old and the new header")
        old_text = open(options.headers[0], encoding="utf-8").read()
        new_path = options.headers[1]
        old_name = options.headers[0]
    new_text = open(new_path, encoding="utf-8").read()
    return report(compare(old_text, new_text), {old_name: old_text, new_path: new_text}, old_name, new_path)


def report(result, texts, old_name, new_name):
    """Prints a comparison and returns the exit status: see the documentation of the module."""
    additions, breaks, old_version, new_version = result
    print(f"ABI {old_version} ({old_name}) -> {new_version} ({new_name}): "
          f"{len(additions)} additions, {len(breaks)} breaks")
    for name in additions:
        print(f"  added {name}")
    for line in breaks:
        print(f"  {line}")
    failed = False
    for name, text in texts.items():
        for statement in unread_statements(text):
            print(f"error: {name}: a statement that is not read as a declaration: {statement}", file=sys.stderr)
            failed = True
    error = verdict(breaks, old_version, new_version)
    if error:
        print(f"error: {error}", file=sys.stderr)
        failed = True
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
