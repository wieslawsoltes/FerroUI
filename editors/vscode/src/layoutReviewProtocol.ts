import type { Bounds } from './protocol';

export interface LayoutReviewImage { png: string; width: number; height: number }
export interface LayoutComparison { before: LayoutReviewImage; after: LayoutReviewImage }
export interface LayoutReviewItem { node: number; label: string; before: Bounds; after: Bounds }

export interface LayoutReviewPresentation {
    title: string;
    summary: string;
    applyLabel: string;
    returnFocus?: 'canvas-flow-layout';
    details?: { title: string; items: string[] };
    items: LayoutReviewItem[];
    comparison?: LayoutComparison;
}

export interface LayoutReview {
    type: 'layoutReview';
    request: number;
    token: number;
    selection: number;
    dark: boolean;
    presentation: LayoutReviewPresentation;
}

export interface LayoutReviewResult {
    type: 'layoutReviewResult';
    request: number;
    apply: boolean;
}

export interface LayoutReviewDismiss {
    type: 'layoutReviewDismiss';
    request: number;
}
