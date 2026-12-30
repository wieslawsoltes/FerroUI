"""Zero-dependency helpers for testing FerroUI apps with Playwright, Selenium, and Appium."""

from .bridge import (
    FerroApp,
    FerroBridge,
    PlaywrightFerroSession,
    connect_playwright,
    resolve_app_bin,
    resolve_ferroui_auto_bin,
    with_accessibility_query,
)
from .webdriver import FerroWebDriver

__all__ = [
    "FerroApp",
    "FerroBridge",
    "FerroWebDriver",
    "PlaywrightFerroSession",
    "connect_playwright",
    "resolve_app_bin",
    "resolve_ferroui_auto_bin",
    "with_accessibility_query",
]
