#!/usr/bin/env python3
"""Writes schema.bin of ferroui-openxml: the content models and attributes of every element, from
data/schemas of the Open XML SDK. The format is described in src/OpenXml/FerroUI.OpenXml/schema.rs.

Usage: generate-schema.py <checkout of dotnet/Open-XML-SDK> <directory of the crate>
"""
import glob
import json
import re
import struct
import sys
import zlib

STRING, ON_OFF, BOOLEAN, INTEGER, DOUBLE, HEX, DATE, BASE64, ENUM, LIST = range(10)
INTEGERS = {
    "SByteValue": (-(2**7), 2**7 - 1),
    "ByteValue": (0, 2**8 - 1),
    "Int16Value": (-(2**15), 2**15 - 1),
    "UInt16Value": (0, 2**16 - 1),
    "Int32Value": (-(2**31), 2**31 - 1),
    "UInt32Value": (0, 2**32 - 1),
    "Int64Value": (-(2**63), 2**63 - 1),
    "UInt64Value": (0, 2**63 - 1),
    "IntegerValue": (-(2**63), 2**63 - 1),
}
KINDS = {
    "OnOffValue": ON_OFF,
    "BooleanValue": BOOLEAN,
    "TrueFalseValue": STRING,
    "TrueFalseBlankValue": STRING,
    "DoubleValue": DOUBLE,
    "SingleValue": DOUBLE,
    "DecimalValue": DOUBLE,
    "HexBinaryValue": HEX,
    "DateTimeValue": DATE,
    "Base64BinaryValue": BASE64,
}


class Strings:
    def __init__(self):
        self.ids, self.list = {}, []

    def id(self, text):
        if text not in self.ids:
            self.ids[text] = len(self.list)
            self.list.append(text)
        return self.ids[text]


def main():
    root, out = sys.argv[1], sys.argv[2]
    prefixes = {row["Namespace"]: row["Prefix"] for row in json.load(open(f"{root}/data/typed/namespaces.json"))}
    types, enums = [], {}
    for path in sorted(glob.glob(f"{root}/data/schemas/*.json")):
        schema = json.load(open(path, encoding="utf-8"))
        names = {t["ClassName"]: t for t in schema.get("Types", [])}
        for t in schema.get("Types", []):
            types.append((t, names))
        for e in schema.get("Enums", []):
            enums[(e["Type"].split(":")[0], e["Name"])] = [f["Value"] for f in e.get("Facets", [])]
    everywhere = {}
    for t, _ in types:
        everywhere.setdefault(t["ClassName"], t)
    strings = Strings()
    concrete = [(t, names) for t, names in types if not t["Name"].endswith("/")]
    type_ids = {t["Name"]: index for index, (t, _) in enumerate(concrete)}
    enum_ids, enum_list = {}, []

    def enum_id(cs_type):
        namespace, name = re.fullmatch(r"EnumValue<(.+)\.(\w+)>", cs_type).groups()
        values = enums.get((prefixes.get(namespace), name))
        if values is None:
            return None
        key = (namespace, name)
        if key not in enum_ids:
            enum_ids[key] = len(enum_list)
            enum_list.append([strings.id(value) for value in values])
        return enum_ids[key]

    def attribute(a):
        kind = a["Type"]
        validators = [v for v in a.get("Validators", [])]
        required = any(
            v["Name"] == "RequiredValidator"
            and not any(x.get("Name") == "IsRequired" and x.get("Value") == "false" for x in v.get("Arguments", []))
            and not v.get("Version")
            for v in validators
        )
        name = a["QName"][1:] if a["QName"].startswith(":") else a["QName"]
        head = struct.pack("<H", strings.id(name))
        flag = 0x80 if required else 0
        if kind.startswith("EnumValue"):
            number = enum_id(kind)
            if number is not None:
                return head + struct.pack("<BH", ENUM | flag, number)
            return head + struct.pack("<B", STRING | flag)
        if kind.startswith("ListValue"):
            return head + struct.pack("<B", LIST | flag)
        if kind in INTEGERS:
            low, high = INTEGERS[kind]
            numbers = [v for v in validators if v["Name"] == "NumberValidator"]
            if len(numbers) == 1 and not any("UnionId" in v for v in validators):
                for x in numbers[0].get("Arguments", []):
                    value = x.get("Value")
                    if x.get("Name") == "MinInclusive":
                        low = max(low, int(value))
                    elif x.get("Name") == "MaxInclusive":
                        high = min(high, int(value))
            return head + struct.pack("<Bqq", INTEGER | flag, low, high)
        return head + struct.pack("<B", KINDS.get(kind, STRING) | flag)

    def bases(t, names):
        chain = [t]
        while True:
            base = chain[-1].get("BaseClass")
            base = names.get(base) or everywhere.get(base)
            if not base or base in chain:
                return chain[::-1]
            chain.append(base)

    def particle(p):
        occurs = p.get("Occurs")
        if occurs:
            # The newest version decides.
            low = occurs[-1].get("Min", 0)
            high = occurs[-1].get("Max", 0)
        else:
            low, high = 1, 1
        high = 0 if high > 255 else high
        if "Name" in p:
            return struct.pack("<BBBH", 0, low, high, strings.id(p["Name"].split("/")[1]))
        kind = {"Sequence": 1, "Group": 1, "Choice": 2, "All": 3, "Any": 4}[p["Kind"]]
        items = [] if kind == 4 else p.get("Items", [])
        return struct.pack("<BBBH", kind, low, high, len(items)) + b"".join(particle(item) for item in items)

    body = []
    for t, names in concrete:
        chain = bases(t, names)
        attributes, seen = [], set()
        for level in reversed(chain):
            for a in level.get("Attributes", []):
                if a["QName"] not in seen:
                    seen.add(a["QName"])
                    attributes.append(attribute(a))
        children = []
        for level in chain:
            for c in level.get("Children", []):
                children.append(struct.pack("<HH", strings.id(c["Name"].split("/")[1]), type_ids.get(c["Name"], 0xFFFF)))
        model = next((level["Particle"] for level in reversed(chain) if "Particle" in level), None)
        code = particle(model) if model else b""
        text = any(level.get("IsLeafText") or level.get("BaseClass") == "OpenXmlLeafTextElement" for level in chain)
        body.append(
            struct.pack("<HBB", strings.id(t["Name"].split("/")[1]), 1 if text else 0, len(attributes))
            + b"".join(attributes)
            + struct.pack("<H", len(children))
            + b"".join(children)
            + struct.pack("<H", len(code))
            + code
        )
    data = struct.pack("<H", len(strings.list))
    for text in strings.list:
        raw = text.encode("utf-8")
        data += struct.pack("<B", len(raw)) + raw
    data += struct.pack("<H", len(enum_list))
    for values in enum_list:
        data += struct.pack("<H", len(values)) + b"".join(struct.pack("<H", v) for v in values)
    data += struct.pack("<H", len(body)) + b"".join(body)
    packed = zlib.compressobj(9, zlib.DEFLATED, -15)
    packed = packed.compress(data) + packed.flush()
    with open(f"{out}/schema.bin", "wb") as file:
        file.write(packed)
    print(f"{len(concrete)} elements, {len(data)} bytes, {len(packed)} compressed", file=sys.stderr)


main()
