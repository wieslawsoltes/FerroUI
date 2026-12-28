#!/usr/bin/env python3
"""Finds the functions .NET may call as leaves, from the sources of FerroUI, and writes `bindings/dotnet/leaves.json`.

    dotnet_leaves.py [--check | --write | --why NAME]

.NET calls a function that calls nobody, waits for nobody and is short without telling its collector (`SuppressGCTransition`), which is several times
cheaper. Where such a function calls .NET all the same, the process ends. What a function takes and gives does not say whom it calls: a tick of the
clock takes a number, and runs every handler. So its source has to say it. There are three kinds:

- A function of the C ABI is generated, and this looks at what it does. It is a leaf when it asks an object or a value for one member that only reads
  (`reads_only`), or when it reckons with numbers and structs of them, and nothing it reaches is more than that (`reckons`).
- A function of the binding says itself that it is one (`leaf` in `managed.rs`). This follows all it calls (`reached`): what is in the binding to its
  source, and what is not has to be among the names below, which were looked at. Another name is an error that says who calls it. An operator has no
  name: a comparison in a function that has something .NET may have to compare is an error too (`compared`), unless it is among those with a reason.
- The functions of the table of the binding that are in the C ABI are named in `bridge.json`, and are followed in the same way.

What refuses something (`refuse!`) is none: it has the dispatcher look later whether somebody took the refusal, and the loop of an application may be
one of .NET.

What a source does not show is the last reference to an object going away, and what a handler of FerroUI does with a change. A leaf changes nothing that
has handlers, and what it holds is held by who gave it. A build with debug assertions ends where a leaf runs and something gets at the functions of .NET
(`for_call` in `managed.rs`), and `--check` sees that nothing gets at them in another way.
"""
import collections, functools, json, pathlib, re, sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
FILE = ROOT / "bindings/dotnet/leaves.json"
BRIDGE = ROOT / "bindings/dotnet/bridge.json"
NATIVE = ROOT / "bindings/dotnet/native/src"
ABI = sorted((ROOT / "src").glob("FerroUI.CApi*/generated.rs")) + sorted((ROOT / "src").glob("FerroUI.CApi*/generated/*.rs"))
CRATES = {"ferroui_base": "FerroUI.Base", "ferroui_controls": "FerroUI.Controls", "ferroui_controls_color_picker": "FerroUI.Controls.ColorPicker", "ferroui_system": "FerroUI.System"}

FUNCTION = re.compile(r'pub unsafe extern "C" fn (\w+)\(([^)]*)\) -> FerroStatus \{\n(.*?)\n\}\n', re.S)
# What the two kinds of receivers look like, and the answers that are numbers.
OF_OBJECT = re.compile(r"shim::run\(\|\| \{ let out = unsafe \{ shim::out\(out\) \}\?; let receiver = shim::object::<::([\w:]+)>\(object\)\?; let result = ::([\w:]+)::(\w+)\(&receiver\); out\.set\((.*)\); Ok\(\(\)\) \}\)")
OF_VALUE = re.compile(r"shim::run\(\|\| \{ let out = unsafe \{ shim::out\(out\) \}\?; [\w:]*opaque::with::<::([\w:]+), _>\(\w+, \|receiver\| \{ let result = ::([\w:]+)::(\w+)\(receiver\); out\.set\((.*)\); Ok\(\(\)\) \}\)\?; Ok\(\(\)\) \}\)")
NUMBERS = re.compile(r"result|shim::count\(result\)|[\w:]*enums::\w+_to\(result\)|[\w:]*FerroBase(?:Size|Vector|Point|Rect|Thickness|CornerRadius|Matrix|Color|FontWeight|FontMetrics|PixelSize|PixelPoint|PixelRect)::from_rust\(&result\)")

