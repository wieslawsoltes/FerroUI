import { strict as assert } from 'node:assert';
import * as vscode from 'vscode';
import type { OutlineNode } from '../src/protocol';
import type { UnwrapPlan, UnwrapPolicy, UnwrapPolicyCatalog } from '../src/unwrapProtocol';
import type { McpFixture } from './mcpFixture';
import { until } from './wait';

const xaml = [
    '<Canvas xmlns="https://github.com/ferroui" xmlns:c="clr-namespace:FerroUI.Controls" UseLayoutRounding="False">',
    '  <StackPanel Canvas.Left="-18.5" Canvas.Top="44.25" Orientation="Horizontal" Spacing="6">',
    '    <!-- Preserve the 🍃 child comment -->',
    '    <Border Name="Lead" c:Canvas.Left="10" Width="80" Height="40" Margin="0.5,2,0,0" Background="#447799" />',
    '    <Border Name="Notes" Canvas.Right="20" Width="72" Height="30" Background="#AABBCC" />',
    '  </StackPanel>',
    '  <Border Name="Sibling" Canvas.Left="240" Width="80" Height="40" Background="#DDCCAA" />',
    '</Canvas>',
    '',
].join('\r\n');

const rust = [
    'fn banner() -> Element { rsx! { TextBlock { text: "🍃 Other view" } } }',
    'fn view() -> Element {',
    '    rsx! { Canvas {',
    '        StackPanel { Canvas.left: -20.0, Canvas.top: 44.0, orientation: Orientation::Horizontal, spacing: 6.0,',
    '            // Preserve the 🍃 child comment',
    '            Border { name: "Lead", width: 80.0, height: 40.0, background: "#447799" }',
    '            Border { name: "Notes", Canvas.right: 20.0, width: 72.0, height: 30.0, background: "#AABBCC" }',
    '        }',
    '        Border { name: "Sibling", Canvas.left: 240.0, width: 80.0, height: 40.0, background: "#DDCCAA" }',
    '    } }',
    '}',
    '',
].join('\r\n');

export async function verifyCanvasUnwrap({ invoke, content }: McpFixture): Promise<void> {
    for (const [path, original, line] of [
        ['canvas-unwrap.xaml', xaml, 0],
        ['canvas-unwrap.rs', rust, 2],
    ] as const) {
        const uri = vscode.Uri.joinPath(vscode.workspace.workspaceFolders![0].uri, path);
        await vscode.workspace.fs.writeFile(uri, Buffer.from(original));
        const document = await vscode.workspace.openTextDocument(uri);
        const { session } = content<{ session: number }>(await invoke('designer_open', {
            path, line, character: 15,
        }));
        content(await invoke('designer_view', { session, width: 640, height: 420 }));
        const outline = async () => content<{ revision: number; nodes: OutlineNode[] }>(
            await invoke('designer_outline', { session }));
        const before = await outline();
        const lead = before.nodes.find(node => node.name === 'Lead')!;
        const selection = [lead.parent!];
        const read = (arguments_: object) => invoke('designer_studio_query', {
            session, tool: 'designer_unwrap_selection', selection, arguments: arguments_,
        });
        const apply = (policy: UnwrapPolicy, model: string) => invoke('designer_studio_edit', {
            session, expected_revision: before.revision, tool: 'designer_unwrap_selection_edit', selection,
            arguments: { policy, expected_model: model },
        });
        const catalog = content<UnwrapPolicyCatalog>(await read({ list_policies: true }));
        assert.equal(catalog.panel, selection[0]);
        assert.deepEqual(catalog.choices.filter(choice => !choice.reason).map(choice => choice.policy),
            ['adopt_parent', 'keep_canvas_positions']);
        const adopted = content<UnwrapPlan>(await read({ policy: 'adopt_parent' }));
        const plan = content<UnwrapPlan>(await read({ policy: 'keep_canvas_positions', include_images: true }));
        assert.equal(plan.policy, 'keep_canvas_positions');
        assert.notEqual(adopted.model, plan.model);
        assert.ok(plan.comparison?.before.png.startsWith('iVBOR'));
        assert.ok(plan.comparison?.after.png.startsWith('iVBOR'));
        assert.deepEqual(plan.items.map(item => item.label), ['Lead', 'Notes']);
        const left = path.endsWith('.xaml') ? 'c:Canvas.Left' : 'Canvas.Left';
        assert.ok(Number(plan.anchors?.find(anchor => anchor.label === 'Lead' && anchor.property === left)?.value) < 0);
        assert.ok(plan.anchors?.some(anchor => anchor.label === 'Notes' && anchor.property === 'Canvas.Right' && anchor.value === null));
        for (const item of plan.items) assertBounds(item.before, item.after);
        assert.equal(document.getText(), original);
        assert.ok((await apply('adopt_parent', plan.model)).isError);
        const version = document.version;
        content(await apply('keep_canvas_positions', plan.model));
        assert.equal(document.version, version + 1);
        const after = await outline();
        for (const name of ['Lead', 'Notes', 'Sibling']) {
            const previous = before.nodes.find(node => node.name === name)!;
            const current = after.nodes.find(node => node.name === name)!;
            assertBounds(previous.bounds, current.bounds);
        }
        const children = after.nodes.filter(node => node.parent === after.nodes[0].id);
        assert.deepEqual(children.map(node => node.name), ['Lead', 'Notes', 'Sibling']);
        const { selection: promoted } = content<{ selection: number[] }>(await invoke('designer_document', { session }));
        assert.deepEqual(promoted, children.slice(0, 2).map(node => node.id));
        assert.ok(document.getText().includes('Preserve the 🍃 child comment'));
        assert.ok(!document.getText().replaceAll('\r\n', '').includes('\n'));
        content(await invoke('designer_history', { session, expected_version: document.version, action: 'undo' }));
        await until(() => document.getText() === original);
        const tabs = vscode.window.tabGroups.all.flatMap(group => group.tabs)
            .filter(tab => tab.label === path || tab.label === 'Design · ' + path);
        await vscode.window.tabGroups.close(tabs);
    }
    console.log('VS Code MCP unwrapped XAML and Rust into Canvas with the same signed native positions and one Undo');
}

function assertBounds(before: OutlineNode['bounds'], after: OutlineNode['bounds']): void {
    assert.ok(before && after);
    for (const axis of ['x', 'y', 'width', 'height'] as const) {
        assert.ok(Math.abs(before[axis] - after[axis]) <= 0.000001, axis);
    }
}
