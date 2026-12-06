import type { FrameTarget } from '../src/protocol';
import type { SizingEdit, SizingRequest, SizingResponse } from '../src/sizingProtocol';
import { anchorPopover, element } from './dom';
import { sizingAxis } from './sizingFields';

interface Target { frame: FrameTarget; selection: number[] }

export class CanvasSizing {
    private readonly button = element<HTMLButtonElement>('canvas-sizing');
    private readonly menu = element('canvas-sizing-editor');
    private readonly owner = element('canvas-sizing-owner');
    private readonly message = element('canvas-sizing-message');
    private readonly axes = element('canvas-sizing-axes');
    private target?: Target;
    private request?: { id: number; kind: SizingRequest['operation']['kind'] };
    private sequence = 0;
    private focusedField?: string;

    constructor(private readonly post: (message: SizingRequest) => void) {
        anchorPopover(this.button, this.menu);
        this.menu.addEventListener('beforetoggle', (event: ToggleEvent) => {
            if (event.newState === 'open') this.send({ kind: 'measure' });
            else {
                this.request = undefined;
                this.focusedField = undefined;
                this.clearModel();
            }
        });
    }

    update(available: boolean, target?: Target): void {
        this.button.hidden = !available;
        this.button.disabled = !target;
        if (!available) {
            if (this.menu.matches(':popover-open')) this.menu.hidePopover();
            this.target = undefined;
            return;
        }
        if (this.target === target || (this.target && target && this.target.frame.session === target.frame.session
            && this.target.frame.token === target.frame.token && this.target.selection[0] === target.selection[0])) return;
        this.rememberFocus();
        this.target = target;
        this.request = undefined;
        if (!this.menu.matches(':popover-open')) return;
        if (target) this.send({ kind: 'measure' });
        else this.status('Updating layout…', true);
    }

    receive(response: SizingResponse): void {
        const request = this.request;
        if (response.request !== request?.id) return;
        this.request = undefined;
        if (response.error) {
            if (request.kind === 'measure') this.clearModel();
            this.status(response.error, false, true);
            if (request.kind === 'commit') this.restoreFocus();
            return;
        }
        if (response.committed) {
            if (response.changed) this.status('Updating layout…', true);
            else this.send({ kind: 'measure' });
            return;
        }
        const model = response.model;
        if (!model || model.node !== this.target?.selection[0]) {
            this.clearModel();
            this.status('Select an authored control with measured layout.', false);
            return;
        }
        const owner = model.owner;
        this.owner.textContent = owner?.name ?? owner?.type ?? 'Preview root';
        this.owner.title = owner?.type ?? 'Preview root';
        this.axes.replaceChildren(...model.axes.map(axis => sizingAxis(axis, model.node, edit => this.commit(edit))));
        this.status('', false);
        this.restoreFocus();
    }

    private commit(edit: SizingEdit): void {
        this.rememberFocus();
        this.send({ kind: 'commit', edit });
    }

    private rememberFocus(): void {
        const active = document.activeElement;
        if (active instanceof HTMLElement && this.axes.contains(active)) {
            this.focusedField = active.dataset.sizingFocus ?? this.focusedField;
        }
    }

    private restoreFocus(): void {
        if (this.focusedField) {
            [...this.axes.querySelectorAll<HTMLElement>('[data-sizing-focus]')]
                .find(field => field.dataset.sizingFocus === this.focusedField)?.focus({ preventScroll: true });
        }
        this.focusedField = undefined;
    }

    private clearModel(): void {
        this.axes.replaceChildren();
        this.owner.textContent = this.owner.title = '';
    }

    private send(operation: SizingRequest['operation']): void {
        const target = this.target;
        if (!target || this.request !== undefined) return;
        const request = ++this.sequence;
        this.request = { id: request, kind: operation.kind };
        this.status(operation.kind === 'measure' ? 'Measuring layout…' : 'Applying sizing…', true);
        this.post({ type: 'sizing', ...target, request, operation });
    }

    private status(text: string, busy: boolean, error = false): void {
        this.menu.setAttribute('aria-busy', String(busy));
        this.axes.inert = busy;
        this.message.textContent = text;
        this.message.hidden = !text;
        this.message.toggleAttribute('data-error', error);
    }
}
