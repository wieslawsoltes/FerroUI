#!/usr/bin/env python3
"""Coalesce unwind records in an unstripped x86-64 Linux distribution executable.

The output uses ordinary DWARF unwind tables. It keeps code addresses and
instructions, and is verified before it replaces the specified output file.
Requires GNU readelf for validation.
"""

import argparse
from bisect import bisect_right
from dataclasses import dataclass
from pathlib import Path
import re
import struct
import subprocess
import tempfile

from elf_unwind_census import command, elf_sections


EH_SECTIONS = {".eh_frame", ".eh_frame_hdr"}
PROGRAM_HEADER = struct.Struct("<II6Q")
SECTION_HEADER = struct.Struct("<II4QII2Q")
SYMBOL = struct.Struct("<IBBHQQ")
RECORD = re.compile(
    r"^([0-9a-f]+) +\w+ +\w+ (CIE|FDE)(?: cie=([0-9a-f]+)"
    r" pc=([0-9a-f]+)\.\.([0-9a-f]+))?"
)


@dataclass(frozen=True)
class Cie:
    data: bytes
    has_personality: bool
    personality_field: int | None


@dataclass(frozen=True)
class Frame:
    offset: int
    data: bytes
    cie: int
    start: int
    end: int
    last_pc: int
    program: bytes
    can_merge: bool


def integer(data, offset, fmt="I"):
    return struct.unpack_from("<" + fmt, data, offset)[0]


def signed32(number):
    return struct.pack("<i", number)


def leb128(data, offset):
    value = 0
    for shift in range(0, 64, 7):
        byte = data[offset]
        offset += 1
        value |= (byte & 127) << shift
        if byte < 128:
            return value, offset
    raise ValueError("invalid LEB128 field")


def section_data(data, section):
    return data[section.offset:section.offset + section.size]


def cfi_dump(binary, mode):
    listing = command("readelf", "-W", f"--debug-dump={mode}", binary)
    if "Contents of the .eh_frame section:" not in listing:
        raise ValueError("readelf reported no .eh_frame records")
    frame_section = listing.split("Contents of the .eh_frame section:", 1)[1]
    return frame_section.split("\nContents of", 1)[0]


def read_cie(data):
    version = data[8]
    if integer(data, 4) != 0 or version not in (1, 3):
        raise ValueError("unsupported CIE id or version")
    name_end = data.index(b"\0", 9)
    name = data[9:name_end]
    code_alignment, position = leb128(data, name_end + 1)
    _, position = leb128(data, position)  # Skip the signed data alignment field.
    if version == 1:
        return_register, position = data[position], position + 1
    else:
        return_register, position = leb128(data, position)
    if code_alignment != 1 or return_register != 16:
        raise ValueError("unsupported CIE code alignment or return register")
    length, position = leb128(data, position)
    augmentation = data[position:position + length]
    # PC-relative signed four-byte FDE addresses. The second form also
    # contains an indirect personality and a PC-relative LSDA address.
    if name == b"zR" and augmentation == b"\x1b":
        return Cie(data, False, None)
    if name == b"zPLR" and length == 7 and augmentation[0] == 0x9B and augmentation[5:] == b"\x1b\x1b":
        return Cie(data, True, position + 1)
    raise ValueError(f"unsupported CIE augmentation {name!r} with {augmentation.hex()}")


