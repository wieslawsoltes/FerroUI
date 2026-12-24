"""Tests of the PDFium build and packaging script (`build.py`), without building PDFium."""

import gzip
import hashlib
import io
import json
import os
import sys
import tarfile
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import build  # noqa: E402


class ArgumentTests(unittest.TestCase):
    def test_every_target_builds_without_v8_and_xfa_as_one_static_library(self):
        for target in build.TARGETS:
            args = build.gn_args(target)
            self.assertIn("pdf_enable_v8 = false\n", args, target)
            self.assertIn("pdf_enable_xfa = false\n", args, target)
            self.assertIn("is_component_build = false\n", args, target)
            self.assertIn("pdf_is_complete_lib = true\n", args, target)
            self.assertIn(f'target_cpu = "{build.TARGETS[target]["cpu"]}"\n', args, target)

    def test_the_mobile_targets_check_out_their_platform(self):
        self.assertIn('target_os = ["android"]', build.gclient_file("aarch64-linux-android"))
        self.assertIn('target_os = ["ios"]', build.gclient_file("aarch64-apple-ios"))
        self.assertNotIn("target_os", build.gclient_file("x86_64-unknown-linux-gnu"))

    def test_the_matrix_lists_every_target_once(self):
        matrix = json.loads(_capture(lambda: build.main(["targets"])))["include"]
        self.assertEqual(sorted(build.TARGETS), sorted(entry["target"] for entry in matrix))

    def test_the_library_name_follows_the_platform(self):
        self.assertEqual("pdfium.lib", build.library_name("x86_64-pc-windows-msvc"))
        self.assertEqual("libpdfium.a", build.library_name("aarch64-apple-darwin"))


class CrateTests(unittest.TestCase):
    def test_the_crate_downloads_from_the_release_of_the_revision(self):
        path = os.path.join(build.ROOT, "src", "FerroUI.Pdfium.Sys", "pdfium-archives.txt")
        with open(path, encoding="utf-8") as handle:
            lines = [line.strip() for line in handle if line.strip() and not line.startswith("#")]
        release = [line.split("=", 1)[1] for line in lines if line.startswith("release=")]
        self.assertEqual([build.read_revision()["release"]], release)
        for line in lines:
            if line.startswith("release="):
                continue
            target, digest = line.split()
            self.assertIn(target, build.TARGETS)
            self.assertEqual(64, len(digest))


class PackageTests(unittest.TestCase):
    def test_the_archive_is_reproducible_and_has_its_digest(self):
        target = "x86_64-unknown-linux-gnu"
        with tempfile.TemporaryDirectory() as work:
            pdfium = os.path.join(work, "pdfium")
            _write(os.path.join(pdfium, "out", target, "obj", "libpdfium.a"), b"!<arch>\n")
            _write(os.path.join(pdfium, "public", "fpdfview.h"), b"// view\n")
            _write(os.path.join(pdfium, "public", "fpdf_ferroui.h"), b"// ferroui\n")
            _write(os.path.join(pdfium, "public", "cpp", "fpdf_scopers.h"), b"// scopers\n")
            _write(os.path.join(pdfium, "public", "cpp", "fpdf_deleters.h"), b"// deleters\n")
            _write(os.path.join(pdfium, "LICENSE"), b"BSD\n")
            first = os.path.join(work, "first")
            second = os.path.join(work, "second")
            path = _quiet(lambda: build.package(work, target, first))
            _quiet(lambda: build.package(work, target, second))
            with open(path, "rb") as handle:
                data = handle.read()
            with open(os.path.join(second, os.path.basename(path)), "rb") as handle:
                self.assertEqual(data, handle.read())
            with open(path + ".sha256", encoding="utf-8") as handle:
                self.assertEqual(hashlib.sha256(data).hexdigest(), handle.read().split()[0])
            with tarfile.open(fileobj=io.BytesIO(gzip.decompress(data))) as archive:
                names = archive.getnames()
                manifest = archive.extractfile("pdfium.link").read().decode()
            for name in ("lib/libpdfium.a", "include/fpdf_ferroui.h", "include/fpdfview.h", "LICENSE",
                         "REVISION", "pdfium.link"):
                self.assertIn(name, names)
            self.assertIn("lib:dylib=stdc++", manifest)


def _write(path, data):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "wb") as handle:
        handle.write(data)


def _capture(function):
    buffer, previous = io.StringIO(), sys.stdout
    sys.stdout = buffer
    try:
        function()
    finally:
        sys.stdout = previous
    return buffer.getvalue()


def _quiet(function):
    previous = sys.stdout
    sys.stdout = io.StringIO()
    try:
        return function()
    finally:
        sys.stdout = previous


