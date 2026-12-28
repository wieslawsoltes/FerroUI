#!/usr/bin/env python3
"""Calls the functions of the binding of FerroUI.DotNet with what an application can get wrong, and lists what panics.

    check_dotnet_boundary.py LIBRARY [--only TEXT] [--all]
    check_dotnet_boundary.py --sandbox
    check_dotnet_boundary.py --check

What it calls is in `bindings/dotnet/native/boundary.json`, by group, and beside it what it leaves out and why. Nothing else is called: a function
of the binding that is in neither part is named at the end and makes the check fail, so a new one has to be put into one of them. `--check` only
compares the list with the sources, without a library and on any system: it names what is missing, what is gone, and what is there twice. The functions
that a macro writes are among those of the sources.

`--check` also compares the places of the generated calls: `FerroAbi.g.cs` of each assembly calls a function by its place in the table of `bound.rs`, so a
number beside the right one calls another function, with what that does not take. Both sides compare a number for the whole table when they start, but one
that was merged apart from the places says nothing about them. So each place is compared by its name, and the number is found again from the names.

Each function gets null, handles of nothing, of a released object and of objects of other classes, objects of its own class, numbers at the ends of
their ranges and numbers that are none, texts that are none of its values, and a call from another thread; then each property of each class gets
values it does not take, and an element with them is laid out. All of it has to come back: a function answers with a status. A panic is what the
library writes to standard error for one, whether the build unwinds or ends the process with it; a crash is a signal. The signatures are read from
the sources of the C ABI. What a function asks of its caller in its `# Safety` section is kept: a pointer has the room its length says, and a
pointer to an object is one of an object that is alive.

Calls with made-up arguments must not reach the system. So:

- the library is one without the backend of a system, the feature `slim-headless`; another one is refused before a function of it is called, by the
  libraries it is linked to, by its flags, and by what is loaded with it;
- it starts with the platform without a screen and the renderer that draws nothing, and no window is shown;
- a function that takes a path, an address or the name of a file is refused, wherever it is named, and so are the properties of such values;
- the calls run in a child process in a sandbox that denies everything but reading the libraries of the system, Python and the library, and writing
  to a folder of its own that is removed at the end: no network, no process, no service of the system (the pasteboard, the window server, the
  notifications, the launch services, the permissions), no file elsewhere. The child ends before it loads the library when it is not in it;
- a crash ends the child with a number and not with a signal, so the system writes no report and shows no dialog.

`--sandbox` tries the last two without a library. The check runs on macOS, where there is such a sandbox. The child is started again behind the
function that ended it.
"""
import argparse, collections, ctypes as c, json, os, pathlib, re, selectors, shutil, signal, subprocess, sys, tempfile, threading

