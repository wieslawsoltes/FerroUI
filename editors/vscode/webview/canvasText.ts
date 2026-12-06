import { authoredCanvasText, type CanvasTextField, type CanvasTextRequest, type CanvasTextResponse } from '../src/canvasTextProtocol';
import type { Bounds, FrameTarget } from '../src/protocol';
import type { Artboard } from './artboard';
import { element } from './dom';

interface Target {
    frame: FrameTarget;
    node: number;
    bounds: Bounds;
    width: number;
    height: number;
}

export class CanvasText {
    private readonly button = element<HTMLButtonElement>('canvas-text-button');
    private readonly form = element<HTMLFormElement>('canvas-text-editor');
    private readonly label = element('canvas-text-label');
    private readonly input = element<HTMLTextAreaElement>('canvas-text-value');
    private readonly apply = element<HTMLButtonElement>('canvas-text-apply');
    private readonly cancel = element<HTMLButtonElement>('canvas-text-cancel');
    private readonly preview = element('preview');
    private target?: Target;
    private field?: CanvasTextField;
    private pending?: { request: number; commit: boolean };
    private next = 0;

    constructor(private readonly artboard: Artboard, private readonly panning: () => boolean,
        private readonly send: (message: CanvasTextRequest) => void, private readonly report: (error: string) => void) {
        this.button.addEventListener('click', () => this.open());
        this.cancel.addEventListener('click', () => this.close(true));
        this.form.addEventListener('submit', event => { event.preventDefault(); this.commit(); });
        this.form.addEventListener('keydown', event => {
            if (event.isComposing) return;
            if (event.key === 'Escape') {
                if (!this.pending?.commit) this.close(true);
            } else if (event.key === 'Enter' && (event.ctrlKey || event.metaKey)) {
                if (!event.repeat) this.commit();
            } else return;
            event.preventDefault();
            event.stopImmediatePropagation();
        });
        artboard.surface.addEventListener('keydown', event => {
            if (event.key !== 'F2' || event.target !== artboard.surface || !this.target || this.panning()) return;
            event.preventDefault();
            event.stopImmediatePropagation();
            if (!event.repeat && !event.isComposing) this.open();
        }, true);
        artboard.surface.addEventListener('scroll', () => this.position(), { passive: true });
        const observer = new ResizeObserver(() => this.position());
        observer.observe(this.preview);
        observer.observe(artboard.element);
        observer.observe(this.form);
    }

    update(target?: Target): void {
        const previous = this.target;
        if (!target || !previous || previous.frame.session !== target.frame.session
            || previous.frame.token !== target.frame.token || previous.node !== target.node) this.close(false);
        this.target = target;
        this.sync();
        this.position();
    }

    receive(message: CanvasTextResponse): void {
        const pending = this.pending;
        if (pending?.request !== message.request) return;
        this.pending = undefined;
        this.sync();
        if (message.error) {
            this.report(message.error);
            if (pending.commit) this.input.focus({ preventScroll: true });
        } else if (pending.commit && message.committed) {
            this.close(true);
        } else if (message.field) {
            this.field = message.field;
            this.label.textContent = message.field.property;
            this.input.value = message.field.text;
            this.form.hidden = false;
            this.position();
            this.input.focus({ preventScroll: true });
            this.input.select();
        } else if (!pending.commit) this.report('The selected control has no inline text property to edit.');
    }

    private open(): void {
        const target = this.target;
        if (!target || this.pending) return;
        if (this.field) {
            this.input.focus({ preventScroll: true });
            return;
        }
        const request = ++this.next;
        this.pending = { request, commit: false };
        this.sync();
        this.send({ type: 'canvasText', frame: target.frame, node: target.node, request, operation: { kind: 'read' } });
    }

    private commit(): void {
        const { target, field } = this;
        if (!target || !field || this.pending) return;
        const text = authoredCanvasText(field.text, this.input.value);
        if (text === field.text) {
            this.close(true);
            return;
        }
        const request = ++this.next;
        this.pending = { request, commit: true };
        this.sync();
        this.send({ type: 'canvasText', frame: target.frame, node: target.node, request,
            operation: { kind: 'commit', property: field.property, text } });
    }

    private close(restoreFocus: boolean): void {
        if (!this.form.hidden && (restoreFocus || this.form.contains(document.activeElement))) {
            this.artboard.surface.focus({ preventScroll: true });
        }
        this.form.hidden = true;
        this.pending = undefined;
        this.field = undefined;
        this.sync();
    }

    private sync(): void {
        this.button.disabled = !this.target;
        this.button.setAttribute('aria-busy', String(this.pending?.commit === false));
        const committing = this.pending?.commit === true;
        this.input.readOnly = this.apply.disabled = this.cancel.disabled = committing;
        this.form.setAttribute('aria-busy', String(committing));
    }

    private position(): void {
        if (this.form.hidden || !this.target) return;
        const { bounds, width, height } = this.target;
        const preview = this.preview.getBoundingClientRect();
        const board = this.artboard.element.getBoundingClientRect();
        const edge = 8;
        const available = Math.max(0, preview.width - 2 * edge);
        this.form.style.width = `${Math.min(available, Math.max(220, Math.min(540, bounds.width * board.width / width)))}px`;
        const left = board.x - preview.x + bounds.x * board.width / width;
        const top = board.y - preview.y + bounds.y * board.height / height;
        const offset = (preferred: number, room: number) => `${Math.max(edge, Math.min(room - edge, preferred))}px`;
        this.form.style.left = offset(left, preview.width - this.form.offsetWidth);
        this.form.style.top = offset(top, preview.height - this.form.offsetHeight);
    }
}
