const fs = require("node:fs");
const path = require("node:path");

const repoRoot = path.resolve(__dirname, "../../../..");
const exeName =
  process.platform === "win32" ? "testing-showcase.exe" : "testing-showcase";

function resolveShowcaseBin() {
  if (process.env.FERROUI_SHOWCASE_BIN) {
    return process.env.FERROUI_SHOWCASE_BIN;
  }
  const candidates = [];
  if (process.env.CARGO_TARGET_DIR) {
    candidates.push(path.resolve(process.env.CARGO_TARGET_DIR, "debug", exeName));
    candidates.push(path.resolve(process.env.CARGO_TARGET_DIR, "release", exeName));
  }
  candidates.push(path.resolve(repoRoot, "target", "debug", exeName));
  candidates.push(path.resolve(repoRoot, "target", "release", exeName));
  for (const candidate of candidates) {
    if (fs.existsSync(candidate)) {
      return candidate;
    }
  }
  return candidates[0];
}

const appBin = resolveShowcaseBin();
const webdriverUrl = new URL(
  process.env.FERROUI_WEBDRIVER_URL || "http://127.0.0.1:4723"
);
const webdriverPort = webdriverUrl.port
  ? Number(webdriverUrl.port)
  : webdriverUrl.protocol === "https:"
    ? 443
    : 80;

module.exports = {
  src_folders: ["tests"],
  output_folder: false,
  plugins: [],
  webdriver: {
    start_process: false,
    host: webdriverUrl.hostname,
    port: webdriverPort,
  },
  test_settings: {
    default: {
      disable_error_log: false,
      desiredCapabilities: {
        platformName:
          process.platform === "darwin"
            ? "macOS"
            : process.platform === "win32"
              ? "Windows"
              : "Linux",
        "appium:automationName": "FerroUI",
        "appium:app": appBin,
        "ferroui:options": {
          app: appBin,
          headless: true,
        },
      },
    },
  },
};
