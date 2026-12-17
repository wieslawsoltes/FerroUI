#!/usr/bin/env python3
"""Unit tests for scripts/capi/generate_reference_docs.py (#2106)."""

from __future__ import annotations

import json
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT_DIR = Path(__file__).resolve().parent
if str(SCRIPT_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIR))

import c_model_v2 as cm2  # noqa: E402
import generate_reference_docs as refdocs  # noqa: E402

ROOT = SCRIPT_DIR.parent.parent


class ReferenceDocsUnitTests(unittest.TestCase):
    def test_extract_rust_path_and_full_model_loading(self):
        self.assertEqual(
            refdocs.extract_rust_path("Calls `ferroui_controls::Button::set_click_mode`. UI thread only."),
            "ferroui_controls::Button::set_click_mode",
        )
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp) / "ferroui_controls.json"
            p.write_text(
                json.dumps(
                    {
                        "crate": "ferroui_controls",
                        "items": [
                            {
                                "kind": "method",
                                "name": "set_click_mode",
                                "path": "ferroui_controls::Button::set_click_mode",
                                "paths": ["ferroui_controls::button::Button::set_click_mode"],
                                "thread": "ui",
                                "doc": "Sets when the Click event fires.",
                                "location": "button.rs",
                                "cfg": "",
                                "features": [],
                                "deprecated": False,
                            }
                        ],
                    }
                ),
                encoding="utf-8",
            )
            idx = refdocs.load_full_model(Path(tmp))
            self.assertIn("ferroui_controls::Button::set_click_mode", idx)
            self.assertIn("ferroui_controls::button::Button::set_click_mode", idx)
            self.assertEqual(idx["ferroui_controls::Button::set_click_mode"].doc, "Sets when the Click event fires.")

    def test_classify_memory_shapes_threading_and_ownership(self):
        hdr = cm2.parse_header(
            """
            // Calls `ferroui_base::BidiAlgorithm::is_left_to_right_text`. Any thread.
            FerroStatus ferro_bidi_algorithm_is_left_to_right_text(const uint16_t* text, int64_t text_count, bool* out);

            // Calls `ferroui_base::ColorMatrix::apply_to_rgba8`. Any thread.
            FerroStatus ferro_color_matrix_apply_to_rgba8(const FerroBaseColorMatrix* this, int32_t mode, uint8_t* pixels, int64_t pixels_count);

            // Calls `ferroui_base::SharpenEffect::kernel`. Any thread.
            FerroStatus ferro_sharpen_effect_kernel(const FerroBaseSharpenEffect* this, float* buffer, int64_t capacity, int64_t* count);

            // Calls `ferroui_base::SharpenEffect::kernel`. Any thread.
            FerroStatus ferro_sharpen_effect_kernel_view(const FerroBaseSharpenEffect* this, FerroSlice* out);

            // Calls `ferroui_controls::Button::click`. UI thread only.
            FerroStatus ferro_button_subscribe_click(FerroHandle object, FerroEventDataFn function, void* user_data, FerroReleaseFn release, int64_t* subscription);
            """,
            area="test",
        )
        by_name = {f.name: f for f in hdr.functions}

        self.assertIn("Borrowed slice in", refdocs.classify_memory_shape(by_name["ferro_bidi_algorithm_is_left_to_right_text"]))
        self.assertEqual(refdocs.classify_threading(by_name["ferro_bidi_algorithm_is_left_to_right_text"], None), "Any thread")

        self.assertIn("In-place mutable buffer", refdocs.classify_memory_shape(by_name["ferro_color_matrix_apply_to_rgba8"]))
        self.assertIn("mutated in place", refdocs.classify_ownership(by_name["ferro_color_matrix_apply_to_rgba8"]))

        self.assertIn("Caller-buffer sequence out", refdocs.classify_memory_shape(by_name["ferro_sharpen_effect_kernel"]))

        self.assertIn("Zero-copy FerroSlice view", refdocs.classify_memory_shape(by_name["ferro_sharpen_effect_kernel_view"]))
        self.assertIn("ferro_slice_release", refdocs.classify_ownership(by_name["ferro_sharpen_effect_kernel_view"]))

        sub = by_name["ferro_button_subscribe_click"]
        self.assertEqual(refdocs.classify_threading(sub, None), "UI thread only")
        self.assertIn("Callback / event", refdocs.classify_memory_shape(sub))
        self.assertIn("release(user_data)", refdocs.classify_ownership(sub))

        examples = refdocs.render_multilang_examples(sub, is_core=False)
        for lang in refdocs.LANGUAGES:
            self.assertIn(lang, examples)
            self.assertIn("ferro_button_subscribe_click", examples[lang])

    def test_generate_single_area_and_check_mode(self):
        with tempfile.TemporaryDirectory() as tmp:
            out_dir = Path(tmp) / "site"
            ok, summary = refdocs.generate_reference(
                root=ROOT,
                full_model_dir=None,
                out_dir=out_dir,
                index_out=None,
                only_area="controls",
                check=False,
            )
            self.assertTrue(ok)
            self.assertEqual(summary["areas"], 1)
            self.assertGreater(summary["generated_functions"], 1000)
            self.assertTrue((out_dir / "index.md").is_file())
            self.assertTrue((out_dir / "core.md").is_file())
            self.assertTrue((out_dir / "manifest.json").is_file())
            controls_md = (out_dir / "areas" / "controls.md").read_text(encoding="utf-8")
            self.assertIn("ferro_border_set_border_thickness", controls_md)
            self.assertIn("**C++**", controls_md)
            self.assertIn("**Osprey**", controls_md)
            self.assertIn("**Zig**", controls_md)
            self.assertIn("Threading:", controls_md)
            self.assertIn("Ownership:", controls_md)
            self.assertIn("Memory-sharing shape:", controls_md)
            core_md = (out_dir / "core.md").read_text(encoding="utf-8")
            self.assertIn("## Callback Tables", core_md)
            self.assertIn("FerroApi", core_md)
            self.assertIn("## Callback Signatures", core_md)
            self.assertIn("FerroEventDataFn", core_md)
            self.assertIn("FerroReleaseFn", core_md)
            manifest = json.loads((out_dir / "manifest.json").read_text(encoding="utf-8"))
            self.assertGreaterEqual(manifest["core"]["callback_typedefs"], 25)

    def test_committed_reference_index_is_up_to_date(self):
        ok, summary = refdocs.generate_reference(
            root=ROOT,
            full_model_dir=None,
            out_dir=None,
            index_out=ROOT / "docs" / "c-abi-reference.md",
            check=True,
        )
        self.assertTrue(
            ok,
            "docs/c-abi-reference.md is stale; regenerate with python3 scripts/capi/generate_reference_docs.py",
        )
        self.assertGreaterEqual(summary["areas"], 140)
        self.assertGreater(summary["generated_functions"], 30000)


if __name__ == "__main__":
    unittest.main()
