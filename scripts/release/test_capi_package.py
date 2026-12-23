"""Tests of capi_package.py: python3 -m unittest discover -s scripts/release -p 'test_*.py'.

The logic of the universal macOS archive and of the iOS xcframework that needs no build, no `lipo` and
no `xcodebuild`, so that the tests run on every host."""

import os
import sys
import tarfile
import tempfile
import unittest
import zipfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import capi_package as package  # noqa: E402

NATIVE = ["-framework", "AppKit", "-framework", "Metal", "-liconv", "-lSystem", "-lc", "-lm"]

# The Info.plist `xcodebuild -create-xcframework` writes for the device and the simulator slices.
INFO = {
    "CFBundlePackageType": "XFWK",
    "XCFrameworkFormatVersion": "1.0",
    "AvailableLibraries": [
        {"LibraryIdentifier": "ios-arm64", "LibraryPath": "libferroui.a", "HeadersPath": "Headers",
         "SupportedArchitectures": ["arm64"], "SupportedPlatform": "ios"},
        {"LibraryIdentifier": "ios-arm64_x86_64-simulator", "LibraryPath": "libferroui.a", "HeadersPath": "Headers",
         "SupportedArchitectures": ["arm64", "x86_64"], "SupportedPlatform": "ios",
         "SupportedPlatformVariant": "simulator"},
    ],
}


class TargetTests(unittest.TestCase):
    def test_the_kinds_of_the_apple_archives(self):
        self.assertEqual(package.kind(package.UNIVERSAL), "macos")
        self.assertEqual(package.kind(package.IOS), "ios")
        for target in package.IOS_TARGETS:
            self.assertEqual(package.kind(target), "ios")

    def test_the_architectures_lipo_names(self):
        self.assertEqual([package.lipo_arch(target) for target in package.MACOS_TARGETS], ["arm64", "x86_64"])
        self.assertEqual([package.lipo_arch(target) for target in package.IOS_TARGETS], ["arm64", "arm64", "x86_64"])

    def test_architecture_problems(self):
        self.assertEqual(package.architecture_problems("lib", ["x86_64", "arm64"], ["arm64", "x86_64"]), [])
        self.assertEqual(package.architecture_problems("lib", ["arm64"], ["arm64", "x86_64"]),
                         ["lib has the architectures arm64, not arm64 x86_64"])
        self.assertEqual(len(package.architecture_problems("lib", [], ["arm64"])), 1)

    def test_the_ios_library_is_built_without_the_desktop_platform(self):
        self.assertIn("--no-default-features", package.IOS_FEATURES)
        self.assertNotIn("desktop", package.IOS_FEATURES)
        self.assertIn("type-tables", package.IOS_FEATURES)