ROOT = pathlib.Path(__file__).resolve().parent.parent
SOURCES = ['bindings/dotnet/native/src', *(f'src/FerroUI.CApi{part}' for part in ('', '.App', '.Base', '.Controls', '.Controls.Extra', '.Frameworks', '.Platform'))]
IDS = ROOT / 'bindings/dotnet/src/FerroUI.Avalonia.Interop/Generated/FerroIds.g.cs'
LIST = ROOT / 'bindings/dotnet/native/boundary.json'
FLAGS = ROOT / 'bindings/dotnet/native/src/backend.rs'
BOUND = ROOT / 'bindings/dotnet/native/src/bound.rs'
# What a library for this check can have (`ferro_avalonia_capabilities`) and what it can be linked to. Everything else is refused.
HAS = re.compile(r'HEADLESS|VELLO|SHARED_\w+|THEME_\w+|COLOR_PICKER|RUNTIME_MARKUP')
LINKED = re.compile(r'/usr/lib/\S+|/System/Library/Frameworks/(CoreFoundation|Foundation|CoreText|CoreGraphics|IOKit|Security)\.framework/\S+')
DESKTOP = re.compile(r'/(AppKit|Cocoa|Carbon|UserNotifications|WebKit|HIToolbox|SkyLight|Metal|AVFoundation|UniformTypeIdentifiers|LaunchServices)\.framework/')
# A text with such a name is a path, an address or a name of something outside of the process; the data of a path are its lines.
OUTSIDE = re.compile(r'path(?!_data)|uri|url|address|file|folder|director|host|process|command|launch|volume|socket')
TEXT = re.compile(r'\*const (c_char|u8|u16)$|FerroStr$|FerroSlice$')
SANDBOX = """(version 1)
(deny default)
(allow process-exec* (subpath (param "PYTHON")))
(allow file-read* file-map-executable (subpath "/usr/lib") (subpath "/usr/share") (subpath "/System") (subpath "/private/var/db/dyld") (subpath "/private/var/db/timezone")
    (literal "/") (literal "/dev/null") (literal "/dev/random") (literal "/dev/urandom") (literal "/dev/dtracehelper") (literal "/private/etc/localtime")
    (subpath (param "PYTHON")) (literal (param "PROGRAM")) (literal (param "LIBRARY")) (subpath (param "FOLDER")))
(allow file-read-metadata)
(allow file-write* (subpath (param "FOLDER")) (literal "/dev/null"))
(allow sysctl-read)
(allow signal process-info* (target self))
"""
# What the sandbox has to deny. The system is asked whether it would, so none of it is tried.
DENIED = ['network-outbound', 'network-bind', 'process-fork', 'appleevent-send', 'lsopen', 'user-preference-write', 'iokit-open-user-client', 'job-creation']
SERVICES = ['com.apple.windowserver.active', 'com.apple.pasteboard.1', 'com.apple.coreservices.launchservicesd', 'com.apple.coreservices.appleevents', 'com.apple.usernoted.client',
            'com.apple.usernotifications.usernotificationservice', 'com.apple.tccd', 'com.apple.tccd.system', 'com.apple.dock.server', 'com.apple.lsd.open', 'com.apple.lsd.mapdb', 'com.apple.pboard']
CRASHES = [signal.SIGILL, signal.SIGTRAP, signal.SIGABRT, signal.SIGFPE, signal.SIGBUS, signal.SIGSEGV, signal.SIGSYS]
SEEN = re.compile(r"^thread '.*' (?:\(\d+\) )?panicked at (.*?):?$")
INTEGERS = {'i8': c.c_int8, 'u8': c.c_uint8, 'i16': c.c_int16, 'u16': c.c_uint16, 'i32': c.c_int32, 'u32': c.c_uint32, 'FerroStatus': c.c_int32,
            'i64': c.c_int64, 'u64': c.c_uint64, 'isize': c.c_int64, 'usize': c.c_uint64, 'FerroHandle': c.c_uint64, 'c_int': c.c_int32}
FLOATS = {'f32': c.c_float, 'f64': c.c_double}


def split(text):
    parts, depth, last = [], 0, 0
    for at, letter in enumerate(text):
        if letter in '(<[': depth += 1
        elif letter in ')>]' and text[at - 1] != '-': depth -= 1
        elif letter == ',' and depth == 0: parts.append(text[last:at]); last = at + 1
    return [part.strip() for part in [*parts, text[last:]] if part.strip()]


def past(text, at):
    """The place behind the bracket that closes the one before `at`."""
    depth = 1
    while depth:
        depth += 1 if text[at] in '([{' else -1 if text[at] in ')]}' else 0
        at += 1
    return at


def matcher_of(tokens):
    """The expression for what a macro takes again and again: the fragments by their names, and anything where the macro repeats once more."""
    made, at, after_fragment = '', 0, False
    while at < len(tokens):
        if tokens.startswith('$(', at):
            at, after_fragment = past(tokens, at + 2), False
            while tokens[at - 1] not in '*+?' or tokens[at - 1:at + 1] == '**': at += 1
            made += r'(?:.*?)'
        elif fragment := re.compile(r'\$(\w+):(\w+)').match(tokens, at):
            made += f'(?P<{fragment[1]}>' + {'ident': r'\w+', 'literal': r'[^\s,;]+'}.get(fragment[2], r'[^;{}]+?') + ')'
            at, after_fragment = fragment.end(), True
        elif tokens[at].isspace():
            space = re.compile(r'\s+').match(tokens, at)
            made += r'\s+' if after_fragment and tokens.startswith('$', space.end()) and not tokens.startswith('$(', space.end()) else r'\s*'
            at = space.end()
        else:
            made, at, after_fragment = made + re.escape(tokens[at]), at + 1, False
    return re.compile(made, re.S)


