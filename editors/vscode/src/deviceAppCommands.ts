import * as vscode from 'vscode';
import type { AndroidSessions } from './androidSessions';
import { hasAndroidProfiles, type AndroidMode, type AndroidRequest } from './androidTargets';
import { connectApp, withAppTarget } from './connectApp';
import type { IosAppRun } from './iosAppProfiles';
import { iosInspectorCredentials, type IosDeviceAttachRequest } from './iosDeviceAttachment';
import { iosDeviceRoute } from './iosDeviceReadiness';
import type { IosDeviceSessions } from './iosDeviceSessions';
import { hasIosDeviceProfiles } from './iosDeviceTargets';
import type { IosSimulatorSessions } from './iosSimulatorSessions';
import type { IosSimulatorRun } from './iosSimulatorTargets';
import type { AppRuntime } from './runtimeTargets';

export class DeviceAppCommands implements vscode.Disposable {
    private readonly subscriptions: vscode.Disposable[];

    constructor(private readonly ios: IosSimulatorSessions, private readonly devices: IosDeviceSessions, private readonly android: AndroidSessions,
        open: (runtime: AppRuntime) => void) {
        const context = () => {
            void vscode.commands.executeCommand('setContext', 'ferroui.mobileAppProfiles', this.ios.supported || hasAndroidProfiles());
        };
        void vscode.commands.executeCommand('setContext', 'ferroui.iosSimulatorHost', ios.supported);
        void vscode.commands.executeCommand('setContext', 'ferroui.iosDeviceHost', devices.supported);
        context();
        this.subscriptions = [
            vscode.workspace.onDidChangeWorkspaceFolders(context),
            vscode.workspace.onDidChangeConfiguration(event => { if (event.affectsConfiguration('ferroui.android.apps')) context(); }),
            vscode.commands.registerCommand('ferroui.appSessions.mobile', () => this.chooseAction()),
            vscode.commands.registerCommand('ferroui.iosDevice.check', (selection?: IosAppRun) => this.checkIosDevice(selection)),
            vscode.commands.registerCommand('ferroui.android.check', (device?: string) =>
                withAppTarget('Checking Android device', () => device ?? this.chooseAndroidDevice(),
                    (id, signal) => this.android.check(id, signal), async ({ device, connection }) => {
                        await vscode.window.showQuickPick([
                            { label: `$(${connection.status === 'ready' ? 'pass' : 'warning'}) ADB connection`, detail: connection.detail },
                            { label: '$(device-mobile) ' + (device.emulator ? 'Emulator' : 'Device'), detail: device.id },
                        ], { title: `Android Device Check · ${device.name}` });
                    })),
            ...(['run', 'debug'] as const).map(mode => vscode.commands.registerCommand(`ferroui.iosSimulator.${mode}`, (selection?: IosSimulatorRun) =>
                connectApp('Starting the iOS simulator app', () => selection ?? this.chooseIosApp(mode),
                    (request, signal) => this.ios.start(request, signal, mode === 'debug' ? { interactive: true } : undefined), open))),
            ...(['run', 'debug'] as const).map(mode => vscode.commands.registerCommand(`ferroui.iosDevice.${mode}`, (selection?: IosAppRun) =>
                connectApp('Connecting to the iOS device app', () => selection ?? this.chooseIosDeviceApp(mode),
                    (request, signal) => this.devices.open(request, signal, mode === 'debug' ? { interactive: true } : undefined), open))),
            vscode.commands.registerCommand('ferroui.iosDevice.attach', (selection?: IosDeviceAttachRequest) =>
                connectApp('Connecting to the running iOS app', () => selection ?? this.chooseIosAttachment(),
                    (request, signal) => this.devices.attach(request, signal), open)),
            ...(['run', 'debug', 'attach'] as const).map(mode => vscode.commands.registerCommand(`ferroui.android.${mode}`, (selection?: AndroidRequest) =>
                connectApp('Connecting to the Android app', () => selection ?? this.chooseAndroidApp(mode),
                    (request, signal) => this.android.open(request, mode === 'attach' ? 'attach' : 'run', signal,
                        mode === 'debug' ? { interactive: true } : undefined), open))),
        ];
    }

