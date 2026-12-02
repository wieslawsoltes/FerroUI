import { strict as assert } from 'node:assert';
import { setTimeout as delay } from 'node:timers/promises';
import * as vscode from 'vscode';
import type { Frame, Locator, Page } from 'playwright-core';
import { verifyAbandonedPlacement } from './installedDragRelease';
import { verifyInstalledOutlineScroll } from './installedOutlineScroll';
import { linuxScreenReader } from './installedOrca';
import { verifyInstalledPrototype } from './installedPrototype';
import type { InstalledScreenReader } from './installedScreenReader';
import { verifyInstalledStageKeyboard } from './installedStageKeyboard';
import { verifyInstalledTimelineKeyboard } from './installedTimelineKeyboard';
import { verifyTouchPlacement } from './installedTouchPlacement';
import { macScreenReader } from './installedVoiceOver';
import { windowsPointer } from './installedWindowsPointer';
import { windowsScreenReader } from './installedWindowsScreenReader';
import { until } from './wait';
import { openWorkbench, visibleFrame } from './workbench';
import { drag, observeEscape, point, rendererPointer, type WorkbenchPointer } from './workbenchMouse';
import { releasePenIn } from './workbenchPen';
import { chooseQuickPickItem } from './workbenchPicker';

export async function verifyInstalledGestures(workspace: vscode.WorkspaceFolder, profile: string, mode: 'full' | 'placement'): Promise<void> {
    const workbench = await openWorkbench(profile);
    const script = process.env.FERROUI_TEST_WINDOWS_POINTER_SCRIPT;
    const nvda = process.env.FERROUI_TEST_INSTALLED_NVDA;
    const voiceOver = process.env.FERROUI_TEST_INSTALLED_VOICEOVER === '1';
    const full = mode === 'full';
    let native: Awaited<ReturnType<typeof windowsPointer>> | undefined;
    try {
        if (script) {
            native = await windowsPointer(workbench.page, await workbench.processId(), script);
            console.log('Installed gestures are using Windows desktop mouse and keyboard events.');
        }
        if (!voiceOver) {
            const pointer = native ?? rendererPointer(workbench.page);
            if (full) await verifyInstalledOutlineScroll(workbench.page, workspace, pointer);
            for (const name of ['PlacementWorkbench.xaml', 'placement_workbench.rs']) {
                const uri = vscode.Uri.joinPath(workspace.uri, name);
                try { await verifyPlacement(workbench.page, await vscode.workspace.openTextDocument(uri), pointer, full, full && !native); }
                catch (error) { throw new Error('Installed placement failed for ' + name + '\n' + String(error), { cause: error }); }
                const tabs = vscode.window.tabGroups.all.flatMap(group => group.tabs).filter(tab => tab.label.endsWith(name));
                await vscode.window.tabGroups.close(tabs);
                const routes = full ? 'mouse and destination-picker placement' : 'cross-view mouse placement';
                console.log(`Installed ${routes}, exact Undo and Escape passed for ${name}`);
            }
        }
        if (full) {
            let reader: InstalledScreenReader | undefined;
            const { FERROUI_TEST_ORCA_PROFILE, FERROUI_TEST_ORCA_CUSTOMIZATION } = process.env;
            if (nvda) {
                const { FERROUI_TEST_NVDA_PROFILE, FERROUI_TEST_NVDA_PLUGIN } = process.env;
                assert.ok(native && FERROUI_TEST_NVDA_PROFILE && FERROUI_TEST_NVDA_PLUGIN,
                    'The NVDA fixture requires the installed Windows desktop input driver and a private profile.');
                reader = await windowsScreenReader(nvda, FERROUI_TEST_NVDA_PROFILE, FERROUI_TEST_NVDA_PLUGIN,
                    await workbench.processId(), native.press);
            } else if (FERROUI_TEST_ORCA_PROFILE && FERROUI_TEST_ORCA_CUSTOMIZATION) {
                reader = await linuxScreenReader(workbench.page, FERROUI_TEST_ORCA_PROFILE, FERROUI_TEST_ORCA_CUSTOMIZATION,
                    await workbench.processId());
            } else if (voiceOver) {
                reader = await macScreenReader(workbench.page, await workbench.processId());
            }
            try {
                await verifyInstalledStageKeyboard(workbench.page, workspace, reader);
                await verifyInstalledTimelineKeyboard(workbench.page, workspace, reader);
            } finally { await reader?.close(); }
            if (!voiceOver) await verifyInstalledPrototype(workbench.page, workspace);
        }
    } finally {
        try { await native?.close(); }
        finally { await workbench.close(); }
    }
}

