import { strict as assert } from 'node:assert';
import * as vscode from 'vscode';
import { runEditorHistory } from '../src/editorHistory';
import { NativePreview } from '../src/nativePreview';
import { applyTextEdits, sourceOf } from '../src/textDocument';
import { verifyMcp } from './mcp';
import { verifyMultiSelection, verifyPropertyComponents, verifyStudioPresentations, verifyWorkbenchFeatures } from './workbenchFeatures';
import { verifyCargoTarget } from './cargoTarget';
import { verifyDrag, verifyRsxImageDrag } from './drag';
import { verifyColumnsDrag } from './studioColumnsDrag';
import { verifyXamlRefactoring } from './xamlLanguage';
import { verifyRuntimeClient } from './runtimeClient';
import { verifyHostedPreview } from './hostedPreview';
import { verifyLiveApp } from './liveApp';
import { verifyLiveRustTemplates } from './liveRustTemplates';
import { verifyLiveXaml } from './liveXaml';
import { verifyIosAppMcp } from './iosAppMcp';
import { verifyIosAttachedAppMcp } from './iosAttachedAppMcp';
import { verifyIosDeviceAttachment } from './iosDeviceAttachment';
import { verifyIosDeviceDevelopment } from './iosDeviceDevelopment';
import { verifyIosDeviceSigning } from './iosDeviceSigning';
import { verifyIosDeviceTransport } from './iosDeviceTransport';
import { verifyManagedSimulator } from './iosManagedMcp';
import { verifyAndroidMcp } from './androidMcp';
import { verifyAndroidDevelopment } from './androidManagedMcp';
import { verifyNativeMobileDevelopment } from './mobileNativeMcp';
import { verifyBrowserMcp } from './browserMcp';
import { verifyBrowserReload } from './browserReloadMcp';
import { verifyBrowserBuildTarget } from './browserBuildTarget';
import { verifyBrowserDebug } from './browserDebugMcp';
import { verifyDebuggerPause } from './debuggerPause';
import { verifyDesktopLldbConfiguration } from './desktopLldb';
import { verifyBrowserRustDebug } from './browserRustDebugMcp';
import { verifyCargoBuildSlots, verifyProcessShutdown, verifyReloadHistory, verifyReloadWatchBoundary } from './reloadProcess';
import { verifyRsxRecovery } from './rsxRecovery';
import { verifyRsxSettings } from './rsxSettings';
import { verifyTimelineViewport } from './timelineViewport';
import { verifyStageFrames } from './stageFrames';
import { verifyNativePrototype } from './prototypeNative';
import { until } from './wait';
import type { DesignerWorkbench } from '../src/designerWorkbench';
import type { RuntimeSourceEditor } from '../src/runtimeSource';

const editorPosition = (line = 0, character = 0) => new vscode.Position(line, character);
const viewport = { width: 640, height: 420, dark: false };

