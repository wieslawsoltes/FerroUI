#!/usr/bin/env python3
"""Verify Linux backtraces and exception cleanup across compacted frame records."""

from pathlib import Path
import subprocess
import sys
import tempfile


def fixture(depth):
    declarations = [f'extern "C" __attribute__((noipa)) void call_{i}();' for i in range(depth)]
    calls = []
    for i in range(depth - 1):
        guard = "Guard guard; " if i % 43 == 0 else ""
        calls.append(f'void call_{i}() {{ {guard}call_{i + 1}(); }}')
    return "\n".join([
        "#include <cstdio>",
        "#include <cstring>",
        "#include <dlfcn.h>",
        "#include <execinfo.h>",
        "unsigned destroyed;",
        "struct Guard { ~Guard() { ++destroyed; } };",
        *declarations,
        *calls,
        f"void call_{depth - 1}() {{",
        "    Guard guard;",
        f"    void* frames[{depth + 16}];",
        f"    const int count = backtrace(frames, {depth + 16});",
        "    for (int i = 0; i < count; ++i) {",
        "        Dl_info info{};",
        '        if (dladdr(frames[i], &info) && info.dli_sname && std::strncmp(info.dli_sname, "call_", 5) == 0)',
        "            std::puts(info.dli_sname);",
        "    }",
        "    throw 42;",
        "}",
        "int main() {",
        "    try { call_0(); }",
        r'    catch (int value) { std::printf("caught %d after destroying %u guards\n", value, destroyed); }',
        "}",
    ]) + "\n"


def main():
    depth = 1024
    expected = [f"call_{i}" for i in reversed(range(depth))]
    expected.append(f"caught 42 after destroying {(depth - 2) // 43 + 2} guards")
    target_libdir = Path(subprocess.check_output(["rustc", "--print", "target-libdir"], text=True).strip())
    lld = target_libdir.parent / "bin" / "gcc-ld"
    compactor = Path(__file__).with_name("compact_elf_unwind.py")
    with tempfile.TemporaryDirectory(prefix="ferroui-test-unwind-") as temp:
        directory = Path(temp)
        source, before, after = (directory / name for name in ("fixture.cc", "before", "after"))
        source.write_text(fixture(depth))
        subprocess.run(["g++", "-O2", "-fno-optimize-sibling-calls", "-ffunction-sections",
                        "-rdynamic", "-Wl,--gc-sections", f"-B{lld}/", "-fuse-ld=lld",
                        source, "-o", before], check=True)
        for binary in (before, after):
            if binary == after:
                subprocess.run([sys.executable, compactor, before, after], check=True)
            observed = subprocess.check_output([binary], text=True).splitlines()
            if observed != expected:
                raise SystemExit(f"{binary.name}: backtrace or exception cleanup differs")
    print(f"Backtraced {depth:,} calls and ran all C++ exception destructors in both binaries")


if __name__ == "__main__":
    main()