class UniversalTests(unittest.TestCase):
    def test_the_inputs_in_any_order_with_a_preview_version(self):
        version, inputs = package.universal_inputs([
            "in/ferroui-capi-0.7.0-preview.2-x86_64-apple-darwin.tar.gz",
            "in/ferroui-capi-0.7.0-preview.2-aarch64-apple-darwin/",
        ])
        self.assertEqual(version, "0.7.0-preview.2")
        self.assertEqual(inputs, {"x86_64-apple-darwin": "in/ferroui-capi-0.7.0-preview.2-x86_64-apple-darwin.tar.gz",
                                  "aarch64-apple-darwin": "in/ferroui-capi-0.7.0-preview.2-aarch64-apple-darwin/"})

    def test_the_inputs_have_to_be_the_two_macos_archives_of_one_version(self):
        with self.assertRaises(SystemExit):
            package.universal_inputs(["ferroui-capi-0.7.0-aarch64-apple-darwin.tar.gz",
                                      "ferroui-capi-0.7.0-aarch64-apple-darwin"])
        with self.assertRaises(SystemExit):
            package.universal_inputs(["ferroui-capi-0.7.0-aarch64-apple-darwin.tar.gz",
                                      "ferroui-capi-0.7.0-x86_64-unknown-linux-gnu.tar.gz"])
        with self.assertRaises(SystemExit):
            package.universal_inputs(["ferroui-capi-0.7.0-aarch64-apple-darwin.tar.gz",
                                      "ferroui-capi-0.7.1-x86_64-apple-darwin.tar.gz"])

    def test_the_universal_archive_has_no_library_by_use(self):
        names = package.universal_names(1)
        self.assertEqual(names, {"shared": "libferroui.1.dylib", "shared_link": "libferroui.dylib",
                                 "static": "libferroui.a"})

    def test_the_native_libraries_come_back_from_the_pkgconfig_file(self):
        with tempfile.TemporaryDirectory() as directory:
            package.write_pkgconfig(directory, "0.7.0", "macos", package.universal_names(1), NATIVE)
            text = open(os.path.join(directory, "ferroui-static.pc"), encoding="utf-8").read()
            self.assertIn("Libs: ${libdir}/libferroui.a -framework AppKit", text)
            found = package.native_from_pkgconfig(text)
            self.assertEqual(package.link_flags(found), package.link_flags(NATIVE))
            # The two archives name the same libraries: the union is the list of one.
            self.assertEqual(package.link_flags(found + found), package.link_flags(NATIVE))
            self.assertTrue(os.path.exists(os.path.join(directory, "ferroui.pc")))

    def test_the_cmake_config_without_and_with_the_library_by_use(self):
        with tempfile.TemporaryDirectory() as directory:
            package.write_cmake(directory, "0.7.0", "macos", package.universal_names(1), NATIVE)
            config = open(os.path.join(directory, "FerroUIConfig.cmake"), encoding="utf-8").read()
            self.assertIn("FerroUI::ferroui ", config.replace("\n", " "))
            self.assertIn("FerroUI::ferroui_static", config)
            self.assertNotIn("add_library(FerroUI::ferroui_by_use", config)
            self.assertIn('IMPORTED_SONAME "@rpath/libferroui.1.dylib"', config)
        with tempfile.TemporaryDirectory() as directory:
            names = {**package.universal_names(1), "by_use": "libferroui-by-use.a"}
            package.write_cmake(directory, "0.7.0", "macos", names, NATIVE)
            config = open(os.path.join(directory, "FerroUIConfig.cmake"), encoding="utf-8").read()
            self.assertIn("add_library(FerroUI::ferroui_by_use", config)

    def test_the_samples_build_the_program_by_use_only_with_its_library(self):
        self.assertIn("if(TARGET FerroUI::ferroui_by_use)\n  ferroui_sample(hello_world_by_use", package.SAMPLE_CMAKE)

    def test_an_input_folder_is_used_as_it_is_and_an_archive_unpacked(self):
        with tempfile.TemporaryDirectory() as directory:
            name = "ferroui-capi-0.7.0-aarch64-apple-darwin"
            folder = os.path.join(directory, "made", name)
            os.makedirs(os.path.join(folder, "lib"))
            with open(os.path.join(folder, "lib", "libferroui.a"), "w", encoding="utf-8") as file:
                file.write("a")
            os.symlink("libferroui.a", os.path.join(folder, "lib", "libferroui-link.a"))
            self.assertEqual(package.unpack(folder, directory), folder)
            archive = os.path.join(directory, name + ".tar.gz")
            with tarfile.open(archive, "w:gz") as packed:
                packed.add(folder, arcname=name)
            unpacked = package.unpack(archive, os.path.join(directory, "stage"))
            self.assertEqual(unpacked, os.path.join(directory, "stage", name))
            self.assertTrue(os.path.islink(os.path.join(unpacked, "lib", "libferroui-link.a")))