def by_macros(text):
    """The heads of the exported functions that the macros of a file write, a function for each time a macro repeats them."""
    heads = []
    for macro in re.finditer(r'macro_rules! (\w+)\s*\{\s*\(', text):
        end = past(text, macro.end())
        tokens, body = text[macro.end():end - 1].strip(), text[end:past(text, text.index('{', end) + 1)]
        written = re.findall(r'#\[no_mangle\]\s*pub\s+(?:unsafe\s+)?extern "C" fn \$\w+\s*\([^{]*\{', body)
        if not written or not tokens.startswith('$('): continue
        matcher = matcher_of(tokens[2:past(tokens, 2) - 1])
        for call in re.finditer(rf'\b{macro[1]}!\s*\{{', text):
            for one in matcher.finditer(text[call.end():past(text, call.end()) - 1]):
                heads += [re.sub(r'\$(\w+)', lambda name: one.groupdict().get(name[1]) or name[0], head) for head in written]
    return '\n'.join(heads)


def functions():
    """The exported functions with the names and types of what they take, and the structs that are passed by value."""
    found, structs = {}, {}
    for folder in SOURCES:
        for path in sorted((ROOT / folder).rglob('*.rs')):
            text = re.sub(r'//[^\n]*', '', path.read_text(encoding='utf-8'))
            if 'macro_rules!' in text and 'no_mangle' in text: text += by_macros(text)
            for name, body in re.findall(r'#\[repr\(C[^)]*\)\][^{;]*?pub struct (\w+)\s*\{(.*?)\n\}', text, re.S):
                structs[name] = [(field.split(':')[0].replace('pub ', '').strip(), field.split(':', 1)[1].strip()) for field in split(re.sub(r'#\[[^\]]*\]', '', body)) if ':' in field]
            for start in re.finditer(r'#\[no_mangle\](?:\s*#\[[^\]]*\])*\s*pub\s+(?:unsafe\s+)?extern "C" fn (\w+)\s*\(', text):
                end = past(text, start.end())
                gives = re.match(r'\s*->\s*([^{]+?)\s*(?:where\b[^{]*)?\{', text[end:end + 300])
                parameters = [tuple(piece.strip() for piece in part.split(':', 1)) for part in split(' '.join(text[start.end():end - 1].split()))]
                found.setdefault(start[1], (parameters, gives[1] if gives else ''))
    return found, structs


def plan(only):
    """What the child calls: the functions named in the list with their signatures, and what there is that the list does not name."""
    found, structs = functions()
    listed, flags = json.loads(LIST.read_text(encoding='utf-8')), FLAGS.read_text(encoding='utf-8')
    called = [name for group in listed['called'].values() for name in group['functions']]
    left = {name for names in listed['left'].values() for name in names}
    for name in called:
        outside = [parameter for parameter, type_ in found.get(name, ([], ''))[0] if TEXT.search(type_) and OUTSIDE.search(parameter)]
        if outside or name in left: raise SystemExit(f'{LIST.name}: {name} is not one to call: ' + (f'it takes {", ".join(outside)}' if outside else 'it is among those left out'))
    ids = IDS.read_text(encoding='utf-8')
    numbers = lambda name: {key: int(value) for key, value in re.findall(r'public const long (\w+) = (-?\d+)L;', ids[ids.index(f'static class {name}'):].split('\n    }')[0])}
    values = listed['left_values']
    return {
        'functions': {name: found[name] for name in called if name in found and only in name},
        'structs': structs,
        'types': {name: number for name, number in numbers('Types').items() if not re.search(values['classes'], name)},
        'properties': {name: number for name, number in numbers('Properties').items() if not re.search(values['properties'], name)},
        'refused': [(name, int(bit)) for name, bit in re.findall(r'const FERRO_CAP_(\w+): u64 = 1 << (\d+);', flags) if not HAS.fullmatch(name)],
        'is_part': bool(only),
    }, sorted(name for name in found if name.startswith('ferro_avalonia_') and name not in left and name not in called), sorted(name for name in [*called, *left] if name not in found)


