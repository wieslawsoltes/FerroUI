import { strict as assert } from 'node:assert';
import { setTimeout as delay } from 'node:timers/promises';
import * as vscode from 'vscode';
import type { Page } from 'playwright-core';
import { verifyInstalledOutlineScroll } from './installedOutlineScroll';
import { verifyInstalledStageKeyboard } from './installedStageKeyboard';
import { verifyInstalledTimelineKeyboard } from './installedTimelineKeyboard';
import { windowsPointer } from './installedWindowsPointer';
import { until } from './wait';
import { openWorkbench, visibleFrame } from './workbench';
import { drag, point, rendererPointer, type WorkbenchPointer } from './workbenchMouse';
import { choosePlacementItem } from './workbenchPlacement';

export async function verifyInstalledGestures(workspace: vscode.WorkspaceFolder, profile: string): Promise<void> {
    const workbench = await openWorkbench(profile);
    const script = process.env.FERROUI_TEST_WINDOWS_POINTER_SCRIPT;
    let native: Awaited<ReturnType<typeof windowsPointer>> | undefined;
    try {
        if (script) {
            native = await windowsPointer(workbench.page, await workbench.processId(), script);
            console.log('Installed gestures are using Windows desktop mouse and keyboard events.');
        }
        const pointer = native ?? rendererPointer(workbench.page);
        await verifyInstalledOutlineScroll(workbench.page, workspace, pointer);
        for (const name of ['PlacementWorkbench.xaml', 'placement_workbench.rs']) {
            const uri = vscode.Uri.joinPath(workspace.uri, name);
            try { await verifyPlacement(workbench.page, await vscode.workspace.openTextDocument(uri), pointer); }
            catch (error) { throw new Error('Installed placement failed for ' + name + '\n' + String(error), { cause: error }); }
            const tabs = vscode.window.tabGroups.all.flatMap(group => group.tabs).filter(tab => tab.label.endsWith(name));
            await vscode.window.tabGroups.close(tabs);
            console.log('Installed mouse and destination-picker placement, exact Undo and Escape passed for ' + name);
        }
        await verifyInstalledStageKeyboard(workbench.page, workspace);
        await verifyInstalledTimelineKeyboard(workbench.page, workspace);
    } finally {
        try { await native?.close(); }
        finally { await workbench.close(); }
    }
}

