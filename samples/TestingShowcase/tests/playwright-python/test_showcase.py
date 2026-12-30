"""End-to-end Playwright for Python test suite driving FerroUI's TestingShowcase."""

from __future__ import annotations

import os
from pathlib import Path
import sys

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
    with FerroBridge(app=APP_BIN, headless=True, cwd=REPO_ROOT) as bridge:
        with sync_playwright() as p:
            browser = p.chromium.connect_over_cdp(bridge.http_url)
            context = browser.contexts[0]
            page = context.pages[0]
            cdp = context.new_cdp_session(page)
            try:
                # 1. Roles, headings, disabled state, and test IDs
                expect(
                    page.get_by_role("heading", name="FerroUI Testing Showcase")
                ).to_be_visible()
                expect(page.get_by_test_id("CounterText")).to_have_text("Count: 0")
                expect(page.get_by_role("button", name="Locked")).to_be_disabled()

                # 2. Clicking buttons
                page.get_by_role("button", name="Increment").click()
                page.get_by_role("button", name="Increment").click()
                expect(page.get_by_test_id("CounterText")).to_have_text("Count: 2")

                # 3. Filling text boxes via placeholder
                page.get_by_placeholder("Enter your name...").fill("Grace")
                expect(page.get_by_test_id("GreetingText")).to_have_text("Hello, Grace!")

                # 4. Checkbox & RadioButton
                agree = page.get_by_role("checkbox", name="I agree to terms")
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

                # 7. Keyboard shortcut
                page.keyboard.press("Control+k")
                expect(page.get_by_test_id("ShortcutText")).to_have_text("Shortcut: Ctrl+K")

                # 8. Emulation & Viewport resize
                page.emulate_media(color_scheme="dark")
                page.set_viewport_size({"width": 940, "height": 700})

                # 9. Full-window and element-clipped native FerroUI screenshots
                full_png = page.screenshot()
                assert full_png.startswith(b"\x89PNG\r\n\x1a\n"), "expected valid PNG"
                elem_png = page.get_by_role("button", name="Increment").screenshot()
                assert elem_png.startswith(b"\x89PNG\r\n\x1a\n"), "expected clipped PNG"

                # 10. FerroUI.* CDP extensions (custom actions, visualAudit, frameStats)
                cdp.send("FerroUI.invokeAction", {"name": "showcase.set_counter", "args": {"value": 99}})
                expect(page.get_by_test_id("CounterText")).to_have_text("Count: 99")

                audit = cdp.send("FerroUI.visualAudit")
                assert isinstance(audit, dict)
                stats = cdp.send("FerroUI.getFrameStats")
                assert isinstance(stats, dict)

                # 11. Application navigation + off-screen ScrollViewer scrollIntoViewIfNeeded
                page.goto("ferroui://tab/scroll")
                far_btn = page.get_by_role("button", name="Reach Bottom")
                far_btn.scroll_into_view_if_needed()
                far_btn.click()
                expect(page.get_by_test_id("ScrollStatusText")).to_have_text("Scroll action: reached")

                # 12. Reset custom action
                cdp.send("FerroUI.invokeAction", {"name": "showcase.reset", "args": {}})
                expect(page.get_by_test_id("CounterText")).to_have_text("Count: 0")
            finally:
                cdp.detach()
                browser.close()


if __name__ == "__main__":
    test_showcase_playwright_python()
    print("PASS: test_showcase_playwright_python")
