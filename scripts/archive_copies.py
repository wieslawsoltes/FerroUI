#!/usr/bin/env python3
"""How often a static library has the same generic function, once per type (docs/binary-size.md, section 4.40).

A body that is compiled for each type of value costs its size times the types. This counts the copies a program keeps
of each function, from the archive (scripts/archive_graph.py), and holds the ones that were made few to that:

    python3 scripts/archive_copies.py <library.a> <roots> [--top 40]
    python3 scripts/archive_copies.py <library.a> <roots> --limits bindings/dotnet/native/copies.json

  <roots>    the functions a program calls: names with commas between them, or @file with a name a line
  --limits   a file with the most copies there may be of a function, by the name this prints: more end with 1,
             and so does a name the library does not have, since a limit nothing is held to says nothing

A name is that of the function without what differs from copy to copy: the type a trait is implemented for is `_`,
and what is between the brackets of other types is left out.
"""
import argparse
import collections
import json
import re
import sys

import archive_graph as graphs

ESCAPES = {"$LT$": "<", "$GT$": ">", "$u20$": " ", "$RF$": "&", "$C$": ",", "$LP$": "(", "$RP$": ")", "$u7b$": "{", "$u7d$": "}", "..": "::"}
ESCAPE = re.compile("|".join(re.escape(one) for one in ESCAPES))
CLOSURE = re.compile(r"\{closure#\d+\}")


def brackets(name):
    """The signs of a name, each with the number of angle brackets it is in; a bracket is outside of itself."""
    depth = 0
    for at, sign in enumerate(name):
        is_end = sign == ">" and depth and name[at - 1] != "-"
        depth -= is_end
        yield sign, depth
        depth += sign == "<"


def without_types(name):
    """The name without what is between angle brackets, which stay."""
    return "".join(sign for sign, depth in brackets(name) if not depth)


def without_arguments(name):
    """A name of the newer form of rustc (`_R…`) without what the older (`_ZN…`) does not have: the arguments of functions (`f::<T>`), but for those of
    `drop_in_place`, and the numbers of closures. A name of the older form stays as it is."""
    out, end = [], None
    for at, (sign, depth) in enumerate(brackets(name)):
        if end is None and sign == "<" and name.endswith("::", 0, at) and not name.startswith("<impl ", at):
            del out[-2:]
            if not name.endswith(("ptr::drop_in_place::", "ptr::drop_glue::"), 0, at):
                end = depth
                continue
        if end is None:
            out.append(sign)
        elif sign == ">" and depth == end:
            end = None
    return CLOSURE.sub("{{closure}}", "".join(out))


def function_of(shown):
    """What is the same in the names of all copies of a function."""
    name = without_arguments(ESCAPE.sub(lambda found: ESCAPES[found.group()], shown).removeprefix("_"))
    if name.startswith("<"):
        depths = [depth for _, depth in brackets(name)]
        end = depths.index(0, 1)
        trait = next((at for at in range(end) if depths[at] == 1 and name.startswith(" as ", at)), None)
        if trait:
            return f"<_ as {without_types(name[trait + 4:end])}>{without_types(name[end + 1:])}"
        # `<a::B<T>>::f` is what the newer form writes for `a::B<T>::f`.
        name = name[1:end] + name[end + 1:]
    return without_types(name)


def copies(graph, roots, cuts):
    """The copies of every function that are kept, and their bytes."""
    kept = [one for one in graphs.reach(graph, roots, cuts) if graph.kind[one] == graphs.CODE]
    count, bytes_ = collections.Counter(), collections.Counter()
    for atom, shown in zip(kept, graphs.plain([graph.names[one] for one in kept])):
        name = function_of(shown)
        count[name] += 1
        bytes_[name] += graph.size[atom]
    return count, bytes_


def over(count, limits):
    """What is wrong with the counts, a line for each."""
    for name, most in sorted(limits.items()):
        if not count[name]:
            yield f"{name}: the library has none; the limit is for another name now, or can go"
        elif count[name] > most:
            yield f"{name}: {count[name]} copies, {most} are the most: a new type has a copy of its own (docs/binary-size.md, section 4.40)"


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("library")
    parser.add_argument("roots")
    parser.add_argument("--top", type=int, default=40)
    parser.add_argument("--limits")
    options = parser.parse_args()
    options.cut = options.cut_edge = None
    graph = graphs.graph_of(options.library)
    count, bytes_ = copies(graph, graphs.roots_of(graph, options.roots), graphs.Cuts(graph, options))
    if not options.limits:
        for name, size in bytes_.most_common(options.top):
            print(f"{size / 1e3:9.1f} kB {count[name]:6d}  {name[:150]}")
        return 0
    with open(options.limits, encoding="utf-8") as file:
        limits = json.load(file)
    wrong = list(over(count, limits))
    print("\n".join(wrong) or f"{len(limits)} functions have as few copies as they may")
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main())
