#!/usr/bin/env python3
"""What a linked library of macOS (arm64) is made of, and what keeps each part in it, from the library and its link map.

    python3 scripts/capi/library_parts.py <library> <map> parts                 bytes by crate and kind
    python3 scripts/capi/library_parts.py <library> <map> families [--top 40]   generic functions by the bytes of all their copies
    python3 scripts/capi/library_parts.py <library> <map> equal                 functions with the same code (what a linker that folds them saves)
    python3 scripts/capi/library_parts.py <library> <map> copied                lines of the source whose code stands in many functions
    python3 scripts/capi/library_parts.py <library> <map> size --cut <regex>... what goes without the names that match
    python3 scripts/capi/library_parts.py <library> <map> keeps [--top 40] [--under <regex>]  the names without which most goes (dominators)
    python3 scripts/capi/library_parts.py <library> <map> why <regex>...        the shortest way from an export to each name
    python3 scripts/capi/library_parts.py <library> <map> idle                  what nothing reaches (methods of Objective-C are found by name)

The link map (`-Wl,-map,<file>`) names every function and constant with its size, also of a library that is stripped and optimized as a
whole. References are read from the library itself: calls, addresses made of two instructions, and the pointers of the constants (chained
fixups, macOS 12 and later). The same questions of a static library, before the link, answers scripts/archive_graph.py.
"""
import argparse
import array
import bisect
import collections
import hashlib
import os
import re
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
import archive_copies  # noqa: E402
import archive_graph  # noqa: E402
import symsize  # noqa: E402

CODE, CONSTANTS, UNWIND, DATA, ZERO = "code", "constants", "unwind tables", "data", "zero-filled"
UNWIND_SECTIONS = {"__gcc_except_tab", "__unwind_info", "__eh_frame"}
CODE_SECTIONS = {"__text", "__stubs", "__objc_stubs", "__stub_helper"}
ZERO_SECTIONS = {"__bss", "__thread_bss", "__common"}
SKIA = re.compile(r"^__?ZNK?\d*(?:St|Sk|Gr|skia|skgpu|skcms|skif|hb_|OT|graph)|Sk[A-Z]|skgpu|skia|sksg|^_hb_|^__?ZNK?2OT|hb_|^_C_Sk|^_C_")


def places(words, address, size):
    """What the instructions of a function refer to outside of it: the number of the instruction, the address, and the bits of the instruction that
    are not the address. A page (adrp) counts until its register is written again; a call writes those a callee may use."""
    pages = {}
    for at, word in enumerate(words):
        top = word >> 24
        if top & 0x7C == 0x14:                                              # b, bl
            step = word & 0x3FFFFFF
            target = address + 4 * (at + (step - 0x4000000 if step & 0x2000000 else step))
            if not address <= target < address + size:
                yield at, target, 0xFC000000
            if top & 0x80:
                for one in [one for one in pages if one < 19]:
                    del pages[one]
            continue
        if top & 0x9F == 0x90:                                              # adrp
            step = (word >> 3 & 0x1FFFFC) | word >> 29 & 3
            pages[word & 31] = ((address + 4 * at) >> 12) + (step - 0x200000 if step & 0x100000 else step) << 12
            yield at, None, 0x9F00001F
            continue
        if top & 0x9F == 0x10:                                              # adr
            step = (word >> 3 & 0x1FFFFC) | word >> 29 & 3
            yield at, address + 4 * at + (step - 0x200000 if step & 0x100000 else step), 0x9F00001F
            pages.pop(word & 31, None)
            continue
        if not pages:
            continue
        base = pages.get(word >> 5 & 31)
        if word & 0xFFFFFC1F == 0xD63F0000:                                 # blr
            for one in [one for one in pages if one < 19]:
                del pages[one]
            continue
        if top == 0x91 and base is not None and not word & 0x400000:        # add
            yield at, base + (word >> 10 & 0xFFF), 0xFFC003FF
        elif top & 0x3B == 0x39 and base is not None:                       # ldr, str with an offset
            scale = 4 if top & 4 and word >> 23 & 1 else top >> 6
            yield at, base + ((word >> 10 & 0xFFF) << scale), 0xFFC003FF
        if top & 0x0A == 0x08:                                              # a load or a store: only a load of a plain register writes one
            if not top & 4 and word >> 22 & 3 and top & 0x38 != 0x28:
                pages.pop(word & 31, None)
            elif not top & 4 and top & 0x3A == 0x28 and word >> 22 & 1:
                pages.pop(word & 31, None)
                pages.pop(word >> 10 & 31, None)
        elif top & 0x1C != 0x14 and top & 0x0E != 0x0E:                     # no branch and nothing of the vector unit
            pages.pop(word & 31, None)


