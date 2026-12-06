import { strict as assert } from 'node:assert';
import * as vscode from 'vscode';
import type { ArrangementModel, ArrangementParameters } from '../src/arrangementProtocol';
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

        const query = (selection: number[], arguments_: ArrangementParameters = {}) => invoke('designer_studio_query', {
            session, tool: 'designer_arrangement', selection, arguments: arguments_,
        });
        const apply = (revision: number, plan: ArrangementModel, arguments_: ArrangementParameters = { gap: plan.gap }) => invoke('designer_studio_edit', {
            session, expected_revision: revision, tool: 'designer_arrangement_edit', selection: selected,
            arguments: { ...arguments_, expected_model: plan.model },
        });
        const left = (value: number) => path.endsWith('.xaml') ? 'Canvas.Left="' + value + '"' : 'Canvas.left: ' + value + '.0';
        const top = (value: number) => path.endsWith('.xaml') ? 'Canvas.Top="' + value + '"' : 'Canvas.top: ' + value + '.0';
        const acceptedBounds = async (plan: ArrangementModel) => {
            const accepted = await outline();
            for (const item of plan.items) {
                assert.deepEqual(accepted.nodes.find(node => node.id === item.node)?.bounds, item.after);
            }
            return accepted;
        };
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
        assert.ok((await apply(start.revision, automatic, { gap: 16 })).isError, path + ' rejects a token for a different gap');
        assert.equal(document.version, version);
        assert.equal((await outline()).revision, start.revision);

        content(await apply(start.revision, automatic));
        assert.equal(document.getText(), original.replace(left(116), left(130)));
        await undo();
        const current = await outline();
        const explicit = content<ArrangementModel>(await query(selected, { gap: 16 }));
        assert.equal(explicit.gap, 16);
        assert.deepEqual(explicit.items[0].after, explicit.items[0].before);
        content(await apply(current.revision, explicit));
        const arranged = original.replace(left(116), left(88)).replace(left(252), left(168));
        assert.equal(document.getText(), arranged);
        assert.ok((await apply(current.revision, explicit)).isError, path + ' rejects the old frame');
        const accepted = await acceptedBounds(explicit);
        const unchanged = content<ArrangementModel>(await query(selected));
        assert.equal(unchanged.gap, 16);
        assert.equal(unchanged.edit_count, 0);
        const acceptedVersion = document.version;
        content(await apply(accepted.revision, unchanged));
        assert.equal(document.getText(), arranged);
        assert.equal(document.version, acceptedVersion);
        assert.equal((await outline()).revision, accepted.revision, path + ' preserves its accepted frame after a no-op');
        await undo();

        const alignFrame = await outline();
        const alignTop = { operation: 'align_top' } as const;
        const alignment = content<ArrangementModel>(await query(selected, alignTop));
        assert.equal(alignment.operation, alignTop.operation);
        assert.equal(alignment.axis, 'vertical');
        assert.equal(alignment.gap, undefined);
        for (const item of alignment.items) {
            assert.equal(item.after.y, alignment.items[0].before.y);
            assert.equal(item.after.x, item.before.x);
        }
        assert.ok((await apply(alignFrame.revision, alignment, { operation: 'align_bottom' })).isError);
        assert.equal((await outline()).revision, alignFrame.revision);
        content(await apply(alignFrame.revision, alignment, alignTop));
        assert.equal(document.getText(), original.replace(top(24), top(20)).replace(top(30), top(20)));
        await acceptedBounds(alignment);
        await undo();

        const distributeFrame = await outline();
        const distribute = { operation: 'distribute_horizontal' } as const;
        assert.ok((await query(selected.slice(0, 2), distribute)).isError, path + ' requires three controls for distribution');
        const distribution = content<ArrangementModel>(await query(selected, distribute));
        assert.equal(distribution.operation, distribute.operation);
        assert.equal(distribution.gap, 58);
        assert.ok((await apply(distributeFrame.revision, distribution, { gap: 58 })).isError,
            path + ' binds distribution and equal-gap tokens to their operations');
        content(await apply(distributeFrame.revision, distribution, distribute));
        assert.equal(document.getText(), original.replace(left(116), left(130)));
        await acceptedBounds(distribution);
        await undo();

        const matchFrame = await outline();
        const matchSize = { operation: 'match_size' } as const;
        const match = content<ArrangementModel>(await query(selected, matchSize));
        assert.equal(match.operation, matchSize.operation);
        assert.equal(match.axis, 'both');
        assert.equal(match.gap, undefined);
        const reference = match.items[0].before;
        for (const { before, after } of match.items) {
            assert.deepEqual(after, { ...before, width: reference.width, height: reference.height });
        }
        content(await apply(matchFrame.revision, match, matchSize));
        const width = (value: number) => path.endsWith('.xaml') ? 'Width="' + value + '"' : 'width: ' + value + '.0';
        const height = (value: number) => path.endsWith('.xaml') ? 'Height="' + value + '"' : 'height: ' + value + '.0';
        const matched = original.replace(width(64), width(48)).replace(width(78), width(48))
            .replace(height(34), height(40)).replace(height(46), height(40));
        assert.equal(document.getText(), matched);
        await acceptedBounds(match);
        await undo();

        const tabs = vscode.window.tabGroups.all.flatMap(group => group.tabs)
            .filter(tab => tab.label === path || tab.label === 'Design · ' + path);
        await vscode.window.tabGroups.close(tabs);
    }
    console.log('VS Code MCP applied checked gap, alignment, distribution and size plans in XAML and RSX with one-step Undo');
}
