import { strict as assert } from 'node:assert';
import type { Locator, Page } from 'playwright-core';
import * as vscode from 'vscode';
import { until } from './wait';
import { openWorkbench, visibleFrame } from './workbench';

export async function verifyInstalledDesignReview(profile: string, workspace: vscode.WorkspaceFolder): Promise<void> {
    const workbench = await openWorkbench(profile);
    try {
        await verifyHandoff(workbench.page, workspace);
        await verifyTokens(workbench.page, workspace);
        console.log('Installed Design Handoff and Design Tokens kept keyboard focus while updating checked reviews.');
    } finally { await workbench.close(); }
}

async function verifyHandoff(page: Page, workspace: vscode.WorkspaceFolder): Promise<void> {
    const root = vscode.Uri.joinPath(workspace.uri, 'Handoff Review');
    const view = vscode.Uri.joinPath(root, 'Checkout.xaml');
    const manifest = vscode.Uri.joinPath(root, 'Checkout.ferroui-handoff.json');
    const asset = vscode.Uri.joinPath(root, 'Mark.png');
    const copied = vscode.Uri.joinPath(root, 'Assets', 'Brand Mark.png');
    const png = await vscode.workspace.fs.readFile(vscode.Uri.joinPath(workspace.uri, 'PlacementBadge.png'));
    const mappings = [
        { id: 'confirm', name: 'Confirm order', target: { kind: 'control', toolbox: 'Button' } },
        { id: 'mark', name: 'Brand mark', target: { kind: 'asset', path: 'Handoff Review/Assets/Brand Mark.png',
            transfer: { direction: 'import', file: 'Mark.png' } } },
    ];
    const write = () => vscode.workspace.fs.writeFile(manifest, Buffer.from(JSON.stringify({ version: 1, mappings })));
    await vscode.workspace.fs.createDirectory(root);
    await Promise.all([
        write(), vscode.workspace.fs.writeFile(asset, png),
        vscode.workspace.fs.writeFile(view, Buffer.from('<StackPanel xmlns="https://github.com/ferroui"><TextBlock Text="Checkout"/></StackPanel>')),
    ]);
    try {
        await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(view), { preview: false });
        await vscode.commands.executeCommand('ferroui.designHandoff.review', manifest);
        const frame = await visibleFrame(page, '#handoff-filter');
        const filter = frame.getByRole('searchbox', { name: 'Filter mappings' });
        const importAsset = frame.getByRole('button', { name: 'Import asset · Brand mark', exact: true });
        await filter.click();
        await filter.fill('brand');
        try { await until(async () => await importAsset.isVisible() && await importAsset.isEnabled()); }
        catch (error) {
            const review = await frame.locator('main').innerText({ timeout: 1_000 }).catch(() => undefined);
            throw new Error(`The reviewed import is unavailable. ${review ?? 'The handoff view closed.'}`, { cause: error });
        }
        await keepFocus(filter);
        await page.keyboard.press('Tab');
        await keepFocus(importAsset);
        await importAsset.press('Enter');
        await frame.getByRole('status').filter({ hasText: 'Copied Brand mark.' }).waitFor({ state: 'visible' });
        assert.deepEqual(await vscode.workspace.fs.readFile(copied), png);
        const place = frame.getByRole('button', { name: 'Choose placement · Brand mark', exact: true });
        await keepFocus(place);

        mappings[1].name = 'Updated brand mark';
        await write();
        await frame.getByRole('status').filter({ hasText: 'The source changed. Refresh the handoff review.' }).waitFor({ state: 'visible' });
        await until(() => place.isDisabled());
        const refresh = frame.getByRole('button', { name: 'Refresh handoff review' });
        await refresh.press('Enter');
        await frame.getByRole('button', { name: 'Choose placement · Updated brand mark' }).waitFor({ state: 'visible' });
        await keepFocus(refresh);
    } finally {
        await closeTabs('Checkout.xaml', 'Design · Checkout.xaml', 'Handoff · Checkout.xaml');
    }
}

async function verifyTokens(page: Page, workspace: vscode.WorkspaceFolder): Promise<void> {
    const name = 'installed-design.tokens.json';
    const file = vscode.Uri.joinPath(workspace.uri, name);
    const write = (value: number) => vscode.workspace.fs.writeFile(file, Buffer.from(JSON.stringify({
        layout: { spacing: { $type: 'dimension', $value: { value, unit: 'px' } } },
    })));
    await write(12);
    try {
        await vscode.commands.executeCommand('ferroui.designTokens.import', file);
        const frame = await visibleFrame(page, '#token-report[aria-busy="false"] #token-mappings');
        const mappings = frame.getByRole('list', { name: 'Mapped tokens', exact: true });
        await mappings.getByText('12', { exact: true }).waitFor({ state: 'visible' });
        const refresh = frame.getByRole('button', { name: 'Refresh from source' });
        const save = frame.getByRole('button', { name: 'Create the reviewed file' });
        await write(24);
        await until(() => save.isDisabled());
        await refresh.press('Enter');
        await mappings.getByText('24', { exact: true }).waitFor({ state: 'visible' });
        await until(() => save.isEnabled());
        await keepFocus(refresh);
    } finally { await closeTabs(`Tokens · ${name}`, 'DesignTokens.xaml'); }
}

async function keepFocus(locator: Locator): Promise<void> {
    try {
        await until(async () => await locator.isVisible() &&
            await locator.evaluate(control => control.ownerDocument.activeElement === control), 8_000);
    } catch (error) {
        const active = await locator.evaluate(control => {
            const focused = control.ownerDocument.activeElement;
            return focused?.getAttribute('aria-label') ?? focused?.tagName;
        }, undefined, { timeout: 1_000 }).catch(() => undefined);
        throw new Error(`Expected keyboard focus on ${locator}, found ${active ?? 'no control'}.`, { cause: error });
    }
}

async function closeTabs(...labels: string[]): Promise<void> {
    const tabs = vscode.window.tabGroups.all.flatMap(group => group.tabs).filter(tab => labels.includes(tab.label));
    if (tabs.length) await vscode.window.tabGroups.close(tabs);
}
