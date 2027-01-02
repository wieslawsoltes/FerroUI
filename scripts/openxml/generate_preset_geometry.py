#!/usr/bin/env python3
"""Generates the preset shape geometry of ferroui-drawingml.

Input: the electronic addendum `OfficeOpenXML-DrawingMLGeometries.zip` of ECMA-376 Part 1
(5th edition, December 2016), which Ecma International publishes with the standard at
https://ecma-international.org/publications-and-standards/standards/ecma-376/.
It holds `presetShapeDefinitions.xml` and `presetTextWarpDefinitions.xml`.

    python3 scripts/openxml/generate_preset_geometry.py <addendum directory>
    python3 scripts/openxml/generate_preset_geometry.py --check <addendum directory>

Output, in `src/OpenXml/FerroUI.DrawingML/geometry/`:
  preset_shapes.bin, text_warps.bin   the definitions in the encoding of `definition.rs`
  preset_names.rs                     the sorted names and where each definition starts

The file of the standard holds `upDownArrow` twice and no `upArrow`, which the schema
(`ST_ShapeType`) has. `upArrow` is derived here from `downArrow`, mirrored top to bottom. The text
area of `pie` has its right side and its top the wrong way around there.
"""
import copy
import pathlib
import sys
import xml.etree.ElementTree as ET

A = "{http://schemas.openxmlformats.org/drawingml/2006/main}"
ROOT = pathlib.Path(__file__).resolve().parents[2]
OUT = ROOT / "src/OpenXml/FerroUI.DrawingML/geometry"

# The order is the numbering of `Builtin` in definition.rs (from 1).
BUILTINS = [
    "l", "t", "r", "b", "w", "h", "hc", "vc", "ls", "ss",
    "wd2", "wd3", "wd4", "wd5", "wd6", "wd8", "wd10", "wd12", "wd16", "wd32",
    "hd2", "hd3", "hd4", "hd5", "hd6", "hd8", "hd10", "hd12", "hd16", "hd32",
    "ssd2", "ssd4", "ssd6", "ssd8", "ssd16", "ssd32",
    "cd2", "cd3", "cd4", "cd8", "3cd4", "3cd8", "5cd8", "7cd8",
]
# The order is the numbering of `FormulaOp`.
OPS = ["val", "*/", "+-", "+/", "?:", "abs", "at2", "cat2", "cos", "max", "min", "mod", "pin", "sat2", "sin", "sqrt", "tan"]
ARGS = {"val": 1, "abs": 1, "sqrt": 1, "at2": 2, "cos": 2, "max": 2, "min": 2, "sin": 2, "tan": 2}
# Formulas of the standard's file with one argument too many; the operation does not read it.
EXTRA_ARGUMENT = {"+- xH 0 dxB 0", "+- yH 0 dyB 0", "+- xI 0 dxJ 0", "+- yI 0 dyJ 0"}
FILLS = {None: 1, "norm": 1, "none": 0, "lighten": 2, "lightenLess": 3, "darken": 4, "darkenLess": 5}


def varint(value):
    out = bytearray()
    while True:
        byte = value & 0x7F
        value >>= 7
        out.append(byte | (0x80 if value else 0))
        if not value:
            return bytes(out)


def zigzag(value):
    return varint(value << 1 if value >= 0 else ((-value) << 1) - 1)


def text(value):
    data = value.encode()
    return varint(len(data)) + data


class Encoder:
    def __init__(self):
        self.names = {}
        self.count = 0
        self.out = bytearray()

    def operand(self, value):
        # A guide hides a built-in of the same name; the latest definition before the use counts.
        if value in self.names:
            self.out += varint(1 + len(BUILTINS) + self.names[value])
        elif value in BUILTINS:
            self.out += varint(1 + BUILTINS.index(value))
        else:
            self.out += varint(0) + zigzag(int(value))

    def guides(self, element):
        guides = [] if element is None else element.findall(A + "gd")
        self.out += varint(len(guides))
        for guide in guides:
            op, *args = guide.attrib["fmla"].split()
            expected = ARGS.get(op, 3)
            if len(args) > expected and guide.attrib["fmla"] in EXTRA_ARGUMENT:
                args = args[:expected]
            if len(args) != expected:
                raise SystemExit(f"{guide.attrib}: {op} takes {expected} arguments")
            self.out += text(guide.attrib["name"]) + bytes([OPS.index(op)])
            for arg in args:
                self.operand(arg)
            self.names[guide.attrib["name"]] = self.count
            self.count += 1

    def adjust(self, handle, axis, low, high):
        name = handle.get(axis)
        if name is None:
            self.out += varint(0)
            return
        # A handle names an adjust value: one of the first guides, whose index is kept.
        self.out += varint(1 + self.adjusts[name])
        self.operand(handle.get(low, "0"))
        self.operand(handle.get(high, "0"))

    def shape(self, shape):
        adjusts = shape.find(A + "avLst")
        self.guides(adjusts)
        self.adjusts = dict(self.names)
        self.guides(shape.find(A + "gdLst"))

        handles = shape.find(A + "ahLst")
        handles = [] if handles is None else list(handles)
        self.out += varint(len(handles))
        for handle in handles:
            polar = handle.tag == A + "ahPolar"
            self.out += bytes([1 if polar else 0])
            if polar:
                self.adjust(handle, "gdRefR", "minR", "maxR")
                self.adjust(handle, "gdRefAng", "minAng", "maxAng")
            else:
                self.adjust(handle, "gdRefX", "minX", "maxX")
                self.adjust(handle, "gdRefY", "minY", "maxY")
            position = handle.find(A + "pos")
            self.operand(position.attrib["x"])
            self.operand(position.attrib["y"])

        sites = shape.find(A + "cxnLst")
        sites = [] if sites is None else list(sites)
        self.out += varint(len(sites))
        for site in sites:
            self.operand(site.attrib["ang"])
            position = site.find(A + "pos")
            self.operand(position.attrib["x"])
            self.operand(position.attrib["y"])

        rect = shape.find(A + "rect")
        self.out += bytes([0 if rect is None else 1])
        if rect is not None:
            for side in "ltrb":
                self.operand(rect.attrib[side])

        paths = shape.find(A + "pathLst").findall(A + "path")
        self.out += varint(len(paths))
        for path in paths:
            stroke = path.get("stroke", "true") in ("true", "1")
            extrusion = path.get("extrusionOk", "true") in ("true", "1")
            self.out += bytes([FILLS[path.get("fill")] | (8 if stroke else 0) | (16 if extrusion else 0)])
            self.out += varint(int(path.get("w", "0"))) + varint(int(path.get("h", "0")))
            self.out += varint(len(path))
            for command in path:
                kind = command.tag.removeprefix(A)
                code = ["moveTo", "lnTo", "arcTo", "quadBezTo", "cubicBezTo", "close"].index(kind)
                self.out += bytes([code])
                if kind == "arcTo":
                    for name in ("wR", "hR", "stAng", "swAng"):
                        self.operand(command.attrib[name])
                else:
                    points = command.findall(A + "pt")
                    if len(points) != {"moveTo": 1, "lnTo": 1, "quadBezTo": 2, "cubicBezTo": 3, "close": 0}[kind]:
                        raise SystemExit(f"{shape.tag}: {kind} with {len(points)} points")
                    for point in points:
                        self.operand(point.attrib["x"])
                        self.operand(point.attrib["y"])
        return bytes(self.out)


