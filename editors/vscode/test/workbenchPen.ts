import { strict as assert } from 'node:assert';
import type { Frame, Page } from 'playwright-core';
import { point } from './workbenchMouse';

/** Begin the pen outside the designer so a new drag cannot replace the active one. */
export async function releasePenIn(page: Page, destination: Frame, landing: { x: number; y: number }): Promise<void> {
    const origin = await point(page.locator('.editor-group-container .monaco-editor').first(), .65, .5);
    const cdp = await page.context().newCDPSession(page);
    const probe = await destination.evaluateHandle(() => {
        const controller = new AbortController();
        const input = { move: undefined as number | undefined, release: undefined as number | undefined };
        const options = { capture: true, signal: controller.signal };
        window.addEventListener('pointermove', event => {
            if (event.isTrusted && event.pointerType === 'pen' && (event.buttons & 1)) input.move = event.pointerId;
        }, options);
        window.addEventListener('pointerup', event => {
            if (event.isTrusted && event.pointerType === 'pen' && event.isPrimary) input.release = event.pointerId;
        }, options);
        return { controller, input };
    });
    try {
        await cdp.send('Input.dispatchMouseEvent', {
            type: 'mousePressed', pointerType: 'pen', button: 'left', buttons: 1, clickCount: 1, ...origin,
        });
        try {
            await cdp.send('Input.dispatchMouseEvent', { type: 'mouseMoved', pointerType: 'pen', buttons: 1, ...landing });
        } finally {
            await cdp.send('Input.dispatchMouseEvent', {
                type: 'mouseReleased', pointerType: 'pen', button: 'left', buttons: 0, clickCount: 1, ...landing,
            });
        }
        const input = await probe.evaluate(({ input }) => input);
        assert.ok(input.move !== undefined && input.move === input.release,
            `The destination received held motion and release from the same trusted pen. ${JSON.stringify(input)}`);
    } finally {
        await probe.evaluate(({ controller }) => controller.abort()).catch(() => {});
        await probe.dispose();
        await cdp.detach();
    }
}
