#!/usr/bin/env python3
"""Text quality of a backend: capture the text of a build as images, compare two captures pixel by pixel.

    text-quality.py capture <folder> [--frames BIN] [--catalog BIN] [--quality BIN] [--renderer progpu]
    text-quality.py compare <reference> <candidate> [<differences>]

`capture` writes into <folder>:

- `gate-<scene>-<s>x-<n>.pam`: the frame gate's text and paragraph scenes (the `frames` test binary of
  `tests/FerroUI.FrameBenchmarks`, run with `GATE_DUMP`) at scalings 1 and 2, frames 1 and 30;
- `catalog-<theme>/NN-<page>.png` and `-composed.png`: the catalog's text pages (the
  `control-catalog-desktop` binary, a screenshot run) in the light and dark theme, at the scaling of
  the display;
- `quality/`: the images of the text quality example of the ProGPU backend (`progpu_text_quality`).

Each binary is optional; `--renderer` is the `FERROUI_RENDERER` of the runs. `compare` compares every image
of the reference with the image of the same name in the candidate: the pixels that differ, the largest
difference of a channel, and, with a third folder, an image of the differences (differing pixels red over
the dimmed reference). It exits with 1 when an image differs or is missing.

Images are read and written without a library: PNG (8-bit RGB or RGBA, not interlaced) and PAM.
"""

import os
import struct
import subprocess
import sys
import zlib

GATE_SCENES = ("text", "paragraph")
GATE_FRAMES = "1"
CATALOG_PAGES = "TextBlock,RichTextBlock,TextBox,RichEditBox,Label"
THEMES = ("light", "dark")


# --- images ------------------------------------------------------------------------------------------

def read_png(path):
    data = open(path, "rb").read()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError(f"{path}: not a PNG")
    position, chunks, header = 8, [], None
    while position < len(data):
        length, kind = struct.unpack(">I4s", data[position:position + 8])
        body = data[position + 8:position + 8 + length]
        position += 12 + length
        if kind == b"IHDR":
            header = struct.unpack(">IIBBBBB", body)
        elif kind == b"IDAT":
            chunks.append(body)
        elif kind == b"IEND":
            break
    width, height, depth, color, _, _, interlace = header
    if depth != 8 or color not in (2, 6) or interlace != 0:
        raise ValueError(f"{path}: only 8-bit RGB or RGBA PNGs without interlacing are read")
    channels = 4 if color == 6 else 3
    raw = zlib.decompress(b"".join(chunks))
    stride = width * channels
    pixels = bytearray(width * height * 4)
    previous = bytearray(stride)
    offset = 0
    for y in range(height):
        kind = raw[offset]
        line = bytearray(raw[offset + 1:offset + 1 + stride])
        offset += 1 + stride
        if kind == 1:
            for i in range(channels, stride):
                line[i] = (line[i] + line[i - channels]) & 255
        elif kind == 2:
            for i in range(stride):
                line[i] = (line[i] + previous[i]) & 255
        elif kind == 3:
            for i in range(stride):
                left = line[i - channels] if i >= channels else 0
                line[i] = (line[i] + ((left + previous[i]) >> 1)) & 255
        elif kind == 4:
            for i in range(stride):
                a = line[i - channels] if i >= channels else 0
                b = previous[i]
                c = previous[i - channels] if i >= channels else 0
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                predictor = a if pa <= pb and pa <= pc else (b if pb <= pc else c)
                line[i] = (line[i] + predictor) & 255
        previous = line
        row = y * width * 4
        if channels == 4:
            pixels[row:row + width * 4] = line
        else:
            for x in range(width):
                pixels[row + x * 4:row + x * 4 + 3] = line[x * 3:x * 3 + 3]
                pixels[row + x * 4 + 3] = 255
    return width, height, pixels


def read_pam(path):
    data = open(path, "rb").read()
    end = data.index(b"ENDHDR\n") + len(b"ENDHDR\n")
    fields = dict(line.split(" ", 1) for line in data[:end].decode().splitlines()[1:-1])
    width, height, depth = int(fields["WIDTH"]), int(fields["HEIGHT"]), int(fields["DEPTH"])
    if depth != 4:
        raise ValueError(f"{path}: only RGBA maps are read")
    return width, height, bytearray(data[end:end + width * height * 4])


def read_image(path):
    return read_pam(path) if path.endswith(".pam") else read_png(path)


def write_png(path, width, height, pixels):
    rows = b"".join(b"\x00" + bytes(pixels[y * width * 4:(y + 1) * width * 4]) for y in range(height))

    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body) & 0xFFFFFFFF)

    with open(path, "wb") as file:
        file.write(b"\x89PNG\r\n\x1a\n")
        file.write(chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)))
        file.write(chunk(b"IDAT", zlib.compress(rows, 6)))
        file.write(chunk(b"IEND", b""))


# --- compare -----------------------------------------------------------------------------------------

