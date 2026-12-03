#!/usr/bin/env python3
"""Probe LLVM parameterised function merging on Linux with rustc's bundled lld.

The variants call the same 32 functions with the same inputs. Only the LLVM
passes change. The linker uses safe ICF for every variant. Report executable
.text sizes and the number of parameterised bodies in the Rust object.

With --cold-plugin, train an instrumented version with a separate hot function
and apply the plugin at the end of fat LTO. Use the same nightly for both builds.
"""

import argparse
import os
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


def write_programs(directory, instances, profiled):
    rust = ['extern "C" {']
    rust += [f"    fn callback_{index}(value: u64, mode: u64) -> u64;" for index in range(instances)]
    rust.append("}")
    c = ["#include <stdint.h>", "#include <stdio.h>"]
    for index in range(instances):
        if profiled:
            rust.append("#[inline(never)]")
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
    if profiled:
        # A separate native object keeps the call targets distinct during Rust LTO.
        rust += [
            "#[no_mangle]",
            "#[inline(never)]",
            'pub extern "C" fn hot_probe(value: u64) -> u64 { value.rotate_left(23).wrapping_add(1) }',
            "fn main() {",
            "    let mut total = 0u64;",
            "    for input in 0..1_000_000 {",
            "        total = total.wrapping_add(hot_probe(std::hint::black_box(input)));",
            "    }",
            "    let data = [1u64; 24];",
            "    let bodies = [" + ", ".join(f"body_{index}" for index in range(instances)) + "];",
            "    for (index, body) in std::hint::black_box(bodies).into_iter().enumerate() {",
            "        total = total.wrapping_add(unsafe { body(data.as_ptr(), index as u64) });",
            "    }",
            '    println!("{total}");',
            "}",
        ]
    else:
        c += ["int main(void) {", "    uint64_t data[24] = {1, 2, 3}, total = 0;"]
        c += [f"    total += body_{index}(data, {index});" for index in range(instances)]
        c += ['    printf("%llu\\n", (unsigned long long)total);', "    return 0;", "}"]
    (directory / "probe.rs").write_text("\n".join(rust) + "\n", encoding="utf-8")
    (directory / "main.c").write_text("\n".join(c) + "\n", encoding="utf-8")


def measure(executable, symbols):
    sections = (line.split() for line in output("size", "-A", executable).splitlines())
    text = next(int(fields[1]) for fields in sections if fields and fields[0] == ".text")
    bodies = sum(".Tgm" in line for line in output("nm", "--defined-only", symbols).splitlines())
    return text, bodies


def profiled_probe(directory, llvm_bin, native_object, plugin):
    command = [
        "rustc", "--edition=2021", "--crate-name=cold_merge_probe", "-O", "-Clto=fat", "-Cpanic=abort",
        f"-Clink-arg={native_object}", directory / "probe.rs",
    ]
    training = directory / "training"
    raw = directory / "probe.profraw"
    profile = directory / "probe.profdata"
    subprocess.run([*command, f"-Cprofile-generate={directory}", "-o", training], check=True)
    expected = subprocess.check_output(
        [training], env={**os.environ, "LLVM_PROFILE_FILE": str(raw)}, text=True,
    ).strip()
    subprocess.run([llvm_bin / "llvm-profdata", "merge", "-o", profile, raw], check=True)
    plugin_flags = [f"-Zllvm-plugins={plugin}", "-Zverify-llvm-ir"]
    variants = {
        "no profile": plugin_flags,
        "profiled": [f"-Cprofile-use={profile}"],
        "profiled and merged": [f"-Cprofile-use={profile}", *plugin_flags],
    }
    print(f"{'passes':25} {'text bytes':>12} {'bodies':>8}")
    for index, (name, flags) in enumerate(variants.items()):
        executable = directory / f"profiled-{index}"
        subprocess.run([*command, *flags, "-o", executable], check=True)
        if output(executable) != expected:
            raise SystemExit(f"{name}: result differs from the training build")
        text, bodies = measure(executable, executable)
        print(f"{name:25} {text:12,} {bodies:8}")
    print(f"Result from all variants: {expected}")


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--cold-plugin", type=Path, help="fat-LTO plugin to test with an instrumentation profile")
    plugin = parser.parse_args().cold_plugin
    llvm_bin = Path(output("rustc", "--print", "target-libdir")).parent / "bin"
    with tempfile.TemporaryDirectory(prefix="ferroui-global-merge-") as temporary:
        directory = Path(temporary)
        write_programs(directory, 32, profiled=plugin is not None)
        main_object = directory / "main.o"
        subprocess.run(["cc", "-O2", "-ffunction-sections", "-c", directory / "main.c", "-o", main_object], check=True)
        if plugin:
            profiled_probe(directory, llvm_bin, main_object, plugin.resolve(strict=True))
            return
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
                ["cc", f"-B{llvm_bin / 'gcc-ld'}/", "-fuse-ld=lld", "-Wl,--gc-sections,--icf=safe",
                 main_object, rust_object, "-o", executable],
                check=True,
            )
            observed = output(executable)
            if expected is None:
                expected = observed
            elif observed != expected:
                raise SystemExit(f"{variant}: wanted {expected}, got {observed}")
            text, bodies = measure(executable, rust_object)
            print(f"{variant:25} {text:12,} {bodies:8}")
        print(f"Result from all variants: {expected}")


if __name__ == "__main__":
    main()
