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
from .webdriver import (
    AppiumFerroSession,
    FerroWebDriver,
    SeleniumFerroSession,
    connect_appium,
    connect_selenium,
)

__all__ = [
    "AppiumFerroSession",
    "FerroApp",
    "FerroBridge",
    "FerroWebDriver",
    "PlaywrightFerroSession",
    "SeleniumFerroSession",
    "connect_appium",
    "connect_playwright",
    "connect_selenium",
    "resolve_app_bin",
    "resolve_ferroui_auto_bin",
    "with_accessibility_query",
]
