#!/usr/bin/env python3
"""Tests of the warnings gate (scripts/conventions/warnings_gate.py).

    python3 -m unittest discover -s scripts/conventions -p 'test_warnings_gate.py'
"""

import json
import os
import shutil
import subprocess
import sys
import tempfile
import textwrap
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import warnings_gate as gate  # noqa: E402


def diagnostic(message, file, line, code="dead_code", level="warning", column=4):
    return {
        "$message_type": "diagnostic",
        "message": message,
        "code": {"code": code, "explanation": None} if code else None,
        "level": level,
        "spans": [{"file_name": file, "line_start": line, "column_start": column, "is_primary": True}],
        "children": [],
        "rendered": f"\x1b[33mwarning\x1b[0m: {message}\n --> {file}:{line}:{column}\n",
    }


class Repository:
    """A repository with a workspace of two packages and a document of known warnings."""

    def __init__(self, document):
        self.root = Path(tempfile.mkdtemp())
        (self.root / "Cargo.toml").write_text(textwrap.dedent("""\
            [workspace]
            members = [
                "src/Lib.One",
                "crates/two",
            ]
            """))
        for member, name in (("src/Lib.One", "lib-one"), ("crates/two", "two")):
            (self.root / member).mkdir(parents=True)
            (self.root / member / "Cargo.toml").write_text(f'[package]\nname = "{name}"\nversion = "0.1.0"\n')
            (self.root / member / "lib.rs").write_text("")
            (self.root / member / "hot.rs").write_text("")
        (self.root / "docs" / "warnings").mkdir(parents=True)
        (self.root / "docs" / "warnings" / "area.md").write_text(textwrap.dedent(document))

    def entries(self):
        return gate.parse_document(Path("docs/warnings/area.md"), self.root)

    def close(self):
        shutil.rmtree(self.root)


DOCUMENT = """\
    # Known warnings: an area

    | Location | Lint | Why | What a fix needs |
    |---|---|---|---|
    | `src/Lib.One/hot.rs:12`, `:40` | `dead_code` (method `notifier`) | hot | a gate run |
    | (none known) | | | |

    ## `two`

    | Place | Lint | Why |
    |---|---|---|
    | `lib.rs:7` | `unused_imports` (`IDisposable`) | a benchmark |

    ### Lib.One

    | File | Lint | Lines |
    |---|---|---|
    | `lib.rs` | `clippy::unnecessary_cast` | 3, 4 |

    Fixed warnings are not known ones:

    | Warning | Fix |
    |---|---|
    | `src/Lib.One/lib.rs:1` `dead_code` | removed |

    | Location | Lint |
    |---|---|
    | `Cargo.toml:9` | `cargo::redundant_homepage` |
    | `$OUT_DIR[lib-one]/assets.rs:1` | `dead_code` |
    | `src/Lib.One/missing.rs:3` | `dead_code` |
    | `src/Lib.One/lib.rs:5` | no lint here |
    """


class DocumentTests(unittest.TestCase):
    def setUp(self):
        self.repository = Repository(DOCUMENT)
        self.entries, self.problems = self.repository.entries()

    def tearDown(self):
        self.repository.close()

    def test_rows_of_place_tables_are_read(self):
        described = [entry.describe() for entry in self.entries]
        self.assertEqual(described, [
            "src/Lib.One/hot.rs:12,40 (dead_code)",
            "crates/two/lib.rs:7 (unused_imports)",
            "src/Lib.One/lib.rs (clippy::unnecessary_cast)",
            "Cargo.toml:9 (cargo::redundant_homepage)",
            "$OUT_DIR[lib-one]/assets.rs:1 (dead_code)",
            "src/Lib.One/missing.rs:3 (dead_code)",
        ])
        self.assertEqual(self.entries[0].line, 5)

    def test_rows_that_cannot_be_read_are_problems(self):
        self.assertEqual(self.problems, [
            "docs/warnings/area.md:30: `src/Lib.One/missing.rs:3`: no such file in the repository",
            "docs/warnings/area.md:31: no lint in backticks in the column of the lint",
        ])

    def test_clippy_rows_are_not_for_the_compiler(self):
        self.assertFalse(self.entries[2].compiler)
        self.assertTrue(self.entries[0].compiler)


