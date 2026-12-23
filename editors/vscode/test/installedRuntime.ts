import { strict as assert } from 'node:assert';
import { readFile, realpath } from 'node:fs/promises';
import * as path from 'node:path';
import * as vscode from 'vscode';
import type { RuntimeLayoutSample } from '../src/layoutSampleProtocol';
import type { KeyboardFocus, KeyboardInput } from '../src/previewKeyboardProtocol';
import { revision } from '../src/reloadProcess';
import { RuntimeClient } from '../src/runtimeClient';
import { readRuntimeLayoutSample } from '../src/runtimeLayoutSample';
import type { RuntimeNode, RuntimeProperty, RuntimeSource } from '../src/runtimeProtocol';
import { resolveRuntimeSource } from '../src/runtimeSource';
import { openInstalledRuntimeAttachment, readInspectorReceipt } from './installedRuntimeAttachment';
import { installedRuntimeDebug } from './installedRuntimeDebug';
import { lineDiffEdits } from './lineDiff.cjs';
import { until } from './wait';

export async function verifyInstalledRuntime(workspace: vscode.WorkspaceFolder): Promise<void> {
    const receipts = process.env.FERROUI_TEST_RUNTIME_RECEIPTS;
    if (!receipts) return;
    const fixture = vscode.Uri.joinPath(workspace.uri, 'installed-runtime');
    const rust = await vscode.workspace.openTextDocument(vscode.Uri.joinPath(fixture, 'main.rs'));
    const xaml = await vscode.workspace.openTextDocument(vscode.Uri.joinPath(fixture, 'Status.xaml'));
    const debugName = process.env.FERROUI_TEST_RUNTIME_DEBUG;
    let debug = debugName ? installedRuntimeDebug(rust, debugName) : undefined;
    let tabs: vscode.Disposable | undefined;
    let attachment: Awaited<ReturnType<typeof openInstalledRuntimeAttachment>> | undefined;
    const failures: unknown[] = [];
    const attachmentFailed = (error: unknown) => {
        failures.push(error);
        const cause = error instanceof Error && error.cause ? ` Cause: ${error.cause instanceof Error ? error.cause.stack ?? error.cause.message : String(error.cause)}` : '';
        console.error(`Installed independent app attachment failed. ${error instanceof Error ? error.stack ?? error.message : String(error)}${cause}`);
    };

    const clients: RuntimeClient[] = [];
    async function inspector(pid: number) {
        const { url, token } = await readInspectorReceipt(receipts!, pid);
        const client = new RuntimeClient({ url, token, expectedProcess: { pid } });
        clients.push(client);
        return client;
    }
    try {
        await vscode.commands.executeCommand('ferroui.showAppSessions');
        await vscode.commands.executeCommand(debug ? 'ferroui.hotReload.runAndDebug' : 'ferroui.hotReload.start');
        let pid = await acceptedProcess();
        if (debug) {
            try { await debug.accept(pid); }
            catch (error) {
                failures.push(error);
                console.error('Initial debugger acceptance failed. Running the native reload checks in a fresh app session.', error);
                await debug.close();
                debug = undefined;
                await vscode.commands.executeCommand('ferroui.hotReload.stopAll');
                await vscode.commands.executeCommand('ferroui.hotReload.start');
                pid = await acceptedProcess();
            }
        }
        const app = await inspector(pid);
        await expectText(app, 'RsxStatus', 'Initial RSX status');
        await expectText(app, 'XamlStatus', 'Initial XAML status');
        const initialRsx = await expectLayout(app, 'RsxStatus', rust, 144);
        const initialXaml = await expectLayout(app, 'XamlStatus', xaml, 120);
        await expectCurrentSource(initialRsx);
        await expectCurrentSource(initialXaml);
        const initialFrame = await screenshot(app);
        await vscode.commands.executeCommand('ferroui.openLiveApp');
        await until(() => Boolean(liveTab()));
        const profile = process.env.FERROUI_TEST_INSTALLED_GESTURE_PROFILE;
        if (profile && process.env.FERROUI_TEST_INSTALLED_GESTURES === '1') {
            try { attachment = await openInstalledRuntimeAttachment(profile, receipts, pid, rust); }
            catch (error) { attachmentFailed(error); }
        }
        await verifyWindowKeyboard(app);
        const tabChanges: string[] = [];
        tabs = vscode.window.tabGroups.onDidChangeTabs(({ opened, closed }) => {
            if (opened.some(isLiveTab)) tabChanges.push('opened');
            if (closed.some(isLiveTab)) tabChanges.push('closed');
        });
        await approve(app);
        await expectText(app, 'SavedCount', 'Reviews saved: 1');

        const markup = xaml.getText();
        await save(xaml, markup.replace('</ContentControl>', '</Border>'));
        await until(async () => (await readFile(path.join(receipts, `${pid}-xaml.txt`), 'utf8').catch(() => '')) === 'Failed');
        assert.equal(await runningPid(), pid);
        await expectText(app, 'XamlStatus', 'Initial XAML status');
        const retainedXaml = await expectLayout(app, 'XamlStatus', xaml, 120, markup);
        assert.deepEqual(retainedXaml.source, initialXaml.source);
        assert.equal(await resolveRuntimeSource(retainedXaml.source), undefined, 'The rejected draft cannot borrow the previous XAML source stamp');
        await save(xaml, markup.replace('Initial XAML status', 'Review delayed').replace('Width="120"', 'Width="144"'));
        await save(xaml, markup.replace('Initial XAML status', 'Approved XAML status').replace('Width="120"', 'Width="168"'));
        await expectText(app, 'XamlStatus', 'Approved XAML status');
        const updatedXaml = await expectLayout(app, 'XamlStatus', xaml, 168);
        assert.equal(updatedXaml.window_id, initialXaml.window_id);
        assert.notEqual(updatedXaml.source?.revision, initialXaml.source?.revision);
        await expectCurrentSource(updatedXaml);
        assert.equal(await resolveRuntimeSource(initialXaml.source), undefined, 'The superseded XAML stamp cannot resolve against the saved source');
        assert.equal(await runningPid(), pid);

        await save(rust, rust.getText().replace('text: "Initial RSX status", width: 144.0', 'text: "Approved RSX status", width: 192.0'));
        await expectText(app, 'RsxStatus', 'Approved RSX status');
        const updatedRsx = await expectLayout(app, 'RsxStatus', rust, 192);
        assert.equal(updatedRsx.window_id, initialRsx.window_id);
        assert.notEqual(updatedRsx.source?.revision, initialRsx.source?.revision);
        await expectCurrentSource(updatedRsx);
        assert.equal(await resolveRuntimeSource(initialRsx.source), undefined, 'The compiled RSX stamp cannot resolve after its in-place update');
        assert.equal(await runningPid(), pid);
        assert.equal(app.processIdentity?.pid, pid);
        assert.notEqual(await screenshot(app), initialFrame);
        console.log('Installed Live App measured reloaded XAML and RSX widths and resolved both source revisions on the same authenticated process.');
        await attachment?.verifyReloadedLayout([
            { name: 'XamlStatus', node: updatedXaml.node_id, width: 168 },
            { name: 'RsxStatus', node: updatedRsx.node_id, width: 192 },
        ]).catch(attachmentFailed);
        assert.equal(await runningPid(), pid);

        const liveRust = rust.getText();
        await save(rust, liveRust + '\ncompile_error!("Rejected installed release build");\n');
        await until(async () => Number(await readFile(path.join(receipts, 'failed-build'), 'utf8').catch(() => '')) > 0, 90_000);
        assert.equal(await runningPid(), pid);
        await expectText(app, 'BuildStatus', 'Original build');
        debug?.attached();

        await save(rust, liveRust.replace('Original build', 'Rejected startup'));
        await until(async () => {
            const rejected = Number(await readFile(path.join(receipts, 'rejected-startup'), 'utf8').catch(() => ''));
            return rejected > 0 && !processExists(rejected);
        }, 90_000);
        assert.equal(await runningPid(), pid);
        await expectText(app, 'BuildStatus', 'Original build');
        await approve(app);
        await expectText(app, 'SavedCount', 'Reviews saved: 2');
        await save(rust, liveRust.replace('Original build', 'Accepted replacement'));
        const replacement = await acceptedProcess(pid);
        await debug?.accept(replacement);
        const updated = await inspector(replacement);
        await expectText(updated, 'BuildStatus', 'Accepted replacement');
        await expectText(updated, 'RsxStatus', 'Approved RSX status');
        await expectText(updated, 'XamlStatus', 'Approved XAML status');
        await expectText(updated, 'SavedCount', 'Reviews saved: 2');
        await screenshot(updated);
        const [node] = await updated.call<RuntimeNode[]>('find_elements', { name: 'RsxStatus' });
        const source = await updated.call<RuntimeSource>('get_source', { node_id: node.node_id });
        assert.equal(source.language, 'rust');
        assert.equal(source.revision, revision(Buffer.from(rust.getText())), 'The replacement inspector maps the saved RSX revision');
        await until(() => !processExists(pid));
        await attachment?.verifyReplacement().catch(attachmentFailed);
        if (debug) {
            // Continuing the replacement breakpoint identifies its current App Sessions target.
            await approve(updated);
            await debug.repeatAttach();
            await detachAndInspect(debug, updated, replacement, 3);
            await approve(updated, false);
            await expectText(updated, 'SavedCount', 'Reviews saved: 4');
            await debug.reattach();
            await approve(updated);
            await detachAndInspect(debug, updated, replacement, 5);
            console.log('Installed LLDB verified Rust breakpoints, retained failed candidates, followed the new PID, and reattached to the same live app after detach.');
        }
        assert.ok(liveTab());
        assert.deepEqual(tabChanges, [], 'Live App stays open through the accepted replacement');
        console.log('Installed Live App passed in-place XAML and RSX saves, rejected edits, failed compilation and startup, and state restoration after rebuild.');
        if (failures.length) throw new AggregateError(failures, 'Installed Live App found failures in attachment or debugging.');
    } finally {
        tabs?.dispose();
        try { await attachment?.close(); }
        finally {
            await debug?.close();
            clients.forEach(client => client.dispose());
            await vscode.commands.executeCommand('ferroui.hotReload.stopAll');
            const tab = liveTab();
            if (tab) await vscode.window.tabGroups.close(tab);
        }
    }

    async function approve(app: RuntimeClient, withDebugger = true) {
        const [button] = await app.call<RuntimeNode[]>('find_elements', { name: 'ReviewRecord' });
        const click = () => app.call('click', { node_id: button.node_id });
        if (debug && withDebugger) await debug.click(click);
        else await click();
    }
}