def up_arrow(down):
    """`upArrow` from `downArrow`: the top and the bottom, and the two y guides, change places."""
    shape = copy.deepcopy(down)
    shape.tag = "upArrow"
    formulas = {
        "y1": "+- t dy1 0",  # the base of the head, measured from the top
        "y2": "+- y1 0 dy2",  # the top of the text, inside the head
    }
    for guide in shape.iter(A + "gd"):
        guide.attrib["fmla"] = formulas.get(guide.attrib["name"], guide.attrib["fmla"])
    swap = {"t": "b", "b": "t"}
    for element in shape.iter():
        if element.tag in (A + "pt", A + "pos"):
            element.attrib["y"] = swap.get(element.attrib["y"], element.attrib["y"])
    rect = shape.find(A + "rect")
    rect.attrib.update({"t": "y2", "b": "b"})
    # The connection sites keep their order: top, left, bottom, right.
    sites = shape.find(A + "cxnLst")
    top, left, bottom, right = list(sites)
    for site, y in ((top, "t"), (bottom, "b")):
        site.find(A + "pos").attrib["y"] = y
    return shape


def definitions(path):
    shapes = {}
    for shape in ET.parse(path).getroot():
        name = shape.tag.removeprefix(A)
        if name in shapes:
            if name != "upDownArrow" or ET.tostring(shape).split() != ET.tostring(shapes[name]).split():
                raise SystemExit(f"unexpected second definition of {name}")
            continue
        shapes[name] = shape
    return shapes


def table(constant, doc, shapes):
    blob = bytearray()
    rows = []
    for name in sorted(shapes):
        rows.append(f'    ("{name}", {len(blob)}),')
        blob += Encoder().shape(shapes[name])
    lines = [f"/// {doc}", f"pub(super) static {constant}: [(&str, u32); {len(rows)}] = [", *rows, "];"]
    return bytes(blob), "\n".join(lines)


def main():
    arguments = sys.argv[1:]
    check = "--check" in arguments
    arguments = [argument for argument in arguments if argument != "--check"]
    if len(arguments) != 1:
        raise SystemExit(__doc__)
    source = pathlib.Path(arguments[0])
    shapes = definitions(source / "presetShapeDefinitions.xml")
    if "upArrow" not in shapes:
        shapes["upArrow"] = up_arrow(shapes["downArrow"])
    area = shapes["pie"].find(A + "rect")
    if area.attrib == {"l": "il", "t": "ir", "r": "it", "b": "ib"}:
        area.attrib.update({"t": "it", "r": "ir"})
    warps = definitions(source / "presetTextWarpDefinitions.xml")
    shape_blob, shape_names = table(
        "PRESET_SHAPES", "The preset shapes (`ST_ShapeType`) by name, with the offset of each definition.", shapes
    )
    warp_blob, warp_names = table(
        "TEXT_WARPS", "The text warps (`ST_TextShapeType`) by name, with the offset of each definition.", warps
    )
    names = (
        "// Generated by scripts/openxml/generate_preset_geometry.py from the DrawingML geometries of ECMA-376\n"
        "// Part 1, 5th edition. Do not edit.\n\n" + shape_names + "\n\n" + warp_names + "\n"
    )
    outputs = {"preset_shapes.bin": shape_blob, "text_warps.bin": warp_blob, "preset_names.rs": names.encode()}
    stale = [name for name, data in outputs.items() if not (OUT / name).exists() or (OUT / name).read_bytes() != data]
    if check:
        if stale:
            raise SystemExit("out of date: " + ", ".join(stale))
        return
    for name, data in outputs.items():
        (OUT / name).write_bytes(data)
        print(f"{name}: {len(data)} bytes")


if __name__ == "__main__":
    main()
