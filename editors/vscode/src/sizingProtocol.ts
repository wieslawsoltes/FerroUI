import type { FrameTarget } from './protocol';

export type SizingDimension = 'width' | 'height';
export type SizingMode = 'fixed' | 'fit_content' | 'fill' | 'automatic';
export type SizingLimit = 'min' | 'max';

interface SizingSupport {
    enabled: boolean;
    disabledReason?: string;
}

export interface SizingAxis {
    axis: SizingDimension;
    mode: SizingMode;
    behavior: string;
    behaviorDescription: string;
    authored: Partial<Record<'size' | 'alignment' | SizingLimit, string>>;
    effective: { size: number | null; alignment: string; min: number; max: number | null };
    actual?: number;
    desired?: number;
    slot?: number;
    supports: Record<Exclude<SizingMode, 'automatic'> | SizingLimit, SizingSupport>;
}

export interface SizingModel {
    node: number;
    owner?: { node: number; type: string; name?: string };
    axes: SizingAxis[];
}

export type SizingEdit = { node: number; axis: SizingDimension } & (
    | ({ action: 'set_mode' } & ({ mode: 'fixed'; value: number } | { mode: 'fit_content' | 'fill' }))
    | { action: 'set_limit'; limit: SizingLimit; value: number | null }
);

export interface SizingRequest {
    type: 'sizing';
    frame: FrameTarget;
    selection: number[];
    request: number;
    operation: { kind: 'measure' } | { kind: 'commit'; edit: SizingEdit };
}

export interface SizingResponse {
    type: 'sizingResult';
    request: number;
    model?: SizingModel | null;
    committed?: boolean;
    changed?: boolean;
    error?: string;
}
