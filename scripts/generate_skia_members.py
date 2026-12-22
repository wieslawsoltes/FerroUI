#!/usr/bin/env python3
"""Write the bodies of the members of `SkiaSharp.g.cs` that no handwritten file has.

The generated file of the package has every member of the official one. A member that a file in
`Runtime` answers is left out of it; what is left is written here, from three sources:

* the C# signature of the member,
* the signatures of the functions in `bindings/skia/native/src/members.rs` (their names and types say
  which member they answer; the file is the table of the library as well),
* `bindings/skia/members.json`: conversions between types, defaults of left out parameters, other names.

A member is answered, in this order, by a reason why it is right as it is (`bindings/avalonia/unanswered.json`,
patterns that begin with `SkiaSharp.`), by its own values, by another member of its class with the same meaning,
or by a function of the library. A member without an answer throws `NotSupportedException`, never a wrong value.

    generate_skia_members.py            write the generated files, print the numbers
    generate_skia_members.py --check    fail when a generated file is out of date
    generate_skia_members.py --list     print every member with its group and its answer
"""
import fnmatch
import json
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
SKIA = ROOT / "bindings/skia"
SHARP = SKIA / "src/SkiaSharp/Generated/SkiaSharp.g.cs"
RUNTIME = SKIA / "src/SkiaSharp/Runtime"
TABLE = SKIA / "src/FerroUI.SkiaSharp.Interop/FerroSkiaMembers.g.cs"
RUST = SKIA / "native/src/members.rs"
DATA = SKIA / "members.json"
REASONS = ROOT / "bindings/avalonia/unanswered.json"

NUMBERS = {
    "float": "f32", "double": "f64", "int": "i32", "uint": "u32", "long": "i64", "ulong": "u64", "short": "i16",
    "ushort": "u16", "byte": "u8", "sbyte": "i8", "bool": "bool", "nint": "isize", "nuint": "usize", "char": "u16",
}
NATIVE_NUMBERS = {
    "f32": "float", "f64": "double", "i32": "int", "u32": "uint", "i64": "long", "u64": "ulong", "i16": "short",
    "u16": "ushort", "u8": "byte", "i8": "sbyte", "bool": "byte", "isize": "nint", "usize": "nuint",
}
# What calls a delegate back, of `SKReleases`: when memory, or when a texture is free.
RELEASES = {
    "Release": ("Done", "delegate* unmanaged[Cdecl]<void*, void*, void>"),
    "TextureRelease": ("TextureDone", "delegate* unmanaged[Cdecl]<void*, void>"),
}
SPANS = re.compile(r"^(?:ReadOnly)?Span<(.+)>$")


def short(kind):
    """The name of a type as the class that uses it would write it."""
    kind = kind.replace("global::SkiaSharp.", "").replace("global::System.", "").strip()
    kind = re.sub(r"^System\.", "", kind).replace("IntPtr", "nint")
    kind = re.sub(r"^Nullable<(.+)>$", r"\1?", kind)
    return kind


def snake(name):
    name = re.sub(r"^(SK|Sk)(?=[A-Z])", "", name)
    name = re.sub(r"^GR(?=[A-Z])", "Gr", name)
    name = re.sub(r"(?<=[a-z0-9])(?=[A-Z])|(?<=[A-Z])(?=[A-Z][a-z])", "_", name)
    return name.lower().replace("__", "_")


def pascal(name):
    return "".join(part[:1].upper() + part[1:] for part in name.split("_"))


def split(text):
    """Split a parameter list at the commas of its own level."""
    parts, depth, start = [], 0, 0
    for index, letter in enumerate(text):
        if letter in "<([{":
            depth += 1
        elif letter in ">)]}" and not (letter == ">" and text[index - 1] in "-="):
            depth -= 1
        elif letter == "," and depth == 0:
            parts.append(text[start:index])
            start = index + 1
    parts.append(text[start:])
    return [part.strip() for part in parts if part.strip()]


class Param:
    def __init__(self, text):
        text, _, default = text.partition(" = ")
        self.default = default.strip() or None
        words = re.sub(r"^(\[[^\]]+\]\s+)+", "", text.strip()).split(" ")
        self.mod = ""
        while words[0] in ("out", "ref", "in", "this", "params", "scoped"):
            self.mod = words.pop(0)
        self.name = words[-1]
        self.type = short(" ".join(words[:-1]))
        self.plain = self.type.rstrip("?") if self.type.rstrip("?") not in NUMBERS else self.type

    def __repr__(self):
        return (self.mod + " " if self.mod else "") + f"{self.type} {self.name}"


class Member:
    def __init__(self, cls, line, indent, head, tail):
        self.cls, self.line, self.indent, self.head, self.tail = cls, line, indent, head, tail
        self.static = bool(re.search(r"\bstatic\b", head.split("(")[0]))
        self.answer = self.body = self.group = None
        self.branch = 0
        words = head.split("(")[0]
        self.kind, self.params, self.ret = "method", [], None
        constant = re.match(r".*\bstatic (?:readonly )?(\S+) (\w+) = $", head)
        operator = re.match(r".* (implicit|explicit) operator (\S+)\((.*)\)$", head)
        symbol = re.match(r".* (\S+) operator (\S+)\((.*)\)$", head)
        index = re.match(r".* (\S+) this\[(.*)\]$", head)
        method = re.match(r"(?:(.*) )?([\w.<>:]+)\((.*)\)( where .*| : .*)?$", head)
        if constant:
            self.kind, self.ret, self.name = "constant", short(constant[1]), constant[2]
        elif operator:
            self.kind, self.name, self.ret = "conversion", operator[1], short(operator[2])
            self.params = [Param(part) for part in split(operator[3])]
        elif symbol:
            self.kind, self.name, self.ret = "operator", symbol[2], short(symbol[1])
            self.params = [Param(part) for part in split(symbol[3])]
        elif index:
            self.kind, self.name, self.ret = "index", "this", short(index[1])
            self.params = [Param(part) for part in split(index[2])]
        elif method:
            self.name = method[2].rpartition(".")[2]
            self.explicit = "." in method[2]
            self.params = [Param(part) for part in split(method[3])]
            before = (method[1] or "").split(" ")
            while before and before[0] in ("public", "protected", "internal", "private", "static", "virtual", "override",
                                           "abstract", "unsafe", "new", "sealed"):
                before.pop(0)
            self.ret = short(" ".join(before)) if before else None
            if not before:
                self.kind = "constructor"
        else:
            words = head.split(" ")
            self.kind, self.name, self.ret = "property", words[-1], short(words[-2])

    @property
    def ret_text(self):
        """The type of the answer as the generated file writes it."""
        return re.sub(r"\b(Span)<(SK\w+)>", r"\1<global::SkiaSharp.\2>", self.ret).replace("Span<", "global::System.Span<", 1)

    @property
    def path(self):
        inside = ", ".join(map(repr, self.params))
        name = self.name if self.kind != "constructor" else ".ctor"
        text = f"SkiaSharp.{self.cls}.{name}"
        return text if self.kind in ("property", "constant") else f"{text}({inside})"

    @property
    def shown(self):
        """The name in the file of reasons, as `scripts/avalonia_unanswered.py` writes it: the names of the parameters without their types."""
        name = "new" if self.kind == "constructor" else self.name
        return f"SkiaSharp.{self.cls}.{name}" + ("" if self.kind in ("property", "constant") else f"({', '.join(p.name for p in self.params)})")

    @property
    def key(self):
        """What makes two members of one class the same: the name and the types of the parameters."""
        plain = lambda p: ("ref " if p.mod in ("out", "ref", "in") else "") + p.type.replace("?", "").replace("IO.", "")
        return self.cls, self.kind, self.name, tuple(map(plain, self.params))

    @property
    def result(self):
        """The type of the answer: that of the last word of an override is the same as that of the base."""
        return self.ret.rstrip("?") if self.ret and self.ret.rstrip("?") not in NUMBERS else self.ret


