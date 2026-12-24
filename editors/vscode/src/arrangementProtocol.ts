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
export type ArrangementLayout = 'canvas' | 'stack';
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
    layout?: ArrangementLayout;
    operation?: ArrangementOperation;
    gap?: number;
    gaps?: number[];
    spacing?: number;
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

type ArrangementNode = Pick<CanvasNode, 'id' | 'arrangementParent' | 'arrangementLayout' | 'canMove' | 'selectable' | 'bounds'>;

export function arrangementTarget(nodes: readonly ArrangementNode[], selection: readonly number[], stackAvailable = false):
    { parent: number; layout: ArrangementLayout } | undefined {
    if (selection.length < 2 || selection.length > 128) return;
    const selected = new Set(selection);
    if (selected.size !== selection.length) return;
    let target: { parent: number; layout: ArrangementLayout } | undefined;
    for (const node of nodes) {
        if (!selected.has(node.id)) continue;
        const { arrangementParent: parent, arrangementLayout: layout = 'canvas', bounds } = node;
        if (parent === undefined || (layout === 'stack' && !stackAvailable) || !node.canMove || node.selectable === false
            || !bounds || bounds.width <= 0 || bounds.height <= 0
            || (target && (parent !== target.parent || layout !== target.layout))) return;
        target ??= { parent, layout };
        selected.delete(node.id);
        if (!selected.size) return target;
    }
}
