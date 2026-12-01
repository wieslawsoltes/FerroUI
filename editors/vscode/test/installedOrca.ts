import { strict as assert } from 'node:assert';
import { execFile, spawn } from 'node:child_process';
import { copyFile, mkdir, open, readFile, stat, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { promisify } from 'node:util';
import type { Page } from 'playwright-core';
import { OwnedProcess } from '../src/ownedProcess';
import type { InstalledKey, InstalledScreenReader } from './installedScreenReader';
import { until } from './wait';

const exec = promisify(execFile);
const keysyms: Record<InstalledKey, string> = {
    Enter: 'Return', Tab: 'Tab', 'Shift+Tab': 'Shift+Tab', Escape: 'Escape', Home: 'Home', ArrowRight: 'Right',
};

interface OrcaReceipt {
    state: 'submitted' | 'completed' | 'cancelled';
    text: string;
    audioBytes: number;
}

function launch(command: string, args: string[], env: NodeJS.ProcessEnv) {
    const child = spawn(command, args, { env, detached: true, stdio: ['ignore', 'pipe', 'pipe'] });
    const ownedProcess = new OwnedProcess(child);
    let output = '';
    let failure: unknown;
    const append = (data: Buffer) => { output = (output + data.toString('utf8')).slice(-4000); };
    child.stdout.on('data', append);
    child.stderr.on('data', append);
    void ownedProcess.closed.catch(error => { failure = error; });
    return {
        stop: () => ownedProcess.stop(),
        output: () => output,
        check() {
            if (failure) throw failure;
            assert.ok(!ownedProcess.hasExited, `${command} stopped. ${output}`);
        },
    };
}

async function readReceiptsAfter(path: string, offset: number): Promise<OrcaReceipt[]> {
    const file = await open(path, 'r');
    try {
        const { size } = await file.stat();
        const added = Buffer.alloc(size - offset);
        const { bytesRead } = await file.read(added, 0, added.length, offset);
        return added.subarray(0, bytesRead).toString('utf8').split('\n').slice(0, -1)
            .filter(Boolean).map(line => JSON.parse(line) as OrcaReceipt);
    } finally { await file.close(); }
}

export async function linuxScreenReader(page: Page, directory: string, customization: string, codePid: number): Promise<InstalledScreenReader> {
    const speechConfig = join(directory, 'speech');
    const profile = join(directory, 'profile');
    const socket = join(directory, 'speech.sock');
    const pcm = join(directory, 'speech.pcm');
    const receipts = join(directory, 'speech.jsonl');
    const debugLog = join(directory, 'orca.log');
    const alsa = join(directory, 'alsa.conf');
    const env = { ...process.env, SPEECHD_ADDRESS: 'unix_socket:' + socket, ALSA_CONFIG_PATH: alsa,
        FERROUI_ORCA_RECEIPTS: receipts, FERROUI_ORCA_PCM: pcm };
    const run = async (command: string, ...args: string[]) => (await exec(command, args, { env, timeout: 8000 })).stdout.trim();
    const orcaLog = async () => (await readFile(debugLog, 'utf8').catch(() => '')).slice(-3500);

    await mkdir(profile, { recursive: true });
    await mkdir(join(speechConfig, 'modules'), { recursive: true });
    await Promise.all([
        copyFile(customization, join(profile, 'orca-customizations.py')),
        copyFile('/etc/speech-dispatcher/modules/espeak-ng.conf', join(speechConfig, 'modules', 'espeak-ng.conf')),
        writeFile(receipts, ''),
        writeFile(alsa, '</usr/share/alsa/alsa.conf>\npcm.ferroui { type file\n'
            + `    slave.pcm "null"\n    file ${JSON.stringify(pcm)}\n    format "raw"\n}\n`),
        writeFile(join(speechConfig, 'speechd.conf'), `AudioOutputMethod "alsa"\nAudioALSADevice "ferroui"\n`
            + 'AddModule "espeak-ng" "sd_espeak-ng" "espeak-ng.conf"\nDefaultModule espeak-ng\nLogDir "stdout"\n'),
    ]);
    const dispatcher = launch('speech-dispatcher', ['-s', '-C', speechConfig, '-S', socket, '-P', join(directory, 'speech.pid'), '-t', '0'], env);
    let orca: ReturnType<typeof launch> | undefined;
    const close = async () => {
        try { await orca?.stop(); }
        finally { await dispatcher.stop(); }
    };
    const activeProcess = () => run('xdotool', 'getactivewindow', 'getwindowpid');
    const foreground = async () => {
        assert.equal(await activeProcess(), String(codePid),
            'The isolated VS Code window must have X11 focus.');
    };
    const sendKeys = async (...keys: string[]) => {
        await foreground();
        await run('xdotool', 'key', '--clearmodifiers', '--delay', '60', ...keys);
    };
    const reportFocus = async () => {
        // Let Orca finish speaking focus changes before Where Am I requests the same object.
        let settledCount: number | undefined;
        await until(async () => {
            orca?.check();
            dispatcher.check();
            const speech = await readReceiptsAfter(receipts, 0);
            const pending = speech.reduce((count, item) => count + (item.state === 'submitted' ? 1 : -1), 0);
            const settled = pending === 0;
            const quiet = settled && settledCount === speech.length;
            settledCount = settled ? speech.length : undefined;
            return quiet;
        }, 8000);
        await sendKeys('KP_Enter');
    };
    try {
        await until(async () => {
            dispatcher.check();
            return (await stat(socket).catch(() => undefined))?.isSocket() === true;
        }, 8000);
        await run('spd-say', '--wait', '--output-module=espeak-ng', 'FerroUI audio calibration');
        assert.ok((await readFile(pcm)).some(byte => byte !== 0), 'The native eSpeak output is silent.');
        await page.bringToFront();
        await until(async () => await activeProcess().catch(() => undefined) === String(codePid), 3000);
        const version = await run('orca', '--version');
        orca = launch('orca', ['-u', profile, '--enable=speech', '--disable=braille', `--debug-file=${debugLog}`], env);
        await until(async () => {
            orca?.check();
            dispatcher.check();
            return (await stat(receipts)).size > 0;
        }, 12_000);
        console.log(`Started isolated ${version} with native eSpeak PCM output.`);
    } catch (error) {
        const diagnostics = [String(error), orca?.output(), dispatcher.output(), await orcaLog()].filter(Boolean).join('\n');
        await close();
        throw new Error(`Could not start the isolated Orca speech check.\n${diagnostics}`,
            { cause: error });
    }

    async function hear(terms: readonly string[], action: () => Promise<void>, reportIfSilent = false): Promise<void> {
        await foreground();
        const start = (await stat(receipts)).size;
        await action();
        let added: OrcaReceipt[] = [];
        let completed: OrcaReceipt[] = [];
        let reportAfter = reportIfSilent ? Date.now() + 3000 : Infinity;
        try {
            await until(async () => {
                orca?.check();
                dispatcher.check();
                added = await readReceiptsAfter(receipts, start);
                completed = added.filter(item => item.state === 'completed' && item.audioBytes > 0);
                const speech = completed.map(item => item.text).join(' ').toLowerCase().replace(/\s+/g, ' ');
                if (terms.every(term => speech.includes(term.toLowerCase()))) return true;
                if (Date.now() >= reportAfter) {
                    reportAfter = Infinity;
                    await reportFocus();
                }
                return false;
            }, 12_000);
            await foreground();
        } catch (error) {
            throw new Error(`Orca did not complete ${terms.join(' and ')}. Receipts ${JSON.stringify(added.slice(-12))}.\n${await orcaLog()}`,
                { cause: error });
        }
        const audioBytes = completed.reduce((total, item) => total + item.audioBytes, 0);
        console.log(`Orca synthesized ${terms.join(' and ')} (${audioBytes} nonzero PCM bytes).`);
    }

    return {
        name: 'Orca',
        close,
        press: key => sendKeys(keysyms[key]),
        reportFocus,
        enterFocusMode: () => sendKeys('Insert+a', 'Insert+a'),
        hear,
        hearFocus: (terms, focus) => hear(terms, focus, true),
    };
}