async function verifyPlacement(page: Page, document: vscode.TextDocument, pointer: WorkbenchPointer, full: boolean,
    mixedPointers: boolean): Promise<void> {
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
    await scrollDockIntoView(page, 'Toolbox', toolbox);
    await toolbox.locator('#asset-search').fill('TextBox');
    const textBox = toolbox.getByRole('button', { name: 'TextBox', exact: true });
    const toolboxOrigin = async () => {
        await until(async () => await textBox.isVisible() && await textBox.isEnabled());
        return point(textBox);
    };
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

    async function verifyPointerOwnership(route: string, destination: Frame, marker: Locator, landing: typeof canvasTarget,
        penTarget = landing): Promise<void> {
        const revision = document.version;
        await drag(pointer, toolboxOrigin, landing, toolbox, destination, marker, { route, hold: async () => {
            await releasePenIn(page, destination, await penTarget());
            await delay(350);
            assert.equal(document.version, revision, `${route} accepted a drop from a different pointer`);
            assert.equal(document.getText(), original);
            assert.ok(await marker.isVisible(), `${route} lost the active mouse landing hint`);
        } });
        await verifyAndUndo(verifyInsertion);
    }

    if (full) {
        const sourceEditor = page.locator('.editor-group-container .monaco-editor').first();
        let selected = false;
        const selection = vscode.window.onDidChangeTextEditorSelection(event => {
            if (event.textEditor.document === document && event.kind === vscode.TextEditorSelectionChangeKind.Mouse) selected = true;
        });
        try {
            await verifyAbandonedPlacement(document, pointer, {
                name: 'New mouse selection in the source editor', origin: toolboxOrigin, landing: canvasTarget, source: toolbox,
                destination: canvas, marker: hint, releaseOver: () => point(sourceEditor, .65, .5),
            });
            assert.ok(selected, 'VS Code received the new mouse selection in the source editor.');
        } finally { selection.dispose(); }
    }
    await textBox.evaluate(control => { control.setAttribute('data-placement-test', 'initial'); });
    await drag(pointer, toolboxOrigin, canvasTarget, toolbox, canvas, hint, { route: 'Toolbox to canvas' });
    await verifyAndUndo(verifyInsertion);
    assert.equal(await textBox.getAttribute('data-placement-test'), 'initial', 'Toolbox retains the original control across frames.');
    if (full) {
        await verifyTouchPlacement(toolbox, textBox, image, hint);
        await verifyAndUndo(verifyInsertion);
    }
    async function verifyCancellation(route: string, destination: Frame, marker: Locator, landing: typeof canvasTarget,
        focus?: () => Promise<void>): Promise<void> {
        const revision = document.version;
        const observers = await Promise.all([toolbox, destination, page.mainFrame()].map(observeEscape));
        let passed = false;
        try {
            await drag(pointer, toolboxOrigin, landing, toolbox, destination, marker, { route, cancel: true, hold: focus });
            await marker.waitFor({ state: 'hidden' });
            await delay(350);
            assert.equal(document.version, revision, `${route} changed the source revision after Escape and release`);
            assert.equal(document.getText(), original);
            passed = true;
        } finally {
            const [source, destinationInput, workbench] = await Promise.all(observers.map(stop => stop()));
            if (!passed) console.error(`${route} Escape delivery ${JSON.stringify({ source, destination: destinationInput, workbench })}`);
        }
    }
    await verifyCancellation('Toolbox to canvas cancellation', canvas, hint, canvasTarget);
    if (full) {
        // The Zoom options button stays visible in compact designer editors.
        const zoom = canvas.getByRole('button', { name: 'Zoom options', exact: true });
        await verifyCancellation('Cancel from canvas keyboard focus', canvas, hint, canvasTarget, async () => {
            await zoom.focus();
            assert.ok(await zoom.evaluate(button => button === button.ownerDocument.activeElement), 'Canvas toolbar has focus.');
        });
        await verifyCancellation('Cancel from source editor keyboard focus', canvas, hint, canvasTarget, async () => {
            await vscode.window.showTextDocument(document, { viewColumn: vscode.ViewColumn.One });
        });
        await verifyAbandonedPlacement(document, pointer, {
            name: 'Release over the Canvas toolbar', origin: toolboxOrigin, landing: canvasTarget, source: toolbox,
            destination: canvas, marker: hint, releaseOver: () => point(zoom),
        });
    }
    if (mixedPointers) await verifyPointerOwnership('Independent pen release over canvas', canvas, hint, canvasTarget,
        () => point(image, .25, .24));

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
    await drag(pointer, toolboxOrigin, outlineTarget, toolbox, outline, inside, { route: 'Toolbox to Outline' });
    await verifyAndUndo(verifyInsertion);
    if (full) {
        await verifyCancellation('Cancel from Outline keyboard focus', outline, inside, outlineTarget, () => search.focus());
        await verifyAbandonedPlacement(document, pointer, {
            name: 'Release over the Outline filter', origin: toolboxOrigin, landing: outlineTarget, source: toolbox,
            destination: outline, marker: inside, releaseOver: () => point(search),
        });
    }
    if (mixedPointers) await verifyPointerOwnership('Independent pen release over Outline', outline, inside, outlineTarget);

    await search.fill('');
    const selectGroup = async () => {
        const second = row('Second');
        await second.click();
        await until(async () => await second.getAttribute('aria-selected') === 'true'
            && await outline.getByRole('treeitem', { selected: true }).count() === 1);
        await row('First').click({ modifiers: [process.platform === 'darwin' ? 'Meta' : 'Control'] });
    };
    await selectGroup();
    await drag(pointer, () => point(row('Second')), canvasTarget, outline, canvas, hint, { route: 'Outline group to canvas' });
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

    await search.fill('Resolved');
    await drag(pointer, () => point(image, .25, .067), outlineTarget, canvas, outline, inside, { route: 'Canvas to Outline' });
    await verifyAndUndo(source => {
        const section = targetSection(source);
        assert.ok(section.includes('First request'), source);
        assert.ok(!section.includes('Review request'), source);
    });
    await search.fill('');

    await vscode.commands.executeCommand('ferroui.showAssets');
    const assets = await visibleFrame(page, '#project-asset-list');
    await assets.getByRole('searchbox', { name: 'Filter project assets' }).fill('PlacementBadge.png');
    await scrollDockIntoView(page, 'Assets', assets);
    const badge = assets.locator('button[data-asset="PlacementBadge.png"][data-draggable]');
    await drag(pointer, () => point(badge), canvasTarget, assets, canvas, hint, { route: 'Assets to canvas' });
    const verifyImage = (source: string) => assert.match(targetSection(source), rust
        ? /include_bytes!\("PlacementBadge\.png"\)/ : /<Image[^>]*Source="PlacementBadge\.png"/);
    await verifyAndUndo(verifyImage);

    if (full) {
        await badge.click();
        await assets.getByRole('button', { name: 'Choose image placement…', exact: true }).click();
        await chooseQuickPickItem(page, 'Choose destination for PlacementBadge.png', 'Resolved');
        await chooseQuickPickItem(page, 'Place PlacementBadge.png', 'Inside Resolved');
        await verifyAndUndo(verifyImage);
    }
    await scrollDockIntoView(page, 'Toolbox', toolbox);
    if (full) {
        const chooseControl = toolbox.getByRole('button', { name: 'Choose control placement', exact: true });
        const openControlPicker = async () => {
            await chooseControl.click();
            await textBox.click();
        };
        await openControlPicker();
        await chooseQuickPickItem(page, 'Choose destination for TextBox', 'Resolved');
        await chooseQuickPickItem(page, 'Place TextBox', 'Inside Resolved');
        await verifyAndUndo(verifyInsertion);

        await selectGroup();
        await until(async () => await row('First').getAttribute('aria-selected') === 'true'
            && await row('Second').getAttribute('aria-selected') === 'true');
        await outline.getByRole('button', { name: 'Move selection to a destination…', exact: true }).click();
        await chooseQuickPickItem(page, 'Choose destination for 2 controls', 'Resolved');
        await chooseQuickPickItem(page, 'Place 2 controls', 'Inside Resolved');
        await verifyAndUndo(verifyGroup);

        const picker = page.locator('.quick-input-widget');
        const beforeCancel = document.version;
        await openControlPicker();
        await picker.getByText('Choose destination for TextBox', { exact: true }).waitFor({ state: 'visible' });
        await page.keyboard.press('Escape');
        await picker.waitFor({ state: 'hidden' });
        assert.equal(document.version, beforeCancel);
        assert.equal(document.getText(), original);

        await openControlPicker();
        await chooseQuickPickItem(page, 'Choose destination for TextBox', 'Resolved');
        await picker.getByText('Place TextBox', { exact: true }).waitFor({ state: 'visible' });
        const draft = original.replace('Resolved requests', 'Recently resolved');
        const intervening = new vscode.WorkspaceEdit();
        intervening.replace(document.uri, new vscode.Range(document.positionAt(0), document.positionAt(original.length)), draft);
        assert.ok(await vscode.workspace.applyEdit(intervening));
        const draftVersion = document.version;
        await chooseQuickPickItem(page, 'Place TextBox', 'Inside Resolved');
        await delay(350);
        assert.equal(document.version, draftVersion);
        await verifyAndUndo(source => assert.equal(source, draft));
    }
    assert.ok(await document.save());
}

async function scrollDockIntoView(page: Page, title: string, frame: Frame): Promise<void> {
    const header = page.locator('.pane-header').filter({ has: page.getByText(title, { exact: true }) });
    // VS Code can expand the dock while its body remains outside the sidebar scroll area.
    await header.locator('..').locator(':scope > .pane-body').evaluate(body => {
        body.scrollIntoView({ block: 'nearest', inline: 'nearest', behavior: 'instant' });
    }, undefined, { timeout: 6_000 });
    let surface = frame;
    for (let parent = surface.parentFrame(); parent && parent !== page.mainFrame(); parent = surface.parentFrame()) {
        surface = parent;
    }
    const iframe = await surface.frameElement();
    try {
        await until(() => iframe.evaluate(element => {
            if (!(element instanceof HTMLIFrameElement)) return false;
            const { left, top, width, height } = element.getBoundingClientRect();
            return element.ownerDocument.elementFromPoint(left + width / 2, top + height / 2) === element;
        }), 6_000);
    } catch (error) {
        throw new Error(`${title} did not scroll into the visible VS Code sidebar.`, { cause: error });
    }
}
