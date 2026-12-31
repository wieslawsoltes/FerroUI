import { test, expect, chromium } from "@playwright/test";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { connectPlaywright, resolveAppBin } from "../../../../tools/testing/js/index.mjs";

const HERE = dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = resolve(HERE, "../../../..");
const APP_BIN = resolveAppBin("testing-showcase", process.env.FERROUI_SHOWCASE_BIN, {
  cwd: REPO_ROOT,
});

function pngSize(buf: Buffer): { width: number; height: number } {
  expect(buf.subarray(0, 8).equals(Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]))).toBe(true);
  return { width: buf.readUInt32BE(16), height: buf.readUInt32BE(20) };
}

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

    // Text input & password input via placeholder (non-empty replace, clear, & password redaction)
    const nameInput = page.getByPlaceholder("Enter your name...");
    await nameInput.fill("Alice");
    await expect(page.getByTestId("GreetingText")).toHaveText("Hello, Alice!");
    await nameInput.fill("Ada");
    await expect(page.getByTestId("GreetingText")).toHaveText("Hello, Ada!");
    await nameInput.clear();
    await expect(nameInput).toHaveValue("");
    await nameInput.fill("Ada");
    await expect(page.getByTestId("GreetingText")).toHaveText("Hello, Ada!");

    const secretInput = page.getByPlaceholder("Enter secret...");
    await expect(secretInput).toHaveAttribute("type", "password");
    await secretInput.fill("initial-secret");
    await expect(secretInput).toHaveValue("initial-secret");
    await secretInput.fill("top-secret");
    await expect(secretInput).toHaveValue("top-secret");
    const secretSnap = await session.getSnapshot();
    const secretNode = secretSnap.nodes.find((n) => n.testId === "SecretInput");
    expect(secretNode?.isPassword).toBe(true);
    expect(secretNode?.value).not.toBe("top-secret");
    await secretInput.clear();
    await expect(secretInput).toHaveValue("");

    // CheckBox, tri-state CheckBox, ToggleButton, ReadOnly TextBox, and RadioButton
    const agree = page.getByRole("checkbox", { name: "I agree to terms" });
    await agree.check();
    await expect(agree).toBeChecked();

    await expect(page.getByTestId("TriStateCheck")).toHaveAttribute("aria-checked", "mixed");
    const pinBtn = page.getByRole("button", { name: "Pin" });
    await expect(pinBtn).toHaveAttribute("aria-pressed", "false");
    await pinBtn.click();
    await expect(pinBtn).toHaveAttribute("aria-pressed", "true");
    await expect(page.getByTestId("ReadOnlyInput")).toHaveAttribute("aria-readonly", "true");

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

    // Emulation (color scheme + viewport resize verified in FerroUI snapshot)
    await page.emulateMedia({ colorScheme: "dark" });
    const darkSnap = await session.getSnapshot();
    expect(String(darkSnap.themeVariant ?? "").toLowerCase()).toContain("dark");
    await page.emulateMedia({ colorScheme: "light" });
    await page.setViewportSize({ width: 960, height: 720 });
    const resizedSnap = await session.getSnapshot();
    expect(Math.abs(resizedSnap.width - 960)).toBeLessThanOrEqual(2);
    expect(Math.abs(resizedSnap.height - 720)).toBeLessThanOrEqual(2);

    // Page.reload() resilience
    await page.reload();
    await expect(page.getByTestId("CounterText")).toHaveText("Count: 2");

    // Real FerroUI screenshots (full window & element clip with real dimension assertions)
    const fullSize = pngSize(await page.screenshot());
    expect(fullSize.width).toBeGreaterThanOrEqual(900);
    expect(fullSize.height).toBeGreaterThanOrEqual(680);
    const btnSize = pngSize(await page.getByRole("button", { name: "Increment" }).screenshot());
    expect(btnSize.width).toBeGreaterThan(0);
    expect(btnSize.width).toBeLessThan(fullSize.width);
    expect(btnSize.height).toBeGreaterThan(0);
    expect(btnSize.height).toBeLessThan(fullSize.height);

    // Custom FerroUI CDP actions, navigation, visual audit, and frame stats
    await session.invokeAction("showcase.set_counter", { value: 42 });
    await expect(page.getByTestId("CounterText")).toHaveText("Count: 42");

    await page.goto("ferroui://tab/scroll");
    const farBtn = page.getByRole("button", { name: "Reach Bottom" });
    await farBtn.scrollIntoViewIfNeeded();
    await farBtn.click();
    await expect(page.getByTestId("ScrollStatusText")).toHaveText("Scroll action: reached");

    const audit = await session.visualAudit();
    expect(Array.isArray(audit.findings)).toBe(true);
    const stats = await session.getFrameStats();
    expect(typeof stats.nodeId).toBe("number");

    await page.goto("ferroui://tab/overview");
    await page.getByRole("button", { name: "Reset" }).click();
    await expect(page.getByTestId("CounterText")).toHaveText("Count: 0");
    await expect(page.getByTestId("LogStatusText")).toHaveText("Logs: 0");
  } finally {
    await session.close();
  }
});
