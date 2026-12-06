import { strict as assert } from 'node:assert';
import { execFile } from 'node:child_process';
import { createRequire } from 'node:module';
import { join } from 'node:path';
import { promisify } from 'node:util';
import type { Page } from 'playwright-core';
import type { InstalledKey, InstalledScreenReader } from './installedScreenReader';

const exec = promisify(execFile);
const keys: Record<InstalledKey, string> = {
    Enter: '36', Tab: '48', 'Shift+Tab': '48 using shift down', Escape: '53', Home: '115', ArrowRight: '124',
};

interface VoiceOver {
    start(options: { timeout: number; capture: boolean }): Promise<void>;
    stop(): Promise<void>;
    capture(action: () => Promise<void>, options: { capture: boolean }): Promise<{ spokenPhrase: string; itemText: string }>;
}

export async function macScreenReader(page: Page, codePid: number): Promise<InstalledScreenReader> {
    const requireFixture = createRequire(join(__dirname, '../test/macosScreenReader/package.json'));
    const { voiceOver } = requireFixture('@guidepup/guidepup') as { voiceOver: VoiceOver };
    assert.ok(Number.isSafeInteger(codePid) && codePid > 0);

    // Guidepup serializes its actions. Send native keys outside its queue so a
    // callback passed to capture can wait for the corresponding workbench change.
    const send = async (command = '') => {
        const script = `tell application "System Events"
    set activeProcess to first application process whose frontmost is true
    if unix id of activeProcess is not ${codePid} then error "The isolated VS Code window must have focus."
    ${command}
end tell`;
        await exec('/usr/bin/osascript', ['-e', script], { timeout: 8000 });
    };
    const voiceOverCommand = async (command: string) => {
        const script = `tell application "VoiceOver"
    with transaction
        ${command}
    end transaction
end tell`;
        return (await exec('/usr/bin/osascript', ['-e', script], { timeout: 8000 })).stdout.trim();
    };
    async function hear(terms: readonly string[], action: () => Promise<void>): Promise<void> {
        await send();
        const { spokenPhrase, itemText } = await voiceOver.capture(action, { capture: true });
        const speech = spokenPhrase.toLowerCase().replace(/\s+/g, ' ').replace(/\b(stepper|incrementor)\b/g, 'spin button');
        if (!terms.every(term => speech.includes(term.toLowerCase()))) {
            const lastPhrase = await voiceOverCommand('return content of last phrase').catch(error => String(error));
            const keyboardCursor = await voiceOverCommand('return text under cursor of keyboard cursor').catch(error => String(error));
            assert.fail(`VoiceOver expected ${terms.join(', ')}. Spoken phrase: ${spokenPhrase}. `
                + `VoiceOver cursor: ${itemText}. Keyboard cursor: ${keyboardCursor}. Last phrase: ${lastPhrase}`);
        }
        console.log(`Installed VoiceOver heard ${terms.join(', ')}.`);
    }

    const start = () => voiceOver.start({ timeout: 30_000, capture: false });
    try { await start(); }
    catch (error) {
        console.error('First VoiceOver startup failed.', error);
        await start();
    }
    try {
        await voiceOverCommand('set enabled of caption window to true');
        await page.bringToFront();
        await hear(['FerroUI voice calibration'], async () => {
            await voiceOverCommand('output "FerroUI voice calibration"');
        });
    } catch (error) {
        await voiceOver.stop();
        throw error;
    }
    console.log('Started native VoiceOver in the isolated macOS desktop.');

    return {
        name: 'VoiceOver',
        press: key => send(`key code ${keys[key]}`),
        async reportFocus() {
            await send();
            await voiceOverCommand('tell commander to perform command "move voiceover cursor to keyboard focus"');
            await voiceOverCommand('tell commander to perform command "describe item with keyboard focus"');
        },
        hear,
        close: () => voiceOver.stop(),
    };
}
