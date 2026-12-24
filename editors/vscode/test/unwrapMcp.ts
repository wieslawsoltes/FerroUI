import { strict as assert } from 'node:assert';
import * as vscode from 'vscode';
import type { OutlineNode } from '../src/protocol';
import type { UnwrapPlan } from '../src/unwrapProtocol';
import type { McpFixture } from './mcp';
import { until } from './wait';

const xaml = [
    '<StackPanel xmlns="https://github.com/ferroui" Spacing="12">',
    '  <StackPanel Orientation="Horizontal" Spacing="6">',
    '    <!-- Preserve the 🍃 child comment -->',
    '    <Border Name="Lead" Width="80" Height="40" Background="#447799" />',
    '    <Border Name="Notes" Width="72" Height="30" Background="#AABBCC" />',
    '  </StackPanel>',
    '</StackPanel>',
    '',
].join('\r\n');

const rust = [
    'fn unrelated() -> Element { rsx! { TextBlock { text: "🍃 Other view" } } }',
    'fn view() -> Element {',
    '    rsx! { StackPanel { spacing: 12.0,',
    '        StackPanel { orientation: ::ferroui_base::layout::Orientation::Horizontal, spacing: 6.0,',
    '            // Preserve the 🍃 child comment',
    '            Border { name: "Lead", width: 80.0, height: 40.0, background: "#447799" }',
    '            Border { name: "Notes", width: 72.0, height: 30.0, background: "#AABBCC" }',
    '        }',
    '    } }',
    '}',
    '',
].join('\r\n');

export async function verifyUnwrapping({ invoke, content }: McpFixture): Promise<void> {
    for (const [path, source, line] of [
        ['layout-unwrap.xaml', xaml, 0],
        ['layout-unwrap.rs', rust, 2],
    ] as const) {
        const uri = vscode.Uri.joinPath(vscode.workspace.workspaceFolders![0].uri, path);
        await vscode.workspace.fs.writeFile(uri, Buffer.from(source));
        const document = await vscode.workspace.openTextDocument(uri);
        const { session } = content<{ session: number }>(await invoke('designer_open', {
            path, line, character: 15,
        }));
        content(await invoke('designer_view', { session, width: 640, height: 420 }));
        const outline = async () => content<{ revision: number; nodes: OutlineNode[] }>(
            await invoke('designer_outline', { session }));
        const before = await outline();
        const lead = before.nodes.find(node => node.name === 'Lead')!;
        const wrapper = before.nodes.find(node => node.id === lead.parent)!;
        const read = async (selection: number[], include_images: boolean) => invoke('designer_studio_query', {
            session, tool: 'designer_unwrap_selection', selection, arguments: { include_images },
        });
        const apply = async (revision: number, selection: number[], model: string) => invoke('designer_studio_edit', {
            session, expected_revision: revision, tool: 'designer_unwrap_selection_edit', selection,
            arguments: { expected_model: model },
        });
        const selection = [wrapper.id];
        const plan = content<UnwrapPlan>(await read(selection, true));
        const withoutImages = content<UnwrapPlan>(await read(selection, false));
        assert.equal(plan.model, withoutImages.model);
        assert.equal(plan.comparison?.before.width, 640);
        assert.equal(plan.comparison?.before.width, plan.comparison?.after.width);
        assert.ok(plan.comparison?.before.png.startsWith('iVBOR'));
        assert.ok(plan.comparison?.after.png.startsWith('iVBOR'));
        assert.notEqual(plan.comparison?.before.png, plan.comparison?.after.png);
        assertAdoptedStack(plan, path);
        assert.equal(document.getText(), source);
        assert.ok((await apply(before.revision, [lead.id], plan.model)).isError);

        content(await invoke('designer_view', { session, width: 420, height: 280 }));
        const resized = await outline();
        const nextLeadBefore = resized.nodes.find(node => node.name === 'Lead')!;
        const nextSelection = [nextLeadBefore.parent!];
        const fresh = content<UnwrapPlan>(await read(nextSelection, true));
        assert.equal(fresh.comparison?.after.width, 420);
        assertAdoptedStack(fresh, path);
        assert.notEqual(fresh.model, plan.model);
        assert.ok((await apply(resized.revision, nextSelection, plan.model)).isError);
        const version = document.version;
        content(await apply(resized.revision, nextSelection, fresh.model));
        assert.equal(document.version, version + 1);
        const after = await outline();
        const nextLead = after.nodes.find(node => node.name === 'Lead')!;
        assert.equal(after.nodes.find(node => node.id === nextLead.parent)?.parent, null);
        assert.ok(document.getText().includes('Preserve the 🍃 child comment'));
        assert.ok(!document.getText().replaceAll('\r\n', '').includes('\n'));

        content(await invoke('designer_history', { session, expected_version: document.version, action: 'undo' }));
        await until(() => document.getText() === source);
    }
    console.log('VS Code independently rendered XAML and RSX unwrap proposals, rejected a stale selection, and promoted children in one undoable edit');
}

function assertAdoptedStack(plan: UnwrapPlan, path: string): void {
    assert.deepEqual(plan.items.map(item => item.label), ['Lead', 'Notes'], path);
    const [lead, notes] = plan.items;
    assert.equal(notes.before.x - (lead.before.x + lead.before.width), 6, `${path}: wrapper row gap`);
    assert.equal(notes.after.y - (lead.after.y + lead.after.height), 12, `${path}: parent column gap`);
    // Fixed-width children with default Stretch are centered in the parent's cross-axis slot.
    const leadCenter = lead.after.x + lead.after.width / 2;
    const notesCenter = notes.after.x + notes.after.width / 2;
    assert.equal(notesCenter, leadCenter, `${path}: centered children in the parent column`);
}
