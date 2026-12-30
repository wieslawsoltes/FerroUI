# `ferroui-testing` (Python)

Zero-dependency Python helper SDK for testing FerroUI applications with
**Playwright for Python**, **Selenium 4** (W3C Classic & WebDriver BiDi),
**Appium Python Client**, and **Robot Framework**.

## Playwright for Python

```python
from playwright.sync_api import sync_playwright, expect
from ferroui_testing import FerroBridge

with FerroBridge(app="./target/debug/testing-showcase", headless=True) as bridge:
    with sync_playwright() as p:
        browser = p.chromium.connect_over_cdp(bridge.http_url)
        page = browser.contexts[0].pages[0]
        page.get_by_role("button", name="Increment").click()
        expect(page.get_by_test_id("CounterText")).to_have_text("Count: 1")
        browser.close()
```

## Selenium 4 (Classic & W3C WebDriver BiDi)

```python
from selenium import webdriver
from selenium.webdriver.common.by import By
from ferroui_testing import FerroWebDriver

with FerroWebDriver(app="./target/debug/testing-showcase", headless=True) as wd:
    options = webdriver.ChromeOptions()
    options.set_capability("webSocketUrl", True)
    driver = webdriver.Remote(command_executor=wd.url, options=options)
    try:
        driver.find_element(By.CSS_SELECTOR, '[data-testid="IncrementBtn"]').click()
        assert driver.find_element(By.CSS_SELECTOR, '[data-testid="CounterText"]').text == "Count: 1"
    finally:
        driver.quit()
```
