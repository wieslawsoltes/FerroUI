import { runTests } from '@vscode/test-electron';
import { constants } from 'node:fs';
import { access, cp, mkdir, mkdtemp, readFile, realpath, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { prepareInstalledRuntime } from './installedRuntimeWorkspace.mjs';
import { installVsix } from './vscodeCli.mjs';
import { testVSCodeExecutable } from './vscodeDownload.mjs';

const extension = fileURLToPath(new URL('../', import.meta.url));
const toolkit = resolve(extension, '../..');
const [vsixPath] = process.argv.slice(2);
if (!vsixPath) throw new Error('Pass the VSIX built for the current workspace host.');
const vsix = resolve(vsixPath);
const manifest = JSON.parse(await readFile(join(extension, 'package.json'), 'utf8'));
const minimum = manifest.engines.vscode.replace(/^\^/, '');
const runtimeEnabled = process.env.FERROUI_TEST_INSTALLED_RUNTIME === '1';
const gestureMode = process.env.FERROUI_TEST_INSTALLED_GESTURES;
const gesturesEnabled = gestureMode === '1' || gestureMode === 'placement';
const orca = process.env.FERROUI_TEST_INSTALLED_ORCA === '1';
if (orca && (process.platform !== 'linux' || gestureMode !== '1' || !process.env.DISPLAY || !process.env.DBUS_SESSION_BUS_ADDRESS)) {
    throw new Error('Orca needs the full Linux suite on an X11 display with a session bus. Use test/linuxScreenReader/run.sh.');
}
const voiceOver = process.env.FERROUI_TEST_INSTALLED_VOICEOVER === '1';
if (voiceOver && (process.platform !== 'darwin' || gestureMode !== '1')) {
    throw new Error('VoiceOver needs the full installed workbench suite on a macOS desktop.');
}
const windowsPointer = process.env.FERROUI_TEST_INSTALLED_WINDOWS_POINTER === '1';
if (windowsPointer && (process.platform !== 'win32' || !gesturesEnabled)) {
    throw new Error('Windows desktop input requires Windows and FERROUI_TEST_INSTALLED_GESTURES=1 or placement.');
}
const nvda = process.env.FERROUI_TEST_INSTALLED_NVDA ? resolve(process.env.FERROUI_TEST_INSTALLED_NVDA) : undefined;
const nvdaPcm = process.env.FERROUI_TEST_INSTALLED_NVDA_PCM === '1';
if (nvdaPcm && !nvda) throw new Error('PCM output requires a portable NVDA executable.');
if (nvda) {
    if (!windowsPointer || gestureMode !== '1') throw new Error('The NVDA check requires the full installed Windows desktop suite.');
    await access(nvda, constants.X_OK);
}
const debuggerPath = process.env.FERROUI_TEST_INSTALLED_LLDB_DAP ? resolve(process.env.FERROUI_TEST_INSTALLED_LLDB_DAP) : undefined;
if (debuggerPath) {
    if (!runtimeEnabled) throw new Error('Set FERROUI_TEST_INSTALLED_RUNTIME=1 to run installed debugger acceptance.');
    await access(debuggerPath, constants.X_OK);
}

const failedVersions = new Set();
for (const [version, supplied] of [[minimum, process.env.FERROUI_TEST_VSCODE_MIN], ['stable', process.env.FERROUI_TEST_VSCODE]]) {
    let sandbox;
    let runtime;
    try {
        const executable = await testVSCodeExecutable(supplied, { version });
        sandbox = await mkdtemp(join(tmpdir(), 'ferroui-installed-'));
        // Cargo records canonical source paths in the test app's debug information.
        sandbox = await realpath(sandbox);
        const workspace = join(sandbox, 'workspace');
        const profile = join(sandbox, 'profile');
        const extensions = join(sandbox, 'extensions');
        const driver = join(sandbox, 'driver');
        const args = ['--user-data-dir', profile, '--extensions-dir', extensions];
        const rendererArgs = gesturesEnabled ? [
            '--remote-debugging-port=0', '--remote-debugging-address=127.0.0.1',
            '--disable-renderer-backgrounding', '--disable-background-timer-throttling',
            '--disable-backgrounding-occluded-windows',
        ] : [];
        await mkdir(join(profile, 'User'), { recursive: true });
        await mkdir(driver);
        await cp(join(extension, 'test/fixtures'), workspace, { recursive: true });
        if (gesturesEnabled) {
            await cp(join(toolkit, 'docs/designer/samples/scenarios/Baselines/status.png'), join(workspace, 'PlacementBadge.png'));
            await cp(join(toolkit, 'docs/designer/samples/ClipSequence.xaml'), join(workspace, 'ClipSequence.xaml'));
        }
        if (gestureMode === '1') {
            for (const file of ['status.rs', 'status.ferroui-scenario.json']) {
                await cp(join(toolkit, 'docs/designer/samples/scenarios', file), join(workspace, file));
            }
        }
        if (runtimeEnabled) runtime = await prepareInstalledRuntime(workspace, sandbox, toolkit, Boolean(debuggerPath));
        const contributes = debuggerPath ? {
            breakpoints: [{ language: 'rust' }],
            debuggers: [{ type: 'lldb-dap', label: 'LLDB', program: debuggerPath }],
        } : undefined;
        const activation = debuggerPath ? { main: './adapter.cjs', activationEvents: ['onDebugResolve:lldb-dap'] } : {};
        if (debuggerPath) await cp(join(extension, 'test/installedAdapter.cjs'), join(driver, 'adapter.cjs'));
        await writeFile(join(driver, 'package.json'), JSON.stringify({ name: 'ferroui-vsix-driver', publisher: 'ferroui-test',
            version: '0.0.0', engines: { vscode: manifest.engines.vscode }, contributes, ...activation }));
        await writeFile(join(profile, 'User/settings.json'), JSON.stringify({
            'workbench.startupEditor': 'none', 'telemetry.telemetryLevel': 'off', ...runtime?.settings,
            ...(gesturesEnabled ? {
                'chat.disableAIFeatures': true, 'window.zoomLevel': -1, 'window.newWindowDimensions': 'maximized',
            } : {}),
            ...(gestureMode === '1' ? { 'files.simpleDialog.enable': true } : {}),
            ...(nvda || orca || voiceOver ? { 'editor.accessibilitySupport': 'on' } : {}),
        }));
        await installVsix(executable, [...args, '--install-extension', vsix]);
        await runTests({ vscodeExecutablePath: executable, extensionDevelopmentPath: driver,
            extensionTestsPath: join(extension, 'dist/installed-test.js'),
            extensionTestsEnv: {
                FERROUI_TEST_INSTALLED_ROOT: extensions, ...runtime?.environment,
                // The scenario fixture uses its own Git repository and config.
                ...(gestureMode === '1' ? { GIT_CONFIG_COUNT: '0' } : {}),
                ...(gesturesEnabled ? {
                    FERROUI_TEST_INSTALLED_GESTURE_PROFILE: profile, FERROUI_TEST_INSTALLED_GESTURES: gestureMode,
                } : {}),
                ...(windowsPointer ? { FERROUI_TEST_WINDOWS_POINTER_SCRIPT: join(extension, 'test/windowsPointer/run.ps1') } : {}),
                ...(nvda ? {
                    FERROUI_TEST_INSTALLED_NVDA: nvda,
                    FERROUI_TEST_INSTALLED_NVDA_PCM: nvdaPcm ? '1' : '0',
                    FERROUI_TEST_NVDA_PROFILE: join(sandbox, 'nvda'),
                    FERROUI_TEST_NVDA_PLUGIN: join(extension, 'test/windowsScreenReader/ferroui_speech.py'),
                } : {}),
                ...(orca ? {
                    FERROUI_TEST_ORCA_PROFILE: join(sandbox, 'orca'),
                    FERROUI_TEST_ORCA_CUSTOMIZATION: join(extension, 'test/linuxScreenReader/orca_customizations.py'),
                } : {}),
                ...(voiceOver ? { FERROUI_TEST_INSTALLED_VOICEOVER: '1' } : {}),
                FERROUI_TEST_HOSTED_SOURCE: process.env.FERROUI_TEST_HOSTED_SOURCE ?? join(toolkit, 'samples/TodoWorkbench'),
            },
            launchArgs: [workspace, ...args, ...rendererArgs, ...(orca || voiceOver ? ['--force-renderer-accessibility'] : []),
                '--skip-welcome', '--skip-release-notes', '--disable-workspace-trust'] });
    } catch (error) {
        failedVersions.add(version);
        console.error(`The installed VS Code ${version} check failed.`, error);
    } finally {
        try { runtime?.clean(); }
        catch (error) {
            failedVersions.add(version);
            console.error(`The installed VS Code ${version} fixture could not be cleaned.`, error);
        }
        try { if (sandbox) await rm(sandbox, { recursive: true, force: true, maxRetries: 3 }); }
        catch (error) {
            failedVersions.add(version);
            console.error(`The installed VS Code ${version} profile and workspace could not be cleaned.`, error);
        }
    }
}
if (failedVersions.size) throw new Error(`Installed package checks failed for VS Code ${[...failedVersions].join(', ')}.`);
