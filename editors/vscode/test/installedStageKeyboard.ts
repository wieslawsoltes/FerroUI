import { strict as assert } from 'node:assert';
import * as vscode from 'vscode';
import type { Page } from 'playwright-core';
import { until } from './wait';
import { visibleFrame } from './workbench';

export async function verifyInstalledStageKeyboard(page: Page, workspace: vscode.WorkspaceFolder): Promise<void> {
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
        if (await interact.getAttribute('aria-pressed') !== 'true') await interact.press('Enter');
        const keyboard = stage.getByRole('button', { name: 'Keyboard input for Desktop', exact: true });
        await until(async () => await keyboard.isVisible() && await keyboard.isEnabled());
        await keyboard.press('Enter');
        for (const [key, description] of [['', 'Text field'], ['Tab', 'Save changes, Button'], ['Shift+Tab', 'Text field']]) {
            if (key) await page.keyboard.press(key);
            const capture = stage.locator(`.preview-keyboard-capture:focus[aria-description=${JSON.stringify(description)}]`);
            await capture.waitFor({ state: 'attached' });
            if (mac) await until(async () => await announcement.textContent() === description);
        }
        await page.keyboard.press('Escape');
        await until(() => keyboard.evaluate(button => button === button.ownerDocument.activeElement));
        assert.equal(document.version, revision);
        assert.equal(document.getText(), original);
        if (mac) assert.equal(await announcement.textContent(), '');
        const tabs = vscode.window.tabGroups.all.flatMap(group => group.tabs).filter(tab => tab.label.endsWith(name));
        await vscode.window.tabGroups.close(tabs);
        console.log('Installed Stages keyboard focus and exact source passed for ' + name);
    }
}