# One thing a member may read, and what may stand between two of them.
PLAIN = re.compile(r"self(?:\.\w+)+\.(?:get|is_some|is_none|borrow\(\)\.is_some|borrow\(\)\.is_none)\(\)|self\.get_value\(Self::\w+_property\(\)\)|\*self\.\w+\.borrow\(\)")
MEMBER = re.compile(r"self\.(\w+)\(\)")
FIELD = re.compile(r"self\.\w+(?![\w(.])")
CONSTANT = re.compile(r"\b(?:[A-Z]\w*::)+[A-Z]\w*\b(?!\()|\b\d+(?:\.\d+)?\b|\b(?:true|false)\b")
BETWEEN = re.compile(r"[\s!&|<>=()+\-*/]*")
# What is compared with a constant is a number or a member of an enumeration. The type of two others is not said, and two objects are compared as .NET says.
WITH_CONSTANT = re.compile(rf"(?:{CONSTANT.pattern})\s*[=!]=|[=!]=\s*(?:{CONSTANT.pattern})")

# What a function that reckons is made of: the C ABI around it, and what numbers, tuples, options and slices have. No cell, lock or object is among them.
AROUND = re.compile(r"shim::(?:run|out|value|slice|index|count|hash|character|optional_out)\b|[\w:]*enums::\w+_(?:from|to)\b|[\w:]*Ferro\w+::from_rust\b|\bvalue::into_rust\b|\.into_rust\b")
SUMS = frozenset("""abs acos asin atan atan2 cbrt ceil clamp copysign cos cosh exp exp2 floor fract hypot ln log10 log2 max min mul_add partial_cmp cmp powf powi rem_euclid
    div_euclid round round_ties_even signum sin sin_cos sinh sqrt tan tanh to_degrees to_radians total_cmp trunc is_nan is_finite is_infinite is_sign_negative checked_add checked_div checked_mul
    checked_rem checked_sub saturating_add saturating_mul saturating_sub wrapping_add wrapping_mul wrapping_sub wrapping_neg overflowing_add leading_zeros trailing_zeros count_ones
    rotate_left to_bits from_bits to_be_bytes to_le_bytes from_u32 is_power_of_two unsigned_abs abs_diff eq ne lt gt le ge not all any map map_or map_or_else and and_then or or_else ok
    ok_or err unwrap_or unwrap_or_default unwrap_or_else is_some is_none is_some_and is_none_or filter then then_some set iter copied len is_empty get first last contains
    binary_search binary_search_by partition_point fold sum from into try_from try_into unwrap expect swap rev enumerate zip take skip windows chunks default clone eq_ignore_ascii_case
    is_ascii_digit is_ascii_uppercase is_ascii_lowercase""".split())
# What stands before a parenthesis and is no call.
WORDS = frozenset("if while match for return in fn move loop as let else unsafe dyn impl where mut ref pub cfg any all not".split())

# What a function of the binding that is a leaf may call. First what the standard library has: it calls what it is given, whose source is there.
STANDARD = frozenset("""add add_assign all and and_then any as_any as_deref as_deref_mut as_mut as_mut_ptr as_ptr as_ref as_str bits borrow borrow_mut byte_add cast cast_const cast_mut chain clone cloned
    collect is_ok ok_or_else contains contains_key copied count default downcast downcast_ref downgrade enumerate eq expect extend fetch_and fetch_or filter filter_map find find_map first flatten fold
    for_each from from_bits from_ref from_raw_parts from_raw_parts_mut get get_mut get_or_insert_with insert into into_iter is_empty is_finite is_none is_none_or is_null is_some
    is_some_and iter iter_mut last last_mut leak len load map map_err map_or map_or_else max min ne new next null null_mut ok ok_or or or_else partition_point pop position ptr_eq push read retain
    replace rev set size_of skip step_by store strong_count sub successors swap take take_while then then_some to_bits to_string trailing_zeros try_from try_into try_with unwrap_or
    unwrap_or_default unwrap_or_else upgrade values values_mut with with_borrow with_borrow_mut with_capacity wrapping_add wrapping_mul wrapping_sub write zip as_bytes""".split())
