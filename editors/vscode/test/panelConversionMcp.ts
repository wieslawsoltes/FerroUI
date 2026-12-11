import { strict as assert } from 'node:assert';
import * as vscode from 'vscode';
import type { PanelConversionChoices, PanelConversionPlan } from '../src/panelConversionProtocol';
import type { OutlineNode } from '../src/protocol';
import type { McpFixture } from './mcpFixture';

const xaml = [
    '<Border xmlns="https://github.com/ferroui">',
    '  <StackPanel Name="Lane" Orientation="Horizontal" Spacing="8">',
    '    <!-- Preserve the 🍃 leaf order -->',
    '    <Border Name="First" Width="60" Height="30" Background="#447799" />',
    '    <Border Name="Second" Width="60" Height="30" Background="#AABBCC" />',
    '    <Border Name="Third" Width="60" Height="30" Background="#DDEEFF" />',
    '  </StackPanel>',
    '</Border>',
    '',
].join('\r\n');

const rust = [
    'fn banner() -> Element { rsx! { TextBlock { text: "🍃 Other view" } } }',
    'fn view() -> Element {',
    '    rsx! { Border {',
    '        StackPanel { name: "Lane", orientation: Orientation::Horizontal, spacing: 8.0,',
    '            // Preserve the 🍃 leaf order',
    '            Border { name: "First", width: 60.0, height: 30.0, background: "#447799" }',
    '            Border { name: "Second", width: 60.0, height: 30.0, background: "#AABBCC" }',
    '            Border { name: "Third", width: 60.0, height: 30.0, background: "#DDEEFF" }',
    '        }',
    '    } }',
    '}',
    '',
].join('\r\n');

export async function verifyPanelConversion({ invoke, content }: McpFixture): Promise<void> {
    for (const [path, original, line] of [
        ['panel-conversion.xaml', xaml, 1],
        ['panel-conversion.rs', rust, 2],
    ] as const) {
        const uri = vscode.Uri.joinPath(vscode.workspace.workspaceFolders![0].uri, path);
        await vscode.workspace.fs.writeFile(uri, Buffer.from(original));
        const document = await vscode.workspace.openTextDocument(uri);
        const { session } = content<{ session: number }>(await invoke('designer_open', {
            path, line, character: 15,
        }));
        const outline = async () => content<{ revision: number; nodes: OutlineNode[] }>(
            await invoke('designer_outline', { session }));
        const view = async (width: number) => {
            content(await invoke('designer_view', { session, width, height: 280 }));
            const frame = await outline();
            return { revision: frame.revision, node: frame.nodes.find(node => node.name === 'Lane')!.id };
        };
        let { revision, node } = await view(360);
        const read = (target?: string, include_images = false) => invoke('designer_studio_query', {
            session, tool: 'designer_panel_conversion',
            arguments: { node, include_images, ...(target ? { target } : {}) },
        });
        const apply = (target: string, model: string) => invoke('designer_studio_edit', {
            session, expected_revision: revision, tool: 'designer_panel_conversion_edit',
            arguments: { node, target, expected_model: model },
        });
        const choices = content<PanelConversionChoices>(await read());
        assert.deepEqual(choices.choices.filter(choice => !choice.reason).map(choice => choice.target),
            ['ReversibleStackPanel', 'WrapPanel', 'FlexPanel']);
        const wide = content<PanelConversionPlan>(await read('WrapPanel'));
        const wideFirst = wide.items.find(item => item.label === 'First')!;
        const wideThird = wide.items.find(item => item.label === 'Third')!;
        assert.equal(wideThird.after.y, wideFirst.after.y);
        ({ revision, node } = await view(140));
        const review = content<PanelConversionPlan>(await read('WrapPanel', true));
        const withoutImages = content<PanelConversionPlan>(await read('WrapPanel'));
        assert.equal(review.model, withoutImages.model);
        assert.equal(review.panel, node);
        assert.equal(review.panelLabel, 'Lane');
        assert.ok(review.patches.length > 0);
        assert.ok(review.comparison?.before.png.startsWith('iVBOR'));
        assert.ok(review.comparison?.after.png.startsWith('iVBOR'));
        assert.notEqual(review.comparison?.before.png, review.comparison?.after.png);
        assert.equal(review.changes.find(change => change.property === 'ItemSpacing')?.after, '8');
        const first = review.items.find(item => item.label === 'First')!;
        const third = review.items.find(item => item.label === 'Third')!;
        assert.equal(third.before.y, first.before.y);
        assert.ok(third.after.y > first.after.y);
        assert.equal(document.getText(), original);
        assert.ok((await apply('WrapPanel', wide.model)).isError);
        assert.ok((await apply('FlexPanel', review.model)).isError);
        const version = document.version;
        content(await apply('WrapPanel', review.model));
        assert.equal(document.version, version + 1);
        const after = await outline();
        const panel = after.nodes.find(node => node.name === 'Lane')!;
        assert.equal(panel.label, 'WrapPanel');
        const kids = after.nodes.filter(node => node.parent === panel.id);
        assert.deepEqual(kids.map(node => node.name), ['First', 'Second', 'Third']);
        assert.ok(kids[2].bounds!.y > kids[0].bounds!.y);
        const selected = content<{ selected: number }>(await invoke('designer_document', { session })).selected;
        assert.equal(selected, panel.id);
        assert.ok(document.getText().includes('Preserve the 🍃 leaf order'));
        assert.ok(!document.getText().replaceAll('\r\n', '').includes('\n'));
        content(await invoke('designer_history', { session, expected_version: document.version, action: 'undo' }));
        assert.equal(document.getText(), original);
        const tabs = vscode.window.tabGroups.all.flatMap(group => group.tabs)
            .filter(tab => tab.label === path || tab.label === 'Design · ' + path);
        await vscode.window.tabGroups.close(tabs);
    }
    console.log('VS Code MCP reviewed and converted authored XAML and Rust panels, reflowed the same children, and restored source in one Undo');
}