function liveTab() {
    return vscode.window.tabGroups.all.flatMap(group => group.tabs).find(isLiveTab);
}

function isLiveTab(tab: vscode.Tab): boolean { return tab.label === 'FerroUI Live App'; }

function processExists(pid: number): boolean {
    try { process.kill(pid, 0); return true; }
    catch (error) {
        if ((error as NodeJS.ErrnoException).code === 'ESRCH') return false;
        throw error;
    }
}

async function runningPid(): Promise<number | undefined> {
    const pid = Number(await vscode.commands.executeCommand('ferroui.hotReload.processId').then(value => value, () => undefined));
    if (Number.isSafeInteger(pid) && pid > 0) return pid;
}

async function acceptedProcess(previous?: number): Promise<number> {
    let pid: number | undefined;
    await until(async () => {
        pid = await runningPid();
        return pid !== undefined && pid !== previous;
    }, 90_000);
    return pid!;
}

async function save(document: vscode.TextDocument, text: string): Promise<void> {
    const current = document.getText();
    assert.notEqual(current, text);
    const edit = new vscode.WorkspaceEdit();
    for (const hunk of lineDiffEdits(current, text)) {
        edit.replace(document.uri, new vscode.Range(document.positionAt(hunk.start), document.positionAt(hunk.end)), hunk.text);
    }
    assert.ok(await vscode.workspace.applyEdit(edit));
    assert.equal(document.getText(), text);
    assert.ok(await document.save());
}