def report(unlisted, gone):
    """Names what the list and the sources do not have in common: how many there are."""
    listed = json.loads(LIST.read_text(encoding='utf-8'))
    names = [*(name for group in listed['called'].values() for name in group['functions']), *(name for names in listed['left'].values() for name in names)]
    twice = sorted(name for name, times in collections.Counter(names).items() if times > 1)
    for name in unlisted: print(f'{name} is not in {LIST.name}: it is not called; it belongs to those that are or to those that are left out, with the reason')
    for name in gone: print(f'{name} is in {LIST.name} and in no source')
    for name in twice: print(f'{name} is in {LIST.name} twice')
    return len(unlisted) + len(gone) + len(twice)


def number_of(names):
    """The number the generator has for the names of functions in their order (`Hash` in `AbiBinder.cs`), and for other texts in a row."""
    number = 14695981039346656037
    for letter in ';'.join(names).encode(): number = (number ^ letter) * 1099511628211 % (1 << 64)
    return number


def misplaced(bound, assemblies):
    """What the table of the library (`bound.rs`) and the calls of the assemblies (`FerroAbi.g.cs` by its name) do not have in common, the first wrong
    place of each, and how many calls there are."""
    entries = re.findall(r'^    Bound\((.+?::)(\w+) as ', bound, re.M)
    order = [name for path, name in entries if path != 'absent::']
    # What a library was built without has the place of the function itself.
    wrong = [f'bound.rs: {name} stands for {after[1]}' for (path, name), after in zip(entries, [*entries[1:], ('', 'nothing')]) if path == 'absent::' and after[1] != name]
    said = {name: int(number) for name, number in re.findall(r'const (ORDER|TAKES): u64 = (\d+);', bound)}
    if said.get('ORDER') != number_of(order): wrong.append('bound.rs: ORDER is not the number of the functions in their order')
    calls = 0
    for assembly, text in assemblies.items():
        places = re.findall(r'^ +internal static int (\w+)\([^\n]*?s_table\[(\d+)\]', text, re.M)
        calls += len(places)
        if len(places) != text.count('s_table['): wrong.append(f'{assembly}: {text.count("s_table[") - len(places)} calls are not in the form this reads')
        if f'const ulong Fingerprint = {said.get("ORDER", 0) ^ said.get("TAKES", 0)}UL ^ FerroBound.Layout;' not in text: wrong.append(f'{assembly}: its Fingerprint is not the one of bound.rs')
        at = lambda place: order[place] if place < len(order) else 'nothing'
        if others := [(name, int(place)) for name, place in places if at(int(place)) != name]:
            name, place = others[0]
            wrong.append(f'{assembly}: {name} is called at the place {place} of bound.rs, where {at(place)} is; {len(others)} of {len(places)} calls are wrong')
    return wrong, calls


class Library:
    def __init__(self, path, given):
        self.functions, self.structs, self.types, self.properties = (given[name] for name in ('functions', 'structs', 'types', 'properties'))
        self.library = c.CDLL(str(path))
        self.made = {}
        self.functions = {name: signature for name, signature in self.functions.items() if hasattr(self.library, name)}
        self.nothing = c.CFUNCTYPE(c.c_int64)(lambda: 0)
        self.rooms = [c.create_string_buffer(1 << 16) for _ in range(8)]
        self.snake = {re.sub(r'(?<=[a-z0-9])(?=[A-Z])|(?<=[A-Z])(?=[A-Z][a-z])', '_', name).lower(): number for name, number in self.types.items()}
        self.opaque = collections.defaultdict(list)

    def ctype(self, type_):
        type_ = re.sub(r"&'?\w* ?", '*const ', type_) if type_.startswith('&') else type_
        name = type_.split('::')[-1]
        if type_.startswith('*') or 'fn(' in type_ or type_.startswith('Option<') or name.endswith('Fn') or name in ('Handler', 'Hear'): return c.c_void_p
        if name == 'bool': return c.c_bool
        if name in INTEGERS: return INTEGERS[name]
        if name in FLOATS: return FLOATS[name]
        if name not in self.structs: return None
        if name not in self.made:
            fields = [(field, self.ctype(inner)) for field, inner in self.structs[name]]
            self.made[name] = None if any(kind is None for _, kind in fields) else type(name, (c.Structure,), {'_fields_': fields})
        return self.made[name]

    def call(self, name, values, gives=c.c_int64):
        function = getattr(self.library, name)
        function.restype = gives
        function.argtypes = [type(value) for value in values]
        return function(*values)

    def create(self, type_):
        return self.call('ferro_create', [c.c_int64(type_)], c.c_uint64)


