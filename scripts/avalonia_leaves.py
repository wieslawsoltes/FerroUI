#!/usr/bin/env python3
"""Finds the functions of the C ABI that are leaves, from the sources of FerroUI, and writes `bindings/avalonia/leaves.json`.

    avalonia_leaves.py [--check | --write | --why NAME]

.NET calls a function that calls nobody, waits for nobody and is short without telling its collector (`SuppressGCTransition`), which is several times
cheaper. The functions of the binding itself say what they are (`leaf` in `managed.rs`). Those of the C ABI are generated, and this looks at what
they do: a function is a leaf when all of this holds.

- Its body takes the object or the value of its handle, asks one member of it that takes nothing else, and writes the answer to the memory of the
  caller: a number, or a struct of numbers. A text, a handle or a list allocates, and is none.
- The member only reads, as its source says (`PLAIN`): a field, a value of the object by its property, or other members of the same class that do,
  put together with operators. Whatever else is in it, a loop, another call or a macro, makes it none; so does a member that is there twice.

What reads a value of an object looks into the store of that object, or of one above it. No style, binding or handler runs there: they write the
values when something changes.
"""
import collections, functools, json, pathlib, re, sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
FILE = ROOT / "bindings/avalonia/leaves.json"
ABI = sorted((ROOT / "src").glob("FerroUI.CApi*/generated.rs"))
CRATES = {"ferroui_base": "FerroUI.Base", "ferroui_controls": "FerroUI.Controls", "ferroui_controls_color_picker": "FerroUI.Controls.ColorPicker", "ferroui_system": "FerroUI.System"}

FUNCTION = re.compile(r'pub unsafe extern "C" fn (\w+)\(([^)]*)\) -> FerroStatus \{\n(.*?)\n\}\n', re.S)
# What the two kinds of receivers look like, and the answers that are numbers.
OF_OBJECT = re.compile(r"shim::run\(\|\| \{ let out = unsafe \{ shim::out\(out\) \}\?; let receiver = shim::object::<::([\w:]+)>\(object\)\?; let result = ::([\w:]+)::(\w+)\(&receiver\); out\.set\((.*)\); Ok\(\(\)\) \}\)")
OF_VALUE = re.compile(r"shim::run\(\|\| \{ let out = unsafe \{ shim::out\(out\) \}\?; [\w:]*opaque::with::<::([\w:]+), _>\(object, \|receiver\| \{ let result = ::([\w:]+)::(\w+)\(receiver\); out\.set\((.*)\); Ok\(\(\)\) \}\)\?; Ok\(\(\)\) \}\)")
NUMBERS = re.compile(r"result|shim::count\(result\)|[\w:]*enums::\w+_to\(result\)|[\w:]*FerroBase(?:Size|Vector|Point|Rect|Thickness|CornerRadius|Matrix|Color|FontWeight|PixelSize|PixelPoint|PixelRect)::from_rust\(&result\)")

# One thing a member may read, and what may stand between two of them.
PLAIN = re.compile(r"self(?:\.\w+)+\.(?:get|is_some|is_none|borrow\(\)\.is_some|borrow\(\)\.is_none)\(\)|self\.get_value\(Self::\w+_property\(\)\)|\*self\.\w+\.borrow\(\)")
MEMBER = re.compile(r"self\.(\w+)\(\)")
FIELD = re.compile(r"self\.\w+(?![\w(.])")
CONSTANT = re.compile(r"\b(?:[A-Z]\w*::)+[A-Z]\w*\b(?!\()|\b\d+(?:\.\d+)?\b|\b(?:true|false)\b")
BETWEEN = re.compile(r"[\s!&|<>=()+\-*/]*")


@functools.lru_cache(None)
def members(crate: str) -> dict:
    """The members without arguments of the classes of a crate that have a source of their own, by the class and their name: their bodies."""
    found = collections.defaultdict(list)
    for path in sorted((ROOT / "src" / CRATES[crate]).rglob("*.rs")):
        if "test" in path.stem or "tests" in path.parts:
            continue
        text = path.read_text(encoding="utf-8")
        for block in re.finditer(r"^impl (\w+) \{\n(.*?)^\}", text, re.M | re.S):
            for one in re.finditer(r"^    pub(?:\([\w: ]+\))? (?:const )?fn (\w+)\(&self\) -> ([^{;]+?) \{\n(.*?)^    \}", block[2], re.M | re.S):
                found[block[1], one[1]].append(re.sub(r"//.*", "", one[3]).strip())
    return found


def reads_only(crate: str, name: str, member: str, seen: tuple = ()) -> bool:
    """Whether a member of a class only reads."""
    bodies = members(crate).get((name, member), [])
    if len(bodies) != 1 or member in seen or ";" in bodies[0] or "{" in bodies[0]:
        return False
    body = PLAIN.sub(" ", re.sub(r"\n\s*\.", ".", bodies[0]))
    if not all(reads_only(crate, name, other, (*seen, member)) for other in MEMBER.findall(body)):
        return False
    return BETWEEN.fullmatch(CONSTANT.sub(" ", FIELD.sub(" ", MEMBER.sub(" ", body)))) is not None


def leaf_of(body: str) -> tuple | None:
    """The crate, the class and the member a function asks where it is of the form of a leaf."""
    found = OF_OBJECT.fullmatch(body) or OF_VALUE.fullmatch(body)
    if not found or not NUMBERS.fullmatch(found[4]):
        return None
    crate, *_, name = found[2].split("::")
    return (crate, name, found[3]) if crate in CRATES else None


def leaves(why: str = "") -> list:
    names = []
    for path in ABI:
        for one in FUNCTION.finditer(path.read_text(encoding="utf-8")):
            asked = leaf_of(re.sub(r"\s+", " ", one[3]).strip())
            is_leaf = asked is not None and reads_only(*asked)
            if one[1] == why:
                print(asked or "another form", "\n".join(members(asked[0]).get(asked[1:], ["no source of its own"])) if asked else re.sub(r"\s+", " ", one[3]), is_leaf, sep="\n")
            if is_leaf:
                names.append(one[1])
    return sorted(names)


def main() -> int:
    if "--why" in sys.argv:
        leaves(sys.argv[-1])
        return 0
    text = json.dumps({"about": "The functions of the C ABI that only read: written by scripts/avalonia_leaves.py from the sources of FerroUI.", "leaves": leaves()}, indent=1) + "\n"
    if "--write" in sys.argv and (not FILE.exists() or FILE.read_text(encoding="utf-8") != text):
        FILE.write_text(text, encoding="utf-8")
        print(f"{FILE.relative_to(ROOT)} written")
    elif "--check" in sys.argv and (not FILE.exists() or FILE.read_text(encoding="utf-8") != text):
        print(f"{FILE.relative_to(ROOT)} is not what the sources say: run scripts/avalonia_leaves.py --write", file=sys.stderr)
        return 1
    elif len(sys.argv) == 1:
        print(text, end="")
    return 0


if __name__ == "__main__":
    sys.exit(main())
