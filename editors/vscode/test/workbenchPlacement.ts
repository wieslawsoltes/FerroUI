import type { Page } from 'playwright-core';

export async function choosePlacementItem(page: Page, title: string, label: string): Promise<void> {
    const picker = page.locator('.quick-input-widget');
    await picker.getByText(title, { exact: true }).waitFor({ state: 'visible' });
    await picker.locator('.quick-input-box input').fill(label);
    const name = new RegExp('^' + label.replace(/[.*+?^${}()|[\]\\]/g, '\\$&') + '(?:,|$)');
    await picker.getByRole('option', { name }).click();
}