WHOLE = [-1, 1 << 62, -(1 << 63), 1, 0, 7]
REAL = [float('nan'), float('inf'), float('-inf'), -1.0, 1e308, 0.5]
SPACE = [0, -1, 3, -(1 << 63)]
OTHERS = ['Button', 'TextBlock', 'SolidColorBrush', 'Canvas', 'ListBox', 'Window', 'Style', 'NavigationPage', 'MenuItem', 'ResourceDictionary', 'TextBox', 'Animation']


class Calls:
    """The calls a function gets: `which` numbers them."""
    COUNT = 1 + len(WHOLE) + len(OTHERS) + len(REAL) + 1

    def __init__(self, library):
        self.library = library
        self.released = library.create(library.types['Button'])
        library.call('ferro_release', [c.c_uint64(self.released)])
        self.kept = []

    def handle(self, name, at, which):
        library = self.library
        if which <= 0: return [0, 1, 0xDEADBEEF, (1 << 64) - 1, (7 << 32) | 1, self.released][-which % 6]
        words = name.removeprefix('ferro_').removeprefix('avalonia_').split('_')
        if at == 0 or which % 2:
            for length in range(len(words), 0, -1):
                kind = '_'.join(words[:length])
                if library.opaque.get(kind): return library.opaque[kind][-1]
                if kind in library.snake and (made := library.create(library.snake[kind])): return self.keep(made)
        return self.keep(library.create(library.types[OTHERS[(which + at) % len(OTHERS)]]))

    def keep(self, handle):
        self.kept.append(handle)
        return handle

    def values(self, name, parameters, which):
        """What the function is called with, or `None` where it takes a value this program cannot make."""
        library, values, before = self.library, [], ''
        handles = 0 if which <= len(WHOLE) else which
        for at, (parameter, type_) in enumerate(parameters):
            kind = library.ctype(type_)
            if kind is None: return None
            is_length = kind in (c.c_int32, c.c_int64, c.c_uint64) and re.search(r'len|count|capacity|size|room', parameter) and before.startswith('*')
            if type_.endswith('FerroHandle') and kind is c.c_uint64: value = self.handle(name, at, handles - at if handles == 0 else handles)
            elif kind is c.c_void_p and re.search(r'(FerroObject|TypeInfo|FerroProperty)$', type_) and type_.startswith('*const Ferro' if 'TypeInfo' not in type_ else '*const T'):
                value = self.address(type_, which)
            elif kind is c.c_void_p: value = 0 if which == 0 else c.cast(library.nothing, c.c_void_p).value if 'fn(' in type_ or type_.endswith('Fn') or type_ in ('Handler', 'Hear') else c.addressof(library.rooms[at % 8])
            elif kind is c.c_bool: value = bool((which + at) % 2)
            elif kind in FLOATS.values(): value = REAL[(which + at) % len(REAL)] if which else 0.0
            elif kind in INTEGERS.values():
                value = (SPACE if is_length else WHOLE)[(which + at) % (len(SPACE) if is_length else len(WHOLE))] if which else 0
                bits = c.sizeof(kind) * 8
                value = value if value in (-1, 0, 1, 3, 7) else (1 << bits - 1) - 1 if value > 0 else -(1 << bits - 1)
            else:
                value = kind()
                for field, inner in kind._fields_:
                    if inner in FLOATS.values(): setattr(value, field, REAL[(which + at) % len(REAL)])
                    elif inner in INTEGERS.values(): setattr(value, field, -1 if which % 2 else 0)
            values.append(value if isinstance(value, c.Structure) else kind(value))
            before = type_
        return values

    def address(self, type_, which):
        library = self.library
        if type_.endswith('TypeInfo'): return library.call('ferro_avalonia_type', [c.c_int64(library.types[OTHERS[which % len(OTHERS)]])], c.c_void_p)
        if type_.endswith('FerroProperty'):
            numbers = list(library.properties.values())
            return library.call('ferro_avalonia_property', [c.c_int64(numbers[which * 131 % len(numbers)])], c.c_void_p) if hasattr(library.library, 'ferro_avalonia_property') else 0
        return library.call('ferro_avalonia_object_address', [c.c_uint64(self.handle('', 1, which + 1))], c.c_void_p)

    def end(self):
        for handle in self.kept: self.library.call('ferro_release', [c.c_uint64(handle)])
        self.kept.clear()


