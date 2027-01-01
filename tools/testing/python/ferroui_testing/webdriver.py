"""Lifecycle managers and client helpers for FerroUI's W3C WebDriver Classic + BiDi + Appium server."""

from __future__ import annotations

from contextlib import contextmanager
import os
import subprocess
import sys
from typing import Any, Iterator, Mapping, Sequence

from .bridge import _spawn_and_wait, _terminate, resolve_ferroui_auto_bin


def _default_platform_name() -> str:
    if sys.platform == "darwin":
        return "macOS"
    if sys.platform == "win32":
        return "Windows"
    return "Linux"


class FerroWebDriver:
    """Context manager that runs `ferroui-auto serve` for Selenium 4, Appium, and Robot Framework."""

    def __init__(
        self,
        *,
        app: str | os.PathLike[str] | None = None,
        connect: str | None = None,
        token: str | None = None,
        browser_site: str | None = None,
        cdp_url: str | None = None,
        headless: bool = True,
        app_args: Sequence[str] = (),
        port: int = 0,
        ferroui_auto_bin: str | os.PathLike[str] | None = None,
        cwd: str | os.PathLike[str] | None = None,
        env: Mapping[str, str] | None = None,
        timeout: float = 30.0,
    ) -> None:
        self.app = str(app) if app else None
        self.connect = connect
        self.token = token
        self.browser_site = browser_site
        self.cdp_url = cdp_url
        self.headless = headless
        self.app_args = list(app_args)
        self.port = port
        self.ferroui_auto_bin = resolve_ferroui_auto_bin(ferroui_auto_bin, cwd=cwd)
        self.cwd = cwd
        self.env = env
        self.timeout = timeout
        self.process: subprocess.Popen[str] | None = None
        self.url: str = ""
        self.bidi_ws_url: str = ""

    def start(self) -> "FerroWebDriver":
        if self.process is not None and self.process.poll() is None:
            return self
        cmd = [self.ferroui_auto_bin, "serve", "--port", str(self.port)]
        if self.app:
            cmd.extend(["--app", self.app])
            if self.headless:
                cmd.append("--headless")
            for arg in self.app_args:
                cmd.extend(["--arg", arg])
        elif self.connect:
            cmd.extend(["--connect", self.connect])
            if self.token:
                cmd.extend(["--token", self.token])
        elif self.browser_site:
            cmd.extend(["--browser-site", self.browser_site])
        if self.cdp_url:
            cmd.extend(["--cdp", self.cdp_url])

        proc, found = _spawn_and_wait(
            cmd,
            {
                "url": "FERROUI_WEBDRIVER_URL=",
                "bidi_ws_url": "FERROUI_BIDI_WS=",
            },
            cwd=self.cwd,
            env=self.env,
            timeout=self.timeout,
        )
        self.process = proc
        self.url = found["url"]
        self.bidi_ws_url = found["bidi_ws_url"]
        return self

    def close(self) -> None:
        _terminate(self.process)
        self.process = None

    def __enter__(self) -> "FerroWebDriver":
        return self.start()

    def __exit__(self, *_: object) -> None:
        self.close()


class _FerroWebDriverSessionBase:
    """Shared FerroUI execute_script helpers for Selenium and Appium sessions."""

    def __init__(self, driver: Any, server: FerroWebDriver | None) -> None:
        self.driver = driver
        self.server = server

    def invoke_action(self, name: str, args: Mapping[str, Any] | None = None) -> Any:
        return self.driver.execute_script(
            "ferroui: invokeAction",
            {"name": name, "args": dict(args or {})},
        )

    def invoke_pattern(self, element_id: str, pattern: Mapping[str, Any]) -> Any:
        return self.driver.execute_script(
            "ferroui: invokePattern",
            {"elementId": element_id, "pattern": dict(pattern)},
        )

    def visual_audit(self) -> dict[str, Any]:
        return dict(self.driver.execute_script("ferroui: visualAudit", {}))

    def get_frame_stats(self) -> dict[str, Any]:
        return dict(self.driver.execute_script("ferroui: frameStats", {}))


