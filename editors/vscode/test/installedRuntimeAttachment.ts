import { strict as assert } from 'node:assert';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { constants } from 'node:fs';
import { copyFile, mkdir, readFile, unlink } from 'node:fs/promises';
import * as path from 'node:path';
import type { Frame, Page } from 'playwright-core';
import * as vscode from 'vscode';
import { revision } from '../src/reloadProcess';
import { RuntimeClient } from '../src/runtimeClient';
import type { RuntimeSummary } from '../src/runtimeConnections';
import type { AppRuntime } from '../src/runtimeTargets';
import { localMcpEndpoint, type RuntimeMcpEndpoint } from '../src/runtimeMcp';
import type { RuntimeNode, RuntimeSource } from '../src/runtimeProtocol';
import { until } from './wait';
import { openWorkbench, visibleFrame } from './workbench';

interface InspectorReceipt extends RuntimeMcpEndpoint { executable: string }

export async function readInspectorReceipt(directory: string, pid: number): Promise<InspectorReceipt> {
    const receipt = JSON.parse(await readFile(path.join(directory, `${pid}-inspector.json`), 'utf8')) as InspectorReceipt;
    assert.ok(localMcpEndpoint(receipt.url) && /^[a-f0-9]{64}$/.test(receipt.token) && path.isAbsolute(receipt.executable));
    return receipt;
}

