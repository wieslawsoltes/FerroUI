import { strict as assert } from 'node:assert';
import * as vscode from 'vscode';
import type { FlowLayoutField, FlowLayoutModel } from '../src/flowLayoutProtocol';
import type { OutlineNode } from '../src/protocol';
import type { McpFixture } from './mcpFixture';

const fixtures = [
    { path: 'DockFlowWorkbench.xaml', left: 'DockPanel.Dock="Left"', right: 'DockPanel.Dock="Right"',
        fill: 'LastChildFill="True"', release: 'LastChildFill="False"', bottom: 'DockPanel.Dock="Bottom"', top: 'DockPanel.Dock="Top"' },
    { path: 'dock_flow_workbench.rs', left: 'Dock::Left', right: '::ferroui_controls::Dock::Right',
        fill: 'last_child_fill: true', release: 'last_child_fill: false', bottom: 'Dock::Bottom', top: '::ferroui_controls::Dock::Top' },
] as const;

export async function verifyDockFlowMcp({ invoke, content }: McpFixture): Promise<void> {
    for (const { path, left, right, fill, release, bottom, top } of fixtures) {
        const document = await vscode.workspace.openTextDocument(vscode.Uri.joinPath(vscode.workspace.workspaceFolders![0].uri, path));
        const original = document.getText();
        const { session } = content<{ session: number }>(await invoke('designer_open', { path }));
        const read = async (name: 'Rail' | 'Content') => {
            const { revision, nodes } = content<{ revision: number; nodes: OutlineNode[] }>(await invoke('designer_outline', { session }));
            const panel = nodes.find(node => node.name === 'Dashboard');
            const child = nodes.find(node => node.name === name);
            assert.ok(panel?.bounds && child?.bounds, path + ' exposes measured DockPanel bounds');
            const model = content<FlowLayoutModel | null>(await invoke('designer_studio_query', {
                session, tool: 'designer_flow_layout', arguments: { node: child.id },
            }));
            assert.equal(model?.type, 'DockPanel');
            assert.equal(model?.panel, panel.id);
            assert.equal(model?.child, child.id);
            assert.equal(model?.mainAxis, undefined);
            const edge = model?.fields.find(field => field.key === 'DockPanel.Dock');
            const fillControl = model?.fields.find(field => field.key === 'LastChildFill');
            assert.ok(edge && fillControl);
            assert.equal(edge.node, child.id);
            assert.equal(fillControl.node, panel.id);
            const offset = { x: child.bounds.x - panel.bounds.x, y: child.bounds.y - panel.bounds.y };
            return { revision, node: child.id, edge, fillControl, offset, height: child.bounds.height };
        };
        const edit = ({ revision, node }: Awaited<ReturnType<typeof read>>, field: FlowLayoutField, value: string) =>
            invoke('designer_studio_edit', { session, expected_revision: revision, tool: 'designer_flow_layout_edit',
                selection: [node], arguments: { node, field_node: field.node, key: field.key, value } });
        const undo = async (expected: string) => {
            content(await invoke('designer_history', { session, expected_version: document.version, action: 'undo' }));
            assert.equal(document.getText(), expected, path + ' restores the previous docking in one Undo');
        };

        const rail = await read('Rail');
        assert.equal(rail.edge.value, 'Left');
        assert.equal(rail.edge.enabled, true);
        assert.ok(Math.abs(rail.offset.x) < 1);
        content(await edit(rail, rail.edge, 'Right'));
        const railSource = original.replace(left, right);
        assert.equal(document.getText(), railSource);
        const movedRail = await read('Rail');
        assert.equal(movedRail.edge.value, 'Right');
        assert.ok(movedRail.offset.x > 120, path + ' docks the rail at the opposite edge');

        const filling = await read('Content');
        assert.equal(filling.fillControl.value, 'True');
        assert.equal(filling.fillControl.kind, 'toggle');
        assert.equal(filling.edge.value, 'Bottom');
        assert.equal(filling.edge.enabled, false);
        assert.ok(filling.height > 100, path + ' gives the last child the remaining slot');
        const version = document.version;
        assert.ok((await edit(filling, filling.edge, 'Top')).isError, path + ' protects the last child while it fills');
        assert.equal(document.version, version);
        assert.equal((await read('Content')).revision, filling.revision);
        content(await edit(filling, filling.fillControl, 'False'));
        const released = railSource.replace(fill, release);
        assert.equal(document.getText(), released);
        assert.ok((await edit(filling, filling.fillControl, 'True')).isError, path + ' rejects the old frame');

        const dockable = await read('Content');
        assert.equal(dockable.edge.enabled, true);
        assert.equal(dockable.edge.value, 'Bottom');
        assert.ok(dockable.offset.y > 70, path + ' honors the authored Bottom edge');
        content(await edit(dockable, dockable.edge, 'Top'));
        assert.equal(document.getText(), released.replace(bottom, top));
        const docked = await read('Content');
        assert.equal(docked.edge.value, 'Top');
        assert.ok(Math.abs(docked.offset.y) < 1, path + ' arranges the child at the top');
        await undo(released);
        await undo(railSource);
        await undo(original);

        const tabs = vscode.window.tabGroups.all.flatMap(group => group.tabs)
            .filter(tab => tab.label === path || tab.label === 'Design · ' + path);
        await vscode.window.tabGroups.close(tabs);
    }
    console.log('VS Code MCP edited measured DockPanel edges in XAML and RSX and protected the filled child');
}
