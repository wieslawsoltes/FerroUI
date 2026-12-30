"""Lifecycle manager for FerroUI's W3C WebDriver Classic + BiDi + Appium server."""

from __future__ import annotations

import os
import subprocess
from typing import Mapping, Sequence

from .bridge import _spawn_and_wait, _terminate, resolve_ferroui_auto_bin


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
