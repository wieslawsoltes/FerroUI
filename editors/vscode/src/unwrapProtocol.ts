import type { LayoutComparison, LayoutReviewItem } from './layoutReviewProtocol';

export interface UnwrapPlan {
    model: string;
    revision: number;
    layout: { wrapper: number; parent: number; container: number; children: number[] };
    wrapperLabel: string;
    parentLabel: string;
    removedProperties: { name: string; value: string }[];
    items: LayoutReviewItem[];
    comparison?: LayoutComparison;
}
