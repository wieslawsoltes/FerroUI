#!/usr/bin/env python3
"""FerroUI LLVM LTO Size-Optimization Toolchain Wrapper.

Runs `tools/ferroui-llvm-pass` (`ferroui-oop-trim` + `ferroui-merge-similar` +
`globaldce`, with optional 2-stage callee merging and LLVM Machine Outliner)
directly inside a normal `cargo rustc` fat-LTO build and produces a runnable,
linked native executable.

Works with stable Rust (no `-Z llvm-plugins` ABI version lock required):
  1. Invokes `cargo rustc` with `--emit=llvm-ir,link` and sets itself as `-C linker=...`.
  2. At link time, intercepts the fat-LTO `.rcgu.o` object file, transforms the
     sibling whole-program `.ll` module with `opt --load-pass-plugin=...`, compiles
     the transformed bitcode with `llc`, substitutes the `.o`, and invokes the real
     system linker (`cc`).

Usage:
  python3 scripts/ferroui-llvm-trim.py \\
    --plugin /path/to/libferroui_size_pass.dylib \\
    [--two-stage] [--machine-outliner] [--oop-trim=auto|force|off] \\
    [--llvm-bin /opt/homebrew/opt/llvm/bin] \\
    -- <cargo rustc args, e.g. --profile dist -p hello-world --bin hello-world>
"""

import argparse
import glob
import os
import shutil
import subprocess
import sys
import tempfile


def find_tool(name, llvm_bin):
    if llvm_bin:
        cand = os.path.join(llvm_bin, name)
        if os.path.isfile(cand):
            return cand
    for prefix in ("/opt/homebrew/opt/llvm/bin", "/usr/local/opt/llvm/bin", "/usr/bin"):
        cand = os.path.join(prefix, name)
        if os.path.isfile(cand):
            return cand
    found = shutil.which(name)
    if found:
        return found
    sys.exit(f"ferroui-llvm-trim: required LLVM tool '{name}' not found (pass --llvm-bin)")


def run_linker_mode(args):
    args = [a for a in args if not a.startswith("--ferroui-trim-fp=")]
    real_linker = os.environ.get("FERROUI_REAL_LINKER", "cc")
    plugin = os.environ["FERROUI_LLVM_PLUGIN"]
    opt_bin = os.environ["FERROUI_OPT_BIN"]
    llc_bin = os.environ["FERROUI_LLC_BIN"]
    two_stage = os.environ.get("FERROUI_TWO_STAGE", "0") == "1"
    outliner = os.environ.get("FERROUI_MACHINE_OUTLINER", "0") == "1"
    oop_trim = os.environ.get("FERROUI_OOP_TRIM", "auto")
    opt_level = os.environ.get("FERROUI_LLC_OPT", "-O3")

    # Detect the final executable link by locating `-o <deps/bin-hash>` and the fat-LTO `.rcgu.o`.
    out_path = None
    for i, a in enumerate(args):
        if a == "-o" and i + 1 < len(args):
            out_path = args[i + 1]
            break

    ll_path = (out_path + ".ll") if out_path else None
    rcgu_indices = [
        i for i, a in enumerate(args)
        if a.endswith(".rcgu.o") and not a.endswith(".allocator_shim.rcgu.o")
    ]

    # Only intercept when linking the final fat-LTO binary with its sibling `.ll`.
    if not (ll_path and os.path.isfile(ll_path) and len(rcgu_indices) == 1):
        sys.exit(subprocess.call([real_linker] + args))

    rcgu_idx = rcgu_indices[0]
    with tempfile.TemporaryDirectory(prefix="ferroui-llvm-trim-") as tmp:
        bc1 = os.path.join(tmp, "stage1.bc")
        opt_cmd1 = [
            opt_bin,
            f"--load-pass-plugin={plugin}",
            f"-ferroui-oop-trim-markup={oop_trim}",
            f"-ferroui-oop-trim-value-types={oop_trim}",
            "-passes=ferroui-size-pipeline,verify",
            ll_path,
            "-o",
            bc1,
        ]
        subprocess.run(opt_cmd1, check=True)

        final_bc = bc1
        if two_stage:
            bc2 = os.path.join(tmp, "stage2.bc")
            opt_cmd2 = [
                opt_bin,
                f"--load-pass-plugin={plugin}",
                "-ferroui-merge-callees=true",
                "-passes=ferroui-merge-similar,globaldce,verify",
                bc1,
                "-o",
                bc2,
            ]
            subprocess.run(opt_cmd2, check=True)
            final_bc = bc2

        trimmed_o = os.path.join(tmp, "trimmed.o")
        llc_cmd = [llc_bin, "-filetype=obj", "-relocation-model=pic", opt_level]
        if outliner:
            llc_cmd.append("-enable-machine-outliner=always")
        llc_cmd += [final_bc, "-o", trimmed_o]
        subprocess.run(llc_cmd, check=True)

        new_args = list(args)
        new_args[rcgu_idx] = trimmed_o
        sys.exit(subprocess.call([real_linker] + new_args))