class IosTemplateTests(unittest.TestCase):
    def write(self, directory, text):
        os.makedirs(os.path.join(directory, "testing"), exist_ok=True)
        with open(os.path.join(directory, "testing", "test.gni"), "w", encoding="utf-8") as handle:
            handle.write(text)

    def read(self, directory):
        with open(os.path.join(directory, "testing", "test.gni"), encoding="utf-8") as handle:
            return handle.read()

    def test_the_undeclared_variable_is_guarded_once(self):
        with tempfile.TemporaryDirectory() as directory:
            self.write(directory, "  if (is_ios) {\n    " + build.IOS_CERTS_USE + "\n    }\n  }\n")
            build.guard_ios_test_template(directory)
            build.guard_ios_test_template(directory)
            text = self.read(directory)
            self.assertEqual(text.count(build.IOS_CERTS_GUARD), 1)
            self.assertNotIn("\n    " + build.IOS_CERTS_USE, text)

    def test_a_changed_template_stops_the_build(self):
        with tempfile.TemporaryDirectory() as directory:
            self.write(directory, "if (is_ios) {}\n")
            with self.assertRaises(SystemExit):
                build.guard_ios_test_template(directory)



class WindowsRuntimeTests(unittest.TestCase):
    # The block of build/config/win/BUILD.gn at PDFium's pinned build revision.
    DEFAULT_CRT = (
        'config("default_crt") {\n'
        "  if (is_component_build) {\n"
        '    configs = [ ":dynamic_crt" ]\n'
        "  } else {\n"
        '    if (current_os == "winuwp") {\n'
        '      configs = [ ":dynamic_crt" ]\n'
        "    } else {\n"
        "      # Desktop Windows: static CRT.\n"
        '      configs = [ ":static_crt" ]\n'
        "    }\n"
        "  }\n"
        "}\n"
    )

    def write(self, directory, text, newline="\n"):
        os.makedirs(os.path.join(directory, "build", "config", "win"), exist_ok=True)
        with open(os.path.join(directory, build.WIN_CRT_CONFIG), "w", encoding="utf-8", newline="") as handle:
            handle.write(text.replace("\n", newline))

    def read(self, directory):
        with open(os.path.join(directory, build.WIN_CRT_CONFIG), encoding="utf-8", newline="") as handle:
            return handle.read()

    def test_desktop_windows_gets_the_dynamic_runtime_once(self):
        for newline in ("\n", "\r\n"):
            with tempfile.TemporaryDirectory() as directory:
                self.write(directory, self.DEFAULT_CRT, newline)
                build.use_dynamic_crt(directory)
                build.use_dynamic_crt(directory)
                text = self.read(directory)
                self.assertNotIn('":static_crt"', text)
                self.assertEqual(text.count('configs = [ ":dynamic_crt" ]'), 3)
                self.assertEqual(text.replace("\r\n", "\n").count(build.WIN_DYNAMIC_CRT), 1)
                if newline == "\r\n":
                    self.assertNotIn("\n", text.replace("\r\n", ""))

    def test_a_changed_configuration_stops_the_build(self):
        with tempfile.TemporaryDirectory() as directory:
            self.write(directory, 'config("default_crt") {}\n')
            with self.assertRaises(SystemExit):
                build.use_dynamic_crt(directory)

    def test_the_windows_link_manifest_drops_no_runtime(self):
        for target in ("x86_64-pc-windows-msvc", "aarch64-pc-windows-msvc"):
            self.assertFalse([line for line in build.TARGETS[target]["link"] if "NODEFAULTLIB" in line], target)


class IosAppleFxgeTests(unittest.TestCase):
    def write(self, directory, text):
        path = os.path.join(directory, build.IOS_FXGE_BUILD_GN)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w", encoding="utf-8", newline="") as handle:
            handle.write(text)

    def read(self, directory):
        with open(os.path.join(directory, build.IOS_FXGE_BUILD_GN), encoding="utf-8", newline="") as handle:
            return handle.read()

    def test_ios_enables_apple_fxge_once(self):
        with tempfile.TemporaryDirectory() as directory:
            self.write(directory, 'source_set("fxge") {\n' + build.IOS_FXGE_MAC_BLOCK + "\n}\n")
            build.enable_ios_apple_fxge(directory)
            build.enable_ios_apple_fxge(directory)
            text = self.read(directory)
            self.assertEqual(text.count("if (is_apple) {"), 1)
            self.assertNotIn("if (is_mac) {", text)

    def test_changed_fxge_build_stops_the_build(self):
        with tempfile.TemporaryDirectory() as directory:
            self.write(directory, 'source_set("fxge") {}\n')
            with self.assertRaises(SystemExit):
                build.enable_ios_apple_fxge(directory)

    def test_verify_apple_library_symbols_accepts_complete_and_rejects_missing(self):
        complete = "\n".join(f"0000000000000100 T {sym}" for sym in build.APPLE_REQUIRED_DEFINED_SYMBOLS)
        build.verify_apple_library_symbols("libpdfium.a", nm_output=complete)
        with self.assertRaises(SystemExit):
            build.verify_apple_library_symbols("libpdfium.a", nm_output="0000000000000100 T _FPDF_InitLibrary\n")


if __name__ == "__main__":
    unittest.main()