async function expectText(client: RuntimeClient, name: string, text: string): Promise<void> {
    let actual: string | undefined;
    await until(async () => {
        actual = (await client.call<RuntimeNode[]>('find_elements', { name }))[0]?.text;
        return actual === text;
    }).catch(error => {
        throw new Error(`Expected ${name} to show ${JSON.stringify(text)}. The inspector reported ${JSON.stringify(actual ?? null)}.`, { cause: error });
    });
}

async function expectLayout(client: RuntimeClient, name: string, document: vscode.TextDocument, width: number,
    expectedSource = document.getText()): Promise<RuntimeLayoutSample> {
    const expectedRevision = revision(Buffer.from(expectedSource));
    const signal = AbortSignal.timeout(20_000);
    let report: RuntimeLayoutSample | undefined;
    await until(async () => {
        const [window] = await client.call<RuntimeNode[]>('list_windows', {}, signal);
        const [node] = await client.call<RuntimeNode[]>('find_elements', { name }, signal);
        if (!window || !node) return false;
        try { report = await readRuntimeLayoutSample(client, node, window, signal, () => signal.throwIfAborted()); }
        catch (error) {
            if (error instanceof Error && /current native layout|expired node_id|outside the chosen root/i.test(error.message)) return false;
            throw error;
        }
        return report.source?.revision === expectedRevision && Math.abs(report.sample.border.width - width) < 1;
    }).catch(error => {
        throw new Error(`Expected ${name} to measure ${width} from revision ${expectedRevision}. `
            + `Native width ${report?.sample.border.width ?? 'unavailable'}, revision ${report?.source?.revision ?? 'unavailable'}.`, { cause: error });
    });
    assert.ok(report?.source?.uri, `${name} records its authored path as well as native geometry`);
    const source = vscode.Uri.parse(report.source.uri, true);
    assert.equal(source.scheme, 'file');
    assert.equal(await realpath(source.fsPath), await realpath(document.uri.fsPath));
    assert.deepEqual(await client.call<RuntimeSource>('get_source', { node_id: report.node_id }), report.source);
    const measuredWidth = report.sample.properties.find(property => property.name === 'Width');
    assert.equal(measuredWidth?.value, String(width));
    assert.equal(measuredWidth?.origin?.kind, 'local');
    return report;
}

