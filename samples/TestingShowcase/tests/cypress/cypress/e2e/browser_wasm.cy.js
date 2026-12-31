// Cypress E2E spec for FerroUI Browser WebAssembly applications.
//
// Pass `?ferroui-a11y=1` (or set `window.__ferrouiEnableAccessibility = true`
// in `onBeforeLoad`) to activate FerroUI's WAI-ARIA + `data-testid` DOM mirror
// automatically without changing default on-demand behavior.

describe("FerroUI Browser WASM Accessibility Mirror", () => {
  it("locates and drives controls via data-testid and WAI-ARIA roles", () => {
    cy.visit("/?ferroui-a11y=1");

    // Wait for FerroUI's accessibility host to mirror interactive controls.
    cy.get(".ferroui-accessibility-host [role]", { timeout: 15000 }).should("exist");

    // Standard Cypress selectors work against mirrored data-testid and ARIA roles.
    cy.get('.ferroui-accessibility-host [role="button"]').first().should("be.visible").click();
    cy.get('.ferroui-accessibility-host [role="textbox"]')
      .first()
      .should("have.attr", "data-ferroui-type");
  });
});