class ThirdPartyTests(unittest.TestCase):
    TREE = ("ferroui-capi v0.7.0 (/repo/src/FerroUI.CApi)\tMIT\n"
            "ferroui-base v0.7.0 (/repo/src/FerroUI.Base)\tMIT\n"
            "icu_locale_core v2.0.0\tUnicode-3.0\n"
            "unlicensed v1.0.0\t\n"
            "ferroui-base v0.7.0 (/repo/src/FerroUI.Base) (*)\tMIT\n")

    def test_the_tree_is_read(self):
        crates = package.parse_tree(self.TREE)
        self.assertEqual(crates[("ferroui-base", "0.7.0")], "MIT")
        self.assertEqual(crates[("icu_locale_core", "2.0.0")], "Unicode-3.0")
        self.assertEqual(crates[("unlicensed", "1.0.0")], "(none stated)")
        self.assertEqual(len(crates), 4)

    def test_the_table_comes_back_from_the_text(self):
        crates = package.parse_tree(self.TREE)
        crates[("skia-bindings", "0.93.0")] = "MIT"
        crates[("either", "1.15.0")] = "MIT OR Apache-2.0"
        self.assertEqual(package.crates_from_third_party(package.third_party_text(crates)), crates)

    def test_the_native_notices_follow_the_crates(self):
        without = package.third_party_text(package.parse_tree(self.TREE))
        self.assertNotIn("## Native libraries", without)
        self.assertNotIn("### Skia", without)
        crates = {**package.parse_tree(self.TREE), ("skia-bindings", "0.93.0"): "MIT",
                  ("harfbuzz-sys", "0.6.1"): "MIT"}
        both = package.third_party_text(crates)
        self.assertIn("## Native libraries", both)
        self.assertIn("are compiled into the library. Their licence texts follow.", both)
        self.assertIn("### Skia", both)
        self.assertIn("### HarfBuzz", both)
        crates.pop(("harfbuzz-sys", "0.6.1"))
        one = package.third_party_text(crates)
        self.assertIn("is compiled into the library. Its licence text follows.", one)
        self.assertNotIn("### HarfBuzz", one)


class XcframeworkTests(unittest.TestCase):
    def test_the_slices(self):
        slices = package.ios_slices(package.IOS_TARGETS)
        self.assertEqual(slices, {"device": ["aarch64-apple-ios"],
                                  "simulator": ["aarch64-apple-ios-sim", "x86_64-apple-ios"]})
        self.assertEqual(package.expected_xcframework(slices), {"": ["arm64"], "simulator": ["arm64", "x86_64"]})

    def test_the_command(self):
        self.assertEqual(package.create_xcframework_command(["d/libferroui.a", "s/libferroui.a"], "h", "o/FerroUI.xcframework"),
                         ["xcodebuild", "-create-xcframework",
                          "-library", "d/libferroui.a", "-headers", "h",
                          "-library", "s/libferroui.a", "-headers", "h",
                          "-output", "o/FerroUI.xcframework"])

    def test_the_info_of_a_good_xcframework(self):
        expected = package.expected_xcframework(package.ios_slices(package.IOS_TARGETS))
        self.assertEqual(package.xcframework_problems(INFO, expected), [])

    def test_the_info_of_a_wrong_xcframework(self):
        expected = package.expected_xcframework(package.ios_slices(package.IOS_TARGETS))
        device, simulator = (dict(library) for library in INFO["AvailableLibraries"])
        self.assertEqual(package.xcframework_problems({**INFO, "AvailableLibraries": [device]}, expected),
                         ["no simulator slice"])
        thin = {**simulator, "SupportedArchitectures": ["arm64"]}
        self.assertEqual(package.xcframework_problems({**INFO, "AvailableLibraries": [device, thin]}, expected),
                         ["the simulator slice has arm64, not arm64 x86_64"])
        renamed = {**device, "LibraryPath": "libferroui_capi.a"}
        self.assertEqual(package.xcframework_problems({**INFO, "AvailableLibraries": [renamed, simulator]}, expected),
                         ["ios-arm64: the library is libferroui_capi.a, not libferroui.a"])
        catalyst = {**simulator, "LibraryIdentifier": "ios-arm64-maccatalyst", "SupportedPlatformVariant": "maccatalyst"}
        self.assertEqual(package.xcframework_problems({**INFO, "AvailableLibraries": [device, simulator, catalyst]},
                                                      expected),
                         ["an unexpected slice: maccatalyst"])
        headless = {**device, "HeadersPath": None}
        self.assertEqual(package.xcframework_problems({**INFO, "AvailableLibraries": [headless, simulator]}, expected),
                         ["ios-arm64: no headers"])
        self.assertEqual(package.xcframework_problems({**INFO, "CFBundlePackageType": "FMWK"}, expected),
                         ["the package type is FMWK, not XFWK"])

    def test_the_ios_archive_is_a_zip(self):
        with tempfile.TemporaryDirectory() as out:
            name = "ferroui-capi-0.7.0-apple-ios"
            library = os.path.join(out, name, "FerroUI.xcframework", "ios-arm64", "libferroui.a")
            os.makedirs(os.path.dirname(library))
            with open(library, "w", encoding="utf-8") as file:
                file.write("a")
            archive = package.write_archive(out, os.path.join(out, name), name, "ios")
            self.assertEqual(os.path.basename(archive), name + ".zip")
            with zipfile.ZipFile(archive) as packed:
                self.assertEqual(packed.namelist(), [f"{name}/FerroUI.xcframework/ios-arm64/libferroui.a"])
            sha = open(archive + ".sha256", encoding="utf-8").read()
            self.assertTrue(sha.endswith(f"  {name}.zip\n"))

    def test_a_single_ios_target_is_not_packaged_alone(self):
        argv = sys.argv
        sys.argv = ["capi_package.py", "--out", "unused", "--target", "aarch64-apple-ios"]
        try:
            with self.assertRaises(SystemExit) as raised:
                package.main()
            self.assertIn("--xcframework", str(raised.exception))
        finally:
            sys.argv = argv


