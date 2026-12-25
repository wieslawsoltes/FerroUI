#!/usr/bin/env python3
"""What a program keeps of a static library, and why, before it is linked (macOS, arm64 and x86-64).

The linker keeps the functions and constants (atoms) that can be reached from what a program calls, through the
relocations of the object files. This reads the same graph from the archive, so that one build answers any number of
questions: what a set of functions keeps, what keeps a symbol, and what goes when a reference is cut
(docs/binary-size.md, section 11).

    python3 scripts/archive_graph.py <library.a> size  <roots> [--cut <regex>]... [--cut-edge <from> <to>]...
    python3 scripts/archive_graph.py <library.a> why   <roots> <regex>... [--cut ...]
    python3 scripts/archive_graph.py <library.a> keeps <roots> [--top 40] [--under <regex>] [--cut ...]
    python3 scripts/archive_graph.py <library.a> each  <roots> [--base <roots>] [--cut ...]

  <roots>    the functions a program calls: names with commas between them, or @file with a name a line
  size       the bytes that are kept, by section and by crate
  why        the shortest chain from a root to each symbol that matches
  keeps      the symbols without which most goes: the bytes that every way from the roots leads through them to
             (the dominator tree), the largest first; with --under those below a symbol
  each       what every single root adds to the ones of --base
  --cut      as if nothing referred to the symbols that match
  --cut-edge as if the symbols that match <from> did not refer to those that match <to>

The graph is kept beside the archive (`<library.a>.graph`) and read again while the archive is not newer.
Sizes are those of the object files: the linker folds a few constants more, and pads.
"""
import argparse
import array
import collections
import marshal
import os
import re
import struct
import subprocess
import sys

CODE, CONST, DATA, UNWIND, EH_FRAME, ZERO, OTHER = range(7)
KINDS = ["code", "constants", "data", "exception tables", "eh_frame", "zero-filled", "other"]
VERSION = 4


def members(data):
    """The object files of an archive: name and place."""
    at = 8
    names = b""
    while at + 60 <= len(data):
        header = bytes(data[at:at + 60])
        size = int(header[48:58])
        name, start = header[:16].decode().strip(), at + 60
        body, length = start, size
        if name.startswith("#1/"):
            count = int(name[3:])
            name = bytes(data[start:start + count]).rstrip(b"\0").decode()
            body, length = start + count, size - count
        elif name == "//":
            names = bytes(data[start:start + size])
        elif name.startswith("/") and name[1:].isdigit():
            name = names[int(name[1:]):].split(b"/", 1)[0].decode()
        if not name.startswith(("__.SYMDEF", "/", "lib.rmeta")):
            yield name, body, length
        at = start + size + (size & 1)


def kind_of(segment, section, flags):
    if segment == "__TEXT" and section == "__eh_frame":
        return EH_FRAME
    if section in ("__gcc_except_tab", "__compact_unwind"):
        return UNWIND
    if flags & 0x80000400:
        return CODE
    if flags & 0xFF in (1, 0xC, 0x12):
        return ZERO
    if segment == "__TEXT" or section in ("__const", "__literal16", "__literal8", "__cstring"):
        return CONST
    return DATA if segment == "__DATA" else OTHER


