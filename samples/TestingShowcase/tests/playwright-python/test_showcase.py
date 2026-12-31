"""End-to-end Playwright for Python test suite driving FerroUI's TestingShowcase."""

from __future__ import annotations

import os
from pathlib import Path
import struct
import sys
import time

REPO_ROOT = Path(__file__).resolve().parents[4]
sys.path.insert(0, str(REPO_ROOT / "tools" / "testing" / "python"))

from playwright.sync_api import expect, sync_playwright  # noqa: E402
from ferroui_testing import (  # noqa: E402
    FerroApp,
    FerroBridge,
    connect_playwright,
    resolve_app_bin,
)

APP_BIN = Path(
    resolve_app_bin(
        "testing-showcase",
        os.environ.get("FERROUI_SHOWCASE_BIN"),
        cwd=REPO_ROOT,
    )
)


def _png_size(data: bytes) -> tuple[int, int]:
    assert data.startswith(b"\x89PNG\r\n\x1a\n") and len(data) >= 24, "expected valid PNG"
    return struct.unpack(">II", data[16:24])


def test_showcase_playwright_python() -> None:
    with sync_playwright() as p:
        with connect_playwright(
            p,
            app=APP_BIN,
            headless=True,
            sync_interval_ms=50,
            cwd=REPO_ROOT,
        ) as session:
            page = session.page
            console_messages: list[str] = []
            page.on("console", lambda msg: console_messages.append(msg.text))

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

            # 3. Filling, replacing, and clearing text boxes and password input (plus redaction check)
            name_input = page.get_by_placeholder("Enter your name...")
            name_input.fill("Alice")
            expect(page.get_by_test_id("GreetingText")).to_have_text("Hello, Alice!")
            name_input.fill("Grace")
            expect(page.get_by_test_id("GreetingText")).to_have_text("Hello, Grace!")
            name_input.clear()
            expect(name_input).to_have_value("")
            name_input.fill("Grace")
            expect(page.get_by_test_id("GreetingText")).to_have_text("Hello, Grace!")

            secret = page.get_by_placeholder("Enter secret...")
            expect(secret).to_have_attribute("type", "password")
            secret.fill("first-pass")
            expect(secret).to_have_value("first-pass")
            secret.fill("hunter2")
            expect(secret).to_have_value("hunter2")
            # Plaintext password must never be disclosed in FerroUI.getSnapshot
            snap_secret = session.get_snapshot()
            secret_node = next(
                (n for n in snap_secret.get("nodes", []) if n.get("testId") == "SecretInput"),
                None,
            )
            assert secret_node is not None and secret_node.get("isPassword") is True
            assert secret_node.get("value") != "hunter2" and secret_node.get("text") != "hunter2"
            secret.clear()
            expect(secret).to_have_value("")

            # 4. Checkbox (check + uncheck), tri-state CheckBox, ToggleButton, ReadOnly TextBox & RadioButton
            agree = page.get_by_role("checkbox", name="I agree to terms")
            agree.check()
            expect(agree).to_be_checked()
            agree.uncheck()
            expect(agree).not_to_be_checked()
            agree.check()
            expect(agree).to_be_checked()

            tri = page.get_by_test_id("TriStateCheck")
            expect(tri).to_have_attribute("aria-checked", "mixed")

            pin = page.get_by_role("button", name="Pin")
            expect(pin).to_have_attribute("aria-pressed", "false")
            pin.click()
            expect(pin).to_have_attribute("aria-pressed", "true")

            ro = page.get_by_test_id("ReadOnlyInput")
            expect(ro).to_have_attribute("aria-readonly", "true")
            expect(ro).to_have_value("Locked value")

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

            # 10. Emulation (color scheme + viewport resize verified in FerroUI snapshot)
            page.emulate_media(color_scheme="dark")
            snap_dark = session.get_snapshot()
            assert "dark" in str(snap_dark.get("themeVariant", "")).lower(), (
                f"expected Dark themeVariant after emulate_media, got {snap_dark.get('themeVariant')!r}"
            )
            page.emulate_media(color_scheme="light")
            snap_light = session.get_snapshot()
            assert "light" in str(snap_light.get("themeVariant", "")).lower(), (
                f"expected Light themeVariant after emulate_media, got {snap_light.get('themeVariant')!r}"
            )
            page.set_viewport_size({"width": 940, "height": 700})
            snap_resized = session.get_snapshot()
            assert abs(float(snap_resized.get("width", 0)) - 940.0) <= 2.0
            assert abs(float(snap_resized.get("height", 0)) - 700.0) <= 2.0

            # 11. Page.reload() resilience — projection & state survive reload cleanly
            page.reload()
            expect(
                page.get_by_role("heading", name="FerroUI Testing Showcase")
            ).to_be_visible()
            expect(page.get_by_test_id("CounterText")).to_have_text("Count: 4")

            # 12. Full-window and element-clipped native FerroUI screenshots (with dimension checks)
            full_png = page.screenshot()
            full_w, full_h = _png_size(full_png)
            assert full_w >= 900 and full_h >= 680, f"unexpected full PNG size {(full_w, full_h)}"
            elem_png = page.get_by_role("button", name="Increment").screenshot()
            elem_w, elem_h = _png_size(elem_png)
            assert 0 < elem_w < full_w and 0 < elem_h < full_h, (
                f"expected clipped button PNG smaller than full window, got {(elem_w, elem_h)} vs {(full_w, full_h)}"
            )

            # 13. FerroUI.* CDP extensions (custom actions, visualAudit, frameStats)
            session.invoke_action("showcase.set_counter", {"value": 99})
            expect(page.get_by_test_id("CounterText")).to_have_text("Count: 99")

            audit = session.visual_audit()
            assert isinstance(audit, dict) and isinstance(audit.get("findings"), list)
            stats = session.get_frame_stats()
            assert isinstance(stats, dict) and isinstance(stats.get("nodeId"), int)

            # 14. Application navigation + off-screen ScrollViewer scrollIntoViewIfNeeded
            page.goto("ferroui://tab/scroll")
            far_btn = page.get_by_role("button", name="Reach Bottom")
            far_btn.scroll_into_view_if_needed()
            far_btn.click()
            expect(page.get_by_test_id("ScrollStatusText")).to_have_text("Scroll action: reached")

            # 15. Navigate back and reset via ResetBtn click (verifying log_count & toggle reset too)
            page.goto("ferroui://tab/overview")
            page.get_by_role("button", name="Reset").click()
            expect(page.get_by_test_id("CounterText")).to_have_text("Count: 0")
            expect(page.get_by_test_id("RoleText")).to_have_text("Role: Engineer")
            expect(page.get_by_test_id("LogStatusText")).to_have_text("Logs: 0")
            expect(page.get_by_role("button", name="Pin")).to_have_attribute("aria-pressed", "false")


def test_bridge_upstream_and_sync_interval() -> None:
    """Verifies attaching `ferroui-auto bridge --upstream <url> --sync-ms 50` to an external app."""
    with FerroApp(APP_BIN, headless=True, cdp=True, cwd=REPO_ROOT) as app:
        assert app.cdp_url.startswith("http://"), f"failed to discover CDP URL, got {app.cdp_url!r}"
        with FerroBridge(upstream=app.cdp_url, sync_interval_ms=50, cwd=REPO_ROOT) as bridge:
            assert bridge.url == bridge.http_url
            with sync_playwright() as p:
                browser = p.chromium.connect_over_cdp(bridge.http_url)
                page = browser.contexts[0].pages[0]
                try:
                    page.get_by_role("button", name="Increment").click()
                    expect(page.get_by_test_id("CounterText")).to_have_text("Count: 1")
                finally:
                    browser.close()


if __name__ == "__main__":
    test_showcase_playwright_python()
    print("PASS: test_showcase_playwright_python")
    test_bridge_upstream_and_sync_interval()
    print("PASS: test_bridge_upstream_and_sync_interval")
