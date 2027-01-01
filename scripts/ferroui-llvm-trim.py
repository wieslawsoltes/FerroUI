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
import platform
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
    vfe_wpd = os.environ.get("FERROUI_VFE_WPD", "0") == "1"
    relative_vtables = os.environ.get("FERROUI_RELATIVE_VTABLES", "0") == "1"
    opt_level = os.environ.get("FERROUI_LLC_OPT", "-O3")
    pgo_hot_threshold = os.environ.get("FERROUI_PGO_HOT_THRESHOLD", "1")
    order_file_cfg = os.environ.get("FERROUI_ORDER_FILE", "")
    order_prefix = os.environ.get("FERROUI_ORDER_PREFIX", "auto")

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
        emitted_order = None
        if order_file_cfg:
            emitted_order = os.path.join(tmp, "startup.order") if order_file_cfg == "auto" else order_file_cfg
            os.makedirs(os.path.dirname(os.path.abspath(emitted_order)), exist_ok=True)

        bc1 = os.path.join(tmp, "stage1.bc")
        opt_cmd1 = [
            opt_bin,
            f"--load-pass-plugin={plugin}",
            f"-ferroui-oop-trim-markup={oop_trim}",
            f"-ferroui-oop-trim-value-types={oop_trim}",
            f"-ferroui-pgo-hot-threshold={pgo_hot_threshold}",
        ]
        if vfe_wpd:
            opt_cmd1.append("-ferroui-enable-vfe-wpd=true")
        if relative_vtables:
            opt_cmd1.append("-ferroui-relative-vtables=true")
        if emitted_order and not two_stage:
            opt_cmd1 += [
                f"-ferroui-emit-order-file={emitted_order}",
                f"-ferroui-order-prefix={order_prefix}",
            ]
        opt_cmd1 += [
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
                f"-ferroui-pgo-hot-threshold={pgo_hot_threshold}",
            ]
            passes2 = "ferroui-merge-similar,globaldce,verify"
            if emitted_order:
                opt_cmd2 += [
                    f"-ferroui-emit-order-file={emitted_order}",
                    f"-ferroui-order-prefix={order_prefix}",
                ]
                passes2 = "ferroui-merge-similar,globaldce,ferroui-emit-order,verify"
            opt_cmd2 += [
                f"-passes={passes2}",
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
        if emitted_order and os.path.isfile(emitted_order) and os.path.getsize(emitted_order) > 0:
            if platform.system() == "Darwin":
                new_args.append(f"-Wl,-order_file,{emitted_order}")
            else:
                new_args.append(f"-Wl,--symbol-ordering-file={emitted_order}")
        sys.exit(subprocess.call([real_linker] + new_args))


def run_driver_mode():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--plugin", required=True, help="Path to libferroui_size_pass.{dylib,so}")
    parser.add_argument("--llvm-bin", default="", help="Directory containing opt and llc")
    parser.add_argument("--two-stage", action="store_true", help="Run 2nd callee-parameterized merge pass")
    parser.add_argument("--machine-outliner", action="store_true", help="Enable LLVM Machine Outliner")
    parser.add_argument("--oop-trim", choices=("auto", "force", "off"), default="auto",
                        help="OOP reflection root trim mode (default: auto)")
    parser.add_argument("--vfe-wpd", action="store_true",
                        help="Enable FerroUI whole-program VFE + monomorphic/noop devirtualization")
    parser.add_argument("--relative-vtables", action="store_true",
                        help="Enable PC-relative 32-bit VTable lowering for eligible local VTables")
    parser.add_argument("--pgo-profile", default="",
                        help="Path to merged .profdata passed to rustc via -C profile-use")
    parser.add_argument("--pgo-hot-threshold", type=int, default=1,
                        help="Skip merging functions with PGO entry count >= threshold (0 disables)")
    parser.add_argument("--order-file", default="",
                        help="Emit exact post-pass hot symbol order file ('auto' or path) and pass to linker")
    parser.add_argument("--order-prefix", default="auto",
                        help="Symbol prefix for --order-file ('auto', '_', or '')")
    parser.add_argument("--cargo", default=os.environ.get("FERROUI_CARGO", "cargo"),
                        help="Cargo executable (e.g. /Volumes/example/fcargo)")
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

    pgo_args = []
    if opts.pgo_profile:
        prof = os.path.abspath(opts.pgo_profile)
        if not os.path.isfile(prof):
            sys.exit(f"PGO profile not found: {prof}")
        pgo_args = ["-C", f"profile-use={prof}"]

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
    env["FERROUI_VFE_WPD"] = "1" if opts.vfe_wpd else "0"
    env["FERROUI_RELATIVE_VTABLES"] = "1" if opts.relative_vtables else "0"
    env["FERROUI_PGO_HOT_THRESHOLD"] = str(opts.pgo_hot_threshold)
    env["FERROUI_ORDER_FILE"] = (
        "auto" if opts.order_file == "auto" else (os.path.abspath(opts.order_file) if opts.order_file else "")
    )
    env["FERROUI_ORDER_PREFIX"] = opts.order_prefix

    fp = (
        f"p={os.path.basename(plugin)}-s={int(opts.two_stage)}-o={int(opts.machine_outliner)}"
        f"-t={opts.oop_trim}-vfe={int(opts.vfe_wpd)}-rvt={int(opts.relative_vtables)}"
        f"-h={opts.pgo_hot_threshold}-ord={int(bool(opts.order_file))}"
    )
    cmd = [
        opts.cargo, "rustc", *cargo_args, "--",
        "-C", "lto=fat",
        "-C", "codegen-units=1",
        "--emit=llvm-ir,link",
        "-C", f"linker={wrapper}",
        "-C", f"link-arg=--ferroui-trim-fp={fp}",
        *pgo_args,
        *opts.extra_rustc,
    ]
    sys.exit(subprocess.call(cmd, env=env))


if __name__ == "__main__":
    if os.environ.get("FERROUI_LLVM_TRIM_LINK_MODE") == "1":
        run_linker_mode(sys.argv[1:])
    else:
        run_driver_mode()
