"""End-to-end Playwright for Python test suite driving FerroUI's TestingShowcase."""

from __future__ import annotations

import os
from pathlib import Path
import subprocess
import sys
import time

REPO_ROOT = Path(__file__).resolve().parents[4]
sys.path.insert(0, str(REPO_ROOT / "tools" / "testing" / "python"))

from playwright.sync_api import expect, sync_playwright  # noqa: E402
from ferroui_testing import FerroBridge  # noqa: E402

APP_BIN = Path(
    os.environ.get(
        "FERROUI_SHOWCASE_BIN",
        str(REPO_ROOT / "target" / "debug" / "testing-showcase"),
    )
)


def test_showcase_playwright_python() -> None:
    with FerroBridge(app=APP_BIN, headless=True, sync_interval_ms=50, cwd=REPO_ROOT) as bridge:
        with sync_playwright() as p:
            browser = p.chromium.connect_over_cdp(bridge.http_url)
            context = browser.contexts[0]
            page = context.pages[0]
            cdp = context.new_cdp_session(page)
            console_messages: list[str] = []
            page.on("console", lambda msg: console_messages.append(msg.text))
            try:
                # 1. Roles, headings, disabled state, and test IDs
                expect(
                    page.get_by_role("heading", name="FerroUI Testing Showcase")
                ).to_be_visible()
                expect(page.get_by_test_id("CounterText")).to_have_text("Count: 0")
                expect(page.get_by_role("button", name="Locked")).to_be_disabled()

                # 2. Clicking, hovering, and double-clicking buttons
                inc_btn = page.get_by_role("button", name="Increment")
                inc_btn.hover()
                inc_btn.click()
                inc_btn.click()
                expect(page.get_by_test_id("CounterText")).to_have_text("Count: 2")
                inc_btn.dblclick()
                expect(page.get_by_test_id("CounterText")).to_have_text("Count: 4")

                # 3. Filling text boxes and password input via placeholder
                page.get_by_placeholder("Enter your name...").fill("Grace")
                expect(page.get_by_test_id("GreetingText")).to_have_text("Hello, Grace!")

                secret = page.get_by_placeholder("Enter secret...")
                expect(secret).to_have_attribute("type", "password")
                secret.fill("hunter2")
                expect(secret).to_have_value("hunter2")

                # 4. Checkbox (check + uncheck) & RadioButton
                agree = page.get_by_role("checkbox", name="I agree to terms")
                agree.check()
                expect(agree).to_be_checked()
                agree.uncheck()
                expect(agree).not_to_be_checked()
                agree.check()
                expect(agree).to_be_checked()

                page.get_by_role("radio", name="Pro").click()
                expect(page.get_by_test_id("PlanText")).to_have_text("Plan: Pro")

                # 5. ToggleSwitch (WAI-ARIA switch role)
                page.get_by_role("switch", name="Dark Mode").click()
                expect(page.get_by_test_id("ThemeText")).to_have_text("Theme: Dark")

                # 6. Slider value synchronization
                slider = page.get_by_test_id("VolumeSlider")
                slider.fill("75")
                expect(page.get_by_test_id("VolumeText")).to_have_text("Volume: 75")

                # 7. ComboBox popup projection & option selection via PopupRoot pointer routing
                page.get_by_role("combobox", name="Role").click()
                designer = page.get_by_role("option", name="Designer")
                expect(designer).to_be_visible()
                designer.click()
                expect(page.get_by_test_id("RoleText")).to_have_text("Role: Designer")

                # 8. Console log forwarding from FerroUI Logger to Playwright page.on("console")
                page.get_by_role("button", name="Emit Log").click()
                expect(page.get_by_test_id("LogStatusText")).to_have_text("Logs: 1")
                deadline = time.monotonic() + 5.0
                while time.monotonic() < deadline and not any(
                    "Showcase log event #1" in m for m in console_messages
                ):
                    page.wait_for_timeout(50)
                assert any(
                    "Showcase log event #1" in m for m in console_messages
                ), f"expected FerroUI log in console messages, got {console_messages!r}"

                # 9. Keyboard shortcut
                page.keyboard.press("Control+k")
                expect(page.get_by_test_id("ShortcutText")).to_have_text("Shortcut: Ctrl+K")

                # 10. Emulation (color scheme verified in FerroUI snapshot + viewport resize)
                page.emulate_media(color_scheme="dark")
                snap_dark = cdp.send("FerroUI.getSnapshot")
                assert "dark" in str(snap_dark.get("themeVariant", "")).lower(), (
                    f"expected Dark themeVariant after emulate_media, got {snap_dark.get('themeVariant')!r}"
                )
                page.emulate_media(color_scheme="light")
                snap_light = cdp.send("FerroUI.getSnapshot")
                assert "light" in str(snap_light.get("themeVariant", "")).lower(), (
                    f"expected Light themeVariant after emulate_media, got {snap_light.get('themeVariant')!r}"
                )
                page.set_viewport_size({"width": 940, "height": 700})

                # 11. Page.reload() resilience — projection & state survive reload cleanly
                page.reload()
                expect(
                    page.get_by_role("heading", name="FerroUI Testing Showcase")
                ).to_be_visible()
                expect(page.get_by_test_id("CounterText")).to_have_text("Count: 4")

                # 12. Full-window and element-clipped native FerroUI screenshots
                full_png = page.screenshot()
                assert full_png.startswith(b"\x89PNG\r\n\x1a\n"), "expected valid PNG"
                elem_png = page.get_by_role("button", name="Increment").screenshot()
                assert elem_png.startswith(b"\x89PNG\r\n\x1a\n"), "expected clipped PNG"

                # 13. FerroUI.* CDP extensions (custom actions, visualAudit, frameStats)
                cdp.send("FerroUI.invokeAction", {"name": "showcase.set_counter", "args": {"value": 99}})
                expect(page.get_by_test_id("CounterText")).to_have_text("Count: 99")

                audit = cdp.send("FerroUI.visualAudit")
                assert isinstance(audit, dict)
                stats = cdp.send("FerroUI.getFrameStats")
                assert isinstance(stats, dict)

                # 14. Application navigation + off-screen ScrollViewer scrollIntoViewIfNeeded
                page.goto("ferroui://tab/scroll")
                far_btn = page.get_by_role("button", name="Reach Bottom")
                far_btn.scroll_into_view_if_needed()
                far_btn.click()
                expect(page.get_by_test_id("ScrollStatusText")).to_have_text("Scroll action: reached")

                # 15. Navigate back and reset via ResetBtn click
                page.goto("ferroui://tab/overview")
                page.get_by_role("button", name="Reset").click()
                expect(page.get_by_test_id("CounterText")).to_have_text("Count: 0")
                expect(page.get_by_test_id("RoleText")).to_have_text("Role: Engineer")
            finally:
                cdp.detach()
                browser.close()


