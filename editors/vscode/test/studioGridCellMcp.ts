import { strict as assert } from 'node:assert';
import * as vscode from 'vscode';
import type { GridCellModel, GridCellRange } from '../src/gridCellsProtocol';
import type { CanvasState, OutlineNode } from '../src/protocol';
import { cellCorners, dragCell, stepCell } from '../webview/gridCellGeometry';
import type { McpFixture } from './mcpFixture';

export async function verifyGridCellMcp({ invoke, content }: McpFixture): Promise<void> {
    verifyCellGeometry();
    for (const path of ['GridWorkbench.xaml', 'grid_workbench.rs']) {
        const document = await vscode.workspace.openTextDocument(vscode.Uri.joinPath(vscode.workspace.workspaceFolders![0].uri, path));
        const original = document.getText();
        const initialVersion = document.version;
        const { session } = content<{ session: number }>(await invoke('designer_open', { path }));
        const read = async () => {
            const { revision, nodes } = content<{ revision: number; nodes: OutlineNode[] }>(await invoke('designer_outline', { session }));
            const child = nodes.find(node => node.name === 'Cell');
            assert.ok(child, `${path} exposes the Grid child`);
            const model = content<GridCellModel | null>(await invoke('designer_studio_query', {
                session, tool: 'designer_grid_cell', arguments: { node: child.id },
            }));
            assert.ok(model?.writable, model?.disabledReason ?? `${path} exposes an editable Grid cell`);
            assert.equal(model.panel, nodes.find(node => node.name === 'CustomerGrid')?.id);
            assert.equal(model.node, child.id);
            return { revision, model };
        };
        const edit = ({ revision, model }: Awaited<ReturnType<typeof read>>, range: GridCellRange) =>
            invoke('designer_studio_edit', { session, expected_revision: revision, tool: 'designer_grid_cell_edit',
                selection: [model.node], arguments: { panel: model.panel, node: model.node, ...range } });
        const base = await read();
        assert.deepEqual(base.model.cell, { row: 1, column: 1, rowSpan: 1, columnSpan: 1 });
        const { rows, columns, occupied } = base.model.geometry;
        assert.equal(rows.length, 3);
        assert.equal(columns.length, 3);
        assert.equal(occupied.length, 4);
        assert.ok(occupied.every(({ x, y }) => Number.isFinite(x) && Number.isFinite(y)));
        content(await invoke('designer_select', { session, expected_revision: base.revision, selection: [base.model.node] }));
        content(await invoke('designer_canvas', { session, mode: 'select', grid_tracks: true }));
        const canvas = content<CanvasState>(await invoke('designer_canvas', { session, grid_cells: true }));
        assert.ok(canvas.gridCells && !canvas.gridTracks, `${path} switches from track editing to cell editing`);

        const outOfBounds = { ...base.model.cell, rowSpan: 2 };
        assert.ok((await edit(base, outOfBounds)).isError, `${path} rejects a range outside the Grid`);
        assert.equal(document.version, initialVersion);
        assert.equal(document.getText(), original);
        assert.equal((await read()).revision, base.revision, `${path} keeps the frame for a rejected cell range`);

        const frame = await read();
        const range = { row: 0, column: 0, rowSpan: 2, columnSpan: 2 };
        content(await edit(frame, range));
        const authored = document.getText();
        const expected = path.endsWith('.xaml')
            ? original.replace('Grid.Row="1" Grid.Column="1" />', 'Grid.Row="0" Grid.Column="0"  Grid.RowSpan="2" Grid.ColumnSpan="2"/>')
            : original.replace('TextBlock {', 'TextBlock { Grid.row_span: 2, Grid.column_span: 2,')
                .replace('Grid.row: 1, Grid.column: 1', 'Grid.row: 0, Grid.column: 0');
        assert.equal(authored, expected, `${path} writes all four cell properties and preserves the surrounding source`);
        assert.ok((await edit(frame, frame.model.cell)).isError, `${path} rejects a stale frame`);

        const updated = await read();
        assert.deepEqual(updated.model.cell, range);
        const changedVersion = document.version;
        content(await edit(updated, range));
        assert.equal(document.version, changedVersion, `${path} leaves an already authored range alone`);
        assert.equal(document.getText(), authored);
        content(await invoke('designer_history', { session, expected_version: changedVersion, action: 'undo' }));
        assert.equal(document.getText(), original, `${path} restores the entire range in one Undo`);

        const tabs = vscode.window.tabGroups.all.flatMap(group => group.tabs)
            .filter(tab => tab.label === path || tab.label === `Design · ${path}`);
        await vscode.window.tabGroups.close(tabs);
    }
    console.log('VS Code MCP measured and edited Grid cell ranges in XAML and RSX, rejected invalid and stale ranges, and preserved one-step Undo');
}

function verifyCellGeometry(): void {
    const model: GridCellModel = {
        panel: 1, node: 2, writable: true, cell: { row: 0, column: 0, rowSpan: 1, columnSpan: 1 },
        geometry: {
            rows: [0, 36, 80], columns: [0, 28, 58, 98], rowGap: 6, columnGap: 3,
            origin: { x: 120, y: 12 }, columnUnit: { x: 0, y: 2 }, rowUnit: { x: -1, y: 0 },
            occupied: [{ x: 120, y: 12 }, { x: 120, y: 62 }, { x: 90, y: 62 }, { x: 90, y: 12 }],
        },
    };
    assert.deepEqual(cellCorners(model.cell, model.geometry), model.geometry.occupied, 'Projected cells exclude trailing gutters.');
    assert.deepEqual(dragCell(model, 'move', { x: -36, y: 56 }), { row: 1, column: 1, rowSpan: 1, columnSpan: 1 });
    assert.deepEqual(dragCell(model, 'end', { x: -50, y: 60 }), { row: 0, column: 0, rowSpan: 2, columnSpan: 2 });
    assert.deepEqual(stepCell(model, 'end', 2, 1), { row: 0, column: 0, rowSpan: 2, columnSpan: 3 });
    assert.deepEqual(stepCell(model, 'start', 1, 1), model.cell, 'Keyboard resizing keeps one occupied cell.');
}