async function expectCurrentSource(report: RuntimeLayoutSample): Promise<void> {
    const source = await resolveRuntimeSource(report.source);
    assert.ok(source, 'VS Code can resolve the native layout measurement to the accepted source');
    assert.match(source.document.lineAt(source.position.line).text.slice(source.position.character), /^TextBlock\b/);
}

async function detachAndInspect(debug: ReturnType<typeof installedRuntimeDebug>, client: RuntimeClient, pid: number, count: number): Promise<void> {
    const debuggerStatus = await debug.detach();
    let transportError: unknown;
    try {
        await until(async () => {
            assert.ok(processExists(pid), 'Debugger disconnect keeps the accepted native process alive');
            try {
                const [counter] = await client.call<RuntimeNode[]>('find_elements', { name: 'SavedCount' });
                return counter?.text === `Reviews saved: ${count}`;
            } catch (error) {
                // Connection recovery after resuming the target can take another poll.
                if (!(error instanceof TypeError) || error.message !== 'fetch failed') throw error;
                transportError = error.cause;
                return false;
            }
        });
    } catch (error) {
        const network = (transportError as { code?: string } | undefined)?.code;
        const detail = { pid, alive: processExists(pid), debugger: debuggerStatus, network };
        throw new Error(`The accepted inspector did not respond after debugger disconnect. ${JSON.stringify(detail)}`, { cause: error });
    }
    assert.equal(await runningPid(), pid);
    if (process.platform === 'win32') assert.equal(debuggerStatus.disconnect?.success, true, JSON.stringify(debuggerStatus));
}

async function verifyWindowKeyboard(client: RuntimeClient): Promise<void> {
    const [window] = await client.call<RuntimeNode[]>('list_windows');
    const [draft] = await client.call<RuntimeNode[]>('find_elements', { name: 'ReviewDraft' });
    await client.call('click', { node_id: draft.node_id });
    const input = (input: KeyboardInput) => client.call<KeyboardFocus>('window_keyboard', { node_id: window.node_id, input });
    assert.equal((await input({ kind: 'focus' })).role, 'Edit');
    await input({ kind: 'text', text: 'Release' });
    await input({ kind: 'key', key: 'Space' });
    await input({ kind: 'text', text: 'review 📝' });
    await until(async () => (await client.call<RuntimeProperty[]>('get_properties',
        { node_id: draft.node_id, properties: ['Text'] }))[0]?.value === 'Release review 📝');
    assert.match((await input({ kind: 'key', key: 'Tab' })).role, /^Button$/);
    assert.equal((await input({ kind: 'key', key: 'Shift+Tab' })).role, 'Edit');
}

async function screenshot(client: RuntimeClient): Promise<string> {
    const [window] = await client.call<RuntimeNode[]>('list_windows');
    const image = await client.call<string>('screenshot', { node_id: window.node_id });
    assert.ok(image.startsWith('iVBORw0KGgo'), 'The installed runtime presents a native PNG frame');
    return image;
}
