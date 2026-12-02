import type { DragGesture, DragMessage, DragPointer, DragStartGesture, DropTarget, FrameTarget } from '../src/protocol';
import { icon } from './dom';

type Send = (message: DragMessage) => void;

interface Press extends DragPointer {
    x: number;
    y: number;
    frame: FrameTarget;
    origin: DragStartGesture['origin'];
}

/** Internal pointer gestures continue across the extension's views. VS Code's
 * native workbench drag redirects HTML DragEvents to its editor-drop overlay. */
export class DragSource {
    private press?: Press;
    private active?: DragStartGesture;
    private suppressClick = false;

    constructor(root: HTMLElement, candidate: (event: PointerEvent) => Pick<DragStartGesture, 'frame' | 'origin'> | undefined,
        private readonly send: Send, private readonly started: (gesture: DragStartGesture) => void = () => {}) {
        root.addEventListener('pointerdown', event => {
            if (!event.isPrimary || event.button !== 0) return;
            this.suppressClick = false;
            this.cancel();
            const target = event.target instanceof Element ? event.target : undefined;
            if (event.pointerType === 'touch' && !target?.closest('[data-touch-drag]')) return;
            const item = candidate(event);
            if (!item) return;
            // Direct contacts arrive with implicit capture. Let the other webviews
            // receive the same pointer as it moves onto a landing surface.
            if (target?.hasPointerCapture(event.pointerId)) target.releasePointerCapture(event.pointerId);
            if (event.pointerType === 'mouse') {
                // A default mouse press can capture the pointer in the source webview.
                event.preventDefault();
                target?.closest<HTMLElement>('button, [tabindex]')?.focus({ preventScroll: true });
            }
            this.press = {
                ...item, pointerId: event.pointerId, pointerType: event.pointerType, x: event.clientX, y: event.clientY,
            };
        });
        const move = (event: PointerEvent) => {
            if (!matchesPointer(this.press, event)) return;
            if (!(event.buttons & 1)) { this.finish('release'); return; }
            this.startIfMoved(event);
        };
        window.addEventListener('pointermove', move);
        root.addEventListener('pointerleave', move);
        window.addEventListener('pointerup', event => { if (matchesPointer(this.press, event)) this.finish('release'); });
        window.addEventListener('pointercancel', event => { if (matchesPointer(this.press, event)) this.cancel(); });
        window.addEventListener('blur', () => { if (!this.active) this.clear(); });
        window.addEventListener('keydown', event => { if (event.key === 'Escape') this.cancel(); });
        root.addEventListener('click', event => {
            const grip = event.target instanceof Element && event.target.closest('.drag-grip');
            if (event.detail && (this.suppressClick || grip)) {
                this.suppressClick = false;
                event.preventDefault();
                event.stopImmediatePropagation();
            }
        }, true);
    }

    // An in-view drop can receive a final position before the next move sample.
    startIfMoved(event: PointerEvent): void {
        const press = this.press;
        if (!press || !matchesPointer(press, event) || this.active || Math.hypot(event.clientX - press.x, event.clientY - press.y) < 5) return;
        const { frame, origin, pointerId, pointerType } = press;
        const gesture = { id: crypto.randomUUID(), frame, origin, pointerId, pointerType };
        this.active = gesture;
        this.suppressClick = true;
        document.body.classList.add('drag-source');
        this.send({ type: 'beginDrag', gesture });
        this.started(gesture);
    }

    cancel(): void { this.finish('cancel'); }

    retire(id: string): void {
        if (this.active?.id === id) this.clear();
    }

    clear(): void {
        this.press = this.active = undefined;
        document.body.classList.remove('drag-source');
    }

    private finish(reason: 'release' | 'cancel'): void {
        if (this.active) this.send({ type: 'endDrag', id: this.active.id, reason });
        this.clear();
    }
}

export function dragGrip(): HTMLElement {
    const grip = icon('gripper');
    grip.classList.add('drag-grip');
    grip.setAttribute('data-touch-drag', '');
    return grip;
}

export function matchesPointer(owner: DragPointer | undefined, event: PointerEvent): boolean {
    return owner?.pointerId === event.pointerId && owner.pointerType === event.pointerType;
}

export function matchDrag(frame: FrameTarget | undefined, gesture: DragGesture | undefined): gesture is DragGesture {
    return Boolean(frame && gesture && frame.session === gesture.frame.session && frame.token === gesture.frame.token);
}

export function cancelDragOnEscape(cancel: () => boolean): void {
    window.addEventListener('keydown', event => {
        if (event.key === 'Escape' && cancel()) {
            event.preventDefault();
            event.stopPropagation();
        }
    }, true);
}

export function cancelDragOnPointerEnd(current: () => DragGesture | undefined, cancel: () => void): void {
    const end = (event: PointerEvent) => { if (matchesPointer(current(), event)) cancel(); };
    // A landing handler consumes a valid drop before the release bubbles here.
    window.addEventListener('pointerup', end);
    window.addEventListener('pointercancel', end);
}

export function finishDrop(frame: FrameTarget | undefined, gesture: DragGesture | undefined, target: DropTarget, send: Send): boolean {
    if (!frame || !matchDrag(frame, gesture)) return false;
    send({ type: 'drop', id: gesture.id, frame, target });
    return true;
}
