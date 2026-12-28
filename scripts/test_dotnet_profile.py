"""Tests of scripts/dotnet_profile.py: `python3 -m unittest scripts.test_dotnet_profile`.

They build a library of two crates with rustc as Cargo does, run it, and build it again with the recording. With FERROUI_TEST_CARGO=1 one of them has
Cargo build a workspace of its own as well.
"""

import os
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import dotnet_profile as profile  # noqa: E402

BASE = """
use std::collections::BTreeMap;
pub trait Value: Clone + PartialEq + Default { fn step(&self, k: u32) -> Self; const NAME: &'static str; }
#[derive(Default)]
pub struct Store<T: Value> { values: BTreeMap<u32, T>, pub log: Vec<String> }
impl<T: Value> Store<T> {
    pub fn set(&mut self, k: u32, v: T) { if self.values.get(&k) != Some(&v) { self.values.insert(k, v); } }
    #[inline(never)]
    pub fn report(&mut self) -> usize {
        for (k, v) in &self.values { if *v != T::default() { self.log.push(format!("{} {} {}", T::NAME, k, self.log.len())); } }
        self.log.sort(); self.log.dedup(); self.log.join("|").len()
    }
}
"""
KINDS = 12


def library_source():
    text = ["use base::*;"]
    for i in range(KINDS):
        text.append(f"#[derive(Clone, PartialEq, Default)] pub struct V{i} {{ a: u32, b: String, d: [u32; {i % 5 + 1}] }}")
        text.append(f"impl Value for V{i} {{ const NAME: &'static str = \"V{i}\"; fn step(&self, k: u32) -> Self {{ let mut r = self.clone(); r.a = r.a.wrapping_mul({i + 3}) ^ k; if r.a % 97 == 7 {{ r.b = r.a.to_string(); }} r.d[0] ^= k; r }} }}")
        text.append(f"#[no_mangle] pub extern \"C\" fn run_{i}(n: u32) -> u32 {{ let mut s = Store::<V{i}>::default(); let mut v = V{i}::default(); for k in 0..n {{ v = v.step(k); s.set(k % 64, v.clone()); }} if n == 3 {{ return s.report() as u32 }} v.a }}")
    return "\n".join(text) + "\n"


HOST = "import ctypes, sys\nlibrary = ctypes.CDLL(sys.argv[1])\nfor i in (1, 7):\n    getattr(library, f'run_{i}')(20000)\n"


def built(folder, name, wrapper, metadata, *more):
    """The library as Cargo has it built: each crate with a name and an identity of its own, through the wrapper."""
    out = folder / name
    out.mkdir()
    environment = {**os.environ, "CARGO_PKG_VERSION": "1.0.0"}
    common = ["--edition=2021", "-C", "opt-level=3", "-C", "panic=abort", "-C", "codegen-units=1"]
    call = ([str(wrapper)] if wrapper else []) + [profile.rustc()]
    subprocess.run([*call, "--crate-name", "base", "base.rs", "--crate-type", "rlib", *common, "-C", f"metadata={metadata}a", "--out-dir", str(out)],
                   cwd=folder, env=environment, check=True, capture_output=True)
    subprocess.run([*call, "--crate-name", profile.LINKED, "lib.rs", "--crate-type", "cdylib", *common, "-C", "lto=fat", "-C", f"metadata={metadata}b",
                    "--extern", f"base={out / 'libbase.rlib'}", "--emit=link,llvm-ir", *more, "--out-dir", str(out)], cwd=folder, env=environment, check=True, capture_output=True)
    return next(path for path in out.iterdir() if path.suffix in (".dylib", ".so"))


def code(library, names):
    """The bytes of code of the functions with these names, each up to the next one."""
    lines = [line.split() for line in subprocess.check_output(["nm", "-n", str(library)], text=True).splitlines()]
    places = [(int(line[0], 16), line[2].lstrip("_")) for line in lines if len(line) == 3 and line[1] in "tT"]
    return sum(after - at for (at, name), (after, _) in zip(places, places[1:]) if name in names)


