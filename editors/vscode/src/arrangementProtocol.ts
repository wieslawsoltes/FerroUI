import type { Bounds, CanvasNode, FrameTarget } from './protocol';

export const arrangementOperations = {
    gap: 'Equal gaps',
    align_left: 'Align left edges',
    align_horizontal_center: 'Align horizontal centers',
    align_right: 'Align right edges',
    align_top: 'Align top edges',
    align_vertical_center: 'Align vertical centers',
    align_bottom: 'Align bottom edges',
    distribute_horizontal: 'Distribute horizontally',
    distribute_vertical: 'Distribute vertically',
    match_width: 'Match width',
    match_height: 'Match height',
    match_size: 'Match size',
} as const;

export type ArrangementOperation = keyof typeof arrangementOperations;
export interface ArrangementParameters { operation?: ArrangementOperation; gap?: number }

export function arrangementMinimumSelection(operation: ArrangementOperation): number {
    return operation.startsWith('distribute_') ? 3 : 2;
}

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
    axis: 'horizontal' | 'vertical' | 'both';
    operation?: ArrangementOperation;
    gap?: number;
    gaps?: number[];
    items: ArrangementItem[];
}

export interface ArrangementRequest {
    type: 'arrangement';
    frame: FrameTarget;
    selection: number[];
    request: number;
    operation: ArrangementParameters & ({ kind: 'measure' } | { kind: 'commit'; model: string });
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
