#!/usr/bin/env python3
"""Names, for each class of FerroUI.Avalonia, the properties whose changes it reacts to itself, from the bodies of its handlers, those of the original too.

    python3 bindings/avalonia/tools/hears.py            fails when `Generated/Hears.g.cs` of a project is not what the sources say
    python3 bindings/avalonia/tools/hears.py --write    writes those files

.NET writes a value where both sides have it, and FerroUI tells .NET no change that nobody there hears. Both ask the attribute
`[FerroHears]` of the classes of these assemblies, so a class that reacts to a property has to name it: the names are read from the
handlers here, with the methods of the class a handler gives its change to. A class whose handler does not say which properties it means has
the attribute without names in its source. Changes of an inherited object are always told, and are not named."""
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
SOURCE = os.path.join(HERE, "..", "src")
ORIGINAL = os.path.join(HERE, "..", "..", "..", "third_party", "Avalonia", "src")
HANDLER = re.compile(r"override void (OnOwnPropertyChanged|OnPropertyChanged|OnPropertyChangedCore)\(AvaloniaPropertyChangedEventArgs (\w+)\)")
CLASS = re.compile(r"^([ \t]*)(?:(?:public|internal|private|protected|sealed|abstract|static|unsafe|partial)\s+)*class (\w+)", re.M)
SPACE = re.compile(r"^namespace ([\w.]+)", re.M)
PROPERTY = re.compile(r"(Styled|Attached|Direct)Property<([^;=]*?)> (\w+)Property\s*(?:=|\{|=>)([^;]*);")
# What .NET keeps as an object: a change of one that is inherited comes from FerroUI in any case.
OBJECTS = ("Control", "Object", "object", "Template", "IEnumerable", "ICommand", "Theme", "Geometry", "Effect", "Transform", "Cursor",
           "Flyout", "FontFamily", "Collection", "IList", "Transition", "Visual", "Page", "Image", "Icon", "ContextMenu", "Culture", "BoxShadows", "Pen", "Interactive", "Element", "Trimming", "Formatter", "Binding", "Predicate")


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


def read(files):
    return {path: open(path, encoding="utf-8-sig").read() for path in files}


def linked():
    """The files of the original the projects compile unchanged (those of `links.props` that `whole.props` names), with the project of each."""
    whole = set(re.findall(r'<Whole Include="([^"]+)"', open(os.path.join(HERE, "..", "whole.props"), encoding="utf-8").read()))
    text, project = open(os.path.join(HERE, "..", "links.props"), encoding="utf-8").read(), None
    for name, path in re.findall(r"== '([\w.]+)'\">|<Linked Include=\"([^\"]+)\"", text):
        project = name or project
        if path in whole:
            yield os.path.join(ORIGINAL, *path.split("/")), project


def reactions(text, start, change, seen):
    """A handler, and what the methods of its file do that it gives the change to."""
    found = body(text, start)
    for call in set(re.findall(rf"(?<![.\w])(\w+)\((?:[^()]*, *)?{change}(?:\.Property)?\b(?!\.)", found)) - seen:
        seen.add(call)
        for method in re.finditer(rf"\b(?:void|bool) {call}(?:<\w+>)?\((?:[^()]*, *)?Avalonia\w*(?:<[^>]*>)? (\w+)", text):
            found += reactions(text, method.end(), method.group(1), seen)
    return found


def main():
    files = [os.path.join(folder, name) for folder, _, names in os.walk(SOURCE) for name in names if name.endswith(".cs") and name != "Hears.g.cs" and f"{os.sep}obj{os.sep}" not in folder and f"{os.sep}bin{os.sep}" not in folder]
    projects_of = dict(linked())
    texts = read(files + sorted(projects_of))
    told, commands, inherited = set(), set(), set()
    for text in texts.values():
        for _, kind, name, made in PROPERTY.findall(text):
            if re.search(r"\bICommand\b", kind):
                commands.add(name)
            (inherited if re.search(r"inherits: *true", made) and any(one in kind for one in OBJECTS) else told).add(name)
    told -= inherited
    projects, whole = {}, set()
    for path, text in sorted(texts.items()):
        if path not in projects_of and "Runtime" not in path and "Originals" not in path:
            continue
        classes = [(m.start(), len(m.group(1).rsplit("\n", 1)[-1]), m.group(2)) for m in CLASS.finditer(text)]
        for handler in HANDLER.finditer(text):
            line = text[:handler.start()].rsplit("\n", 1)[-1]
            indent = len(line) - len(line.lstrip())
            start, depth, owner = [c for c in classes if c[0] < handler.start() and c[1] < indent][-1]
            if re.search(r"FerroHears\]", text[:start].rstrip().rsplit("\n", 1)[-1]):
                continue
            found = reactions(text, handler.end(), handler.group(2), set())
            names = set(re.findall(r"\b(\w+)Property\b", found)) & told
            if "typeof(ICommand)" in found:
                names |= commands
            if not names:
                continue
            if any(c[1] < depth and c[0] < start for c in classes if c[1] > 0 or not SPACE.search(text)) and depth > 4:
                print(f"{os.path.relpath(path, SOURCE)}: {owner} is inside another class: name what it hears there")
                return 1
            space = [m.group(1) for m in SPACE.finditer(text) if m.start() < start][-1]
            project = projects_of.get(path) or os.path.relpath(path, SOURCE).split(os.sep)[0]
            projects.setdefault(project, {}).setdefault((space, owner), set()).update(names)
            if path in projects_of and not re.search(rf"\bpartial class {owner}\b", text):
                whole.add((space, owner))
    stale = []
    for project, classes in sorted(projects.items()):
        lines = ["// <auto-generated/>", "// Written by bindings/avalonia/tools/hears.py from the handlers of the classes."]
        # A class of the original that is not partial takes no attribute: its assembly has it.
        for space, owner in sorted(whole & classes.keys()):
            lines.append(f"[assembly: global::FerroUI.Avalonia.Interop.FerroHearsOf(typeof(global::{space}.{owner}), {', '.join(chr(34) + name + chr(34) for name in sorted(classes.pop((space, owner))))})]")
        for space in sorted({space for space, _ in classes}):
            lines += ["", f"namespace {space}", "{"]
            for (_, owner), names in sorted((key, names) for key, names in classes.items() if key[0] == space):
                lines.append(f"    [global::FerroUI.Avalonia.Interop.FerroHears({', '.join(chr(34) + name + chr(34) for name in sorted(names))})] partial class {owner} {{ }}")
            lines.append("}")
        text, path = "\n".join(lines) + "\n", os.path.join(SOURCE, project, "Generated", "Hears.g.cs")
        if not os.path.exists(path) or open(path, encoding="utf-8").read() != text:
            stale.append(os.path.relpath(path, SOURCE))
            if "--write" in sys.argv:
                with open(path, "w", encoding="utf-8") as out:
                    out.write(text)
    # A project none of whose classes has a handler any more has no such file.
    for project in sorted(os.listdir(SOURCE)):
        path = os.path.join(SOURCE, project, "Generated", "Hears.g.cs")
        if project not in projects and os.path.exists(path):
            stale.append(os.path.relpath(path, SOURCE))
            if "--write" in sys.argv:
                os.remove(path)
    if stale and "--write" not in sys.argv:
        print("not what the handlers say, run `hears.py --write`: " + ", ".join(stale))
        return 1
    print("every class names what it hears" + (": " + ", ".join(stale) + " written" if stale else ""))
    return 0


if __name__ == "__main__":
    sys.exit(main())
