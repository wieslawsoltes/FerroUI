import { strict as assert } from 'node:assert';
import { spawn } from 'node:child_process';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import type { Page } from 'playwright-core';
import type { InstalledKey } from './installedScreenReader';
import { until } from './wait';
import { point, type WorkbenchPointer } from './workbenchMouse';

export type WindowsTestKey = InstalledKey | 'Insert+Tab';
type PointerRequest = { action: 'move'; x: number; y: number } | { action: 'down' | 'up' }
    | { action: 'key'; key: WindowsTestKey };
type PointerLocation = { x: number; y: number };
type ProbeWindow = Window & { ferrouiPointerProbe?: { controller: AbortController; last?: PointerLocation } };

async function deadline<T>(operation: Promise<T>, message: string): Promise<T> {
    let timer: ReturnType<typeof setTimeout> | undefined;
    try {
        return await Promise.race([operation, new Promise<never>((_, reject) => {
            timer = setTimeout(() => reject(new Error(message)), 8000);
        })]);
    } finally { clearTimeout(timer); }
}

export async function windowsPointer(page: Page, processId: number, script: string): Promise<WorkbenchPointer & {
    press(key: WindowsTestKey): Promise<void>;
    close(): Promise<void>;
}> {
    const powerShell = join(process.env.SystemRoot ?? 'C:\\Windows', 'System32', 'WindowsPowerShell', 'v1.0', 'powershell.exe');
    await page.bringToFront();
    const child = spawn(powerShell, ['-NoLogo', '-NoProfile', '-NonInteractive', '-File', script, '-CodeProcessId', String(processId)], {
        windowsHide: true,
    });
    const output = createInterface({ input: child.stdout });
    const lines = output[Symbol.asyncIterator]();
    let errors = '';
    const note = (error: unknown) => { errors = (errors + String(error)).slice(-4000); };
    child.on('error', note);
    child.stdin.on('error', note);
    child.stderr.on('data', note);
    const closed = new Promise<void>(resolve => child.once('close', () => resolve()));
    const close = async () => {
        child.stdin.end();
        try { await deadline(closed, 'The Windows pointer fixture did not exit.'); }
        finally { output.close(); }
    };
    const reply = async () => {
        const response = await deadline(lines.next(), 'The Windows pointer fixture did not respond.');
        assert.ok(!response.done, 'The Windows pointer fixture stopped. ' + errors.trim());
        const parsed = JSON.parse(response.value) as { ok?: boolean; error?: string };
        assert.ok(parsed.ok, parsed.error ?? 'The Windows pointer fixture returned an invalid reply.');
    };
    const call = async (request: PointerRequest) => {
        await new Promise<void>((resolve, reject) => {
            child.stdin.write(JSON.stringify(request) + '\n', error => error ? reject(error) : resolve());
        });
        await reply();
    };
    try {
        await reply();
        const scale = await page.evaluate(() => devicePixelRatio);
        assert.ok(Number.isFinite(scale) && scale > 0, 'Read the workbench viewport scale.');
        const move = (x: number, y: number) => call({ action: 'move', x: Math.round(x * scale), y: Math.round(y * scale) });
        await verifyCoordinates(page, move);
        const press = (key: WindowsTestKey) => call({ action: 'key', key });
        return { move, down: () => call({ action: 'down' }), up: () => call({ action: 'up' }), press, escape: () => press('Escape'), close };
    } catch (error) {
        await close();
        throw error;
    }
}

async function verifyCoordinates(page: Page, move: WorkbenchPointer['move']): Promise<void> {
    const status = page.locator('.part.statusbar');
    const first = await point(status, .45);
    const second = await point(status, .55);
    await move(first.x, first.y);
    await page.evaluate(() => {
        const probe: NonNullable<ProbeWindow['ferrouiPointerProbe']> = { controller: new AbortController() };
        (window as ProbeWindow).ferrouiPointerProbe = probe;
        window.addEventListener('pointermove', event => {
            if (event.isTrusted && event.pointerType === 'mouse') {
                probe.last = { x: event.clientX, y: event.clientY };
            }
        }, { capture: true, signal: probe.controller.signal });
    });
    try {
        await move(second.x, second.y);
        await until(() => page.evaluate(expected => {
            const actual = (window as ProbeWindow).ferrouiPointerProbe?.last;
            return Boolean(actual && Math.abs(actual.x - expected.x) <= 2 && Math.abs(actual.y - expected.y) <= 2);
        }, second), 2500).catch(async () => {
            const actual = await page.evaluate(() => (window as ProbeWindow).ferrouiPointerProbe?.last);
            throw new Error(`Windows mouse coordinates did not match the workbench. Expected ${JSON.stringify(second)}, received ${JSON.stringify(actual)}.`);
        });
    } finally {
        await page.evaluate(() => {
            const scope = window as ProbeWindow;
            scope.ferrouiPointerProbe?.controller.abort();
            delete scope.ferrouiPointerProbe;
        });
    }
}
