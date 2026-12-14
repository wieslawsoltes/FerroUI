import type { MarqueeRequest } from '../src/marqueeProtocol';
import type { FrameTarget, Point } from '../src/protocol';
import type { Artboard } from './artboard';
import { element } from './dom';

interface Context { frame: FrameTarget; selection: number[]; width: number; height: number }
interface Box {
    start: Point;
    end: Point;
    mode: MarqueeRequest['mode'];
    pointer?: { id: number; client: Point; rect: DOMRect };
}

export class CanvasMarquee {
    readonly toggle = element<HTMLButtonElement>('marquee-button');
    private readonly outline = element('marquee-outline');
    private readonly frameCanvas = element('frame');
    private context?: Context;
    private box?: Box;
    enabled = false;

    constructor(private readonly artboard: Artboard, private readonly panning: () => boolean,
        private readonly send: (message: MarqueeRequest) => void) {
        const board = artboard.element;
        board.addEventListener('pointerdown', event => this.startPointer(event), true);
        board.addEventListener('pointermove', event => this.movePointer(event));
        board.addEventListener('pointerup', event => this.finishPointer(event));
        board.addEventListener('pointercancel', event => { if (this.box?.pointer?.id === event.pointerId) this.cancel(); });
        board.addEventListener('lostpointercapture', event => { if (this.box?.pointer?.id === event.pointerId) this.cancel(); });
        window.addEventListener('blur', () => this.cancel());
        for (const type of ['click', 'dblclick']) board.addEventListener(type, event => {
            if (this.enabled && this.context && (event.target === this.frameCanvas || event.target === board)) {
                event.stopImmediatePropagation();
            }
        }, true);
        artboard.surface.addEventListener('keydown', event => this.keyboard(event), true);
    }

    setEnabled(enabled: boolean): void {
        this.enabled = enabled;
        this.toggle.setAttribute('aria-pressed', String(enabled));
        this.artboard.element.toggleAttribute('data-marquee', enabled);
        if (!enabled) this.cancel();
    }

    update(context?: Context): void {
        this.toggle.disabled = !context;
        const prior = this.context;
        if (!context || !prior || context.frame.session !== prior.frame.session || context.frame.token !== prior.frame.token
            || context.selection.length !== prior.selection.length || context.selection.some((id, index) => id !== prior.selection[index])) {
            this.cancel();
        }
        this.context = context;
    }

    private startPointer(event: PointerEvent): void {
        if (!this.enabled || !this.context || this.panning() || event.target !== this.frameCanvas || event.button !== 0 || !event.isPrimary) return;
        const start = this.artboard.point(event);
        if (!start) return;
        this.cancel();
        event.preventDefault();
        event.stopImmediatePropagation();
        this.artboard.surface.focus({ preventScroll: true });
        this.box = { start, end: start, mode: selectionMode(event), pointer: {
            id: event.pointerId, client: { x: event.clientX, y: event.clientY }, rect: this.artboard.element.getBoundingClientRect(),
        } };
        this.artboard.element.setPointerCapture(event.pointerId);
    }

    private movePointer(event: PointerEvent): void {
        const pointer = this.box?.pointer;
        if (pointer?.id !== event.pointerId) return;
        const now = this.artboard.element.getBoundingClientRect();
        const point = this.artboard.point(event, true);
        if (!point || pointer.rect.x !== now.x || pointer.rect.y !== now.y || pointer.rect.width !== now.width || pointer.rect.height !== now.height) {
            this.cancel();
            return;
        }
        this.box!.end = this.clamp(point);
        if (Math.hypot(event.clientX - pointer.client.x, event.clientY - pointer.client.y) >= 3) this.paint();
    }

    private finishPointer(event: PointerEvent): void {
        if (this.box?.pointer?.id !== event.pointerId) return;
        this.movePointer(event);
        if (!this.outline.hidden) this.commit();
        else this.cancel();
    }

    private keyboard(event: KeyboardEvent): void {
        if (!this.enabled || !this.context || event.target !== this.artboard.surface || this.panning()) return;
        if (event.key === 'Escape' && this.box) this.cancel();
        else if (event.key === 'Enter') {
            if (!event.repeat) {
                if (!this.box) {
                    const { width, height } = this.context;
                    this.box = { start: { x: width / 4, y: height / 4 }, end: { x: width * .75, y: height * .75 }, mode: selectionMode(event) };
                    this.paint();
                } else if (!this.box.pointer) this.commit();
            }
        } else if (this.box && !this.box.pointer && event.key.startsWith('Arrow')) {
            const step = event.shiftKey ? 10 : 1;
            const corner = event.altKey ? 'start' : 'end';
            const { x, y } = this.box[corner];
            this.box[corner] = this.clamp({
                x: x + (event.key === 'ArrowLeft' ? -step : event.key === 'ArrowRight' ? step : 0),
                y: y + (event.key === 'ArrowUp' ? -step : event.key === 'ArrowDown' ? step : 0),
            });
            this.paint();
        } else return;
        event.preventDefault();
        event.stopImmediatePropagation();
    }

    private commit(): void {
        const { box, context } = this;
        this.cancel();
        if (!box || !context || box.start.x === box.end.x || box.start.y === box.end.y) return;
        this.send({ type: 'marquee', frame: context.frame, initial: context.selection, start: box.start, end: box.end, mode: box.mode });
    }

    private cancel(): void {
        const pointer = this.box?.pointer?.id;
        this.box = undefined;
        if (pointer !== undefined && this.artboard.element.hasPointerCapture(pointer)) this.artboard.element.releasePointerCapture(pointer);
        this.outline.hidden = true;
    }

    private clamp(point: Point): Point {
        const { width, height } = this.context!;
        return { x: Math.max(0, Math.min(width, point.x)), y: Math.max(0, Math.min(height, point.y)) };
    }

    private paint(): void {
        const { start, end } = this.box!;
        const { width, height } = this.context!;
        this.outline.style.left = `${Math.min(start.x, end.x) / width * 100}%`;
        this.outline.style.top = `${Math.min(start.y, end.y) / height * 100}%`;
        this.outline.style.width = `${Math.abs(end.x - start.x) / width * 100}%`;
        this.outline.style.height = `${Math.abs(end.y - start.y) / height * 100}%`;
        this.outline.toggleAttribute('data-crossing', end.x < start.x);
        this.outline.hidden = false;
    }
}

function selectionMode(event: MouseEvent | KeyboardEvent): MarqueeRequest['mode'] {
    if (event.ctrlKey || event.metaKey) return event.shiftKey ? 'subtract' : 'toggle';
    return event.shiftKey ? 'add' : 'replace';
}
