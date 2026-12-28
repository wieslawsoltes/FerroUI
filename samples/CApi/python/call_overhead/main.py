"""Microbenchmarks of FerroUI C ABI bindings overhead from Python (Issue #2557, Epic #2549)."""
import os
import sys
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "..", "bindings", "python", "full"))

import ferroui  # noqa: E402
from ferroui import Border, FrameEncoder, SignalTable, TextBlock, init, property_id  # noqa: E402

SAMPLES = 9
sink = 0.0


def measure(fn, iters):
    for i in range(iters):
        fn(i)
    res = []
    perf = time.perf_counter_ns
    for _ in range(SAMPLES):
        t0 = perf()
        for i in range(iters):
            fn(i)
        res.append((perf() - t0) / iters)
    res.sort()
    return res[SAMPLES // 2]


def run(name, fn, iters):
    ns = measure(fn, iters)
    print(f"{name:<48} {ns:9.1f} ns/op")


def main():
    global sink
    init()
    text_prop = property_id("Text")
    font_size_prop = property_id("FontSize")
    tb = TextBlock()
    tb.text = "Hello, World!"
    root = Border()

    labels = [f"Item {i}" for i in range(100)]
    texts = ("Hello, World!", "Clicked 1 time")
    enc = FrameEncoder()

    tbl = SignalTable(1024)
    size_sig = tbl.create_f64(12.0)
    size_sig.bind(tb, font_size_prop)
    tbl.apply()

    blocks = [TextBlock() for _ in range(100)]
    sigs = []
    for b in blocks:
        s = tbl.create_f64(12.0)
        s.bind(b, font_size_prop)
        sigs.append(s)
    tbl.apply()

    sp_id = ferroui.TYPES["StackPanel"]
    tb_id = ferroui.TYPES["TextBlock"]

    print(f"call_overhead (Python): the median of {SAMPLES} samples")

    def write_fs(i):
        tb.font_size = 13.0 if (i & 1) else 12.0

    def read_fs(_):
        global sink
        sink = tb.font_size

    def write_text(i):
        tb.text = texts[i & 1]

    def prop_lookup(_):
        global sink
        sink = property_id("FontSize")

    def enc_only(i):
        global sink
        enc.reset()
        enc.open(sp_id, 0)
        for n in range(100):
            enc.open(tb_id, n + 1)
            enc.str(text_prop, texts[i & 1] if n == 0 else labels[n])
            enc.close()
        enc.close()
        sink = len(enc)

    def frame_bytes(i):
        enc.reset()
        enc.open(sp_id, 0)
        for n in range(100):
            enc.open(tb_id, n + 1)
            enc.str(text_prop, texts[i & 1] if n == 0 else labels[n])
            enc.close()
        enc.close()
        enc.commit(root)

    def sig_one(i):
        size_sig.set(13.0 if (i & 1) else 12.0)
        tbl.apply()

    def setters_100(i):
        v = 13.0 if (i & 1) else 12.0
        for b in blocks:
            b.font_size = v

    def sigs_100(i):
        v = 13.0 if (i & 1) else 12.0
        for s in sigs:
            s.set(v)
        tbl.apply()

    def sig_load(_):
        global sink
        sink = size_sig.get()

    run("write FontSize (double)", write_fs, 50000)
    run("read FontSize with a fallback", read_fs, 50000)
    run("write Text (ASCII)", write_text, 50000)
    run('property_id("FontSize")', prop_lookup, 50000)
    run("FrameEncoder: 100 text blocks (encode only)", enc_only, 2000)
    run("frame: 100 text blocks, one changes (bytes)", frame_bytes, 1000)
    FrameEncoder.clear(root)
    run("signal: a store and an apply (FontSize)", sig_one, 50000)
    run("100 setter calls", setters_100, 1000)
    run("signal: 100 stores and one apply", sigs_100, 1000)
    run("signal: a load of a watched value", sig_load, 100000)

    for b in blocks:
        b.release()
    root.release()
    tb.release()


if __name__ == "__main__":
    main()