class MatchTests(unittest.TestCase):
    def setUp(self):
        self.repository = Repository(DOCUMENT)
        self.entries, _ = self.repository.entries()

    def tearDown(self):
        self.repository.close()

    def known(self, message, file, line, code="dead_code"):
        warning = gate.warning_of(diagnostic(message, file, line, code), self.repository.root)
        return any(entry.matches(warning) for entry in self.entries)

    def test_the_line_and_the_lint_of_a_row(self):
        self.assertTrue(self.known("method `other` is never used", "src/Lib.One/hot.rs", 40))
        self.assertFalse(self.known("unused variable: `x`", "src/Lib.One/hot.rs", 40, "unused_variables"))

    def test_the_named_item_when_the_line_moved(self):
        self.assertTrue(self.known("method `notifier` is never used", "src/Lib.One/hot.rs", 99))
        self.assertTrue(self.known("unused import: `crate::reactive::IDisposable`", "crates/two/lib.rs", 3,
                                   "unused_imports"))
        self.assertFalse(self.known("method `fresh` is never used", "src/Lib.One/hot.rs", 99))

    def test_another_file_is_not_known(self):
        self.assertFalse(self.known("method `notifier` is never used", "crates/two/hot.rs", 12))

    def test_a_clippy_row_knows_no_compiler_warning(self):
        self.assertFalse(self.known("casting", "src/Lib.One/lib.rs", 3, "clippy::unnecessary_cast"))

    def test_generated_files_by_package(self):
        path = str(self.repository.root / "target/debug/build/lib-one-0123456789abcdef/out/assets.rs")
        self.assertTrue(self.known("static `ASSETS` is never used", path, 1))
        other = str(self.repository.root / "target/debug/build/lib-two-0123456789abcdef/out/assets.rs")
        self.assertFalse(self.known("static `ASSETS` is never used", other, 1))


class PathTests(unittest.TestCase):
    def test_normalize(self):
        root = Path("/work/repo")
        self.assertEqual(gate.normalize("src/a.rs", root), "src/a.rs")
        self.assertEqual(gate.normalize("./src/a.rs", root), "src/a.rs")
        self.assertEqual(gate.normalize("/work/repo/src/a.rs", root), "src/a.rs")
        self.assertEqual(gate.normalize("src\\b\\a.rs", root), "src/b/a.rs")
        self.assertEqual(gate.normalize("/work/repo/target/wasm32-unknown-emscripten/debug/build/"
                                        "ferroui-themes-fluent-eacf7306e6ed488d/out/assets.rs", root),
                         "$OUT_DIR[ferroui-themes-fluent]/assets.rs")
        self.assertEqual(gate.normalize("/home/u/.cargo/registry/src/x/lib.rs", root), "/home/u/.cargo/registry/src/x/lib.rs")


