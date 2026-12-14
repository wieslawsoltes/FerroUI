import { randomUUID } from 'node:crypto';
import * as vscode from 'vscode';
import { noStoppedDebugger, type DebuggerStatus } from './debuggerPause';
import type { HotReload } from './hotReload';
import { RuntimeClient, type RuntimeEndpoint } from './runtimeClient';
import { localMcpEndpoint, type RuntimeMcpEndpoint } from './runtimeMcp';
import type { AndroidRuntimeTarget, AppRuntime, BrowserRuntimeTarget, IosDeviceRuntimeTarget, IosRuntimeTarget, PlatformRuntime, RuntimeKind, RuntimeTarget } from './runtimeTargets';

export type { AppRuntime, RuntimeTarget } from './runtimeTargets';

export interface RuntimeSummary {
    runtime: AppRuntime;
    kind: RuntimeKind;
    label: string;
    status: string;
    generation: number | null;
    available: boolean;
    debuggerAttached?: boolean;
    debuggerPaused?: boolean;
    debuggerGeneration?: number;
    pid?: number;
    app_session?: string;
    simulator?: IosRuntimeTarget;
    iosDevice?: IosDeviceRuntimeTarget;
    android?: AndroidRuntimeTarget;
    browser?: BrowserRuntimeTarget;
}

interface Connection { endpoint: RuntimeEndpoint; generation: number }
type ExternalKind = PlatformRuntime | { kind: 'attached' };
export interface RuntimeDebugger {
    statusFor(generation: number | undefined): DebuggerStatus | undefined;
    continueStopped(signal?: AbortSignal): Promise<void> | undefined;
}
interface Attachment {
    runtime: AppRuntime;
    label: string;
    target: ExternalKind;
    connection?: Connection;
    status?: string;
    debugger?: RuntimeDebugger;
}

/** Credentials stay in the workspace extension host. Public summaries use stable session IDs. */
export class RuntimeConnections implements vscode.Disposable {
    private readonly changed = new vscode.EventEmitter<void>();
    readonly onDidChange = this.changed.event;
    private readonly debuggerChanged = new vscode.EventEmitter<void>();
    readonly onDidChangeDebugger = this.debuggerChanged.event;
    private readonly subscriptions: vscode.Disposable[];
    private readonly lifetime = new AbortController();
    private readonly managed = new Map<AppRuntime, Connection>();
    private readonly external = new Map<AppRuntime, Attachment>();
    private activeAttachment?: AppRuntime;
    private nextGeneration = Date.now() * 1024;

    constructor(private readonly reload: HotReload) {
        this.subscriptions = [
            reload.onDidChangeRuntime(() => this.syncManaged()),
            vscode.commands.registerCommand('ferroui.mcp.attach', () => this.attachInteractive()),
            vscode.commands.registerCommand('ferroui.mcp.detach', (runtime?: AppRuntime) => this.detachInteractive(runtime)),
        ];
    }

    targets(): RuntimeSummary[] {
        if (!this.trusted()) return [];
        const managed = this.reload.runs().map((run): RuntimeSummary => {
            const { status, debuggerAttached, debuggerPaused } = run.state;
            return {
                runtime: run.runtime, kind: 'managed', label: run.label, status, debuggerAttached, debuggerPaused, debuggerGeneration: run.processGeneration,
                app_session: run.id, pid: run.pid, generation: this.revision(run.runtime) ?? null, available: this.managed.has(run.runtime),
            };
        });
        return managed.concat([...this.external.values()].map(({ runtime, label, connection, status, target, debugger: controller }): RuntimeSummary => {
            const debuggerStatus = controller?.statusFor(connection?.generation);
            return {
                ...target, runtime, label, generation: connection?.generation ?? null, available: Boolean(connection),
                status: status ?? externalStatus(target), debuggerAttached: debuggerStatus?.attached, debuggerPaused: debuggerStatus?.paused,
                debuggerGeneration: debuggerStatus && connection?.generation,
                ...(target.kind === 'android' ? { pid: target.android.pid } : target.kind === 'browser' ? { pid: target.browser.pid }
                    : target.kind === 'simulator' ? { pid: target.simulator.pid } : target.kind === 'ios-device' ? { pid: target.iosDevice.pid } : {}),
            };
        }));
    }

    defaultRuntime(): AppRuntime | undefined {
        const targets = this.targets();
        const active = this.resolve('managed');
        return targets.find(target => target.runtime === active && target.available)?.runtime
            ?? targets.find(target => target.available)?.runtime ?? targets.find(target => target.runtime === active)?.runtime ?? targets[0]?.runtime;
    }

    describe(target: RuntimeTarget): RuntimeSummary | undefined {
        const runtime = this.resolve(target);
        return this.targets().find(summary => summary.runtime === runtime);
    }