TYPES = re.compile(r"[fiu]\d+|[iu]size|bool|str|Box|Rc|Arc|Weak|Cell|RefCell|Option|Some|String|Vec|HashMap|NonNull|OnceCell|Default|From|Into|Any")
# Then what FerroUI has. Each of them was looked at: it reads fields of an object, values of its store or a list it has, or writes to a field nobody hears of.
LOOKED_AT = frozenset("""
    cast downcast_ref is to_ref upcast Ref::upcast get_type FerroObject::vtable_of record_number id is_assignable_from ferroui_capi::base_type_of
    object_of ferroui_capi::call parent visual_parent templated_parent inheritance_parent interactive_parent styling_parent visual_root presenter
    items_panel_root items_control template_calendar Application::current Visual::visual_children_snapshot StyledElement::logical_children_snapshot
    children snapshot opened_popups navigation_stack modal_stack language_binding::known_inlines language_binding::known_items language_binding::known_items_of_menu Span::inlines TextBlock::text_property bounds
    render_scaling Marks::of value_priority has_own_value is_animating is_set value_is_overridden with_value ThemeVariant::actual_theme_variant_property
    language_binding::put_member_over language_binding::put_over language_binding::take_away as_styled finds_the_same may_have_resources resource_answers_version note_shared_answer selected_index anchor_index single_select ranges_enabled is_selected
    node binding::selected selection_mode IndexRange::get_at IndexRange::get_count IndexRange::from_index binding::model_of as_internal_selection_model commit_select
    commit_deselect base_on_items_added ItemsView::window MarkupType::registered_types ferroui_skia_capi::ferro_skia_api_table class_parts::with_list
    shim::run shim::out opaque::get_rc composition_type_name type_name code_page_coverage is_primary IEasing::ease SpringEasing::with_values KeySplineSolver::new get_spline_progress
    WeakRef::upgrade Form::default thread::check thread::guard key inherit_variant
    handles::status handles::get handles::retain Error::new error::status_or_value ids::intern_type""".split())
# And of the binding what holds a lock for one look into a table or one entry, where nobody is called and nobody waits, and what writes the form of a value it
# has: the object the value is, its numbers, the address of its text or one more handle. And what puts a number or several over those of a style: it has nothing to
# do with a value of another form. And the control an item of a list is, by whatever handle that has it: one more handle of it, by one look into the table of the types.
LOOKED_AT |= {"managed_registry::with", "managed_resources::write", "slots::over_as", "Control::from_boxed"}
# The priority the jobs of a thread go on with: on the thread of the dispatcher, in a turn, it is a field, and one of the schedules the dispatcher keeps takes the
# place of another one it keeps.
LOOKED_AT |= {"Dispatcher::set_current_priority", "DispatcherPriority::try_from"}
# The clock of a dispatcher whose platform is one of FerroUI: each reads that of the system. `ferro_avalonia_jobs_now` is for those alone, as .NET asks a platform
# that is an object of its own itself (`FerroDispatcherImpl.Now` is the only caller); a build with debug assertions ends where it is not so.
LOOKED_AT |= {"Dispatcher::now"}


COMMENT = re.compile(r"""//[^\n]*|/\*.*?\*/|b?r(#*)".*?"\1|b?"(?:\\.|[^"\\])*"|b?'(?:\\[^']+|[^\\'])'""", re.S)


def plain(text: str) -> str:
    """A source without its comments, and without what is in its strings; the lines are where they were."""
    def without(found) -> str:
        one = found[0].lstrip("br#")
        return '""' if one.startswith('"') else "' '" if one.startswith("'") else "\n" * found[0].count("\n")
    return COMMENT.sub(without, text)


Function = collections.namedtuple("Function", "file owner name head body")


def functions(text: str, file: str = "") -> list:
    """The functions of a source with the type they are in, what stands before the body and the body. Those a macro makes are there once, by the names of its
    parameters. Tests are left out."""
    text, found, around, at = plain(text).replace("$", ""), [], [], 0
    for end in re.finditer(r"[{};]", text):
        if end[0] == "{":
            head = text[at:end.start()]
            if one := re.search(r"\bfn (\w+)", head):
                around.append(("fn", one[1], end.end(), head))
            elif one := re.search(r"^\s*(?:#\[[^\]]*\]\s*)*(?:unsafe )?(?:impl\b(?:\s*<.*?>(?=\s))?\s+(?:.*? for )?|(?:pub(?:\([^)]*\))? )?trait )&?([\w:]+)", head, re.S):
                around.append(("type", one[1].split("::")[-1], 0, ""))
            elif one := re.search(r"\bmod (\w+)\s*$", head):
                around.append(("mod", one[1], 0, ""))
            else:
                around.append(("", "", 0, ""))
        elif end[0] == "}" and around:
            kind, name, start, head = around.pop()
            if kind == "fn" and not any(one[0] == "mod" and "test" in one[1] for one in around):
                found.append(Function(file, next((one[1] for one in reversed(around) if one[0] == "type"), ""), name, head, text[start:end.start()]))
        at = end.end()
    return found