def read_frames(binary, data, address):
    dump = cfi_dump(binary, "frames")
    if re.search(r"DW_CFA_set_loc|DW_OP_addr|DW_OP_GNU_encoded_addr|Unknown call frame", dump):
        raise ValueError("unwind table contains a location operand or unsupported opcode")
    record_pattern = re.compile(
        r"^([0-9a-f]+) +\w+ +\w+ (CIE|FDE)([^\n]*\n(?:[ \t][^\n]*\n)*)", re.M
    )
    cies, frames = {}, []
    next_offset = 0
    for offset_text, kind, description in record_pattern.findall(dump):
        offset = int(offset_text, 16)
        length = integer(data, offset)
        end_of_record = offset + length + 4
        if offset != next_offset or length in (0, 0xFFFFFFFF) or end_of_record > len(data):
            raise ValueError("unsupported or missing .eh_frame record")
        next_offset = end_of_record
        record = data[offset:end_of_record]
        if kind == "CIE":
            cies[offset] = read_cie(record)
            continue
        cie_offset = offset + 4 - integer(record, 4)
        cie = cies[cie_offset]
        start = address + offset + 8 + integer(record, 8, "i")
        end = start + integer(record, 12, "i")
        length, position = leb128(record, 16)
        if start >= end or (length, position) != (4 if cie.has_personality else 0, 17):
            raise ValueError("unsupported frame range or augmentation")
        positions = re.findall(r"DW_CFA_advance_loc\d?: \d+ to ([0-9a-f]+)", description)
        last_pc = int(positions[-1], 16) if positions else start
        operations = re.findall(r"DW_CFA_(\w+)", description)
        depth = 0
        can_merge = not cie.has_personality and "GNU_args_size" not in operations
        for operation in operations:
            if operation == "remember_state":
                depth += 1
            elif operation == "restore_state":
                depth -= 1
                can_merge &= depth >= 0
        program = record[position + length:] if any(op != "nop" for op in operations) else b""
        frames.append(Frame(offset, record, cie_offset, start, end, last_pc, program,
                            can_merge and depth == 0 and start <= last_pc <= end))
    if not frames or any(data[next_offset:]):
        raise ValueError("expected frame records followed by zero padding")
    return cies, sorted(frames, key=lambda frame: frame.start)


def advance(distance):
    if distance == 0:
        return b""
    if distance < 64:
        return bytes([0x40 + distance])
    if distance < 256:
        return bytes([2, distance])
    if distance < 65536:
        return b"\x03" + struct.pack("<H", distance)
    return b"\x04" + signed32(distance)


def joined_program(group):
    if all(not frame.program for frame in group) and all(a.end == b.start for a, b in zip(group, group[1:])):
        return b""
    program = bytearray()
    for frame, following in zip(group, group[1:]):
        # DW_CFA_remember_state saves the CIE's initial rules. Restore
        # them at the next function's entry, where its FDE used to begin.
        program.extend(b"\x0a" + frame.program + advance(frame.end - frame.last_pc))
        if following.start > frame.end:
            # DW_CFA_undefined for RIP leaves linker INT3 padding without
            # a recoverable caller. No application instructions live here.
            program.extend(b"\x07\x10" + advance(following.start - frame.end))
        program.extend(b"\x0b")
    program.extend(group[-1].program)
    return program


def frame_groups(frames, text, address):
    def contiguous(start, end):
        if start == end:
            return True
        return (0 < end - start <= 15 and address <= start < end <= address + len(text)
                and text[start - address:end - address] == b"\xcc" * (end - start))

    group = []
    for frame in frames:
        if group:
            previous = group[-1]
            compatible = (previous.cie == frame.cie and previous.can_merge and frame.can_merge
                          and len(group) < 8 and contiguous(previous.end, frame.start))
            if not compatible or len(joined_program([*group, frame])) > 128:
                yield group
                group = []
        group.append(frame)
    if group:
        yield group


def verify_index(header, header_address, frame_address, frames):
    if header[:4] != b"\x01\x1b\x03\x3b" or header_address + 4 + integer(header, 4, "i") != frame_address:
        raise ValueError("unsupported .eh_frame_hdr encoding")
    count = integer(header, 8)
    if count != len(frames) or 12 + count * 8 != len(header):
        raise ValueError("frame index length disagrees with the frame records")
    if any(first.end > second.start for first, second in zip(frames, frames[1:])):
        raise ValueError("unwind records have overlapping code ranges")
    for index, frame in enumerate(frames):
        code = header_address + integer(header, 12 + index * 8, "i")
        entry = header_address + integer(header, 16 + index * 8, "i")
        if code != frame.start or entry != frame_address + frame.offset:
            raise ValueError("unwind index entry disagrees with the frame record")