    async continueDebugger(runtime: AppRuntime, generation: number, signal?: AbortSignal): Promise<RuntimeSummary> {
        signal?.throwIfAborted();
        const current = this.describe(runtime);
        if (current?.runtime !== runtime || current.debuggerGeneration !== generation) {
            throw new Error('Read the current debugger generation with ferroui_app_sessions.');
        }
        if (!current.debuggerPaused) throw new Error(noStoppedDebugger);
        const run = this.reload.runs().find(item => item.runtime === runtime);
        const continuing = run ? run.continueDebugger(generation, signal) : this.external.get(runtime)?.debugger?.continueStopped(signal);
        if (!continuing) throw new Error(noStoppedDebugger);
        await continuing;
        signal?.throwIfAborted();
        const next = this.describe(runtime);
        if (next?.debuggerGeneration !== generation) throw new Error('The app changed while continuing its debugger.');
        return next;
    }

    httpEndpoints(): { target: RuntimeSummary; endpoint: RuntimeMcpEndpoint }[] {
        return this.targets().flatMap(target => {
            const endpoint = this.get(target.runtime);
            return endpoint && 'url' in endpoint && !endpoint.openStream ? [{ target, endpoint }] : [];
        });
    }

    revision(target: RuntimeTarget): number | undefined { return this.connection(target)?.generation; }
    get(target: RuntimeTarget): RuntimeEndpoint | undefined { return this.connection(target)?.endpoint; }

    client(target: RuntimeTarget): RuntimeClient | undefined {
        const runtime = this.resolve(target);
        const connection = runtime && this.connection(runtime);
        if (runtime && connection) return this.clientFor(runtime, connection);
    }

    private clientFor(runtime: AppRuntime, connection: Connection): RuntimeClient {
        const { endpoint } = connection;
        // The Chromium channel gates its own requests against the current document.
        if (runtime.startsWith('browser:') || runtime.startsWith('attached:')) return new RuntimeClient(endpoint);
        const managed = runtime.startsWith('managed:');
        const read = () => {
            if (this.connection(runtime) !== connection) return false;
            const status = managed ? this.reload.runs().find(run => run.runtime === runtime)?.debuggerStatus
                : this.external.get(runtime)?.debugger?.statusFor(connection.generation);
            return status?.paused === true;
        };
        const debuggerChanged = managed ? this.reload.onDidChangeRuns : this.onDidChangeDebugger;
        return new RuntimeClient(endpoint, {
            get paused() { return read(); },
            onDidChange: listener => {
                const notify = () => listener(read());
                const connectionChange = this.onDidChange(notify);
                const debuggerChange = debuggerChanged(notify);
                return () => { connectionChange.dispose(); debuggerChange.dispose(); };
            },
        });
    }

    session(target: RuntimeTarget) {
        const runtime = this.resolve(target);
        const connection = runtime && this.connection(runtime);
        if (!runtime || !connection) {
            if (target === 'managed') throw new Error('Start a managed FerroUI application with MCP inspection enabled.');
            if (target === 'attached') throw new Error('Attach an authenticated FerroUI application first.');
            throw new Error('This app inspector is unavailable. Read ferroui_app_sessions for the current sessions.');
        }
        const { endpoint, generation } = connection;
        return { runtime, endpoint, generation, current: () => this.connection(runtime) === connection,
            createClient: () => this.clientFor(runtime, connection) };
    }

    async attach(url: string, token: string, name?: string, signal?: AbortSignal): Promise<RuntimeSummary> {
        if (!this.trusted()) throw new Error('Open a trusted workspace before attaching to a FerroUI app.');
        if (!localMcpEndpoint(url) || !/^[a-fA-F0-9]{64}$/.test(token)) throw new Error('Supply the loopback MCP address and its bearer token.');
        const endpoint = new URL(url).toString();
        const cancellation = signal ? AbortSignal.any([signal, this.lifetime.signal]) : this.lifetime.signal;
        cancellation.throwIfAborted();
        const probe = new RuntimeClient({ url: endpoint, token });
        const abort = () => probe.dispose();
        cancellation.addEventListener('abort', abort, { once: true });
        // Authenticate and read the catalog. Studio can expose tools without native window inspection.
        try { await probe.supports('list_windows'); }
        catch {
            cancellation.throwIfAborted();
            throw new Error('Could not authenticate to the running FerroUI app. Check its endpoint and bearer token.');
        } finally {
            cancellation.removeEventListener('abort', abort);
            probe.dispose();
        }
        cancellation.throwIfAborted();
        if (!this.trusted()) throw new Error('The trusted workspace closed while connecting.');
        const existing = this.attachments().find(item => {
            const current = item.connection?.endpoint;
            return current && 'url' in current && current.url === endpoint;
        });
        const runtime: AppRuntime = existing?.runtime ?? `attached:${randomUUID()}`;
        const label = name?.trim() || existing?.label || `Attached · ${new URL(endpoint).host}`;
        this.external.set(runtime, { runtime, label, target: { kind: 'attached' },
            connection: { endpoint: { url: endpoint, token }, generation: ++this.nextGeneration } });
        this.activeAttachment = runtime;
        this.changed.fire();
        return this.describe(runtime)!;
    }