class Library:
    def __init__(self, library, map_path):
        self.data = open(library, "rb").read()
        self.read_commands()
        self.read_map(map_path)

    def read_commands(self):
        data = self.data
        assert struct.unpack_from("<I", data)[0] == 0xFEEDFACF, "a library of one 64-bit processor is needed"
        self.segments, self.sections, at, self.fixups = [], [], 32, None
        self.exports, self.trie = [], None
        for _ in range(struct.unpack_from("<I", data, 16)[0]):
            kind, size = struct.unpack_from("<II", data, at)
            if kind == 0x19:
                name = data[at + 8:at + 24].rstrip(b"\0").decode()
                address, length, offset, held = struct.unpack_from("<QQQQ", data, at + 24)
                self.segments.append((name, address, length, offset, held))
                for one in range(struct.unpack_from("<I", data, at + 64)[0]):
                    here = at + 72 + 80 * one
                    section = data[here:here + 16].rstrip(b"\0").decode()
                    a, s, o = struct.unpack_from("<QQI", data, here + 32)
                    self.sections.append((a, s, o, name, section))
            elif kind == 0x80000034:
                self.fixups = struct.unpack_from("<II", data, at + 8)
            elif kind == 0x80000033:
                self.trie = struct.unpack_from("<II", data, at + 8)
            at += size
        self.sections.sort()

    def read_map(self, path):
        """Every name of the map: address, bytes, name; the places of one address are one."""
        self.at, self.size, self.names = array.array("Q"), array.array("Q"), []
        rows, inside = [], False
        with open(path, "rb") as lines:
            for line in lines:
                if line.startswith(b"# "):
                    inside = line.startswith(b"# Symbols:") or inside and line.startswith(b"# Address")
                    continue
                if inside and line.startswith(b"0x"):
                    head, _, name = line.partition(b"]")
                    a, s = head.split(b"\t")[:2]
                    rows.append((int(a, 16), int(s, 16), name.strip().decode("utf-8", "replace")))
        rows.sort(key=lambda row: (row[0], -row[1]))
        self.aliases = collections.defaultdict(list)
        for a, s, name in rows:
            if not s:
                self.aliases[a].append(name)
            elif self.at and a < self.at[-1] + self.size[-1]:
                self.aliases[self.at[-1]].append(name)
            else:
                self.at.append(a)
                self.size.append(s)
                self.names.append(name)
        starts = [one[0] for one in self.sections]
        self.kind, self.section = [], []
        for a in self.at:
            where = self.sections[max(bisect.bisect_right(starts, a) - 1, 0)]
            self.section.append(where[4])
            self.kind.append(CODE if where[4] in CODE_SECTIONS else UNWIND if where[4] in UNWIND_SECTIONS else ZERO if where[4] in ZERO_SECTIONS
                             else CONSTANTS if where[3] in ("__TEXT", "__DATA_CONST") else DATA)
        self.start, self.end = list(self.at), [a + s for a, s in zip(self.at, self.size)]

    def of(self, address):
        """The number of what is at an address, or -1."""
        one = bisect.bisect_right(self.start, address) - 1
        return one if one >= 0 and address < self.end[one] else -1

    def file(self, address):
        for a, s, o, _, name in self.sections:
            if a <= address < a + s:
                return -1 if name in ZERO_SECTIONS else o + address - a
        return -1

    def pointers(self):
        """The places of the constants and data with an address in them, and the address (chained fixups)."""
        if not self.fixups:
            raise SystemExit("the library has no chained fixups: link it for macOS 12.0 or later")
        data, base = self.data, self.fixups[0]
        starts = base + struct.unpack_from("<I", data, base + 4)[0]
        for one in range(struct.unpack_from("<I", data, starts)[0]):
            offset = struct.unpack_from("<I", data, starts + 4 + 4 * one)[0]
            if not offset:
                continue
            here = starts + offset
            page_size, form, segment = struct.unpack_from("<HHQ", data, here + 4)
            assert form in (2, 6), f"form {form} of pointers is not known"
            _, address, _, begin, _ = self.segments[one]
            for page in range(struct.unpack_from("<H", data, here + 20)[0]):
                first = struct.unpack_from("<H", data, here + 22 + 2 * page)[0]
                if first == 0xFFFF:
                    continue
                at = page * page_size + first
                while True:
                    value = struct.unpack_from("<Q", data, begin + at)[0]
                    if not value >> 63:
                        yield address + at, value & 0xFFFFFFFFF
                    step = (value >> 51 & 0xFFF) * 4
                    if not step:
                        break
                    at += step

    def references(self):
        """For each name the numbers of those it refers to."""
        kept = getattr(self, "to", None)
        if kept is not None:
            return kept
        to = [None] * len(self.at)
        of = self.of
        for number, (address, size, kind) in enumerate(zip(self.at, self.size, self.section)):
            if kind not in CODE_SECTIONS:
                continue
            offset = self.file(address) if number == 0 or self.section[number - 1] != kind else offset + address - before
            before = address
            words = memoryview(self.data)[offset:offset + size - size % 4].cast("I") if offset % 4 == 0 else ()
            found = {target for _, target, _ in places(words, address, size) if target is not None}
            to[number] = found
        for place, target in self.pointers():
            number = of(place)
            if number >= 0:
                if to[number] is None:
                    to[number] = set()
                to[number].add(target)
        numbers = []
        for number, found in enumerate(to):
            numbers.append(sorted({of(one) for one in found} - {-1, number}) if found else ())
        self.to = numbers
        return numbers

    def exported(self):
        """The numbers of the names the library exports, from its table of exports."""
        found, data = [], self.data
        begin, _ = self.trie

        def number(at):
            value = shift = 0
            while True:
                byte = data[at]
                value, at, shift = value | (byte & 127) << shift, at + 1, shift + 7
                if byte < 128:
                    return value, at
        waiting = [(begin, "")]
        while waiting:
            at, name = waiting.pop()
            size, at = number(at)
            if size:
                flags, here = number(at)
                address, _ = number(here)
                if not flags & 8:
                    found.append((name, self.of(address)))
            at += size
            for _ in range(data[at:at + 1][0]):
                at = at + 1 if _ == 0 else at
                stop = data.index(0, at)
                part = data[at:stop].decode()
                child, at = number(stop + 1)
                waiting.append((begin + child, name + part))
        return found

    def roots(self):
        """What the system and .NET reach by themselves: the exports, what runs at the load, the classes of Objective-C and the tables of unwinding."""
        roots = {number for _, number in self.exported()}
        roots |= {n for n, section in enumerate(self.section) if section.startswith("__objc_") and section != "__objc_stubs" or section in ("__init_offsets", "__mod_init_func")}
        for n, section in enumerate(self.section):
            if section == "__init_offsets":
                offset = self.file(self.at[n])
                for one in range(0, self.size[n], 4):
                    roots.add(self.of(self.segments[0][1] + struct.unpack_from("<I", self.data, offset + one)[0]))
        return sorted(roots - {-1})


