#!/usr/bin/env python3
"""Probe LLVM parameterised function merging on Linux with rustc's bundled lld.

The variants call the same 32 functions with the same inputs. Only the LLVM
passes change. The linker uses safe ICF for every variant. Report executable
.text sizes and the number of parameterised bodies in the Rust object.
"""

from pathlib import Path
import subprocess
import tempfile


VARIANTS = {
    "ordinary": [],
    "parameterise": ["-Cpasses=global-merge-func"],
    "parameterise and merge": ["-Cpasses=global-merge-func,mergefunc"],
}


def output(*command):
    return subprocess.check_output(command, text=True).strip()


def write_programs(directory, families=32):
    rust = ['extern "C" {']
    rust += [f"    fn callback_{index}(value: u64, mode: u64) -> u64;" for index in range(families)]
    rust.append("}")
    c = ["#include <stdint.h>", "#include <stdio.h>"]
    for index in range(families):
        rust += [
            "#[no_mangle]",
            f'pub unsafe extern "C" fn body_{index}(data: *const u64, start: u64) -> u64 {{',
            f"    let mut value = callback_{index}(start, 0);",
        ]
        rust += [f"    value = value.rotate_left(7) ^ data.add({offset}).read_volatile();" for offset in range(24)]
        rust += [f"    callback_{index}(value, {index + 1})", "}"]
        c += [
            f"uint64_t callback_{index}(uint64_t value, uint64_t mode) {{ return value + mode + {index}; }}",
            f"uint64_t body_{index}(const uint64_t *data, uint64_t start);",
        ]
    c += ["int main(void) {", "    uint64_t data[24] = {1, 2, 3}, total = 0;"]
    c += [f"    total += body_{index}(data, {index});" for index in range(families)]
    c += ['    printf("%llu\\n", (unsigned long long)total);', "    return 0;", "}"]
    (directory / "probe.rs").write_text("\n".join(rust) + "\n", encoding="utf-8")
    (directory / "main.c").write_text("\n".join(c) + "\n", encoding="utf-8")


def main():
    linker_dir = Path(output("rustc", "--print", "target-libdir")).parent / "bin" / "gcc-ld"
    with tempfile.TemporaryDirectory(prefix="ferroui-global-merge-") as temporary:
        directory = Path(temporary)
        write_programs(directory)
        main_object = directory / "main.o"
        subprocess.run(["cc", "-O2", "-ffunction-sections", "-c", directory / "main.c", "-o", main_object], check=True)
        expected = None
        print(f"{'passes':25} {'text bytes':>12} {'bodies':>8}")
        for index, (variant, flags) in enumerate(VARIANTS.items()):
            rust_object = directory / f"probe-{index}.o"
            executable = directory / f"probe-{index}"
            subprocess.run(
                ["rustc", "--crate-type=lib", "-Copt-level=z", "-Ccodegen-units=1", *flags,
                 directory / "probe.rs", f"--emit=obj={rust_object}"],
                check=True,
            )
            subprocess.run(
                ["cc", f"-B{linker_dir}/", "-fuse-ld=lld", "-Wl,--gc-sections,--icf=safe",
                 main_object, rust_object, "-o", executable],
                check=True,
            )
            observed = output(executable)
            if expected is None:
                expected = observed
            elif observed != expected:
                raise SystemExit(f"{variant}: wanted {expected}, got {observed}")
            sections = (line.split() for line in output("size", "-A", executable).splitlines())
            text = next(int(fields[1]) for fields in sections if fields and fields[0] == ".text")
            bodies = sum(".Tgm" in line for line in output("nm", "--defined-only", rust_object).splitlines())
            print(f"{variant:25} {text:12,} {bodies:8}")
        print(f"Result from all variants: {expected}")


if __name__ == "__main__":
    main()