def images(folder):
    for root, _, files in os.walk(folder):
        for name in sorted(files):
            if name.endswith((".png", ".pam")) and not name.startswith("s-"):
                yield os.path.relpath(os.path.join(root, name), folder)


def compare(reference, candidate, differences=None):
    failed = 0
    print(f"{'image':60} {'pixels':>10} {'differ':>10} {'max':>5}")
    for name in sorted(images(reference)):
        other = os.path.join(candidate, name)
        if not os.path.exists(other):
            print(f"{name:60} {'missing':>10}")
            failed += 1
            continue
        width, height, a = read_image(os.path.join(reference, name))
        other_width, other_height, b = read_image(other)
        if (width, height) != (other_width, other_height):
            print(f"{name:60} size {width}x{height} != {other_width}x{other_height}")
            failed += 1
            continue
        differ, largest = 0, 0
        marks = bytearray(a) if differences else None
        for i in (range(0, len(a), 4) if a != b else ()):
            delta = max(abs(a[i] - b[i]), abs(a[i + 1] - b[i + 1]), abs(a[i + 2] - b[i + 2]), abs(a[i + 3] - b[i + 3]))
            if delta:
                differ += 1
                largest = max(largest, delta)
                if marks is not None:
                    marks[i:i + 4] = b"\xff\x00\x00\xff"
            elif marks is not None:
                marks[i:i + 3] = bytes(c // 3 + 170 for c in a[i:i + 3])
                marks[i + 3] = 255
        print(f"{name:60} {width * height:>10} {differ:>10} {largest:>5}")
        if differ:
            failed += 1
            if differences:
                path = os.path.join(differences, os.path.splitext(name)[0] + "-diff.png")
                os.makedirs(os.path.dirname(path), exist_ok=True)
                write_png(path, width, height, marks)
    print("identical" if failed == 0 else f"{failed} image(s) differ or are missing")
    return 1 if failed else 0


# --- capture -----------------------------------------------------------------------------------------

def run(command, environment, log):
    with open(log, "w") as output:
        result = subprocess.run(command, env={**os.environ, **environment}, stdout=output, stderr=subprocess.STDOUT)
    if result.returncode != 0:
        print(f"failed ({result.returncode}): {' '.join(command)}; see {log}")
    return result.returncode == 0


def capture(folder, frames=None, catalog=None, quality=None, renderer="progpu"):
    os.makedirs(folder, exist_ok=True)
    logs = os.path.join(folder, "logs")
    os.makedirs(logs, exist_ok=True)
    base = {"FERROUI_RENDERER": renderer} if renderer else {}
    ok = True
    if frames:
        # The scenes read their fonts relative to the benchmark package.
        package = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "tests", "FerroUI.FrameBenchmarks"))
        for scene in GATE_SCENES:
            for scaling in (1, 2):
                environment = {**base, "GATE_SCALING": str(scaling), "GATE_FRAMES": "5", "GATE_WARMUP": "0",
                               "GATE_DUMP": os.path.join(os.path.abspath(folder), f"gate-{scene}-{scaling}x"),
                               "GATE_DUMP_FRAMES": GATE_FRAMES}
                command = [os.path.abspath(frames), scene, "--exact", "--ignored", "--nocapture", "--test-threads=1"]
                log = os.path.join(logs, f"gate-{scene}-{scaling}x.log")
                with open(log, "w") as output:
                    result = subprocess.run(command, env={**os.environ, **environment}, cwd=package, stdout=output, stderr=subprocess.STDOUT)
                ok = ok and result.returncode == 0
    if catalog:
        for theme in THEMES:
            target = os.path.join(os.path.abspath(folder), f"catalog-{theme}")
            os.makedirs(target, exist_ok=True)
            environment = {**base, "FERROUI_SMOKE_SCREENSHOTS": target, "FERROUI_SMOKE_PAGES": "3000",
                           "FERROUI_SMOKE_SCREENSHOT_PAGES": CATALOG_PAGES, "FERROUI_CATALOG_THEME_VARIANT": theme}
            ok = run([os.path.abspath(catalog)], environment, os.path.join(logs, f"catalog-{theme}.log")) and ok
    if quality:
        target = os.path.join(os.path.abspath(folder), "quality")
        os.makedirs(target, exist_ok=True)
        ok = run([os.path.abspath(quality), target], base, os.path.join(logs, "quality.log")) and ok
    return 0 if ok else 1


def main(arguments):
    if len(arguments) >= 3 and arguments[0] == "compare":
        return compare(arguments[1], arguments[2], arguments[3] if len(arguments) > 3 else None)
    if len(arguments) >= 2 and arguments[0] == "capture":
        options = {"--frames": None, "--catalog": None, "--quality": None, "--renderer": "progpu"}
        rest = arguments[2:]
        while rest:
            if rest[0] not in options or len(rest) < 2:
                print(__doc__)
                return 2
            options[rest[0]] = rest[1]
            rest = rest[2:]
        return capture(arguments[1], options["--frames"], options["--catalog"], options["--quality"], options["--renderer"])
    print(__doc__)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
