import type { FrameTarget } from './protocol';
import type { LayoutComparison, LayoutReviewItem } from './layoutReviewProtocol';

export interface FlowLayoutField {
    node: number;
    key: string;
    label: string;
    group: 'flow' | 'main' | 'cross' | 'child';
    value: string;
    authored?: string;
    choices?: { value: string; label: string }[];
    minimum?: number;
    kind: 'choice' | 'number' | 'toggle';
    allowAuto?: boolean;
    enabled: boolean;
    disabledReason?: string;
}

export interface FlowLayoutModel {
    panel: number;
    type: string;
    name?: string;
    child?: number;
    mainAxis?: 'horizontal' | 'vertical';
    fields: FlowLayoutField[];
}

export interface FlowLayoutEdit {
    node: number;
    field_node: number;
    key: string;
    value: string;
}

export interface FlowLayoutReviewPlan {
    model: string;
    revision: number;
    panel: number;
    panelLabel: string;
    field: { node: number; key: string; label: string; before: string; after: string };
    items: LayoutReviewItem[];
    comparison?: LayoutComparison;
    patches: readonly unknown[];
}

export function flowFieldNeedsReview(key: string): boolean {
    return key === 'Orientation' || key === 'Direction';
}

export interface FlowLayoutRequest {
    type: 'flowLayout';
    frame: FrameTarget;
    selection: number[];
    request: number;
    operation: { kind: 'measure' } | { kind: 'commit'; edit: FlowLayoutEdit };
}

export interface FlowLayoutResponse {
    type: 'flowLayoutResult';
    request: number;
    frame: FrameTarget;
    reviewedNode?: number;
    model?: FlowLayoutModel | null;
    committed?: boolean;
    changed?: boolean;
    error?: string;
}
