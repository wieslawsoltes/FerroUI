#!/usr/bin/env python3
"""scripts/capi/library_parts.py on a library of a few functions, linked as the packages link theirs."""
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
SOURCE = """
#![allow(clippy::all)]
#[inline(never)] fn grown<T: Copy + std::fmt::Debug>(text: &mut String, value: T) { for _ in 0..3 { text.push_str(&format!("{value:?}")); } }
#[inline(always)] fn third(places: &[u8], at: usize) -> u8 { places[at] }
#[inline(never)] fn only_this(text: &mut String) { grown(text, 7u8); grown(text, 7i16) }
#[no_mangle] pub extern "C" fn ferro_one(at: usize) -> usize { let mut text = String::new(); only_this(&mut text); text.len() + third(text.as_bytes(), at) as usize }
#[no_mangle] pub extern "C" fn ferro_two(at: usize) -> usize { let mut text = String::new(); grown(&mut text, 7.5f32); text.len() * third(text.as_bytes(), at) as usize }
#[no_mangle] pub static ferro_table: [extern "C" fn(usize) -> usize; 2] = [ferro_one, ferro_two];
"""


@unittest.skipUnless(sys.platform == "darwin" and subprocess.run(["uname", "-m"], capture_output=True, text=True).stdout.strip() == "arm64", "a library of macOS for arm64")
class LibraryParts(unittest.TestCase):
    NAMES = "legacy"  # the form rustc wrote before 1.99

    @classmethod
    def setUpClass(cls):
        cls.folder = tempfile.TemporaryDirectory()
        place = Path(cls.folder.name)
        (place / "l.rs").write_text(SOURCE, encoding="utf-8")
        subprocess.run(["rustc", "--crate-type", "cdylib", "-O", *cls.form(), "-C", "panic=abort", "-C", "codegen-units=1", "-C", "link-arg=-mmacosx-version-min=12.0",
                        "-C", f"link-arg=-Wl,-map,{place / 'l.map'}", "-o", str(place / "l.dylib"), str(place / "l.rs")], check=True, capture_output=True)
        cls.files = [str(place / "l.dylib"), str(place / "l.map")]

    @classmethod
    def form(cls):
        """The option for this form of names; the older one is no option of the stable compiler, so it is asked for only where it is not the form anyway."""
        return [] if cls.NAMES == "legacy" else ["-C", "symbol-mangling-version=v0"]

    @classmethod
    def tearDownClass(cls):
        cls.folder.cleanup()

    def ask(self, *question):
        return subprocess.run([sys.executable, str(HERE / "library_parts.py"), *self.files, *question], check=True, capture_output=True, text=True).stdout

    def test_what_it_is_made_of(self):
        self.assertIn("exported functions (ferro_*)", self.ask("parts"))
        self.assertRegex(self.ask("families"), r" 3 +\S+ +l::grown\n")

    def test_what_keeps_a_function(self):
        way = self.ask("why", "^l::only_this$")
        self.assertRegex(way, r"l::only_this .*\n +<- _ferro_one")
        # Without the two that call it, the table included, it goes, with the two copies only it calls.
        gone = self.ask("size", "--cut", "ferro_one$")
        self.assertRegex(gone, r"code [1-9]")
        self.assertIn("not reached", self.ask("why", "^l::only_this$", "--cut", "ferro_one$"))

    def test_a_line_that_stands_in_two_functions(self):
        self.assertRegex(self.ask("copied"), r" 2  .*l\.rs:4:\d+")

    def test_what_is_equal_and_what_is_idle(self):
        self.assertRegex(self.ask("equal"), r"in \d+ functions that another one could stand for")
        self.assertRegex(self.ask("idle"), r"of code and constants")


class LibraryPartsWithNewerNames(LibraryParts):
    NAMES = "v0"


if __name__ == "__main__":
    unittest.main()