def test_bridge_upstream_and_sync_interval() -> None:
    """Verifies attaching `ferroui-auto bridge --upstream <url> --sync-ms 50` to an external app."""
    env = os.environ.copy()
    env["FERROUI_CDP_PORT"] = "0"
    app = subprocess.Popen(
        [str(APP_BIN), "--headless"],
        cwd=str(REPO_ROOT),
        env=env,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        bufsize=1,
    )
    try:
        assert app.stdout is not None
        cdp_url = ""
        for line in app.stdout:
            if line.startswith("FERROUI_CDP_URL="):
                cdp_url = line.split("=", 1)[1].strip()
                break
        assert cdp_url.startswith("http://"), f"failed to discover CDP URL, got {cdp_url!r}"

        with FerroBridge(upstream=cdp_url, sync_interval_ms=50, cwd=REPO_ROOT) as bridge:
            with sync_playwright() as p:
                browser = p.chromium.connect_over_cdp(bridge.http_url)
                page = browser.contexts[0].pages[0]
                try:
                    page.get_by_role("button", name="Increment").click()
                    expect(page.get_by_test_id("CounterText")).to_have_text("Count: 1")
                finally:
                    browser.close()
    finally:
        app.terminate()
        try:
            app.wait(timeout=5)
        except subprocess.TimeoutExpired:
            app.kill()
            app.wait(timeout=2)


if __name__ == "__main__":
    test_showcase_playwright_python()
    print("PASS: test_showcase_playwright_python")
    test_bridge_upstream_and_sync_interval()
    print("PASS: test_bridge_upstream_and_sync_interval")
