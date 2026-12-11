import type { LayoutComparison, LayoutReviewItem } from './layoutReviewProtocol';
import type { CanvasNode } from './protocol';

const panelTypes = ['StackPanel', 'ReversibleStackPanel', 'WrapPanel', 'FlexPanel'] as const;
const panelLabels = new Set<string>(panelTypes);
type PanelType = typeof panelTypes[number];

export interface PanelConversionChoice {
    target: PanelType;
    label: string;
    reason?: string | null;
}

export interface PanelConversionChoices {
    choices: PanelConversionChoice[];
    revision: number;
    panel: number;
}

export interface PanelConversionPlan {
    model: string;
    revision: number;
    panel: number;
    target: PanelType;
    panelLabel: string;
    changes: { property: string; before?: string | null; after?: string | null }[];
    items: LayoutReviewItem[];
    comparison?: LayoutComparison;
    patches: readonly unknown[];
}

export function isPanelConversionCandidate(node?: Pick<CanvasNode, 'label' | 'bounds' | 'selectable'>): boolean {
    if (!node?.bounds || node.selectable === false) return false;
    return panelLabels.has(node.label.slice(node.label.lastIndexOf(':') + 1));
}