def run_driver_mode():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--plugin", required=True, help="Path to libferroui_size_pass.{dylib,so}")
    parser.add_argument("--llvm-bin", default="", help="Directory containing opt and llc")
    parser.add_argument("--two-stage", action="store_true", help="Run 2nd callee-parameterized merge pass")
    parser.add_argument("--machine-outliner", action="store_true", help="Enable LLVM Machine Outliner")
    parser.add_argument("--oop-trim", choices=("auto", "force", "off"), default="auto",
                        help="OOP reflection root trim mode (default: auto)")
    parser.add_argument("--extra-rustc", action="append", default=[], help="Extra rustc args")
    parser.add_argument("cargo_args", nargs=argparse.REMAINDER,
                        help="Arguments passed to `cargo rustc` (after `--`)")
    opts = parser.parse_args()

    cargo_args = opts.cargo_args
    if cargo_args and cargo_args[0] == "--":
        cargo_args = cargo_args[1:]
    if not cargo_args:
        parser.error("Provide `cargo rustc` arguments after `--`")

    plugin = os.path.abspath(opts.plugin)
    if not os.path.isfile(plugin):
        sys.exit(f"Plugin not found: {plugin}")

    opt_bin = find_tool("opt", opts.llvm_bin)
    llc_bin = find_tool("llc", opts.llvm_bin)
    wrapper = os.path.abspath(__file__)

    env = os.environ.copy()
    env["FERROUI_LLVM_TRIM_LINK_MODE"] = "1"
    env["FERROUI_LLVM_PLUGIN"] = plugin
    env["FERROUI_OPT_BIN"] = opt_bin
    env["FERROUI_LLC_BIN"] = llc_bin
    env["FERROUI_TWO_STAGE"] = "1" if opts.two_stage else "0"
    env["FERROUI_MACHINE_OUTLINER"] = "1" if opts.machine_outliner else "0"
    env["FERROUI_OOP_TRIM"] = opts.oop_trim

    fp = f"p={os.path.basename(plugin)}-s={int(opts.two_stage)}-o={int(opts.machine_outliner)}-t={opts.oop_trim}"
    cmd = [
        "cargo", "rustc", *cargo_args, "--",
        "-C", "lto=fat",
        "-C", "codegen-units=1",
        "--emit=llvm-ir,link",
        "-C", f"linker={wrapper}",
        "-C", f"link-arg=--ferroui-trim-fp={fp}",
        *opts.extra_rustc,
    ]
    sys.exit(subprocess.call(cmd, env=env))


if __name__ == "__main__":
    if os.environ.get("FERROUI_LLVM_TRIM_LINK_MODE") == "1":
        run_linker_mode(sys.argv[1:])
    else:
        run_driver_mode()
