import { strict as assert } from 'node:assert';
import { setTimeout as delay } from 'node:timers/promises';
import type { Frame, Locator } from 'playwright-core';
import type { TextDocument } from 'vscode';
import { drag, point, type WorkbenchPointer } from './workbenchMouse';

interface PlacementRoute {
    name: string;
    origin: () => ReturnType<typeof point>;
    landing: () => ReturnType<typeof point>;
    source: Frame;
    destination: Frame;
    marker: Locator;
    releaseOver: () => ReturnType<typeof point>;
}

export async function verifyAbandonedPlacement(document: TextDocument, pointer: WorkbenchPointer, route: PlacementRoute): Promise<void> {
    const { name, origin, landing, source, destination, marker, releaseOver } = route;
    const text = document.getText();
    const revision = document.version;
    await drag(pointer, origin, landing, source, destination, marker, { route: name, hold: async () => {
        const away = await releaseOver();
        await pointer.move(away.x, away.y, { steps: 6 });
    } });

    // Start the next press at the same place the previous pointer released.
    await pointer.down();
    try {
        const target = await landing();
        await pointer.move(target.x, target.y, { steps: 6 });
    } finally { await pointer.up(); }

    await delay(350);
    assert.equal(document.version, revision, `${name} changed the source after a subsequent press`);
    assert.equal(document.getText(), text);
    await source.locator('body.drag-source').waitFor({ state: 'detached', timeout: 2000 });
    await marker.waitFor({ state: 'hidden', timeout: 2000 });
}
