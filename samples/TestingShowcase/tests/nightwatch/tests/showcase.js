// Nightwatch.js E2E suite driving FerroUI's TestingShowcase over standard
// W3C WebDriver Classic (`ferroui-auto serve`).
//
// Start the WebDriver server first:
//   ferroui-auto serve --port 4723 --app target/debug/testing-showcase --headless
// Then run:
//   npx nightwatch --config nightwatch.conf.cjs tests/showcase.js

describe("FerroUI TestingShowcase (Nightwatch.js)", function () {
  it("drives native FerroUI controls with standard Nightwatch W3C WebDriver commands", function (browser) {
    browser
      .assert.titleEquals("FerroUI Testing Showcase")
      .click('[data-testid="IncrementBtn"]')
      .click('[data-testid="IncrementBtn"]')
      .assert.textEquals('[data-testid="CounterText"]', "Count: 2")
      .setValue('[data-testid="NameInput"]', "Nightwatch")
      .assert.textEquals('[data-testid="GreetingText"]', "Hello, Nightwatch!")
      .assert.not.enabled('[data-testid="DisabledBtn"]')
      .click('[data-testid="AgreeCheck"]')
      .click('[data-testid="PlanProRadio"]')
      .assert.textEquals('[data-testid="PlanText"]', "Plan: Pro")
      .click('[data-testid="ResetBtn"]')
      .assert.textEquals('[data-testid="CounterText"]', "Count: 0")
      .end();
  });
});
