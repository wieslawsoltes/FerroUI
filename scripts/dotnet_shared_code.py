"""The functions .NET runs itself in the memory it shares with FerroUI, from the ones in Rust (`bindings/dotnet/native/src/shared.rs`).

Each is written once, in Rust, where the tests of the package run it on the objects of FerroUI. This reads the text and writes the same function in C#: a
module is a static class (`slots` is `FerroSlots`), and a method of a struct one of its struct. It knows the part of Rust that such functions need: values and
pointers with their sizes, cells, atomics, `let`, `if`, `while` and `return`. At anything else it ends with the line, so nothing is left out without a word.

What the two languages do in different ways is said in the text of Rust: a number that is shifted or turned over has its type (`1_u64 << id`), and the count
of a shift is within the width of the number.
"""

import re

TOKEN = re.compile(r"\s*(///[^\n]*|//[^\n]*|0x[0-9a-fA-F_]+?(?:_?[iu](?:8|16|32|64|size))?(?![0-9a-zA-Z_])|\d[\d_]*?(?:_?[iu](?:8|16|32|64|size))?(?![0-9a-zA-Z_.])|[A-Za-z_]\w*!?|::|->|=>|<<|>>|<=|>=|==|!=|&&|\|\||\+=|-=|\|=|[-+*/%&|^!<>=.,;:(){}\[\]#])")
SIZES = {"u8": "byte", "u16": "ushort", "u32": "uint", "u64": "ulong", "i32": "int", "i64": "long", "usize": "nint", "isize": "nint", "c_void": "void", "bool": "bool"}
SUFFIXES = {"u32": "u", "u64": "UL", "i64": "L", "i32": "", "": ""}
BINARY = [("||",), ("&&",), ("==", "!=", "<", ">", "<=", ">="), ("|",), ("^",), ("&",), ("<<", ">>"), ("+", "-"), ("*", "/", "%")]
# How tight each binds in C#, where a comparison comes before the operations on bits.
TIGHT = {"||": 4, "&&": 5, "|": 6, "^": 7, "&": 8, "==": 9, "!=": 9, "<": 10, ">": 10, "<=": 10, ">=": 10, "<<": 11, ">>": 11, "+": 12, "-": 12, "*": 13, "/": 13, "%": 13}
CHOICE, SUM, EQUAL, UNARY, WHOLE = 3, 12, 9, 14, 15


