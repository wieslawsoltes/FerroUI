import type { Bounds, CanvasNode, FrameTarget } from './protocol';

export interface ArrangementItem {
    node: number;
    type: string;
    name?: string;
    before: Bounds;
    after: Bounds;
}

export interface ArrangementModel {
    model: string;
    edit_count: number;
    parent: number;
    axis: 'horizontal' | 'vertical';
    gap: number;
    gaps: number[];
    items: ArrangementItem[];
}

export interface ArrangementRequest {
    type: 'arrangement';
    frame: FrameTarget;
    selection: number[];
    request: number;
    operation: { kind: 'measure'; gap?: number } | { kind: 'commit'; gap: number; model: string };
}

export interface ArrangementResponse {
    type: 'arrangementResult';
    request: number;
    model?: ArrangementModel | null;
    committed?: boolean;
    changed?: boolean;
    error?: string;
}

type ArrangementNode = Pick<CanvasNode, 'id' | 'arrangementParent' | 'canMove' | 'selectable' | 'bounds'>;

export function arrangementParent(nodes: readonly ArrangementNode[], selection: readonly number[]): number | undefined {
    if (selection.length < 2 || selection.length > 128) return;
    const selected = new Set(selection);
    if (selected.size !== selection.length) return;
    let parent: number | undefined;
    for (const node of nodes) {
        if (!selected.has(node.id)) continue;
        if (node.arrangementParent === undefined || !node.canMove || node.selectable === false
            || !node.bounds || node.bounds.width <= 0 || node.bounds.height <= 0
            || (parent !== undefined && node.arrangementParent !== parent)) return;
        parent = node.arrangementParent;
        selected.delete(node.id);
        if (!selected.size) return parent;
    }
}