def say(text):
    os.write(2, f'\n@@ {text}\n'.encode())


def confine():
    """Ends the process unless it is in the sandbox, and lets a crash end it with the number of the signal."""
    system = c.CDLL('/usr/lib/libSystem.B.dylib')
    asks = system.sandbox_check
    asks.argtypes = [c.c_int, c.c_char_p, c.c_int]
    is_open = [what for what in DENIED if not asks(os.getpid(), what.encode(), 0)]
    is_open += [name for name in SERVICES if not asks(os.getpid(), b'mach-lookup', 2, c.c_char_p(name.encode()))]
    is_open += [name for name in ('/', '/private/tmp', '/Users/Shared', '/Applications') if not asks(os.getpid(), b'file-write-create', 1, c.c_char_p(name.encode() + b'/boundary'))]
    if is_open:
        say('none the process is not in the sandbox: it has ' + ', '.join(is_open))
        os._exit(2)

    class Stack(c.Structure): _fields_ = [('at', c.c_void_p), ('size', c.c_size_t), ('flags', c.c_int)]
    class Action(c.Structure): _fields_ = [('handler', c.c_void_p), ('mask', c.c_uint32), ('flags', c.c_int)]
    confine.room = c.create_string_buffer(1 << 17)
    system.sigaltstack(c.byref(Stack(c.addressof(confine.room), len(confine.room), 0)), None)
    for number in CRASHES: system.sigaction(int(number), c.byref(Action(c.cast(system._exit, c.c_void_p).value, 0, 1)), None)  # SA_ONSTACK
    return system


def loaded(system):
    system._dyld_get_image_name.restype = c.c_char_p
    return [name for name in (system._dyld_get_image_name(at).decode() for at in range(system._dyld_image_count())) if DESKTOP.search(name)]


def child(path, folder, start):
    """Runs the calls from number `start` on, and says each before it."""
    system = confine()
    os.chdir(folder)
    given = json.loads((folder / 'plan.json').read_text(encoding='utf-8'))
    library = Library(path, given)
    has = library.call('ferro_avalonia_capabilities', [], c.c_uint64)
    if wrong := [name for name, bit in given['refused'] if has >> bit & 1] + loaded(system):
        say('none this library reaches the system: ' + ', '.join(wrong))
        return 2
    # The platform without a screen (1), the renderer that draws nothing (12) and the simple theme (2).
    status = library.call('ferro_avalonia_init_backend', [c.c_int32(1), c.c_int32(12), c.c_int32(2), c.c_uint64(0)], c.c_int32)
    if status != 0 or library.call('ferro_avalonia_active_windowing', [], c.c_int32) != 1 or loaded(system):
        say(f'none the library does not start without a screen: {status} {" ".join(loaded(system))}')
        return 2
    calls, number = Calls(library), 0
    jobs = lambda: library.call('ferro_avalonia_run_jobs', [c.c_int32(-5)], c.c_int32)
    # What makes an object comes first: the others are called with what it made.
    names = sorted(library.functions, key=lambda name: (not re.search(r'_new$|_new_|_with_|_from_|_create', name), name))
    for name in names:
        parameters, gives = library.functions[name]
        number += 1
        if number <= start: continue
        kind = library.ctype(gives) if gives else c.c_int64
        if kind is None or any(library.ctype(type_) is None for _, type_ in parameters):
            say(f'{number} {name} unknown')
            continue
        for which in range(calls.COUNT):
            say(f'{number} {name} {which}')
            for room in library.rooms: c.memset(room, 0 if which % 2 else 49, len(room) - 8)
            values = calls.values(name, parameters, which)
            if which == calls.COUNT - 1:
                thread = threading.Thread(target=library.call, args=(name, values, kind))
                thread.start()
                thread.join()
            else:
                status = library.call(name, values, kind)
                out = [at for at, (_, type_) in enumerate(parameters) if type_ == '*mut FerroHandle']
                if which > len(WHOLE) and status == 0 and len(out) == 1 and re.search(r'_new$|_new_|_with_|_from_|_create', name):
                    words = name.removeprefix('ferro_').split('_')
                    handle = c.cast(library.rooms[out[0] % 8], c.POINTER(c.c_uint64))[0]
                    for length in range(1, len(words)): library.opaque['_'.join(words[:length])].append(handle)
            calls.end()
        say(f'{number} {name} jobs')
        jobs()
    if given['is_part']:
        say('done done')
        return 0
    window = library.create(library.types['Window'])
    for name, type_ in library.types.items():
        number += 1
        if number <= start: continue
        for which in range(len(REAL)):
            say(f'{number} {name} values {which}')
            if not (element := library.create(type_)): break
            handle, other = c.c_uint64(element), c.c_uint64(library.create(library.types[OTHERS[which]]))
            for property_ in library.properties.values():
                at = c.c_int64(property_)
                library.call('ferro_set_f64', [handle, at, c.c_double(REAL[which])], c.c_int32)
                library.call('ferro_set_i64', [handle, at, c.c_int64(WHOLE[which])], c.c_int32)
                library.call('ferro_set_bool', [handle, at, c.c_bool(which % 2 == 1)], c.c_int32)
                library.call('ferro_set_str', [handle, at, c.c_char_p(b'none of its values'), c.c_int64(-1)], c.c_int32)
                library.call('ferro_set_handle', [handle, at, other], c.c_int32)
            say(f'{number} {name} layout {which}')
            library.call('ferro_set_handle', [c.c_uint64(window), c.c_int64(library.properties['Content']), handle], c.c_int32)
            jobs()
            library.call('ferro_avalonia_element_measure', [handle, c.c_double(100), c.c_double(100)], c.c_int32)
            library.call('ferro_set_handle', [c.c_uint64(window), c.c_int64(library.properties['Content']), c.c_uint64(0)], c.c_int32)
            jobs()
            for one in (handle, other): library.call('ferro_release', [one])
    say('done done')
    return 0


