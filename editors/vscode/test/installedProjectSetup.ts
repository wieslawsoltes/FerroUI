import { strict as assert } from 'node:assert';
import { readFile } from 'node:fs/promises';
import { join, posix, sep } from 'node:path';
import * as vscode from 'vscode';
import type { Page } from 'playwright-core';
import { discoverCargoTargets } from '../src/cargoTarget';
import type { NativePreview } from '../src/nativePreview';
import type { ProjectTemplateCatalog } from '../src/projectSetupProtocol';
import { nativePathUri } from '../src/workspacePaths';
import { until } from './wait';
import { openWorkbench, visibleFrame } from './workbench';
import { chooseQuickPickItem, quickPickOption } from './workbenchPicker';

const projectTitle = 'New FerroUI Project';
const reviewTitle = 'Review New FerroUI Project';
const reviewScheme = 'ferroui-project-review';

export async function verifyInstalledProjectCargoTask(workspace: vscode.WorkspaceFolder): Promise<void> {
    const receipts = process.env.FERROUI_TEST_RUNTIME_RECEIPTS;
    if (!receipts) return;
    const targets = await discoverCargoTargets({ folder: workspace.uri.toString(), manifest_path: 'installed-runtime/Cargo.toml' });
    assert.equal(targets.length, 1, 'Find the warmed release fixture through Cargo metadata');
    const target = targets[0];
    const belongsToFixture = (execution: vscode.TaskExecution) => {
        const definition = execution.task.definition;
        return definition.type === 'ferroui' && definition.manifest === target.manifest && definition.binary === target.binary;
    };
    let started: vscode.TaskProcessStartEvent | undefined;
    let ended: vscode.TaskProcessEndEvent | undefined;
    const events = vscode.Disposable.from(vscode.tasks.onDidStartTaskProcess(event => {
        if (belongsToFixture(event.execution)) started = event;
    }), vscode.tasks.onDidEndTaskProcess(event => {
        if (belongsToFixture(event.execution)) ended = event;
    }));
    try {
        await vscode.commands.executeCommand('ferroui.project.runCargo', {
            type: 'target', target: { ...target, args: ['--project-task-check'] },
        });
        await until(() => ended !== undefined, 45_000);
        assert.ok(started?.processId, 'Run Cargo Binary started a real VS Code task process');
        assert.equal(ended?.exitCode, 0, 'The Cargo task completed successfully');
        assert.match(await readFile(join(receipts, 'project-task'), 'utf8'), /^[1-9]\d*$/);
        await until(() => !vscode.tasks.taskExecutions.some(belongsToFixture));
        console.log('Installed Run Cargo Binary started and completed through the VS Code task service.');
    } finally {
        events.dispose();
        vscode.tasks.taskExecutions.filter(belongsToFixture).forEach(execution => execution.terminate());
    }
}

export async function verifyInstalledProjectSetup(profile: string, workspace: vscode.WorkspaceFolder, native: NativePreview): Promise<void> {
    if (process.platform === 'win32') {
        const drive = nativePathUri(String.raw`\\?\C:\Design Share\Task Views`);
        assert.equal(drive.authority, '');
        assert.equal(drive.path.toLowerCase(), '/c:/design share/task views');
        const unc = nativePathUri(String.raw`\\?\UNC\server\Design Share\Task Views`);
        assert.equal(unc.authority, 'server');
        assert.equal(unc.path, '/Design Share/Task Views');
    }
    const workbench = await openWorkbench(profile);
    try {
        const { page } = workbench;
        const parent = vscode.Uri.joinPath(workspace.uri, 'Installed Project Review');
        await vscode.workspace.fs.createDirectory(parent);
        await closeDesignerTabs();
        const catalog = await native.projectTemplateCatalog();
        const rsx = catalog.templates.find(template => template.id === 'desktopRsx');
        const xaml = catalog.templates.find(template => template.id === 'desktopXaml');
        assert.ok(rsx && xaml, 'Both new-project templates are available in the installed package');
        await verifyTemplate(page, native, catalog.publishedVersion, parent, rsx, 'review-cancelled', false);
        await verifyTemplate(page, native, catalog.publishedVersion, parent, xaml, 'installed-xaml', true);
        await verifyTemplate(page, native, catalog.publishedVersion, parent, rsx, 'installed-rsx', true);

        const toolchain = vscode.commands.executeCommand('ferroui.project.checkToolchain');
        const picker = page.locator('.quick-input-widget');
        await picker.getByText('FerroUI Project Toolchain', { exact: true }).waitFor({ state: 'visible', timeout: 15_000 });
        for (const name of ['Cargo', 'Rust compiler', 'Rust target']) {
            await quickPickOption(page, name).waitFor({ state: 'visible' });
        }
        await page.keyboard.press('Escape');
        await toolchain;
        console.log('Installed Project review, cancellation, XAML and RSX creation, native Design, and toolchain checks passed.');
    } finally { await workbench.close(); }
}

