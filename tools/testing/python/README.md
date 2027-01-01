# `ferroui-testing` (Python)

Zero-dependency Python helper SDK for testing FerroUI applications with
**Playwright for Python**, **Selenium 4** (W3C Classic & WebDriver BiDi),
**Appium Python Client**, and **Robot Framework**.

## Playwright for Python

```python
from playwright.sync_api import sync_playwright, expect
from ferroui_testing import connect_playwright

with sync_playwright() as p:
    with connect_playwright(p, app="./target/debug/testing-showcase", headless=True) as session:
        session.page.get_by_role("button", name="Increment").click()
        expect(session.page.get_by_test_id("CounterText")).to_have_text("Count: 1")
        session.invoke_action("showcase.reset")
```

## Selenium 4 (Classic & W3C WebDriver BiDi)

```python
from selenium.webdriver.common.by import By
from ferroui_testing import connect_selenium

with connect_selenium(app="./target/debug/testing-showcase", headless=True, bidi=True) as session:
    session.driver.find_element(By.CSS_SELECTOR, '[data-testid="IncrementBtn"]').click()
    assert session.driver.find_element(By.CSS_SELECTOR, '[data-testid="CounterText"]').text == "Count: 1"
    audit = session.visual_audit()
```

## Appium 2/3

```python
from ferroui_testing import connect_appium

with connect_appium(app="./target/debug/testing-showcase", headless=True) as session:
    session.driver.find_element("accessibility id", "IncrementBtn").click()
    assert session.driver.find_element("accessibility id", "CounterText").text == "Count: 1"
    session.invoke_action("showcase.reset")
```
