import { strict as assert } from 'node:assert';
import * as vscode from 'vscode';
import type { GridTracksCatalog } from '../src/gridTracksProtocol';
import type { McpFixture } from './mcp';

export async function verifyGridMcp({ invoke, content }: McpFixture): Promise<void> {
    for (const path of ['GridWorkbench.xaml', 'grid_workbench.rs']) {
        const document = await vscode.workspace.openTextDocument(vscode.Uri.joinPath(vscode.workspace.workspaceFolders![0].uri, path));
        const original = document.getText();
        const { session } = content<{ session: number }>(await invoke('designer_open', { path }));
        const readGrid = async () => {
            const { revision, nodes } = content<{ revision: number; nodes: { name: string | null; id: number }[] }>(
                await invoke('designer_outline', { session }));
            const target = nodes.find(node => node.name === 'Cell');
            assert.ok(target);
            const model = content<GridTracksCatalog>(
                await invoke('designer_studio_query', { session, tool: 'designer_grid_tracks', arguments: { node: target.id } }));
            assert.equal(model.panel, nodes.find(node => node.name === 'CustomerGrid')?.id);
            assert.ok(model.writable);
            assert.deepEqual(model.axes.find(axis => axis.axis === 'rows')?.tracks?.map(track => track.length), ['Auto', '*']);
            return { revision, model };
        };
        const { revision, model } = await readGrid();
        const edit = { session, expected_revision: revision, tool: 'designer_grid_track_edit',
            arguments: { panel: model.panel, action: 'insert', axis: 'rows', index: 0, length: '24' } };
        content(await invoke('designer_studio_edit', edit));
        if (path.endsWith('.xaml')) {
            assert.match(document.getText(), /<RowDefinition Height="24"/);
            assert.match(document.getText(), /<RowDefinition Height="Auto" MinHeight="10" \/>/);
            assert.match(document.getText(), /Grid.Row="2" Grid.Column="1"/);
        } else {
            assert.equal(document.getText(), original.replace('"Auto,*"', '"24,Auto,*"').replace('Grid.row: 1', 'Grid.row: 2'));
        }
        assert.ok((await invoke('designer_studio_edit', edit)).isError);
        content(await invoke('designer_history', { session, expected_version: document.version, action: 'undo' }));
        assert.equal(document.getText(), original);

        const { revision: resizeRevision, model: measured } = await readGrid();
        const geometry = measured.geometry;
        assert.ok(geometry?.lines.length && geometry.labels.length, `${path} exposes measured Grid guides`);
        const row = geometry.handles.find(handle => handle.axis === 'rows' && handle.index === 0);
        assert.ok(row, `${path} exposes the first row handle`);
        assert.equal(row.disabledReason, null);
        assert.ok(Number.isFinite(row.value) && row.value >= 0);
        assert.ok(Math.hypot(row.vector.x, row.vector.y) > 0);
        const step = 10;
        const resize = { session, expected_revision: resizeRevision, tool: 'designer_grid_track_edit',
            arguments: { panel: measured.panel, action: 'resize', axis: row.axis, index: row.index,
                delta: { x: row.vector.x * step, y: row.vector.y * step } } };
        const pixels = row.value + step;
        const expected = path.endsWith('.xaml')
            ? original.replace('Height="Auto"', `Height="${pixels}"`)
            : original.replace('"Auto,*"', `"${pixels},*"`);
        assert.notEqual(expected, original);
        content(await invoke('designer_studio_edit', resize));
        assert.equal(document.getText(), expected, `${path} resizes the Auto track in logical pixels`);
        assert.ok((await invoke('designer_studio_edit', resize)).isError, `${path} rejects a stale resize`);
        assert.equal(document.getText(), expected);
        content(await invoke('designer_history', { session, expected_version: document.version, action: 'undo' }));
        assert.equal(document.getText(), original, `${path} restores the resize in one Undo`);

        const opened = vscode.window.tabGroups.all.flatMap(group => group.tabs)
            .filter(tab => tab.label === path || tab.label === `Design · ${path}`);
        await vscode.window.tabGroups.close(opened);
    }
    console.log('VS Code reused Studio Grid insert and measured resize plans in XAML and RSX, rejected stale writes, and kept one Undo per edit');
}
