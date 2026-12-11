import type { FrameTarget, Point } from './protocol';

export interface GridCellRange {
    row: number;
    column: number;
    rowSpan: number;
    columnSpan: number;
}

interface GridCellTarget {
    panel: number;
    node: number;
}

export interface GridCellModel extends GridCellTarget {
    writable: boolean;
    disabledReason?: string | null;
    cell: GridCellRange;
    geometry: {
        rows: number[];
        columns: number[];
        rowGap: number;
        columnGap: number;
        origin: Point;
        columnUnit: Point;
        rowUnit: Point;
        occupied: [Point, Point, Point, Point];
    };
}

export interface GridCellRequest {
    type: 'gridCell';
    frame: FrameTarget;
    selection: number[];
    request: number;
    operation: { kind: 'measure' } | ({ kind: 'edit' } & GridCellTarget)
        | ({ kind: 'commit'; cell: GridCellRange } & GridCellTarget);
}

export interface GridCellResponse {
    type: 'gridCellResult';
    request: number;
    model?: GridCellModel | null;
    committed?: boolean;
    error?: string;
}