class SeleniumFerroSession(_FerroWebDriverSessionBase):
    """Connected Selenium 4 WebDriver (Classic or BiDi) session with `ferroui:` helpers."""


class AppiumFerroSession(_FerroWebDriverSessionBase):
    """Connected Appium 2/3 WebDriver session with `ferroui:` helpers."""


def _build_ferro_options_cap(
    app: str | os.PathLike[str] | None,
    headless: bool | None,
    app_args: Sequence[str] | None,
) -> dict[str, Any]:
    ferro_opts: dict[str, Any] = {}
    if app is not None:
        ferro_opts["app"] = str(app)
        ferro_opts["headless"] = True if headless is None else bool(headless)
    elif headless is not None:
        ferro_opts["headless"] = bool(headless)
    if app_args:
        ferro_opts["args"] = list(app_args)
    return ferro_opts


@contextmanager
def connect_selenium(
    *,
    url: str | None = None,
    bidi: bool = False,
    capabilities: Mapping[str, Any] | None = None,
    options: Any | None = None,
    **webdriver_kwargs: Any,
) -> Iterator[SeleniumFerroSession]:
    """Context manager connecting Selenium 4 (`webdriver.Remote`) to FerroUI."""
    from selenium import webdriver
    from selenium.webdriver.common.options import ArgOptions

    server: FerroWebDriver | None = None
    if url is None:
        server = FerroWebDriver(**webdriver_kwargs).start()
        url = server.url

    driver = None
    try:
        opts = options
        if opts is None:
            class _FerroSeleniumOptions(ArgOptions):
                @property
                def default_capabilities(self) -> dict[str, Any]:
                    return {
                        "platformName": _default_platform_name(),
                        "appium:automationName": "FerroUI",
                    }

            opts = _FerroSeleniumOptions()
            if bidi:
                opts.set_capability("webSocketUrl", True)
            app = webdriver_kwargs.get("app")
            headless = webdriver_kwargs.get("headless")
            app_args = webdriver_kwargs.get("app_args")
            if app is not None:
                opts.set_capability("appium:app", str(app))
            ferro_opts = _build_ferro_options_cap(app, headless, app_args)
            if ferro_opts:
                opts.set_capability("ferroui:options", ferro_opts)
        if capabilities:
            for key, value in capabilities.items():
                opts.set_capability(key, value)

        driver = webdriver.Remote(command_executor=url, options=opts)
        yield SeleniumFerroSession(driver, server)
    finally:
        if driver is not None:
            try:
                driver.quit()
            except Exception:
                pass
        if server is not None:
            server.close()


@contextmanager
def connect_appium(
    *,
    url: str | None = None,
    capabilities: Mapping[str, Any] | None = None,
    options: Any | None = None,
    **webdriver_kwargs: Any,
) -> Iterator[AppiumFerroSession]:
    """Context manager connecting Appium (`appium.webdriver.Remote`) to FerroUI."""
    from appium import webdriver as appium_webdriver
    from appium.options.common import AppiumOptions

    server: FerroWebDriver | None = None
    if url is None:
        server = FerroWebDriver(**webdriver_kwargs).start()
        url = server.url

    driver = None
    try:
        opts = options
        if opts is None:
            opts = AppiumOptions()
            opts.platform_name = _default_platform_name()
            opts.automation_name = "FerroUI"
            app = webdriver_kwargs.get("app")
            headless = webdriver_kwargs.get("headless")
            app_args = webdriver_kwargs.get("app_args")
            if app is not None:
                opts.set_capability("appium:app", str(app))
            ferro_opts = _build_ferro_options_cap(app, headless, app_args)
            if ferro_opts:
                opts.set_capability("ferroui:options", ferro_opts)
        if capabilities:
            for key, value in capabilities.items():
                opts.set_capability(key, value)

        driver = appium_webdriver.Remote(command_executor=url, options=opts)
        yield AppiumFerroSession(driver, server)
    finally:
        if driver is not None:
            try:
                driver.quit()
            except Exception:
                pass
        if server is not None:
            server.close()