    detach(runtime: AppRuntime): void {
        const attachment = this.external.get(runtime);
        if (!attachment) throw new Error('Select an attached app session.');
        if (attachment.target.kind === 'simulator') throw new Error('Stop this iOS simulator app from App Sessions or with ferroui_ios_simulator_stop.');
        if (attachment.target.kind === 'ios-device') throw new Error('Close this iOS device session from App Sessions or with ferroui_ios_device_stop.');
        if (attachment.target.kind === 'android') throw new Error('Close this Android session from App Sessions or with ferroui_android_stop.');
        if (attachment.target.kind === 'browser') throw new Error('Close this browser session from App Sessions or with ferroui_browser_stop.');
        this.external.delete(runtime);
        if (this.activeAttachment === runtime) this.activeAttachment = this.attachments().at(-1)?.runtime;
        this.changed.fire();
    }

    addPlatform(target: PlatformRuntime, label: string, endpoint: RuntimeEndpoint, controller?: RuntimeDebugger): RuntimeSummary {
        return this.addExternal(target, label, { endpoint, generation: ++this.nextGeneration }, undefined, controller);
    }

    beginBrowser(target: BrowserRuntimeTarget, label: string, controller?: RuntimeDebugger): RuntimeSummary {
        return this.addExternal({ kind: 'browser', browser: target }, label, undefined, 'Browser build queued', controller);
    }

    beginAndroid(target: AndroidRuntimeTarget, label: string, controller: RuntimeDebugger): RuntimeSummary {
        return this.addExternal({ kind: 'android', android: target }, label, undefined, 'Android build queued', controller);
    }

    beginSimulator(target: IosRuntimeTarget, label: string, controller: RuntimeDebugger): RuntimeSummary {
        return this.addExternal({ kind: 'simulator', simulator: target }, label, undefined, 'iOS simulator build queued', controller);
    }

    beginIosDevice(target: IosRuntimeTarget, label: string, controller: RuntimeDebugger): RuntimeSummary {
        return this.addExternal({ kind: 'ios-device', iosDevice: target }, label, undefined, 'iOS device build queued', controller);
    }

    updateIosDevice(runtime: AppRuntime, status: string, process?: { pid: number; endpoint: RuntimeEndpoint } | null): void {
        const item = this.external.get(runtime);
        if (item?.target.kind !== 'ios-device') return;
        item.status = status;
        if (process !== undefined) {
            item.connection = process ? { endpoint: process.endpoint, generation: ++this.nextGeneration } : undefined;
            item.target = { kind: 'ios-device', iosDevice: { ...item.target.iosDevice, pid: process?.pid } };
        }
        this.changed.fire();
    }

    updateSimulator(runtime: AppRuntime, status: string, process?: { pid: number; endpoint: RuntimeEndpoint } | null): void {
        const item = this.external.get(runtime);
        if (item?.target.kind !== 'simulator') return;
        item.status = status;
        if (process !== undefined) {
            item.connection = process ? { endpoint: process.endpoint, generation: ++this.nextGeneration } : undefined;
            item.target = { kind: 'simulator', simulator: { ...item.target.simulator, pid: process?.pid } };
        }
        this.changed.fire();
    }

    updateAndroid(runtime: AppRuntime, status: string, process?: { pid: number; debuggable: boolean; endpoint: RuntimeEndpoint } | null): void {
        const item = this.external.get(runtime);
        if (item?.target.kind !== 'android') return;
        item.status = status;
        if (process !== undefined) {
            item.connection = process ? { endpoint: process.endpoint, generation: ++this.nextGeneration } : undefined;
            item.target = { kind: 'android', android: { ...item.target.android, pid: process?.pid, debuggable: process?.debuggable ?? false } };
        }
        this.changed.fire();
    }

    /** Status updates preserve the exact inspector identity. Swapping a page retires that connection. */
    updateBrowser(runtime: AppRuntime, status: string, page?: { url: string; pid?: number; endpoint: RuntimeEndpoint } | null): void {
        const item = this.external.get(runtime);
        if (item?.target.kind !== 'browser') return;
        item.status = status;
        if (page !== undefined) {
            item.connection = page ? { endpoint: page.endpoint, generation: ++this.nextGeneration } : undefined;
            item.target = { kind: 'browser', browser: { ...item.target.browser, url: page?.url, pid: page?.pid, paused: undefined } };
        }
        this.changed.fire();
    }