class Text:
    """The words of a text in Rust, and what is read of them."""

    def __init__(self, source: str):
        self.words, self.lines, at = [], [], 0
        source = source.rstrip()
        while at < len(source):
            found = TOKEN.match(source, at)
            line = source.count("\n", 0, at) + 1
            if found is None:
                raise SystemExit(f"shared.rs, line {line}: {source[at:at + 60]!r} is no word the bridge knows")
            self.words.append(found[1])
            self.lines.append(source.count("\n", 0, found.start(1)) + 1)
            at = found.end()
        self.at = 0

    def fail(self, what: str):
        line = self.lines[min(self.at, len(self.lines) - 1)]
        raise SystemExit(f"shared.rs, line {line}: {what}")

    def next(self, ahead: int = 0) -> str:
        return self.words[self.at + ahead] if self.at + ahead < len(self.words) else ""

    def take(self, wanted: str = "") -> str:
        word = self.next()
        if wanted and word != wanted:
            self.fail(f"{wanted!r} was to come, and not {word!r}")
        self.at += 1
        return word

    def has(self, word: str) -> bool:
        if self.next() != word:
            return False
        self.at += 1
        return True

    def skip(self, last: str):
        """Goes on behind the next such word that is in no brackets."""
        depth = 0
        while True:
            word = self.take()
            depth += (word in "([{") - (word in ")]}")
            if depth == 0 and word == last:
                return

    # ---- Types ---------------------------------------------------------------------------------------------------------

    def type(self) -> str:
        """A type as one word: `*u64`, `&Record`, `[u16]`, `Cell<..>`."""
        if self.has("*"):
            self.take()
            return "*" + self.type()
        if self.has("&"):
            self.has("mut")
            return "&" + self.type()
        if self.has("["):
            of = self.type()
            self.take("]")
            return f"[{of}]"
        name = self.take()
        while self.has("::"):
            name = self.take()
        if self.has("<"):
            of = self.type()
            self.take(">")
            return of if name == "Cell" else self.fail(f"{name}<{of}> is a type the bridge does not know")
        return name

    # ---- Expressions ---------------------------------------------------------------------------------------------------

    def value(self, level: int = 0, plain: bool = False) -> tuple:
        if level == len(BINARY):
            return self.cast(plain)
        left = self.value(level + 1, plain)
        while self.next() in BINARY[level]:
            sign = self.take()
            left = ("two", sign, left, self.value(level + 1, plain))
        return left

    def cast(self, plain: bool) -> tuple:
        value = self.unary(plain)
        while self.has("as"):
            value = ("as", value, self.type())
        return value

    def unary(self, plain: bool) -> tuple:
        for sign in ("-", "!", "*", "&"):
            if self.has(sign):
                return ("one", sign, self.unary(plain))
        return self.behind(self.first(plain))

    def first(self, plain: bool) -> tuple:
        if self.has("("):
            value = self.value()
            self.take(")")
            return value
        if self.next() == "if":
            return self.choice()
        word = self.take()
        if word[0].isdigit():
            digits, kind = re.fullmatch(r"(0x[0-9a-fA-F_]+?|[\d_]+?)_?([iu](?:8|16|32|64|size))?", word).groups()
            return ("number", digits.rstrip("_"), kind or "")
        if not re.match(r"[A-Za-z_]", word):
            self.fail(f"{word!r} begins no value the bridge knows")
        path = [word]
        while self.next() == "::" and self.next(1) != "<":
            self.take()
            path.append(self.take())
        if not plain and self.next() == "{" and path[-1][0].isupper():
            self.take()
            fields = []
            while not self.has("}"):
                name = self.take()
                fields.append((name, self.value() if self.has(":") else ("name", [name])))
                self.has(",")
            return ("new", path[-1], fields)
        return ("name", path)

    def behind(self, value: tuple) -> tuple:
        while True:
            if self.has("("):
                value = ("call", value, self.values(")"))
            elif self.has("["):
                value = ("at", value, self.value())
                self.take("]")
            elif self.has("."):
                name, of = self.take(), ""
                if self.has("::"):
                    self.take("<")
                    of = self.type()
                    self.take(">")
                value = ("method", value, name, of, self.values(")")) if self.has("(") else ("field", value, name)
            else:
                return value

    def values(self, last: str) -> list:
        values = []
        while not self.has(last):
            values.append(self.value())
            self.has(",")
        return values

    def choice(self) -> tuple:
        self.take("if")
        asked = self.value(plain=True)
        self.take("{")
        yes = self.value()
        self.take("}")
        self.take("else")
        if self.next() == "if":
            return ("choice", asked, yes, self.choice())
        self.take("{")
        no = self.value()
        self.take("}")
        return ("choice", asked, yes, no)

    # ---- Statements ----------------------------------------------------------------------------------------------------

    def is_choice(self) -> bool:
        """Whether the `if` that comes next is a value: its first block has one with no semicolon behind it."""
        at, depth = self.at, 0
        while depth or self.words[at] != "{":
            depth += (self.words[at] in "([") - (self.words[at] in ")]")
            at += 1
        while True:
            depth += (self.words[at] in "([{") - (self.words[at] in ")]}")
            if depth == 0:
                return self.words[at - 1] not in (";", "}", "{")
            at += 1

    def asked(self) -> tuple:
        self.take("if")
        asked, yes, no = self.value(plain=True), self.block(), None
        if self.has("else"):
            no = [self.asked()] if self.next() == "if" else self.block()
        return "if", asked, yes, no

    def block(self) -> list:
        self.take("{")
        steps = []
        while not self.has("}"):
            word = self.next()
            if word.startswith("//"):
                steps.append(("note", self.take()))
            elif word == "let":
                self.take()
                self.has("mut")
                name = self.take()
                kind = self.type() if self.has(":") else ""
                self.take("=")
                steps.append(("let", name, kind, self.value()))
                self.take(";")
            elif word == "return":
                self.take()
                steps.append(("return", None if self.next() == ";" else self.value()))
                self.take(";")
            elif word == "while":
                self.take()
                steps.append(("while", self.value(plain=True), self.block()))
            elif word == "if" and not self.is_choice():
                steps.append(self.asked())
            else:
                value = self.value()
                if self.next() in ("=", "+=", "-="):
                    value = ("set", self.take(), value, self.value())
                if self.has(";"):
                    steps.append(("do", value))
                else:
                    steps.append(("return", value))
                    self.take("}")
                    return steps
        return steps