class WasmBrowserPackageTests(unittest.TestCase):
    def test_wasm_kind_and_file_names(self):
        self.assertEqual(package.kind("wasm32-unknown-emscripten"), "wasm")
        self.assertEqual(package.file_names("wasm"), ("libferroui_capi.a", None, None))

    def test_wasm_emcc_flags_include_required_browser_and_native_flags(self):
        flags = package.wasm_emcc_flags(["-lGL", "-sWASM_BINDGEN", "-lm"])
        self.assertIn("-fwasm-exceptions", flags)
        self.assertIn("-sWASM_BINDGEN", flags)
        self.assertIn("-sMODULARIZE", flags)
        self.assertIn("-sEXPORT_ES6", flags)
        self.assertIn("-sMAX_WEBGL_VERSION=2", flags)
        self.assertIn("-lGL", flags)
        self.assertIn("-lm", flags)
        self.assertEqual(flags.count("-sWASM_BINDGEN"), 1)

    def test_wasm_place_libraries_copies_only_static_archives(self):
        with tempfile.TemporaryDirectory() as tmp:
            full_dir = os.path.join(tmp, "full")
            os.makedirs(full_dir)
            with open(os.path.join(full_dir, "libferroui_capi.a"), "wb") as f:
                f.write(b"full-wasm")
            by_use = os.path.join(tmp, "by-use.a")
            with open(by_use, "wb") as f:
                f.write(b"by-use-wasm")
            lib_dir = os.path.join(tmp, "lib")
            os.makedirs(lib_dir)
            names = package.place_libraries("wasm", 1, full_dir, by_use, lib_dir)
            self.assertEqual(names, {"static": "libferroui.a", "by_use": "libferroui-by-use.a"})
            self.assertTrue(os.path.isfile(os.path.join(lib_dir, "libferroui.a")))
            self.assertTrue(os.path.isfile(os.path.join(lib_dir, "libferroui-by-use.a")))


if __name__ == "__main__":
    unittest.main()