class Sharp:
    """What the C# side has: classes, their members, enumerations."""

    HEAD = re.compile(r"^( *)(?:public|internal|protected|private)[\w ]* (class|struct|enum|interface) ([\w<>]+)(?: : (.*))?$")

    def __init__(self, text):
        self.lines = text.split("\n")
        self.kinds, self.bases, self.enums, self.stubs, self.members = {}, {}, {}, [], {}
        self.flags, self.delegates, self.ends = set(), {}, {}
        stack = []
        for number, line in enumerate(self.lines):
            head = self.HEAD.match(line)
            if head:
                name = head[3].split("<")[0]
                name = ".".join([entry[1] for entry in stack] + [name])
                stack.append((len(head[1]), name.split(".")[-1], name))
                stack[-1] = (len(head[1]), head[3].split("<")[0], name)
                self.kinds[name] = head[2]
                self.bases[name] = [short(part) for part in split(head[4])] if head[4] else []
                self.members.setdefault(name, [])
                if head[2] == "enum":
                    self.enums[name] = (NUMBERS.get(short(head[4] or "int"), "i32"), [])
                    if self.lines[number - 1].strip() == "[global::System.Flags]":
                        self.flags.add(name)
                continue
            if re.match(r"^ *}$", line) and stack and len(line) - 1 == stack[-1][0]:
                self.ends[stack[-1][2]] = number
                stack.pop()
                continue
            if not stack:
                shape = re.match(r"^ *public delegate (\S+) (\w+)\((.*)\);$", line)
                if shape:
                    self.delegates[shape[2]] = (short(shape[1]), [Param(part) for part in split(shape[3])])
                continue
            name = stack[-1][2]
            if name in self.enums:
                value = re.match(r"^ *(\w+) = unchecked\(\(\w+\)(-?\d+)u?\),$", line)
                if value:
                    self.enums[name][1].append((value[1], int(value[2])))
                continue
            member = self.member(name, number, line)
            if member:
                self.members[name].append(member)

    def member(self, name, number, line):
        indent = len(line) - len(line.lstrip())
        text = line.strip()
        if text.startswith(("//", "[")) or not text or "// a field of the generator" in text:
            return None
        constant = re.match(r"(public static (?:readonly )?\S+ \w+ = )(.*;)$", text)
        if constant and " const " not in text:
            member = Member(name, number, indent, constant[1], constant[2])
            self.stubs.append(member)
            return member
        body = re.match(r"(.*?[\w\])>]) (\{.*\})$", text)
        if not body or text.startswith("private "):
            return None
        head, tail = body[1], body[2]
        depth = head.count("(") - head.count(")")
        while depth > 0:
            more = tail.index(") {") + 1
            head, tail = head + " " + tail[:more], tail[more:].strip()
            depth = head.count("(") - head.count(")")
        head = re.sub(r"\) : base\([^)]*\)$", ")", head)
        member = Member(name, number, indent, head, tail)
        if re.match(r"^\{ (get|protected set|set|protected get|init); (?:(protected )?(set|init); )?\}$", tail):
            member.auto = True
            if tail != "{ get; }":
                return member
        if re.search(r"\bbase\.\w+(\(.*?\)|)?;", tail) and member.kind == "method":
            member.passes = True
            return member
        self.stubs.append(member)
        return member

    def own(self, text):
        """The members that a handwritten file has: the names and the signatures are enough."""
        cls, outer, branch = None, [], 0
        for line in text.split("\n"):
            if line.startswith("#"):
                branch = {"#if": 1, "#else": 2}.get(line.split(" ")[0], 0)
                continue
            head = re.match(r"^( *)(?:public|internal)[\w ]* (class|struct) (\w+)", line)
            if head:
                depth = (len(head[1]) - 4) // 4
                outer = outer[:depth] + [head[3]]
                cls = ".".join(outer)
                self.members.setdefault(cls, [])
                self.kinds.setdefault(cls, head[2])
                continue
            if cls is None or len(line) - len(line.lstrip()) != 4 + 4 * len(outer):
                continue
            text = line.strip()
            if not re.match(r"(public|internal|protected)\b", text):
                continue
            constant = re.match(r"(public static (?:readonly )?\S+ \w+) =[^>].*;$", text)
            if constant:
                member = Member(cls, -1, 8, constant[1], "")
            else:
                head = text
                arrow = re.search(r"(?<![=<>!]) (=>|\{)", head)
                head = head[:arrow.start()] if arrow else head
                head = re.sub(r"\) : (this|base)\(.*$", ")", head).rstrip(";{ ")
                if "(" in head and head.count("(") != head.count(")"):
                    continue
                if " operator " in head or "=" in head.split("(")[0]:
                    continue
                member = Member(cls, -1, 8, head.replace(" unsafe ", " "), "")
            member.answer, member.branch = "own", branch
            self.members[cls].append(member)

    def derives(self, name, base):
        while name and name != base:
            up = self.bases.get(name) or [None]
            name = up[0]
        return name == base


class Native:
    """One function of `members.rs`."""

    def __init__(self, index, name, params, ret):
        self.index, self.name, self.params, self.ret = index, name, params, ret


