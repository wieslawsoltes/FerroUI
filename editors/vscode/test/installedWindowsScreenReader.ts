import { execFileSync, spawn } from 'node:child_process';
import { copyFile, mkdir, readFile, writeFile } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { until } from './wait';
import type { WindowsTestKey } from './installedWindowsPointer';

export interface InstalledScreenReader {
    press(key: WindowsTestKey): Promise<void>;
    hear(terms: readonly string[], action: () => Promise<void>): Promise<void>;
    close(): Promise<void>;
}

interface SpeechReceipt {
    state: 'submitted' | 'completed';
    text: string;
    audioBytes?: number;
}

const configuration = (driver: 'espeak' | 'silence') => `[general]
saveConfigurationOnExit = False
showWelcomeDialogAtStartup = False
playStartAndExitSounds = False
[speech]
synth = ${driver}
[mouse]
enableMouseTracking = False
[virtualBuffers]
enableOnPageLoad = False
[update]
autoCheck = False
askedAllowUsageStats = True
[development]
enableScratchpadDir = True
`;

export async function windowsScreenReader(executable: string, directory: string, plugin: string, codePid: number,
    press: InstalledScreenReader['press']): Promise<InstalledScreenReader> {
    try {
        execFileSync(executable, ['--check-running'], { timeout: 6000, windowsHide: true });
        throw new Error('Close the running NVDA instance before starting the isolated test.');
    } catch (error) {
        if ((error as { status?: number }).status !== 1) throw error;
    }

    const plugins = join(directory, 'scratchpad', 'globalPlugins', 'ferroui_speech');
    const speech = join(directory, 'speech.jsonl');
    const pcm = process.env.FERROUI_TEST_INSTALLED_NVDA_PCM === '1' ? join(directory, 'speech.pcm') : undefined;
    const ready = join(directory, 'speech.ready');
    const log = join(directory, 'nvda.log');
    const synthLog = async () => (await readFile(log, 'utf8').catch(() => '')).split(/\r?\n/)
        .filter(line => /loaded synthdriver|setsynth failed|synthdrivers|nvwave|wasapi|error running handler/i.test(line))
        .join('\n').slice(-2_500);
    await mkdir(plugins, { recursive: true });
    await Promise.all([
        copyFile(plugin, join(plugins, '__init__.py')),
        copyFile(join(dirname(plugin), 'pcm_output.py'), join(plugins, 'pcm_output.py')),
        writeFile(join(directory, 'nvda.ini'), configuration(pcm ? 'silence' : 'espeak')),
        writeFile(speech, ''),
    ]);
    const child = spawn(executable, ['--minimal', '--no-sr-flag', '--lang=en', '--log-level=20',
        '--config-path=' + directory, '--log-file=' + log], {
        env: { ...process.env, FERROUI_NVDA_CODE_PID: String(codePid), FERROUI_NVDA_SPEECH: speech, FERROUI_NVDA_PCM: pcm },
        stdio: 'ignore', windowsHide: true,
    });
    let startError: Error | undefined;
    let exited = false;
    child.on('error', error => { startError = error; });
    child.once('close', () => { exited = true; });
    const close = async () => {
        if (!exited) child.kill();
        await until(() => exited, 6000);
    };
    const checkProcess = () => {
        if (startError) throw startError;
        if (exited) throw new Error(`The isolated NVDA process exited with code ${child.exitCode}.`);
    };
    try {
        let version = '';
        await until(async () => {
            checkProcess();
            version = await readFile(ready, 'utf8').catch(() => '');
            return version.length > 0;
        }, 15_000);
        if (version.endsWith(' (silence)')) throw new Error(`The isolated NVDA test requires a working synthesizer. Started ${version}.`);
        if (pcm && !version.endsWith(' (espeak)')) throw new Error(`PCM capture requires eSpeak. Started ${version}.`);
        console.log(`Started isolated NVDA ${version} with ${pcm ? 'test PCM' : 'system audio'} output.`);
    } catch (error) {
        await close();
        throw new Error(`Could not start the isolated NVDA speech check.\n${await synthLog()}`, { cause: error });
    }

    return { press, close, async hear(terms, action) {
        const start = (await readFile(speech, 'utf8')).length;
        await action();
        let receipts: SpeechReceipt[] = [];
        let completed: SpeechReceipt[] = [];
        try {
            await until(async () => {
                checkProcess();
                const added = (await readFile(speech, 'utf8')).slice(start).split('\n');
                receipts = added.slice(0, -1).filter(Boolean).map(line => JSON.parse(line) as SpeechReceipt);
                completed = receipts.filter(item => item.state === 'completed' && (!pcm || (item.audioBytes ?? 0) > 0));
                const text = completed.map(item => item.text).join(' ').toLowerCase().replace(/\s+/g, ' ');
                return terms.every(term => text.includes(term.toLowerCase()));
            }, 12_000);
        } catch (error) {
            throw new Error(`NVDA did not complete ${terms.join(' and ')}. Receipts ${JSON.stringify(receipts.slice(-12))}.\n${await synthLog()}`,
                { cause: error });
        }
        const output = pcm ? ` (${completed.reduce((sum, item) => sum + (item.audioBytes ?? 0), 0)} nonzero PCM bytes)` : '';
        console.log(`NVDA synthesized ${terms.join(' and ')}${output}.`);
    } };
}
