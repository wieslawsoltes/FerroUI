import type { Locator, Page } from 'playwright-core';

export type InstalledKey = 'ArrowRight' | 'Enter' | 'Escape' | 'Home' | 'Shift+Tab' | 'Tab';

export function installedKeys(page: Page) {
    return async (key: InstalledKey, control?: Locator): Promise<void> => {
        await (control ?? page.keyboard).press(key);
    };
}
