import { strict as assert } from 'node:assert';
import * as vscode from 'vscode';
import type { GridTrackAxis, GridTracksCatalog } from '../src/gridTracksProtocol';
import type { OutlineNode } from '../src/protocol';
import type { McpFixture } from './mcpFixture';

interface TrackLength { axis: GridTrackAxis; index: number; length: string }

export async function verifyGridBatchMcp({ invoke, content }: McpFixture): Promise<void> {
    for (const path of ['GridWorkbench.xaml', 'grid_workbench.rs']) {
        const document = await vscode.workspace.openTextDocument(vscode.Uri.joinPath(vscode.workspace.workspaceFolders![0].uri, path));
        const original = document.getText();
        const initialVersion = document.version;
        const { session } = content<{ session: number }>(await invoke('designer_open', { path }));
        const read = async () => {
            const { revision, nodes } = content<{ revision: number; nodes: OutlineNode[] }>(await invoke('designer_outline', { session }));
            const grid = nodes.find(node => node.name === 'CustomerGrid');
            assert.ok(grid, `${path} exposes the Grid`);
            const catalog = content<GridTracksCatalog>(await invoke('designer_studio_query', {
                session, tool: 'designer_grid_tracks', arguments: { node: grid.id },
            }));
            assert.equal(catalog.panel, grid.id);
            return { revision, grid: grid.id, catalog };
        };
        const edit = ({ revision, grid }: Awaited<ReturnType<typeof read>>, tracks: TrackLength[]) =>
            invoke('designer_studio_edit', { session, expected_revision: revision, tool: 'designer_grid_track_edit',
                arguments: { panel: grid, action: 'set_batch', tracks } });
        const lock = async (locked: boolean) => {
            const { revision, grid } = await read();
            const { layer_epoch, scope_epoch } = content<{ layer_epoch: number; scope_epoch: number }>(
                await invoke('designer_studio_query', { session, tool: 'designer_layers', arguments: {} }));
            content(await invoke('designer_studio_present', { session, expected_revision: revision, tool: 'designer_layer',
                arguments: { action: 'set_locked', nodes: [grid], locked, expected_layer_epoch: layer_epoch, expected_scope_epoch: scope_epoch } }));
        };

        const tracks: TrackLength[] = [{ axis: 'rows', index: 0, length: '28' }, { axis: 'columns', index: 1, length: '2*' },
            { axis: 'rows', index: 1, length: '3*' }, { axis: 'columns', index: 0, length: '100' }];
        const noChange: TrackLength[] = [{ axis: 'rows', index: 0, length: 'Auto' }, { axis: 'columns', index: 1, length: '*' }];
        const accepted = await read();
        content(await edit(accepted, noChange));
        assert.equal(document.version, initialVersion, `${path} accepts a batch of unchanged lengths without editing`);
        assert.equal((await read()).revision, accepted.revision, `${path} keeps the frame for unchanged lengths`);
        assert.ok((await edit(await read(), [...tracks, tracks[0]])).isError, `${path} rejects duplicate tracks`);
        assert.ok((await edit(await read(), [...tracks, { axis: 'columns', index: 2, length: 'Auto' }])).isError,
            `${path} rejects a batch containing an out-of-range track`);
        assert.equal((await read()).revision, accepted.revision, `${path} keeps the frame after a rejected batch`);
        await lock(true);
        const locked = await read();
        assert.equal(locked.catalog.writable, false);
        assert.ok((await edit(locked, tracks)).isError, `${path} rejects an edit to a locked Grid`);
        assert.equal(document.version, initialVersion);
        assert.equal(document.getText(), original, `${path} rejected all invalid batches atomically`);
        await lock(false);

        const frame = await read();
        content(await edit(frame, tracks));
        const expected = path.endsWith('.xaml')
            ? original.replace('Height="Auto" MinHeight', 'Height="28" MinHeight').replace('Height="*"', 'Height="3*"')
                .replace('ColumnDefinitions="*,*"', 'ColumnDefinitions="100,2*"')
            : original.replace('row_definitions: "Auto,*"', 'row_definitions: "28,3*"')
                .replace('column_definitions: "*,*"', 'column_definitions: "100,2*"');
        assert.equal(document.getText(), expected, `${path} updates both axes and preserves the rest of the source`);
        assert.ok((await edit(frame, noChange)).isError, `${path} rejects stale batches`);
        content(await invoke('designer_history', { session, expected_version: document.version, action: 'undo' }));
        assert.equal(document.getText(), original, `${path} restores every track in one Undo`);

        const tabs = vscode.window.tabGroups.all.flatMap(group => group.tabs)
            .filter(tab => tab.label === path || tab.label === `Design · ${path}`);
        await vscode.window.tabGroups.close(tabs);
    }
    console.log('VS Code MCP edited mixed-axis Grid track batches atomically in XAML and RSX and restored both axes in one Undo');
}
