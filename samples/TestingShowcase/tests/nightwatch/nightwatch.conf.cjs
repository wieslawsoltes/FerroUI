const path = require("node:path");

const repoRoot = path.resolve(__dirname, "../../../..");
const appBin =
  process.env.FERROUI_SHOWCASE_BIN ||
  path.resolve(
    repoRoot,
    process.platform === "win32"
      ? "target/debug/testing-showcase.exe"
      : "target/debug/testing-showcase"
  );
const webdriverUrl = new URL(
  process.env.FERROUI_WEBDRIVER_URL || "http://127.0.0.1:4723"
);

module.exports = {
  src_folders: ["tests"],
  output_folder: false,
  plugins: [],
  webdriver: {
    start_process: false,
    host: webdriverUrl.hostname,
    port: Number(webdriverUrl.port || 4723),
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
