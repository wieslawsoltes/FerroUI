import { test, expect, chromium } from "@playwright/test";
import { resolve } from "node:path";
import { connectPlaywright } from "../../../../tools/testing/js/playwright.mjs";

const REPO_ROOT = resolve(import.meta.dirname, "../../../..");
const APP_BIN =
  process.env.FERROUI_SHOWCASE_BIN ??
  resolve(REPO_ROOT, "target/debug/testing-showcase");

test("drives TestingShowcase end-to-end with unmodified Playwright", async () => {
  const session = await connectPlaywright(
    { chromium },
    { app: APP_BIN, headless: true, syncIntervalMs: 50, cwd: REPO_ROOT }
  );
  const { page } = session;
  const consoleMessages: string[] = [];
  page.on("console", (msg) => consoleMessages.push(msg.text()));

  try {
    // Heading, accessible roles, and data-testid locators
    await expect(
      page.getByRole("heading", { name: "FerroUI Testing Showcase" })
    ).toBeVisible();
    await expect(page.getByTestId("CounterText")).toHaveText("Count: 0");
    await expect(page.getByRole("button", { name: "Locked" })).toBeDisabled();

    // Button clicks + counter assertions
    await page.getByRole("button", { name: "Increment" }).click();
    await page.getByRole("button", { name: "Increment" }).click();
    await expect(page.getByTestId("CounterText")).toHaveText("Count: 2");

    // Text input & password input via placeholder
    const nameInput = page.getByPlaceholder("Enter your name...");
    await nameInput.fill("Ada");
    await expect(page.getByTestId("GreetingText")).toHaveText("Hello, Ada!");

    const secretInput = page.getByPlaceholder("Enter secret...");
    await expect(secretInput).toHaveAttribute("type", "password");
    await secretInput.fill("top-secret");
    await expect(secretInput).toHaveValue("top-secret");

    // CheckBox and RadioButton
    const agree = page.getByRole("checkbox", { name: "I agree to terms" });
    await agree.check();
    await expect(agree).toBeChecked();

    await page.getByRole("radio", { name: "Pro" }).click();
    await expect(page.getByTestId("PlanText")).toHaveText("Plan: Pro");

    // ToggleSwitch (role="switch")
    const darkToggle = page.getByRole("switch", { name: "Dark Mode" });
    await darkToggle.click();
    await expect(page.getByTestId("ThemeText")).toHaveText("Theme: Dark");

    // ComboBox popup projection & option click
    await page.getByRole("combobox", { name: "Role" }).click();
    const designer = page.getByRole("option", { name: "Designer" });
    await expect(designer).toBeVisible();
    await designer.click();
    await expect(page.getByTestId("RoleText")).toHaveText("Role: Designer");

    // Console log forwarding from FerroUI Logger
    await page.getByRole("button", { name: "Emit Log" }).click();
    await expect(page.getByTestId("LogStatusText")).toHaveText("Logs: 1");
    await expect
      .poll(() => consoleMessages.some((m) => m.includes("Showcase log event #1")))
      .toBe(true);

    // Keyboard shortcut (Ctrl+K)
    await page.keyboard.press("Control+k");
    await expect(page.getByTestId("ShortcutText")).toHaveText("Shortcut: Ctrl+K");

    // Emulation (color scheme + viewport resize)
    await page.emulateMedia({ colorScheme: "dark" });
    const darkSnap = await session.getSnapshot();
    expect(String(darkSnap.themeVariant ?? "").toLowerCase()).toContain("dark");
    await page.emulateMedia({ colorScheme: "light" });
    await page.setViewportSize({ width: 960, height: 720 });

    // Page.reload() resilience
    await page.reload();
    await expect(page.getByTestId("CounterText")).toHaveText("Count: 2");

    // Real FerroUI screenshots (full window & element clip)
    const fullPng = await page.screenshot();
    expect(fullPng.subarray(0, 8).equals(Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]))).toBe(true);
    const btnPng = await page.getByRole("button", { name: "Increment" }).screenshot();
    expect(btnPng.length).toBeGreaterThan(64);

    // Custom FerroUI CDP actions, navigation, and visual audit
    await session.invokeAction("showcase.set_counter", { value: 42 });
    await expect(page.getByTestId("CounterText")).toHaveText("Count: 42");

    await page.goto("ferroui://tab/scroll");
    const farBtn = page.getByRole("button", { name: "Reach Bottom" });
    await farBtn.scrollIntoViewIfNeeded();
    await farBtn.click();
    await expect(page.getByTestId("ScrollStatusText")).toHaveText("Scroll action: reached");

    const audit = await session.visualAudit();
    expect(audit).toBeTruthy();

    await page.goto("ferroui://tab/overview");
    await page.getByRole("button", { name: "Reset" }).click();
    await expect(page.getByTestId("CounterText")).toHaveText("Count: 0");
  } finally {
    await session.close();
  }
});
