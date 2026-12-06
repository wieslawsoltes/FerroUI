import type { FrameTarget } from './protocol';

export interface CanvasTextField {
    property: string;
    text: string;
}

export type CanvasTextOperation =
    | { kind: 'read' }
    | ({ kind: 'commit' } & CanvasTextField);

export interface CanvasTextRequest {
    type: 'canvasText';
    frame: FrameTarget;
    node: number;
    request: number;
    operation: CanvasTextOperation;
}

export interface CanvasTextResponse {
    type: 'canvasTextResult';
    request: number;
    field?: CanvasTextField;
    committed?: boolean;
    error?: string;
}
