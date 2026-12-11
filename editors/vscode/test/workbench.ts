import { strict as assert } from 'node:assert';
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import type { Frame, Page } from 'playwright-core';
import { until } from './wait';

export async function openWorkbench(profile: string) {
    const [port, socket] = (await readFile(join(profile, 'DevToolsActivePort'), 'utf8')).trim().split(/\r?\n/);
    assert.ok(/^\d+$/.test(port) && Number(port) > 0 && Number(port) <= 65535);
    assert.match(socket, /^\/devtools\/browser\/[a-z0-9-]+$/i);
    const { chromium } = await import('playwright-core');
    const browser = await chromium.connectOverCDP('ws://127.0.0.1:' + port + socket, {
        timeout: 12_000,
        noDefaults: true,
    });
    const page = browser.contexts().flatMap(context => context.pages()).find(page => page.url().includes('workbench.html'));
    if (!page) {
        await browser.close();
        throw new Error('VS Code did not expose the isolated workbench.');
    }
    return {
        page,
        close: () => browser.close(),
        async processId(): Promise<number> {
            const session = await browser.newBrowserCDPSession();
            try {
                const { processInfo } = await session.send('SystemInfo.getProcessInfo');
                const process = processInfo.find(item => item.type === 'browser');
                assert.ok(process, 'Find the isolated VS Code browser process.');
                return process.id;
            } finally { await session.detach(); }
        },
    };
}

export async function visibleFrame(page: Page, selector: string): Promise<Frame> {
    let found: Frame | undefined;
    await until(async () => {
        for (const frame of page.frames()) {
            if (await frame.locator(selector).first().isVisible().catch(() => false)) {
                found = frame;
                return true;
            }
        }
        return false;
    });
    assert.ok(found, 'Find the visible workbench frame for ' + selector);
    return found;
}