export async function openInstalledRuntimeAttachment(profile: string, receipts: string, acceptedPid: number, rust: vscode.TextDocument) {
    const original = await readInspectorReceipt(receipts, acceptedPid);
    const directory = path.join(receipts, 'independently-launched');
    await mkdir(directory, { mode: 0o700 });
    // Keep native libraries in reach and release the managed executable for retirement on Windows.
    const binary = path.join(path.dirname(original.executable), `.independent-${path.basename(original.executable)}`);
    await copyFile(original.executable, binary, constants.COPYFILE_FICLONE | constants.COPYFILE_EXCL);
    const env: NodeJS.ProcessEnv = { ...process.env, FERROUI_TEST_RUNTIME_RECEIPTS: directory, FERROUI_EDITOR_SOURCE: '1' };
    delete env.FERROUI_TEST_RUNTIME_DEBUG;
    const app = spawn(binary, { cwd: path.dirname(rust.uri.fsPath), env, stdio: 'ignore', windowsHide: true });
    const exited = new Promise<void>(resolve => app.once('close', () => resolve()));
    let workbench: Awaited<ReturnType<typeof openWorkbench>> | undefined;
    let client: RuntimeClient | undefined;
    let attached: AppRuntime | undefined;
    let tabEvents: vscode.Disposable | undefined;
    const labels = new Set<string>(['Live App · Release Review']);
    const pinnedTabs = () => vscode.window.tabGroups.all.flatMap(group => group.tabs).filter(tab => labels.has(tab.label));
    async function close() {
        tabEvents?.dispose();
        try {
            if (attached) await vscode.commands.executeCommand('ferroui.mcp.detach', attached);
            await vscode.window.tabGroups.close(pinnedTabs());
        } finally {
            client?.dispose();
            app.kill('SIGKILL');
            await exited;
            try { await unlink(binary); }
            finally { await workbench?.close(); }
        }
    }

    try {
        await once(app, 'spawn');
        const pid = app.pid;
        assert.ok(pid && pid !== acceptedPid);
        let endpoint: InspectorReceipt | undefined;
        await until(async () => {
            assert.equal(app.exitCode, null, 'The independently launched fixture is still starting');
            try { endpoint = await readInspectorReceipt(directory, pid); }
            catch (error) { if ((error as NodeJS.ErrnoException).code !== 'ENOENT') throw error; }
            return Boolean(endpoint);
        });
        assert.ok(endpoint);
        client = new RuntimeClient({ url: endpoint.url, token: endpoint.token, expectedProcess: { pid } });
        const independent = client;
        const [control] = await independent.call<RuntimeNode[]>('find_elements', { name: 'RsxStatus' });
        assert.ok(control, 'The independently launched fixture has mounted its authored view');
        const source = await independent.call<RuntimeSource | null>('get_source', { node_id: control.node_id });
        assert.equal(source?.revision, revision(Buffer.from(rust.getText())), 'The independent inspector reports the compiled Rust revision');

        workbench = await openWorkbench(profile);
        const { page } = workbench;
        await page.bringToFront();
        const summary = await attachFromWorkbench(page, endpoint);
        assert.ok(summary && summary.runtime.startsWith('attached:'), 'The authenticated Workbench prompt connected the independent app');
        const external = attached = summary.runtime;
        labels.add(`Live App · ${summary.label}`);
        const show = async (runtime: AppRuntime | 'managed') => {
            const option = runtime === 'managed' ? 'option[value^="managed:"]' : `option[value=${JSON.stringify(runtime)}]`;
            await vscode.commands.executeCommand('ferroui.appSessions.preview', runtime);
            const selection = `#runtime-target:has(> ${option}:only-child)`;
            const frame = await visibleFrame(page, selection).catch(error => {
                const active = vscode.window.tabGroups.all.flatMap(group => group.activeTab?.label ?? []);
                throw new Error(`The pinned Live App did not open for ${runtime}. Active editors were ${active.join(', ')}.`, { cause: error });
            });
            try { await frame.locator('.runtime-main[aria-busy="false"] #runtime-image').waitFor({ state: 'visible', timeout: 20_000 }); }
            catch (error) {
                const status = await frame.locator('#runtime-status').textContent();
                const problem = await frame.locator('#runtime-problem').textContent();
                throw new Error(`The pinned Live App did not present a native frame. ${status ?? ''} ${problem ?? ''}`, { cause: error });
            }
            return frame;
        };
        const initial = await show(external);
        await inspectRsxStatus(initial, 'Initial RSX status');
        await initial.getByRole('button', { name: 'Reveal Source', exact: true }).waitFor({ state: 'visible' });
        const managedView = await show('managed');
        const managed = await managedView.locator('#runtime-target').inputValue() as AppRuntime;
        assert.ok(managed.startsWith('managed:'), 'App Sessions opened the managed app in its own pinned editor');
        await inspectRsxStatus(managedView, 'Initial RSX status');
        const expectPinnedEditors = () => assert.deepEqual(pinnedTabs().map(tab => tab.label).sort(), [...labels].sort(),
            'The managed and independent app each have a pinned editor');
        expectPinnedEditors();
        const tabChanges: string[] = [];
        tabEvents = vscode.window.tabGroups.onDidChangeTabs(({ opened, closed }) => {
            for (const tab of opened) if (labels.has(tab.label)) tabChanges.push(`opened ${tab.label}`);
            for (const tab of closed) if (labels.has(tab.label)) tabChanges.push(`closed ${tab.label}`);
        });

        return {
            close,
            async verifyReloadedLayout(controls: readonly { name: string; node: number; width: number }[]) {
                for (const control of controls) {
                    const current = await show(managed);
                    const element = current.getByRole('treeitem', { name: `TextBlock · ${control.name}`, exact: true })
                        .and(current.locator(`[data-node="${control.node}"]`));
                    await element.locator(':scope > .runtime-tree-row').click({ timeout: 12_000 });
                    await element.and(current.locator('[aria-selected="true"]')).waitFor({ state: 'visible', timeout: 12_000 });
                    const compare = current.getByRole('button', { name: 'Compare Layout with Design', exact: true });
                    const priorTabs = new Set(vscode.window.tabGroups.all.flatMap(group => group.tabs));
                    try {
                        await compare.click({ timeout: 12_000 });
                        await expectComparedWidth(page, control.name, control.width);
                    } catch (error) {
                        const problem = await current.locator('#runtime-problem').textContent({ timeout: 250 }).catch(() => undefined);
                        const detail = error instanceof Error ? error.message : String(error);
                        const tabs = vscode.window.tabGroups.all.flatMap(group => group.tabs.map(tab => tab.label));
                        const buttonState = await current.locator('#runtime-layout-comparison').evaluate(node => ({
                            hidden: (node as HTMLButtonElement).hidden,
                            disabled: (node as HTMLButtonElement).disabled,
                            rect: node.getBoundingClientRect().toJSON(),
                        })).catch(() => undefined);
                        throw new Error(
                            `The installed Live App did not compare ${control.name}. ${problem ? `problem=${JSON.stringify(problem)} ` : ''}`
                            + `cause=${detail} button=${JSON.stringify(buttonState)} tabs=${JSON.stringify(tabs)}`,
                            { cause: error },
                        );
                    } finally {
                        const report = vscode.window.tabGroups.all.flatMap(group => group.tabs).find(tab =>
                            !priorTabs.has(tab) && tab.label === `Layout · ${control.name}`);
                        if (report) await vscode.window.tabGroups.close(report);
                    }
                }
                console.log('Installed Live App compared both reloaded controls with their current authored Design scopes.');
            },
            async verifyReplacement() {
                const current = await show(managed);
                await inspectRsxStatus(current, 'Approved RSX status');
                await current.getByRole('button', { name: 'Reveal Source', exact: true }).click({ timeout: 12_000 });
                await until(() => {
                    const editor = vscode.window.activeTextEditor;
                    return editor?.document === rust && editor.document.lineAt(editor.selection.active.line).text.includes('name: "RsxStatus"');
                });
                const old = await show(external);
                await expectInspectedText(old, 'Initial RSX status');
                for (const name of ['Reveal Source', 'Apply Text to Source']) {
                    await old.getByRole('button', { name, exact: true }).waitFor({ state: 'hidden', timeout: 8_000 });
                }
                expectPinnedEditors();
                assert.deepEqual(tabChanges, [], 'Both pinned editors stayed open through the app replacement');
                await vscode.commands.executeCommand('ferroui.mcp.detach', external);
                attached = undefined;
                await old.getByText('App session ended.', { exact: true }).waitFor({ state: 'visible' });
                const [review] = await independent.call<RuntimeNode[]>('find_elements', { name: 'ReviewRecord' });
                await independent.call('click', { node_id: review.node_id });
                await until(async () => (await independent.call<RuntimeNode[]>('find_elements', { name: 'SavedCount' }))[0]?.text === 'Reviews saved: 1');
                assert.equal(independent.processIdentity?.pid, pid, 'Disconnect leaves the independently launched process running');
                console.log('Installed Live App kept both pinned editors, revealed replacement Rust source, and disconnected without stopping the independent app.');
            },
        };
    } catch (error) {
        await close();
        throw error;
    }
}