class Rust:
    def __init__(self, text):
        self.functions = {}
        start = text.find("members! {")
        self.text = text[start:] if start >= 0 else ""
        shape = re.compile(r"^    fn (\w+)\(([^{]*?)\)(?: -> ([^{]+?))? \{", re.M | re.S)
        signature = []
        for index, match in enumerate(shape.finditer(self.text)):
            params = []
            for part in split(" ".join(match[2].split())):
                name, _, kind = part.partition(":")
                params.append((name.strip(), kind.strip()))
            ret = " ".join(match[3].split()) if match[3] else None
            self.functions[match[1]] = Native(index, match[1], params, ret)
            signature.append(match[1] + "(" + "".join(f"{n}:{k}," for n, k in params) + ")" + (ret or "") + ";")
        self.count = len(signature)
        self.hash = 0xCBF29CE484222325
        for letter in "".join(signature).encode():
            if letter not in b" \n\t":
                self.hash = ((self.hash ^ letter) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF


class Missing(Exception):
    pass


class Writer:
    def __init__(self, sharp, rust, data):
        self.sharp, self.rust, self.data = sharp, rust, data
        self.used = {}

    # ---- types

    def number(self, kind):
        """The number that a C# type is for Rust."""
        kind = kind.rstrip("?")
        if kind in NUMBERS:
            return NUMBERS[kind]
        if kind in self.sharp.enums:
            return self.sharp.enums[kind][0]
        return self.data["numbers"].get(kind)

    def is_object(self, kind):
        return self.sharp.derives(kind, "SKObject")

    def same(self, native, kind):
        """Whether the C# type has the shape of the Rust type."""
        kind = kind.rstrip("?")
        return kind in self.data["shapes"].get(native, []) or (native in NATIVE_NUMBERS and self.number(kind) == native)

    # ---- values of a class

    def properties(self, cls):
        """The properties of a class that it has with and without `FERRO_SKIA_V4`."""
        found = [m for m in self.sharp.members.get(cls, []) if m.kind == "property" and not m.static and " static " not in m.head]
        other = {m.name for m in found if m.branch == 2}
        return [m for m in found if not m.branch or m.branch == 1 and m.name in other]

    def chain(self, cls):
        """A class and those it derives from."""
        while cls:
            yield cls
            cls = (self.sharp.bases.get(cls) or [None])[0]

    def conversion(self, have, need):
        """The rule that makes a value of one type from one of another, or of a class it derives from."""
        return next((self.data["conversions"][f"{c} -> {need}"] for c in self.chain(have) if f"{c} -> {need}" in self.data["conversions"]), None)

    def check(self, param):
        """The line that refuses a parameter that is not there, for a type that can be."""
        kind = param.type.rstrip("?")
        if kind in ("string", "IO.Stream") or kind.endswith("[]") or self.is_object(kind):
            return f"if ({param.name} == null) throw new global::System.ArgumentNullException(nameof({param.name})); "
        return ""

    def find(self, cls, name, kinds=("property",)):
        while cls:
            for member in self.sharp.members.get(cls, []):
                if member.kind in kinds and member.name == name:
                    return member
            cls = (self.sharp.bases.get(cls) or [None])[0]
        return None

    # ---- the four ways to an answer

    def values(self, m):
        """Members that follow from the values of the type."""
        cls, own = m.cls, self.sharp.kinds.get(m.cls)
        value = self.data["values"].get(cls, {})
        stored = [p for p in self.properties(cls) if getattr(p, "auto", False) and p.tail != "{ get; }" or p.name in value.get("stored", [])]
        names = value.get("fields") or [p.name for p in stored]
        both = lambda left, right: (f"{left}{names[0]} == {right}{names[0]}" if len(names) == 1 else
                                    f"({', '.join(left + n for n in names)}) == ({', '.join(right + n for n in names)})")
        if own == "struct" and names:
            if m.name == "Equals" and m.params[0].type == cls:
                return f"{{ return {both('', m.params[0].name + '.')}; }}"
            if m.name == "Equals":
                return f"{{ return {m.params[0].name} is global::SkiaSharp.{cls} value && Equals(value); }}"
            if m.name == "GetHashCode":
                return "{ return " + (names[0] if len(names) == 1 else f"({', '.join(names)})") + ".GetHashCode(); }"
            if m.kind == "operator" and m.name in ("==", "!="):
                left, right = (p.name for p in m.params)
                return f"{{ return {'!' if m.name == '!=' else ''}{left}.Equals({right}); }}"
        if m.kind == "property" and m.name in value.get("stored", []):
            return "{ get; }"
        if m.kind == "constructor" and m.path in self.data["bases"]:
            return "{ }"
        if m.kind == "constructor" and (own == "struct" or value):
            return self.construct(m, value, names)
        if m.kind == "constant" and f"{cls}.{m.name}" in self.data["constants"]:
            return self.data["constants"][f"{cls}.{m.name}"] + ";"
        if m.kind == "property" and f"{cls}.{m.name}" in self.data["constants"]:
            return "{ get => " + self.data["constants"][f"{cls}.{m.name}"] + "; }"
        if m.kind == "property" and m.name.startswith("Has") and self.find(cls, m.name[3:]) and self.find(cls, m.name[3:]).ret.endswith("?"):
            return f"{{ get => {m.name[3:]}.HasValue; }}"
        if m.name == "ToString" and "text" in value:
            return f"{{ return {value['text']}; }}"
        if m.kind == "property" and m.name in value.get("reads", {}):
            return f"{{ get => {value['reads'][m.name]}; }}"
        spans = value.get("spans", {})
        if m.kind == "property" and m.name in spans:
            return f"{{ get {{ unsafe {{ return new {m.ret_text}((void*){spans[m.name][0]}, (int){spans[m.name][1]}); }} }} }}"
        listed = SPANS.match((m.params[0].type if m.params else m.ret) or "") if m.kind == "method" and len(m.params) < 2 else None
        if listed and re.match(r"Set|Get\w*Span$", m.name):
            read = next((p for c in self.chain(cls) for p in self.properties(c) if p.ret == f"Span<{listed[1]}>" and p.name in self.data["values"].get(c, {}).get("spans", {})), None)
            if read:
                return f"{{ {m.params[0].name}.CopyTo({read.name}); }}" if m.params else f"{{ return {read.name}; }}"
        if m.name == "GetEnumerator" and m.kind == "method":
            if getattr(m, "explicit", False):
                return "{ return GetEnumerator(); }"
            if self.find(cls, "Count") and self.find(cls, "this", ("index",)):
                return "{ for (int i = 0; i < Count; i++) yield return this[i]; }"
        if m.kind == "method" and m.name.startswith("With") and "with" in value:
            return f"{{ return {value['with'].replace('*', f'{m.name}({m.params[0].name})')}; }}"
        if m.kind == "conversion" and own == "struct" and self.sharp.kinds.get(m.params[0].type) == "struct":
            left, right = ({p.name for p in self.properties(c) if getattr(p, "auto", p.answer == "own")} for c in (m.ret, m.params[0].type))
            if left and (left <= right or right <= left or m.ret.lower() == m.params[0].type.lower()):
                name = m.params[0].name
                return "{ return new global::SkiaSharp." + m.ret + " { " + ", ".join(f"{n} = {name}.{n}" for n in sorted(left & right)) + " }; }"
        floats = value.get("floats")
        if floats:
            if m.kind == "property" and m.name == "Values":
                read = f"new float[] {{ {', '.join(floats)} }}"
                if "set" in value:
                    write = " ".join(f"{name} = value[{i}];" for i, name in enumerate(floats))
                    return (f"{{ get => {read}; set {{ if (value == null) throw new global::System.ArgumentNullException(nameof(value)); "
                            f"if (value.Length != {len(floats)}) throw new global::System.ArgumentException(\"There must be exactly {len(floats)} values.\", nameof(value)); {write} }} }}")
                return f"{{ get => {read}; }}"
            if m.kind == "index":
                x, y = (p.name for p in m.params)
                return (f"{{ get {{ global::System.ArgumentOutOfRangeException.ThrowIfGreaterThan((uint){x}, 2u, nameof({x})); "
                        f"global::System.ArgumentOutOfRangeException.ThrowIfGreaterThan((uint){y}, 2u, nameof({y})); return Values[{y} * 3 + {x}]; }} }}")
        if cls == "SkiaExtensions" and m.name.startswith("Is") and m.params[0].type in self.sharp.enums:
            kind, word = m.params[0].type, m.name[2:]
            found = [name for name, _ in self.sharp.enums[kind][1] if word in name]
            if found:
                return "{ return " + m.params[0].name + " is " + " or ".join(f"global::SkiaSharp.{kind}.{name}" for name in found) + "; }"
        if m.kind == "property" and m.name.startswith("Is"):
            for p in self.properties(cls):
                if p.name in names and p.ret in self.sharp.flags and any(name == m.name[2:] for name, _ in self.sharp.enums[p.ret][1]):
                    return f"{{ get => ({p.name} & global::SkiaSharp.{p.ret}.{m.name[2:]}) != 0; }}"
        shift = value.get("bytes")
        if shift and m.kind == "property" and m.name in shift[1]:
            return f"{{ get => (byte)({names[0]} >> {shift[0].replace('*', m.name)}); }}"
        if value.get("number") and m.kind == "conversion":
            name = m.params[0].name
            if m.ret == value["number"]:
                return f"{{ return {name}.{names[0]}; }}"
            if m.params[0].type == value["number"]:
                return f"{{ return new global::SkiaSharp.{cls}({name}); }}"
        if m.name == "Dispose" and not m.params and m.kind == "method" and self.find(cls, "Dispose", ("method",)):
            if any(o.name == "Dispose" and o.params for o in self.sharp.members[cls]):
                return "{ Dispose(true); global::System.GC.SuppressFinalize(this); }"
        info = self.data["through"].get(cls)
        if info and m.kind == "property" and not m.static and self.find(info[0], m.name) and self.find(info[0], m.name).ret == m.ret:
            return f"{{ get => {info[1]}.{m.name}; }}"
        return None

    def construct(self, m, value, names):
        """A constructor of a value: every parameter goes to the property with its name."""
        cls, lines = m.cls, ["this = default;"] if self.sharp.kinds[m.cls] == "struct" else []
        floats = value.get("floats", [])
        left = {k: v for k, v in value.get("defaults", {}).items()}
        for p in m.params:
            if p.type == "float[]":
                return f"{{ this = default; Values = {p.name}; }}" if "set" in value else (
                    f"{{ if ({p.name} == null) throw new global::System.ArgumentNullException(nameof({p.name})); "
                    f"if ({p.name}.Length != {len(floats)}) throw new global::System.ArgumentException(\"There must be exactly {len(floats)} values.\", nameof({p.name})); "
                    + "this = default; " + " ".join(f"{name} = {p.name}[{i}];" for i, name in enumerate(floats)) + " }")
            if len(m.params) == 1 and len(floats) > 1:
                return "{ this = default; " + " ".join(f"{name} = {p.name};" for name in floats) + " }"
            if len(m.params) == 1 and len(names) == 1:
                lines.append(f"{names[0]} = {p.name};")
                left.pop(names[0], None)
                continue
            key = self.data["names"].get(p.name, p.name).replace("_", "").lower()
            target = next((n for n in names + floats if n.lstrip("_").lower() == key), None)
            if target is None:
                return None
            kind = self.find(cls, target)
            cast = f"(global::SkiaSharp.{kind.ret})" if kind and kind.ret in self.sharp.enums and p.type not in self.sharp.enums else ""
            lines.append(f"{target} = {cast}{p.name};")
            left.pop(target, None)
        lines += [f"{name} = {text};" for name, text in left.items()]
        return "{ " + " ".join(lines) + " }" if lines else None

    def streams(self, m):
        """`OnX` of a stream over one of .NET: the same as `X`."""
        if not (m.name.startswith("On") and " override " in m.head and self.sharp.derives(m.cls, "SKObject")):
            return None
        name = re.sub(r"^On(Get)?", "", m.name)
        if m.params and m.params[0].type == "nint" and len(m.params) == 2:
            buffer, size = (p.name for p in m.params)
            if m.ret == "bool":
                return f"{{ unsafe {{ return WriteSpan(new global::System.ReadOnlySpan<byte>((void*){buffer}, checked((int){size}))); }} }}"
            return f"{{ return {name}({buffer}, checked((int){size})); }}"
        target = self.find(m.cls, name, ("property", "method"))
        if target is None:
            return None
        call = name if target.kind == "property" else f"{name}({', '.join('checked((int)' + p.name + ')' if p.type == 'nint' else p.name for p in m.params)})"
        return f"{{ {'return ' if m.ret != 'void' else ''}{call}; }}"

    def convert(self, source, kind):
        """The C# expression that makes a value of the type `kind` from a parameter, or None."""
        have, need = source.type.rstrip("?") if source.type.rstrip("?") not in NUMBERS else source.type, kind
        if have == need.rstrip("?") or source.type == need:
            return source.name, False
        # The type is written: without it the call could mean the member itself.
        if self.is_object(have) and self.sharp.derives(have, need.rstrip("?")):
            return f"({self.name(need.rstrip('?'))}){source.name}", False
        if (have, need) in (("char", "int"), ("int", "long")):
            return f"({need}){source.name}", False
        if (have, need) == ("ulong", "long"):
            return f"checked((long){source.name})", False
        if (have, need) == ("string", "ReadOnlySpan<char>"):
            return f"global::System.MemoryExtensions.AsSpan({source.name})", False
        span = SPANS.match(need)
        if span and have in (span[1] + "[]", f"Span<{span[1]}>"):
            return f"(global::System.{need.replace(span[1], self.name(span[1]))}){source.name}", False
        rule = self.conversion(have, need.rstrip("?"))
        if rule:
            return rule["call"].replace("*", source.name), rule.get("owned", False)
        return None

    def forward(self, m, own=False):
        """Another member of the class with the same meaning, whose parameters these are; with `own` a handwritten one."""
        names = self.data["forwards"].get(f"{m.cls}.{m.name}", [m.name])
        best = None
        if m.kind == "conversion":
            names = self.data["forwards"].get(f"{m.cls}.{m.name}", [])
        for name in names:
            cls, _, name = name.rpartition(".")
            for target in self.sharp.members.get(cls or m.cls, []):
                if target is m or target.name != name or target.kind not in ("method", "constructor") or target.answer != "own" and (own or not target.body or target.group == "right"):
                    continue
                if m.kind == "constructor" or target.kind == "constructor":
                    continue
                if not cls and m.static != target.static and not (m.static and False):
                    if m.static or not target.static:
                        continue
                if " internal " in " " + target.head and name == m.name:
                    continue
                found = self.arguments(m, target, cls)
                if found and (best is None or found[0] < best[0]):
                    best = found + (target, cls)
        if best is None:
            rule = self.conversion(m.params[0].type.rstrip("?"), m.result) if own and m.static and m.kind == "method" and len(m.params) == 1 else None
            return f"{{ {self.check(m.params[0])}return {rule['call'].replace('*', m.params[0].name)}; }}" if rule else None
        _, arguments, owned, back, target, cls = best
        call = f"{cls + '.' if cls else ''}{target.name}({', '.join(arguments)})"
        leave = "return;" if m.ret == "void" else "return default;"
        before = "".join(f"{self.check(p)}using var {name} = {text}; if ({name} == null) {leave} " for p, name, text in owned)
        for p in m.params:
            if p.mod == "out" and not any(re.search(rf"\bout {p.name}\b", a) for a in arguments):
                return None
        if back == "write":
            sink = next(p for p in m.params if p.name == "dst")
            store = f"data.SaveTo({sink.name}); return true;" if sink.type == "IO.Stream" else f"return {sink.name}.WriteSpan(data.AsSpan());"
            check = f"if ({sink.name} == null) throw new global::System.ArgumentNullException(nameof({sink.name})); "
            return f"{{ {check}{before}using var data = {call}; if (data == null) return false; {store} }}"
        same = m.result == target.result or m.ret == "void"
        rule = self.conversion(target.result, m.result)
        text = call if same else rule["call"].replace("*", call) if rule else f"({self.name(m.ret)})({call})"
        return f"{{ {before}{'return ' if m.ret != 'void' else ''}{text}; }}"

    def arguments(self, m, target, cls):
        """The arguments for a call of `target`, with a cost, or None."""
        back = None
        if m.result != target.result and m.ret != "void":
            if m.ret == "bool" and target.result == "SKData" and any(p.name == "dst" for p in m.params):
                back = "write"
            elif not (self.conversion(target.result or "", m.result or "") or self.number(m.ret or "") and self.number(target.ret or "") and m.ret in NUMBERS and target.ret in NUMBERS):
                return None
        left = [p for p in m.params if not (back and p.name == "dst")]
        for name in self.data["ignored"].get(f"{m.cls}.{m.name}", []):
            left = [p for p in left if p.name != name]
        fixed = self.data["defaults"].get(f"{m.cls}.{m.name}", {})
        taken, result, owned, cost = set(), [], [], 0
        gone = [p for p in m.params if p not in left]
        for t in target.params:
            choice = None
            order = [p for p in left if p.name == t.name] + [p for p in left if p.name != t.name]
            for p in order:
                if p in taken or (p.mod == "out") != (t.mod == "out"):
                    continue
                if p.mod == "out":
                    if p.type == t.type or p.plain == t.plain:
                        choice = (f"out {p.name}", 0, False, p)
                        break
                    continue
                made = self.convert(p, t.type)
                if made:
                    text, own = made
                    price = 0 if text == p.name else 2
                    price += 0 if p.name == t.name else 1
                    if p.name != t.name and price == 1 and p.type in NUMBERS and any(o.name == p.name for o in target.params):
                        continue
                    choice = (text, price, own, p)
                    break
            if choice is None and t.mod == "out":
                result.append("out _")
                continue
            if choice is None and t.name in fixed:
                result.append(str(fixed[t.name]))
                cost += 1
                continue
            if choice is None and t.default is not None and not any(p.name == t.name for p in left):
                cost += 1
                continue
            if choice is None:
                wrapped = self.gather(left, taken, t)
                if wrapped is None:
                    return None
                result.append(wrapped)
                cost += 2
                continue
            text, price, own, p = choice
            taken.add(p)
            cost += price
            if own:
                name = p.name + "Made"
                owned.append((p, name, text))
                text = name
            named = len(result) != target.params.index(t)
            result.append(f"{t.name}: {text}" if named and t.mod != "out" else (f"in {text}" if t.mod == "in" else text))
        if any(p not in taken for p in left):
            return None
        if not cls and target.key == m.key:
            return None
        return cost, result, owned, back

    def gather(self, left, taken, t):
        """A value made of several parameters: a point of x and y, a style of weight, width and slant."""
        parts = self.data["made"].get(t.type.rstrip("?"))
        if not parts:
            return None
        found = []
        for names in parts:
            found = [next((p for p in left if p not in taken and p.name == name), None) for name in names]
            if all(found):
                break
        else:
            return None
        taken.update(found)
        return f"new global::SkiaSharp.{t.type.rstrip('?')}({', '.join(p.name for p in found)})"

    # ---- a function of the library

    def native(self, m):
        prefix = snake(m.cls.replace(".", "_SK")) if "." not in m.cls else "_".join(snake(part) for part in m.cls.split("."))
        prefix = self.data["prefixes"].get(m.cls, prefix)
        word = "new" if m.kind == "constructor" else self.data["names"].get(m.name, snake(m.name))
        bases = [f"{prefix}_{word}"]
        if m.kind in ("property", "index"):
            bases.append(f"{prefix}_get_{word}")
        bases = self.data["functions"].get(f"{m.cls}.{m.name}", bases)
        other = self.data["receivers"].get(m.cls)
        if other:
            bases.append(f"{other['prefix']}_{word}")
        tried = []
        for base in bases:
            tried += sorted((f for f in self.rust.functions.values() if f.name == base or f.name.startswith(base + "_")), key=lambda f: (len(f.name), f.name))
        for function in tried:
            try:
                return function, Call(self, m, function).body()
            except Missing as why:
                m.why = f"{function.name}: {why}"
        return None

    def name(self, kind):
        return kind if kind.rstrip("?") in NUMBERS or kind in ("string", "object") else f"global::SkiaSharp.{kind}"

    def answer(self, m):
        own = self.values(m) or self.streams(m)
        if own:
            return "value", own
        own = self.forward(m, True)
        if own:
            return "member", own
        found = self.native(m)
        if found:
            self.used.setdefault(found[0].name, []).append(m.path)
            return found[0].name, found[1]
        own = self.forward(m)
        if own:
            return "member", own
        return None


class Call:
    """The C# body that calls one function for one member."""

    def __init__(self, writer, m, function):
        self.w, self.m, self.f, self.data = writer, m, function, writer.data
        self.left = [p for p in m.params if p.name not in self.data["ignored"].get(f"{m.cls}.{m.name}", [])]
        self.taken = []
        self.before, self.fixed, self.args, self.keep, self.after = [], [], [], [], []
        self.lists, self.value, self.made = [], None, None
        self.spare = 0
        self.fixes = self.data["defaults"].get(f"{m.cls}.{m.name}", {})
        self.other = self.data["receivers"].get(m.cls)

    def name(self, word):
        used = {p.name for p in self.m.params}
        self.spare += 1
        name = f"{word}{self.spare}"
        while name in used:
            self.spare += 1
            name = f"{word}{self.spare}"
        return name

    def take(self, param):
        if param not in self.taken:
            self.taken.append(param)
        return param

    def free(self, test):
        return next((p for p in self.left if p not in self.taken and test(p)), None)

    def called(self, param):
        name = snake("x" + param.name[:1].upper() + param.name[1:])[2:]
        return self.data["names"].get(param.name, name)

    def pin(self, kind, text):
        name = self.name("p")
        self.fixed.append(f"fixed ({kind}* {name} = {text})")
        return name

    def need(self, param):
        """An argument that must be there."""
        self.before.append(f"if ({param.name} == null) throw new global::System.ArgumentNullException(nameof({param.name}));")

    def handle(self, kind, text, write):
        """The expression for the native object of a C# object."""
        cls = kind.rstrip("?")
        rule = next((self.data["handles"][c] for c in self.chain(cls) if c in self.data["handles"]), {})
        if write:
            if "written" in rule:
                self.after.append(f"{text}.{rule['written']};")
            if not rule.get("alone"):
                self.before.append("global::FerroUI.SkiaSharp.Interop.FerroSkiaRing.FlushCurrentIfNativeRefs();")
            if "write" in rule:
                return f"{text}.{rule['write']}"
        return f"{text}.{rule['read']}" if "read" in rule else f"(void*){text}._handle"

    def chain(self, cls):
        while cls:
            yield cls
            cls = (self.w.sharp.bases.get(cls) or [None])[0]

    def body(self):
        params, index = self.f.params, 0
        while index < len(params):
            index += self.argument(params, index)
        for name, most in self.data["limits"].get(f"{self.m.cls}.{self.m.name}", {}).items():
            if any(p.name == name for p in self.m.params):
                self.before.append(f"if ({name} > {most}) throw new global::System.ArgumentOutOfRangeException(nameof({name}), \"The value must be in the range of 0 to {most}.\");")
        for first, second in [self.data["paired"].get(f"{self.m.cls}.{self.m.name}", ("", ""))]:
            if any(p.name == second for p in self.m.params):
                self.before.append(f"if ({second} != null && {second}.Length != {first}.Length) throw new global::System.ArgumentException(\"There must be as many values as there are {first}.\", nameof({second}));")
        cut = self.free(lambda p: p.mod == "out" and p.type == "string") if self.data["room"].get(self.f.name, {}).get("units") else None
        if cut:
            self.take(cut)
        rest = [p for p in self.left if p not in self.taken]
        if rest:
            raise Missing(f"{rest[0]!r} has no place")
        return self.text()

    def argument(self, params, index):
        """Write the arguments that begin at `index`; the number of parameters they answer."""
        name, kind = params[index]
        after = params[index + 1] if index + 1 < len(params) else ("", "")
        if name == "this":
            return self.receiver(kind)
        if after[0] == name + "_size" and params[index + 2][0] == "encoding":
            return self.words()
        if after[0] == name + "_count":
            return self.slice(name, kind)
        if after[0] == name + "_capacity":
            return self.list(name, kind)
        if after[0] == re.sub("_info$", "", name) + "_pixels":
            return self.pixmap(name)
        if kind in RELEASES:
            return self.release(name, kind)
        found = re.match(r"Option<&(mut )?(.+)>$", kind)
        if found:
            write, inner = bool(found[1]), found[2]
            if inner in self.data["objects"]:
                return self.object(name, inner, write)
            return self.out(name, inner) if write else self.shape(name, inner)
        return self.number(name, kind)

    def receiver(self, kind):
        found = re.match(r"Option<&(mut )?(.+)>$", kind)
        write, inner = bool(found[1]), found[2]
        types = self.data["objects"].get(inner)
        m = self.m
        if types and any(self.w.sharp.derives(m.cls, t) for t in types) and not m.static:
            self.before += [text for text in [self.data["ready"].get(f"{m.cls}.{m.name}", self.data["ready"].get(m.cls))] if text]
            self.args.append(self.handle(m.cls, "this", write))
            self.keep.append("this")
            return 1
        if self.other and inner == self.other["object"] and not m.static:
            text = self.name("font")
            self.before.append(f"var {text} = {self.other['get']};")
            self.args.append(self.handle(types[0], text, write))
            self.keep.append(text)
            return 1
        if not types and self.w.same(inner, m.cls) and not m.static:
            return self.shaped("this", m.cls, inner, "this", write)
        rule = next((r for t in types or [] for r in [self.w.conversion(m.cls, t)] if r), None) if not m.static else None
        if rule:
            text = self.name("made")
            self.before.append(f"{'using ' if rule.get('owned') else ''}var {text} = {rule['call'].replace('*', 'this')};")
            self.args.append(f"({text} == null ? null : {self.handle(types[0], text, write)})")
            self.keep.append(text)
            return 1
        param = self.free(lambda p: p.type.rstrip("?") in (types or []))
        if param:
            self.take(param)
            self.need(param)
            self.args.append(self.handle(param.type, param.name, write))
            self.keep.append(param.name)
            return 1
        raise Missing("no receiver")

    def words(self):
        """A text: pointer, bytes, encoding."""
        texts = lambda p: p.type in ("string", "ReadOnlySpan<char>", "ReadOnlySpan<byte>", "byte[]", "nint", "ReadOnlySpan<ushort>",
                                     "ushort[]", "ReadOnlySpan<int>", "int[]")
        param = self.free(lambda p: texts(p) and p.name in self.data["texts"]) or self.free(
            lambda p: p.type in ("int", "char") and p.name in ("codepoint", "character"))
        if param is None:
            raise Missing("no text")
        self.take(param)
        encoding = self.free(lambda p: p.type == "SKTextEncoding")
        element = SPANS.match(param.type)
        element = element[1] if element else param.type.replace("[]", "")
        if param.type in ("string", "byte[]", "ushort[]", "int[]"):
            self.need(param)
        if param.type in ("int", "char"):
            text = self.name("value")
            self.before.append(f"int {text} = {param.name};")
            self.args += [f"(byte*)&{text}", "4", "2"]
            return 3
        if element in ("byte", "nint"):
            if encoding:
                self.take(encoding)
                way = f"(int){encoding.name}"
            elif self.other:
                way = f"(int){self.other['encoding']}"
            else:
                raise Missing("no encoding")
            if element == "nint":
                size = self.free(lambda p: p.type in ("int", "nint") and p.name in ("length", "strLen"))
                if size is None:
                    raise Missing("no size of the text")
                self.take(size)
                self.args += [f"(byte*){param.name}", f"(nuint)global::System.Math.Max(0, {size.name})", way]
            else:
                pin = self.pin("byte", param.name)
                self.args += [pin, f"(nuint){param.name}.Length", way]
            return 3
        element = "char" if element == "string" else element
        pin = self.pin(element, param.name)
        size, way = {"char": (2, 1), "ushort": (2, 3), "int": (4, 2)}[element]
        self.args += [f"(byte*){pin}", f"(nuint){param.name}.Length * {size}", str(way)]
        return 3

    def element(self, kind):
        found = SPANS.match(kind)
        if found:
            return found[1]
        return kind[:-2] if kind.endswith("[]") else None

    def slice(self, name, kind):
        """A list that goes in: pointer and count."""
        inner = re.match(r"\*const (.+)$", kind)[1]
        shape = self.data["native"].get(inner, inner)
        listed = re.match(r"Option<&(.+)>$", inner)
        fits = lambda t: (t is not None and (listed and t in self.data["objects"].get(listed[1], []) or
                                             not listed and self.w.same(inner, t)))
        param = self.free(lambda p: self.called(p) == name and p.mod != "out" and (
            fits(self.element(p.type)) or inner == "u16" and p.type in ("string", "string[]")))
        text, need = None, False
        if param is None:
            text = self.inside(name, lambda t: fits(self.element(t.rstrip("?"))))
            if text:
                kind = text[1]
                text = text[0]
        if param is None and text is None:
            param = self.free(lambda p: p.mod != "out" and p.name not in self.data["texts"] and fits(self.element(p.type)) and "Span<" + (self.element(p.type) or "") + ">" != p.type)
        if param is None and text is None:
            if name in self.fixes and self.fixes[name] is None or name in self.data["optional"]:
                self.args += ["null", "0"]
                return 2
            raise Missing(f"no list {name}")
        if param is not None:
            self.take(param)
            text, kind = param.name, param.type
            if not kind.startswith(("Span", "ReadOnlySpan")) and name not in self.data["optional"] and name not in self.fixes:
                self.need(param)
        if kind == "string[]":
            joined = self.name("text")
            self.before.append(f"var {joined} = {text} == null ? null : string.Join('\\0', {text});")
            text, kind = joined, "string"
        if kind == "string":
            pin = self.pin("char", text)
            self.args += [f"(ushort*){pin}", f"(nuint)({text}?.Length ?? 0)"]
            return 2
        element = self.element(kind)
        if listed:
            array = self.name("list")
            self.before.append(f"var {array} = new nint[{text}.Length]; for (int i = 0; i < {array}.Length; i++) {array}[i] = {text}[i] == null ? 0 : (nint){self.handle(element, text + '[i]', False)};")
            pin = self.pin("nint", array)
            self.args += [f"(void**){pin}", f"(nuint){array}.Length"]
            self.after += [f"for (int i = 0; i < {array}.Length; i++) global::System.GC.KeepAlive({text}[i]);"]
            return 2
        self.exactly(param)
        pin = self.pin(self.full(element), text)
        size = f"(nuint){text}.Length" if not kind.endswith("[]") else f"(nuint)({text}?.Length ?? 0)"
        self.args += [f"({self.pointer(inner)}){pin}", size]
        return 2

    def exactly(self, param):
        """The line that refuses a list with another length than the one there is."""
        count = self.data["exact"].get(f"{self.m.cls}.{self.m.name}")
        if count and param is not None:
            self.before.append(f"if ({param.name}.Length != {count}) throw new global::System.ArgumentException(\"There must be exactly {count} values.\", nameof({param.name}));")

    def full(self, kind):
        return kind if kind in NUMBERS else f"global::SkiaSharp.{kind}"

    def pointer(self, native):
        """The C# pointer for a Rust shape."""
        if native in NATIVE_NUMBERS:
            return NATIVE_NUMBERS[native] + "*"
        return "void*"

    def list(self, name, kind):
        """A list that comes out: pointer and room."""
        inner = re.match(r"\*mut (.+)$", kind)[1]
        fits = lambda t: t is not None and self.w.same(inner, t)
        param = self.free(lambda p: self.called(p) == name and fits(self.element(p.type)) and not p.type.startswith("ReadOnly")) or self.free(
            lambda p: fits(self.element(p.type)) and not p.type.startswith("ReadOnly") and (p.mod == "out" or p.type.startswith("Span")))
        if param is not None and param.mod != "out":
            self.take(param)
            if param.type.endswith("[]"):
                self.need(param)
            self.exactly(param)
            pin = self.pin(self.full(self.element(param.type)), param.name)
            self.args += [f"({self.pointer(inner)}){pin}", f"(nuint){param.name}.Length"]
            return 2
        result = self.m.result or ""
        if self.f.ret == "bool" and (param is not None or fits(self.element(result))):
            raise Missing("the answer is no count")
        if param is not None:
            self.take(param)
            self.lists.append((len(self.args), param.name, self.element(param.type), inner, False))
        elif not any(entry[4] for entry in self.lists) and (fits(self.element(result)) or result == "string" and inner == "u8"):
            local = self.name("list")
            self.lists.append((len(self.args), local, self.element(result) or "byte", inner, True))
            self.value = local
        self.args += ["null", "0"]
        return 2

    def inside(self, name, fits):
        """A value that is a property of a parameter: the divisions of a lattice, the x of a point."""
        for p in self.left:
            if p.mod == "out" or p.type.rstrip("?") in NUMBERS or p.type.rstrip("?") in self.w.sharp.enums:
                continue
            cls = p.type.rstrip("?")
            word = name[len(self.called(p)) + 1:] if name.startswith(self.called(p) + "_") else name
            if self.w.is_object(cls) and cls not in self.data["gathered"]:
                continue
            for prop in self.w.sharp.members.get(cls, []):
                if prop.kind == "property" and not prop.static and snake("x" + prop.name)[1:].lstrip("_") == word and fits(prop.ret):
                    if p in self.taken and p not in getattr(self, "open", []):
                        continue
                    self.open = getattr(self, "open", []) + [p]
                    self.take(p)
                    if self.w.sharp.kinds.get(cls) == "class" and not any(f"({p.name} == null)" in text for text in self.before):
                        self.need(p)
                    return f"{p.name}.{prop.name}", prop.ret
        return None

    def number(self, name, kind):
        if kind == "*mut c_void":
            param = self.free(lambda p: self.called(p) == name and p.type == "nint")
            if param is None:
                inside = self.inside(name, lambda t: t == "nint")
                if inside is None:
                    raise Missing(f"no pointer {name}")
                self.args.append(f"(void*){inside[0]}")
                return 1
            self.args.append(f"(void*){self.take(param).name}")
            return 1
        fits = lambda t: self.w.number(t) is not None and (self.w.number(t) == kind or kind == "usize" and self.w.number(t) in ("i32", "i64", "isize", "u64", "u32")
                                                           or kind == "i32" and self.w.number(t) in ("u16",) or kind == "f32" and self.w.number(t) == "i32")
        param = self.free(lambda p: self.called(p) == name and p.mod != "out" and fits(p.type))
        if param:
            text, given = self.take(param).name, param.type
        else:
            inside = self.inside(name, fits)
            if inside is None:
                if name in self.fixes:
                    self.args.append(self.fixes[name] if isinstance(self.fixes[name], str) else json.dumps(self.fixes[name]))
                    return 1
                if name in self.data["zero"]:
                    self.args.append("0")
                    return 1
                raise Missing(f"no number {name}")
            text, given = inside
        if kind == "bool":
            self.args.append(f"({text} ? (byte)1 : (byte)0)")
        elif kind == "usize" and given.rstrip("?") not in ("nuint", "ulong", "uint"):
            self.args.append(f"(nuint)global::System.Math.Max(0, {text})")
        elif given.rstrip("?") == NATIVE_NUMBERS[kind]:
            self.args.append(text)
        else:
            self.args.append(f"({NATIVE_NUMBERS[kind]}){text}")
        return 1

    def object(self, name, inner, write):
        types = self.data["objects"][inner]
        param = self.free(lambda p: self.called(p) == name and p.type.rstrip("?") in types) or self.free(lambda p: p.type.rstrip("?") in types)
        if param is None and self.other and inner == self.other["self"]:
            self.args.append(self.handle(self.m.cls, "this", write))
            self.keep.append("this")
            return 1
        if param is None and self.other and inner == self.other["object"]:
            text = self.name("font")
            source = next((p.name for p in self.m.params if p.type == self.m.cls), None)
            self.before.append(f"var {text} = {source + '.' if source else ''}{self.other['get']};")
            self.args.append(self.handle(types[0], text, write))
            self.keep.append(text)
            return 1
        if param is None and inner in self.data["borrowed"] and any(p.type == "SKPaint" for p in self.m.params):
            source = next(p for p in self.m.params if p.type == "SKPaint")
            text = self.name("font")
            if not any(f"({source.name} == null)" in line for line in self.before):
                self.need(source)
            self.before.append(f"var {text} = {source.name}.{self.data['receivers']['SKPaint']['get']};")
            self.args.append(self.handle(types[0], text, write))
            self.keep.append(text)
            return 1
        if param is None:
            for p in self.left:
                rule = next((r for t in types for r in [self.w.conversion(p.type.rstrip("?"), t)] if r and p not in self.taken and p.mod != "out"), None)
                if rule:
                    self.take(p)
                    if self.w.check(p):
                        self.need(p)
                    text = self.name("made")
                    self.before.append(f"{'using ' if rule.get('owned') else ''}var {text} = {rule['call'].replace('*', p.name)};")
                    self.args.append(f"({text} == null ? null : {self.handle(types[0], text, write)})")
                    self.keep.append(text)
                    return 1
        if param is None and write and self.w.is_object(self.m.result or "") and self.m.result in types and self.f.ret == "bool":
            text = self.name("made")
            self.before.append(f"var {text} = new global::SkiaSharp.{self.m.result}();")
            self.args.append(self.handle(self.m.result, text, write))
            self.made = text
            return 1
        optional = name in self.fixes and self.fixes[name] is None
        optional |= name in self.data["optional"] and f"{self.m.cls}.{self.m.name}.{name}" not in self.data["required"]
        if param is None:
            if optional:
                self.args.append("null")
                return 1
            raise Missing(f"no object {name}")
        self.take(param)
        text = self.handle(param.type, param.name, write)
        if optional or param.default is not None or param.type.endswith("?"):
            self.args.append(f"({param.name} == null ? null : {text})")
        else:
            self.need(param)
            self.args.append(text)
        self.keep.append(param.name)
        return 1

    def shape(self, name, inner):
        """A value that goes in by pointer."""
        types = self.data["shapes"].get(inner, [])
        param = self.free(lambda p: self.called(p) == name and p.type.rstrip("?*") in types) or self.free(lambda p: p.mod != "out" and p.type.rstrip("?*") in types)
        if param is None:
            inside = self.inside(name, lambda t: t.rstrip("?") in types)
            if inside:
                return self.shaped(inside[0], inside[1], inner, None, False)
        if param is None:
            made = self.gathered(types)
            if made:
                return self.shaped(made[0], made[1], inner, None, False)
            if name in self.fixes and self.fixes[name] is not None:
                return self.shaped(self.fixes[name], types[0], inner, None, False)
            if name in self.data["optional"] or name in self.fixes:
                self.args.append("null")
                return 1
            raise Missing(f"no value {name}")
        self.take(param)
        if param.type.endswith("*"):
            self.args.append(f"(void*){param.name}")
            return 1
        return self.shaped(param.name, param.type, inner, param, False)

    def gathered(self, types):
        for kind in types:
            left = [p for p in self.left if p not in self.taken]
            taken = set()

            class T:
                type = kind
            text = self.w.gather(left, taken, T)
            if text:
                for p in taken:
                    self.take(p)
                return text, kind
        return None

    def shaped(self, text, kind, inner, param, write):
        cls = kind.rstrip("?")
        rule = self.data["passed"].get(cls)
        maybe = kind.endswith("?") and self.w.sharp.kinds.get(cls) == "struct"
        if maybe:
            value = self.name("value")
            self.before.append(f"var {value} = {text}.GetValueOrDefault();")
            self.args.append(f"({text}.HasValue ? (void*)&{value} : null)")
            return 1
        if rule and rule.get("floats"):
            count = rule["floats"]
            value = self.name("value")
            if self.w.sharp.kinds.get(cls) == "class" and param not in (None, "this") and isinstance(param, Param):
                self.need(param)
            self.before.append(f"var {value} = {rule['take'].replace('*', text)};")
            pin = self.pin(rule.get("element", "float"), value)
            self.args.append(f"(void*){pin}")
            if write and "give" in rule:
                self.after.append(rule["give"].replace("*", text).replace("@", value) + ";")
            return 1
        if rule:
            value = self.name("value")
            self.before.append(f"var {value} = {rule['take'].replace('*', text)};")
            self.args.append(f"(void*)&{value}")
            if "keep" in rule:
                self.keep.append(rule["keep"].replace("*", text))
            return 1
        if isinstance(param, Param) and param.mod in ("in", "ref"):
            self.args.append(f"(void*){self.pin(self.full(cls), '&' + text)}")
            return 1
        if isinstance(param, Param):
            self.args.append(f"(void*)&{text}")
            return 1
        value = self.name("value")
        self.before.append(f"var {value} = {text};")
        self.args.append(f"(void*)&{value}")
        return 1

    def out(self, name, inner):
        """One value that comes out."""
        fits = lambda t: self.w.same(inner, t)
        param = self.free(lambda p: p.mod in ("out", "ref") and self.called(p) == name and fits(p.type)) or self.free(
            lambda p: p.mod in ("out", "ref") and fits(p.type) and p.type not in NUMBERS)
        pointer = self.pointer(inner)
        if param:
            self.take(param)
            cls = param.type
            rule = self.data["passed"].get(cls)
            if param.mod == "out" and not rule:
                self.before.append(f"{param.name} = default;")
            if rule:
                value = self.name("value")
                self.before.append(f"var {value} = new {rule.get('element', 'float')}[{rule['floats']}];")
                self.args.append(f"(void*){self.pin(rule.get('element', 'float'), value)}")
                self.after.append(f"{param.name} = {'ret ? ' if self.f.ret == 'bool' else ''}{rule['make'].replace('@', value)}{' : default' if self.f.ret == 'bool' else ''};")
                return 1
            self.args.append(f"({pointer}){self.pin(self.full(cls), '&' + param.name)}")
            return 1
        result = self.m.result or ""
        if self.value is None and fits(result) and (self.f.ret in (None, "bool")):
            value = self.name("value")
            rule = self.data["passed"].get(result)
            if rule and "plain" in rule:
                self.before.append(f"{rule['plain']} {value} = default;")
                self.args.append(f"({pointer})&{value}")
                self.value = rule["make"].replace("@", value)
                return 1
            if rule:
                self.before.append(f"var {value} = new {rule.get('element', 'float')}[{rule['floats']}];")
                self.args.append(f"(void*){self.pin(rule.get('element', 'float'), value)}")
                self.value = f"{'ret ? ' if self.f.ret == 'bool' else ''}{rule['make'].replace('@', value)}{' : default' if self.f.ret == 'bool' else ''}"
                return 1
            self.before.append(f"{self.full(result)} {value} = default;")
            self.args.append(f"({pointer})&{value}")
            self.value = value
            return 1
        self.args.append("null")
        return 1

    def pixmap(self, name):
        """The picture elements of a pixmap: description, address, bytes of a row."""
        own = name == "this_info" and self.m.cls == "SKPixmap" and not self.m.static
        param = None if own else self.free(lambda p: self.called(p) == name and p.type == "SKPixmap") or self.free(lambda p: p.type == "SKPixmap")
        text = "this" if own else None
        if param:
            self.take(param)
            self.need(param)
            text = param.name
        if text is None:
            info = self.free(lambda p: p.type == "SKImageInfo")
            address = self.free(lambda p: p.type == "nint" and p.name in ("pixels", "dst"))
            if info is None or address is None:
                raise Missing("no pixmap")
            self.take(info)
            self.take(address)
            row = self.free(lambda p: p.type == "int" and p.name == "rowBytes")
            if row:
                self.take(row)
            value = self.name("value")
            self.before.append(f"var {value} = {info.name}.ToNative();")
            self.args += [f"(void*)&{value}", f"(void*){address.name}", f"(nuint)global::System.Math.Max(0, {row.name if row else info.name + '.RowBytes'})"]
            self.keep.append(f"{info.name}.ColorSpace")
            return 3
        value = self.name("value")
        self.before.append(f"var {value} = {text}.Info.ToNative();")
        self.args += [f"(void*)&{value}", f"(void*){text}.GetPixels()", f"(nuint){text}.RowBytes"]
        self.keep.append(text)
        return 3

    def release(self, name, kind):
        """A function that is called when the memory is no longer used, and its context."""
        param = self.free(lambda p: p.type in self.w.sharp.delegates)
        if param is None:
            self.args += ["null", "null"]
            return 2
        self.take(param)
        shape = self.w.sharp.delegates[param.type][1]
        context = self.free(lambda p: p.type == "object")
        if context:
            self.take(context)
        given = []
        for p in shape:
            if p.type == "object":
                given.append(context.name if context else "null")
            else:
                source = next((q.name for q in self.m.params if q.type == "nint"), None)
                pixmap = next((q.name for q in self.m.params if q.type == "SKPixmap"), None)
                given.append(source or (f"{pixmap}.GetPixels()" if pixmap else "0"))
        kept = self.name("kept")
        self.before.append(f"var {kept} = {param.name} == null ? 0 : global::SkiaSharp.SKReleases.Keep(() => {param.name}({', '.join(given)}));")
        self.args += [f"({kept} == 0 ? null : global::SkiaSharp.SKReleases.{RELEASES[kind][0]})", f"(void*){kept}"]
        return 2

    def text(self):
        m, f = self.m, self.f
        call = f"global::FerroUI.SkiaSharp.Interop.FerroSkiaMembers.{pascal(f.name)}({', '.join(self.args)})"
        lines, returns = [], None
        ret = m.ret if m.kind != "constructor" else None
        before = list(dict.fromkeys(self.before))
        after = [f"global::System.GC.KeepAlive({name});" for name in dict.fromkeys(self.keep)] + list(dict.fromkeys(self.after))
        if self.lists:
            count = self.name("count")
            lines.append(f"int {count} = (int){call};")
            missing = " ".join([f"{name} = default;" for _, name, _, _, local in self.lists if not local] + ["return default;"])
            made, args, fixed = [], list(self.args), []
            for place, name, element, inner, local in self.lists:
                room = self.data["room"].get(f.name, {}).get("room", "@").replace("@", count)
                made.append(f"{'var ' if local else ''}{name} = new {self.full(element)}[global::System.Math.Max(0, {room})];")
                pin = self.name("p")
                fixed.append(f"fixed ({self.full(element)}* {pin} = {name})")
                args[place], args[place + 1] = f"({self.pointer(inner)}){pin}", f"(nuint){name}.Length"
            lines += made
            if any(entry[4] for entry in self.lists) and f.ret in ("i32", "isize"):
                lines.insert(1, f"if ({count} < 0) {{ {missing} }}")
            again = f"global::FerroUI.SkiaSharp.Interop.FerroSkiaMembers.{pascal(f.name)}({', '.join(args)})"
            keep = ret in NUMBERS and not any(entry[4] for entry in self.lists)
            lines.append(f"{' '.join(fixed)} {count} = (int){again};")
            lines += after
            result = self.value
            if ret == "string":
                result = f"global::System.Text.Encoding.UTF8.GetString({self.value})"
            if keep:
                result = f"({ret}){count}" if ret != "int" else count
            returns = result
        else:
            native = f.ret
            owned = re.match(r"Option<Box<(.+)>>$", native or "")
            if native is None or (ret in (None, "void") and not (m.kind == "constructor" and owned)):
                lines.append(call + ";")
                lines += after
                returns = self.value
            elif owned:
                if m.kind == "constructor":
                    lines.append(f"AdoptOwnedNativeHandle((nint){call});")
                    lines += after
                else:
                    kinds = self.data["objects"].get(owned[1], [])
                    lines.append(f"var ret = {call};")
                    lines += after
                    sink = next((p.name for p in m.params if p.name == "dst"), None if m.cls != "SKWStream" else "this")
                    if ret == "bool" and kinds == ["SKData"] and sink:
                        lines.append("if (ret == null) return false;")
                        lines.append("using var data = new global::SkiaSharp.SKData((nint)ret, true);")
                        if any(p.name == "dst" and p.type == "IO.Stream" for p in m.params):
                            lines.append("data.SaveTo(dst);")
                            returns = "true"
                        else:
                            returns = f"{sink}.WriteSpan(data.AsSpan())"
                    elif m.result in kinds:
                        returns = f"ret == null ? null : new global::SkiaSharp.{m.result}((nint)ret, true)"
                    else:
                        rule = self.w.conversion(kinds[0], m.result or "") if kinds else None
                        if rule is None:
                            raise Missing(f"{owned[1]} is no {m.result}")
                        returns = f"ret == null ? null : {rule['call'].replace('*', f'new global::SkiaSharp.{kinds[0]}((nint)ret, true)')}"
            elif native == "bool":
                lines.append(f"bool ret = {call} != 0;")
                lines += after
                if self.made:
                    lines.append(f"if (!ret) {{ {self.made}.Dispose(); return null; }}")
                    returns = self.made
                elif self.value:
                    returns = self.value
                elif ret == "bool":
                    returns = "ret"
                else:
                    raise Missing("the answer has no place")
            else:
                have = NATIVE_NUMBERS.get(native)
                if self.w.number(ret or "") is None or have is None:
                    raise Missing(f"{native} is no {ret}")
                unit = self.data["room"].get(f.name, {}).get("units")
                lines.append(f"var ret = {call};")
                lines += after
                wide = any(p.type in ("string", "ReadOnlySpan<char>") for p in m.params)
                text = "ret / 2" if unit and wide else "ret"
                returns = text if have == ret and text == "ret" else f"({self.full(ret)})({text})" if text != "ret" else f"({self.full(ret)})ret"
        for p in m.params:
            if p.mod == "out" and p.type == "string" and p in self.taken:
                source = next(q.name for q in m.params if q.type == "string" and q.mod != "out")
                lines.append(f"{p.name} = {source}.Substring(0, (int){returns});")
        inner = " ".join(lines) + (f" return {returns};" if returns is not None and ret not in (None, "void") else "")
        if self.fixed:
            inner = " ".join(self.fixed) + " { " + inner + " }"
        text = "{ unsafe { " + " ".join(before + [inner]) + " } }"
        if m.kind in ("property", "index"):
            text = "{ get " + text + " }"
        return text


def table(rust):
    """The C# side of the table of the library."""
    lines = []
    for f in rust.functions.values():
        types = []
        for _, kind in f.params:
            types.append(plain(kind))
        types.append(plain(f.ret) if f.ret else "void")
        lines.append(f"    public static delegate* unmanaged[Cdecl]<{', '.join(types)}> {pascal(f.name)} => (delegate* unmanaged[Cdecl]<{', '.join(types)}>)At({f.index});")
    return f"""// <auto-generated>
// Written by scripts/generate_skia_members.py from bindings/skia/native/src/members.rs.
// </auto-generated>
#nullable disable
namespace FerroUI.SkiaSharp.Interop;

/// <summary>The functions of `members.rs`: one table behind the last field of the function table of Skia.</summary>
public static unsafe class FerroSkiaMembers
{{
    /// <summary>Names and types of all functions as one number: a library with other functions has another one.</summary>
    public const ulong Signatures = 0x{rust.hash:016X}UL;

    private static readonly void** s_members = Load();

    /// <summary>Whether the library has these functions.</summary>
    public static bool IsAvailable => s_members != null;

    private static void** Load()
    {{
        var api = FerroSkiaNative.Api;
        if (api->StructSize <= (uint)sizeof(FerroSkiaApiTableNative)) return null;
        return (void**)(*(delegate* unmanaged[Cdecl]<ulong, void*>*)(api + 1))(Signatures);
    }}

    private static void* At(int index) => s_members != null ? s_members[index]
        : throw new global::System.NotSupportedException("The library of Skia that is loaded does not have this function; it needs the one of the same version as this package.");

{chr(10).join(lines)}
}}
"""


def plain(kind):
    """The C# type of a parameter in the table."""
    if kind in NATIVE_NUMBERS:
        return NATIVE_NUMBERS[kind]
    found = re.match(r"(?:\*const |\*mut |Option<&mut |Option<&)(\w+)>?$", kind)
    if found and found[1] in NATIVE_NUMBERS:
        return NATIVE_NUMBERS[found[1]] + "*"
    if re.match(r"\*const Option<&", kind):
        return "void**"
    if kind in RELEASES:
        return RELEASES[kind][1]
    return "void*"


def generate():
    sharp = Sharp(SHARP.read_text())
    for path in sorted(RUNTIME.glob("*.cs")):
        sharp.own(path.read_text())
    rust = Rust(RUST.read_text() if RUST.exists() else "")
    mine = {m.key for members in sharp.members.values() for m in members if m.answer == "own"}
    gone = [m for members in sharp.members.values() for m in members if m.line >= 0 and m.key in mine]
    for m in gone:
        sharp.members[m.cls].remove(m)
        if m in sharp.stubs:
            sharp.stubs.remove(m)
    data = json.loads(DATA.read_text())
    reasons = {key: value for key, value in json.loads(REASONS.read_text())["right"].items() if key.startswith("SkiaSharp.")}
    writer = Writer(sharp, rust, data)
    open_ = []
    for name in data["computed"]:
        cls, _, name = name.rpartition(".")
        sharp.stubs += [m for m in sharp.members[cls] if m.name == name and m not in sharp.stubs]
    for m in sharp.stubs:
        reason = next((value for key, value in reasons.items() if fnmatch.fnmatchcase(m.shown, key.replace("[", "[[]"))), None)
        if reason:
            m.group, m.answer, m.body = "right", reason, "{ }" if m.ret in (None, "void") else m.tail
            if "NotSupportedException" in m.tail or "unsafe" in m.tail:
                m.body = "{ }" if m.ret in (None, "void") else "{ get => default!; }" if m.kind == "property" else "{ return default!; }"
        else:
            open_.append(m)
    more = True
    while more:
        more = False
        for m in list(open_):
            found = writer.answer(m)
            if found:
                m.answer, m.body = found
                m.group = "there" if m.answer in ("value", "member") else "function"
                open_.remove(m)
                more = True
    for m in open_:
        m.group, m.answer = "open", getattr(m, "why", "no function")
        text = f"throw new global::System.NotSupportedException(\"{m.cls}.{m.name if m.kind not in ('constructor', 'index') else 'new' if m.kind == 'constructor' else 'this[]'} is not supported by FerroUI.SkiaSharp yet.\");"
        m.body = f"{{ get => {text} }}" if m.kind in ("property", "index") else f"{{ {text} }}"
        if m.kind == "constant":
            m.body = None
    lines = list(sharp.lines)
    lines = [line for line in lines]
    extra = {}
    for m in sharp.stubs:
        if m.body is None:
            continue
        head = m.head
        base = data["bases"].get(m.path) or ("0, false" if m.kind == "constructor" and m.group == "function" else None)
        if base:
            head += f" : base({base})"
        lines[m.line] = " " * m.indent + head + ("" if m.kind == "constant" else " ") + m.body
    for cls, value in data["values"].items():
        for text in value.get("declare", []):
            extra.setdefault(cls, []).append(text)
    for f in rust.functions.values():
        for cls in sharp.kinds:
            prefix = "_".join(snake(part) for part in cls.split("."))
            if f.name == data["prefixes"].get(cls, prefix) + "_destroy" and any(cls in names for names in data["objects"].values()):
                call = f"if (_handle != 0) unsafe {{ global::FerroUI.SkiaSharp.Interop.FerroSkiaMembers.{pascal(f.name)}((void*)_handle); }}"
                passes = next((o for o in sharp.members[cls] if o.name == "DisposeNative" and o.line >= 0), None)
                if passes:
                    lines[passes.line] = " " * passes.indent + passes.head + " { " + call + " base.DisposeNative(); }"
                else:
                    extra.setdefault(cls, []).append("protected override void DisposeNative() { " + call + " base.DisposeNative(); }")
                extra.setdefault(cls, []).append(f"internal {cls.split('.')[-1]}(nint handle, bool owns) : base(handle, owns) {{ }}")
    mark = " // a field of the generator"
    drop = {number for number, line in enumerate(lines) if line.endswith(mark)} | {m.line for m in gone}
    insert = {}
    for cls, texts in extra.items():
        if cls in sharp.ends:
            insert[sharp.ends[cls]] = texts
    out = []
    for number, line in enumerate(lines):
        if number in insert:
            indent = len(line) - len(line.lstrip()) + 4
            out += [" " * indent + text + mark for text in insert[number]]
        if number not in drop:
            out.append(line)
    return sharp, rust, writer, {SHARP: "\n".join(out), TABLE: table(rust)}


def main():
    sharp, rust, writer, files = generate()
    if "--check" in sys.argv:
        stale = [path for path, text in files.items() if not path.exists() or path.read_text() != text]
        for path in stale:
            print(f"{path.relative_to(ROOT)} is out of date: run scripts/generate_skia_members.py")
        return 1 if stale else 0
    if "--list" in sys.argv:
        for m in sharp.stubs:
            print(f"{m.group}\t{m.path}\t{m.answer}")
        return 0
    for path, text in files.items():
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
    groups = {}
    for m in sharp.stubs:
        groups[m.group] = groups.get(m.group, 0) + 1
    print(f"{len(sharp.stubs)} members: {groups.get('right', 0)} right as they are, {groups.get('there', 0)} from what is there, "
          f"{groups.get('function', 0)} by {len(writer.used)} of {rust.count} functions of members.rs, {groups.get('open', 0)} not supported yet")
    for name in rust.functions:
        if name not in writer.used and not name.endswith("_destroy") and name not in writer.data["own"]:
            print(f"  not used: {name}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
