import type { GridCellModel, GridCellRange } from '../src/gridCellsProtocol';
import type { Point } from '../src/protocol';

export type CellHandle = 'start' | 'move' | 'end';
type GridGeometry = GridCellModel['geometry'];

export function cellCorners(cell: GridCellRange, geometry: GridGeometry): [Point, Point, Point, Point] {
    const { rows, columns, origin, columnUnit, rowUnit, rowGap, columnGap } = geometry;
    const project = (x: number, y: number) => ({
        x: origin.x + columnUnit.x * x + rowUnit.x * y,
        y: origin.y + columnUnit.y * x + rowUnit.y * y,
    });
    const left = columns[cell.column];
    const right = trackEnd(columns, cell.column + cell.columnSpan, columnGap);
    const top = rows[cell.row];
    const bottom = trackEnd(rows, cell.row + cell.rowSpan, rowGap);
    return [project(left, top), project(right, top), project(right, bottom), project(left, bottom)];
}

export function dragCell(model: GridCellModel, handle: CellHandle, delta: Point): GridCellRange {
    const { cell, geometry: { rows, columns, columnUnit, rowUnit, rowGap, columnGap } } = model;
    const determinant = columnUnit.x * rowUnit.y - columnUnit.y * rowUnit.x;
    if (!determinant) return cell;
    const dx = (delta.x * rowUnit.y - delta.y * rowUnit.x) / determinant;
    const dy = (columnUnit.x * delta.y - columnUnit.y * delta.x) / determinant;
    const [row, rowSpan] = dragAxis(rows, rowGap, cell.row, cell.rowSpan, handle, dy);
    const [column, columnSpan] = dragAxis(columns, columnGap, cell.column, cell.columnSpan, handle, dx);
    return { row, column, rowSpan, columnSpan };
}

export function stepCell(model: GridCellModel, handle: CellHandle, dx: number, dy: number): GridCellRange {
    const { cell, geometry } = model;
    const step = (index: number, span: number, direction: number, tracks: number) => {
        const [minimum, maximum] = axisLimits(handle, index, span, tracks);
        const edge = handle === 'end' ? index + span : index;
        const next = Math.max(minimum, Math.min(maximum, edge + direction));
        return placeEdge(handle, index, span, next);
    };
    const [row, rowSpan] = step(cell.row, cell.rowSpan, dy, geometry.rows.length - 1);
    const [column, columnSpan] = step(cell.column, cell.columnSpan, dx, geometry.columns.length - 1);
    return { row, column, rowSpan, columnSpan };
}

function trackEnd(lines: number[], edge: number, gap: number): number {
    return Math.max(lines[edge - 1], lines[edge] - (edge < lines.length - 1 ? gap : 0));
}

function axisLimits(handle: CellHandle, index: number, span: number, tracks: number): [number, number] {
    if (handle === 'end') return [index + 1, tracks];
    return [0, handle === 'move' ? tracks - span : index + span - 1];
}

function placeEdge(handle: CellHandle, index: number, span: number, next: number): [number, number] {
    if (handle === 'end') return [index, next - index];
    return [next, handle === 'move' ? span : index + span - next];
}

function dragAxis(lines: number[], gap: number, index: number, span: number, handle: CellHandle, delta: number): [number, number] {
    const position = (edge: number) => handle === 'end' ? trackEnd(lines, edge, gap) : lines[edge];
    const [minimum, maximum] = axisLimits(handle, index, span, lines.length - 1);
    let nearest = handle === 'end' ? index + span : index;
    const target = position(nearest) + delta;
    for (let edge = minimum; edge <= maximum; edge++) {
        if (Math.abs(position(edge) - target) < Math.abs(position(nearest) - target)) nearest = edge;
    }
    return placeEdge(handle, index, span, nearest);
}