def confined(library, folder, *arguments):
    """The command that runs this program in the sandbox, and what its environment has."""
    given = {'PYTHON': pathlib.Path(sys.base_prefix).resolve(), 'PROGRAM': pathlib.Path(__file__).resolve(), 'LIBRARY': library, 'FOLDER': folder}
    return ['/usr/bin/sandbox-exec', '-p', SANDBOX, *(part for name, path in given.items() for part in ('-D', f'{name}={path}')),
            str(pathlib.Path(sys.executable).resolve()), '-I', '-S', '-B', str(given['PROGRAM']), str(library), '--folder', str(folder), *arguments], {'HOME': str(folder), 'TMPDIR': str(folder), 'RUST_BACKTRACE': '0'}


def try_sandbox(folder):
    """What the sandbox denies and how a crash ends, without a library."""
    for what, expected in [('none', [0]), ('abort', [signal.SIGABRT]), ('null', [signal.SIGSEGV]), ('stack', [signal.SIGSEGV, signal.SIGBUS]), ('write', [0]), ('connect', [0]), ('start', [0])]:
        command, environment = confined(folder, folder, '--try', what)
        done = subprocess.run(command, env=environment, capture_output=True, text=True, timeout=60)
        if done.returncode not in expected: raise SystemExit(f'the sandbox, {what}: ended with {done.returncode} and not {expected[0]}: {done.stderr.strip()[-600:]}')
        print(f'the sandbox, {what}: as it has to be')
    return 0


def try_one(what, folder):
    system = confine()
    if what == 'abort': os.abort()
    if what == 'null': c.string_at(0)
    if what == 'stack': __import__('faulthandler')._stack_overflow()
    (folder / 'own').write_text('it can write here')
    for action in {'write': [lambda: open('/private/tmp/boundary', 'w')], 'connect': [lambda: __import__('socket').create_connection(('127.0.0.1', 9), 1)], 'start': [lambda: subprocess.run(['/usr/bin/true'])]}.get(what, []):
        try: action()
        except PermissionError: continue
        return 1
    return 0