def small(module):
    """The functions of a module that are marked for size."""
    text = module.read_text(encoding="utf-8")
    marked = {number for number, what in re.findall(r"^attributes (#\d+) = \{([^}]*)\}", text, re.M) if "minsize" in what.split()}
    return {name for name, number in re.findall(r'^define [^\n]*?@"?([^"( ]+)"?\([^\n]*? (#\d+)[^\n]*\{$', text, re.M) if number in marked}


class Wrapper(unittest.TestCase):
    def called(self, *arguments, without=()):
        """What the wrapper calls rustc with, one argument a line."""
        with tempfile.TemporaryDirectory() as folder:
            path = profile.write_wrapper(Path(folder), "is tested", ["one='x y'"], ["llvm-args=two"], without)
            show = Path(folder) / "show.sh"
            show.write_text('#!/bin/sh\nfor one in "$@"; do echo "$one"; done\n', encoding="utf-8")
            show.chmod(0o755)
            return subprocess.check_output([str(path), str(show), *arguments], text=True, env={**os.environ, "CARGO_PKG_VERSION": "1.2.3", "RUSTC_WRAPPER": ""}).splitlines()

    def test_a_crate_of_the_library_gets_the_flags_and_its_identity(self):
        given = ["--crate-name", "ferroui_base", "a b.rs", "-C", "panic=abort", "-C", "metadata=0123", "-C", "extra-filename=-0123"]
        self.assertEqual(self.called(*given), ["--crate-name", "ferroui_base", "a b.rs", "-C", "panic=abort", "-C", "metadata=ferroui_base-1.2.3", "-C", "extra-filename=-0123",
                                               "-C", "one='x y'"])

    def test_the_crate_that_is_linked_gets_the_marks_as_well(self):
        self.assertEqual(self.called("--crate-name", profile.LINKED, "-Cpanic=abort", "-Cmetadata=0"),
                         ["--crate-name", profile.LINKED, "-Cpanic=abort", f"-Cmetadata={profile.LINKED}-1.2.3", "-C", "llvm-args=two", "-C", "one='x y'"])

    def test_what_runs_while_the_library_is_built_is_left_alone(self):
        for given in (["-vV"], ["--crate-name", "___", "--print=cfg", "-C", "panic=abort"], ["--crate-name", "build_script_build", "-C", "metadata=0"],
                      ["--crate-name", "macros", "--crate-type", "proc-macro", "-C", "metadata=0"]):
            self.assertEqual(self.called(*given), given)

    def test_a_crate_the_recording_can_not_judge_is_left_alone(self):
        given = ["--crate-name", "ferroui_native", "-C", "panic=abort", "-C", "metadata=0"]
        self.assertEqual(self.called(*given, without=["ferroui_native", "other"]), given)
        self.assertNotEqual(self.called(*given, without=["ferroui_native_other"]), given)

    def test_a_cache_in_front_is_refused(self):
        with tempfile.TemporaryDirectory() as folder:
            path = profile.write_wrapper(Path(folder), "is tested", [])
            done = subprocess.run([str(path), "true", "--crate-name", "a"], env={**os.environ, "RUSTC_WRAPPER": "/somewhere/sccache"}, text=True, capture_output=True)
            self.assertEqual(done.returncode, 1)
            self.assertIn("without it", done.stderr)

    def test_each_recording_has_a_wrapper_of_its_own(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            recording = folder / "one.profdata"
            recording.write_bytes(b"one")
            first = profile.write_wrapper(folder, "is tested", [f"profile-use={recording}"])
            self.assertEqual(profile.write_wrapper(folder, "is tested", [f"profile-use={recording}"]), first)
            recording.write_bytes(b"two")
            self.assertNotEqual(profile.write_wrapper(folder, "is tested", [f"profile-use={recording}"]), first)


class Recording(unittest.TestCase):
    def test_the_functions_of_a_recording_and_their_crates(self):
        text = """Counters:
  a.1-cgu.0;_ZN12ferroui_base5store3set17h0E:
    Hash: 0x1
    Counters: 2
    Block counts: [0, 12]
  _ZN52_$LT$ferroui_base..Rect$u20$as$u20$core..Clone$GT$5clone17h0E:
    Hash: 0x2
    Counters: 2
    Block counts: [0, 0]
  ferro_run:
    Hash: 0x3
    Counters: 1
    Block counts: [1]
Total functions: 3
"""
        found = profile.functions(text)
        self.assertEqual(found, {"_ZN12ferroui_base5store3set17h0E": True, "_ZN52_$LT$ferroui_base..Rect$u20$as$u20$core..Clone$GT$5clone17h0E": False, "ferro_run": True})
        self.assertEqual(sorted(profile.crates(found)), [("exported", 1, 1), ("ferroui_base", 2, 1)])

    def test_the_crate_of_the_newer_form_of_names(self):
        for name, crate in {
            "__RINvMNtCs3Ko5ThVvzxw_16ferroui_avalonia15managed_cultureNtB3_6Values5namesKj7_EB5_": "ferroui_avalonia",
            "_RNvMs3_NtNtCsgj6ErPgASEd_12ferroui_base14property_store15effective_valueNtB5_14EffectiveValue3set": "ferroui_base",
            "_ferro_run": "exported",
        }.items():
            self.assertEqual(profile.crate_of(name), crate)

    def test_what_is_rare_is_asked_of_every_part_of_a_function(self):
        head = "# IR level Instrumentation Flag\n:ir\n"
        started, loops, never = ("once\n# Func Hash:\n1\n# Num Counters:\n2\n# Counter Values:\n1\n9\n# Num Value Kinds:\n1\n# ValueKind = IPVK_IndirectCallTarget:\n0\n"
                                 "# NumValueSites:\n1\n1\nother:9\n", "loops\n# Func Hash:\n2\n# Num Counters:\n2\n# Counter Values:\n1\n10\n", "never\n# Func Hash:\n3\n# Num Counters:\n1\n# Counter Values:\n0\n")
        self.assertEqual(profile.without_rare(head + "\n".join((started, loops, never)), 10),
                         head + "\n".join(("once\n# Func Hash:\n1\n# Num Counters:\n2\n# Counter Values:\n0\n0\n", loops, never)))
        self.assertEqual(profile.without_rare(head + started, 9), head + started)

    def test_a_recording_rustc_does_not_read_is_an_error(self):
        with tempfile.TemporaryDirectory() as folder:
            (Path(folder) / profile.RECORDING).write_bytes(b"\xfflprofi\x81" + bytes([99, 0, 0, 0, 0, 0, 0, 1]) + bytes(64))
            with self.assertRaisesRegex(SystemExit, "does not read"):
                profile.use(Path(folder))

    @unittest.skipIf(os.name == "nt", "the program that takes the place of dotnet is a script of the shell")
    def test_a_recording_is_made_of_all_the_programs(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder).resolve()
            (folder / "runs").mkdir()
            dotnet = folder / "dotnet"
            dotnet.write_text(f'#!/bin/sh\nif [ "$1" = build ]; then shift 6; else echo "$FERROUI_AVALONIA_LIBRARY $(basename "$1" .dll) $2" >> {folder}/called; [ -z "$COUNTS" ] || touch "$LLVM_PROFILE_FILE"; fi\n', encoding="utf-8")
            dotnet.chmod(0o755)
            projects = folder / "bindings" / "dotnet" / "benchmarks"
            for project, _ in profile.PROGRAMS:
                self.assertTrue((Path(profile.__file__).parent.parent / "bindings" / "dotnet" / "benchmarks" / project).is_dir(), project)
                (projects / project / "bin" / "Release" / "net11.0").mkdir(parents=True, exist_ok=True)
                (projects / project / "bin" / "Release" / "net11.0" / f"{Path(project).name}.dll").touch()
            path = {"PATH": f"{folder}{os.pathsep}{os.environ['PATH']}"}
            with mock.patch.object(profile, "__file__", str(folder / "scripts" / "dotnet_profile.py")), mock.patch.dict(os.environ, path):
                with self.assertRaisesRegex(SystemExit, "does not count"):
                    profile.run(folder, folder / "one.dylib")
                (folder / "called").unlink()
                with mock.patch.dict(os.environ, {"COUNTS": "1"}):
                    profile.run(folder, folder / "one.dylib")
            self.assertEqual((folder / "called").read_text(encoding="utf-8").splitlines(),
                             [f"{folder}/one.dylib {Path(project).name} {arguments[0] if arguments else ''}" for project, arguments in profile.PROGRAMS])

    def test_a_folder_without_runs_is_an_error(self):
        with tempfile.TemporaryDirectory() as folder, self.assertRaisesRegex(SystemExit, "no run wrote"):
            profile.merge(Path(folder))


@unittest.skipUnless(sys.platform in ("darwin", "linux"), "the wrapper is a script of the shell")
class Library(unittest.TestCase):
    """A library that is recorded and built again."""

    @classmethod
    def setUpClass(cls):
        cls.place = tempfile.TemporaryDirectory()
        cls.addClassCleanup(cls.place.cleanup)
        cls.folder = folder = Path(cls.place.name).resolve()
        (folder / "base.rs").write_text(BASE, encoding="utf-8")
        (folder / "lib.rs").write_text(library_source(), encoding="utf-8")
        (folder / "runs").mkdir()
        counting = built(folder, "counts", profile.record(folder), "first")
        subprocess.run([sys.executable, "-c", HOST, str(counting)], check=True, env={**os.environ, "LLVM_PROFILE_FILE": str(folder / "runs" / "run-%m.profraw")})
        if not profile.merge_tools():
            raise unittest.SkipTest("no llvm-profdata")
        profile.merge(folder)
        # Another identity, as Cargo gives with another wrapper.
        cls.library = built(folder, "uses", profile.use(folder), "second")
        cls.plain = built(folder, "plain", None, "third")
        cls.small = small(folder / "uses" / f"{profile.LINKED}.ll")

    def test_the_names_are_those_of_the_recording(self):
        names = {name for name in subprocess.check_output(["nm", str(self.library)], text=True).split() if "Store" in name and "report" in name}
        known = {name.lstrip("_") for name in profile.recorded(self.folder)}
        self.assertTrue(names)
        self.assertEqual({name for name in names if name.lstrip("_") not in known}, set())

    def test_what_never_ran_is_made_small(self):
        never = {f"run_{i}" for i in range(KINDS) if i not in (1, 7)}
        self.assertLessEqual(never, self.small)
        self.assertGreater(code(self.library, never), 0)
        self.assertGreater(code(self.plain, never), 1.5 * code(self.library, never))

    def test_a_function_that_is_called_once_and_loops_stays_fast(self):
        self.assertEqual({"run_1", "run_7"} & self.small, set())

    def test_what_ran_a_few_times_is_made_small_when_that_is_said(self):
        copy = self.folder / "rare"
        (copy / "runs").mkdir(parents=True)
        for run in (self.folder / "runs").iterdir():
            (copy / "runs" / run.name).write_bytes(run.read_bytes())
        for source in ("base.rs", "lib.rs"):
            (copy / source).write_text((self.folder / source).read_text(encoding="utf-8"), encoding="utf-8")
        # `run_1` and `run_7` go round 20,000 times each.
        ran = {name for name, once in profile.recorded(self.folder).items() if once}
        profile.merge(copy, 1_000)
        self.assertLess({name for name, once in profile.recorded(copy).items() if once}, ran)
        built(copy, "uses", profile.use(copy), "fourth")
        self.assertEqual({"run_1", "run_7"} & small(copy / "uses" / f"{profile.LINKED}.ll"), set())
        profile.merge(copy, 10_000_000)
        self.assertFalse(any(profile.recorded(copy).values()))

    def test_no_piece_of_a_function_that_ran_is_taken_out(self):
        if sys.platform != "darwin":
            self.skipTest("the outliner takes pieces out by itself on arm64 only, and the names of its functions are read as otool writes them")
        within, called = None, set()
        for line in subprocess.check_output(["otool", "-tV", str(self.library)], text=True).splitlines():
            if line.endswith(":") and "\t" not in line:
                within = line[1:-1]
            elif "_OUTLINED_FUNCTION" in line:
                called.add(within)
        self.assertFalse({"run_1", "run_7"} & called)
        self.assertTrue(called)


@unittest.skipUnless(os.environ.get("FERROUI_TEST_CARGO"), "calls Cargo: FERROUI_TEST_CARGO=1")
class Workspace(unittest.TestCase):
    """What Cargo does with the wrapper: another folder for each, one identity, and nothing anew for a crate that is no member."""

    def test_only_the_members_are_built_for_a_recording(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder).resolve()
            for name, text in {"Cargo.toml": '[workspace]\nresolver = "2"\nmembers = ["base", "library"]\nexclude = ["other"]\n[profile.release]\npanic = "abort"\nlto = "fat"\ncodegen-units = 1\n',
                               "other/Cargo.toml": '[package]\nname = "other"\nversion = "1.0.0"\nedition = "2021"\n[workspace]\n',
                               "other/build.rs": 'fn main() { println!("cargo:rerun-if-changed=build.rs"); }\n', "other/src/lib.rs": "pub fn other() -> u32 { 7 }\n",
                               "base/Cargo.toml": '[package]\nname = "base"\nversion = "1.0.0"\nedition = "2021"\n[dependencies]\nother = { path = "../other" }\n',
                               "base/src/lib.rs": BASE + "pub fn seven() -> u32 { other::other() }\n",
                               "library/Cargo.toml": f'[package]\nname = "library"\nversion = "1.0.0"\nedition = "2021"\n[lib]\nname = "{profile.LINKED}"\ncrate-type = ["cdylib"]\n[dependencies]\nbase = {{ path = "../base" }}\n',
                               "library/src/lib.rs": library_source()}.items():
                (folder / name).parent.mkdir(parents=True, exist_ok=True)
                (folder / name).write_text(text, encoding="utf-8")

            def cargo(wrapper):
                environment = {**os.environ, "CARGO_TARGET_DIR": str(folder / "target"), "CARGO_NET_OFFLINE": "true"}
                if wrapper:
                    environment["RUSTC_WORKSPACE_WRAPPER"] = str(wrapper)
                done = subprocess.run(["cargo", "build", "--release", "--offline", "-p", "library"], cwd=folder, env=environment, text=True, capture_output=True)
                self.assertEqual(done.returncode, 0, done.stderr)
                return set(re.findall(r"Compiling (\w+)", done.stderr)), next((folder / "target" / "release").glob(f"lib{profile.LINKED}.[ds]*"))

            self.assertEqual(cargo(None)[0], {"other", "base", "library"})
            (folder / "runs").mkdir()
            compiled, counting = cargo(profile.record(folder))
            self.assertEqual(compiled, {"base", "library"})
            subprocess.run([sys.executable, "-c", HOST, str(counting)], check=True, env={**os.environ, "LLVM_PROFILE_FILE": str(folder / "runs" / "run-%m.profraw")})
            profile.merge(folder)
            compiled, library = cargo(profile.use(folder))
            self.assertEqual(compiled, {"base", "library"})
            names = {name.lstrip("_") for name in subprocess.check_output(["nm", str(library)], text=True).split() if "Store" in name}
            self.assertTrue(names)
            self.assertLessEqual(names, {name.lstrip("_") for name in profile.recorded(folder)})


if __name__ == "__main__":
    unittest.main()
