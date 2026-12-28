#!/usr/bin/env python3
"""The exports of the library of FerroUI.DotNet: python3 scripts/test_dotnet_linker.py

For each system whose standard library is installed, rustc links a small library with `dotnet_linker.py`, so the lists of exports and the
response files are those rustc writes. A script stands in for the linker of the system and keeps the list it is given.
"""

import json
import os
import re
import subprocess
import sys
import tempfile
import unittest

from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import dotnet_linker as linker  # noqa: E402

LIBRARY = """
#[no_mangle] pub extern "C" fn ferro_avalonia_api_table() -> i32 { 1 }
#[no_mangle] pub extern "C" fn ferro_nobody_calls_this() -> i32 { 2 }
#[no_mangle] pub static ferro_nobody_reads_this: i32 = 3;
#[no_mangle] pub extern "C" fn other_function() -> i32 { 4 }
"""
STAND_IN = """#!{python}
import sys
sys.path.insert(0, {here!r})
import dotnet_linker as linker
given = list(linker.arguments(sys.argv[1:]))
open({kept!r}, "w").write("".join(open(path).read() for path in linker.lists(sys.argv[1:])))
if not list(linker.lists(sys.argv[1:])):
    print("no list in:", [one[:200] for one in given if "symbols" in one or "script" in one or "DEF" in one or one.startswith("-Wl")], file=sys.stderr)
    sys.exit(1)
out = given[given.index("-o") + 1] if "-o" in given else next(a[5:] for a in given if a.upper().startswith("/OUT:"))
open(out, "w").close()
"""
TARGETS = ("aarch64-apple-darwin", "x86_64-unknown-linux-gnu", "aarch64-linux-android", "x86_64-pc-windows-msvc", "aarch64-pc-windows-msvc")


def installed(target):
    root = subprocess.run(["rustc", "--print", "sysroot"], check=True, capture_output=True, text=True).stdout.strip()
    return (Path(root) / "lib" / "rustlib" / target / "lib").is_dir()


