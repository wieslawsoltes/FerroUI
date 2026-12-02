import { strict as assert } from 'node:assert';
import * as vscode from 'vscode';
import type { Page } from 'playwright-core';
import { installedKeys } from './installedKeys';
import type { InstalledScreenReader } from './installedScreenReader';
import { until } from './wait';
import { visibleFrame } from './workbench';

export async function verifyInstalledStageKeyboard(page: Page, workspace: vscode.WorkspaceFolder, reader?: InstalledScreenReader): Promise<void> {
    const press = installedKeys(page, reader);
    for (const name of ['SettingsView.xaml', 'views.rs']) {
        const document = await vscode.workspace.openTextDocument(vscode.Uri.joinPath(workspace.uri, name));
        const original = document.getText();
        const revision = document.version;
        const editor = await vscode.window.showTextDocument(document, { viewColumn: vscode.ViewColumn.One, preview: false });
        if (document.languageId === 'rust') {
            const caret = document.positionAt(original.indexOf('rsx!') + 7);
            editor.selection = new vscode.Selection(caret, caret);
        }
        await vscode.commands.executeCommand('ferroui.openStages');
        const frame = await visibleFrame(page, 'img[alt="Desktop preview"]:not([hidden])');
        const stage = frame.getByRole('article', { name: 'Desktop', exact: true });
        const mac = await frame.evaluate(() => navigator.platform.startsWith('Mac'));
        const announcement = stage.locator('.preview-keyboard-announcement[role=status][aria-atomic=true]');
        if (mac) await announcement.waitFor({ state: 'attached' });
        const interact = stage.getByRole('button', { name: 'Interact with Desktop', exact: true });
        if (await interact.getAttribute('aria-pressed') !== 'true') {
            // Stages opens beside the focused source editor. Clicking the mode
            // button activates its editor group before sending macOS keyboard input.
            if (reader?.name === 'VoiceOver') await interact.click();
            else await press('Enter', interact);
        }
        const keyboard = stage.getByRole('button', { name: 'Keyboard input for Desktop', exact: true });
        await until(async () => await keyboard.isVisible() && await keyboard.isEnabled()).catch(error => {
            throw new Error(`Keyboard input did not become available in Stages for ${name}.`, { cause: error });
        });
        if (reader) {
            const name = ['Keyboard input for Desktop'];
            if (reader.name === 'VoiceOver') {
                await interact.focus();
                await reader.hear(name, async () => {
                    await reader.press('Tab');
                    await until(() => keyboard.evaluate(button => button === button.ownerDocument.activeElement), 5_000);
                    await reader.reportFocus();
                });
            } else if (reader.hearFocus) await reader.hearFocus(name, () => keyboard.focus());
            else {
                await keyboard.focus();
                await reader.hear(name, () => reader.reportFocus());
            }
        }
        for (const [key, description] of [['Enter', 'Text field'], ['Tab', 'Save changes, Button'], ['Shift+Tab', 'Text field']] as const) {
            const capture = stage.locator(`.preview-keyboard-capture:focus[aria-description=${JSON.stringify(description)}]`);
            const navigate = async () => {
                await press(key, key === 'Enter' ? keyboard : undefined);
                await capture.waitFor({ state: 'attached', timeout: 5_000 });
            };
            if (reader) await reader.hear(description.split(', '), navigate);
            else await navigate();
            if (mac) await until(async () => await announcement.textContent() === description);
        }
        await press('Escape', undefined, ['Keyboard input for Desktop']);
        await until(() => keyboard.evaluate(button => button === button.ownerDocument.activeElement));
        assert.equal(document.version, revision);
        assert.equal(document.getText(), original);
        if (mac) assert.equal(await announcement.textContent(), '');
        const tabs = vscode.window.tabGroups.all.flatMap(group => group.tabs).filter(tab => tab.label.endsWith(name));
        await vscode.window.tabGroups.close(tabs);
        console.log('Installed Stages keyboard focus and exact source passed for ' + name);
    }
}
