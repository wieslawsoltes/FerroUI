"""Unit tests for scripts/conventions/mt_gate.py (MT-DOC and MT-1..MT-8)."""

import shutil
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import mt_gate  # noqa: E402

REPO_ROOT = Path(__file__).resolve().parent.parent.parent

REQUIRED_FIXTURE_FILES = (
    "docs/threading-architecture.md",
    "docs/ci.md",
    "scripts/browser/threads/ferroui-loader.js",
    "scripts/browser/threads/ferroui-threads.js",
    "src/Browser/FerroUI.Browser/webapp/modules/ferroui.ts",
    "src/Browser/FerroUI.Browser/webapp/modules/ferroui-sw.ts",
    "src/ProGPU/FerroUI.ProGPU/targets.rs",
    "src/ProGPU/FerroUI.ProGPU/bitmap.rs",
    "src/ProGPU/FerroUI.ProGPU/platform.rs",
    "src/ProGPU/FerroUI.ProGPU.Rust/platform.rs",
    "src/Skia/FerroUI.Skia.Core/platform_render_interface.rs",
    "src/Vello/FerroUI.Vello/platform_render_interface.rs",
    "src/Quartz/FerroUI.Quartz/lib.rs",
    "src/Windows/FerroUI.Direct2D/lib.rs",
    "src/FerroUI.Compositor/transport/batch.rs",
    "src/FerroUI.Platform.Integration/browser.rs",
    "src/FerroUI.Platform.Integration/wayland.rs",
    "src/FerroUI.Platform.Integration/macos.rs",
    "src/FerroUI.Platform.Integration/ios.rs",
    "src/FerroUI.Platform.Integration/win32.rs",
    "src/FerroUI.Platform.Integration/x11.rs",
    "src/FerroUI.Platform.Integration/android.rs",
    "src/FerroUI.Platform.Integration/linuxframebuffer.rs",
    "src/FerroUI.Platform.Integration/headless.rs",
)


def _make_minimal_repo(tmp: Path) -> Path:
    """Copy the files mt_gate inspects and stub referenced doc paths."""
    for rel in REQUIRED_FIXTURE_FILES:
        src = REPO_ROOT / rel
        dst = tmp / rel
        dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(src, dst)
    # Stub all backticked repo paths referenced in docs/threading-architecture.md so MT-DOC passes cleanly.
    doc = (tmp / "docs/threading-architecture.md").read_text(encoding="utf-8")
    for token in mt_gate.BACKTICK_RE.findall(doc):
        candidate = token.split("#", 1)[0].split(":", 1)[0].strip()
        if candidate.startswith(mt_gate.REPO_PATH_PREFIXES) and "*" not in candidate and "<" not in candidate and " " not in candidate:
            target = tmp / candidate
            if not target.exists():
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_text("// stub\n", encoding="utf-8")
    return tmp