class Graph:
    """Atoms with their sizes, names and references, and the members they are of."""

    def __init__(self):
        self.size, self.kind, self.member = array.array("I"), array.array("B"), array.array("I")
        self.names, self.edges, self.members = [], [], []
        # By name: the atoms others may refer to; the references of each member that another one answers.
        self.defined = {}
        self.weak = {}
        # The atoms of a member that are kept with it whether anything refers to them or not.
        self.kept = []

    def dump(self, path):
        with open(path, "wb") as file:
            marshal.dump((VERSION, self.size.tobytes(), self.kind.tobytes(), self.member.tobytes(), self.names, self.edges, self.members, self.defined, self.kept), file)

    @staticmethod
    def load(path):
        with open(path, "rb") as file:
            version, size, kind, member, *rest = marshal.load(file)
        if version != VERSION:
            return None
        graph = Graph()
        for into, data in ((graph.size, size), (graph.kind, kind), (graph.member, member)):
            into.frombytes(data)
        graph.names, graph.edges, graph.members, graph.defined, graph.kept = rest
        return graph

    def add(self, name, data):
        """Adds the atoms of an object file. A reference is the number of an atom, or a name another file defines."""
        if len(data) < 32 or struct.unpack_from("<I", data)[0] != 0xFEEDFACF:
            return
        number = len(self.members)
        self.members.append(name)
        self.kept.append([])
        commands, = struct.unpack_from("<I", data, 16)
        at, sections, symbols, strings = 32, [], (0, 0), (0, 0)
        for _ in range(commands):
            command, length = struct.unpack_from("<II", data, at)
            if command == 0x19:
                for one in range(struct.unpack_from("<I", data, at + 64)[0]):
                    sectname, segname, address, size, offset, _, reloff, count, flags = struct.unpack_from("<16s16sQQIIIII", data, at + 72 + 80 * one)
                    sections.append((sectname.rstrip(b"\0").decode(), segname.rstrip(b"\0").decode(), address, size, offset, reloff, count, flags))
            elif command == 2:
                symoff, nsyms, stroff, strsize = struct.unpack_from("<IIII", data, at + 8)
                symbols, strings = (symoff, nsyms), (stroff, strsize)
            at += length
        table = bytes(data[strings[0]:strings[0] + strings[1]])
        first, count = symbols
        listed = list(struct.iter_unpack("<IBBHQ", data[first:first + 16 * count]))

        def text(strx):
            return table[strx:table.index(b"\0", strx)].decode("utf-8", "replace")

        # The atoms of each section begin at its symbols.
        starts = [{} for _ in sections]
        for index, (strx, type_, section, desc, value) in enumerate(listed):
            if type_ & 0xE0 or type_ & 0xE != 0xE:
                continue
            if desc & 0x200 and value not in starts[section - 1]:
                continue
            starts[section - 1].setdefault(value, []).append(index)
        targets = [None] * len(listed)
        ranges = []
        for place, (section, segment, address, size, offset, _, _, flags) in enumerate(sections):
            kind = kind_of(segment, section, flags)
            if segment == "__DWARF" or kind == OTHER or section in ("__compact_unwind", "__eh_frame"):
                ranges.append(([], [], kind))
                continue
            begins = sorted(starts[place])
            if size and (not begins or begins[0] != address):
                begins.insert(0, address)
            atoms = []
            for one, begin in enumerate(begins):
                end = begins[one + 1] if one + 1 < len(begins) else address + size
                atom = len(self.size)
                atoms.append(atom)
                indexes = starts[place].get(begin, ())
                # The name of an atom is one others know, else a local one.
                best = min(indexes, key=lambda i: (text(listed[i][0]).startswith(("ltmp", "l_", "L")), not listed[i][1] & 1), default=None)
                self.size.append(end - begin)
                self.kind.append(kind)
                self.member.append(number)
                self.names.append(text(listed[best][0]) if best is not None else f"{section} of {name}")
                self.edges.append([])
                keep = bool(flags & 0x10000000) or flags & 0xFF in (9, 10, 0x15)
                for index in indexes:
                    strx, type_, _, desc, _ = listed[index]
                    targets[index] = atom
                    keep |= bool(desc & 0x20)
                    if type_ & 1:
                        known = text(strx)
                        old = self.defined.get(known)
                        # The first definition stays, unless it is a weak one and this is not.
                        if old is None or self.weak.get(known) and not desc & 0x80:
                            self.defined[known] = atom
                            self.weak[known] = bool(desc & 0x80)
                        elif self.names[old] == known:
                            targets[index] = known
                if keep:
                    self.kept[number].append(atom)
            ranges.append((begins, atoms, kind))
        for index, (strx, type_, section, desc, value) in enumerate(listed):
            if targets[index] is None and not type_ & 0xE0:
                if type_ & 0xE == 0:
                    targets[index] = text(strx)
                elif type_ & 0xE == 0xE:
                    targets[index] = atom_at(ranges, section - 1, value)
        for place, (section, segment, address, size, offset, reloff, count, flags) in enumerate(sections):
            if segment == "__DWARF" or not count:
                continue
            relocations = struct.iter_unpack("<iI", data[reloff:reloff + 8 * count])
            unwind = section == "__compact_unwind"
            if section == "__eh_frame":
                self.frames(data, sections, place, ranges, targets, relocations)
                continue
            begins, atoms, _ = ranges[place]
            if unwind:
                entries = {}
                for where, info in relocations:
                    target = targets[info & 0xFFFFFF] if info >> 27 & 1 else None
                    if target is None:
                        length = 8
                        value, = struct.unpack_from("<Q", data, offset + where)
                        target = holder(sections, ranges, value)
                    entries.setdefault(where // 32, {})[where % 32] = target
                for entry in entries.values():
                    if isinstance(entry.get(0), int):
                        self.edges[entry[0]].extend(target for at_, target in entry.items() if at_ and target is not None)
                continue
            if not atoms:
                continue
            import bisect
            for where, info in relocations:
                if info >> 28 == 10:
                    continue
                if info >> 27 & 1:
                    target = targets[info & 0xFFFFFF]
                else:
                    size_ = 1 << (info >> 25 & 3)
                    value = int.from_bytes(data[offset + where:offset + where + size_], "little")
                    target = holder(sections, ranges, value) if size_ == 8 else None
                if target is not None:
                    self.edges[atoms[bisect.bisect_right(begins, address + where) - 1]].append(target)

    def frames(self, data, sections, place, ranges, targets, relocations):
        """The unwinding of a function lies in `__eh_frame`, whose size counts with the function."""
        section, _, address, size, offset, *_ = sections[place]
        by_place = {}
        for where, info in relocations:
            if info >> 27 & 1 and info >> 28 != 1:
                by_place[where] = targets[info & 0xFFFFFF]
        at = 0
        while at + 8 <= size:
            length, pointer = struct.unpack_from("<II", data, offset + at)
            if not length:
                break
            if pointer:
                function = by_place.get(at + 8)
                if function is None:
                    value, = struct.unpack_from("<q", data, offset + at + 8)
                    function = holder(sections, ranges, address + at + 8 + value)
                if isinstance(function, int):
                    self.names.append(self.names[function])
                    self.size.append(length + 4)
                    self.kind.append(EH_FRAME)
                    self.member.append(len(self.members) - 1)
                    self.edges.append([])
                    self.edges[function].append(len(self.size) - 1)
            at += length + 4

    def finish(self):
        """Names become numbers where a member of the archive defines them."""
        for one, edges in enumerate(self.edges):
            if edges:
                self.edges[one] = sorted({number for number in (edge if isinstance(edge, int) else self.defined.get(edge) for edge in edges) if number is not None and number != one})


def atom_at(ranges, section, value):
    import bisect
    begins, atoms, _ = ranges[section]
    return atoms[bisect.bisect_right(begins, value) - 1] if atoms and value >= begins[0] else None


def holder(sections, ranges, value):
    for place, one in enumerate(sections):
        if one[2] <= value < one[2] + one[3]:
            return atom_at(ranges, place, value)
    return None


def graph_of(path):
    kept = path + ".graph"
    if os.path.exists(kept) and os.path.getmtime(kept) >= max(os.path.getmtime(path), os.path.getmtime(__file__)):
        if graph := Graph.load(kept):
            return graph
    with open(path, "rb") as file:
        data = memoryview(file.read())
    graph = Graph()
    for name, start, length in members(data):
        graph.add(name, data[start:start + length])
    graph.finish()
    graph.dump(kept)
    return graph


class Cuts:
    """The references that are not followed."""

    def __init__(self, graph, options):
        self.gone = set()
        for pattern in options.cut or ():
            self.gone |= set(matching(graph, pattern))
        self.edges = [(set(matching(graph, a)), set(matching(graph, b))) for a, b in options.cut_edge or ()]

    def of(self, graph, atom):
        edges = graph.edges[atom]
        if self.gone:
            edges = [one for one in edges if one not in self.gone]
        for sources, ends in self.edges:
            if atom in sources:
                edges = [one for one in edges if one not in ends]
        return edges


_plain = {}


def plain(names):
    """The names as they are in the source, without hashes. rustc writes them in one of two forms: `_ZN…`, and since 1.99 `_R…`, which c++filt reads
    without the underscore that Mach-O puts in front."""
    new = [one for one in dict.fromkeys(names) if one not in _plain]
    if new:
        text = subprocess.run(["c++filt"], input="\n".join(one[1:] if one.startswith("__R") else one for one in new), capture_output=True, text=True).stdout.split("\n")
        for name, shown in zip(new, text):
            _plain[name] = re.sub(r"::h[0-9a-f]{16}$|\[[0-9a-f]{12,16}\]", "", shown)
    return [_plain[one] for one in names]


def matching(graph, pattern):
    shown = plain(graph.names)
    expression = re.compile(pattern)
    return [index for index, name in enumerate(shown) if expression.search(name) or graph.names[index] == "_" + pattern]


def roots_of(graph, text):
    names = open(text[1:]).read().split() if text.startswith("@") else text.split(",")
    found, missing = [], []
    for name in names:
        atom = graph.defined.get("_" + name)
        (found if atom is not None else missing).append(atom if atom is not None else name)
    if missing:
        print(f"not in the library: {len(missing)}: {', '.join(missing[:12])}", file=sys.stderr)
    return found


def reach(graph, roots, cuts):
    """The atoms that are kept, each with the one that led to it (-1 for a root)."""
    came, order = {}, collections.deque()
    loaded = set()

    def take(atom, source):
        if atom not in came:
            came[atom] = source
            order.append(atom)

    for root in roots:
        take(root, -1)
    while order:
        atom = order.popleft()
        member = graph.member[atom]
        if member not in loaded:
            loaded.add(member)
            for one in graph.kept[member]:
                if one not in cuts.gone:
                    take(one, -1)
        for one in cuts.of(graph, atom):
            take(one, atom)
    return came


CRATE = re.compile(r"^[<&*(\s]*(?:mut |dyn |const )*([A-Za-z_][A-Za-z0-9_]*)::")


def crate_of(shown, member):
    if found := CRATE.match(shown):
        crate = found.group(1)
        if member.endswith(".rcgu.o") or "." in member and "-" in member:
            return crate
        return "native: " + crate if crate in ("skgpu", "skia", "SkSL", "std", "icu") else "native"
    if member.endswith(".rcgu.o"):
        return re.split(r"[-.]", member)[0]
    return "native"


def size(graph, roots, cuts):
    came = reach(graph, roots, cuts)
    by_kind, by_crate = collections.Counter(), collections.Counter()
    listed = list(came)
    for atom, shown in zip(listed, plain([graph.names[one] for one in listed])):
        by_kind[graph.kind[atom]] += graph.size[atom]
        if graph.kind[atom] != ZERO:
            by_crate[crate_of(shown, graph.members[graph.member[atom]])] += graph.size[atom]
    total = sum(bytes_ for kind, bytes_ in by_kind.items() if kind != ZERO)
    print(f"{total / 1e6:8.2f} MB in {len(came)} atoms of {len({graph.member[one] for one in came})} files")
    for kind, bytes_ in sorted(by_kind.items()):
        print(f"  {bytes_ / 1e6:8.2f}  {KINDS[kind]}")
    print("by crate:")
    for crate, bytes_ in by_crate.most_common(45):
        print(f"  {bytes_ / 1e6:8.2f}  {crate}")


def why(graph, roots, cuts, patterns):
    came = reach(graph, roots, cuts)
    for pattern in patterns:
        found = [one for one in matching(graph, pattern) if one in came and graph.kind[one] != EH_FRAME]
        print(f"{pattern}: {len(found)} kept")
        for atom in found[:6]:
            chain = [atom]
            while came[chain[-1]] >= 0:
                chain.append(came[chain[-1]])
            for depth, name in enumerate(plain([graph.names[one] for one in reversed(chain)])):
                print("  " + "  " * depth + name[:200])


def dominators(graph, roots, cuts):
    """The immediate dominator of every atom that is kept, and the atoms in reverse postorder; -1 is the program."""
    came = reach(graph, roots, cuts)
    starts = [one for one, source in came.items() if source == -1]
    order, seen = [], set()
    for start in starts:
        if start in seen:
            continue
        seen.add(start)
        stack = [(start, iter(cuts.of(graph, start)))]
        while stack:
            atom, edges = stack[-1]
            for one in edges:
                if one not in seen:
                    seen.add(one)
                    stack.append((one, iter(cuts.of(graph, one))))
                    break
            else:
                order.append(atom)
                stack.pop()
    order.reverse()
    place = {atom: index + 1 for index, atom in enumerate(order)}
    before = [[] for _ in range(len(order) + 1)]
    for atom in order:
        here = place[atom]
        for one in cuts.of(graph, atom):
            before[place[one]].append(here)
    for start in starts:
        before[place[start]].append(0)
    idom = [None] * (len(order) + 1)
    idom[0] = 0
    changed = True
    while changed:
        changed = False
        for index in range(1, len(order) + 1):
            new = None
            for one in before[index]:
                if idom[one] is None:
                    continue
                if new is None:
                    new = one
                    continue
                a = one
                while a != new:
                    while a > new:
                        a = idom[a]
                    while new > a:
                        new = idom[new]
            if idom[index] != new:
                idom[index] = new
                changed = True
    return order, idom


def keeps(graph, roots, cuts, top, under):
    order, idom = dominators(graph, roots, cuts)
    total = [0] * (len(order) + 1)
    children = [[] for _ in total]
    for index in range(len(order), 0, -1):
        atom = order[index - 1]
        total[index] += graph.size[atom] if graph.kind[atom] != ZERO else 0
        total[idom[index]] += total[index]
        children[idom[index]].append(index)
    begin = [0]
    if under:
        found = set(matching(graph, under))
        begin = [index for index in range(1, len(order) + 1) if order[index - 1] in found]
        begin.sort(key=lambda index: -total[index])
        begin = begin[:1]
    listed, queue = [], list(begin)
    while queue:
        one = queue.pop()
        for child in children[one]:
            if total[child] >= 20_000:
                listed.append(child)
                queue.append(child)
    listed.sort(key=lambda index: -total[index])
    listed = listed[:top]
    shown = plain([graph.names[order[index - 1]] for index in listed])
    above = plain([graph.names[order[idom[index] - 1]] if idom[index] else "the program" for index in listed])
    for index, name, parent in zip(listed, shown, above):
        print(f"{total[index] / 1e3:9.1f} kB  {name[:150]}\n{'':14}  below {parent[:130]}")


def each(graph, roots, cuts, base):
    start = set(reach(graph, base, cuts))
    rows = []
    for root in roots:
        came = reach(graph, [*base, root], cuts)
        rows.append((sum(graph.size[one] for one in came if one not in start and graph.kind[one] != ZERO), graph.names[root][1:]))
    for bytes_, name in sorted(rows, reverse=True):
        print(f"{bytes_ / 1e3:9.1f} kB  {name}")


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("library")
    parser.add_argument("question", choices=["size", "why", "keeps", "each"])
    parser.add_argument("roots")
    parser.add_argument("patterns", nargs="*")
    parser.add_argument("--cut", action="append")
    parser.add_argument("--cut-edge", action="append", nargs=2)
    parser.add_argument("--base", default="")
    parser.add_argument("--under")
    parser.add_argument("--top", type=int, default=40)
    options = parser.parse_args()
    sys.setrecursionlimit(10_000)
    graph = graph_of(options.library)
    cuts, roots = Cuts(graph, options), roots_of(graph, options.roots)
    if options.question == "size":
        size(graph, roots, cuts)
    elif options.question == "why":
        why(graph, roots, cuts, options.patterns)
    elif options.question == "keeps":
        keeps(graph, roots, cuts, options.top, options.under)
    else:
        each(graph, roots, cuts, roots_of(graph, options.base) if options.base else [])
    return 0


if __name__ == "__main__":
    sys.exit(main())
