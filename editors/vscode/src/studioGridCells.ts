import type { GridCellModel, GridCellRange, GridCellRequest, GridCellResponse } from './gridCellsProtocol';
import { editText, type StudioContext } from './studioContext';

export async function gridCellAction(context: StudioContext, node: number, operation: GridCellRequest['operation']):
    Promise<Pick<GridCellResponse, 'model' | 'committed'>> {
    const model = await context.read<GridCellModel | null>('designer_grid_cell', { node });
    if (operation.kind === 'measure') return { model };
    if (!model || model.node !== operation.node || model.panel !== operation.panel) {
        throw new Error('Choose a child of the current Grid to change its cell range.');
    }
    if (!model.writable) throw new Error(model.disabledReason ?? 'The selected Grid cell range has no editable source mapping.');
    const cell = operation.kind === 'edit' ? await chooseGridCell(model) : operation.cell;
    if (!cell) return {};
    context.ensure();
    if (!validCellRange(cell, model)) throw new Error(cellRangeError(model));
    const { row, column, rowSpan, columnSpan } = cell;
    if (row !== model.cell.row || column !== model.cell.column || rowSpan !== model.cell.rowSpan || columnSpan !== model.cell.columnSpan) {
        await context.edit('designer_grid_cell_edit', { panel: model.panel, node: model.node, row, column, rowSpan, columnSpan });
    }
    return { committed: true };
}

async function chooseGridCell(model: GridCellModel): Promise<GridCellRange | undefined> {
    const { row, column, rowSpan, columnSpan } = model.cell;
    const input = await editText('Enter zero-based row and column, then row span and column span',
        [row, column, rowSpan, columnSpan].join(', '), value => {
            const cell = parseCellRange(value);
            return cell && validCellRange(cell, model) ? undefined : cellRangeError(model);
        }, 'Edit Grid Cell Range');
    return input === undefined ? undefined : parseCellRange(input);
}

function parseCellRange(input: string): GridCellRange | undefined {
    const fields = input.trim().split(/\s*,\s*/);
    if (fields.length !== 4 || fields.some(field => !/^\d+$/.test(field))) return;
    const [row, column, rowSpan, columnSpan] = fields.map(Number);
    return { row, column, rowSpan, columnSpan };
}

function validCellRange({ row, column, rowSpan, columnSpan }: GridCellRange, model: GridCellModel): boolean {
    return [row, column, rowSpan, columnSpan].every(Number.isSafeInteger)
        && row >= 0 && column >= 0 && rowSpan >= 1 && columnSpan >= 1
        && row + rowSpan < model.geometry.rows.length && column + columnSpan < model.geometry.columns.length;
}

function cellRangeError({ geometry }: GridCellModel): string {
    const rows = geometry.rows.length - 1;
    const columns = geometry.columns.length - 1;
    return `Enter four whole numbers with positive spans that fit within ${rows} rows and ${columns} columns.`;
}
