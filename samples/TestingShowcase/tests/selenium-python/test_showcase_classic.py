"""End-to-end Selenium 4 W3C WebDriver Classic test suite driving FerroUI's TestingShowcase."""

from __future__ import annotations

import os
from pathlib import Path
import sys

REPO_ROOT = Path(__file__).resolve().parents[4]
sys.path.insert(0, str(REPO_ROOT / "tools" / "testing" / "python"))

from selenium.webdriver.common.by import By  # noqa: E402
from ferroui_testing import connect_selenium, resolve_app_bin  # noqa: E402

APP_BIN = Path(
    resolve_app_bin(
        "testing-showcase",
        os.environ.get("FERROUI_SHOWCASE_BIN"),
        cwd=REPO_ROOT,
    )
)


def test_showcase_selenium_classic() -> None:
    with connect_selenium(app=APP_BIN, headless=True, cwd=REPO_ROOT) as session:
        driver = session.driver
        assert driver.title == "FerroUI Testing Showcase"

        # CSS combinators & attribute locators (`StackPanel > Button`, `[data-testid=...]`, `:disabled`)
        inc_btn = driver.find_element(
            By.CSS_SELECTOR, 'StackPanel > Button[data-testid="IncrementBtn"]'
        )
        # Selenium 4 JS atoms (`is_displayed` & `get_attribute`) + relative `.//` XPath
        assert inc_btn.is_displayed(), "IncrementBtn should report is_displayed() == True"
        assert inc_btn.get_attribute("data-testid") == "IncrementBtn"
        assert inc_btn.get_attribute("aria-label") == "Increment"
        inc_xpath = driver.find_element(By.XPATH, ".//Button[@id='IncrementBtn']")
        assert inc_xpath.get_attribute("data-testid") == "IncrementBtn"

        inc_btn.click()
        inc_btn.click()
        counter = driver.find_element(By.CSS_SELECTOR, '[data-testid="CounterText"]')
        assert counter.text == "Count: 2", f"expected 'Count: 2', got {counter.text!r}"

        # Text input via send_keys & W3C DOM property readback
        name_input = driver.find_element(By.CSS_SELECTOR, '[data-testid="NameInput"]')
        name_input.clear()
        name_input.send_keys("Selenium")
        greeting = driver.find_element(By.CSS_SELECTOR, '[data-testid="GreetingText"]')
        assert greeting.text == "Hello, Selenium!", f"got {greeting.text!r}"
        assert name_input.get_property("value") == "Selenium"

        # Disabled state check via CSS :disabled pseudo-class
        locked = driver.find_element(By.CSS_SELECTOR, '[data-testid="DisabledBtn"]:disabled')
        assert not locked.is_enabled()

        # CheckBox toggle
        agree = driver.find_element(By.CSS_SELECTOR, '[data-testid="AgreeCheck"]')
        agree.click()
        assert agree.is_selected()

        # ToggleSwitch WAI-ARIA role
        dark = driver.find_element(By.CSS_SELECTOR, '[data-testid="DarkModeToggle"]')
        assert dark.aria_role == "switch", f"expected 'switch' role, got {dark.aria_role!r}"

        # Classic POST /url navigation using catalog.navigate (`header` / `url`)
        driver.get("ferroui://tab/scroll")
        assert driver.find_element(By.CSS_SELECTOR, '[data-testid="FarActionBtn"]') is not None
        driver.get("ferroui://tab/overview")

        # XML page source & PNG screenshot
        assert "<AppiumAUT>" in driver.page_source
        png = driver.get_screenshot_as_png()
        assert png.startswith(b"\x89PNG\r\n\x1a\n")

        # FerroUI execute_script helpers on SeleniumFerroSession
        audit = session.visual_audit()
        assert isinstance(audit.get("findings"), list)
        stats = session.get_frame_stats()
        assert isinstance(stats.get("window_id"), int)

        session.invoke_action("showcase.reset")
        assert driver.find_element(By.CSS_SELECTOR, '[data-testid="CounterText"]').text == "Count: 0"


if __name__ == "__main__":
    test_showcase_selenium_classic()
    print("PASS: test_showcase_selenium_classic")