CALL = re.compile(r"((?<!\.)\.)?((?:\w+(?:::<[^()]*?>)?::)*)(\w+)(?:::<[^()]*?>)?\s*\(|(?<![\w.:])((?:\w+::)+)([a-z_]\w*)\b(?!\s*(?:[(:!{]|::))")


def calls(function: Function) -> set:
    """What a function calls or passes on to be called: the names before the last, and that. A name of its own, what it was given and a variant are none."""
    heads = [function.head, *re.findall(r"\bfn \w+[^{]*", function.body)]
    own = {name for head in heads for name in re.findall(r"\b(\w+):", head)} | set(re.findall(r"\b(?:let (?:mut )?|fn )(\w+)", function.body))
    found = set()
    for one in CALL.finditer(function.body):
        before = tuple(part for part in re.sub(r"<[^()]*>", "", one[2] or one[4] or "").split("::") if part)
        name = one[3] or one[5]
        if name in WORDS or name[0].isupper() or name[0].isdigit() or not one[1] and not before and name in own:
            continue
        found.add(((".",) if one[1] else before, name))
    return found


# A function that is a value somebody was given: what .NET gave is called like this.
POINTER = re.compile(r"\.\w+\)\s*\(|\)\?\.\w+\)\(")


# ---- the functions of the C ABI ------------------------------------------------------------------------------------------


REEXPORTED_CRATES = {
    "ferroui_base": (
        "FerroUI.Base",
        "FerroUI.System",
        "FerroUI.Geometry",
        "FerroUI.Platform.Core",
        "FerroUI.Graphics.Contracts",
        "FerroUI.Rendering.Contracts",
        "FerroUI.Accessibility.Contracts",
        "FerroUI.Windowing.Contracts",
        "FerroUI.Compositor",
        "FerroUI.Markup.Syntax",
    ),
    "ferroui_controls": (
        "FerroUI.Controls",
        "FerroUI.Accessibility.Contracts",
        "FerroUI.Windowing.Contracts",
        "FerroUI.Platform.Core",
    ),
}


def sources(crate: str) -> list:
    dirs = REEXPORTED_CRATES.get(crate, (CRATES[crate],))
    return [
        path
        for directory in dirs
        for path in sorted((ROOT / "src" / directory).rglob("*.rs"))
        if "test" not in path.stem and "tests" not in path.parts
    ]


@functools.lru_cache(None)
def members(crate: str) -> dict:
    """The members without arguments of the classes of a crate that have a source of their own, by the class and their name: their bodies."""
    found = collections.defaultdict(list)
    for path in sources(crate):
        text = path.read_text(encoding="utf-8")
        for block in re.finditer(r"^impl (\w+) \{\n(.*?)^\}", text, re.M | re.S):
            for one in re.finditer(r"^    pub(?:\([\w: ]+\))? (?:const )?fn (\w+)\(&self\) -> ([^{;]+?) \{\n(.*?)^    \}", block[2], re.M | re.S):
                found[block[1], one[1]].append(re.sub(r"//.*", "", one[3]).strip())
    return found


def reads_only(crate: str, name: str, member: str, seen: tuple = ()) -> bool:
    """Whether a member of a class only reads."""
    bodies = members(crate).get((name, member), [])
    if len(bodies) != 1 or member in seen or ";" in bodies[0] or "{" in bodies[0] :
        return False
    if f"{name}::{member}" not in COMPARES_OTHERS and re.search(r"[=!]=", WITH_CONSTANT.sub(" ", bodies[0])):
        return False
    body = PLAIN.sub(" ", re.sub(r"\n\s*\.", ".", bodies[0]))
    if not all(reads_only(crate, name, other, (*seen, member)) for other in MEMBER.findall(body)):
        return False
    return BETWEEN.fullmatch(CONSTANT.sub(" ", FIELD.sub(" ", MEMBER.sub(" ", body)))) is not None


