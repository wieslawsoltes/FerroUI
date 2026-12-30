"""End-to-end Selenium 4 W3C WebDriver Classic test suite driving FerroUI's TestingShowcase."""

from __future__ import annotations

import os
from pathlib import Path
import sys

REPO_ROOT = Path(__file__).resolve().parents[4]
sys.path.insert(0, str(REPO_ROOT / "tools" / "testing" / "python"))

from selenium import webdriver  # noqa: E402
from selenium.webdriver.common.by import By  # noqa: E402
from ferroui_testing import FerroWebDriver  # noqa: E402

APP_BIN = Path(
    os.environ.get(
        "FERROUI_SHOWCASE_BIN",
        str(REPO_ROOT / "target" / "debug" / "testing-showcase"),
    )
)


def test_showcase_selenium_classic() -> None:
    with FerroWebDriver(app=APP_BIN, headless=True, cwd=REPO_ROOT) as wd:
        options = webdriver.ChromeOptions()
        driver = webdriver.Remote(command_executor=wd.url, options=options)
        try:
            assert driver.title == "FerroUI Testing Showcase"

            # CSS attribute locators ([data-testid=...], [role=...], [aria-label=...])
            inc_btn = driver.find_element(By.CSS_SELECTOR, '[data-testid="IncrementBtn"]')
            inc_btn.click()
            inc_btn.click()
            counter = driver.find_element(By.CSS_SELECTOR, '[data-testid="CounterText"]')
            assert counter.text == "Count: 2", f"expected 'Count: 2', got {counter.text!r}"

            # Text input via send_keys
            name_input = driver.find_element(By.CSS_SELECTOR, '[data-testid="NameInput"]')
            name_input.clear()
            name_input.send_keys("Selenium")
            greeting = driver.find_element(By.CSS_SELECTOR, '[data-testid="GreetingText"]')
            assert greeting.text == "Hello, Selenium!", f"got {greeting.text!r}"

            # Disabled state check
            locked = driver.find_element(By.CSS_SELECTOR, '[data-testid="DisabledBtn"]')
            assert not locked.is_enabled()

            # CheckBox toggle
            agree = driver.find_element(By.CSS_SELECTOR, '[data-testid="AgreeCheck"]')
            agree.click()
            assert agree.is_selected()

            # XML page source & PNG screenshot
            assert "<AppiumAUT>" in driver.page_source
            png = driver.get_screenshot_as_png()
            assert png.startswith(b"\x89PNG\r\n\x1a\n")

            # Custom action via W3C / Appium execute_script
            driver.execute_script("ferroui: invokeAction", {"name": "showcase.reset", "args": {}})
            assert driver.find_element(By.CSS_SELECTOR, '[data-testid="CounterText"]').text == "Count: 0"
        finally:
            driver.quit()


if __name__ == "__main__":
    test_showcase_selenium_classic()
    print("PASS: test_showcase_selenium_classic")
