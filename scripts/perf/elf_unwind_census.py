#!/usr/bin/env python3
"""Attribute ELF .eh_frame records to the code at their starting addresses."""

import argparse
from bisect import bisect_right
from collections import Counter
from dataclasses import dataclass
import os
from pathlib import Path
import re
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from symsize import crate_of, crate_of_v0, decode_legacy


SECTION = re.compile(
    r"^\s*\[\s*(\d+)\]\s+(\.\S+)\s+(\S+)\s+([0-9a-f]+)\s+([0-9a-f]+)"
    r"\s+([0-9a-f]+)\s+[0-9a-f]+\s+(\S*)\s+\d+\s+\d+\s+(\d+)\s*$"
)
RECORD = re.compile(
    r"^([0-9a-f]+) +[0-9a-f]+ +[0-9a-f]+ +(CIE|FDE)(?: .*?pc=([0-9a-f]+)\.\.([0-9a-f]+))?"
)


def command(*args):
    return subprocess.check_output(args, text=True, env={**os.environ, "LC_ALL": "C"})


@dataclass(frozen=True)
class Section:
    index: int
    kind: str
    address: int
    offset: int
    size: int
    flags: str
    alignment: int


def elf_sections(binary):
    sections = {}
    for line in command("readelf", "-W", "-S", binary).splitlines():
        if match := SECTION.match(line):
            index, name, kind, address, offset, length, flags, alignment = match.groups()
            sections[name] = Section(int(index), kind, int(address, 16), int(offset, 16),
                                     int(length, 16), flags, int(alignment))
    return sections


def symbol_ranges(binary):
    symbols = {}
    for line in command("nm", "-nS", "--defined-only", binary).splitlines():
        fields = line.split(maxsplit=3)
        if len(fields) != 4 or fields[2] not in ("t", "T", "w", "W"):
            continue
        start, length, _, symbol = fields
        start, length = int(start, 16), int(length, 16)
        if not length:
            continue
        name = decode_legacy(symbol)
        crate = crate_of(name) if name else crate_of_v0(symbol)
        group = f"Rust ({crate})" if crate else "Other named code"
        # If several aliases share an address, prefer a known Rust owner.
        if start not in symbols or (crate and symbols[start][1] == "Other named code"):
            symbols[start] = (start + length, group)
    return symbols


def attribute_frames(binary, section, symbols):
    starts = sorted(symbols)
    numbers, sizes = Counter(), Counter()
    with binary.open("rb") as elf:
        byte_order = "little" if elf.read(6)[5] == 1 else "big"
        elf.seek(section.offset)
        frame_data = elf.read(section.size)

    in_eh_frame = False
    cies = 0
    for line in command("readelf", "-W", "--debug-dump=frames", binary).splitlines():
        if line.startswith("Contents of"):
            in_eh_frame = line.startswith("Contents of the .eh_frame section:")
        if not in_eh_frame or not (match := RECORD.match(line)):
            continue
        record_offset, kind, start, end = match.groups()
        record_offset = int(record_offset, 16)
        length_field = int.from_bytes(frame_data[record_offset : record_offset + 4], byte_order)
        if length_field == 0xFFFFFFFF:
            record_size = 12 + int.from_bytes(
                frame_data[record_offset + 4 : record_offset + 12], byte_order
            )
        else:
            record_size = 4 + length_field
        if kind == "CIE":
            cies += record_size
            continue
        group = "Unattributed"
        if start is not None:
            start, end = int(start, 16), int(end, 16)
            index = bisect_right(starts, start) - 1
            if index >= 0:
                symbol_end, owner = symbols[starts[index]]
                if end <= symbol_end:
                    group = owner
        numbers[group] += 1
        sizes[group] += record_size

    return numbers, sizes, cies


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path, help="unstripped Linux executable")
    parser.add_argument("--top", type=int, default=14, help="maximum number of Rust crate rows")
    args = parser.parse_args()
    sections = elf_sections(args.binary)
    symbols = symbol_ranges(args.binary)
    if ".eh_frame" not in sections or not symbols:
        parser.error("expected .eh_frame and a function symbol table")
    numbers, sizes, cies = attribute_frames(args.binary, sections[".eh_frame"], symbols)
    if not numbers:
        parser.error("readelf did not report any .eh_frame records")
    for name in (".text", ".rodata", ".data.rel.ro", ".eh_frame_hdr", ".eh_frame", ".gcc_except_table"):
        if name in sections:
            print(f"{name:24} {sections[name].size:12,} bytes")
    print()
    print(f"{'Entry point':28} {'FDEs':>10} {'Bytes':>12}")
    rust = [group for group in sizes if group.startswith("Rust (")]
    print(f"{'All Rust':28} {sum(numbers[group] for group in rust):10,} "
          f"{sum(sizes[group] for group in rust):12,}")
    fixed = ("Other named code", "Unattributed")
    for group in fixed:
        print(f"{group:28} {numbers[group]:10,} {sizes[group]:12,}")
    print(f"{'CIEs':28} {'':10} {cies:12,}")
    leftover = sections[".eh_frame"].size - sum(sizes.values()) - cies
    print(f"{'Remaining section bytes':28} {'':10} {leftover:12,}")
    print()
    for group in sorted(rust, key=sizes.get, reverse=True)[:args.top]:
        print(f"{group:28} {numbers[group]:10,} {sizes[group]:12,}")


if __name__ == "__main__":
    main()
