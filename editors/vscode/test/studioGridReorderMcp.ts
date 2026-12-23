import { strict as assert } from 'node:assert';
import * as vscode from 'vscode';
import type { GridCellModel } from '../src/gridCellsProtocol';
import type { GridTrackHandle, GridTracksCatalog } from '../src/gridTracksProtocol';
import type { OutlineNode } from '../src/protocol';
import { trackMoveGesture } from '../webview/gridTrackMove';
import type { McpFixture } from './mcpFixture';

export async function verifyGridReorderMcp({ invoke, content }: McpFixture): Promise<void> {
    verifyTrackMoveGeometry();
    for (const path of ['GridWorkbench.xaml', 'grid_workbench.rs']) {
        const document = await vscode.workspace.openTextDocument(vscode.Uri.joinPath(vscode.workspace.workspaceFolders![0].uri, path));
        const original = document.getText();
        const originalVersion = document.version;
        const { session } = content<{ session: number }>(await invoke('designer_open', { path }));
        const read = async () => {
            const { revision, nodes } = content<{ revision: number; nodes: OutlineNode[] }>(await invoke('designer_outline', { session }));
            const grid = nodes.find(node => node.name === 'CustomerGrid');
            const child = nodes.find(node => node.name === 'Cell');
            assert.ok(grid && child, `${path} exposes the Grid and its child`);
            const catalog = content<GridTracksCatalog>(await invoke('designer_studio_query', {
                session, tool: 'designer_grid_tracks', arguments: { node: grid.id },
            }));
            assert.ok(catalog.writable && catalog.reorderEditable, `${path} exposes track reordering`);
            assert.equal(catalog.panel, grid.id);
            const placement = content<GridCellModel>(await invoke('designer_studio_query', {
                session, tool: 'designer_grid_cell', arguments: { node: child.id },
            }));
            return { revision, panel: grid.id, row: placement.cell.row,
                lengths: catalog.axes.find(axis => axis.axis === 'rows')?.tracks?.map(track => track.length) };
        };
        const reorder = ({ revision, panel }: Awaited<ReturnType<typeof read>>, destination: number) =>
            invoke('designer_studio_edit', { session, expected_revision: revision, tool: 'designer_grid_track_edit',
                arguments: { action: 'reorder', panel, axis: 'rows', start: 0, count: 1, destination } });

        const base = await read();
        assert.deepEqual(base.lengths, ['Auto', '*']);
        assert.equal(base.row, 1);
        content(await reorder(base, 0));
        assert.ok((await reorder(await read(), 2)).isError, `${path} rejects an invalid final index`);
        assert.equal(document.version, originalVersion);
        assert.equal(document.getText(), original);
        assert.equal((await read()).revision, base.revision, `${path} keeps the frame for unchanged and rejected moves`);

        const frame = await read();
        content(await reorder(frame, 1));
        const expected = path.endsWith('.xaml')
            ? original.replace(/([ \t]*<RowDefinition Height="Auto" MinHeight="10" \/>)(\r?\n)([ \t]*<RowDefinition Height="\*" \/>)/, '$3$2$1')
                .replace('Grid.Row="1"', 'Grid.Row="0"')
            : original.replace('row_definitions: "Auto,*"', 'row_definitions: "*,Auto"').replace('Grid.row: 1', 'Grid.row: 0');
        assert.equal(document.getText(), expected, `${path} reorders definitions and preserves the child’s cell`);
        assert.ok((await reorder(frame, 1)).isError, `${path} rejects an old frame`);
        assert.equal(document.getText(), expected);

        const updated = await read();
        assert.deepEqual(updated.lengths, ['*', 'Auto']);
        assert.equal(updated.row, 0);
        content(await invoke('designer_history', { session, expected_version: document.version, action: 'undo' }));
        assert.equal(document.getText(), original, `${path} restores the definitions and child placement in one Undo`);

        const tabs = vscode.window.tabGroups.all.flatMap(group => group.tabs)
            .filter(tab => tab.label === path || tab.label === `Design · ${path}`);
        await vscode.window.tabGroups.close(tabs);
    }
    console.log('VS Code MCP reordered Grid tracks and remapped child placement in XAML and RSX with exact Undo');
}

function verifyTrackMoveGeometry(): void {
    const point = (row: number, column: number) => ({ x: 97 + row * .5 + column * 2, y: 30 + row * 1.25 - column * .5 });
    const rows: GridTrackHandle[] = [40, 110, 180].map((end, index) => ({
        axis: 'rows', index, label: `Row ${index + 1}`, position: point(end, 12), vector: { x: .5, y: 1.25 },
        value: index ? 60 : 40, disabledReason: null,
    }));
    const catalog: GridTracksCatalog = {
        panel: 3, writable: true,
        axes: [{ axis: 'rows', tracks: rows.map(() => ({ length: '*', editable: true })) }],
        geometry: {
            lines: [40, 110, 180].map(row => ({ start: point(row, 0), end: point(row, 140) })),
            labels: [],
            handles: [...rows, { axis: 'columns', index: 0, label: 'Column 1',
                position: point(24, 140), vector: { x: 2, y: -.5 }, value: 140, disabledReason: null }],
        },
    };
    const gesture = trackMoveGesture(catalog, rows[0], { axis: 'rows', start: 0, count: 1 });
    assert.ok(gesture);
    assert.equal(gesture({ x: 0, y: 0 })?.destination, 0);
    const middle = gesture({ x: 36.5 + 40, y: 91.25 - 10 });
    assert.equal(middle?.destination, 1, 'Shear and cross-axis travel keep the measured drop slot.');
    assert.ok(Math.abs(middle.guide.start.x - point(120, 0).x) < .001);
    assert.equal(gesture({ x: 70, y: 175 })?.destination, 2);
    assert.equal(gesture({ x: 70 - 40, y: 175 + 10 }), undefined, 'Dropping beyond the lateral edge preserves the Grid.');
}
