import { strict as assert } from 'node:assert';
import * as vscode from 'vscode';
import type { ArrangementModel, ArrangementParameters } from '../src/arrangementProtocol';
import type { OutlineNode } from '../src/protocol';
import type { McpFixture } from './mcpFixture';

export async function verifyStackArrangementMcp({ invoke, content }: McpFixture): Promise<void> {
    const fixtures = [
        { path: 'StackArrangementWorkbench.xaml', reversed: false, marginGap: 4 },
        { path: 'stack_arrangement_workbench.rs', reversed: true, marginGap: 0 },
    ];
    for (const { path, reversed, marginGap } of fixtures) {
        const document = await vscode.workspace.openTextDocument(vscode.Uri.joinPath(vscode.workspace.workspaceFolders![0].uri, path));
        const original = document.getText();
        const { session } = content<{ session: number }>(await invoke('designer_open', { path }));
        const outline = async () => content<{ revision: number; nodes: OutlineNode[] }>(await invoke('designer_outline', { session }));
        const initial = await outline();
        const owner = initial.nodes.find(node => node.name === 'Row');
        const selected = ['First', 'Second', 'Third'].map(name => {
            const node = initial.nodes.find(node => node.name === name);
            assert.ok(node?.bounds, path + ' exposes measured cards');
            return node.id;
        });
        assert.ok(owner);
        const spacing = (value: number) => path.endsWith('.xaml') ? `Spacing="${value}"` : `spacing: ${value}.0`;
        const query = (arguments_: ArrangementParameters = {}, selection = selected) => invoke('designer_studio_query', {
            session, tool: 'designer_arrangement', selection, arguments: arguments_,
        });
        const apply = (revision: number, plan: ArrangementModel, gap = plan.gap) => invoke('designer_studio_edit', {
            session, expected_revision: revision, tool: 'designer_arrangement_edit', selection: selected,
            arguments: { gap, expected_model: plan.model },
        });

        assert.ok((await query({}, selected.slice(0, 2))).isError, path + ' requires all stack siblings');
        assert.ok((await query({ operation: 'align_top' })).isError, path + ' keeps alignment specific to Canvas');
        const current = content<ArrangementModel>(await query());
        assert.equal(current.layout, 'stack');
        assert.equal(current.parent, owner.id);
        assert.equal(current.axis, 'horizontal');
        const currentGap = 12 + marginGap;
        assert.equal(current.gap, currentGap);
        assert.equal(current.spacing, 12);
        assert.deepEqual(current.gaps, [currentGap, currentGap]);
        assert.equal(current.edit_count, 0);
        const version = document.version;
        content(await apply(initial.revision, current));
        assert.equal(document.version, version);
        assert.equal((await outline()).revision, initial.revision, path + ' keeps its accepted frame after a no-op');

        const requestedGap = 20 + marginGap;
        const plan = content<ArrangementModel>(await query({ gap: requestedGap }));
        assert.equal(plan.gap, requestedGap);
        assert.equal(plan.spacing, 20);
        assert.equal(plan.edit_count, 1);
        assert.ok((await apply(initial.revision, plan, requestedGap + 1)).isError, path + ' rejects the token for a different gap');
        const ordered = [...plan.items].sort((a, b) => a.before.x - b.before.x);
        assert.deepEqual(ordered.map(item => item.node), reversed ? [...selected].reverse() : selected);
        for (const [index, item] of ordered.entries()) {
            assert.deepEqual(item.after, { ...item.before, x: item.before.x + index * 8 });
        }
        content(await apply(initial.revision, plan));
        assert.equal(document.getText(), original.replace(spacing(12), spacing(20)));
        assert.ok((await apply(initial.revision, plan)).isError, path + ' rejects the old frame');
        const updated = await outline();
        for (const item of plan.items) {
            assert.deepEqual(updated.nodes.find(node => node.id === item.node)?.bounds, item.after);
        }
        content(await invoke('designer_history', { session, expected_version: document.version, action: 'undo' }));
        assert.equal(document.getText(), original, path + ' restores the complete source in one Undo');

        const tabs = vscode.window.tabGroups.all.flatMap(group => group.tabs)
            .filter(tab => tab.label === path || tab.label === 'Design · ' + path);
        await vscode.window.tabGroups.close(tabs);
    }
    console.log('VS Code MCP reviewed and applied a single managed spacing edit with one-step Undo in XAML and RSX');
}