def is_rust(name):
    return symsize.decode_legacy(name) is not None or name.startswith("__R")


def read_names(names):
    """Asks for the names of the newer form of rustc (`_R…`) at once: for each by itself it would be a program each."""
    archive_graph.plain([name for name in names if name.startswith("__R")])


def shown(name):
    return symsize.decode_legacy(name) or (archive_graph.plain([name])[0] if name.startswith("__R") else name)


def part_of(name):
    """The crate a name belongs to, or the library of C++."""
    if name.startswith("literal string: "):
        return "texts"
    plain = symsize.decode_legacy(name)
    if plain:
        crate = symsize.crate_of(plain)
        # `<F as Trait>`: an implementation for a parameter, of the standard library nearly always.
        return "core" if len(crate) == 1 else crate
    if name.startswith(("__R", "_R")):
        return symsize.crate_of_v0(name) or "?"
    if name.startswith(("_ferro_",)):
        return "exported functions (ferro_*)"
    if name.startswith(("anon", "l_anon", "l___unnamed", "___unnamed", "_anon")) or re.match(r"^_?l?_?(?:switch\.table|str\.|alloc_)", name):
        return "constants without a name"
    if re.search(r"hb_|2OT|HB_", name):
        return "HarfBuzz"
    if SKIA.search(name):
        return "Skia"
    return "other native code"


def tree(library, cuts=()):
    """What the roots reach, in the order of a search in width, with the one each was first reached from."""
    to, kept = library.references(), {}
    cut = [re.compile(one) for one in cuts]
    out = {n for n, name in enumerate(library.names) if any(one.search(name) or one.search(shown(name)) for one in cut)} if cut else set()
    now = [one for one in library.roots() if one not in out]
    for one in now:
        kept[one] = -1
    while now:
        after = []
        for one in now:
            for other in to[one]:
                if other not in kept and other not in out:
                    kept[other] = one
                    after.append(other)
        now = after
    return kept


