import { strict as assert } from 'node:assert';
import type { Frame, Locator, Mouse, Page } from 'playwright-core';

interface Point { x: number; y: number }
interface PointerObserver { controller: AbortController; held: boolean }
type ObservedWindow = Window & { ferrouiTestPointer?: PointerObserver };

export type WorkbenchPointer = Pick<Mouse, 'move' | 'down' | 'up'> & { escape(): Promise<void> };

export function rendererPointer(page: Page): WorkbenchPointer {
    return {
        move: (x, y, options) => page.mouse.move(x, y, options),
        down: () => page.mouse.down(),
        up: () => page.mouse.up(),
        escape: () => page.keyboard.press('Escape'),
    };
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

export async function drag(pointer: WorkbenchPointer, from: Point, target: () => Promise<Point>,
    source: Frame, destination: Frame, marker: Locator, cancel = false, hold?: () => Promise<void>): Promise<void> {
    await Promise.all([observe(source, 'pointerdown'), observe(destination, 'pointermove')]);
    await pointer.move(from.x, from.y);
    await pointer.down();
    try {
        await pointer.move(from.x + 7, from.y);
        await source.locator('body.drag-source').waitFor({ state: 'attached', timeout: 5_000 });
        const initial = await target();
        await pointer.move(initial.x, initial.y, { steps: 8 });
        try { await marker.waitFor({ state: 'visible', timeout: 2_000 }); }
        catch {
            // Scrolling a compact dock can shift the landing row after the source takes focus.
            const settled = await target();
            await pointer.move(settled.x + 1, settled.y);
            await marker.waitFor({ state: 'visible', timeout: 6_000 });
        }
        assert.ok(await heldPointer(source), 'The source received a trusted mouse press.');
        assert.ok(await heldPointer(destination), 'The landing view received motion with the mouse button held.');
        await hold?.();
        if (cancel) await pointer.escape();
    } finally { await pointer.up(); }
}