async function verifyTemplate(page: Page, native: NativePreview, publishedVersion: string, parent: vscode.Uri,
    template: ProjectTemplateCatalog['templates'][number], name: string, create: boolean): Promise<void> {
    const root = vscode.Uri.joinPath(parent, name);
    const plan = await native.projectTemplatePlan(parent.fsPath, { template: template.id, name });
    const manifest = plan.files.find(file => file.path === plan.manifest);
    assert.ok(manifest);
    const command = vscode.commands.executeCommand('ferroui.project.newProject');
    await chooseQuickPickItem(page, projectTitle, template.label);
    const picker = page.locator('.quick-input-widget');
    const input = picker.locator('.quick-input-box input');
    await picker.getByText('Choose Project Location', { exact: true }).waitFor({ state: 'visible' });
    await input.fill(parent.fsPath + sep);
    await picker.getByRole('button', { name: 'Choose Location', exact: true }).click();
    await until(async () => await input.isVisible() && await input.inputValue() === 'task-workbench');
    await input.fill(name);
    await input.press('Enter');
    await chooseQuickPickItem(page, 'FerroUI Dependency', `Published FerroUI ${publishedVersion}`);
    await chooseQuickPickItem(page, reviewTitle, plan.manifest);
    await until(() => {
        const draft = vscode.window.activeTextEditor?.document.uri;
        return draft?.scheme === reviewScheme && draft.query === plan.review;
    });
    const draft = vscode.window.activeTextEditor!.document;
    assert.equal(draft.uri.path, '/' + plan.manifest);
    assert.equal(draft.getText(), manifest.source);
    await assert.rejects(async () => vscode.workspace.fs.stat(root), { code: 'FileNotFound' });

    if (!create) {
        await picker.getByText(reviewTitle, { exact: true }).waitFor({ state: 'visible' });
        await page.keyboard.press('Escape');
        await command;
        await assert.rejects(async () => vscode.workspace.fs.stat(root), { code: 'FileNotFound' });
        return;
    }
    await chooseQuickPickItem(page, reviewTitle, 'Create Project');
    await command;
    for (const file of plan.files) {
        const actual = await vscode.workspace.fs.readFile(vscode.Uri.joinPath(root, ...file.path.split('/')));
        assert.equal(new TextDecoder().decode(actual), file.source, file.path);
    }
    const view = `Design · ${posix.basename(template.entry)}`;
    await until(() => vscode.window.tabGroups.all.some(group => group.activeTab?.label === view));
    await visibleFrame(page, '#preview[aria-busy="false"] #artboard:not([hidden]):not(.stale) #frame');
    await closeDesignerTabs();
}

async function closeDesignerTabs(): Promise<void> {
    const tabs = vscode.window.tabGroups.all.flatMap(group => group.tabs).filter(tab => tab.label.startsWith('Design · '));
    if (tabs.length) await vscode.window.tabGroups.close(tabs);
}
