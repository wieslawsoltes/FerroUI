import type { FrameTarget, Point } from './protocol';

export type GridTrackAxis = 'rows' | 'columns';

export interface GridTrackDefinition {
    length: string;
    editable: boolean;
}

export interface GridTrackAddress {
    axis: GridTrackAxis;
    index: number;
}

interface GridTrackTarget extends GridTrackAddress {
    panel: number;
}

export interface GridTrackRange {
    axis: GridTrackAxis;
    start: number;
    count: number;
}

interface GridTrackMoveTarget extends GridTrackRange {
    panel: number;
}

export interface GridTrackHandle extends GridTrackAddress {
    label: string;
    position: Point;
    vector: Point;
    value: number;
    disabledReason: string | null;
}

export interface GridTracksCatalog {
    panel: number | null;
    writable: boolean;
    batchEditable?: boolean;
    reorderEditable?: boolean;
    axes: { axis: GridTrackAxis; tracks?: GridTrackDefinition[]; error?: string }[];
    geometry?: {
        lines: { start: Point; end: Point }[];
        labels: { position: Point; text: string }[];
        handles: GridTrackHandle[];
    };
}

export interface GridTracksRequest {
    type: 'gridTracks';
    frame: FrameTarget;
    selection: number[];
    request: number;
    operation: { kind: 'measure' } | ({ kind: 'edit' } & GridTrackTarget)
        | { kind: 'editBatch'; panel: number; tracks: GridTrackAddress[] }
        | ({ kind: 'moveTracks' } & GridTrackMoveTarget)
        | ({ kind: 'reorder'; destination: number } & GridTrackMoveTarget)
        | ({ kind: 'resize'; delta: Point } & GridTrackTarget);
}

export interface GridTracksResponse {
    type: 'gridTracksResult';
    request: number;
    catalog?: GridTracksCatalog;
    error?: string;
}