class ReaderTests(unittest.TestCase):
    def test_wrapper_logs(self):
        directory = Path(tempfile.mkdtemp())
        try:
            lines = [
                json.dumps(diagnostic("function `f` is never used", "src/a.rs", 3)),
                json.dumps(diagnostic("2 warnings emitted", "src/a.rs", 3, code=None) | {"spans": []}),
                json.dumps(diagnostic("mismatched types", "src/a.rs", 9, code="E0308", level="error")),
                json.dumps({"ferroui_invocation": {"package": "a", "crate": "a", "files": ["src/a.rs", "/abs/x.rs"]}}),
            ]
            (directory / "rustc-1-2.jsonl").write_text("\n".join(lines) + "\n")
            warnings, files, invocations = gate.read_wrapper_logs(directory, Path("/work/repo"))
            self.assertEqual([(w["file"], w["line"], w["lint"]) for w in warnings], [("src/a.rs", 3, "dead_code")])
            self.assertEqual(warnings[0]["rendered"], "warning: function `f` is never used\n --> src/a.rs:3:4\n")
            self.assertEqual(files, {"src/a.rs"})
            self.assertEqual(invocations, 1)
        finally:
            shutil.rmtree(directory)

    def test_cargo_json(self):
        lines = [
            json.dumps({"reason": "compiler-artifact"}),
            json.dumps({"reason": "compiler-message", "message": diagnostic("unused import: `X`", "src/b.rs", 2,
                                                                            "unused_imports")}),
            "not json",
        ]
        warnings = gate.read_cargo_json(lines, Path("/work/repo"))
        self.assertEqual([(w["file"], w["names"]) for w in warnings], [("src/b.rs", ["X"])])

    def test_cargo_stderr_manifest_warnings(self):
        text = textwrap.dedent("""\
            warning: unused workspace dependency `ferroui`
               --> Cargo.toml:479:1
                |
            479 | ferroui = { version = "=0.7.0-preview.1", path = "src/FerroUI" }
                | ^^^^^^^
                |
                = note: `cargo::unused_workspace_dependencies` is set to `warn` by default
            help: consider removing the workspace dependency `ferroui`
            warning: unused workspace dependency `ferroui-capi`
               --> Cargo.toml:459:1
            help: consider removing the workspace dependency `ferroui-capi`
            warning: `package.homepage` is redundant with `package.repository`
             --> src/FerroUI.AnimatedVisuals/Cargo.toml:9:1
              = note: `cargo::redundant_homepage` is set to `warn` by default
            warning: `ferroui-animated-visuals` (manifest) generated 1 warning
            warning: unused import: `Weak`
             --> src/FerroUI.Base/input/input_element.rs:25:19
               Compiling ferroui-base v0.7.0
            """)
        warnings = gate.read_cargo_stderr("\x1b[33m" + text, Path("/work/repo"))
        self.assertEqual([(w["file"], w["line"], w["lint"]) for w in warnings], [
            ("Cargo.toml", 479, "cargo::unused_workspace_dependencies"),
            ("Cargo.toml", 459, "cargo::unused_workspace_dependencies"),
            ("src/FerroUI.AnimatedVisuals/Cargo.toml", 9, "cargo::redundant_homepage"),
        ])

    def test_duplicates_of_the_test_and_the_library_build(self):
        warning = gate.warning_of(diagnostic("function `f` is never used", "src/a.rs", 3), Path("/r"))
        self.assertEqual(len(gate.deduplicate([warning, dict(warning)])), 1)


@unittest.skipUnless(shutil.which("rustc"), "no compiler here")
class WrapperTests(unittest.TestCase):
    """The wrapper hands the output of the compiler on and keeps its diagnostics."""

    def test_wrapper(self):
        directory = Path(tempfile.mkdtemp())
        try:
            executable = directory / ("wrapper.exe" if os.name == "nt" else "wrapper")
            subprocess.run(["rustc", "--edition", "2021", "-o", str(executable), str(gate.WRAPPER_SOURCE)],
                           check=True, capture_output=True)
            out_dir = directory / "deps"
            out_dir.mkdir()
            (out_dir / "demo-abc.d").write_text(f"{out_dir}/demo-abc.rmeta: src/demo.rs src/with\\ space.rs\n\nsrc/demo.rs:\n")
            line = json.dumps(diagnostic("function `f` is never used", "src/demo.rs", 1))
            compiler = (f"import sys; sys.stderr.write({line!r} + '\\n'); "
                        "sys.stderr.write('plain text\\n'); print('out'); sys.exit(3)")
            log = directory / "log"
            # The arguments of the compiler in a file, as cargo passes long command lines.
            argfile = directory / "arguments.txt"
            argfile.write_text("\n".join(["--crate-name", "demo", "--out-dir", str(out_dir), "-C", "extra-filename=-abc"]))
            result = subprocess.run(
                [str(executable), sys.executable, "-c", compiler, f"@{argfile}", "--test"],
                capture_output=True, text=True, env=dict(os.environ, FERROUI_WARNINGS_DIR=str(log),
                                                         CARGO_PKG_NAME="demo-package"))
            self.assertEqual(result.returncode, 3)
            self.assertEqual(result.stdout, "out\n")
            self.assertEqual(result.stderr, line + "\nplain text\n")
            records = [json.loads(text) for file in log.glob("*.jsonl") for text in file.read_text().splitlines()]
            self.assertEqual(records[0]["message"], "function `f` is never used")
            invocation = records[1]["ferroui_invocation"]
            self.assertEqual((invocation["package"], invocation["crate"], invocation["test"], invocation["success"]),
                             ("demo-package", "demo", True, False))
            self.assertEqual(invocation["files"], ["src/demo.rs", "src/with space.rs"])
        finally:
            shutil.rmtree(directory)


class RepositoryDocumentsTests(unittest.TestCase):
    def test_every_row_of_docs_warnings_is_read(self):
        entries, problems = gate.known_warnings()
        self.assertEqual(problems, [])


if __name__ == "__main__":
    unittest.main()