async function expectComparedWidth(page: Page, name: string, width: number): Promise<void> {
    const report = await visibleFrame(page, 'section[aria-label="Effective layout properties"]');
    await report.getByRole('heading', { name, exact: true }).waitFor({ state: 'visible', timeout: 12_000 });
    const properties = report.getByRole('region', { name: 'Effective layout properties' });
    assert.ok(await properties.getByRole('columnheader', { name: 'Live App', exact: true }).isVisible());
    const row = properties.getByRole('row').filter({ has: report.getByRole('rowheader', { name: 'Width', exact: true }) });
    const values = await row.getByRole('cell').allTextContents();
    assert.deepEqual(values.map(value => value.match(/^\d+/)?.[0]), [String(width), String(width)]);
}

async function attachFromWorkbench(page: Page, endpoint: RuntimeMcpEndpoint): Promise<RuntimeSummary | undefined> {
    const command = vscode.commands.executeCommand<RuntimeSummary | undefined>('ferroui.mcp.attach');
    const picker = page.locator('.quick-input-widget');
    const input = picker.locator('.quick-input-box input');
    try {
        const address = input.and(picker.locator('input:not([type=password])'));
        await address.fill(endpoint.url, { timeout: 12_000 });
        await address.press('Enter');
        const token = input.and(picker.locator('input[type=password]'));
        await token.waitFor({ state: 'visible', timeout: 12_000 });
        // Keep bearer credentials out of Playwright action diagnostics.
        await token.evaluate((field: HTMLInputElement, value) => {
            field.value = value;
            field.dispatchEvent(new Event('input', { bubbles: true }));
        }, endpoint.token);
        await token.press('Enter');
        return await command;
    } catch (error) {
        await page.keyboard.press('Escape');
        await command;
        throw error;
    }
}

async function inspectRsxStatus(frame: Frame, text: string): Promise<void> {
    await frame.getByRole('treeitem', { name: / · RsxStatus$/ }).click({ timeout: 12_000 });
    await expectInspectedText(frame, text);
}

async function expectInspectedText(frame: Frame, text: string): Promise<void> {
    const value = frame.locator('[data-property="Text"] input');
    await until(async () => await value.isVisible() && await value.inputValue() === text);
}