@functools.lru_cache(None)
def values(crate: str) -> tuple:
    """The functions of the types of a crate that are values, by the type and their name, and those of no type by their file and name. A value is copied: it
    has no reference to an object, no cell and no function that remembers something."""
    of_types, of_files, types = collections.defaultdict(list), collections.defaultdict(list), set()
    for path in dict.fromkeys(sources(crate) + (sources("ferroui_base") if crate != "ferroui_base" else [])):
        text = path.read_text(encoding="utf-8")
        types |= set(re.findall(r"#\[derive\([^)]*\bCopy\b[^)]*\)\]\n(?:\s*(?:#\[[^\]]*\]|///[^\n]*)\n)*\s*pub(?:\([^)]*\))? (?:struct|enum) (\w+)", text))
        types |= set(re.findall(r"^    (?:pub )?(?:struct|enum|flags) (\w+): \w+ \{", text, re.M))
        for one in functions(text, str(path)):
            (of_types[one.owner, one.name] if one.owner else of_files[one.file, one.name]).append(one)
    return of_types, of_files, types


def reckons(crate: str, name: str, member: str) -> str:
    """What a function of a type reaches that is more than reckoning with values; empty where there is nothing, and it is a leaf."""
    of_types, of_files, types = values(crate)
    seen, waiting = set(), [(name, member)]
    while waiting:
        owner, name = waiting.pop()
        if (owner, name) in seen:
            continue
        seen.add((owner, name))
        found = of_files.get((owner[1:], name)) if owner.startswith(":") else of_types.get((owner, name))
        if not found and owner in types and name in ("default", "clone", "eq"):
            # What the compiler makes for a value does it field by field.
            continue
        if not found:
            return f"{owner.split('/')[-1]}::{name}"
        for one in found:
            if macro := re.search(r"\b(?!matches|debug_assert|debug_assert_eq|assert|unreachable)(\w+)!", one.body):
                return f"{macro[0]} in {one.name}"
            if POINTER.search(one.body) or re.search(r"(?<!')\bstatic\b|\bdyn\b|&mut self", one.head + one.body):
                return f"a function it was given, or a state, in {one.name}"
            for before, other in calls(one):
                if before == (".",):
                    if other in SUMS:
                        continue
                    among = [(kind, other) for kind in types if (kind, other) in of_types]
                    if not among:
                        return f".{other} in {one.name}"
                    waiting += among
                elif not before:
                    waiting.append((":" + one.file, other))
                elif before[-1] in ("Self", one.owner):
                    waiting.append((one.owner, other))
                elif (before[-1], other) in of_types or before[-1] in types and before[-1] != "Default":
                    waiting.append((before[-1], other))
                elif before[-1][0].islower() and (files := [file for file, one_name in of_files if one_name == other and (pathlib.Path(file).stem == before[-1] or pathlib.Path(file).parent.name == before[-1])]):
                    waiting += [(":" + file, other) for file in files]
                elif other not in SUMS or not re.fullmatch(r"[fiu]\d+|[iu]size|char|bool|Option|Some|Self|mem|cmp|Ord|PartialOrd|PartialEq|Into|From|Default", before[-1]):
                    return f"{'::'.join(before)}::{other} in {one.name}"
    return ""


def asked_of(body: str) -> tuple | None:
    """The crate, the type and the member a function asks that takes values and gives values, where it does nothing else."""
    if re.search(r"shim::(?:object|optional_object|ui|handle|text)|opaque|callback|\bcrate::(?!enums|Ferro)", body) or not re.search(r"\bout\.set\(", body):
        return None
    asked = {one for one in re.findall(r"::(\w+)::([\w:]+)::(\w+)(?=\(|;)", AROUND.sub(" ", body)) if one[0] in CRATES}
    if len(asked) != 1:
        return None
    crate, path, member = asked.pop()
    return crate, path.split("::")[-1], member


