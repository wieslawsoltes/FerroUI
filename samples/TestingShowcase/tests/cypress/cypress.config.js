const { defineConfig } = require("cypress");

module.exports = defineConfig({
  e2e: {
    baseUrl: process.env.FERROUI_BROWSER_URL || "http://127.0.0.1:8080",
    supportFile: false,
    video: false,
  },
});
