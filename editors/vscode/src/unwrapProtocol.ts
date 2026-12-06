import type { Bounds } from './protocol';

export interface UnwrapImage { png: string; width: number; height: number }
export interface UnwrapPlan {
    model: string;
    revision: number;
    layout: { wrapper: number; parent: number; container: number; children: number[] };
    wrapperLabel: string;
    parentLabel: string;
    removedProperties: { name: string; value: string }[];
    items: { node: number; label: string; before: Bounds; after: Bounds }[];
    comparison?: { before: UnwrapImage; after: UnwrapImage };
}

export interface UnwrapReview {
    type: 'unwrapReview';
    request: number;
    token: number;
    plan: Pick<UnwrapPlan, 'layout' | 'wrapperLabel' | 'parentLabel' | 'removedProperties' | 'items' | 'comparison'>;
}

export interface UnwrapReviewResult {
    type: 'unwrapReviewResult';
    request: number;
    apply: boolean;
}