    setBrowserPaused(runtime: AppRuntime, generation: number, paused: boolean): void {
        const item = this.external.get(runtime);
        if (item?.target.kind !== 'browser' || item.connection?.generation !== generation
            || Boolean(item.target.browser.paused) === paused) return;
        item.target = { kind: 'browser', browser: { ...item.target.browser, paused: paused || undefined } };
        this.changed.fire();
    }

    notifyDebuggerChanged(runtime: AppRuntime | undefined): void {
        if (runtime && this.external.has(runtime)) this.debuggerChanged.fire();
    }

    private addExternal(target: PlatformRuntime, label: string, connection?: Connection, status?: string,
        controller?: RuntimeDebugger): RuntimeSummary {
        if (!this.trusted()) throw new Error('Open a trusted workspace before connecting an app.');
        const runtime: AppRuntime = `${target.kind}:${randomUUID()}`;
        this.external.set(runtime, { runtime, label, connection, target, status, debugger: controller });
        this.changed.fire();
        return this.describe(runtime)!;
    }

    removePlatform(runtime: AppRuntime): void {
        const connection = this.external.get(runtime);
        if (connection && connection.target.kind !== 'attached' && this.external.delete(runtime)) this.changed.fire();
    }

    private attachments(): Attachment[] {
        return [...this.external.values()].filter(item => item.target.kind === 'attached');
    }

    private resolve(target: RuntimeTarget): AppRuntime | undefined {
        if (target === 'managed') {
            const active = this.reload.active;
            return active ? `managed:${active}` : undefined;
        }
        if (target === 'attached') return this.activeAttachment;
        return target;
    }

    private connection(target: RuntimeTarget): Connection | undefined {
        if (!this.trusted()) return;
        const runtime = this.resolve(target);
        return runtime && (this.managed.get(runtime) ?? this.external.get(runtime)?.connection) || undefined;
    }

    private syncManaged(): void {
        if (this.lifetime.signal.aborted) return;
        const runs = this.reload.runs();
        const present = new Set(runs.map(run => run.runtime));
        for (const key of this.managed.keys()) if (!present.has(key)) this.managed.delete(key);
        for (const run of runs) {
            if (!run.endpoint) this.managed.delete(run.runtime);
            else if (this.managed.get(run.runtime)?.endpoint !== run.endpoint) {
                this.managed.set(run.runtime, { endpoint: run.endpoint, generation: ++this.nextGeneration });
            }
        }
        this.changed.fire();
    }

    private trusted(): boolean {
        return !this.lifetime.signal.aborted && vscode.workspace.isTrusted && Boolean(vscode.workspace.workspaceFolders?.length);
    }

    private async attachInteractive(): Promise<RuntimeSummary | undefined> {
        const url = await vscode.window.showInputBox({ prompt: 'FerroUI MCP endpoint from the running application or Designer Studio', ignoreFocusOut: true,
            placeHolder: 'http://127.0.0.1:7491/mcp', validateInput: value => localMcpEndpoint(value) ? undefined : 'Use a loopback HTTP address ending in /mcp.' });
        if (!url) return;
        const token = await vscode.window.showInputBox({ prompt: 'Bearer token displayed by the running FerroUI MCP server', password: true, ignoreFocusOut: true,
            validateInput: value => /^[a-fA-F0-9]{64}$/.test(value) ? undefined : 'Enter the 64-character FerroUI bearer token.' });
        if (!token) return;
        try { return await this.attach(url, token); }
        catch (error) { void vscode.window.showErrorMessage(String(error)); }
    }

    private async detachInteractive(runtime?: AppRuntime): Promise<void> {
        const attached = this.attachments();
        if (!runtime && attached.length > 1) {
            const picked = await vscode.window.showQuickPick(attached.map(({ label, runtime }) => ({ label, runtime })),
                { title: 'Disconnect an Attached FerroUI App' });
            runtime = picked?.runtime;
        } else runtime ??= this.activeAttachment;
        if (!runtime) return;
        try { this.detach(runtime); }
        catch (error) { void vscode.window.showErrorMessage(String(error)); }
    }

    dispose(): void {
        this.lifetime.abort();
        this.external.clear();
        this.managed.clear();
        this.subscriptions.forEach(subscription => subscription.dispose());
        this.changed.dispose();
        this.debuggerChanged.dispose();
    }
}

function externalStatus(target: ExternalKind): string {
    switch (target.kind) {
        case 'attached': return 'Attached application';
        case 'simulator': return target.simulator.system;
        case 'ios-device': return target.iosDevice.attached ? `USB attachment · ${target.iosDevice.system}` : target.iosDevice.system;
        case 'android': return target.android.emulator ? 'Android emulator' : 'Android device';
        case 'browser': return target.browser.launched ? 'Managed Chromium' : 'Attached Chromium tab';
    }
}
