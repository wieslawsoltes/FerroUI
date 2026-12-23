import type { Page } from 'playwright-core';

export function quickPickOption(page: Page, label: string) {
    const escaped = label.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
    // VS Code can render a Codicon glyph ahead of the primary label.
    const text = new RegExp(`^\\s*(?:[\\uE000-\\uF8FF]\\s*)*${escaped}\\s*$`);
    const name = page.locator('.label-name').filter({ hasText: text });
    return page.locator('.quick-input-widget').getByRole('option').filter({ has: name });
}

export async function chooseQuickPickItem(page: Page, title: string, label: string): Promise<void> {
    const picker = page.locator('.quick-input-widget');
    await picker.getByText(title, { exact: true }).waitFor({ state: 'visible' });
    await picker.locator('.quick-input-box input').fill(label);
    try { await quickPickOption(page, label).click({ timeout: 8_000 }); }
    catch (error) {
        throw new Error(`Could not choose ${label} in ${title}.\n${String(error)}\n${await picker.ariaSnapshot()}`, { cause: error });
    }
}