export async function run(): Promise<void> {
    const workspace = vscode.workspace.workspaceFolders![0].uri;
    const extension = vscode.extensions.getExtension<{ designer: DesignerWorkbench; runtimeSource: RuntimeSourceEditor }>('FerroUI.ferroui')!;
    assert.ok(extension, 'FerroUI extension is installed in the Extension Development Host');
    const { designer, runtimeSource } = await extension.activate();
    if (process.env.FERROUI_TEST_IOS_SIMULATOR) {
        const device = process.env.FERROUI_TEST_IOS_SIMULATOR;
        if (process.env.FERROUI_TEST_IOS_MANAGED_NATIVE) await verifyNativeMobileDevelopment('ios_simulator', device);
        else if (process.env.FERROUI_IOS_MANAGED_TEST) await verifyManagedSimulator(device);
        else await verifyIosAppMcp(device, 'simulator');
        return;
    }
    if (process.env.FERROUI_TEST_IOS_DEVICE) {
        const device = process.env.FERROUI_TEST_IOS_DEVICE;
        const port = process.env.FERROUI_TEST_IOS_DEVICE_ATTACH_PORT;
        if (port) await verifyIosAttachedAppMcp(device, Number(port), process.env.FERROUI_TEST_IOS_DEVICE_ATTACH_TOKEN!);
        else if (process.env.FERROUI_TEST_IOS_DEVICE_MANAGED_NATIVE) await verifyNativeMobileDevelopment('ios_device', device);
        else await verifyIosAppMcp(device, 'ios-device');
        return;
    }
    if (process.env.FERROUI_TEST_ANDROID_DEVICE) {
        const device = process.env.FERROUI_TEST_ANDROID_DEVICE;
        if (process.env.FERROUI_TEST_ANDROID_MANAGED_NATIVE) await verifyNativeMobileDevelopment('android', device);
        else await verifyAndroidMcp(device);
        return;
    }
    if (process.env.FERROUI_MANAGED_TEST_DIR) {
        await verifyAndroidDevelopment();
        return;
    }
    if (process.env.FERROUI_TEST_BROWSER_URL) {
        await verifyBrowserMcp(process.env.FERROUI_TEST_BROWSER_URL);
        return;
    }
    if (process.env.FERROUI_TEST_BROWSER_BUILD) {
        await verifyBrowserReload();
        return;
    }
    if (process.env.FERROUI_TEST_BROWSER_DEBUG) {
        await verifyBrowserDebug();
        return;
    }
    if (process.env.FERROUI_TEST_BROWSER_RUST_DEBUG) {
        await verifyBrowserRustDebug();
        return;
    }
    await verifyDebuggerPause();
    verifyDesktopLldbConfiguration();
    await verifyBrowserBuildTarget(workspace);
    await verifyRsxRecovery(workspace);
    await verifyRsxSettings([await vscode.workspace.openTextDocument(vscode.Uri.joinPath(workspace, 'views.rs'))]);
    verifyTimelineViewport();
    await verifyStageFrames();
    await verifyProcessShutdown();
    verifyReloadHistory();
    await verifyReloadWatchBoundary(vscode.workspace.workspaceFolders![0]);
    await verifyCargoBuildSlots();
    await verifyRuntimeClient();
    await verifyIosDeviceTransport();
    await verifyIosDeviceAttachment();
    verifyIosDeviceSigning();
    await verifyIosDeviceDevelopment();
    await vscode.commands.executeCommand('ferroui.openLiveApp');
    await until(() => vscode.window.tabGroups.all.some(group => group.tabs.some(tab => tab.label === 'FerroUI Live App')));
    const live = vscode.window.tabGroups.all.flatMap(group => group.tabs).find(tab => tab.label === 'FerroUI Live App');
    if (live) await vscode.window.tabGroups.close(live);
    const xaml = await vscode.workspace.openTextDocument(vscode.Uri.joinPath(workspace, 'SettingsView.xaml'));
    assert.equal(xaml.languageId, 'ferroui-xaml');
    await vscode.window.showTextDocument(xaml);
    await vscode.commands.executeCommand('ferroui.openDesigner');
    await until(() => vscode.window.tabGroups.all.some(group => group.tabs.some(tab => tab.label === 'Design · SettingsView.xaml')));
    assert.ok(vscode.window.visibleTextEditors.some(visible => visible.document === xaml));
    await until(() => designer.designs().some(panel => panel.document === xaml && panel.canvasReady));

    await until(async () => {
        const symbols = await vscode.commands.executeCommand<vscode.DocumentSymbol[]>('vscode.executeDocumentSymbolProvider', xaml.uri);
        return symbols?.some(symbol => symbol.name.includes('UserControl')) ?? false;
    });
    const line = xaml.getText().split('\n').findIndex(text => text.includes('Content="Save changes"'));
    const column = xaml.lineAt(line).text.indexOf('Content');
    await until(async () => {
        const hovers = await vscode.commands.executeCommand<vscode.Hover[]>('vscode.executeHoverProvider', xaml.uri, editorPosition(line, column + 2));
        return Boolean(hovers?.length);
    });
    const completionLine = xaml.getText().split('\n').findIndex(text => text.includes('<Button'));
    const completionColumn = xaml.lineAt(completionLine).text.indexOf('<Button') + 3;
    await until(async () => {
        const completions = await vscode.commands.executeCommand<vscode.CompletionList>(
            'vscode.executeCompletionItemProvider', xaml.uri, editorPosition(completionLine, completionColumn),
        );
        return Boolean(completions?.items.some(item => item.label === 'Button'
            || (typeof item.label !== 'string' && item.label.label === 'Button')));
    });
    const invalid = new vscode.WorkspaceEdit();
    invalid.insert(xaml.uri, editorPosition(), '<broken');
    assert.ok(await vscode.workspace.applyEdit(invalid));
    await until(() => vscode.languages.getDiagnostics(xaml.uri).some(diagnostic => diagnostic.severity === vscode.DiagnosticSeverity.Error));
    const repair = new vscode.WorkspaceEdit();
    repair.delete(xaml.uri, new vscode.Range(editorPosition(), editorPosition(0, '<broken'.length)));
    assert.ok(await vscode.workspace.applyEdit(repair));
    await until(() => vscode.languages.getDiagnostics(xaml.uri).length === 0);
    console.log('VS Code XAML language association, symbols, hover, completion and live diagnostics passed');
    await verifyXamlRefactoring(workspace);
    const panel = designer.designs().find(panel => panel.document === xaml);
    assert.ok(panel);
    await verifyDrag(panel);
    await verifyColumnsDrag(designer, workspace);

    const undoXaml = async (expected: string) => {
        const version = xaml.version;
        await runEditorHistory(xaml, 'undo', () => assert.equal(xaml.version, version), AbortSignal.timeout(5000));
        await until(() => xaml.version !== version);
        assert.equal(xaml.getText(), expected);
    };

    const channel = vscode.window.createOutputChannel('FerroUI test');
    const preview = await NativePreview.start(extension, channel);
    try {
        assert.ok(preview.assets.length >= 20 && preview.assets.every(asset => asset.rust));
        const xamlInput = sourceOf(xaml, 'xaml', editorPosition());
        const frame = await preview.render(xamlInput, viewport);
        assert.ok(frame.image, frame.renderError ?? 'Expected a PNG from the headless renderer');
        assert.equal(Buffer.from(frame.image.png, 'base64').subarray(1, 4).toString(), 'PNG');
        const button = frame.nodes.find(node => node.name === 'saveButton');
        assert.ok(button?.bounds?.width, 'Native button bounds map to the outlined source element');
        const version = xaml.version;
        const { edits } = await preview.edit(xamlInput, { type: 'setProperty', node: button.id, name: 'Content', value: 'Ship it 🧪' });
        await applyTextEdits(xaml, version, edits);
        assert.ok(xaml.getText().includes('Content="Ship it 🧪"'));
        assert.ok(xaml.isDirty, 'The designer edits the unsaved buffer');
        await assert.rejects(applyTextEdits(xaml, version, edits), /source changed/i);
        await undoXaml(xamlInput.source);
        const parent = frame.nodes.find(node => node.label === 'StackPanel');
        assert.ok(parent?.canInsert);
        const placement = { origin: { type: 'asset', control: 'TextBlock' }, target: { type: 'outline', node: parent.id, position: 'inside' } } as const;
        await assert.rejects(preview.placement(1, placement), /rendered layout changed/i);
        const { edits: insertion, selection } = await preview.edit(xamlInput, { type: 'place', frame: 0, placement });
        await applyTextEdits(xaml, xaml.version, insertion);
        assert.ok(xaml.getText().includes('Text="Text"'));
        assert.ok(selection && xaml.lineAt(selection.start.line).text.includes('<TextBlock'));
        await undoXaml(xamlInput.source);

        const rustUri = vscode.Uri.joinPath(workspace, 'views.rs');
        const rustForDrag = await vscode.workspace.openTextDocument(rustUri);
        assert.equal(rustForDrag.languageId, 'rust');
        await vscode.commands.executeCommand('ferroui.openDesigner', rustUri);
        const rsxDesigner = designer.designs().find(panel => panel.document === rustForDrag);
        assert.ok(rsxDesigner);
        await verifyRsxImageDrag(rsxDesigner);

        // The MCP audit switches editors and may close a clean text document.
        await vscode.commands.executeCommand('ferroui.openDesigner', xaml.uri);
        await verifyMcp(xaml);
        const liveXaml = await vscode.workspace.openTextDocument(xaml.uri);
        const xamlVersion = liveXaml.version;
        const liveInput = sourceOf(liveXaml, 'xaml', editorPosition());
        const liveFrame = await preview.render(liveInput, viewport);
        const draft = liveFrame.counterpart.source?.replace(
            'content: "Save changes",', 'content: "Apply settings", max_width(330.0),');
        assert.ok(liveFrame.counterpart.editable && draft);
        const { edits: rsxEdits } = await preview.edit(liveInput, { type: 'applyCounterpart', source: draft });
        await applyTextEdits(liveXaml, xamlVersion, rsxEdits);
        assert.ok(liveXaml.getText().includes(`x:Name="saveButton" Content="Apply settings"`));
        assert.ok(liveXaml.getText().includes('MaxWidth="330"'));

        const rust = await vscode.workspace.openTextDocument(rustUri);
        await vscode.window.showTextDocument(rust, { preview: false });
        const rustVersion = rust.version;
        const rustInput = sourceOf(rust, 'rust', editorPosition());
        const rsxField = rust.positionAt(rust.getText().indexOf('padding: 36.0') + 3);
        const rsxCompletion = await vscode.commands.executeCommand<vscode.CompletionList>('vscode.executeCompletionItemProvider', rust.uri, rsxField);
        assert.ok(rsxCompletion?.items.some(item => item.label === 'padding' && item.detail?.includes('Border.Padding')));
        const outsideRsx = await vscode.commands.executeCommand<vscode.CompletionList>('vscode.executeCompletionItemProvider', rust.uri, editorPosition());
        assert.ok(!outsideRsx?.items.some(item => item.detail?.includes('Border.Padding')));
        const rustFrame = await preview.render(rustInput, viewport);
        assert.equal(rustFrame.blocks.length, 2);
        assert.ok(rustFrame.image, rustFrame.renderError ?? 'Expected a rendered RSX tree');
        assert.ok(rustFrame.counterpart.editable && rustFrame.counterpart.source);
        const xamlDraft = rustFrame.counterpart.source.replace('Workspace settings', 'Project settings')
            .replace('<TextBlock FontSize="26"', '<TextBlock MaxWidth="620" FontSize="26"');
        const { edits: rustEdits } = await preview.edit(rustInput, { type: 'applyCounterpart', source: xamlDraft });
        await applyTextEdits(rust, rustVersion, rustEdits);
        assert.equal(rust.getText(), rustInput.source.replace('Workspace settings', 'Project settings')
            .replace('TextBlock { font_size: 26.0', 'TextBlock { max_width: 620.0, font_size: 26.0'));
        const rustPanel = rustFrame.nodes.find(node => node.label === 'StackPanel');
        assert.ok(rustPanel?.canInsert);
        const latestVersion = rust.version;
        const latestRust = sourceOf(rust, 'rust', editorPosition());
        await preview.render(latestRust, viewport, 2);
        const { edits: rustInsert, selection: insertedRust } = await preview.edit(latestRust, { type: 'place', frame: 2, placement: {
            origin: { type: 'asset', control: 'TextBlock' }, target: { type: 'outline', node: rustPanel.id, position: 'inside' },
        } });
        await applyTextEdits(rust, latestVersion, rustInsert);
        assert.ok(rust.getText().includes('text: "Text"'));
        assert.ok(insertedRust && rust.lineAt(insertedRust.start.line).text.includes('TextBlock'));
        assert.ok(rust.getText().endsWith(latestRust.source.slice(latestRust.source.indexOf('pub fn counter'))));
        const partial = await preview.render(sourceOf(rust, 'rust', rust.positionAt(rust.getText().lastIndexOf('"Increment"'))), viewport);
        assert.ok(partial.image && !partial.counterpart.editable);
        assert.ok(partial.notices.some(notice => notice.includes('omitted Rust items')));
        const collection = await preview.render({
            ...rustInput, source: 'rsx! { StackPanel { children([rsx! { Button { content("Open") } }]) } }',
            caret: { line: 0, character: 0 },
        }, viewport);
        assert.ok(collection.image && collection.counterpart.editable);
        assert.match(collection.counterpart.reason ?? '', /mapped properties.*Outline/);
        await verifyWorkbenchFeatures(preview, xamlInput.uri, rustInput.uri);
        await verifyMultiSelection(preview, xamlInput.uri, rustInput.uri);
        await verifyPropertyComponents(preview, xamlInput.uri, rustInput.uri);
        await verifyStudioPresentations(preview, xamlInput.uri);
        await verifyNativePrototype(preview, xamlInput.uri);
        await verifyHostedPreview(preview, xamlInput.uri);
        await verifyLiveApp();
        await verifyLiveRustTemplates();
        await verifyLiveXaml(workspace, runtimeSource);
        const commands = await vscode.commands.getCommands(true);
        assert.ok(commands.includes('ferroui.outline.focus'), 'Outline is a contributed VS Code view');
        assert.ok(commands.includes('ferroui.properties.focus'), 'Properties is a separate contributed VS Code view');
        assert.ok(commands.includes('ferroui.toolbox.focus'), 'Toolbox is a separate contributed VS Code view');
        for (const panel of ['events', 'resources', 'assets']) assert.ok(commands.includes(`ferroui.${panel}.focus`), `${panel} is a contributed VS Code view`);
        await vscode.commands.executeCommand('ferroui.showOutline');
        await vscode.commands.executeCommand('ferroui.showProperties');
        await vscode.commands.executeCommand('ferroui.showToolbox');
        await vscode.commands.executeCommand('ferroui.showStudio');
        await verifyCargoTarget(workspace, designer);
        console.log('VS Code docked views, native XAML and RSX rendering, both projection directions, guarded edits and undo passed');
    } finally {
        preview.dispose();
        channel.dispose();
    }
}
