import { strict as assert } from 'node:assert';
import * as vscode from 'vscode';
import type { Locator, Page } from 'playwright-core';
import { installedKeys } from './installedKeys';
import type { InstalledScreenReader } from './installedScreenReader';
import { until } from './wait';
import { visibleFrame } from './workbench';

const fixtures = [
    { file: 'ClipSequence.xaml', target: 'Overview', seconds: 0.8,
        value: 'Cue="100%" KeySpline="0.2,0.7,0.3,1"><Setter Property="Opacity" Value="1"',
        edit: 'Cue="100%" KeySpline="0.2,0.7,0.3,1"><Setter Property="Opacity" Value="0.9"' },
    { file: 'animation_view.rs', target: 'Forecast', seconds: 2,
        value: '.key_frame(1.0, |key| key.set(ferroui_base::Visual::opacity_property(), 1.0))',
        edit: '.key_frame(1.0, |key| key.set(ferroui_base::Visual::opacity_property(), 0.9))' },
] as const;

const focused = (locator: Locator) => locator.evaluate(element => element.ownerDocument.activeElement === element);

export async function verifyInstalledTimelineKeyboard(page: Page, workspace: vscode.WorkspaceFolder, reader?: InstalledScreenReader): Promise<void> {
    const press = installedKeys(page, reader);
    for (const fixture of fixtures) {
        const document = await vscode.workspace.openTextDocument(vscode.Uri.joinPath(workspace.uri, fixture.file));
        const original = document.getText();
        const editor = await vscode.window.showTextDocument(document, { viewColumn: vscode.ViewColumn.One, preview: false });
        if (document.languageId === 'rust') {
            const caret = document.positionAt(original.indexOf('rsx!', original.indexOf('fn forecast')) + 7);
            editor.selection = new vscode.Selection(caret, caret);
        }
        await vscode.commands.executeCommand('ferroui.openDesigner', document.uri);
        await vscode.commands.executeCommand('ferroui.showTimeline');
        const timeline = await visibleFrame(page, '#timeline-seek');
        const playhead = timeline.getByRole('slider', { name: 'Animation playhead', exact: true });
        await until(() => playhead.isEnabled());
        const [firstFrame, seconds] = await timeline.evaluate(duration => {
            const format = new Intl.NumberFormat(undefined, { maximumFractionDigits: 3 });
            return [format.format(1 / 30), format.format(duration)];
        }, fixture.seconds);
        const playheadSpeech = ['Animation playhead', 'slider'];
        if (reader?.hearFocus) await reader.hearFocus(playheadSpeech, () => playhead.focus());
        if (reader?.enterFocusMode) {
            await playhead.focus();
            await reader.enterFocusMode();
        }
        await press('Home', playhead);
        await until(async () => Number(await playhead.inputValue()) === 0);
        if (reader && !reader.hearFocus) await reader.hear(playheadSpeech, () => reader.reportFocus());
        await press('ArrowRight', playhead, [firstFrame, `${seconds} seconds`]);
        await until(async () => Number(await playhead.inputValue()) === 1);
        assert.equal(await playhead.getAttribute('aria-valuetext'), `${firstFrame} of ${seconds} seconds`);

        const key = timeline.getByRole('button', { name: `${fixture.target} · Opacity, ${seconds}s` });
        await until(async () => await key.isVisible() && await key.isEnabled());
        const keySpeech = [fixture.target, 'Opacity'];
        if (reader) await reader.hear(keySpeech, () => key.focus());
        await press('Enter', key, ['Time', 'spin button']);
        const inspector = timeline.getByRole('region', { name: 'Keyframe editor', exact: true });
        const time = inspector.getByRole('spinbutton', { name: 'Time (s)', exact: true });
        await until(() => focused(time));

        const start = original.indexOf(fixture.value);
        assert.ok(start >= 0);
        const line = document.lineAt(document.positionAt(start));
        const removal = new vscode.WorkspaceEdit();
        removal.delete(document.uri, line.rangeIncludingLineBreak);
        assert.ok(await vscode.workspace.applyEdit(removal));
        await until(async () => await key.count() === 0);
        const target = timeline.getByRole('button', { name: fixture.target, exact: true });
        await until(async () => !(await inspector.isVisible()) && await focused(target));
        await vscode.window.showTextDocument(document, { viewColumn: vscode.ViewColumn.One, preview: false });
        await vscode.commands.executeCommand('undo');
        assert.equal(document.getText(), original);

        await until(async () => await key.isVisible() && await key.isEnabled());
        await press('Enter', key, ['Time', 'spin button']);
        await until(() => focused(time));
        const value = inspector.getByLabel('Value', { exact: true });
        await value.fill('0.9');
        await until(() => inspector.getByRole('button', { name: 'Apply keyframe', exact: true }).isEnabled());
        const edited = original.replace(fixture.value, fixture.edit);
        await press('Enter', value);
        await until(() => document.getText() === edited);
        await until(async () => await value.isEnabled() && await focused(value));
        await key.evaluate(button => {
            button.addEventListener('focus', () => {
                const editor = button.ownerDocument.getElementById('timeline-keyframe-editor');
                button.setAttribute('data-inspector-visible-at-focus', String(editor?.hidden === false));
            }, { once: true });
        });
        console.log('Installed Timeline accepted the value edit and is testing Escape focus for ' + fixture.file);
        await press('Escape', undefined, reader?.name === 'Orca' ? undefined : keySpeech);
        await until(async () => !(await inspector.isVisible()) && await focused(key));
        assert.equal(await key.getAttribute('data-inspector-visible-at-focus'), 'true');
        // Orca may suppress the repeated keyframe announcement when focus returns.
        if (reader?.name === 'Orca') await reader.hear(keySpeech, () => reader.reportFocus());

        await vscode.window.showTextDocument(document, { viewColumn: vscode.ViewColumn.One, preview: false });
        await vscode.commands.executeCommand('undo');
        assert.equal(document.getText(), original);
        const tabs = vscode.window.tabGroups.all.flatMap(group => group.tabs).filter(tab => tab.label.endsWith(fixture.file));
        await vscode.window.tabGroups.close(tabs);
        console.log('Installed Timeline keyboard, apply, focus recovery, and exact Undo passed for ' + fixture.file);
    }
}
