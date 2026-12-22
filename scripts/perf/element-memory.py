#!/usr/bin/env python3
"""Who holds the bytes of an element: names the calls `src/FerroUI.CApi/benches/memory.rs` wrote and adds them up.

    MEMORY_OUT=census.txt cargo bench -p ferroui-capi --no-default-features --features theme-units --bench memory
    python3 scripts/perf/element-memory.py census.txt

Prints a table for each class at a step (`--step`, "at rest"): the bytes and the blocks one element holds, by what holds
them (`GROUPS`), and the largest owners, each the innermost call that is not of the allocator or a collection.
`--steps` prints all classes by step instead, `--case` takes the classes whose names contain a text, `--owners` says how
many owners, `--made` counts the blocks that were asked for and given back too, `--path` prints the calls that led to the
owners whose names contain a text, `--against` compares with an earlier census.

The names come from `atos`, so it runs on macOS, with the program that wrote the census where it was. They are kept beside
the census (`<census>.names`), which can be read later without the program.
"""

import argparse
import importlib.util
import json
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("heap_sites", os.path.join(HERE, "heap-sites.py"))
sites_of = importlib.util.module_from_spec(spec)
spec.loader.exec_module(sites_of)

PLUMBING = sites_of.PLUMBING + ("memory::heap", "<memory::heap", "__rustc", "ferroui_base::utilities::option_cell", "__rdl", "core::ops", "alloc_")

# What holds a block, by the first of these that a call of its path answers to, from the innermost out: the calls are
# looked at one after the other, and each is held against all of the groups in this order.
GROUPS = [
    ("the C ABI", r"ferroui_capi::"),
    ("text layouts", r"text_formatting::|text_layout|TextLayout|glyph_run|GlyphRun|text_shap|harfbuzz|TextRun|FormattedText"),
    ("server", r"composition::server|composition::transport|ServerCompos|ServerDraw"),
    ("drawing records", r"composition::drawing|render_data|RenderData|DrawList|scene_graph|DrawingContext"),
    ("visual of the compositor", r"rendering::composition|compositing_renderer"),
    ("bindings", r"base::data::|binding_expression|template_binding|TemplateBinding|BindingExpression|assigned_binding"),
    ("styles", r"base::styling::|style_part|StyleInstance|style_instance|ControlTheme"),
    ("resources", r"controls::resource|ResourceDictionary|dynamic_resource|DynamicResource|shared_lookups|resource_entry"),
    ("classes", r"controls::classes|Classes::|classes::"),
    ("values", r"property_store::|ValueStore|EffectiveValue|PropertyPayloadArena|compact_store|hot_value"),
    ("handlers", r"HandlerList|handler_list|add_handler|interactivity::|Event<|property_changed_for|PropertyChangedListeners|::model::event|subscribe"),
    ("lists of children", r"FerroList|ferro_list|visual_children|logical_children|controls::Controls|inheritance_children|add_inheritance_child"),
    ("layout", r"base::layout::|layout_manager|LayoutQueue|virtualizing|realized"),
    ("the object", r"type_system::instantiate|::construct\b"),
    ("input", r"base::input::|GestureRecognizer|KeyBinding"),
    ("animations", r"base::animation::|transition"),
]
GROUPS = [(name, re.compile(pattern)) for name, pattern in GROUPS]


