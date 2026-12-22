#!/usr/bin/env python3
"""Calls every exported function of the library of FerroUI.Avalonia with what an application can get wrong, and lists what panics.

    check_avalonia_boundary.py LIBRARY [--only TEXT] [--all]

Each function gets null, handles of nothing, of a released object and of objects of other classes, objects of its own class, numbers at the ends of
their ranges and numbers that are none, texts that are none of its values, and a call from another thread; then each property of each class gets
values it does not take, and an element with them is laid out in a window. All of it has to come back: a function answers with a status. A panic is
what the library writes to standard error for one, whether the build unwinds or ends the process with it; a crash is a signal. The signatures are
read from the sources of the C ABI, so a new function is called without a change here.

What a function asks of its caller in its `# Safety` section is kept: a pointer has the room its length says, and a pointer to an object is one of an
object that is alive. The calls run in a child process, which is started again behind the function that ended it.
"""
import argparse, collections, ctypes as c, os, pathlib, re, selectors, signal, subprocess, sys, tempfile, threading, time

ROOT = pathlib.Path(__file__).resolve().parent.parent
SOURCES = ['bindings/avalonia/native/src', 'bindings/skia/native/src', *(f'src/FerroUI.CApi{part}' for part in ('', '.App', '.Base', '.Controls', '.Controls.Extra', '.Frameworks', '.Platform'))]
IDS = ROOT / 'bindings/avalonia/src/FerroUI.Avalonia.Interop/Generated/FerroIds.g.cs'
# What a caller waits in or that ends the process, and what hands the memory of .NET over: none of it returns to a caller like this one.
LEFT = re.compile(r'ferro_app_(run|pump|init|set_wake|frames_from_host|set_clock)|_run_jobs_loop$|_push_frame$|_main_loop$|ferro_free|ferro_slice_release|_managed_callbacks$'
                  r'|_calls$|_transitions$|_markup_host$|_markup_assembly$|_launch|open_file|open_uri|_ring_init$|_wait$')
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


def functions():
    """The exported functions with the names and types of what they take, and the structs that are passed by value."""
    found, structs = {}, {}
    for folder in SOURCES:
        for path in sorted((ROOT / folder).rglob('*.rs')):
            text = re.sub(r'//[^\n]*', '', path.read_text(encoding='utf-8'))
            for name, body in re.findall(r'#\[repr\(C[^)]*\)\][^{;]*?pub struct (\w+)\s*\{(.*?)\n\}', text, re.S):
                structs[name] = [(field.split(':')[0].replace('pub ', '').strip(), field.split(':', 1)[1].strip()) for field in split(re.sub(r'#\[[^\]]*\]', '', body)) if ':' in field]
            for start in re.finditer(r'#\[no_mangle\](?:\s*#\[[^\]]*\])*\s*pub\s+(?:unsafe\s+)?extern "C" fn (\w+)\s*\(', text):
                end, depth = start.end(), 1
                while depth:
                    depth += {'(': 1, ')': -1}.get(text[end], 0)
                    end += 1
                gives = re.match(r'\s*->\s*([^{]+?)\s*(?:where\b[^{]*)?\{', text[end:end + 300])
                parameters = [tuple(piece.strip() for piece in part.split(':', 1)) for part in split(' '.join(text[start.end():end - 1].split()))]
                found.setdefault(start[1], (parameters, gives[1] if gives else ''))
    return found, structs


class Library:
    def __init__(self, path):
        self.functions, self.structs = functions()
        self.library = c.CDLL(str(path))
        self.made = {}
        self.functions = {name: signature for name, signature in self.functions.items() if hasattr(self.library, name) and not LEFT.search(name)}
        self.nothing = c.CFUNCTYPE(c.c_int64)(lambda: 0)
        self.rooms = [c.create_string_buffer(1 << 16) for _ in range(8)]
        ids = IDS.read_text(encoding='utf-8')
        numbers = lambda name: {key: int(value) for key, value in re.findall(r'public const long (\w+) = (-?\d+)L;', ids[ids.index(f'static class {name}'):].split('\n    }')[0])}
        self.types, self.properties = numbers('Types'), numbers('Properties')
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


def child(path, start, only):
    """Runs the calls from number `start` on, and says each before it."""
    os.chdir(tempfile.mkdtemp(prefix='boundary-'))
    library = Library(path)
    # Without a screen, with the renderer that draws nothing, and the simple theme.
    status = library.call('ferro_avalonia_init_backend', [c.c_int32(2), c.c_int32(0), c.c_int32(0), c.c_uint64(0)], c.c_int32)
    if status != 0:
        say(f'none the library does not start: {status}')
        return 2
    calls, number = Calls(library), 0
    jobs = lambda: library.call('ferro_avalonia_run_jobs', [c.c_int32(-5)], c.c_int32) if hasattr(library.library, 'ferro_avalonia_run_jobs') else library.call('ferro_run_jobs', [], c.c_int32)
    # What makes an object comes first: the others are called with what it made.
    names = sorted(library.functions, key=lambda name: (not re.search(r'_new$|_new_|_with_|_from_|_create', name), name))
    for name in names:
        parameters, gives = library.functions[name]
        if only and only not in name: continue
        number += 1
        if number <= start: continue
        kind = library.ctype(gives) if gives else c.c_int64
        if kind is None or any(library.ctype(type_) is None for _, type_ in parameters):
            say(f'{number} {name} unknown')
            continue
        # A canvas or a paint of Skia is a pointer: nothing but null can be wrong in it.
        for which in range(1 if name.startswith('ferro_skia_') else calls.COUNT):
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
    if only: return 0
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


def main():
    parser = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    parser.add_argument('library', type=pathlib.Path)
    parser.add_argument('--only', default='', help='the functions with this in their names, without the properties')
    parser.add_argument('--all', action='store_true', help='each call that panics, not only the first at a place')
    parser.add_argument('--child', type=int, help=argparse.SUPPRESS)
    given = parser.parse_args()
    if given.child is not None: return child(given.library, given.child, given.only)
    panics, ends, start, is_done, unknown = collections.OrderedDict(), [], 0, False, []
    while not is_done:
        process = subprocess.Popen([sys.executable, __file__, str(given.library.resolve()), '--child', str(start), '--only', given.only], stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, start_new_session=True)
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
        ends.append((at, 'it does not return' if is_late else signal.Signals(-code).name if code < 0 else f'exit {code}: {" ".join(last)}'))
        if at == 'the start of the library': raise SystemExit(f'{at}: {ends[-1][1]}')
        start = current
    for (place, text), where in panics.items():
        print(f'panic at {place}: {text}')
        for at in (where if given.all else where[:1]): print(f'    {at}' + ('' if given.all or len(where) == 1 else f' and {len(where) - 1} more calls'))
    for at, how in ends: print(f'ended by {at}: {how}')
    print(f'{len(panics)} panics, {len(ends)} times the process ended, {len(unknown)} functions with values this program cannot make{": " + " ".join(unknown[:12]) if unknown else ""}')
    return 1 if panics or ends else 0


if __name__ == '__main__':
    sys.exit(main())
