import { strict as assert } from 'node:assert';
import * as vscode from 'vscode';
import type { OutlineNode, Viewport } from '../src/protocol';
import type { ScrollLayoutModel } from '../src/scrollLayoutProtocol';
import type { McpFixture } from './mcpFixture';

export async function verifyScrollLayoutMcp({ invoke, content }: McpFixture): Promise<void> {
    for (const path of ['ScrollLayoutWorkbench.xaml', 'scroll_layout_workbench.rs']) {
        const document = await vscode.workspace.openTextDocument(vscode.Uri.joinPath(vscode.workspace.workspaceFolders![0].uri, path));
        const original = document.getText();
        const version = document.version;
        const { session, viewport } = content<{ session: number; viewport: Viewport }>(await invoke('designer_open', { path }));
        const outline = async () => content<{ revision: number; nodes: OutlineNode[] }>(await invoke('designer_outline', { session }));
        const measure = async (node: number) => content<ScrollLayoutModel | null>(await invoke('designer_studio_query', {
            session, tool: 'designer_scroll_layout', arguments: { node },
        }));
        const before = await outline();
        const owner = before.nodes.find(node => node.name === 'InboxScroll');
        const descendant = before.nodes.find(node => node.name === 'Heading');
        const outside = before.nodes.find(node => node.name === 'Outside');
        assert.ok(owner && descendant && outside);

        const model = await measure(owner.id);
        assert.ok(model?.viewportBounds, path + ' reports the accepted native viewport');
        assert.equal(model.node, owner.id);
        assert.equal(model.owner, owner.id);
        assert.equal(model.name, 'InboxScroll');
        assert.equal(model.units, 'pixels');
        assert.deepEqual(await measure(descendant.id), { ...model, node: descendant.id });
        assert.equal(await measure(outside.id), null);
        assert.equal((await outline()).revision, before.revision, path + ' reads scrolling without replacing the frame');

        const vertical = model.axes.find(axis => axis.axis === 'vertical');
        const horizontal = model.axes.find(axis => axis.axis === 'horizontal');
        assert.ok(vertical && horizontal);
        assert.ok(vertical.viewport > 0 && vertical.extent > vertical.viewport + 200);
        assert.equal(vertical.overflow, vertical.extent - vertical.viewport);
        assert.equal(vertical.offset, 0);
        assert.equal(vertical.startFraction, 0);
        assert.ok(Math.abs(vertical.visibleFraction - vertical.viewport / vertical.extent) < 1e-6);
        assert.equal(horizontal.overflow, 0);
        if (path.endsWith('.xaml')) {
            assert.equal(vertical.policy, 'Hidden');
            assert.equal(horizontal.policy, 'Disabled');
        } else {
            assert.notEqual(vertical.policy, 'Disabled');
        }

        const bounds = model.viewportBounds;
        const motion = content<{ revision: number }>(await invoke('designer_canvas_input', { session, expected_revision: before.revision,
            input: { kind: 'scroll', x: (bounds.x + bounds.width / 2) / viewport.width,
                y: (bounds.y + bounds.height / 2) / viewport.height, dx: 0, dy: -3 } }));
        assert.ok(motion.revision > before.revision);
        const scrolled = await measure(descendant.id);
        assert.equal(scrolled?.owner, owner.id);
        const after = scrolled?.axes.find(axis => axis.axis === 'vertical');
        assert.ok(after && after.offset > vertical.offset, path + ' reports the new native scroll offset');
        assert.equal(after.extent, vertical.extent);
        assert.equal(after.viewport, vertical.viewport);
        assert.ok(Math.abs(after.startFraction - after.offset / after.extent) < 1e-6);
        assert.equal(document.version, version);
        assert.equal(document.getText(), original);

        const tabs = vscode.window.tabGroups.all.flatMap(group => group.tabs)
            .filter(tab => tab.label === path || tab.label === 'Design · ' + path);
        await vscode.window.tabGroups.close(tabs);
    }
    console.log('VS Code MCP read measured scroll geometry and live offset from XAML and RSX without editing source');
}
