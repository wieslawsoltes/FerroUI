import { runTests } from '@vscode/test-electron';
import { execFileSync } from 'node:child_process';
import { cp, mkdir, mkdtemp, readFile, rm, stat, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { basename, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { androidManagedWorkspace } from './androidManagedWorkspace.mjs';
import { androidNativeWorkspace } from './androidNativeWorkspace.mjs';
import { testVSCodeExecutable } from './vscodeDownload.mjs';
import { browserBuildWorkspace } from './browserBuildWorkspace.mjs';
import { browserDebugWorkspace } from './browserDebugWorkspace.mjs';
import { iosManagedWorkspace } from './iosManagedWorkspace.mjs';
import { iosNativeWorkspace } from './iosNativeWorkspace.mjs';

const extension = fileURLToPath(new URL('../', import.meta.url));
const sandbox = await mkdtemp(join(tmpdir(), 'ferroui-vscode-'));
const workspace = join(sandbox, 'workspace');
const profile = join(sandbox, 'profile');
const bin = resolve(process.env.FERROUI_TEST_BIN_DIR ?? join(extension, '../../target/debug'));
const executable = name => join(bin, name + (process.platform === 'win32' ? '.exe' : ''));
const simulator = process.env.FERROUI_TEST_IOS_SIMULATOR;
const iosDevice = process.env.FERROUI_TEST_IOS_DEVICE;
const iosDeviceNative = process.env.FERROUI_TEST_IOS_DEVICE_MANAGED === 'native';
const iosDeviceAttachPort = process.env.FERROUI_TEST_IOS_DEVICE_ATTACH_PORT;
const iosDebugExtensions = process.env.FERROUI_TEST_IOS_DEBUG_EXTENSIONS;
const simulatorManaged = process.env.FERROUI_TEST_IOS_MANAGED === '1';
const simulatorNative = process.env.FERROUI_TEST_IOS_MANAGED === 'native';
const android = process.env.FERROUI_TEST_ANDROID_DEVICE;
const androidDebugExtensions = process.env.FERROUI_TEST_ANDROID_DEBUG_EXTENSIONS;
const androidManaged = process.env.FERROUI_TEST_ANDROID_MANAGED === '1';
const androidNative = process.env.FERROUI_TEST_ANDROID_MANAGED === 'native';
const browser = process.env.FERROUI_TEST_BROWSER_URL;
const browserBuild = process.env.FERROUI_TEST_BROWSER_BUILD;
const browserDebugSite = process.env.FERROUI_TEST_BROWSER_DEBUG_SITE;
const browserDwarfExtensions = process.env.FERROUI_TEST_BROWSER_DWARF_EXTENSIONS;
const iosBundleValue = (bundle, key) => execFileSync('/usr/bin/plutil', ['-extract', key, 'raw', '-o', '-', join(bundle, 'Info.plist')],
    { encoding: 'utf8' }).trim();
try {
    let target = workspace;
    let targetSettings = {};
    let targetEnv;
    let iosDebugProgram;
    if (iosDebugExtensions && !simulator && !iosDevice) throw new Error('Select an iOS simulator or test device for debugger acceptance.');
    if ((simulatorManaged || simulatorNative) && !simulator) throw new Error('Set FERROUI_TEST_IOS_SIMULATOR for the source-build regression.');
    if (simulatorNative && !iosDebugExtensions) throw new Error('Set FERROUI_TEST_IOS_DEBUG_EXTENSIONS for native iOS source builds.');
    if (iosDeviceNative && (!iosDevice || !iosDebugExtensions)) {
        throw new Error('Set FERROUI_TEST_IOS_DEVICE and FERROUI_TEST_IOS_DEBUG_EXTENSIONS for signed iOS source-build acceptance.');
    }
    if (iosDeviceAttachPort && (!iosDevice || iosDeviceNative)) throw new Error('Choose a single physical iOS attach or build test.');
    if (androidDebugExtensions && !android) throw new Error('Set FERROUI_TEST_ANDROID_DEVICE for Android debugger acceptance.');
    if (androidNative && !androidDebugExtensions) throw new Error('Set FERROUI_TEST_ANDROID_DEBUG_EXTENSIONS for native Android source builds.');
    if ([simulator, iosDevice, android, androidManaged, browser, browserBuild, browserDebugSite, browserDwarfExtensions].filter(Boolean).length > 1) {
        throw new Error('Choose one platform acceptance fixture per run.');
    }
    if (simulator) {
        const appPath = process.env.FERROUI_TEST_IOS_SIMULATOR_APP;
        if (process.platform !== 'darwin') throw new Error('The iOS simulator tests require a workspace Mac with Xcode.');
        if (!simulatorNative && !appPath) {
            throw new Error('Set FERROUI_TEST_IOS_SIMULATOR_APP to the built Contact Review bundle on the workspace Mac.');
        }
        targetEnv = { FERROUI_TEST_IOS_SIMULATOR: simulator };
        const source = resolve(process.env.FERROUI_TEST_IOS_SIMULATOR_SOURCE ?? join(extension, '../..'));
        if (simulatorNative) {
            targetSettings = await iosNativeWorkspace(workspace, source);
            targetEnv.FERROUI_TEST_IOS_MANAGED_NATIVE = '1';
            targetEnv.CARGO_TARGET_DIR = process.env.CARGO_TARGET_DIR ?? join(sandbox, 'cargo');
        } else if (simulatorManaged) {
            const fixture = await iosManagedWorkspace(workspace, sandbox, resolve(appPath));
            targetSettings = fixture.settings;
            Object.assign(targetEnv, fixture.env, { FERROUI_TEST_IOS_SIMULATOR_SOURCE: source });
        } else {
            target = source;
            targetSettings = { 'ferroui.iosSimulator.apps': [{
                id: 'contact-review', label: 'Contact Review', bundleId: 'org.ferroui.simulator-inspector',
                appPath: resolve(appPath), args: ['--mcp', '--mcp-input'],
            }] };
        }
    } else if (iosDevice) {
        if (process.platform !== 'darwin') throw new Error('The iOS device tests require a workspace Mac with Xcode.');
        const source = resolve(process.env.FERROUI_TEST_IOS_DEVICE_SOURCE ?? join(extension, '../..'));
        targetEnv = { FERROUI_TEST_IOS_DEVICE: iosDevice };
        if (iosDeviceNative) {
            const bundleId = process.env.FERROUI_TEST_IOS_DEVICE_BUNDLE_ID;
            const identity = process.env.FERROUI_TEST_IOS_DEVICE_IDENTITY;
            const provision = process.env.FERROUI_TEST_IOS_DEVICE_PROVISION;
            if (!bundleId || !/^[0-9a-f]{40}$/i.test(identity ?? '') || !provision) {
                throw new Error('Set FERROUI_TEST_IOS_DEVICE_BUNDLE_ID, FERROUI_TEST_IOS_DEVICE_IDENTITY, and FERROUI_TEST_IOS_DEVICE_PROVISION.');
            }
            targetSettings = await iosNativeWorkspace(workspace, source, {
                bundleId, signing: { identity, provisioningProfile: resolve(provision) },
            });
            targetEnv.FERROUI_TEST_IOS_DEVICE_MANAGED_NATIVE = '1';
            targetEnv.CARGO_TARGET_DIR = process.env.CARGO_TARGET_DIR ?? join(sandbox, 'cargo');
        } else if (iosDeviceAttachPort) {
            const port = Number(iosDeviceAttachPort);
            const token = process.env.FERROUI_TEST_IOS_DEVICE_ATTACH_TOKEN;
            const bundleId = process.env.FERROUI_TEST_IOS_DEVICE_BUNDLE_ID;
            if (!Number.isInteger(port) || port < 1 || port > 65_535 || !/^[0-9a-f]{64}$/i.test(token ?? '') || !bundleId) {
                throw new Error('Supply a port, bearer token and bundle identifier for the independently running iOS fixture.');
            }
            target = source;
            targetSettings = { 'ferroui.iosDevice.apps': [{ id: 'contact-review', label: 'Contact Review', bundleId }] };
            const inetcat = process.env.FERROUI_TEST_IOS_DEVICE_INETCAT;
            if (inetcat) targetSettings['ferroui.iosDevice.inetcatPath'] = resolve(inetcat);
            if (iosDebugExtensions) {
                const app = process.env.FERROUI_TEST_IOS_DEVICE_APP;
                if (!app) throw new Error('Set FERROUI_TEST_IOS_DEVICE_APP to the matching signed bundle for USB debugger acceptance.');
                const bundle = resolve(app);
                if (iosBundleValue(bundle, 'CFBundleIdentifier') !== bundleId) throw new Error('The USB debugger bundle identifier does not match the test app.');
                const name = iosBundleValue(bundle, 'CFBundleExecutable');
                if (!name || name !== basename(name) || name === '.' || name === '..') throw new Error('The USB debugger bundle has an invalid executable name.');
                const program = join(bundle, name);
                if (!(await stat(program).catch(() => undefined))?.isFile()) throw new Error('The USB debugger bundle is missing its matching executable.');
                iosDebugProgram = program;
            }
            targetEnv.FERROUI_TEST_IOS_DEVICE_ATTACH_PORT = iosDeviceAttachPort;
            targetEnv.FERROUI_TEST_IOS_DEVICE_ATTACH_TOKEN = token;
        } else {
            const app = process.env.FERROUI_TEST_IOS_DEVICE_APP;
            if (!app) throw new Error('Set FERROUI_TEST_IOS_DEVICE_APP to the development-signed Contact Review test bundle.');
            const appPath = resolve(app);
            const bundleId = iosBundleValue(appPath, 'CFBundleIdentifier');
            target = source;
            targetSettings = { 'ferroui.iosDevice.apps': [{
                id: 'contact-review', label: 'Contact Review', bundleId, appPath, args: ['--mcp-stdio', '--mcp-input'],
            }] };
        }
    } else if (androidManaged) {
        const fixture = await androidManagedWorkspace(workspace, sandbox);
        targetSettings = fixture.settings;
        targetEnv = fixture.env;
    } else if (android) {
        const apkPath = process.env.FERROUI_TEST_ANDROID_APK;
        const adbPath = process.env.FERROUI_TEST_ANDROID_ADB;
        if (!adbPath) throw new Error('Set FERROUI_TEST_ANDROID_ADB to the workspace host’s ADB executable.');
        const source = resolve(process.env.FERROUI_TEST_ANDROID_SOURCE ?? join(extension, '../..'));
        const app = !androidNative && apkPath ? {
            id: 'service-review', label: 'Service Review', packageId: 'org.ferroui.androidinspector', apkPath: resolve(apkPath),
        } : undefined;
        targetEnv = { FERROUI_TEST_ANDROID_DEVICE: android };
        if (androidNative) {
            targetSettings = await androidNativeWorkspace(workspace, source, resolve(adbPath));
            targetEnv.FERROUI_TEST_ANDROID_MANAGED_NATIVE = '1';
            targetEnv.CARGO_TARGET_DIR = process.env.CARGO_TARGET_DIR ?? join(sandbox, 'cargo');
        } else {
            if (!app) throw new Error('Set FERROUI_TEST_ANDROID_APK for the prebuilt Service Review fixture.');
            target = source;
            targetSettings = { 'ferroui.android.adbPath': resolve(adbPath), 'ferroui.android.apps': [app] };
        }
        if (androidDebugExtensions) {
            if (app) {
                const symbols = process.env.FERROUI_TEST_ANDROID_DEBUG_SYMBOLS;
                if (!symbols) throw new Error('Set FERROUI_TEST_ANDROID_DEBUG_SYMBOLS to the matching unstripped libandroid_inspector.so.');
                app.symbolFiles = [resolve(symbols)];
            }
            const adapter = process.env.FERROUI_TEST_ANDROID_LLDB_DAP ?? (process.platform === 'darwin'
                ? execFileSync('/usr/bin/xcrun', ['--find', 'lldb-dap'], { encoding: 'utf8' }).trim() : undefined);
            if (adapter) targetSettings['lldb-dap.executable-path'] = resolve(adapter);
            targetSettings.launch = { configurations: [{ name: 'Attach to Service Review', type: 'lldb-dap', request: 'attach',
                'gdb-remote-port': '${command:ferroui.android.debugPort}' }] };
            targetEnv.FERROUI_TEST_ANDROID_DEBUG = '1';
        }
    } else if (browser || browserBuild || browserDebugSite || browserDwarfExtensions) {
        const chrome = process.env.FERROUI_TEST_BROWSER_EXECUTABLE;
        const toolkit = resolve(process.env.FERROUI_TEST_BROWSER_SOURCE ?? join(extension, '../..'));
        targetSettings = { ...(chrome ? { 'ferroui.browser.executablePath': resolve(chrome) } : {}) };
        if (browserBuild || browserDwarfExtensions) {
            await browserBuildWorkspace(workspace, toolkit);
            targetSettings['ferroui.browser.apps'] = [{ id: 'dispatch-check', label: 'Dispatch Check',
                build: { application: 'dispatch-check', toolchain: toolkit, debugSymbols: Boolean(browserDwarfExtensions) } }];
            targetEnv = { CARGO_TARGET_DIR: process.env.CARGO_TARGET_DIR ?? join(sandbox, 'cargo') };
            if (browserDwarfExtensions) targetEnv.FERROUI_TEST_BROWSER_RUST_DEBUG = '1';
            else targetEnv.FERROUI_TEST_BROWSER_BUILD = browserBuild;
            const buildTimeout = process.env.FERROUI_TEST_BROWSER_BUILD_TIMEOUT_MS;
            if (buildTimeout) targetEnv.FERROUI_TEST_BROWSER_BUILD_TIMEOUT_MS = buildTimeout;
        } else if (browserDebugSite) {
            const debugToolkit = await browserDebugWorkspace(workspace, sandbox, resolve(browserDebugSite));
            targetSettings['ferroui.browser.apps'] = [{ id: 'debug-dispatch', label: 'Dispatch Desk',
                build: { application: 'live_inspector', toolchain: debugToolkit } }];
            targetEnv = { FERROUI_TEST_BROWSER_DEBUG: '1', FERROUI_TEST_BROWSER_DEBUG_SITE: resolve(browserDebugSite),
                CARGO_TARGET_DIR: join(sandbox, 'cargo') };
        } else {
            target = toolkit;
            targetSettings['ferroui.browser.apps'] = [{ id: 'dispatch-desk', label: 'Dispatch Desk', url: browser }];
            targetEnv = { FERROUI_TEST_BROWSER_URL: browser };
        }
    } else {
        await cp(join(extension, 'test/fixtures'), workspace, { recursive: true });
        const animation = join(workspace, 'animation_view.rs');
        // Seed the CRLF fixture before VS Code watches or loads its text model.
        await writeFile(animation, (await readFile(animation, 'utf8')).replace(/\r?\n/g, '\r\n'));
        await mkdir(join(workspace, 'Assets'));
        await writeFile(join(workspace, 'Assets', 'Preview Image.png'), Buffer.from(
            'iVBORw0KGgoAAAANSUhEUgAAAAQAAAAECAIAAAAmkwkpAAAAE0lEQVR4nGNMjb3OAANMcBZeDgBQdAGhOsFZtwAAAABJRU5ErkJggg==', 'base64'));
    }
    if (iosDebugExtensions) {
        targetSettings['lldb-dap.executable-path'] = execFileSync('/usr/bin/xcrun', ['--find', 'lldb-dap'], { encoding: 'utf8' }).trim();
        const processId = '${command:ferroui.hotReload.processId}';
        const processTarget = iosDevice
            ? { attachCommands: ['!device select ${command:ferroui.iosDevice.id}', `!device process attach -p ${processId}`] }
            : { pid: processId };
        targetSettings.launch = { configurations: [{ name: 'Attach to Contact Review', type: 'lldb-dap', request: 'attach', ...processTarget,
            ...(iosDebugProgram ? { program: iosDebugProgram } : {}) }] };
        targetEnv.FERROUI_TEST_IOS_DEBUG = '1';
    }
    await mkdir(join(profile, 'User'), { recursive: true });
    const extensions = iosDebugExtensions ?? androidDebugExtensions ?? browserDwarfExtensions;
    await writeFile(join(profile, 'User/settings.json'), JSON.stringify({
        ...targetSettings,
        'ferroui.languageServer.path': executable('ferroui-xaml-lsp'),
        'ferroui.preview.path': executable('ferroui-designer-preview'),
        'workbench.startupEditor': 'none',
        'telemetry.telemetryLevel': 'off',
        'files.autoSave': 'off',
        'files.enableTrash': false,
    }));
    await runTests({
        extensionDevelopmentPath: extension,
        extensionTestsPath: join(extension, 'dist/test.js'),
        vscodeExecutablePath: await testVSCodeExecutable(process.env.FERROUI_TEST_VSCODE, {
            version: process.env.FERROUI_TEST_VSCODE_VERSION,
            extensionDevelopmentPath: extension,
        }),
        extensionTestsEnv: targetEnv,
        launchArgs: [target, '--user-data-dir', profile, '--extensions-dir', extensions ? resolve(extensions) : join(sandbox, 'extensions'),
            '--skip-welcome', '--skip-release-notes', '--disable-workspace-trust'],
    });
} finally {
    await rm(sandbox, { recursive: true, force: true, maxRetries: 3 });
}
