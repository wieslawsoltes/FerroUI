import type { FrameTarget } from './protocol';

export const selectionDirections = ['parent', 'children', 'previous', 'next', 'peers'] as const;
export type SelectionDirection = typeof selectionDirections[number];

export interface SelectionNavigationRequest {
    type: 'navigateSelection';
    frame: FrameTarget;
    selection: number[];
    direction: SelectionDirection;
}
