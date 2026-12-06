import type { FrameTarget, Point } from './protocol';

export type GridTrackAxis = 'rows' | 'columns';

export interface GridTrackDefinition {
    length: string;
    editable: boolean;
}

interface GridTrackTarget {
    panel: number;
    axis: GridTrackAxis;
    index: number;
}

export interface GridTrackHandle {
    axis: GridTrackAxis;
    index: number;
    label: string;
    position: Point;
    vector: Point;
    value: number;
    disabledReason: string | null;
}

export interface GridTracksCatalog {
    panel: number | null;
    writable: boolean;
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
        | ({ kind: 'resize'; delta: Point } & GridTrackTarget);
}

export interface GridTracksResponse {
    type: 'gridTracksResult';
    request: number;
    catalog?: GridTracksCatalog;
    error?: string;
}
