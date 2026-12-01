import type { DragGesture, DropTarget, FrameTarget, FromDesigner, PlacementResult } from '../src/protocol';
import { Artboard } from './artboard';
import { element } from './dom';
import { cancelDragOnEscape, cancelDragOnPointerEnd, DragSource, finishDrop, matchDrag, matchesPointer } from './drag';
import { sameSnap, snapInput, type SnapCapture } from './snapFeedback';

export class CanvasDrag {
    private readonly label = element('drop-hint');
    private frame?: FrameTarget;
    private gesture?: DragGesture;
    private readonly source: DragSource;
    private queued?: { id: string; frame: FrameTarget; target: DropTarget; sequence: number };
    private sequence = 0;
    private requested?: string;
    private inFlight?: number;
    private timer?: ReturnType<typeof setTimeout>;
    private snapBasis?: SnapCapture;

    constructor(private readonly artboard: Artboard, canDrag: () => boolean, private readonly send: (message: FromDesigner) => void,
        private readonly captureSnap: () => SnapCapture | undefined) {
        const board = artboard.element;
        this.source = new DragSource(board, event => {
            const grab = pointerPosition(artboard, event);
            const node = artboard.hit(grab);
            if (grab && node?.canMove && this.frame && canDrag()) {
                const nodes = artboard.movableSelection(node.id);
                return { frame: this.frame, origin: nodes.length > 1
                    ? { type: 'nodes', nodes, anchor: node.id, grab } : { type: 'node', node: node.id, grab } };
            }
        }, send, gesture => this.setGesture(gesture));
        board.addEventListener('pointerdown', () => this.cancelGesture(), true);
        cancelDragOnEscape(() => this.cancelGesture());
        cancelDragOnPointerEnd(() => this.gesture, () => this.cancelGesture());
        artboard.surface.addEventListener('pointermove', event => {
            const gesture = this.gesture;
            if (!gesture || !matchesPointer(gesture, event)) return;
            if (!(event.buttons & 1)) {
                send({ type: 'endDrag', id: gesture.id, reason: 'release' });
                this.clearHint();
                return;
            }
            const point = pointerPosition(artboard, event);
            if (!canDrag() || !this.frame || !matchDrag(this.frame, gesture)) return;
            if (!this.validateSnap()) return;
            if (!point) {
                this.clearHint();
                this.feedback('Move onto the artboard to drop', 'outside');
                return;
            }
            board.classList.add('placing');
            if (this.label.hidden || this.label.dataset.state === 'outside') this.feedback('Finding drop target…', 'pending');
            const key = `${Math.round(point.x)}:${Math.round(point.y)}:${event.altKey}`;
            if (key !== this.requested) {
                this.requested = key;
                const snap = snapInput(this.snapBasis, event.altKey);
                this.queued = { id: gesture.id, frame: this.frame, target: { type: 'canvas', ...point, snap }, sequence: ++this.sequence };
                this.timer ??= setTimeout(() => this.flush(), 55);
            }
        });
        artboard.surface.addEventListener('pointerleave', event => {
            if (matchesPointer(this.gesture, event)) this.clearHint();
        });
        artboard.surface.addEventListener('pointerup', event => {
            if (this.gesture && !matchesPointer(this.gesture, event)) return;
            const point = pointerPosition(artboard, event);
            if (event.button !== 0 || !canDrag() || !point) return;
            this.source.startIfMoved(event);
            const target = { type: 'canvas', ...point, snap: snapInput(this.snapBasis, event.altKey) } as const;
            const gesture = this.gesture;
            if (gesture && this.validateSnap() && finishDrop(this.frame, gesture, target, send)) {
                this.retireGesture(gesture.id);
            }
        });
    }

    setFrame(frame?: FrameTarget): void {
        this.frame = frame;
        if (!frame) this.source.cancel();
        this.clearHint();
    }

    setGesture(gesture?: DragGesture): void {
        if (this.gesture?.id !== gesture?.id) {
            this.clearHint();
            this.snapBasis = gesture ? this.captureSnap() : undefined;
        }
        this.gesture = gesture;
    }

    retireGesture(id: string): void {
        this.source.retire(id);
        if (this.gesture?.id === id) this.setGesture(undefined);
    }

    show(result: PlacementResult): void {
        if (result.id !== this.gesture?.id || result.sequence !== this.inFlight) return;
        if (!this.validateSnap()) return;
        this.inFlight = undefined;
        if (this.queued) this.timer ??= setTimeout(() => this.flush(), 55);
        if (result.sequence !== this.sequence) return;
        const state = result.error ? 'error' : 'valid';
        this.feedback(result.error ?? result.hint?.description ?? '', state);
        this.artboard.element.classList.toggle('invalid-placement', state === 'error');
        this.artboard.showDrop(result.hint?.bounds, result.hint?.snapLines);
    }

    private validateSnap(): boolean {
        if (!this.gesture || sameSnap(this.snapBasis, this.captureSnap())) return true;
        this.cancelGesture();
        return false;
    }

    private cancelGesture(): boolean {
        const gesture = this.gesture;
        if (!gesture) return false;
        this.retireGesture(gesture.id);
        this.send({ type: 'endDrag', id: gesture.id, reason: 'cancel' });
        return true;
    }

    private flush(): void {
        this.timer = undefined;
        if (this.inFlight !== undefined || !this.queued) return;
        this.inFlight = this.queued.sequence;
        this.send({ type: 'previewDrop', ...this.queued });
        this.queued = undefined;
    }

    private clearHint(): void {
        clearTimeout(this.timer);
        this.timer = this.queued = this.requested = this.inFlight = undefined;
        this.sequence++;
        this.artboard.showDrop();
        this.artboard.element.classList.remove('placing', 'invalid-placement');
        this.label.hidden = true;
    }

    private feedback(text: string, state: 'pending' | 'outside' | 'valid' | 'error'): void {
        this.label.dataset.state = state;
        this.label.textContent = text;
        this.label.hidden = !text;
    }
}

function pointerPosition(artboard: Artboard, event: PointerEvent) {
    const point = artboard.point(event);
    return point && { x: Math.round(point.x), y: Math.round(point.y) };
}
