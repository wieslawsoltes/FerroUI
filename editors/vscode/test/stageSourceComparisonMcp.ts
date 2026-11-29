import { strict as assert } from 'node:assert';
import { execFile } from 'node:child_process';
import { mkdtemp, readFile, writeFile } from 'node:fs/promises';
import * as path from 'node:path';
import { promisify } from 'node:util';
import * as vscode from 'vscode';
import type { StageModel, StageSourceComparison } from '../src/stagesProtocol';
import type { McpFixture } from './mcpFixture';

const run = promisify(execFile);

export async function verifyStageSourceComparison({ invoke, content }: McpFixture): Promise<void> {
    const root = vscode.workspace.workspaceFolders![0].uri.fsPath;
    const directory = await mkdtemp(path.join(root, 'Stage history '));
    const files = [
        ['Draft View.xaml', `<Border xmlns="https://github.com/ferroui"
    Padding="24" Background="#E8EFF8" CornerRadius="12">
    <StackPanel Spacing="8">
        <TextBlock Text="Release readiness" FontSize="24"/>
        <TextBlock Text="Ready" Foreground="#31527C"/>
        <Button Content="Review details"/>
    </StackPanel>
</Border>
`],
        ['draft_view.rs', `// Original Rust 🧭
fn view() {
    let _ = rsx! {
        TextBlock { text: "Ready" }
    };
}
`],
    ] as const;
    for (const [name, source] of files) await writeFile(path.join(directory, name), source);
    const git = async (...args: string[]) => (await run('git', [
        '-c', 'user.name=FerroUI Test', '-c', 'user.email=tests@example.invalid',
        '-c', 'commit.gpgSign=false', '-c', 'core.autocrlf=false', '-c', `core.hooksPath=${path.join(directory, 'no-hooks')}`,
        ...args,
    ], { cwd: directory, windowsHide: true })).stdout.trim();
    await git('init', '-q');
    await git('add', '--', ...files.map(([name]) => name));
    await git('commit', '-qm', 'Original stage sources');
    await git('tag', 'stage-baseline');
    const commit = await git('rev-parse', 'HEAD');

    for (const [name, source] of files) {
        const relative = `${path.basename(directory)}/${name}`;
        const { session } = content<{ session: number }>(await invoke('designer_open', { path: relative }));
        const board = content<StageModel>(await invoke('designer_stages_open', { session }));
        assert.equal(board.sourceComparison, true);
        const document = await vscode.workspace.openTextDocument(vscode.Uri.file(path.join(directory, name)));
        const offset = source.indexOf('Ready');
        const edit = new vscode.WorkspaceEdit();
        edit.replace(document.uri, new vscode.Range(document.positionAt(offset), document.positionAt(offset + 'Ready'.length)), 'Draft 🧪');
        assert.ok(await vscode.workspace.applyEdit(edit));
        const draft = document.getText();
        const current = content<StageModel>(await invoke('designer_stages', { session }));
        const base = current.stages[0];
        const target = { session, stage: base.id, expected_epoch: base.epoch, reference: 'stage-baseline' };
        const read = (args: object) => invoke('designer_stage_source_compare', { ...target, ...args });
        assert.ok((await read({ expected_epoch: base.epoch + 1 })).isError);
        assert.ok((await read({ reference: 'unknown-reference' })).isError);
        const before = document.version;
        const { comparison } = content<{ comparison: StageSourceComparison }>(await read({ open: true }));
        assert.deepEqual(comparison, { path: name, reference: 'stage-baseline', commit, previous: source, current: draft });
        const tab = vscode.window.tabGroups.all.flatMap(group => group.tabs).find(item => item.input instanceof vscode.TabInputTextDiff
            && item.input.original.scheme === 'ferroui-stage-source');
        assert.ok(tab?.input instanceof vscode.TabInputTextDiff);
        assert.equal((await vscode.workspace.openTextDocument(tab.input.original)).getText(), source);
        assert.equal((await vscode.workspace.openTextDocument(tab.input.modified)).getText(), draft);
        await vscode.window.tabGroups.close(tab);
        assert.equal(document.version, before);
        assert.equal(await readFile(document.uri.fsPath, 'utf8'), source);
        assert.deepEqual(content<StageModel>(await invoke('designer_stages', { session })).manifest, current.manifest);
        await vscode.window.showTextDocument(document, { viewColumn: vscode.ViewColumn.One });
        await vscode.commands.executeCommand('undo');
        assert.equal(document.getText(), source);
        if (name.endsWith('.rs')) {
            const accepted = content<StageModel>(await invoke('designer_stages', { session })).stages[0];
            const incomplete = '// Original Rust 🧭\nfn view() {';
            const pending = new vscode.WorkspaceEdit();
            pending.replace(document.uri, new vscode.Range(document.positionAt(0), document.positionAt(source.length)), incomplete);
            assert.ok(await vscode.workspace.applyEdit(pending));
            const pendingComparison = await invoke('designer_stage_source_compare', { session, stage: accepted.id, expected_epoch: accepted.epoch });
            assert.deepEqual(content<{ comparison: StageSourceComparison }>(pendingComparison).comparison,
                { path: name, reference: 'HEAD', commit, previous: source, current: incomplete });
            await vscode.commands.executeCommand('undo');
            assert.equal(document.getText(), source);
        }
        await vscode.window.tabGroups.close(vscode.window.tabGroups.all.flatMap(group => group.tabs)
            .filter(item => item.label === name || item.label === `Design · ${name}` || item.label === `Stages · ${name}`));
    }
    assert.equal(await git('status', '--porcelain'), '');
    console.log('VS Code compared unsaved XAML and Rust, including an incomplete RSX draft, with Git and preserved history');
}
