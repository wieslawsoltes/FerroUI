import { strict as assert } from 'node:assert';
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import type { Frame, Locator, Page } from 'playwright-core';
import { until } from './wait';

interface Point { x: number; y: number }
interface PointerObserver { controller: AbortController; held: boolean }
type ObservedWindow = Window & { ferrouiTestPointer?: PointerObserver };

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
    return { page, close: () => browser.close() };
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

export async function point(locator: Locator, x = .5, y = .5): Promise<Point> {
    await locator.scrollIntoViewIfNeeded({ timeout: 6_000 });
    const bounds = await locator.boundingBox();
    assert.ok(bounds, 'Find the displayed bounds of ' + locator);
    return { x: bounds.x + bounds.width * x, y: bounds.y + bounds.height * y };
}

async function observe(frame: Frame, type: 'pointerdown' | 'pointermove'): Promise<void> {
    await frame.evaluate(type => {
        const scope = window as ObservedWindow;
        scope.ferrouiTestPointer?.controller.abort();
        const observer = { controller: new AbortController(), held: false };
        scope.ferrouiTestPointer = observer;
        window.addEventListener(type, event => {
            observer.held ||= event.isTrusted && (event.buttons & 1) !== 0;
        }, { capture: true, signal: observer.controller.signal });
    }, type);
}

async function heldPointer(frame: Frame): Promise<boolean> {
    return frame.evaluate(() => {
        const observer = (window as ObservedWindow).ferrouiTestPointer;
        observer?.controller.abort();
        return observer?.held ?? false;
    });
}

export async function drag(page: Page, from: Point, target: () => Promise<Point>,
    source: Frame, destination: Frame, marker: Locator, cancel = false): Promise<void> {
    await Promise.all([observe(source, 'pointerdown'), observe(destination, 'pointermove')]);
    await page.mouse.move(from.x, from.y);
    await page.mouse.down();
    try {
        await page.mouse.move(from.x + 7, from.y);
        await source.locator('body.drag-source').waitFor({ state: 'attached', timeout: 5_000 });
        const initial = await target();
        await page.mouse.move(initial.x, initial.y, { steps: 8 });
        try { await marker.waitFor({ state: 'visible', timeout: 2_000 }); }
        catch {
            // Scrolling a compact dock can shift the landing row after the source takes focus.
            const settled = await target();
            await page.mouse.move(settled.x + 1, settled.y);
            await marker.waitFor({ state: 'visible', timeout: 6_000 });
        }
        assert.ok(await heldPointer(source), 'The source received a trusted mouse press.');
        assert.ok(await heldPointer(destination), 'The landing view received motion with the mouse button held.');
        if (cancel) await page.keyboard.press('Escape');
    } finally { await page.mouse.up(); }
}