async function verifyPlacement(page: Page, document: vscode.TextDocument, pointer: WorkbenchPointer): Promise<void> {
    const original = document.getText();
    const editor = await vscode.window.showTextDocument(document, { viewColumn: vscode.ViewColumn.One, preview: false });
    const rust = document.languageId === 'rust';
    if (rust) {
        const caret = document.positionAt(original.indexOf('rsx!') + 7);
        editor.selection = new vscode.Selection(caret, caret);
    }
    await vscode.commands.executeCommand('ferroui.openDesigner', document.uri);
    await vscode.commands.executeCommand('ferroui.showToolbox');
    const canvas = await visibleFrame(page, 'canvas#frame');
    const image = canvas.locator('canvas#frame');
    const hint = canvas.locator('#drop-hint[data-state=valid]');
    const toolbox = await visibleFrame(page, '#asset-search');
    await toolbox.locator('#asset-search').fill('TextBox');
    const textBox = toolbox.getByRole('button', { name: 'TextBox', exact: true });
    await until(async () => await textBox.isVisible() && await textBox.isEnabled());
    // The target is the first row of the padded stack in the right column.
    const canvasTarget = () => point(image, .75, .09);
    const targetSection = (source: string) => {
        const start = source.indexOf('Resolved');
        const end = source.indexOf(rust ? '\n                }\n' : '</StackPanel>', start);
        assert.ok(start >= 0 && end > start, 'Find the authored Resolved StackPanel.');
        return source.slice(start, end);
    };
    const verifyInsertion = (source: string) => {
        const pattern = rust ? /TextBox\s*\{/g : /<TextBox\b/g;
        assert.equal([...source.matchAll(pattern)].length, 2, source);
        assert.equal([...targetSection(source).matchAll(pattern)].length, 2, source);
    };
    async function verifyAndUndo(check: (source: string) => void): Promise<void> {
        await until(() => document.getText() !== original);
        check(document.getText());
        await vscode.window.showTextDocument(document, { viewColumn: vscode.ViewColumn.One });
        await vscode.commands.executeCommand('undo');
        await until(() => document.getText() === original);
        await until(() => textBox.isEnabled());
    }

    await drag(pointer, await point(textBox), canvasTarget, toolbox, canvas, hint);
    await verifyAndUndo(verifyInsertion);
    const revision = document.version;
    await drag(pointer, await point(textBox), canvasTarget, toolbox, canvas, hint, true);
    await hint.waitFor({ state: 'hidden' });
    await delay(350);
    assert.equal(document.version, revision);
    assert.equal(document.getText(), original);

    await vscode.commands.executeCommand('ferroui.showOutline');
    const outline = await visibleFrame(page, '#outline-tree');
    const row = (name: string) => outline.getByRole('treeitem').filter({
        has: outline.getByText(name, { exact: true }),
    });
    const search = outline.locator('#outline-search');
    const target = row('Resolved');
    const inside = target.and(outline.locator('[data-drop=inside]'));
    const outlineTarget = () => point(target);
    await search.fill('Resolved');
    await drag(pointer, await point(textBox), outlineTarget, toolbox, outline, inside);
    await verifyAndUndo(verifyInsertion);

    const chooseControl = toolbox.getByRole('button', { name: 'Choose control placement', exact: true });
    await chooseControl.click();
    await textBox.click();
    await choosePlacementItem(page, 'Choose destination for TextBox', 'Resolved');
    await choosePlacementItem(page, 'Place TextBox', 'Inside Resolved');
    await verifyAndUndo(verifyInsertion);

    await search.fill('');
    await row('Second').click();
    await row('First').click({ modifiers: [process.platform === 'darwin' ? 'Meta' : 'Control'] });
    await drag(pointer, await point(row('Second')), canvasTarget, outline, canvas, hint);
    const verifyGroup = (source: string) => {
        const section = targetSection(source);
        const first = section.indexOf('First request');
        const second = section.indexOf('Review request');
        assert.ok(first >= 0 && first < second, source);
        for (const text of ['First request', 'Review request']) assert.equal(source.indexOf(text), source.lastIndexOf(text));
        if (rust) {
            assert.ok(source.includes('// A source-only comment.'));
            assert.ok(section.includes('on_click: |_| handle()'));
            assert.ok(source.endsWith('fn handle() {}\n'));
        }
    };
    await verifyAndUndo(verifyGroup);

    await row('Second').click();
    await row('First').click({ modifiers: [process.platform === 'darwin' ? 'Meta' : 'Control'] });
    await outline.getByRole('button', { name: 'Move selection to a destination…', exact: true }).click();
    await choosePlacementItem(page, 'Choose destination for 2 controls', 'Resolved');
    await choosePlacementItem(page, 'Place 2 controls', 'Inside Resolved');
    await verifyAndUndo(verifyGroup);

    await search.fill('Resolved');
    await drag(pointer, await point(image, .25, .067), outlineTarget, canvas, outline, inside);
    await verifyAndUndo(source => {
        const section = targetSection(source);
        assert.ok(section.includes('First request'), source);
        assert.ok(!section.includes('Review request'), source);
    });
    await search.fill('');

    await vscode.commands.executeCommand('ferroui.showAssets');
    const assets = await visibleFrame(page, '#project-asset-list');
    const badge = assets.getByRole('button', { name: /PlacementBadge\.png/ });
    await drag(pointer, await point(badge), canvasTarget, assets, canvas, hint);
    const verifyImage = (source: string) => assert.match(targetSection(source), rust
        ? /include_bytes!\("PlacementBadge\.png"\)/ : /<Image[^>]*Source="PlacementBadge\.png"/);
    await verifyAndUndo(verifyImage);

    await badge.click();
    await assets.getByRole('button', { name: 'Choose image placement…', exact: true }).click();
    await choosePlacementItem(page, 'Choose destination for PlacementBadge.png', 'Resolved');
    await choosePlacementItem(page, 'Place PlacementBadge.png', 'Inside Resolved');
    await verifyAndUndo(verifyImage);

    const beforeCancel = document.version;
    await chooseControl.click();
    await textBox.click();
    await page.locator('.quick-input-widget').getByText('Choose destination for TextBox', { exact: true }).waitFor({ state: 'visible' });
    await page.keyboard.press('Escape');
    await page.locator('.quick-input-widget').waitFor({ state: 'hidden' });
    assert.equal(document.version, beforeCancel);
    assert.equal(document.getText(), original);

    await chooseControl.click();
    await textBox.click();
    await choosePlacementItem(page, 'Choose destination for TextBox', 'Resolved');
    await page.locator('.quick-input-widget').getByText('Place TextBox', { exact: true }).waitFor({ state: 'visible' });
    const draft = original.replace('Resolved requests', 'Recently resolved');
    const intervening = new vscode.WorkspaceEdit();
    intervening.replace(document.uri, new vscode.Range(document.positionAt(0), document.positionAt(original.length)), draft);
    assert.ok(await vscode.workspace.applyEdit(intervening));
    const draftVersion = document.version;
    await choosePlacementItem(page, 'Place TextBox', 'Inside Resolved');
    await delay(350);
    assert.equal(document.version, draftVersion);
    await verifyAndUndo(source => assert.equal(source, draft));
    assert.ok(await document.save());
}