def leaf_of(body: str) -> tuple | None:
    """The crate, the class and the member a function asks where it is of the form of a leaf that reads."""
    found = OF_OBJECT.fullmatch(body) or OF_VALUE.fullmatch(body)
    if not found or not NUMBERS.fullmatch(found[4]):
        return None
    crate, *_, name = found[2].split("::")
    return (crate, name, found[3]) if crate in CRATES else None


def why_not(body: str) -> str:
    """Why a function of the C ABI is no leaf; empty where it is one."""
    if asked := leaf_of(body):
        return "" if reads_only(*asked) else f"{asked[1]}::{asked[2]} does more than to read"
    if asked := asked_of(body):
        # A constant of a type is no call.
        return "" if asked[2].isupper() else (more := reckons(*asked)) and f"{asked[1]}::{asked[2]} reaches {more}"
    if re.search(r"::std::cmp::PartialEq::eq\(&receiver, &other\)|shim::hash\(&receiver\)", body) and "shim::value(this)" in body and "opaque" not in body:
        return ""
    return "another form"


# ---- the functions of the binding ----------------------------------------------------------------------------------------


@functools.lru_cache(None)
def binding() -> tuple:
    """The functions of the library of the binding by their file, and the names each file takes from another."""
    all_of, taken = {}, {}
    for path in sorted(NATIVE.glob("*.rs")):
        text = path.read_text(encoding="utf-8")
        all_of[path.stem] = functions(text, path.stem)
        taken[path.stem] = {name: one[1] for one in re.finditer(r"^\s*use crate::(\w+)::(?:\{([^}]*)\}|(\w+))", plain(text), re.M) for name in re.findall(r"\w+", one[2] or one[3])}
    return all_of, taken


SAYS = re.compile(r"\s*let _leaf = (?:crate::managed::)?leaf\(\);")


def own() -> dict:
    """The functions of the binding that say they are leaves."""
    return {one.name: one for of_file in binding()[0].values() for one in of_file if SAYS.match(one.body)}


# What may have an object of .NET in it: .NET says whether two of those are equal, and `==`, `contains` and a look into a map ask it.
COMPARED_BY_NET = frozenset({"ResourceKey", "ThemeVariant", "BoxedValue", "ResourceValue", "AnyValue"})
COMPARES = re.compile(r"(?<![=!<>])[=!]=(?!=)|\.(?:binary_search|cmp|contains|contains_key|entry|eq|get|get_mut|insert|ne|remove)\(\s*(?![\s)])|\b(?:debug_)?assert_(?:eq|ne)!")
# The functions that have such a thing, or do not say what they have, and compare something else, or compare it without .NET.
COMPARES_OTHERS = {
    "MaskedTextProvider::mask_completed": "two counts of characters",
    "MaskedTextProvider::mask_full": "two counts of characters",
    "managed::head_of": "the address of a table with the regions this module put its tables in",
    "managed_object::new": "the number of a form with that of no object",
    "managed_object::only_place": "how many copies of an object there are, and whether something came with it",
    "managed_resources::are_the_same": "two texts or two types: where one of the keys is an object, it has its answer before",
    "managed_resources::ferro_avalonia_resource_known": "the numbers of keys, variants and changes, and the addresses of hosts",
    "managed_selection::read": "an index with a range",
    "shown::is_kept": "the count of kept properties with zero",
    "store::known_of": "nothing: it looks at a place of a slice, by the number of a property",
    "store::known_slice": "the length of the cached slice with zero",
    "store::own_beside": "nothing: it looks at a place of a list, by the number of a property",
}
ITEM = re.compile(r"^\s*(?:pub(?:\([^)]*\))? )?(?:(?:struct|enum|union|type) (\w+)[^;{(=]*(\{(?:[^{}]|\{[^{}]*\})*\}|\([^;]*;|=[^;]*;)|static (\w+): ([^=;]+))", re.M)


def words(text: str) -> set:
    return set(re.findall(r"\w+", text))


