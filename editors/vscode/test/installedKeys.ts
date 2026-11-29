import type { Locator, Page } from 'playwright-core';
import type { WindowsTestKey } from './installedWindowsPointer';
import type { InstalledScreenReader } from './installedWindowsScreenReader';

export function installedKeys(page: Page, reader?: InstalledScreenReader) {
    return async (key: WindowsTestKey, control?: Locator, spoken?: readonly string[]): Promise<void> => {
        if (!reader) return (control ?? page.keyboard).press(key);
        await control?.focus();
        const send = () => reader.press(key);
        if (spoken) await reader.hear(spoken, send);
        else await send();
    };
}
