"""Appium 2/3 W3C WebDriver + FerroUI mobile extensions E2E suite for TestingShowcase.

Drives `ferroui-auto serve` with standard Appium locator strategies (`accessibility id`,
`xpath`), `page_source` XML tree inspection, `ferroui:` custom script extensions
(`ferroui: visualAudit`, `ferroui: frameStats`, `ferroui: invokeAction`), and
lossless APNG screen recording (`startRecordingScreen` / `stopRecordingScreen`).

Works with either `Appium-Python-Client` or standard `selenium` (`webdriver.Remote`).
"""

from __future__ import annotations

import base64
import json
import os
from pathlib import Path
import sys
import urllib.request
import xml.etree.ElementTree as ET

REPO_ROOT = Path(__file__).resolve().parents[4]
sys.path.insert(0, str(REPO_ROOT / "tools" / "testing" / "python"))

from selenium import webdriver  # noqa: E402
from selenium.webdriver.common.by import By  # noqa: E402
from selenium.webdriver.common.options import ArgOptions  # noqa: E402
from ferroui_testing import FerroWebDriver, resolve_app_bin  # noqa: E402

APP_BIN = Path(
    resolve_app_bin(
        "testing-showcase",
        os.environ.get("FERROUI_SHOWCASE_BIN"),
        cwd=REPO_ROOT,
    )
)


class _FerroAppiumOptions(ArgOptions):
    @property
    def default_capabilities(self) -> dict[str, object]:
        return {
            "platformName": "macOS" if sys.platform == "darwin" else ("Windows" if sys.platform == "win32" else "Linux"),
            "appium:automationName": "FerroUI",
        }


def _http_json(method: str, url: str, body: dict[str, object] | None = None) -> dict[str, object]:
    data = json.dumps(body or {}).encode("utf-8") if method in ("POST", "PUT") else None
    req = urllib.request.Request(
        url,
        data=data,
        method=method,
        headers={"Content-Type": "application/json"} if data is not None else {},
    )
    with urllib.request.urlopen(req, timeout=15) as resp:
        return json.loads(resp.read().decode("utf-8"))


def test_showcase_appium_python() -> None:
    with FerroWebDriver(app=APP_BIN, headless=True, cwd=REPO_ROOT) as srv:
        opts = _FerroAppiumOptions()
        opts.set_capability("appium:app", str(APP_BIN))
        driver = webdriver.Remote(command_executor=srv.url, options=opts)
        try:
            assert driver.title == "FerroUI Testing Showcase"

            # 1. Appium `accessibility id` locator strategy
            inc_btn = driver.find_element("accessibility id", "IncrementBtn")
            inc_btn.click()
            inc_btn.click()

            # 2. Appium XPath over FerroUI's native control tree
            counter = driver.find_element(By.XPATH, "//TextBlock[@id='CounterText']")
            assert counter.text == "Count: 2", f"expected 'Count: 2', got {counter.text!r}"

            # 3. Native XML `page_source` inspection (strict AppiumAUT root check)
            xml_source = driver.page_source
            root = ET.fromstring(xml_source)
            assert root.tag == "AppiumAUT", f"expected <AppiumAUT> root, got <{root.tag}>"
            assert "IncrementBtn" in xml_source
            assert "RoleCombo" in xml_source

            # 4. Appium `ferroui:` execute_script extensions
            res = driver.execute_script(
                "ferroui: invokeAction",
                {"name": "showcase.set_counter", "args": {"value": 33}},
            )
            assert res is not None
            assert driver.find_element("accessibility id", "CounterText").text == "Count: 33"

            audit = driver.execute_script("ferroui: visualAudit")
            assert isinstance(audit, dict)

            stats = driver.execute_script("ferroui: frameStats")
            assert isinstance(stats, dict)

            # 5. Appium screen recording endpoints (start/stop returning base64 PNG/APNG)
            sid = driver.session_id
            _http_json("POST", f"{srv.url}/session/{sid}/appium/start_recording_screen", {"options": {"fps": 5}})
            driver.find_element("accessibility id", "IncrementBtn").click()
            stop_resp = _http_json("POST", f"{srv.url}/session/{sid}/appium/stop_recording_screen", {})
            raw_b64 = stop_resp.get("value")
            assert isinstance(raw_b64, str) and len(raw_b64) > 32
            video_bytes = base64.b64decode(raw_b64)
            assert video_bytes.startswith(b"\x89PNG\r\n\x1a\n"), "expected PNG/APNG screen recording"

            # 6. Reset via custom action
            driver.execute_script("ferroui: invokeAction", {"name": "showcase.reset", "args": {}})
            assert driver.find_element("accessibility id", "CounterText").text == "Count: 0"
        finally:
            driver.quit()


if __name__ == "__main__":
    test_showcase_appium_python()
    print("PASS: test_showcase_appium_python")