class MtGateTests(unittest.TestCase):
    def test_live_repository_passes(self):
        errors = mt_gate.run_all_checks(REPO_ROOT)
        self.assertEqual(errors, [], f"Live repository failed mt_gate: {errors}")

    def test_catches_stale_doc_path_and_missing_backend(self):
        with tempfile.TemporaryDirectory() as d:
            root = _make_minimal_repo(Path(d))
            doc = root / "docs/threading-architecture.md"
            text = doc.read_text(encoding="utf-8")
            doc.write_text(
                text.replace("Direct2D", "RemovedBackend") + "\nSee `src/nonexistent/file.rs`.\n",
                encoding="utf-8",
            )
            errors = mt_gate.run_all_checks(root)
            self.assertTrue(any("Direct2D" in e for e in errors), errors)
            self.assertTrue(any("src/nonexistent/file.rs" in e for e in errors), errors)

    def test_catches_mt1_sw_downgrade_and_missing_corp(self):
        with tempfile.TemporaryDirectory() as d:
            root = _make_minimal_repo(Path(d))
            ts = root / "src/Browser/FerroUI.Browser/webapp/modules/ferroui.ts"
            ts.write_text(
                "async function registerServiceWorker(path: string, scope: string | undefined) {\n"
                "  await navigator.serviceWorker.register(path, scope ? { scope } : undefined);\n"
                "}\n",
                encoding="utf-8",
            )
            loader = root / "scripts/browser/threads/ferroui-loader.js"
            loader.write_text(
                loader.read_text(encoding="utf-8").replace('"cross-origin-resource-policy": "cross-origin",', ""),
                encoding="utf-8",
            )
            errors = mt_gate.run_all_checks(root)
            self.assertTrue(any("[MT-1]" in e and "ferroui.ts" in e for e in errors), errors)
            self.assertTrue(any("[MT-1]" in e and "keep" in e for e in errors), errors)

    def test_catches_mt2_dispatcher_timer_in_browser_progpu(self):
        with tempfile.TemporaryDirectory() as d:
            root = _make_minimal_repo(Path(d))
            targets = root / "src/ProGPU/FerroUI.ProGPU/targets.rs"
            targets.write_text(
                targets.read_text(encoding="utf-8") + "\nfn bad() { let _ = DispatcherTimer::new(); }\n",
                encoding="utf-8",
            )
            errors = mt_gate.run_all_checks(root)
            self.assertTrue(any("[MT-2]" in e and "DispatcherTimer" in e for e in errors), errors)

    def test_catches_mt3_sab_buffer_read(self):
        with tempfile.TemporaryDirectory() as d:
            root = _make_minimal_repo(Path(d))
            loader = root / "scripts/browser/threads/ferroui-loader.js"
            loader.write_text(
                loader.read_text(encoding="utf-8").replace(
                    "new WebAssembly.Memory({ initial: 1, maximum: 1, shared: true });",
                    "return new WebAssembly.Memory({ initial: 1, maximum: 1, shared: true }).buffer instanceof SharedArrayBuffer;",
                ),
                encoding="utf-8",
            )
            errors = mt_gate.run_all_checks(root)
            self.assertTrue(any("[MT-3]" in e and ".buffer" in e for e in errors), errors)

    def test_catches_mt4_unconditional_early_webgpu(self):
        with tempfile.TemporaryDirectory() as d:
            root = _make_minimal_repo(Path(d))
            loader = root / "scripts/browser/threads/ferroui-loader.js"
            loader.write_text(
                loader.read_text(encoding="utf-8").replace(
                    "const siteBase = resolveBase(base);",
                    "startEarlyWebGpu();\n    const siteBase = resolveBase(base);",
                ),
                encoding="utf-8",
            )
            errors = mt_gate.run_all_checks(root)
            self.assertTrue(any("[MT-4]" in e for e in errors), errors)

    def test_catches_mt5_missing_bridge_guard(self):
        with tempfile.TemporaryDirectory() as d:
            root = _make_minimal_repo(Path(d))
            bitmap = root / "src/ProGPU/FerroUI.ProGPU/bitmap.rs"
            bitmap.write_text(
                bitmap.read_text(encoding="utf-8").replace("progpu_native_browser_bridge_is_ready()", "1"),
                encoding="utf-8",
            )
            errors = mt_gate.run_all_checks(root)
            self.assertTrue(any("[MT-5]" in e and "bitmap.rs" in e for e in errors), errors)

    def test_catches_mt6_missing_backend_bitmap_decoder(self):
        with tempfile.TemporaryDirectory() as d:
            root = _make_minimal_repo(Path(d))
            plat = root / "src/ProGPU/FerroUI.ProGPU/platform.rs"
            plat.write_text(
                plat.read_text(encoding="utf-8").replace("set_backend_bitmap_decoder(&BITMAP_DECODER);", ""),
                encoding="utf-8",
            )
            errors = mt_gate.run_all_checks(root)
            self.assertTrue(any("[MT-6]" in e and "ProGPU" in e for e in errors), errors)

    def test_catches_mt7_platform_sync_commit_drift(self):
        with tempfile.TemporaryDirectory() as d:
            root = _make_minimal_repo(Path(d))
            macos = root / "src/FerroUI.Platform.Integration/macos.rs"
            macos.write_text(
                macos.read_text(encoding="utf-8").replace(
                    "Compositor::new(platform.platform_graphics(), true)",
                    "Compositor::new(platform.platform_graphics(), false)",
                ),
                encoding="utf-8",
            )
            errors = mt_gate.run_all_checks(root)
            self.assertTrue(any("[MT-7]" in e and "macos.rs" in e for e in errors), errors)

    def test_catches_mt8_progpu_pipeline_store_regression(self):
        with tempfile.TemporaryDirectory() as d:
            root = _make_minimal_repo(Path(d))
            hdr = root / "third_party/ProGPU/src/ProGPU.Native/src/Backend/progpu_native_pipeline_cache.hpp"
            hdr.parent.mkdir(parents=True, exist_ok=True)
            hdr.write_text("class device_pipeline_store { /* global map without thread_local */ };\n", encoding="utf-8")
            errors = mt_gate.run_all_checks(root)
            self.assertTrue(any("[MT-8]" in e for e in errors), errors)


if __name__ == "__main__":
    unittest.main()
