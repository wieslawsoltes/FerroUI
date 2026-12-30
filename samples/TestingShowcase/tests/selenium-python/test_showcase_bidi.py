"""End-to-end Selenium 4 W3C WebDriver BiDi test suite driving FerroUI's TestingShowcase."""

from __future__ import annotations

import base64
import os
from pathlib import Path
import sys

REPO_ROOT = Path(__file__).resolve().parents[4]
sys.path.insert(0, str(REPO_ROOT / "tools" / "testing" / "python"))

from selenium import webdriver  # noqa: E402
from selenium.webdriver.common.by import By  # noqa: E402
from selenium.webdriver.common.bidi.browsing_context import CssLocator  # noqa: E402
from ferroui_testing import FerroWebDriver, resolve_app_bin  # noqa: E402

APP_BIN = Path(
    resolve_app_bin(
        "testing-showcase",
        os.environ.get("FERROUI_SHOWCASE_BIN"),
        cwd=REPO_ROOT,
    )
)


def test_showcase_selenium_bidi() -> None:
    with FerroWebDriver(app=APP_BIN, headless=True, cwd=REPO_ROOT) as wd:
        options = webdriver.ChromeOptions()
        options.enable_bidi = True
        driver = webdriver.Remote(command_executor=wd.url, options=options)
        try:
            # Verify WebSocket BiDi browsingContext tree discovery
            contexts = driver.browsing_context.get_tree()
            assert len(contexts) >= 1
            ctx_id = contexts[0].context

            # Locate nodes through W3C WebDriver BiDi browsingContext.locateNodes
            located = driver.browsing_context.locate_nodes(
                ctx_id, CssLocator('StackPanel > Button[data-testid="IncrementBtn"]')
            )
            assert len(located) >= 1

            # Capture real PNG screenshot over BiDi browsingContext.captureScreenshot
            b64_png = driver.browsing_context.capture_screenshot(ctx_id)
            raw_png = base64.b64decode(b64_png)
            assert raw_png.startswith(b"\x89PNG\r\n\x1a\n")

            # Hybrid Classic + BiDi workflow on the same session
            driver.find_element(By.CSS_SELECTOR, '[data-testid="IncrementBtn"]').click()
            assert driver.find_element(By.CSS_SELECTOR, '[data-testid="CounterText"]').text == "Count: 1"

            # BiDi browsingContext.navigate with ferroui:// application route
            driver.browsing_context.navigate(ctx_id, "ferroui://tab/scroll")
            assert len(
                driver.browsing_context.locate_nodes(
                    ctx_id, CssLocator('[data-testid="FarActionBtn"]')
                )
            ) >= 1
            driver.browsing_context.navigate(ctx_id, "ferroui://tab/overview")
        finally:
            driver.quit()


if __name__ == "__main__":
    test_showcase_selenium_bidi()
    print("PASS: test_showcase_selenium_bidi")