def build_tables(cies, groups, old_address, new_address, index_address):
    records = bytearray()
    index = bytearray(b"\x01\x1b\x03\x3b" + signed32(new_address - index_address - 4))
    index.extend(struct.pack("<I", len(groups)))
    cie_offsets = {}
    for offset, cie in cies.items():
        cie_offsets[offset] = len(records)
        record = bytearray(cie.data)
        if field := cie.personality_field:
            difference = old_address + offset - new_address - len(records)
            struct.pack_into("<i", record, field, integer(record, field, "i") + difference)
        records.extend(record)
    for group in groups:
        first = group[0]
        offset = len(records)
        index.extend(signed32(first.start - index_address) + signed32(new_address + offset - index_address))
        if len(group) == 1:
            record = bytearray(first.data)
            if cies[first.cie].has_personality and (pointer := integer(record, 17, "i")):
                difference = old_address + first.offset - new_address - offset
                struct.pack_into("<i", record, 17, pointer + difference)
        else:
            record = bytearray(17) + joined_program(group)
            record.extend(bytes(-len(record) % 4))
            struct.pack_into("<I", record, 0, len(record) - 4)
            struct.pack_into("<i", record, 12, group[-1].end - first.start)
        struct.pack_into("<I", record, 4, offset + 4 - cie_offsets[first.cie])
        struct.pack_into("<i", record, 8, first.start - new_address - offset - 8)
        records.extend(record)
    records.extend(bytes(4))
    return records, index


def decoded_frames(binary):
    cies, frames = {}, []
    registers = ()
    for line in cfi_dump(binary, "frames-interp").splitlines():
        if match := RECORD.match(line):
            offset, kind, cie, start, end = match.groups()
            registers = ()
            rows = []
            if kind == "CIE":
                cies[offset] = rows
            else:
                first, last = int(start, 16), int(end, 16)
                rows.append((first, cies[cie][-1][1]))
                frames.append((first, last, rows))
        elif line.lstrip().startswith("LOC "):
            registers = line.split()[1:]
        elif registers and re.match(r"^[0-9a-f]{16}\s", line):
            address, *rules = line.split()
            if len(rules) != len(registers):
                raise ValueError("could not read the decoded register rules")
            state = tuple(sorted((reg, rule) for reg, rule in zip(registers, rules) if rule != "u"))
            rows.append((int(address, 16), state))
    return sorted(frames, key=lambda frame: frame[0])


def rules_in(rows, start, end):
    index = bisect_right(rows, start, key=lambda row: row[0]) - 1
    result = [(start, rows[index][1])]
    for address, rules in rows[index + 1:]:
        if address >= end:
            break
        if rules != result[-1][1]:
            result.append((address, rules))
    return result


def verify_rules(before, after, before_count, after_count):
    originals = decoded_frames(before)
    candidates = decoded_frames(after)
    if len(originals) != before_count or len(candidates) != after_count:
        raise ValueError("readelf did not decode every frame record")
    starts = [start for start, _, _ in candidates]
    verified = 0
    for start, end, old_rows in originals:
        index = bisect_right(starts, start) - 1
        frame_start, frame_end, new_rows = candidates[index]
        if not frame_start <= start < end <= frame_end:
            raise ValueError(f"lost original unwind range {start:#x} through {end:#x}")
        old = rules_in(old_rows, start, end)
        if old != rules_in(new_rows, start, end):
            raise ValueError(f"changed an unwind rule at {start:#x} through {end:#x}")
        verified += len(old)
    return verified


def validate_input(binary, data, sections):
    if data[:7] != b"\x7fELF\x02\x01\x01" or integer(data, 18, "H") != 62:
        raise ValueError("expected a little-endian x86-64 ELF file")
    if not EH_SECTIONS.issubset(sections) or not {".text", ".symtab"}.issubset(sections):
        raise ValueError("expected an executable with unwind metadata and a symbol table")
    if any(section.kind in ("REL", "RELA") and "A" not in section.flags for section in sections.values()):
        raise ValueError("link-time relocations are still present")
    frame_section = sections[".eh_frame"]
    for line in command("readelf", "-W", "-s", binary).splitlines():
        fields = line.split(maxsplit=7)
        if len(fields) != 8 or fields[6] != str(frame_section.index) or fields[3] == "SECTION":
            continue
        # GCC's crtendS contains an unreferenced zero-sized terminator label.
        # LLD places it at the start of the merged section.
        if (fields[2:5] == ["0", "OBJECT", "LOCAL"] and fields[7] == "__FRAME_END__"
                and int(fields[1], 16) == frame_section.address):
            continue
        raise ValueError(f"{fields[7]} points directly into .eh_frame")
    unwind = [sections[name] for name in EH_SECTIONS]
    for line in command("readelf", "-W", "-r", binary).splitlines():
        if match := re.match(r"^\s*([0-9a-f]{16})\b", line):
            address = int(match[1], 16)
            if any(section.address <= address < section.address + section.size for section in unwind):
                raise ValueError("a dynamic relocation modifies an unwind record")