def dominators(library, kept):
    """For each name the bytes that go with it, by the dominators of the graph (Cooper, Harvey and Kennedy)."""
    to = library.references()
    roots = [one for one, before in kept.items() if before == -1]
    order, seen = [], set(roots)
    stack = [(one, iter(to[one])) for one in ()]
    for root in roots:
        stack.append((root, iter(to[root])))
        while stack:
            one, others = stack[-1]
            for other in others:
                if other in kept and other not in seen:
                    seen.add(other)
                    stack.append((other, iter(to[other])))
                    break
            else:
                order.append(one)
                stack.pop()
    order.append(-1)
    place = {one: at for at, one in enumerate(order)}
    before = collections.defaultdict(list)
    for one in kept:
        for other in to[one]:
            if other in place:
                before[other].append(one)
    for one in roots:
        before[one].append(-1)
    above, changed = {-1: -1}, True
    while changed:
        changed = False
        for one in reversed(order[:-1]):
            new = None
            for other in before[one]:
                if other not in above:
                    continue
                if new is None:
                    new = other
                    continue
                a, b = new, other
                while a != b:
                    while place[a] < place[b]:
                        a = above[a]
                    while place[b] < place[a]:
                        b = above[b]
                new = a
            if above.get(one) != new:
                above[one] = new
                changed = True
    total = collections.Counter()
    for one in order[:-1]:
        total[one] += 0 if library.kind[one] == ZERO else library.size[one]
        total[above[one]] += total[one]
    return total, above


def equal(library):
    """Groups of functions that do the same: equal instructions, and references to equal functions and the same constants. What a function
    refers to is asked in rounds, until no group is parted any more."""
    to = library.references()
    code = [n for n, section in enumerate(library.section) if section == "__text"]
    plain = {}
    for n in code:
        offset, size, address = library.file(library.at[n]), library.size[n], library.at[n]
        words, found = array.array("I", library.data[offset:offset + size - size % 4]), []
        for at, target, kept in list(places(words, address, size)):
            words[at] &= kept
            if target is not None:
                found.append((library.of(target), target))
        plain[n] = (hashlib.blake2b(words.tobytes(), digest_size=12).digest(), found)
    group = {n: key for n, (key, _) in plain.items()}
    count = 0
    while True:
        group = {n: hashlib.blake2b(plain[n][0] + b"".join(group.get(m, b"") + struct.pack("<q", one - library.at[m]) if m in group else struct.pack("<Q", one)
                                                          for m, one in plain[n][1]), digest_size=12).digest() for n in code}
        now = len(set(group.values()))
        if now == count:
            break
        count = now
    groups = collections.defaultdict(list)
    for n in code:
        groups[group[n]].append(n)
    return [some for some in groups.values() if len(some) > 1]


def copied(library):
    """The places of the source with the functions that hold them. Code that can fail names its place (24 bytes: file, line, column), so a
    line that is named by many functions was compiled into each of them."""
    pointers, users = dict(library.pointers()), collections.defaultdict(set)
    for n, others in enumerate(library.references()):
        if library.kind[n] == CODE:
            for one in others:
                if library.size[one] == 24 and library.kind[one] == CONSTANTS:
                    users[one].add(n)
    found = collections.defaultdict(set)
    for one, functions in users.items():
        text, here = pointers.get(library.at[one]), library.file(library.at[one])
        if text is None or library.file(text) < 0:
            continue
        length, line, column = struct.unpack_from("<QII", library.data, here + 8)
        name = library.data[library.file(text):library.file(text) + min(length, 400)]
        if name.endswith(b".rs"):
            # Without the folders of the machine that built it.
            file = re.sub(r"^.*?/(?=(?:src|library|external|bindings)/)|^.*/registry/src/[^/]*/", "", name.decode("utf-8", "replace"))
            found[f"{file}:{line}:{column}"] |= functions
    return found


def table(rows, head):
    print(head)
    for row in rows:
        print("  ".join(f"{one:>12,}" if isinstance(one, int) else str(one) for one in row))