class Writer:
    """Writes the functions of one text."""

    def __init__(self, bridge, source: str, elsewhere: set, structs: str):
        self.bridge, self.text, self.elsewhere = bridge, Text(source), elsewhere
        # What a struct .NET reads itself answers with one of its fields, and what one of its methods asks another one for.
        self.methods = set(re.findall(r"\bpub fn (\w+)\(&self, ", source))
        self.getters = set(re.findall(r"\bpub fn (\w+)\(&self\) -> \w+ \{\s+self\.\1\s+\}", structs))
        self.properties = set(re.findall(r"\bpub (?:unsafe )?fn (\w+)\((?:&self)?\) ->", source))
        self.functions = {name: returned for name, taken, returned in re.findall(r'pub (?:unsafe )?extern "C" fn (ferro_\w+)\(([^)]*)\)(?: -> ([^{;]+?))? \{', "\n".join(bridge.rust_sources())) for returned in [returned if not taken.strip() else ""]}

    def written(self) -> list:
        out, doc = [], []
        text = self.text
        while text.next():
            word = text.take()
            if word.startswith("//"):
                # The first of them are those of the file.
                doc = [*doc, word] if word.startswith("///") else []
                continue
            if word == "#":
                text.skip("]")
                continue
            if word == "use":
                text.skip(";")
            elif word == "fn" and text.next() == "check":
                # What `FerroNative.Check` is there.
                text.skip("}")
            elif word == "impl":
                name = text.take()
                out += ["", f"public unsafe partial struct {self.kind(name)}", "{", *self.members(True)[1:], "}"]
            elif word == "mod" or word == "pub" and text.has("mod"):
                name = "Ferro" + self.bridge.pascal(text.take())
                if name in self.elsewhere:
                    text.skip("}")
                else:
                    out += ["", *self.bridge.documentation("\n".join(doc), ""), f"public static unsafe class {name}", "{", *self.members(False)[1:], "}"]
            else:
                text.at -= 1
                text.fail(f"{word!r} begins nothing the bridge knows")
            doc = []
        return out

    def members(self, of_struct: bool) -> list:
        """What is in the braces of a module or of the methods of a struct."""
        text, out, doc, is_inline = self.text, [], [], False
        self.of_struct, self.numbers, self.places, self.held, self.addresses, shown = of_struct, {}, {}, set(), {}, []
        text.take("{")
        while not text.has("}"):
            word = text.take()
            if word.startswith("///"):
                doc.append(word)
                continue
            if word.startswith("//"):
                continue
            if word == "#":
                text.take("[")
                is_inline = text.next() == "inline"
                text.at -= 1
                text.skip("]")
                continue
            is_public = word == "pub"
            word = text.take() if is_public else word
            if word == "use":
                text.skip(";")
            elif word == "const" and text.next() != "_":
                name = text.take()
                text.take(":")
                kind = text.type()
                text.take("=")
                value = text.value()
                text.take(";")
                if kind in SIZES:
                    self.numbers[name] = self.bridge.pascal(name.lower())
                    shown += ["", *self.bridge.documentation("\n".join(doc), "    "), f"    {'public' if is_public else 'private'} const {SIZES[kind]} {self.numbers[name]} = {self.said(value)[0]};"]
                else:
                    self.held.add(name)
                    self.layout = (kind, name)
            elif word == "const":
                text.skip(";")
            elif word == "ferroui_base" and text.words[text.at:text.at + 2] == ["::", "ferro_thread_local!"]:
                text.at += 2
                text.take("{")
                while not text.has("}"):
                    if text.next().startswith("//"):
                        text.take()
                        continue
                    text.take("static")
                    name = text.take()
                    text.take(":")
                    self.places[name] = "s_" + self.bridge.camel(name.lower())
                    shown += ["", f"    private static {self.kind(text.type())} {self.places[name]};"]
                    text.skip(";")
            elif word in ("unsafe", "fn"):
                if word == "unsafe":
                    text.take("fn")
                out += self.function(is_public, is_inline, doc)
            else:
                text.at -= 1
                text.fail(f"{word!r} begins nothing the bridge knows")
            doc, is_inline = [], False
        # What is read once and stays: where the objects have their parts, and the addresses of numbers.
        if self.held:
            kind, name = self.layout
            place = f"s_{name.lower()}"
            read = [f"    private static readonly {kind} {place} = Read();"]
            read += [f"    private static readonly {'nint' if is_place else 'uint'} {field} = {'(nint)' if is_place else ''}{place}.{self.bridge.pascal(of)};" for (of, is_place), field in self.fields.items()]
            read += [f"    private static readonly {kind_of} {field} = FerroImports.{call}();" for call, (field, kind_of) in self.addresses.items()]
            shown += ["", *read, "", f"    private static {kind} Read()", "    {", "        FerroNative.EnsureLoaded();", f"        return FerroImports.{kind}();", "    }"]
            self.fields = {}
        elif self.addresses:
            shown += ["", "    /// <summary>Apart, so that no call of the others has to look whether this class has started.</summary>", "    private static class Once", "    {",
                      *(f"        public static readonly {kind_of} {field} = FerroImports.{call}();" for call, (field, kind_of) in self.addresses.items()), "    }"]
        return shown + out

    fields = {}

    def kind(self, rust: str) -> str:
        """The type of C#: the address of an object is a number, and a struct is taken by a reference that is only read."""
        if rust == "*FerroObject":
            return "nint"
        if rust.startswith("&["):
            return f"ReadOnlySpan<{'char' if rust == '&[u16]' else self.kind(rust[2:-1])}>"
        if rust[0] == "*":
            return self.kind(rust[1:]) + "*"
        if rust[0] == "&":
            return ("ref " if rust.startswith("&Atomic") else "in ") + self.kind(rust[1:])
        return SIZES.get(rust) or self.bridge.imported(rust)

    def function(self, is_public: bool, is_inline: bool, doc: list) -> list:
        text = self.text
        name = self.bridge.pascal(text.take())
        self.known, taken, returned = {}, [], "void"
        text.take("(")
        is_method = text.words[text.at:text.at + 2] == ["&", "self"]
        if is_method:
            text.at += 2
            text.has(",")
        while not text.has(")"):
            one = text.take()
            text.take(":")
            self.known[one] = text.type()
            taken.append(f"{self.kind(self.known[one])} {self.bridge.name_of(self.bridge.camel(one))}")
            text.has(",")
        if text.has("->"):
            returned = self.kind(text.type())
        body, begin = [], text.at
        within = self.among(begin)
        steps = None if within else text.block()
        head = f"    {'public' if is_public else 'private'} {'readonly ' if is_method else 'static '}{returned} {name}"
        out = ["", *(self.bridge.documentation("\n".join(doc), "    ") if doc else [])]
        inline = "[MethodImpl(MethodImplOptions.AggressiveInlining)]"
        if self.is_property(is_method, is_public, taken, returned):
            if steps is None or len(steps) != 1 or steps[0][0] != "return":
                text.fail(f"{name} has no arguments, and is more than one value")
            return [*out, f"{head} {{ {inline + ' ' if is_inline else ''}get => {self.said(steps[0][1])[0]}; }}"]
        head += f"({', '.join(taken)})"
        if is_inline:
            out.append("    " + inline)
        if within:
            return [*out, head, "    {", *within, "    }"]
        if len(steps) == 1 and steps[0][0] in ("return", "do"):
            return [*out, f"{head} => {self.said(steps[0][1])[0]};"]
        return [*out, head, "    {", *self.steps(steps, "        "), "    }"]

    @staticmethod
    def is_property(is_method: bool, is_public: bool, taken: list, returned: str) -> bool:
        """What others ask without an argument is a property in C#."""
        return (is_method or is_public) and not taken and returned != "void"

    def among(self, at: int) -> list:
        """The place of a number among eight is one comparison with all of them."""
        text = self.text
        end = at
        while text.words[end] != "}":
            end += 1
        words = "".join({"==": " == ", ",": ", ", "as": " as ", "|": "|"}.get(word, word) for word in text.words[at + 1:end])
        found = re.fullmatch(r"std::slice::from_raw_parts\((\w+), 8\)\.iter\(\)\.position\(\|(\w+)\|\*\2 == (\w+)\)\.map_or\(-1, \|(\w+)\|\4 as i32\)", words)
        if found is None:
            return []
        text.at = end + 1
        return [f"        uint hits = Vector128.Equals(Vector128.Load({found[1]}), Vector128.Create({found[3]})).ExtractMostSignificantBits();",
                "        return hits != 0 ? BitOperations.TrailingZeroCount(hits) : -1;"]

    def steps(self, steps: list, space: str) -> list:
        out = []
        for step in steps:
            what = step[0]
            if what == "note":
                out.append(space + step[1])
            elif what == "let":
                _, name, kind, value = step
                self.known[name] = kind
                name = self.bridge.name_of(self.bridge.camel(name))
                if kind.startswith("&Atomic"):
                    out.append(f"{space}{self.kind(kind)} {name} = ref {self.said(value[2])[0]};")
                else:
                    out.append(f"{space}{self.kind(kind) if kind else 'var'} {name} = {self.said(value)[0]};")
            elif what == "return":
                out.append(f"{space}return{'' if step[1] is None else ' ' + self.said(step[1])[0]};")
            elif what == "do":
                out.append(f"{space}{self.said(step[1])[0]};")
            else:
                inner = [*self.steps(step[2], space + "    ")]
                asked = self.said(step[1])[0]
                out += [f"{space}{what} ({asked}) {inner[0].strip()}"] if len(inner) == 1 else [f"{space}{what} ({asked})", space + "{", *inner, space + "}"]
                if what == "if" and step[3]:
                    inner = self.steps(step[3], space + "    ")
                    out += [f"{space}else {inner[0].strip()}"] if len(inner) == 1 else [f"{space}else", space + "{", *inner, space + "}"]
        return out

    # ---- Values --------------------------------------------------------------------------------------------------------

    def within(self, value: tuple, tight: int) -> str:
        """A value where it stands beside something that binds that tight."""
        said, own = self.said(value)
        return said if own >= tight else f"({said})"

    def said(self, value: tuple) -> tuple:
        """A value in C#, and how tight it binds."""
        return getattr(self, "say_" + value[0])(*value[1:])

    def say_number(self, digits: str, kind: str) -> tuple:
        if kind not in SUFFIXES:
            self.text.fail(f"a number of the type {kind}")
        return digits + SUFFIXES[kind], WHOLE

    def say_name(self, path: list) -> tuple:
        name = path[-1]
        if name in self.places:
            return self.places[name], WHOLE
        if name in self.numbers and len(path) == 1:
            return self.numbers[name], WHOLE
        if name in ("true", "false"):
            return name, WHOLE
        if name.isupper():
            found = re.search(rf"\bconst {name}: \w+ = (\w+);", "\n".join(self.bridge.rust_sources()))
            return (found[1], WHOLE) if found else self.text.fail(f"no number is {name}")
        return self.bridge.name_of(self.bridge.camel(name)), WHOLE

    def say_new(self, name: str, fields: list) -> tuple:
        return f"new({', '.join(self.said(value)[0] for _, value in fields)})", WHOLE

    def say_choice(self, asked: tuple, yes: tuple, no: tuple) -> tuple:
        return f"{self.within(asked, CHOICE + 1)} ? {self.within(yes, CHOICE)} : {self.within(no, CHOICE)}", CHOICE

    def say_set(self, sign: str, to: tuple, value: tuple) -> tuple:
        return f"{self.said(to)[0]} {sign} {self.said(value)[0]}", 0

    def say_two(self, sign: str, left: tuple, right: tuple) -> tuple:
        tight = TIGHT[sign]
        if sign in ("<<", ">>"):
            if left[0] == "number" and not left[2]:
                self.text.fail("a number that is shifted has to say its type")
            count = self.said(right)[0]
            count = count if count.isdigit() else f"(int){self.within(right, UNARY)}"
            return f"{self.within(left, tight)} {sign} {count}", tight
        return f"{self.within(left, tight)} {sign} {self.within(right, tight + 1)}", tight

    def say_one(self, sign: str, value: tuple) -> tuple:
        if sign == "!":
            if value[0] == "method" and value[2] == "is_null":
                return f"{self.within(value[1], EQUAL)} != null", EQUAL
            if value[0] == "number":
                return (f"~{self.said(value)[0]}", UNARY) if value[2] else self.text.fail("a number that is turned over has to say its type")
        return sign + self.within(value, UNARY), UNARY

    def say_as(self, value: tuple, kind: str) -> tuple:
        if value[0] == "field" and value[1] == ("name", [getattr(self, "layout", ("", ""))[1]]) and kind == "usize":
            return self.place(value[2], True), WHOLE
        # The length of a span is this number.
        return self.said(value) if kind == "i32" and value[0] == "method" and value[2] == "len" else (f"({self.kind(kind)}){self.within(value, UNARY)}", UNARY)

    def place(self, field: str, is_place: bool) -> str:
        """A part of where the objects have theirs, which is a constant to the compiler of .NET once it is known."""
        self.fields = self.fields or {}
        return self.fields.setdefault((field, is_place), "s_" + self.bridge.camel(field))

    def say_at(self, value: tuple, place: tuple) -> tuple:
        """A place is counted in the size of an address in Rust, and is a plain number in C#."""
        return f"{self.within(value, WHOLE)}[{self.said(place[1] if place[0] == 'as' and place[2] == 'usize' else place)[0]}]", WHOLE

    def say_field(self, value: tuple, name: str) -> tuple:
        if value == ("name", ["self"]):
            return self.bridge.pascal(name), WHOLE
        if value[0] == "name" and value[1][-1] in self.held:
            return self.place(name, False), WHOLE
        if value[0] == "one" and value[1] == "*":
            return f"{self.within(value[2], WHOLE)}->{self.bridge.pascal(name)}", WHOLE
        return f"{self.within(value, WHOLE)}.{self.bridge.pascal(name)}", WHOLE

    def given(self, values: list, to_import: bool = False) -> str:
        """The arguments of a call: a struct goes by its reference, and the address of an object to FerroUI as one."""
        out = []
        for value in values:
            kind = self.known.get(value[1][0], "") if value[0] == "name" and len(value[1]) == 1 else ""
            out.append(("in " if kind.startswith("&") and not kind.startswith("&[") else "(void*)" if to_import and kind == "*FerroObject" else "") + self.said(value)[0])
        return ", ".join(out)

    def say_call(self, what: tuple, values: list) -> tuple:
        if what[0] != "name":
            self.text.fail("a call of a value")
        path = what[1]
        name, pascal = path[-1], self.bridge.pascal(path[-1])
        if name.startswith("ferro_"):
            called = self.bridge.pascal(name.removeprefix("ferro_").removeprefix("avalonia_"))
            address = re.fullmatch(r"\*const (Atomic\w+)", self.functions.get(name, "").strip())
            if address:
                field = "s_" + self.bridge.camel(name.removeprefix("ferro_avalonia_")) if self.held else called
                self.addresses[called] = (field, self.bridge.imported(address[1]) + "*")
                return (field if self.held else f"Once.{field}"), WHOLE
            return f"FerroImports.{called}({self.given(values, True)})", WHOLE
        if name == "ticks":
            return "Environment.TickCount64", WHOLE
        if name == "check":
            return f"FerroNative.Check({self.given(values)})", WHOLE
        if path[0] == "gc":
            return f"GC.{pascal}({self.given(values)})", WHOLE
        if name in ("null", "null_mut"):
            return "null", WHOLE
        if name == "from" and path[0] in SIZES:
            return self.say_as(values[0], path[0])
        if name == "from_ptr":
            return f"*{self.within(values[0], UNARY)}", UNARY
        if name == "copy_nonoverlapping":
            what, to, count = values
            if what[0] == "method" and what[2] == "as_ptr":
                text = self.said(what[1])[0]
                return f"{text}.CopyTo(new Span<char>({self.said(to)[0]}, {text}.Length))", WHOLE
            return f"Unsafe.CopyBlockUnaligned({self.said(to)[0]}, {self.said(what)[0]}, (uint){self.within(count[1] if count[0] == 'as' else count, UNARY)})", WHOLE
        if len(path) <= 2:
            passed = "" if not values and name in self.properties else f"({self.given(values)})"
            return f"{f'Ferro{self.bridge.pascal(path[0])}.' if len(path) == 2 else ''}{pascal}{passed}", WHOLE
        return self.text.fail(f"{'::'.join(path)} is a function the bridge does not know")

    def say_method(self, value: tuple, name: str, of: str, values: list) -> tuple:
        said = lambda tight: self.within(value, tight)
        order = values[-1][1][-1] if values and values[-1][0] == "name" else ""
        if name in ("get", "cast_mut") or name == "load" and order == "Relaxed":
            return self.said(value)
        if name == "load":
            return f"Volatile.Read(ref {self.said(value)[0]})", WHOLE
        if name == "store":
            return f"Volatile.Write(ref {self.said(value)[0]}, {self.said(values[0])[0]})", WHOLE
        if name == "swap":
            return f"Interlocked.Exchange(ref {self.said(value)[0]}, {self.said(values[0])[0]})", WHOLE
        if name == "fetch_or":
            return f"Interlocked.Or(ref {self.said(value)[0]}, {self.said(values[0])[0]})", WHOLE
        if name in ("is_ok", "is_err") and value[0] == "method" and value[2] == "compare_exchange":
            _, there, _, _, (seen, other, *_) = value
            return f"Interlocked.CompareExchange(ref {self.said(there)[0]}, {self.said(other)[0]}, {self.said(seen)[0]}) {'==' if name == 'is_ok' else '!='} {self.within(seen, EQUAL + 1)}", EQUAL
        if name == "set":
            return f"{self.said(value)[0]} = {self.said(values[0])[0]}", 0
        if name == "write":
            return f"*{said(UNARY)} = {self.said(values[0])[0]}", 0
        if name == "read":
            return f"*{said(UNARY)}", UNARY
        if name == "is_null":
            return f"{said(EQUAL)} == null", EQUAL
        if name == "cast":
            return f"({'nint' if of == 'FerroObject' else self.kind(of) + '*'}){said(UNARY)}", UNARY
        if name == "byte_add":
            is_object = value[0] == "name" and self.known.get(value[1][0]) == "*FerroObject"
            return f"{said(SUM) if is_object else '(byte*)' + said(UNARY)} + {self.within(values[0], SUM)}", SUM
        if name in ("add", "wrapping_add"):
            return f"{said(SUM)} + {self.within(values[0], SUM + 1)}", SUM
        if name == "wrapping_sub":
            return f"{said(SUM)} - {self.within(values[0], SUM + 1)}", SUM
        if name == "wrapping_mul":
            return f"{said(TIGHT['*'])} * {self.within(values[0], UNARY)}", TIGHT["*"]
        if name == "max":
            return f"Math.Max({self.said(value)[0]}, {self.said(values[0])[0]})", WHOLE
        if name == "leading_zeros":
            return f"BitOperations.LeadingZeroCount({self.said(value)[0]})", WHOLE
        if name == "len":
            return f"{said(WHOLE)}.Length", WHOLE
        if name in self.getters and not values:
            return f"{said(WHOLE)}.{self.bridge.pascal(name)}", WHOLE
        if value == ("name", ["self"]) and name in self.methods:
            return f"{self.bridge.pascal(name)}({', '.join(self.said(one)[0] for one in values)})", WHOLE
        return self.text.fail(f"{name} is a method the bridge does not know")


def csharp(bridge, source: str, elsewhere: set, structs: str) -> str:
    """The functions of a text in C#. `elsewhere` are the classes that are written from something else, and `structs` the sources of those of FerroUI .NET has."""
    return "\n".join([*bridge.GENERATED, "using System;", "using System.Numerics;", "using System.Runtime.CompilerServices;", "using System.Runtime.Intrinsics;", "using System.Threading;", "",
                      "namespace FerroUI.Avalonia.Interop;", *Writer(bridge, source, elsewhere, structs).written(), ""])
