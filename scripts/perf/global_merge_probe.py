#!/usr/bin/env python3
"""Probe LLVM parameterised function merging on Linux with rustc's bundled lld.

The variants call the same 32 functions with the same inputs. Only the LLVM
passes change. The linker uses safe ICF for every variant. Report executable
.text sizes and the number of parameterised bodies in the Rust object.

With --cold-plugin, train an instrumented version with a separate hot function
and apply the plugin during fat LTO. Use the same nightly for both builds.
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


def write_programs(directory, instances, profiled, operands):
    distinct_calls = operands in ("calls", "cfg")
    callbacks = instances if distinct_calls else 1
    rust = ['extern "C" {']
    rust += [f"    fn callback_{index}(value: u64, mode: u64) -> u64;" for index in range(callbacks)]
    rust.append("}")
    c = ["#include <stdint.h>", "#include <stdio.h>"]
    for index in range(callbacks):
        c.append(
            f"uint64_t callback_{index}(uint64_t value, uint64_t mode) {{ return value + mode + {index}; }}"
        )
    for index in range(instances):
        callback = index if distinct_calls else 0
        mode = index + 1 if distinct_calls else 1
        if profiled:
            rust.append("#[inline(never)]")
        if operands != "cfg":
            rust.append("#[no_mangle]")
        visibility = "" if operands == "cfg" else "pub "
        rust += [
            f'{visibility}unsafe extern "C" fn body_{index}(data: *const u64, start: u64) -> u64 {{',
            f"    let mut value = callback_{callback}(start, 0);",
        ]
        value = f"value.wrapping_add({(index + 3) * 1027})" if operands == "arithmetic" else "value"
        begin = index if operands == "offsets" else 0
        mix = "wrapping_mul(1_000_003)" if operands == "cfg" else "rotate_left(7)"
        rust += [
            f"    value = {value}.{mix} ^ data.add({offset}).read_volatile();"
            for offset in range(begin, begin + 24)
        ]
        if operands == "cfg" and index == 1:
            rust.append("    if value & 8 == 0 { value = callback_1(value, 19); }")
        rust += [f"    callback_{callback}(value, {mode})", "}"]
        c.append(f"uint64_t body_{index}(const uint64_t *data, uint64_t start);")
    data_size = 24 + (instances - 1 if operands == "offsets" else 0)
    if profiled:
        if operands == "offsets":
            data = f"    let data: [u64; {data_size}] = std::array::from_fn(|i| 1 + i as u64 * 3);"
        elif operands == "cfg":
            data = ("    let seed: u64 = std::env::args().nth(1).map(|s| s.parse().unwrap()).unwrap_or(1);\n"
                    "    let data = [seed; 24];")
        else:
            data = "    let data = [1u64; 24];"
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
            data,
            "    let bodies = [" + ", ".join(f"body_{index}" for index in range(instances)) + "];",
            "    for (index, body) in std::hint::black_box(bodies).into_iter().enumerate() {",
            "        total = total.wrapping_add(unsafe { body(data.as_ptr(), index as u64) });",
            "    }",
            '    println!("{total}");',
            "}",
        ]
    else:
        c.append("int main(void) {")
        if operands == "offsets":
            c += [
                f"    uint64_t data[{data_size}], total = 0;",
                f"    for (size_t i = 0; i < {data_size}; ++i) data[i] = 1 + i * 3;",
            ]
        else:
            c.append("    uint64_t data[24] = {1, 2, 3}, total = 0;")
        c += [f"    total += body_{index}(data, {index});" for index in range(instances)]
        c += ['    printf("%llu\\n", (unsigned long long)total);', "    return 0;", "}"]
    (directory / "probe.rs").write_text("\n".join(rust) + "\n", encoding="utf-8")
    (directory / "main.c").write_text("\n".join(c) + "\n", encoding="utf-8")


def measure(executable, symbols):
    sections = (line.split() for line in output("size", "-A", executable).splitlines())
    text = next(int(fields[1]) for fields in sections if fields and fields[0] == ".text")
    bodies = sum(".Tgm" in line or "__fm_merge_" in line
                 for line in output("nm", "--defined-only", symbols).splitlines())
    return text, bodies


def profiled_probe(directory, llvm_bin, native_object, plugin, check_branches):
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
        "profiled with plugin": [f"-Cprofile-use={profile}", *plugin_flags],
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
    if check_branches:
        baseline, optimized = directory / "profiled-1", directory / "profiled-2"
        for seed in range(32):
            if output(baseline, str(seed)) != output(optimized, str(seed)):
                raise SystemExit(f"Branch fixture differs for input {seed}")
        print("32 additional branch inputs matched")


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--cold-plugin", type=Path, help="fat-LTO plugin to test with an instrumentation profile")
    parser.add_argument("--operands", choices=("calls", "arithmetic", "offsets", "cfg"), default="calls",
                        help="difference between generated instances")
    args = parser.parse_args()
    plugin = args.cold_plugin
    if args.operands == "cfg" and plugin is None:
        parser.error("--operands cfg requires --cold-plugin")
    llvm_bin = Path(output("rustc", "--print", "target-libdir")).parent / "bin"
    with tempfile.TemporaryDirectory(prefix="ferroui-global-merge-") as temporary:
        directory = Path(temporary)
        instances = 2 if args.operands == "cfg" else 32
        write_programs(directory, instances, profiled=plugin is not None, operands=args.operands)
        main_object = directory / "main.o"
        subprocess.run(["cc", "-O2", "-ffunction-sections", "-c", directory / "main.c", "-o", main_object], check=True)
        if plugin:
            profiled_probe(directory, llvm_bin, main_object, plugin.resolve(strict=True), args.operands == "cfg")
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