class Census:
    def __init__(self, path):
        self.steps = {}
        image = current = None
        with open(path, errors="replace") as text:
            for line in text:
                if line.startswith("site "):
                    words = line.split()
                    current.append((int(words[1]), int(words[2]), int(words[3]), int(words[4]), words[5:]))
                elif line.startswith("step "):
                    count, case, step = line[5:].rstrip("\n").split("\t")
                    current = self.steps.setdefault((case, step), [])
                    self.count = int(count)
                elif line.startswith("image "):
                    words = line.split()
                    image = (" ".join(words[1:-1]), words[-1])
                elif line.startswith("lost "):
                    print(f"{case}, {step}: {line.split()[1]} blocks were not kept", file=sys.stderr)
        kept = path + ".names"
        if os.path.exists(kept) and os.path.getmtime(kept) >= os.path.getmtime(path):
            with open(kept) as names:
                self.names = json.load(names)
        else:
            addresses = {frame for sites in self.steps.values() for site in sites for frame in site[4]}
            self.names = sites_of.names(image, addresses, True)
            with open(kept, "w") as names:
                json.dump(self.names, names)
        self.paths = {}

    def path(self, frames):
        key = tuple(frames)
        if key not in self.paths:
            path = [name for frame in frames for name in self.names[frame].split(" < ")]
            at = next((i for i, name in enumerate(path) if not sites_of.is_plumbing(name, PLUMBING)), len(path) - 1)
            self.paths[key] = path[at:]
        return self.paths[key]

    def owners(self, case, step):
        """The bytes, the kept bytes, the blocks and the blocks asked for, of one element, by the path of calls."""
        found = {}
        for size, kept, blocks, made, frames in self.steps.get((case, step), []):
            entry = found.setdefault(tuple(self.path(frames)), [0, 0, 0, 0])
            for at, value in enumerate((size, kept, blocks, made)):
                entry[at] += value / self.count
        return found

    def cases(self):
        return list(dict.fromkeys(case for case, _ in self.steps))


def group_of(path):
    for name in path:
        for group, pattern in GROUPS:
            if pattern.search(name):
                return group
    return "other"


def total(owners, key):
    sums = {}
    for path, values in owners.items():
        entry = sums.setdefault(key(path), [0, 0, 0, 0])
        for at, value in enumerate(values):
            entry[at] += value
    return sums


def line(values, name):
    size, kept, blocks, made = values
    return f"{size:9.0f} {kept:9.0f} {blocks:8.2f} {made:8.2f}  {name}"


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("census")
    parser.add_argument("--step", default="at rest")
    parser.add_argument("--steps", action="store_true")
    parser.add_argument("--case", default="")
    parser.add_argument("--owners", type=int, default=10)
    parser.add_argument("--made", action="store_true", help="order by the blocks asked for")
    parser.add_argument("--path", help="the calls that led to the owners whose names contain this")
    parser.add_argument("--depth", type=int, default=9, help="the calls of a path to print")
    parser.add_argument("--against", help="an earlier census to compare with")
    arguments = parser.parse_args()

    census = Census(arguments.census)
    cases = [case for case in census.cases() if arguments.case in case]
    order = (lambda item: -item[1][3]) if arguments.made else (lambda item: -item[1][0])
    head = "    bytes      kept   blocks     made"

    if arguments.steps:
        for case in cases:
            print(f"\n{case}\n{head}")
            for known, step in census.steps:
                if known == case:
                    print(line(total(census.owners(case, step), lambda _: 0).get(0, [0] * 4), step))
        return

    before = Census(arguments.against) if arguments.against else None
    for case in cases:
        owners = census.owners(case, arguments.step)
        if not owners:
            continue
        print(f"\n== {case}, {arguments.step}\n{head}")
        print(line(total(owners, lambda _: 0)[0], "all"))
        if before:
            print(line(total(before.owners(case, arguments.step), lambda _: 0).get(0, [0] * 4), "all, before"))
            old = total(before.owners(case, arguments.step), group_of)
            for name, values in sorted(total(owners, group_of).items(), key=order):
                was = old.pop(name, [0] * 4)
                print(line(values, name) + f"   (before {was[0]:.0f} bytes, {was[2]:.2f} blocks)")
            for name, was in old.items():
                print(line([0] * 4, name) + f"   (before {was[0]:.0f} bytes, {was[2]:.2f} blocks)")
            continue
        if arguments.path:
            for path, values in sorted(owners.items(), key=order):
                if arguments.path in " ".join(path[:3]):
                    print(line(values, path[0]))
                    for name in path[1:arguments.depth]:
                        print(" " * 42 + name)
            continue
        for name, values in sorted(total(owners, group_of).items(), key=order):
            print(line(values, name))
        print("  -- the largest owners")
        for name, values in sorted(total(owners, lambda path: path[0]).items(), key=order)[:arguments.owners]:
            print(line(values, name))


if __name__ == "__main__":
    main()