def program_headers(data):
    offset, count = integer(data, 32, "Q"), integer(data, 56, "H")
    if integer(data, 54, "H") != PROGRAM_HEADER.size:
        raise ValueError("unsupported program header size")
    return [PROGRAM_HEADER.unpack_from(data, offset + i * PROGRAM_HEADER.size) for i in range(count)]


def verify_layout(original, compacted, old_sections, new_sections):
    if original[:32] != compacted[:32]:
        raise ValueError("ELF identity or entry point changed")
    for name, old in old_sections.items():
        if "A" not in old.flags or name in EH_SECTIONS:
            continue
        new = new_sections[name]
        if (old.address, old.size, old.flags, old.kind) != (new.address, new.size, new.flags, new.kind):
            raise ValueError(f"changed the layout of {name}")
        if old.kind != "NOBITS" and section_data(original, old) != section_data(compacted, new):
            raise ValueError(f"changed the contents of {name}")
    before, after = program_headers(original), program_headers(compacted)
    if len(before) != len(after):
        raise ValueError("program header count changed")
    for old, new in zip(before, after):
        kind, flags, offset, address, physical, file_size, memory_size, alignment = new
        if (kind, flags, address, physical, alignment) != (old[0], old[1], old[3], old[4], old[7]):
            raise ValueError("program header mapping changed")
        if kind == 1 and (offset - address) % alignment:
            raise ValueError("load segment file offset is misaligned")
        index = new_sections[".eh_frame_hdr"]
        if kind == 0x6474E550:
            if address != index.address or offset != index.offset or file_size != index.size or memory_size != index.size:
                raise ValueError("the GNU unwind header segment no longer matches the unwind index")
        elif kind == 1 and flags == 4 and address <= index.address < address + memory_size:
            frame = new_sections[".eh_frame"]
            if not (address <= frame.address <= frame.address + frame.size <= address + memory_size):
                raise ValueError("unwind records are outside the read-only segment")
        elif (file_size, memory_size) != (old[5], old[6]):
            raise ValueError("a segment outside the unwind tables changed size")


def pack_elf(original, sections, frame, index, address, records, index_data):
    headers = program_headers(original)
    segments = [i for i, header in enumerate(headers)
                if header[0:2] == (1, 4) and header[2] <= index.offset < header[2] + header[5]]
    if len(segments) != 1:
        raise ValueError("expected the unwind tables in a single read-only load segment")
    segment = segments[0]
    _, _, file_start, virtual_start, _, file_size, memory_size, _ = headers[segment]
    end = file_start + file_size
    frame_offset = file_start + address - virtual_start
    index_end = index.offset + len(index_data)
    frame_end = frame_offset + len(records)
    if (file_size != memory_size or frame.offset + frame.size > end
            or index.offset + index.size > frame.offset
            or index.address - virtual_start != index.offset - file_start
            or frame.address - virtual_start != frame.offset - file_start
            or not index.offset <= index_end <= frame_offset <= frame_end <= end):
        raise ValueError("unsupported layout of the read-only load segment")

    # Leave all subsequent load addresses unchanged. Their file offsets
    # must still agree with virtual addresses modulo segment alignment.
    alignment = max(header[7] for header in headers if header[0] == 1)
    if not alignment or alignment & (alignment - 1):
        raise ValueError("unsupported load segment alignment")
    saved = (end - frame_end) // alignment * alignment
    if not saved:
        raise ValueError("the compacted tables do not free a load-aligned file range")
    cut = end - saved
    for name, section in sections.items():
        if name in EH_SECTIONS or section.kind == "NOBITS" or not section.size:
            continue
        if section.offset < end and index.offset < section.offset + section.size:
            raise ValueError(f"{name} overlaps the unwind metadata storage")

    def file_offset(offset):
        if cut <= offset < end:
            raise ValueError("a file offset points into the removed range")
        return offset - saved if offset >= end else offset

    output = bytearray(original[:cut])
    output[index.offset:cut] = bytes(cut - index.offset)
    output[index.offset:index_end] = index_data
    output[frame_offset:frame_end] = records
    output.extend(original[end:])

    program_offset = integer(original, 32, "Q")
    section_offset = integer(original, 40, "Q")
    if program_offset + PROGRAM_HEADER.size * len(headers) > index.offset or section_offset < end:
        raise ValueError("ELF header tables overlap the unwind metadata storage")
    if integer(original, 58, "H") != SECTION_HEADER.size:
        raise ValueError("unsupported section header size")
    section_count = integer(original, 60, "H")
    new_section_offset = file_offset(section_offset)
    struct.pack_into("<Q", output, 40, new_section_offset)
    for i, header in enumerate(headers):
        current = list(header)
        if i == segment:
            current[5] -= saved
            current[6] -= saved
        elif current[0] == 0x6474E550:
            if current[2] != index.offset or current[3] != index.address:
                raise ValueError("the GNU unwind header points away from the unwind index")
            current[5] = current[6] = len(index_data)
        else:
            if current[5] and current[2] < end and current[2] + current[5] > index.offset:
                raise ValueError("a second program segment overlaps the unwind tables")
            current[2] = file_offset(current[2])
        PROGRAM_HEADER.pack_into(output, program_offset + i * PROGRAM_HEADER.size, *current)
    for i in range(section_count):
        start = section_offset + i * SECTION_HEADER.size
        current = list(SECTION_HEADER.unpack_from(original, start))
        if i == frame.index:
            current[3:6] = [address, frame_offset, len(records)]
        elif i == index.index:
            current[5] = len(index_data)
        else:
            current[4] = file_offset(current[4])
        SECTION_HEADER.pack_into(output, new_section_offset + i * SECTION_HEADER.size, *current)
    for name in (".symtab", ".dynsym"):
        if name not in sections:
            continue
        table = sections[name]
        for offset in range(table.offset, table.offset + table.size, SYMBOL.size):
            name, info, access, section, value, size = SYMBOL.unpack_from(original, offset)
            if section == frame.index:
                if value != frame.address or size:
                    raise ValueError("an unwind symbol refers to a record rather than the section")
                SYMBOL.pack_into(output, file_offset(offset), name, info, access, section, address, size)
    return output


