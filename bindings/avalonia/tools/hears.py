#!/usr/bin/env python3
"""Checks that each class of FerroUI.Avalonia that reacts to a change of its own properties names them with [FerroHears].

FerroUI keeps changes to itself that nobody in .NET hears, and asks the attribute of the classes of these assemblies. One that reacts to a
property it does not name would never be told. Only properties whose values both sides read in place are kept back: numbers, states,
enumerations and structs. Of the direct ones `Parent` alone is asked for. Prints what is missing and ends with 1 when something is."""
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
SOURCE = os.path.join(HERE, "..", "src")
HANDLER = re.compile(r"override void (OnOwnPropertyChanged|OnPropertyChanged|OnPropertyChangedCore)\(AvaloniaPropertyChangedEventArgs \w+\)")
CLASS = re.compile(r"^(\s*)(?:public|internal|private|protected|sealed|abstract|static|unsafe|partial|\s)*\bclass (\w+)", re.M)
PROPERTY = re.compile(r"(?:Styled|Attached)Property<(?:global::)?([\w.?<>]+)> (\w+)Property\b")
# Values that are objects of .NET are always told.
OBJECTS = ("Brush", "Control", "Object", "object", "string", "String", "Template", "IEnumerable", "ICommand", "Theme", "Geometry", "Effect", "Transform", "Cursor",
           "Flyout", "FontFamily", "Collection", "IList", "Transition", "Visual", "Page", "Image", "Icon", "ContextMenu", "Culture", "BoxShadows", "Pen", "Interactive", "Element", "Trimming", "Formatter", "Binding")


def body(text, start):
    """The text of a member from its head: a block, or an expression."""
    brace, arrow = text.find("{", start), text.find("=>", start)
    if arrow >= 0 and (brace < 0 or arrow < brace):
        return text[arrow:text.index(";", arrow)]
    depth = 0
    for at in range(brace, len(text)):
        depth += (text[at] == "{") - (text[at] == "}")
        if depth == 0:
            return text[brace:at]
    return text[brace:]


def main():
    files = [os.path.join(folder, name) for folder, _, names in os.walk(SOURCE) for name in names if name.endswith(".cs") and f"{os.sep}obj{os.sep}" not in folder and f"{os.sep}bin{os.sep}" not in folder]
    texts = {path: open(path, encoding="utf-8").read() for path in files}
    plain = {name for text in texts.values() for kind, name in PROPERTY.findall(text) if not any(one in kind for one in OBJECTS)}
    plain.add("Parent")
    missing = []
    for path, text in sorted(texts.items()):
        if "Runtime" not in path:
            continue
        classes = [(m.start(), len(m.group(1).rsplit("\n", 1)[-1]), m.group(2)) for m in CLASS.finditer(text)]
        for handler in HANDLER.finditer(text):
            indent = handler.start() - text.rfind("\n", 0, handler.start()) - 1
            indent -= len(text[:handler.start()].rsplit("\n", 1)[-1].lstrip())
            start, _, owner = [c for c in classes if c[0] < handler.start() and c[1] < indent][-1]
            before = text[:start].rstrip().rsplit("\n", 1)[-1]
            named = re.search(r"FerroHears(?:\(([^)]*)\))?\]", before)
            names = set(re.findall(r'"(\w+)"', named.group(1) or "")) if named else set()
            if named and not names:
                continue
            for name in sorted(set(re.findall(r"\b(\w+)Property\b", body(text, handler.end()))) - names):
                if name in plain:
                    missing.append(f"{os.path.relpath(path, SOURCE)}: {owner} reacts to {name}")
    print("\n".join(sorted(set(missing))) or "every class names what it hears")
    return 1 if missing else 0


if __name__ == "__main__":
    sys.exit(main())