    private async chooseAction(): Promise<void> {
        const actions: { label: string; command: string }[] = [];
        if (this.ios.supported) actions.push(
            { label: 'Run iOS Simulator App', command: 'ferroui.iosSimulator.run' },
            { label: 'Run and Debug iOS Simulator App', command: 'ferroui.iosSimulator.debug' },
        );
        if (this.devices.supported && hasIosDeviceProfiles()) actions.push(
            { label: 'Run iOS Device App', command: 'ferroui.iosDevice.run' },
            { label: 'Run and Debug iOS Device App', command: 'ferroui.iosDevice.debug' },
            { label: 'Attach to iOS Device App', command: 'ferroui.iosDevice.attach' },
            { label: 'Check iOS Device', command: 'ferroui.iosDevice.check' },
        );
        if (hasAndroidProfiles()) actions.push(
            { label: 'Run Android App', command: 'ferroui.android.run' },
            { label: 'Run and Debug Android App', command: 'ferroui.android.debug' },
            { label: 'Attach to Android App', command: 'ferroui.android.attach' },
            { label: 'Check Android Device', command: 'ferroui.android.check' },
        );
        const action = actions.length === 1 ? actions[0]
            : await vscode.window.showQuickPick(actions, { title: 'Open Mobile App', placeHolder: 'Choose a device workflow' });
        if (action) await vscode.commands.executeCommand(action.command);
    }

    private async chooseIosApp(mode: 'run' | 'debug'): Promise<IosSimulatorRun | undefined> {
        const { supported, devices, apps } = await this.ios.targets(undefined, AbortSignal.timeout(10_000));
        if (!supported) throw new Error('iOS simulator sessions require a macOS workspace host.');
        if (!apps.length) throw new Error('Add a launch profile to ferroui.iosSimulator.apps in Workspace Settings.');
        const booted = devices.filter(device => device.booted);
        if (!booted.length) throw new Error('Boot an iOS simulator in Xcode or Simulator on the workspace Mac.');
        const app = await vscode.window.showQuickPick(apps.map(app => ({
            label: app.label, description: app.buildsBundle ? 'Build from Cargo' : app.bundleId, detail: vscode.Uri.parse(app.folder).fsPath, app,
        })), { title: mode === 'debug' ? 'Run and Debug iOS Simulator App' : 'Run iOS Simulator App',
            placeHolder: 'Choose the configured app' });
        if (!app) return;
        const device = await vscode.window.showQuickPick(booted.map(device => ({
            label: device.name, description: device.system, detail: device.id, device,
        })), { title: 'Select an iOS Simulator', placeHolder: 'Choose the run destination', matchOnDescription: true, matchOnDetail: true });
        if (device) return { device: device.device.id, profile: app.app.id, folder: app.app.folder };
    }

    private async chooseAndroidApp(mode: AndroidMode | 'debug'): Promise<AndroidRequest | undefined> {
        if (!hasAndroidProfiles()) throw new Error('Add a profile to ferroui.android.apps in Workspace Settings.');
        const { devices, apps } = await this.android.targets(undefined, AbortSignal.timeout(12_000));
        const available = devices.filter(device => device.status === 'device');
        if (!available.length) throw new Error('Start an Android emulator or authorize a connected device in ADB.');
        const app = await vscode.window.showQuickPick(apps.map(app => ({
            label: app.label, description: app.packageId, detail: vscode.Uri.parse(app.folder).fsPath, app,
        })), { title: { run: 'Run Android App', debug: 'Run and Debug Android App', attach: 'Attach to Android App' }[mode],
            placeHolder: 'Choose the configured Android app',
            matchOnDescription: true, matchOnDetail: true });
        if (!app) return;
        const device = await vscode.window.showQuickPick(available.map(device => ({
            label: device.name, description: device.emulator ? 'Emulator' : 'Device', detail: device.id, device,
        })), { title: 'Select an Android Device', placeHolder: 'Choose the app’s device', matchOnDescription: true, matchOnDetail: true });
        if (device) return { device: device.device.id, profile: app.app.id, folder: app.app.folder };
    }

