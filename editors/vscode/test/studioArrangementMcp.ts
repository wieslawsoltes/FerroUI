import { strict as assert } from 'node:assert';
import * as vscode from 'vscode';
import type { ArrangementModel } from '../src/arrangementProtocol';
import type { OutlineNode } from '../src/protocol';
import type { McpFixture } from './mcpFixture';

export async function verifyArrangementMcp({ invoke, content }: McpFixture): Promise<void> {
    for (const path of ['SmartArrangementWorkbench.xaml', 'smart_arrangement_workbench.rs']) {
        const document = await vscode.workspace.openTextDocument(vscode.Uri.joinPath(vscode.workspace.workspaceFolders![0].uri, path));
        const original = document.getText();
        const version = document.version;
        const { session } = content<{ session: number }>(await invoke('designer_open', { path }));
        const outline = async () => content<{ revision: number; nodes: OutlineNode[] }>(await invoke('designer_outline', { session }));
        const start = await outline();
        const selected = ['First', 'Second', 'Third'].map(name => {
            const node = start.nodes.find(node => node.name === name);
            assert.ok(node?.bounds, path + ' exposes measured cards');
            return node.id;
        });
        const owner = start.nodes.find(node => node.name === 'Layout');
        const outside = start.nodes.find(node => node.name === 'Outside');
        assert.ok(owner && outside);

        const query = (selection: number[], gap?: number) => invoke('designer_studio_query', {
            session, tool: 'designer_arrangement', selection, arguments: gap === undefined ? {} : { gap },
        });
        const apply = (revision: number, plan: ArrangementModel, gap = plan.gap) => invoke('designer_studio_edit', {
            session, expected_revision: revision, tool: 'designer_arrangement_edit', selection: selected,
            arguments: { gap, expected_model: plan.model },
        });
        const left = (value: number) => path.endsWith('.xaml') ? 'Canvas.Left="' + value + '"' : 'Canvas.left: ' + value + '.0';
        const undo = async () => {
            content(await invoke('designer_history', { session, expected_version: document.version, action: 'undo' }));
            assert.equal(document.getText(), original, path + ' restores the complete source in one Undo');
        };

        assert.ok((await query([selected[0], outside.id])).isError, path + ' rejects children of different Canvas owners');
        const automatic = content<ArrangementModel>(await query(selected));
        assert.equal(automatic.parent, owner.id);
        assert.equal(automatic.axis, 'horizontal');
        assert.deepEqual(automatic.items.map(item => item.node), selected);
        assert.deepEqual(automatic.gaps, [44, 72]);
        assert.equal(automatic.gap, 58);
        const [first, second, third] = automatic.items;
        assert.deepEqual(first.after, first.before);
        assert.deepEqual(third.after, third.before);
        assert.equal(second.after.x - second.before.x, 14);
        assert.equal(second.after.y, second.before.y);
        assert.ok((await apply(start.revision, automatic, 16)).isError, path + ' rejects a token for a different gap');
        assert.equal(document.version, version);
        assert.equal((await outline()).revision, start.revision);

        content(await apply(start.revision, automatic));
        assert.equal(document.getText(), original.replace(left(116), left(130)));
        await undo();
        const current = await outline();
        const explicit = content<ArrangementModel>(await query(selected, 16));
        assert.equal(explicit.gap, 16);
        assert.deepEqual(explicit.items[0].after, explicit.items[0].before);
        content(await apply(current.revision, explicit));
        const arranged = original.replace(left(116), left(88)).replace(left(252), left(168));
        assert.equal(document.getText(), arranged);
        assert.ok((await apply(current.revision, explicit)).isError, path + ' rejects the old frame');
        const accepted = await outline();
        for (const item of explicit.items) {
            assert.deepEqual(accepted.nodes.find(node => node.id === item.node)?.bounds, item.after);
        }
        const unchanged = content<ArrangementModel>(await query(selected));
        assert.equal(unchanged.gap, 16);
        assert.equal(unchanged.edit_count, 0);
        const acceptedVersion = document.version;
        content(await apply(accepted.revision, unchanged));
        assert.equal(document.getText(), arranged);
        assert.equal(document.version, acceptedVersion);
        assert.equal((await outline()).revision, accepted.revision, path + ' preserves its accepted frame after a no-op');
        await undo();

        const tabs = vscode.window.tabGroups.all.flatMap(group => group.tabs)
            .filter(tab => tab.label === path || tab.label === 'Design · ' + path);
        await vscode.window.tabGroups.close(tabs);
    }
    console.log('VS Code MCP applied measured Smart Arrangement in XAML and RSX with checked gaps and one-step Undo');
}