def with_objects(sources: dict, all_of: dict, taken: dict) -> dict:
    """The names in each source of the binding for what may have an object of .NET in it: types, statics, and functions that return it."""
    items = {file: [(one[1] or one[3], words(one[2] or one[4])) for one in ITEM.finditer(plain(text))] for file, text in sources.items()}
    for file, of_file in all_of.items():
        items[file] += [(one.name, words(one.head.rpartition("->")[2])) for one in of_file if "->" in one.head and not one.owner]
        items[file] += [(one.owner, COMPARED_BY_NET) for one in of_file if one.name == "eq" and reached(one, all_of, taken).keys() & {"for_call", "callbacks"}]
    found, count = {file: set(COMPARED_BY_NET) for file in items}, 0
    while count != (count := sum(map(len, found.values()))):
        for file, of_file in items.items():
            found[file] |= {name for name, of_item in of_file if of_item & found[file]} | {name for name, other in taken[file].items() if name in found.get(other, ())}
    return found


def compared(function: Function, names: dict) -> str:
    """The first line where a function compares something while it has what .NET may have to compare. Empty where there is none, or it was looked at."""
    if f"{function.file}::{function.name}" in COMPARES_OTHERS or not words(f"{function.owner} {function.head} {function.body}") & names[function.file]:
        return ""
    return next((" ".join(line.split()) for line in function.body.split("\n") if COMPARES.search(line)), "")


def passed(function: Function) -> set:
    """The names a function gives on, without those of its own: they may be functions."""
    own = [function.head, *re.findall(r"\bfn \w+[^{]*|\blet [^=;]*=|\|[^|\n]*\|", function.body)]
    return set(re.findall(r"[(,]\s*([a-z_]\w*)\s*(?=[,)])", function.body)) - words(" ".join(own))


def reached(function: Function, all_of: dict, taken: dict, names: dict | None = None) -> dict:
    """What a leaf reaches that nobody has looked at, or that calls .NET, and the functions on the way to it; with the names of `with_objects` also what it compares."""
    more, seen, waiting = {}, set(), [(function, function.name)]
    while waiting:
        one, way = waiting.pop()
        if (one.file, one.owner, one.name) in seen:
            continue
        seen.add((one.file, one.owner, one.name))
        if POINTER.search(one.body) and "with" not in one.head:
            more["a function it was given"] = way
        if names and (line := compared(one, names)):
            more[f"what may be compared by .NET: {line}"] = way
        for before, name in {*calls(one), *(((), name) for name in passed(one) if any(other.name == name and not other.owner for file in (one.file, taken[one.file].get(name)) for other in all_of.get(file, [])))}:
            if name in ("for_call", "callbacks"):
                more[name] = way
                continue
            # The name of a function of a module or a type says nothing without that.
            is_named = before in ((), (".",)) or before[0] in ("std", "mem", "ptr", "slice") or TYPES.fullmatch(before[-1])
            is_known = is_named and (name in STANDARD or name in LOOKED_AT) or "::".join((*before[-1:], name)) in LOOKED_AT
            if before == (".",):
                # A method by its name: those of the same source, or else the only one of the name.
                found = [] if is_known else [other for other in all_of[one.file] if other.name == name and other.owner]
                if not found and not is_known:
                    found = [other for of_file in all_of.values() for other in of_file if other.name == name and other.owner]
                    found = found if len({other.file for other in found}) == 1 else []
            elif before and before[-1][0].isupper():
                found = [other for of_file in all_of.values() for other in of_file if other.name == name and other.owner == (one.owner if before[-1] == "Self" else before[-1])]
            else:
                # A module within a source is named after the source.
                inner = before and before[0] == "crate" and before[-1] not in all_of
                files = [before[-2] if inner and len(before) > 2 else before[-1]] if before else [one.file, taken[one.file].get(name)]
                found = [other for file in files for other in all_of.get(file, []) if other.name == name and not other.owner]
            if not found and not is_known:
                more["::".join((*before, name)).replace(".::", ".")] = way
            waiting += [(other, f"{way} > {other.name}") for other in found if f"{other.file}::{name}" not in LOOKED_AT]
    return more


@functools.lru_cache(None)
def names_of_binding() -> dict:
    return with_objects({path.stem: path.read_text(encoding="utf-8") for path in NATIVE.glob("*.rs")}, *binding())


