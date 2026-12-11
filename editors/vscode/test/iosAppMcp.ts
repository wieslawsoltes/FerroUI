import { strict as assert } from 'node:assert';
import * as vscode from 'vscode';
import type { RuntimeSummary } from '../src/runtimeConnections';
import { verifyIosAppDebug } from './iosAppDebugMcp';
import { contactReviewCount, contactReviewDocument, verifyContactReview } from './iosAppFixture';
import { openEditorMcp } from './mcpFixture';
import { until } from './wait';

const profile = 'contact-review';

export async function verifyIosAppMcp(device: string, kind: 'simulator' | 'ios-device'): Promise<void> {
    const tool = kind === 'simulator' ? 'ferroui_ios_simulator' : 'ferroui_ios_device';
    const command = kind === 'simulator' ? 'ferroui.iosSimulator.run' : 'ferroui.iosDevice.run';
    const iosTarget = (session: RuntimeSummary) => kind === 'simulator' ? session.simulator : session.iosDevice;
    const folder = vscode.workspace.workspaceFolders![0].uri;
    const document = await contactReviewDocument(folder);
    await vscode.window.showTextDocument(document);
    await vscode.commands.executeCommand('ferroui.showAppSessions');

    const mcp = await openEditorMcp(80_000);
    const { invoke, content, close } = mcp;
    const config = vscode.workspace.getConfiguration('ferroui.mcp');
    const previous = config.inspect<boolean>('allowWrites')?.globalValue;
    const request = { device, profile, folder: folder.toString() };
    const sessions = async () => content<{ runtimes: RuntimeSummary[] }>(await invoke('ferroui_app_sessions')).runtimes;
    try {
        const targets = content<{ supported: boolean; devices: { id: string; booted?: boolean }[];
            apps: { id: string; folder: string; installsBundle: boolean }[] }>(
            await invoke(`${tool}_targets`, { folder: request.folder }));
        assert.equal(targets.supported, true);
        const selected = targets.devices.find(target => target.id.toLowerCase() === device.toLowerCase());
        assert.ok(selected, 'The selected iOS target appears in the current Xcode inventory');
        assert.ok(targets.apps.some(app => app.id === profile && app.folder === request.folder && app.installsBundle));
        await config.update('allowWrites', false, vscode.ConfigurationTarget.Global);
        if (kind === 'ios-device') {
            const { connection } = content<{ connection: { status: string; detail: string } }>(
                await invoke('ferroui_ios_device_check', request));
            assert.equal(connection.status, 'ready', connection.detail);
        } else {
            assert.equal(selected.booted, true, 'The selected iOS simulator must finish booting');
        }
        assert.match((await invoke(`${tool}_run`, request)).content[0]?.text ?? '', /allowWrites/);
        await config.update('allowWrites', true, vscode.ConfigurationTarget.Global);

        const started = content<RuntimeSummary>(await invoke(`${tool}_run`, request));
        const { runtime, generation } = started;
        assert.equal(started.kind, kind);
        assert.ok(runtime.startsWith(`${kind}:`));
        assert.equal(iosTarget(started)?.device.toLowerCase(), device.toLowerCase());
        assert.equal(started.available, true);
        assert.ok(generation);
        assert.equal(content<RuntimeSummary>(await invoke(`${tool}_run`, request)).runtime, runtime);
        const debug = { runtime, expected_generation: generation };
        await config.update('allowWrites', false, vscode.ConfigurationTarget.Global);
        assert.match((await invoke(`${tool}_debug`, debug)).content[0]?.text ?? '', /allowWrites/);
        await config.update('allowWrites', true, vscode.ConfigurationTarget.Global);
        assert.match((await invoke(`${tool}_debug`, { ...debug, expected_generation: generation + 1 })).content[0]?.text ?? '',
            /current accepted iOS (simulator|device) generation/);
        content(await invoke('ferroui_runtime_open', { runtime }));
        await until(() => vscode.window.tabGroups.all.some(group => group.tabs.some(tab => tab.label.includes(started.label))));

        assert.equal(await contactReviewCount(mcp, started), 0);
        const button = await verifyContactReview(mcp, started, document);
        if (process.env.FERROUI_TEST_IOS_DEBUG) await verifyIosAppDebug(mcp, started, document, button);
        const stale = await invoke('ferroui_runtime_query', { runtime, expected_generation: generation + 1, tool: 'list_windows' });
        assert.match(stale.content[0]?.text ?? '', /application connection changed/);
        assert.match((await invoke('ferroui_runtime_detach', { runtime })).content[0]?.text ?? '', /iOS (simulator|device)/i);
        if (kind === 'ios-device') {
            const { output } = content<{ output: string }>(await invoke('ferroui_ios_device_output', { runtime }));
            assert.match(output, /inspector ready/);
        }

        await vscode.commands.executeCommand('ferroui.appSessions.stop', runtime);
        assert.ok(!(await sessions()).some(session => session.runtime === runtime));
        await vscode.commands.executeCommand(command, request);
        const replacement = (await sessions()).find(session => iosTarget(session)?.device.toLowerCase() === device.toLowerCase());
        assert.ok(replacement, 'The VS Code run command publishes a live iOS session');
        assert.notEqual(replacement.runtime, runtime);
        assert.notEqual(replacement.generation, generation);
        await until(() => vscode.window.tabGroups.all.some(group => group.tabs.some(tab => tab.label.includes(replacement.label))));
        content(await invoke(`${tool}_stop`, { runtime: replacement.runtime }));
        assert.ok(!(await sessions()).some(session => session.runtime === replacement.runtime));
        console.log(`iOS ${kind} discovery, native Live App frames and input, checked RSX source, exact sessions and stop passed`);
    } finally {
        try {
            await config.update('allowWrites', true, vscode.ConfigurationTarget.Global);
            for (const session of await sessions()) {
                const target = iosTarget(session);
                if (target?.device.toLowerCase() === device.toLowerCase() && target.profile === profile) {
                    await invoke(`${tool}_stop`, { runtime: session.runtime });
                }
            }
        } finally {
            await config.update('allowWrites', previous, vscode.ConfigurationTarget.Global);
            close();
        }
    }
}