def compact(binary, output):
    original = binary.read_bytes()
    sections = elf_sections(binary)
    validate_input(binary, original, sections)
    frame, index, text = (sections[name] for name in (".eh_frame", ".eh_frame_hdr", ".text"))
    cies, frames = read_frames(binary, section_data(original, frame), frame.address)
    verify_index(section_data(original, index), index.address, frame.address, frames)
    groups = list(frame_groups(frames, section_data(original, text), text.address))
    alignment = frame.alignment
    if not alignment or alignment & (alignment - 1):
        raise ValueError("unsupported alignment of .eh_frame")
    new_address = (index.address + 12 + len(groups) * 8 + alignment - 1) & -alignment
    if new_address > frame.address or new_address < index.address + 12 + len(groups) * 8:
        raise ValueError("cannot place compacted frames after the unwind index")
    records, index_data = build_tables(cies, groups, frame.address, new_address, index.address)
    with tempfile.TemporaryDirectory(prefix=".ferroui-unwind-", dir=output.parent) as temp:
        candidate = Path(temp) / "output"
        compacted = pack_elf(original, sections, frame, index, new_address, records, index_data)
        candidate.write_bytes(compacted)
        candidate.chmod(binary.stat().st_mode & 0o777)
        new_sections = elf_sections(candidate)
        verify_layout(original, compacted, sections, new_sections)
        new_frame, new_index = (new_sections[name] for name in (".eh_frame", ".eh_frame_hdr"))
        _, compacted_frames = read_frames(candidate, section_data(compacted, new_frame), new_frame.address)
        verify_index(section_data(compacted, new_index), new_index.address, new_frame.address, compacted_frames)
        verified = verify_rules(binary, candidate, len(frames), len(compacted_frames))
        candidate.replace(output)
    print(f"{len(frames):,} to {len(groups):,} frame records and {verified:,} original unwind states verified")
    print(f"{len(original):,} to {len(compacted):,} file bytes")


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("binary", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    if args.binary.resolve() == args.output.resolve():
        parser.error("supply a distinct output file")
    try:
        compact(args.binary, args.output)
    except (ValueError, KeyError, IndexError, OSError, struct.error, subprocess.CalledProcessError) as error:
        parser.exit(1, f"Could not compact unwind records: {error}\n")


if __name__ == "__main__":
    main()