    private async chooseAndroidDevice(): Promise<string | undefined> {
        const devices = await this.android.devices(AbortSignal.timeout(12_000));
        if (!devices.length) throw new Error('Connect a device or start an emulator to check it in ADB.');
        const selected = await vscode.window.showQuickPick(devices.map(device => ({
            label: device.name, description: device.status, detail: device.id, device,
        })), { title: 'Check Android Device', matchOnDescription: true, matchOnDetail: true });
        return selected?.device.id;
    }

    private async chooseIosDeviceApp(mode: 'run' | 'debug' | 'attach' | 'check'): Promise<IosAppRun | undefined> {
        if (!hasIosDeviceProfiles()) throw new Error('Add a launch profile to ferroui.iosDevice.apps in Workspace Settings.');
        const { supported, devices, apps } = await this.devices.targets(undefined, AbortSignal.timeout(10_000));
        if (!supported) throw new Error('iOS device sessions require a macOS workspace host.');
        const available = mode === 'check' ? devices : devices.filter(device => !iosDeviceRoute(device));
        if (!available.length) throw new Error('Connect an iPhone or iPad with Developer Mode enabled in Xcode’s Devices and Simulators window.');
        const app = await vscode.window.showQuickPick(apps.map(app => ({
            label: app.label, description: mode !== 'attach' && app.buildsBundle ? 'Build and sign from Cargo' : app.bundleId,
            detail: vscode.Uri.parse(app.folder).fsPath, app,
        })), { title: { run: 'Run iOS Device App', debug: 'Run and Debug iOS Device App', attach: 'Attach to iOS Device App', check: 'Check iOS Device' }[mode],
            placeHolder: 'Choose the configured app' });
        if (!app) return;
        const device = await vscode.window.showQuickPick(available.map(device => ({
            label: device.name, description: device.system,
            detail: iosDeviceRoute(device)?.detail ?? (device.status === 'connectable' ? `${device.id} · Check Xcode connection` : device.id),
            device,
        })), { title: 'Select an iOS Device', placeHolder: 'Choose the app’s device', matchOnDescription: true, matchOnDetail: true });
        if (device) return { device: device.device.id, profile: app.app.id, folder: app.app.folder };
    }

    private checkIosDevice(selection?: IosAppRun): Promise<void> {
        return withAppTarget('Checking iOS device', () => selection ?? this.chooseIosDeviceApp('check'),
            (request, signal) => this.devices.check(request, signal), async result => {
                const { connection, usbHelper, installsBundle } = result;
                const app = connection.status !== 'ready' ? 'Check the connection to read this app’s status.'
                    : connection.running ? 'The app is running.'
                    : connection.installed ? 'Installed and stopped.'
                    : installsBundle ? 'The selected profile installs the app on launch.' : 'Install the app or set appPath in this profile.';
                await vscode.window.showQuickPick([
                    { label: `$(${connection.status === 'ready' ? 'pass' : 'warning'}) Xcode connection`, detail: connection.detail },
                    { label: `$(package) ${result.bundleId}`, detail: app },
                    { label: '$(plug) USB inspector helper', detail: usbHelper.detail },
                ], { title: `iOS Device Check · ${result.device.name}` });
            });
    }

    private async chooseIosAttachment(): Promise<IosDeviceAttachRequest | undefined> {
        const selection = await this.chooseIosDeviceApp('attach');
        if (!selection) return;
        const port = await vscode.window.showInputBox({
            title: 'iOS Inspector Port', prompt: 'Enter the loopback port from the running app’s FerroUI MCP announcement',
            ignoreFocusOut: true, validateInput: value => /^\d{1,5}$/.test(value.trim()) && Number(value) > 0 && Number(value) <= 65_535
                ? undefined : 'Enter a port from 1 to 65535.',
        });
        if (port === undefined) return;
        const token = await vscode.window.showInputBox({
            title: 'iOS Inspector Bearer Token', prompt: 'Paste the running app’s FerroUI MCP bearer token',
            password: true, ignoreFocusOut: true, validateInput: value => iosInspectorCredentials(Number(port), value.trim())
                ? undefined : 'Enter the 64-digit hexadecimal bearer token.',
        });
        if (token !== undefined) return { ...selection, port: Number(port), token: token.trim() };
    }

    dispose(): void { this.subscriptions.forEach(subscription => subscription.dispose()); }
}
