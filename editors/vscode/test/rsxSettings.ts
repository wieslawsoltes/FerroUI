import { strict as assert } from 'node:assert';
import * as vscode from 'vscode';

export async function verifyRsxSettings(documents: readonly vscode.TextDocument[]): Promise<void> {
    const extension = vscode.extensions.getExtension('FerroUI.ferroui')!;
    const manifest = extension.packageJSON.contributes.configuration.properties;
    for (const key of ['completion', 'inlayHints']) {
        assert.equal(manifest[`ferroui.rsx.${key}`].scope, 'resource');
    }
    const folderSettings = Boolean(vscode.workspace.workspaceFile);
    const target = folderSettings ? vscode.ConfigurationTarget.WorkspaceFolder : vscode.ConfigurationTarget.Workspace;
    const restore: (() => Thenable<void>)[] = [];
    try {
        for (const [index, document] of documents.entries()) {
            const config = vscode.workspace.getConfiguration('ferroui.rsx', document.uri);
            for (const key of ['completion', 'inlayHints']) {
                const before = config.inspect<boolean>(key);
                const previous = folderSettings ? before?.workspaceFolderValue : before?.workspaceValue;
                restore.push(() => config.update(key, previous, target));
                await config.update(key, index === 0, target);
            }
        }
        for (const [index, document] of documents.entries()) {
            const text = document.getText();
            const start = text.indexOf('padding: 36.0');
            assert.ok(start >= 0);
            const field = document.positionAt(start + 3);
            const completion = await vscode.commands.executeCommand<vscode.CompletionList>(
                'vscode.executeCompletionItemProvider', document.uri, field);
            const line = document.lineAt(field.line).range;
            const hints = await vscode.commands.executeCommand<vscode.InlayHint[]>(
                'vscode.executeInlayHintProvider', document.uri, line);
            assert.equal(completion?.items.some(item => item.label === 'padding' && item.detail?.includes('Border.Padding')) ?? false,
                index === 0, 'FerroUI completion follows the document folder');
            assert.equal(hints?.some(hint => hint.tooltip === 'FerroUI Border.Padding') ?? false,
                index === 0, 'FerroUI type hints follow the document folder');
            assert.equal(document.getText(), text);
        }
        console.log(`VS Code honored FerroUI RSX completion and hint settings in ${documents.length} workspace folder(s).`);
    } finally {
        for (const reset of restore.reverse()) await reset();
    }
}
