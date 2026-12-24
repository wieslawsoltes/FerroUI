import { strict as assert } from 'node:assert';
import * as vscode from 'vscode';
import type { Frame, Page } from 'playwright-core';
import type { StageManifest } from '../src/stagesProtocol';
import { until } from './wait';
import { visibleFrame } from './workbench';

export async function verifyInstalledPrototype(page: Page, workspace: vscode.WorkspaceFolder): Promise<void> {
    const uri = (name: string) => vscode.Uri.joinPath(workspace.uri, name);
    const sources = ['SettingsView.xaml', 'PreviewChecks.xaml', 'PrototypeNotes.xaml'];
    const documents = await Promise.all(sources.map(name => vscode.workspace.openTextDocument(uri(name))));
    const original = documents.map(document => document.getText());
    const versions = documents.map(document => document.version);
    const manifest = JSON.parse(new TextDecoder().decode(await vscode.workspace.fs.readFile(uri('customer-review.ferrostages')))) as StageManifest;
    assert.equal(manifest.stages.length, sources.length);
    for (const [index, stage] of manifest.stages.entries()) stage.source_uri = uri(sources[index]).toString();
    const restored = uri('installed-prototype.ferrostages');
    const saved = Buffer.from(JSON.stringify(manifest, null, 2));
    await vscode.workspace.fs.writeFile(restored, saved);

    await vscode.window.showTextDocument(documents[0], { viewColumn: vscode.ViewColumn.One });
    await vscode.commands.executeCommand('ferroui.openStages');
    const frame = await visibleFrame(page, 'img[alt="Desktop preview"]:not([hidden])');
    await frame.getByRole('button', { name: 'Open Stage Set' }).click();
    const picker = page.locator('.quick-input-widget');
    const input = picker.locator('.quick-input-box input');
    await input.waitFor({ state: 'visible' });
    await input.fill(restored.fsPath);
    await input.press('Enter');
    await assertStage(frame, 'Overview');
    await assertStage(frame, 'Details');
    await assertStage(frame, 'Notes');

    await frame.getByRole('button', { name: 'Prototype', exact: true }).press('Enter');
    const play = frame.getByRole('button', { name: 'Play Customer review' });
    await play.press('Enter');
    await assertNativeFrame(frame, 'Overview');
    await frame.getByRole('button', { name: 'Keyboard input for Overview' }).press('Enter');
    await assertNativeFocus(frame, 'Text field');
    await page.keyboard.press('Tab');
    await assertNativeFocus(frame, 'Open details, Button');
    await page.keyboard.press('Enter');
    await assertNativeFrame(frame, 'Details');

    await assertNativeFocus(frame, 'UnlabeledInput, Text field');
    await page.keyboard.press('Tab');
    await assertNativeFocus(frame, 'Customer name, Text field');
    await page.keyboard.press('Tab');
    await assertNativeFocus(frame, 'Open notes, Button');
    await page.keyboard.press('Enter');
    await assertNativeFrame(frame, 'Notes');
    await assertNativeFocus(frame, 'Close notes, Button');
    await page.keyboard.press('Tab');
    await assertNativeFocus(frame, 'Close notes, Button');
    await page.keyboard.press('Escape');
    await assertNativeFrame(frame, 'Details');
    await assertNativeFocus(frame, 'Open notes, Button');
    await frame.getByRole('button', { name: 'Back in prototype' }).press('Enter');
    await assertNativeFrame(frame, 'Overview');
    await frame.getByRole('button', { name: 'Keyboard input for Overview' }).press('Enter');
    await assertNativeFocus(frame, 'Text field');
    await page.keyboard.press('Escape');
    await until(() => play.evaluate(button => button === button.ownerDocument.activeElement));

    assert.deepEqual(documents.map(document => document.version), versions);
    assert.deepEqual(documents.map(document => document.getText()), original);
    assert.deepEqual(Buffer.from(await vscode.workspace.fs.readFile(restored)), saved);
    const stages = vscode.window.tabGroups.all.flatMap(group => group.tabs).find(tab => tab.label === 'Stages · SettingsView.xaml');
    assert.ok(stages);
    await vscode.window.tabGroups.close(stages);
    console.log('Installed Prototype Player restored a stage set, followed native keyboard navigation through a modal, and returned focus without editing source.');
}

async function assertStage(frame: Frame, name: string) {
    await frame.getByRole('article', { name, exact: true }).getByRole('img', { name: name + ' preview' }).waitFor({ state: 'visible' });
}

async function assertNativeFrame(frame: Frame, name: string) {
    await frame.locator('.prototype-artboard[aria-busy="false"]').getByRole('img', { name: name + ' native preview' })
        .waitFor({ state: 'visible' });
}

async function assertNativeFocus(frame: Frame, description: string) {
    const active = frame.locator('.prototype-artboard .preview-keyboard-capture:focus');
    try { await until(async () => await active.count() === 1 && await active.getAttribute('aria-description') === description, 5_000); }
    catch (error) {
        const reported = await active.evaluateAll(elements => elements[0]?.getAttribute('aria-description'));
        const status = await frame.locator('#stages-status').textContent();
        throw new Error(`Expected prototype focus to report "${description}". Reported "${reported ?? ''}". ${status ?? ''}`, { cause: error });
    }
}
