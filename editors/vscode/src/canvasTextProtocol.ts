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

export function authoredCanvasText(original: string, input: string): string {
    // Textareas normalize CRLF and CR to LF. Preserve the authored value on an
    // unchanged edit, and its newline convention when the original has one.
    if (original.replace(/\r\n?/g, '\n') === input) return original;
    const endings = new Set(original.match(/\r\n|\r|\n/g) ?? []);
    const ending = endings.size === 1 ? endings.values().next().value : undefined;
    return ending && ending !== '\n' ? input.replaceAll('\n', ending) : input;
}
