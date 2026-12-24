import { strict as assert } from 'node:assert';
import type { Frame, Locator } from 'playwright-core';
import { until } from './wait';

export async function verifyTouchPlacement(toolbox: Frame, control: Locator, canvas: Locator, hint: Locator): Promise<void> {
    const contact = { pointerType: 'touch', pointerId: 21, isPrimary: true, button: 0, buttons: 1 };
    const motion = { ...contact, button: -1 };
    const release = { ...contact, buttons: 0 };
    const active = toolbox.locator('body.drag-source');
    await active.waitFor({ state: 'detached', timeout: 5_000 });

    await control.dispatchEvent('pointerdown', contact);
    await control.dispatchEvent('pointermove', { ...motion, clientX: 16 });
    assert.equal(await active.count(), 0, 'Touch placement is reserved for the grip so the rest of the list can scroll.');
    await control.dispatchEvent('pointerup', release);

    const grip = control.locator('.drag-grip');
    assert.equal(await grip.evaluate(element => getComputedStyle(element).touchAction), 'none');
    const landing = await canvas.evaluate(element => {
        const bounds = element.getBoundingClientRect();
        return { clientX: bounds.left + .75 * bounds.width, clientY: bounds.top + .09 * bounds.height };
    });
    await grip.dispatchEvent('pointerdown', contact);
    try {
        await grip.dispatchEvent('pointermove', { ...motion, clientX: 16 });
        await active.waitFor({ state: 'attached', timeout: 5_000 });
        await until(async () => {
            await canvas.dispatchEvent('pointermove', { ...motion, ...landing });
            return hint.isVisible();
        }, 5_000);
        const secondary = { ...contact, ...landing, pointerId: 22, isPrimary: false };
        await canvas.dispatchEvent('pointerdown', secondary);
        await canvas.dispatchEvent('pointerup', { ...secondary, buttons: 0 });
        assert.ok(await hint.isVisible(), 'A second touch leaves the primary placement active.');
        await canvas.dispatchEvent('pointerup', { ...release, ...landing });
        await active.waitFor({ state: 'detached', timeout: 5_000 });
    } catch (error) {
        await grip.dispatchEvent('pointercancel', release).catch(() => undefined);
        throw error;
    }
}