class Exports(unittest.TestCase):
    def test_a_name_in_a_text_is_an_import(self):
        self.assertEqual(linker.NAME.findall('EntryPoint = "ferro_a" // ferro_b'), ["ferro_a"])

    def test_the_tests_can_check_a_shipped_library(self):
        self.assertLess({"ferro_avalonia_api_table", "ferro_avalonia_alive"}, linker.called())

    def test_the_lists_of_each_system(self):
        names = {"ferro_a"}
        self.assertEqual(linker.narrowed("_ferro_a\n_ferro_b\n_other\n", names), "_ferro_a\n_other\n")
        self.assertEqual(linker.narrowed("{\n  global:\n    ferro_a;\n    ferro_b;\n  local:\n    *;\n};\n", names),
                         "{\n  global:\n    ferro_a;\n  local:\n    *;\n};\n")
        self.assertEqual(linker.narrowed("LIBRARY\nEXPORTS\n  ferro_a\n  ferro_b\n  ferro_c DATA\n", names), "LIBRARY\nEXPORTS\n  ferro_a\n")

    def test_the_forms_of_an_argument(self):
        for given in (["-Wl,-exported_symbols_list,/a/list"], ["-Wl,-exported_symbols_list", "-Wl,/a/list"],
                      ["-Xlinker", "-exported_symbols_list", "-Xlinker", "/a/list"], ["-o", "x", "-Wl,--version-script=/a/list", "y"],
                      ["-Wl,--version-script", "-Wl,/a/list"], ["/DEF:/a/list", "/OUT:x"]):
            with self.subTest(given=given):
                self.assertEqual(list(linker.lists(given)), ["/a/list"])
        self.assertEqual(list(linker.lists(["/DEF:C:\\a\\lib.def"])), ["C:\\a\\lib.def"])

    def test_the_version_of_macos(self):
        for one in ("-mmacosx-version-min=11.0.0", "-mmacos-version-min=11.0", "arm64-apple-macosx11.0.0", "--target=arm64-apple-macosx11.0.0"):
            with self.subTest(one=one):
                self.assertEqual(linker.for_macos([one])[0].replace("13.3", ""), one.replace("11.0.0", "").replace("11.0", ""))
        others = ["-lobjc", "-arch", "arm64", "arm64-apple-ios15.0", "/usr/lib/macosx11.0", "/DEF:lib.def", "--target=aarch64-linux-android24"]
        self.assertEqual(linker.for_macos(others), others)
        with tempfile.TemporaryDirectory() as folder:
            file = Path(folder) / "linker-arguments"
            file.write_text("-lobjc\n-mmacosx-version-min=11.0.0\n-o\n", encoding="utf-8")
            self.assertEqual(linker.for_macos([f"@{file}"]), [f"@{file}"])
            self.assertEqual(file.read_text(encoding="utf-8"), "-lobjc\n-mmacosx-version-min=13.3\n-o\n")
        frameworks = (linker.ROOT / "bindings" / "native-platforms.json").read_text(encoding="utf-8")
        # The framework of a package says for which SDK an application is built, and cannot promise a newer system than the library is for.
        named = {tuple(map(int, one.split("."))) for one in re.findall(r"-macos([0-9.]+)", frameworks)}
        self.assertTrue(named and max(named) <= tuple(map(int, linker.MACOS.split("."))))
        json.loads(frameworks)

    def test_a_library_of_macos_has_nothing_that_is_never_read(self):
        version, library = "-mmacosx-version-min=11.0.0", "/t/libferroui_avalonia.dylib"
        self.assertEqual(linker.without_idle_parts([version, "-o", library]), ["-Wl,-dead_strip_dylibs", "-Wl,-no_function_starts", "-Wl,-O2"])
        for given in ([version, "-o", "build_script_build"], ["-o", "libferroui_avalonia.so"], ["/OUT:C:\\t\\ferroui_avalonia.dll"]):
            self.assertEqual(linker.without_idle_parts(given), [])

    @unittest.skipUnless(sys.platform == "darwin", "the linker of macOS")
    def test_a_library_of_macos(self):
        with tempfile.TemporaryDirectory() as folder:
            place = Path(folder)
            (place / "l.rs").write_text(LIBRARY + "#[no_mangle] pub static OTHER_TABLE: [fn() -> String; 2] = [String::new, String::new];"
                                       "fn twin_one(a: u64) -> u64 { a.wrapping_mul(3) ^ 5 } fn twin_two(a: u64) -> u64 { a.wrapping_mul(3) ^ 5 }"
                                       "#[no_mangle] pub extern \"C\" fn ferro_avalonia_bound(a: u64) -> u64 { twin_one(twin_two(a)) }", encoding="utf-8")
            subprocess.run(["rustc", "--crate-type", "cdylib", "-C", f"linker={HERE / 'dotnet_linker.py'}", "-o", "libferroui_avalonia.dylib", "l.rs"], cwd=place, check=True, capture_output=True)
            (place / "libferroui_avalonia.dylib").rename(place / "l.dylib")
            commands = subprocess.run(["otool", "-l", "l.dylib"], cwd=place, check=True, capture_output=True, text=True).stdout
            exports = subprocess.run(["nm", "-gU", "l.dylib"], cwd=place, check=True, capture_output=True, text=True).stdout
            names = subprocess.run(["nm", "l.dylib"], cwd=place, check=True, capture_output=True, text=True).stdout
        self.assertRegex(commands, rf"minos {linker.MACOS}\b")
        self.assertIn("LC_DYLD_CHAINED_FIXUPS", commands)
        self.assertNotIn("LC_FUNCTION_STARTS", commands)
        self.assertIn("_ferro_avalonia_api_table", exports)
        self.assertNotIn("nobody", exports)
        # Two equal functions are one.
        self.assertEqual(len({line.split()[0] for line in names.splitlines() if "twin_" in line}), 1, names)

    def test_the_library_without_a_list_is_an_error(self):
        for out in (["-o", "/t/deps/libferroui_avalonia.dylib"], ["-o", "libferroui_avalonia.so"], ["/OUT:C:\\t\\ferroui_avalonia.dll"]):
            with self.subTest(out=out):
                done = subprocess.run([sys.executable, str(HERE / "dotnet_linker.py"), "-Wl,-dead_strip", *out], env=os.environ | {"FERROUI_LINKER": "true"}, capture_output=True, text=True)
                self.assertEqual(done.returncode, 1)
                self.assertIn("no list of the exports", done.stderr)
        done = subprocess.run([sys.executable, str(HERE / "dotnet_linker.py"), "-o", "build_script_build"], env=os.environ | {"FERROUI_LINKER": "true"})
        self.assertEqual(done.returncode, 0)

    def test_a_library_of_single_crates_is_an_error_where_the_whole_program_is_optimized(self):
        with tempfile.TemporaryDirectory() as folder:
            exports = Path(folder) / "list"
            exports.write_text("_ferro_avalonia_api_table\n", encoding="utf-8")
            for inputs, whole, code in ((["/t/libferroui_base-0a1b.rlib"], "1", 1), (["/t/libferroui_base-0a1b.rlib"], "", 0), (["/t/libferroui_native-0a1b.rlib"], "1", 0)):
                with self.subTest(inputs=inputs, whole=whole):
                    done = subprocess.run(
                        [sys.executable, str(HERE / "dotnet_linker.py"), f"-Wl,-exported_symbols_list,{exports}", *inputs, "-o", "/t/libferroui_avalonia.dylib"],
                        env=os.environ | {"FERROUI_LINKER": "true", "FERROUI_WHOLE_PROGRAM": whole}, capture_output=True, text=True)
                    self.assertEqual(done.returncode, code, done.stderr)

    def test_a_response_file_of_windows(self):
        with tempfile.TemporaryDirectory() as folder:
            file = Path(folder) / "linker-arguments"
            file.write_bytes(b"\xff\xfe" + '"/NOLOGO"\n"/DEF:C:\\a b\\lib.def"\n'.encode("utf-16-le"))
            self.assertEqual(list(linker.arguments([f"@{file}"])), ["/NOLOGO", "/DEF:C:\\a b\\lib.def"])

    @unittest.skipIf(os.name == "nt", "the stand-in is a script with an interpreter line")
    def test_what_rustc_gives_the_linker(self):
        linked = 0
        for target in filter(installed, TARGETS):
            with self.subTest(target=target), tempfile.TemporaryDirectory() as folder:
                place = Path(folder)
                (place / "l.rs").write_text(LIBRARY, encoding="utf-8")
                stand_in, kept = place / "linker", place / "kept"
                stand_in.write_text(STAND_IN.format(python=sys.executable, here=str(HERE), kept=str(kept)), encoding="utf-8")
                stand_in.chmod(0o755)
                # More arguments than a command line can have: rustc writes a response file for the linker. It takes them from a file itself.
                (place / "many").write_text("-C\nlink-args=" + " ".join(["x" * 1000] * 3000) + "\n", encoding="utf-8")
                for more in ([], [f"@{place / 'many'}"]):
                    kept.unlink(missing_ok=True)
                    done = subprocess.run(
                        ["rustc", "--crate-type", "cdylib", "--target", target, "-C", f"linker={HERE / 'dotnet_linker.py'}", *more,
                         "--out-dir", str(place / "out"), str(place / "l.rs")],
                        env=os.environ | {"FERROUI_LINKER": str(stand_in)}, capture_output=True, text=True)
                    self.assertTrue(kept.exists(), done.stderr[-2000:])
                    text = kept.read_text(encoding="utf-8")
                    self.assertIn("ferro_avalonia_api_table", text)
                    self.assertIn("other_function", text)
                    self.assertNotIn("nobody", text)
                    linked += 1
        self.assertTrue(linked, "no standard library of a target is installed")


if __name__ == "__main__":
    unittest.main()
