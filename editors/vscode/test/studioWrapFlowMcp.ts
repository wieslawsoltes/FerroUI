import { strict as assert } from 'node:assert';
import * as vscode from 'vscode';
import type { FlowLayoutModel } from '../src/flowLayoutProtocol';
import type { OutlineNode } from '../src/protocol';
import type { McpFixture } from './mcpFixture';

const fixtures = [
    { path: 'WrapFlowWorkbench.xaml', initial: 'ItemWidth="72"', fixed: 'ItemWidth="100"', auto: 'ItemWidth="NaN"' },
    { path: 'wrap_flow_workbench.rs', initial: 'item_width: 72.0', fixed: 'item_width: 100.0', auto: 'item_width: ::core::primitive::f64::NAN' },
] as const;

export async function verifyWrapFlowMcp({ invoke, content }: McpFixture): Promise<void> {
    for (const { path, initial, fixed, auto } of fixtures) {
        const document = await vscode.workspace.openTextDocument(vscode.Uri.joinPath(vscode.workspace.workspaceFolders![0].uri, path));
        const original = document.getText();
        const { session } = content<{ session: number }>(await invoke('designer_open', { path }));
        const read = async () => {
            const { revision, nodes } = content<{ revision: number; nodes: OutlineNode[] }>(await invoke('designer_outline', { session }));
            const panel = nodes.find(node => node.name === 'Palette');
            const first = nodes.find(node => node.name === 'First');
            const third = nodes.find(node => node.name === 'Third');
            assert.ok(panel && first?.bounds && third?.bounds, path + ' exposes measured cards');
            const model = content<FlowLayoutModel | null>(await invoke('designer_studio_query', {
                session, tool: 'designer_flow_layout', arguments: { node: first.id },
            }));
            assert.equal(model?.type, 'WrapPanel');
            assert.equal(model?.panel, panel.id);
            assert.equal(model?.child, first.id);
            const field = model?.fields.find(field => field.key === 'ItemWidth');
            assert.ok(field?.enabled && field.allowAuto);
            assert.equal(field.kind, 'number');
            const offset = { x: third.bounds.x - first.bounds.x, y: third.bounds.y - first.bounds.y };
            return { revision, node: first.id, field, offset };
        };
        const setWidth = async ({ revision, node, field }: Awaited<ReturnType<typeof read>>, value: string) =>
            content(await invoke('designer_studio_edit', { session, expected_revision: revision, tool: 'designer_flow_layout_edit',
                selection: [node], arguments: { node, field_node: field.node, key: field.key, value } }));
        const undo = async (expected: string) => {
            content(await invoke('designer_history', { session, expected_version: document.version, action: 'undo' }));
            assert.equal(document.getText(), expected, path + ' restores the previous size in one Undo');
        };

        const before = await read();
        assert.equal(before.field.value, '72');
        assert.ok(before.offset.x > 100 && Math.abs(before.offset.y) < 1, path + ' starts with all three cards on one line');
        await setWidth(before, '100');
        const fixedSource = original.replace(initial, fixed);
        assert.equal(document.getText(), fixedSource);
        const wrapped = await read();
        assert.equal(wrapped.field.value, '100');
        assert.ok(wrapped.offset.y > 10 && Math.abs(wrapped.offset.x) < 20, path + ' wraps the third card below the first');

        await setWidth(wrapped, 'Auto');
        assert.equal(document.getText(), original.replace(initial, auto));
        const fitted = await read();
        assert.equal(fitted.field.value, 'Auto');
        assert.ok(fitted.offset.x > 100 && Math.abs(fitted.offset.y) < 1, path + ' fits the natural widths on one line');
        const version = document.version;
        await setWidth(fitted, 'Auto');
        assert.equal(document.version, version);
        assert.equal((await read()).revision, fitted.revision);
        await undo(fixedSource);
        await undo(original);

        const tabs = vscode.window.tabGroups.all.flatMap(group => group.tabs)
            .filter(tab => tab.label === path || tab.label === 'Design · ' + path);
        await vscode.window.tabGroups.close(tabs);
    }
    console.log('VS Code MCP reflowed WrapPanel at fixed and automatic item widths in XAML and RSX');
}
