import { strict as assert } from 'node:assert';
import * as vscode from 'vscode';
import type { OutlineNode } from '../src/protocol';
import type { McpFixture } from './mcpFixture';
import { until } from './wait';

const xaml = [
    '<Canvas xmlns="https://github.com/ferroui" ClipToBounds="True" Width="160" Height="100">',
    '  <!-- 🍃 Keep source order -->',
    '  <Border Name="BackLayer" Canvas.Left="-20" Width="80" Height="60" Background="#556677"/>',
    '  <Border Name="MiddleLayer" Width="80" Height="60" Background="#884455"/>',
    '  <Border Name="TopLayer" Width="80" Height="60" Background="#334477"/>',
    '</Canvas>',
    '',
].join('\r\n');

const rust = [
    'fn view() -> Element { rsx! { Canvas { clip_to_bounds: true, width: 160.0, height: 100.0,',
    '    // 🍃 Keep source order',
    '    Border { name: "BackLayer", Canvas.left: -20.0, width: 80.0, height: 60.0, background: "#556677" }',
    '    Border { name: "MiddleLayer", width: 80.0, height: 60.0, background: "#884455" }',
    '    Border { name: "TopLayer", width: 80.0, height: 60.0, background: "#334477" }',
    '} } }',
    '',
].join('\r\n');

interface LayerModel {
    model: string;
    items: { label: string; zIndex: number; clipped: boolean | null; obscured: boolean | null;
        visibility: { visible: boolean; authored: string | null };
        design: { hidden: boolean; locked: boolean; outsideIsolation: boolean } }[];
    actions: { id: string; reason: string | null; changes: { label: string; property: string; value: string }[] }[];
}

export async function verifyAuthoredLayers({ invoke, content }: McpFixture): Promise<void> {
    for (const [path, original] of [['authored-layers.xaml', xaml], ['authored-layers.rs', rust]] as const) {
        const uri = vscode.Uri.joinPath(vscode.workspace.workspaceFolders![0].uri, path);
        await vscode.workspace.fs.writeFile(uri, Buffer.from(original));
        const document = await vscode.workspace.openTextDocument(uri);
        const { session } = content<{ session: number }>(await invoke('designer_open', { path, line: 0, character: 28 }));
        const outline = async () => content<{ revision: number; nodes: OutlineNode[] }>(await invoke('designer_outline', { session }));
        const siblings = async () => {
            const frame = await outline();
            return { revision: frame.revision, ids: frame.nodes.filter(node => node.name?.endsWith('Layer')).map(node => node.id) };
        };
        const query = async (selection: number[]) => content<LayerModel>(await invoke('designer_studio_query', {
            session, tool: 'designer_layer_authoring', selection, arguments: {},
        }));
        const apply = (revision: number, selection: number[], action: string, model: string) => invoke('designer_studio_edit', {
            session, expected_revision: revision, tool: 'designer_layer_authoring_edit', selection,
            arguments: { action, expected_model: model },
        });
        const undo = async (expected: string = original) => {
            content(await invoke('designer_history', { session, action: 'undo', expected_version: document.version }));
            await until(() => document.getText() === expected);
        };

        const first = await siblings();
        assert.equal(first.ids.length, 3);
        const back = [first.ids[0]];
        const model = await query(back);
        assert.equal(model.items[0].visibility.visible, true);
        assert.equal(model.items[0].clipped, true);
        assert.deepEqual(model.items[0].design, { hidden: false, locked: false, outsideIsolation: false });
        const raise = model.actions.find(action => action.id === 'raise')!;
        assert.ok(!raise.reason && raise.changes.length);
        assert.ok(raise.changes.every(change => change.property === 'ZIndex'));
        assert.ok((await apply(first.revision, [first.ids[2]], 'back', model.model)).isError);
        content(await apply(first.revision, back, 'raise', model.model));

        const raised = await siblings();
        const raisedOrder = (await query(raised.ids)).items.slice().sort((a, b) => a.zIndex - b.zIndex);
        assert.deepEqual(raisedOrder.map(item => item.label), ['MiddleLayer', 'BackLayer', 'TopLayer']);
        assert.ok(document.getText().includes('🍃 Keep source order'));
        assert.ok(!document.getText().replaceAll('\r\n', '').includes('\n'));
        await undo();

        const reset = await siblings();
        const selected = [reset.ids[0]];
        const visible = await query(selected);
        const version = document.version;
        content(await apply(reset.revision, selected, 'hide', visible.model));
        assert.equal(document.version, version + 1);
        const hidden = await siblings();
        const hiddenModel = await query([hidden.ids[0]]);
        assert.equal(hiddenModel.items[0].visibility.visible, false);
        assert.equal(hiddenModel.items[0].design.hidden, false);
        const show = hiddenModel.actions.find(action => action.id === 'show');
        assert.ok(show && show.reason === null);
        assert.ok(show.changes.some(change => change.label === 'BackLayer' && change.property === 'IsVisible' && change.value === 'True'));
        assert.ok((await apply(reset.revision, selected, 'hide', visible.model)).isError);
        const hiddenSource = document.getText();
        content(await apply(hidden.revision, [hidden.ids[0]], 'show', hiddenModel.model));
        const shown = await siblings();
        assert.equal((await query([shown.ids[0]])).items[0].visibility.visible, true);
        await undo(hiddenSource);
        await undo();

        await vscode.window.tabGroups.close(vscode.window.tabGroups.all.flatMap(group => group.tabs)
            .filter(tab => tab.label === path || tab.label === 'Design · ' + path));
    }
    console.log('VS Code MCP inspected real layer geometry and applied checked XAML and RSX visibility and stacking with one Undo');
}
