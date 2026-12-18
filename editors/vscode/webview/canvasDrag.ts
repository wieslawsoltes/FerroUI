import type { DragGesture, FrameTarget, FromDesigner, PlacementResult } from '../src/protocol';
import { Artboard } from './artboard';
import { cancelDragOnEscape, cancelDragOnPointerEnd, DragSource, finishDrop, matchDrag, matchesPointer } from './drag';
import { DropFeedback } from './dropFeedback';
import { DropPreview } from './dropPreview';
import { sameSnap, snapInput, type SnapCapture } from './snapFeedback';

export class CanvasDrag {
    private readonly label = new DropFeedback('drop-hint');
    private readonly preview: DropPreview;
    private frame?: FrameTarget;
    private gesture?: DragGesture;
    private readonly source: DragSource;
    private snapBasis?: SnapCapture;

    constructor(private readonly artboard: Artboard, canDrag: () => boolean, private readonly send: (message: FromDesigner) => void,
        private readonly captureSnap: () => SnapCapture | undefined) {
        this.preview = new DropPreview(send);
        const board = artboard.element;
        this.source = new DragSource(board, event => {
            const grab = pointerPosition(artboard, event);
            const node = artboard.hit(grab);
            if (grab && node?.canMove && this.frame && canDrag()) {
                return { frame: this.frame, origin: { type: 'node', node: node.id, grab } };
            }
        }, send, gesture => this.setGesture(gesture));
        board.addEventListener('pointerdown', event => { if (event.isPrimary) this.cancelGesture(); }, true);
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
                if (!this.label.element.hidden && this.label.element.dataset.state === 'outside') return;
                this.clearHint();
                this.label.show('Move onto the artboard to drop', 'outside');
                return;
            }
            board.classList.add('placing');
            if (this.label.element.hidden || this.label.element.dataset.state === 'outside') this.label.show('Finding drop target…', 'pending');
            const key = `${Math.round(point.x)}:${Math.round(point.y)}:${event.altKey}`;
            const snap = snapInput(this.snapBasis, event.altKey);
            this.preview.request(gesture.id, this.frame, { type: 'canvas', ...point, snap }, key);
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
        if (result.id !== this.gesture?.id || !this.validateSnap() || !this.preview.accept(result)) return;
        const state = result.error ? 'error' : 'valid';
        this.label.show(result.error ?? result.hint?.description ?? '', state, result.hint?.landing);
        this.artboard.element.classList.toggle('invalid-placement', state === 'error');
        this.artboard.showDrop(result.hint?.bounds, result.hint?.snapLines, result.hint?.landing);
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

    private clearHint(): void {
        this.preview.clear();
        this.artboard.showDrop();
        this.artboard.element.classList.remove('placing', 'invalid-placement');
        this.label.clear();
    }
}

function pointerPosition(artboard: Artboard, event: PointerEvent) {
    const point = artboard.point(event);
    return point && { x: Math.round(point.x), y: Math.round(point.y) };
}
