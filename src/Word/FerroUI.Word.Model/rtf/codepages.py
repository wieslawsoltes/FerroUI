#!/usr/bin/env python3
"""Writes codepages.bin, the tables rtf/codepage.rs reads, from the codecs of Python.

First come the single-byte code pages of SINGLE in this order: for each the UTF-16 units of the
bytes 0x80 to 0xFF. Then come the double-byte ones of DOUBLE: for each the units of all pairs with
a first byte from 0x81 to 0xFE and a second one from 0x40 to 0xFE. All numbers are little-endian;
what a code page does not have is 0xFFFD.
"""

import pathlib
import struct

SINGLE = [
    "cp437", "cp737", "cp775", "cp850", "cp852", "cp855", "cp857", "cp858", "cp860", "cp861",
    "cp862", "cp863", "cp864", "cp865", "cp866", "cp869", "cp874", "cp1250", "cp1251", "cp1252",
    "cp1253", "cp1254", "cp1255", "cp1256", "cp1257", "cp1258", "mac_roman", "mac_greek",
    "mac_cyrillic", "mac_latin2", "mac_turkish", "koi8_r", "koi8_u",
    "cp720", "iso8859_6", "iso8859_2", "iso8859_3", "iso8859_4", "iso8859_5", "iso8859_7",
    "iso8859_8", "iso8859_10", "iso8859_13", "iso8859_14", "iso8859_15", "iso8859_16",
]
DOUBLE = ["cp932", "gbk", "cp949", "cp950"]


def unit(data, codec):
    try:
        text = data.decode(codec)
    except UnicodeDecodeError:
        # The Windows code pages show the controls Python leaves out.
        is_control = len(data) == 1 and data[0] < 0xA0 and codec.startswith("cp125")
        return data[0] if is_control else 0xFFFD
    return ord(text) if len(text) == 1 and ord(text) < 0x10000 else 0xFFFD


units = [unit(bytes([byte]), codec) for codec in SINGLE for byte in range(0x80, 0x100)]
units += [
    unit(bytes([first, second]), codec)
    for codec in DOUBLE
    for first in range(0x81, 0xFF)
    for second in range(0x40, 0xFF)
]
path = pathlib.Path(__file__).with_name("codepages.bin")
path.write_bytes(struct.pack(f"<{len(units)}H", *units))