def main():
    parser = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    parser.add_argument('library', type=pathlib.Path, nargs='?', help='a library with the feature slim-headless')
    parser.add_argument('--only', default='', help='the functions with this in their names, without the properties')
    parser.add_argument('--all', action='store_true', help='each call that panics, not only the first at a place')
    parser.add_argument('--sandbox', action='store_true', help='tries the sandbox, without a library')
    parser.add_argument('--check', action='store_true', help='compares the list with the sources, without a library')
    for name in ('--start', '--folder', '--try'): parser.add_argument(name, help=argparse.SUPPRESS)
    given = parser.parse_args()
    if given.folder: return try_one(getattr(given, 'try'), pathlib.Path(given.folder)) if getattr(given, 'try') else child(given.library, pathlib.Path(given.folder), int(given.start))
    if given.check:
        calls, *differences = plan('')
        wrong = report(*differences)
        print(f'{len(calls["functions"])} functions are called with what is wrong, and {LIST.name} differs from the sources in {wrong}')
        moved, places = misplaced(BOUND.read_text(encoding='utf-8'), {path.parent.parent.name: path.read_text(encoding='utf-8') for path in sorted(ROOT.glob('bindings/dotnet/src/*/Generated/FerroAbi.g.cs'))})
        for line in moved: print(line)
        print(f'{places} calls name their place in bound.rs' if not moved else 'the generator writes FerroAbi.g.cs of all assemblies and bound.rs together: take neither from a merge, and run it again')
        return 1 if wrong or moved else 0
    if sys.platform != 'darwin' or not os.path.exists('/usr/bin/sandbox-exec'): raise SystemExit('the check runs in a sandbox of macOS, and there is none')
    if not given.sandbox and not given.library: parser.error('a library')
    folder = pathlib.Path(tempfile.mkdtemp(prefix='boundary-')).resolve()
    try: return try_sandbox(folder) if given.sandbox else check(given, given.library.resolve(strict=True), folder)
    finally: shutil.rmtree(folder, ignore_errors=True)


def check(given, library, folder):
    linked = [line.split(' (')[0].strip() for line in subprocess.run(['/usr/bin/otool', '-L', str(library)], check=True, capture_output=True, text=True).stdout.splitlines()[1:]]
    if wrong := [name for name in linked if not LINKED.fullmatch(name) and pathlib.Path(name).name != library.name]:
        raise SystemExit('this library is not one for the check, which needs the feature slim-headless: it is linked to ' + ', '.join(wrong))
    calls, unlisted, gone = plan(given.only)
    (folder / 'plan.json').write_text(json.dumps(calls), encoding='utf-8')
    panics, ends, start, is_done, unknown = collections.OrderedDict(), [], 0, False, []
    while not is_done:
        command, environment = confined(library, folder, '--start', str(start))
        process = subprocess.Popen(command, env=environment, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, start_new_session=True)
        waits = selectors.DefaultSelector()
        waits.register(process.stderr, selectors.EVENT_READ)
        at, place, rest, is_late, last = 'the start of the library', None, b'', False, []
        while True:
            if not waits.select(timeout=60):
                is_late = True
                process.kill()
                break
            chunk = os.read(process.stderr.fileno(), 1 << 16)
            if not chunk: break
            *lines, rest = (rest + chunk).split(b'\n')
            for line in (line.decode(errors='replace') for line in lines):
                if line.startswith('@@ '):
                    number, at = line[3:].split(' ', 1)
                    if number == 'done': is_done = True
                    elif number.isdigit(): current = int(number)
                    else: raise SystemExit(at)
                    if at.endswith(' unknown'): unknown.append(at.split()[0])
                    place = None
                elif found := SEEN.match(line): place = found[1]
                elif place is not None and line.strip():
                    panics.setdefault((place, line[:200]), []).append(at)
                    place = None
                elif line.strip(): last = [*last[-3:], line[:200]]
        code = process.wait()
        if is_done or code == 0: break
        ends.append((at, 'it does not return' if is_late else signal.Signals(abs(code)).name if code < 0 or code in CRASHES else f'exit {code}: {" ".join(last)}'))
        if at == 'the start of the library': raise SystemExit(f'{at}: {ends[-1][1]}')
        start = current
    for (place, text), where in panics.items():
        print(f'panic at {place}: {text}')
        for at in (where if given.all else where[:1]): print(f'    {at}' + ('' if given.all or len(where) == 1 else f' and {len(where) - 1} more calls'))
    for at, how in ends: print(f'ended by {at}: {how}')
    print(f'{len(panics)} panics, {len(ends)} times the process ended, {len(unknown)} functions with values this program cannot make{": " + " ".join(unknown[:12]) if unknown else ""}')
    return 1 if report(unlisted, gone) or panics or ends else 0


if __name__ == '__main__':
    sys.exit(main())