def unread(all_of: dict) -> list:
    """Where the binding gets at functions of .NET without saying that it calls them now (`for_call`)."""
    direct = re.compile(r"(?<!for_call\()\b(?:CALLS|HOST|CALLBACKS)\.(?:get\(\)|with\(Cell::get\)|load\()")
    return [f"{one.file}.rs: {one.name} gets at functions of .NET without `for_call`" for of_file in all_of.values() for one in of_file if direct.search(one.body)]


def of_macros() -> list:
    """The leaves a macro of the binding makes, by the names it is given."""
    names = []
    for path in sorted(NATIVE.glob("*.rs")):
        text = path.read_text(encoding="utf-8")
        for macro in re.finditer(r"^macro_rules! (\w+) \{\n(.*?)^\}", text, re.M | re.S):
            if re.search(r"fn \$function\((?:(?!fn ).)*?\{\s*let _leaf = ", macro[2], re.S):
                names += [name for given in re.findall(rf"^{macro[1]}! \{{\n(.*?)^\}}", text, re.M | re.S) for name in re.findall(r"\bferro_avalonia_\w+", given)]
    return names


# ---- the list ------------------------------------------------------------------------------------------------------------


def leaves(why: str = "") -> list:
    names = []
    for path in ABI:
        for one in FUNCTION.finditer(path.read_text(encoding="utf-8")):
            body = re.sub(r"\s+", " ", one[3]).strip()
            is_not = why_not(body)
            if one[1] == why:
                asked = leaf_of(body) or asked_of(body)
                print(body, *(members(asked[0]).get(asked[1:], []) if asked else []), is_not or "It is a leaf.", sep="\n")
            if not is_not:
                names.append(one[1])
    return sorted({*names, *(name for name in own() if name.startswith("ferro_")), *of_macros()})


def wrong() -> list:
    """What is wrong with the leaves of the binding."""
    all_of, taken = binding()
    errors = [f"{name} is no leaf: {way} calls {what}" for name, function in sorted(own().items()) for what, way in sorted(reached(function, all_of, taken, names_of_binding()).items())]
    known = {f"{file}::{one.name}" for file, of_file in all_of.items() for one in of_file} | {"::".join(one) for crate in CRATES for one in members(crate)}
    errors += [f"{name} has a reason to compare, and is not there" for name in sorted(COMPARES_OTHERS.keys() - known)]
    abi = {one.name: one for path in sorted((ROOT / "src/FerroUI.CApi").glob("*.rs")) for one in functions(path.read_text(encoding="utf-8"), path.stem)}
    for name in json.loads(BRIDGE.read_text(encoding="utf-8"))["leaves"]:
        function = abi.get(f"ferro_{name}")
        if function is None:
            errors.append(f"ferro_{name} is not there")
            continue
        # A function without its module is one of its own source, or one that takes from another.
        asked = {"." + other if before == (".",) else "::".join((*(before or (function.file,))[-1:], other)) for before, other in calls(function)}
        errors += [f"ferro_{name} is no leaf: it calls {what}" for what in sorted(asked) if what not in LOOKED_AT and what[1:] not in STANDARD | LOOKED_AT]
    return errors + unread(all_of)


def main() -> int:
    if "--why" in sys.argv:
        name = sys.argv[-1]
        leaves(name)
        if name in own():
            print(own()[name].body, *(f"{way} calls {what}" for what, way in reached(own()[name], *binding(), names_of_binding()).items()), sep="\n")
        return 0
    text = json.dumps({"about": "The functions .NET calls as leaves: written by scripts/dotnet_leaves.py from the sources of FerroUI.", "leaves": leaves()}, indent=1) + "\n"
    if "--write" in sys.argv and (not FILE.exists() or FILE.read_text(encoding="utf-8") != text):
        FILE.write_text(text, encoding="utf-8")
        print(f"{FILE.relative_to(ROOT)} written")
    elif "--check" in sys.argv:
        errors = wrong()
        if not FILE.exists() or FILE.read_text(encoding="utf-8") != text:
            errors.append(f"{FILE.relative_to(ROOT)} is not what the sources say: run scripts/dotnet_leaves.py --write")
        print(*errors, sep="\n", end="\n" if errors else "", file=sys.stderr)
        return 1 if errors else 0
    elif len(sys.argv) == 1:
        print(text, end="")
    return 0


if __name__ == "__main__":
    sys.exit(main())