def main():
    given = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    given.add_argument("library")
    given.add_argument("map")
    given.add_argument("question", choices=("parts", "families", "equal", "copied", "size", "keeps", "why", "idle"))
    given.add_argument("names", nargs="*")
    given.add_argument("--top", type=int, default=40)
    given.add_argument("--cut", action="append", default=[])
    given.add_argument("--under")
    given.add_argument("--least", type=int, default=2)
    asked = given.parse_args()
    library = Library(asked.library, asked.map)
    size, kind = library.size, library.kind
    if asked.question != "parts":
        read_names(library.names)

    if asked.question == "parts":
        by = collections.defaultdict(collections.Counter)
        for n, name in enumerate(library.names):
            by[part_of(name)][kind[n]] += size[n]
        whole = lambda one: sum(bytes_ for what, bytes_ in one.items() if what != ZERO)
        rows = sorted(by.items(), key=lambda one: -whole(one[1]))
        table([(whole(one), one[CODE], one[CONSTANTS], one[UNWIND], one[DATA], one[ZERO], name) for name, one in rows[:asked.top]],
              f"{'bytes':>12}  {'code':>12}  {'constants':>12}  {'unwind':>12}  {'data':>12}  {'zero-filled':>12}  part")
        print(f"{sum(whole(one) for one in by.values()):>12,}  named by the map; the file has {len(library.data):,}")
    elif asked.question == "families":
        count, bytes_ = collections.Counter(), collections.Counter()
        for n, name in enumerate(library.names):
            if kind[n] == CODE and is_rust(name):
                family = archive_copies.function_of(shown(name))
                count[family] += 1
                bytes_[family] += size[n]
        rows = [(bytes_[one], count[one], bytes_[one] // count[one], one) for one in sorted(bytes_, key=lambda one: -bytes_[one]) if count[one] >= asked.least]
        table(rows[:asked.top], f"{'bytes':>12}  {'copies':>12}  {'each':>12}  function")
        print(f"{sum(row[0] for row in rows):>12,}  in functions with {asked.least} copies or more")
    elif asked.question == "equal":
        groups = equal(library)
        saved = lambda some: sum(size[n] for n in some) - max(size[n] for n in some)
        by, count = collections.Counter(), collections.Counter()
        for some in groups:
            family = archive_copies.function_of(shown(library.names[some[0]]))
            by[family] += saved(some)
            count[family] += len(some) - 1
        table([(bytes_, count[one], one) for one, bytes_ in by.most_common(asked.top)], f"{'bytes':>12}  {'functions':>12}  the same code as")
        print(f"{sum(by.values()):>12,}  in {sum(count.values()):,} functions that another one could stand for")
    elif asked.question == "copied":
        rows = sorted(copied(library).items(), key=lambda one: -len(one[1]))
        table([(len(functions), place) for place, functions in rows[:asked.top]], f"{'functions':>12}  place")
    elif asked.question == "size":
        before, after = tree(library), tree(library, asked.cut)
        lost = collections.Counter()
        for n in before:
            if n not in after and kind[n] != ZERO:
                lost[kind[n]] += size[n]
        print("  ".join(f"{one} {bytes_:,}" for one, bytes_ in lost.most_common()) + f"  together {sum(lost.values()):,}")
    else:
        kept = tree(library, asked.cut)
        if asked.question == "idle":
            lost = [n for n in range(len(size)) if n not in kept and kind[n] in (CODE, CONSTANTS)]
            print(f"{sum(size[n] for n in lost):>12,}  of code and constants")
            for n in sorted(lost, key=lambda n: -size[n])[:asked.top]:
                print(f"{size[n]:>12,}  {library.section[n]:<16} {shown(library.names[n])[:150]}")
        elif asked.question == "keeps":
            total, above = dominators(library, kept)
            under = re.compile(asked.under) if asked.under else None
            rows = []
            for one, bytes_ in total.most_common():
                if one == -1:
                    continue
                if under:
                    up = one
                    while up != -1 and not under.search(shown(library.names[up])):
                        up = above[up]
                    if up == -1:
                        continue
                rows.append((bytes_, size[one], shown(library.names[one])[:170]))
                if len(rows) == asked.top:
                    break
            table(rows, f"{'keeps':>12}  {'itself':>12}  name")
        elif asked.question == "why":
            wanted = [re.compile(one) for one in asked.names]
            found = 0
            for n, name in enumerate(library.names):
                if any(one.search(shown(name)) for one in wanted):
                    found += 1
                    if found > asked.top:
                        break
                    print(f"{shown(name)[:170]}  ({size[n]:,} bytes)" + ("" if n in kept else "  not reached"))
                    up = kept.get(n, -1)
                    while up != -1:
                        print(f"    <- {shown(library.names[up])[:170]}")
                        up = kept[up]


if __name__ == "__main__":
    main()
