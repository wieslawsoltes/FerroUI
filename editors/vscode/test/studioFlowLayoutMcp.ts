import { strict as assert } from 'node:assert';
import * as vscode from 'vscode';
import type { FlowLayoutField, FlowLayoutModel } from '../src/flowLayoutProtocol';
import type { OutlineNode } from '../src/protocol';
import type { McpFixture } from './mcpFixture';

const fixtures = [
    {
        path: 'PanelFlowWorkbench.xaml', panelType: 'FlexPanel',
        direction: { key: 'Direction', before: 'Row', after: 'Column', source: ['Direction="Row"', 'Direction="Column"'] },
        protectedKey: 'RowSpacing',
        child: { key: 'Flex.Grow', before: '0', after: '1', source: ['Flex.Grow="0"', 'Flex.Grow="1"'] },
    },
    {
        path: 'panel_flow_workbench.rs', panelType: 'StackPanel',
        direction: { key: 'Orientation', before: 'Horizontal', after: 'Vertical',
            source: ['orientation: Orientation::Horizontal', 'orientation: ::ferroui_base::layout::Orientation::Vertical'] },
        protectedKey: 'Spacing',
        child: { key: 'HorizontalAlignment', before: 'Left', after: 'Right',
            source: ['horizontal_alignment: HorizontalAlignment::Left', 'horizontal_alignment: ::ferroui_base::layout::HorizontalAlignment::Right'] },
    },
] as const;

export async function verifyFlowLayoutMcp({ invoke, content }: McpFixture): Promise<void> {
    for (const { path, panelType, direction, protectedKey, child } of fixtures) {
        const document = await vscode.workspace.openTextDocument(vscode.Uri.joinPath(vscode.workspace.workspaceFolders![0].uri, path));
        const original = document.getText();
        const version = document.version;
        const { session } = content<{ session: number }>(await invoke('designer_open', { path }));
        const read = async () => {
            const { revision, nodes } = content<{ revision: number; nodes: OutlineNode[] }>(await invoke('designer_outline', { session }));
            const panel = nodes.find(node => node.name === 'Lane');
            const first = nodes.find(node => node.name === 'First');
            const second = nodes.find(node => node.name === 'Second');
            assert.ok(panel && first?.bounds && second?.bounds, path + ' exposes measured flow children');
            const model = content<FlowLayoutModel | null>(await invoke('designer_studio_query', {
                session, tool: 'designer_flow_layout', arguments: { node: first.id },
            }));
            assert.ok(model);
            assert.equal(model.panel, panel.id);
            assert.equal(model.child, first.id);
            assert.equal(model.type, panelType);
            const offset = { x: second.bounds.x - first.bounds.x, y: second.bounds.y - first.bounds.y };
            return { revision, node: first.id, panel: panel.id, model, offset };
        };
        const edit = ({ revision, node }: Awaited<ReturnType<typeof read>>, field: FlowLayoutField, value: string, field_node = field.node) =>
            invoke('designer_studio_edit', { session, expected_revision: revision, tool: 'designer_flow_layout_edit',
                selection: [node], arguments: { node, field_node, key: field.key, value } });
        const undo = async (expected: string) => {
            content(await invoke('designer_history', { session, expected_version: document.version, action: 'undo' }));
            assert.equal(document.getText(), expected, path + ' restores the previous flow in one Undo');
        };

        const before = await read();
        const axis = fieldOf(before.model, direction.key);
        const protectedField = fieldOf(before.model, protectedKey);
        assert.equal(before.model.mainAxis, 'horizontal');
        assert.ok(before.offset.x > 10 && Math.abs(before.offset.y) < 1, path + ' begins in one measured row');
        assert.equal(axis.node, before.panel);
        assert.equal(axis.value, direction.before);
        assert.equal(axis.enabled, true);
        assert.equal(protectedField.enabled, false);
        assert.ok((await edit(before, protectedField, '12')).isError, path + ' preserves its binding or computed value');
        assert.ok((await edit(before, axis, direction.after, before.node)).isError, path + ' rejects a foreign field owner');
        content(await edit(before, axis, direction.before));
        assert.equal(document.version, version);
        assert.equal(document.getText(), original);
        assert.equal((await read()).revision, before.revision, path + ' preserves the accepted frame after rejection and no-op');

        content(await edit(before, axis, direction.after));
        const reflowed = original.replace(direction.source[0], direction.source[1]);
        assert.equal(document.getText(), reflowed);
        assert.ok((await edit(before, axis, direction.before)).isError, path + ' rejects the old frame');
        const vertical = await read();
        assert.equal(vertical.model.mainAxis, 'vertical');
        assert.ok(vertical.offset.y > 10, path + ' arranges the second child below the first');
        const field = fieldOf(vertical.model, child.key);
        assert.equal(field.node, vertical.node);
        assert.equal(field.group, 'child');
        assert.equal(field.value, child.before);
        assert.equal(field.enabled, true);
        content(await edit(vertical, field, child.after));
        assert.equal(document.getText(), reflowed.replace(child.source[0], child.source[1]));
        assert.equal(fieldOf((await read()).model, child.key).value, child.after);
        await undo(reflowed);
        await undo(original);

        const tabs = vscode.window.tabGroups.all.flatMap(group => group.tabs)
            .filter(tab => tab.label === path || tab.label === 'Design · ' + path);
        await vscode.window.tabGroups.close(tabs);
    }
    console.log('VS Code MCP edited checked panel and child flow fields, measured reflow, and preserved one-step Undo');
}

function fieldOf(model: FlowLayoutModel, key: string): FlowLayoutField {
    const field = model.fields.find(field => field.key === key);
    assert.ok(field, model.type + ' exposes ' + key);
    return field;
}
