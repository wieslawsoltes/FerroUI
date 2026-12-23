import type { LayoutComparison, LayoutReviewItem } from './layoutReviewProtocol';

export type UnwrapPolicy = 'adopt_parent' | 'keep_canvas_positions';

export interface UnwrapPolicyCatalog {
    choices: { policy: UnwrapPolicy; label: string; reason?: string | null }[];
    revision: number;
    panel: number;
}

export interface UnwrapPlan {
    model: string;
    revision: number;
    layout: { wrapper: number; parent: number; container: number; children: number[] };
    wrapperLabel: string;
    parentLabel: string;
    removedProperties: { name: string; value: string }[];
    policy?: UnwrapPolicy;
    anchors?: { node: number; label: string; property: string; value: string | null }[];
    items: LayoutReviewItem[];
    comparison?: LayoutComparison;
}
