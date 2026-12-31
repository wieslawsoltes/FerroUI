#!/usr/bin/env python3
"""Multithreading invariants and documentation gate (docs/threading-architecture.md).

    python3 scripts/conventions/mt_gate.py [--root <repo>]

Verifies both:
1. Documentation completeness & link hygiene for `docs/threading-architecture.md` and `docs/ci.md`
   (every platform, every rendering backend, every invariant MT-1..MT-8, and every referenced
   repository path exists).
2. Source invariants MT-1 through MT-8 preventing multithreading regressions across browser
   service-worker COI isolation, worker-safe ProGPU prewarm, zero-warning SharedArrayBuffer
   probing, deferred early WebGPU acquisition, device-loss / off-worker guards, off-UI-thread
   async bitmap decoder parity across all 6 rendering backends, compositor Send / per-platform
   threading configs, and ProGPU browser per-thread/per-generation pipeline store isolation.

Runs in under a second with pure Python stdlib so every PR executes it in the `conventions` job.
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent

REQUIRED_DOC_BACKENDS = (
    "Skia",
    "ProGPU",
    "ProGPU.Rust",
    "Vello",
    "Quartz",
    "Direct2D",
)

REQUIRED_DOC_PLATFORMS = (
    "macOS",
    "iOS",
    "Win32",
    "WinUI",
    "X11",
    "Wayland",
    "Linux Framebuffer",
    "Android",
    "Browser",
    "Headless",
    "Host C ABI",
)

REQUIRED_INVARIANT_IDS = tuple(f"MT-{i}" for i in range(1, 9))

REQUIRED_DECODER_BACKEND_FILES = (
    ("Skia", "src/Skia/FerroUI.Skia.Core/platform_render_interface.rs"),
    ("ProGPU", "src/ProGPU/FerroUI.ProGPU/platform.rs"),
    ("ProGPU.Rust", "src/ProGPU/FerroUI.ProGPU.Rust/platform.rs"),
    ("Vello", "src/Vello/FerroUI.Vello/platform_render_interface.rs"),
    ("Quartz", "src/Quartz/FerroUI.Quartz/lib.rs"),
    ("Direct2D", "src/Windows/FerroUI.Direct2D/lib.rs"),
)

# Repository-relative prefixes checked inside backticks in docs/threading-architecture.md.
REPO_PATH_PREFIXES = ("src/", "scripts/", "docs/", ".github/")

BACKTICK_RE = re.compile(r"`([^`\n]+)`")


def _read(root: Path, rel: str, errors: list[str]) -> str | None:
    path = root / rel
    if not path.is_file():
        errors.append(f"[missing-file] required file not found: {rel}")
        return None
    return path.read_text(encoding="utf-8")


def _extract_js_function(source: str, name: str) -> str | None:
    """Extract the body of a top-level JS/TS function `name(...) { ... }` via brace counting."""
    match = re.search(rf"(?:async\s+)?function\s+{re.escape(name)}\s*\([^)]*\)[^{{]*\{{", source)
    if not match:
        return None
    start = match.start()
    depth = 0
    i = match.end() - 1
    in_str: str | None = None
    in_line_comment = False
    in_block_comment = False
    n = len(source)
    while i < n:
        ch = source[i]
        nxt = source[i + 1] if i + 1 < n else ""
        if in_line_comment:
            if ch == "\n":
                in_line_comment = False
        elif in_block_comment:
            if ch == "*" and nxt == "/":
                in_block_comment = False
                i += 1
        elif in_str is not None:
            if ch == "\\":
                i += 1
            elif ch == in_str:
                in_str = None
        else:
            if ch == "/" and nxt == "/":
                in_line_comment = True
                i += 1
            elif ch == "/" and nxt == "*":
                in_block_comment = True
                i += 1
            elif ch in ("'", '"', "`"):
                in_str = ch
            elif ch == "{":
                depth += 1
            elif ch == "}":
                depth -= 1
                if depth == 0:
                    return source[start : i + 1]
        i += 1
    return None


def _strip_js_comments(code: str) -> str:
    code = re.sub(r"/\*.*?\*/", "", code, flags=re.S)
    code = re.sub(r"//[^\n]*", "", code)
    return code


def _strip_rust_comments(code: str) -> str:
    code = re.sub(r"/\*.*?\*/", "", code, flags=re.S)
    code = re.sub(r"//[^\n]*", "", code)
    return code


def check_docs(root: Path, errors: list[str]) -> None:
    doc_rel = "docs/threading-architecture.md"
    doc = _read(root, doc_rel, errors)
    if doc is not None:
        for backend in REQUIRED_DOC_BACKENDS:
            if backend not in doc:
                errors.append(f"[MT-DOC] {doc_rel} must document rendering backend `{backend}`")
        for platform in REQUIRED_DOC_PLATFORMS:
            if platform not in doc:
                errors.append(f"[MT-DOC] {doc_rel} must document platform `{platform}`")
        for inv_id in REQUIRED_INVARIANT_IDS:
            if inv_id not in doc:
                errors.append(f"[MT-DOC] {doc_rel} must document invariant `{inv_id}`")
        for token in BACKTICK_RE.findall(doc):
            candidate = token.split("#", 1)[0].split(":", 1)[0].strip()
            if not candidate or "*" in candidate or "<" in candidate or " " in candidate:
                continue
            if candidate.startswith(REPO_PATH_PREFIXES):
                if not (root / candidate).exists():
                    errors.append(f"[MT-DOC] {doc_rel} references nonexistent path `{candidate}`")

    ci_doc = _read(root, "docs/ci.md", errors)
    if ci_doc is not None:
        if "mt_gate.py" not in ci_doc:
            errors.append("[MT-DOC] docs/ci.md must document `scripts/conventions/mt_gate.py`")
        if "mt_loader_unit.test.mjs" not in ci_doc:
            errors.append("[MT-DOC] docs/ci.md must document `scripts/browser/tests/mt_loader_unit.test.mjs`")


def check_mt1_coi_service_worker(root: Path, errors: list[str]) -> None:
    for rel in (
        "scripts/browser/threads/ferroui-loader.js",
        "scripts/browser/threads/ferroui-threads.js",
    ):
        text = _read(root, rel, errors)
        if text is None:
            continue
        wait_fn = _extract_js_function(text, "waitForServiceWorkerActive")
        if wait_fn is None:
            errors.append(f"[MT-1] {rel} must define waitForServiceWorkerActive(...) to wait for exact ?coi=1 activation")
        else:
            code = _strip_js_comments(wait_fn)
            if "scriptURL" not in code or '"activated"' not in code:
                errors.append(f"[MT-1] {rel} waitForServiceWorkerActive must verify worker.scriptURL and state === \"activated\"")
        if "await waitForServiceWorkerActive(" not in _strip_js_comments(text):
            errors.append(f"[MT-1] {rel} must await waitForServiceWorkerActive(...) after serviceWorker.register")

    loader = _read(root, "scripts/browser/threads/ferroui-loader.js", errors)
    if loader is not None:
        for fn_name in ("keep", "keepBytes"):
            fn = _extract_js_function(loader, fn_name)
            if fn is None:
                errors.append(f"[MT-1] ferroui-loader.js missing Cache Storage helper `{fn_name}`")
            elif '"cross-origin-resource-policy"' not in fn.lower():
                errors.append(f"[MT-1] ferroui-loader.js `{fn_name}` must set Cross-Origin-Resource-Policy: cross-origin on cached .wasm responses")

    ferroui_ts = _read(root, "src/Browser/FerroUI.Browser/webapp/modules/ferroui.ts", errors)
    if ferroui_ts is not None:
        reg_fn = _extract_js_function(ferroui_ts, "registerServiceWorker")
        if reg_fn is None:
            errors.append("[MT-1] ferroui.ts missing registerServiceWorker(...)")
        else:
            code = _strip_js_comments(reg_fn)
            for required in ("ferroui-modules", "getRegistration", '"coi"', 'searchParams.set("coi", "1")'):
                if required not in code:
                    errors.append(f"[MT-1] ferroui.ts registerServiceWorker must guard against COI downgrade (missing {required})")

    sw_ts = _read(root, "src/Browser/FerroUI.Browser/webapp/modules/ferroui-sw.ts", errors)
    if sw_ts is not None:
        sw_code = _strip_js_comments(sw_ts)
        for header in (
            "Cross-Origin-Opener-Policy",
            "Cross-Origin-Embedder-Policy",
            "Cross-Origin-Resource-Policy",
        ):
            if header not in sw_code:
                errors.append(f"[MT-1] ferroui-sw.ts must set `{header}` when isolating (?coi=1)")


def check_mt2_worker_safe_prewarm(root: Path, errors: list[str]) -> None:
    rel = "src/ProGPU/FerroUI.ProGPU/targets.rs"
    text = _read(root, rel, errors)
    if text is None:
        return
    code = _strip_rust_comments(text)
    if re.search(r"\bDispatcherTimer\b", code):
        errors.append(f"[MT-2] {rel} must not use DispatcherTimer (render worker has no UI Dispatcher)")
    if "fn schedule_idle_prewarm" not in code:
        errors.append(f"[MT-2] {rel} missing BrowserWebGpuRenderTarget::schedule_idle_prewarm")
    if "setTimeout" not in code or "clearTimeout" not in code:
        errors.append(f"[MT-2] {rel} must schedule/cancel browser idle prewarm via JS setTimeout/clearTimeout")


def check_mt3_zero_sab_warning(root: Path, errors: list[str]) -> None:
    rel = "scripts/browser/threads/ferroui-loader.js"
    text = _read(root, rel, errors)
    if text is None:
        return
    fn = _extract_js_function(text, "hasSharedMemory")
    if fn is None:
        errors.append(f"[MT-3] {rel} missing hasSharedMemory()")
        return
    code = _strip_js_comments(fn)
    if "WebAssembly.Memory" not in code or "shared: true" not in code:
        errors.append(f"[MT-3] {rel} hasSharedMemory() must probe shared WebAssembly.Memory")
    if ".buffer" in code:
        errors.append(f"[MT-3] {rel} hasSharedMemory() must NOT read `.buffer` (triggers Chrome DevTools SharedArrayBuffer issue)")


def check_mt4_deferred_early_webgpu(root: Path, errors: list[str]) -> None:
    rel = "scripts/browser/threads/ferroui-loader.js"
    text = _read(root, rel, errors)
    if text is None:
        return
    fn = _extract_js_function(text, "loadModule")
    if fn is None:
        errors.append(f"[MT-4] {rel} missing loadModule()")
        return
    code = _strip_js_comments(fn)
    # Must not call startEarlyWebGpu before siteModules() / module selection.
    site_pos = code.find("siteModules()")
    early_pos = code.find("startEarlyWebGpu()")
    if early_pos != -1 and site_pos != -1 and early_pos < site_pos:
        errors.append(f"[MT-4] {rel} loadModule() must defer startEarlyWebGpu() until after module selection")
    if "shouldKeepEarlyWebGpuForThreaded()" not in code or "discardEarlyWebGpu()" not in code:
        errors.append(f"[MT-4] {rel} loadModule() must discard main-thread early WebGPU when threaded worker renders")


def check_mt5_device_loss_and_bridge_guard(root: Path, errors: list[str]) -> None:
    targets = _read(root, "src/ProGPU/FerroUI.ProGPU/targets.rs", errors)
    if targets is not None:
        code = _strip_rust_comments(targets)
        if ".mark_lost()" not in code:
            errors.append("[MT-5] src/ProGPU/FerroUI.ProGPU/targets.rs must propagate device loss via mark_lost()")
        if "progpu_native_browser_bridge_is_ready()" not in code:
            errors.append("[MT-5] src/ProGPU/FerroUI.ProGPU/targets.rs must check progpu_native_browser_bridge_is_ready()")

    bitmap = _read(root, "src/ProGPU/FerroUI.ProGPU/bitmap.rs", errors)
    if bitmap is not None:
        code = _strip_rust_comments(bitmap)
        if "progpu_native_browser_bridge_is_ready()" not in code:
            errors.append("[MT-5] src/ProGPU/FerroUI.ProGPU/bitmap.rs must guard off-worker RTB drawing with progpu_native_browser_bridge_is_ready()")


def check_mt6_async_bitmap_decoder_parity(root: Path, errors: list[str]) -> None:
    for backend, rel in REQUIRED_DECODER_BACKEND_FILES:
        text = _read(root, rel, errors)
        if text is None:
            continue
        code = _strip_rust_comments(text)
        if "set_backend_bitmap_decoder(" not in code:
            errors.append(f"[MT-6] {backend} ({rel}) must register set_backend_bitmap_decoder(...) for off-UI-thread async image decoding")


def check_mt7_compositor_and_platform_models(root: Path, errors: list[str]) -> None:
    batch = _read(root, "src/FerroUI.Compositor/transport/batch.rs", errors)
    if batch is not None:
        code = _strip_rust_comments(batch)
        if "sent::<CommittedBatch>()" not in code and not re.search(r"CommittedBatch.*:\s*Send", code):
            errors.append("[MT-7] src/FerroUI.Compositor/transport/batch.rs must keep the compile-time CommittedBatch: Send assertion")

    browser = _read(root, "src/FerroUI.Platform.Integration/browser.rs", errors)
    if browser is not None and "Compositor::with_render_thread" not in _strip_rust_comments(browser):
        errors.append("[MT-7] src/FerroUI.Platform.Integration/browser.rs must construct Compositor::with_render_thread when render_on_worker is enabled")

    wayland = _read(root, "src/FerroUI.Platform.Integration/wayland.rs", errors)
    if wayland is not None and "Compositor::with_render_thread" not in _strip_rust_comments(wayland):
        errors.append("[MT-7] src/FerroUI.Platform.Integration/wayland.rs must construct Compositor::with_render_thread")

    expected_sync_flag = (
        ("src/FerroUI.Platform.Integration/macos.rs", "true"),
        ("src/FerroUI.Platform.Integration/ios.rs", "true"),
        ("src/FerroUI.Platform.Integration/win32.rs", "false"),
        ("src/FerroUI.Platform.Integration/x11.rs", "false"),
        ("src/FerroUI.Platform.Integration/android.rs", "false"),
        ("src/FerroUI.Platform.Integration/linuxframebuffer.rs", "false"),
        ("src/FerroUI.Platform.Integration/headless.rs", "false"),
    )
    for rel, expected in expected_sync_flag:
        text = _read(root, rel, errors)
        if text is None:
            continue
        code = _strip_rust_comments(text)
        if not re.search(rf"Compositor::new\([^;]*,\s*{expected}\s*\)", code):
            errors.append(
                f"[MT-7] {rel} expected Compositor::new(..., {expected}) matching docs/threading-architecture.md"
            )


def check_mt8_progpu_submodule_pipeline_store(root: Path, errors: list[str]) -> None:
    rel = "third_party/ProGPU/src/ProGPU.Native/src/Backend/progpu_native_pipeline_cache.hpp"
    path = root / rel
    if not path.is_file():
        # Submodule may not be checked out in lightweight local runs; CI checks out submodules: true.
        return
    code = _strip_rust_comments(path.read_text(encoding="utf-8"))
    if "PROGPU_NATIVE_BROWSER_BRIDGE" not in code:
        errors.append(f"[MT-8] {rel} missing PROGPU_NATIVE_BROWSER_BRIDGE guard for device_pipeline_store")
    if "thread_local" not in code:
        errors.append(f"[MT-8] {rel} must isolate browser device_pipeline_store with thread_local storage")
    if "progpu_native_browser_bridge_generation" not in code:
        errors.append(f"[MT-8] {rel} must key and guard browser device_pipeline_store by progpu_native_browser_bridge_generation")


def run_all_checks(root: Path) -> list[str]:
    errors: list[str] = []
    check_docs(root, errors)
    check_mt1_coi_service_worker(root, errors)
    check_mt2_worker_safe_prewarm(root, errors)
    check_mt3_zero_sab_warning(root, errors)
    check_mt4_deferred_early_webgpu(root, errors)
    check_mt5_device_loss_and_bridge_guard(root, errors)
    check_mt6_async_bitmap_decoder_parity(root, errors)
    check_mt7_compositor_and_platform_models(root, errors)
    check_mt8_progpu_submodule_pipeline_store(root, errors)
    return errors


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Verify FerroUI multithreading documentation and source invariants.")
    parser.add_argument("--root", type=Path, default=ROOT, help="Repository root directory")
    args = parser.parse_args(argv)
    errors = run_all_checks(args.root.resolve())
    if errors:
        for err in errors:
            print(f"::error::{err}", file=sys.stderr)
        print(f"[mt-gate] FAILED ({len(errors)} violation(s))", file=sys.stderr)
        return 1
    submodule_checked = (args.root.resolve() / "third_party/ProGPU/src/ProGPU.Native/src/Backend/progpu_native_pipeline_cache.hpp").is_file()
    sub_note = "including ProGPU submodule MT-8" if submodule_checked else "ProGPU submodule absent (MT-8 skipped)"
    print(f"[mt-gate] OK: docs/threading-architecture.md + MT-1..MT-8 invariants verified ({sub_note})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
