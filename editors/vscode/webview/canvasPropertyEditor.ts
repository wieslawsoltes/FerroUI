import type { FrameTarget } from '../src/protocol';
import { anchorPopover, element } from './dom';

export interface CanvasPropertyTarget { frame: FrameTarget; selection: number[] }
type Operation<Edit, Draft> = { kind: 'measure'; draft?: Draft } | { kind: 'commit'; edit: Edit };
interface Reply<Model> {
    request: number;
    model?: Model | null;
    committed?: boolean;
    changed?: boolean;
    error?: string;
}
interface Options<Model, Edit, Draft> {
    empty: string;
    matches(model: Model, selection: readonly number[]): boolean;
    send(request: CanvasPropertyTarget & { request: number; operation: Operation<Edit, Draft> }): void;
    commitStatus?(edit: Edit): string;
    invalidate?(): void;
    render(model: Model, selection: readonly number[], apply: (edit: Edit) => void, review: (draft: Draft) => void): {
        type: string;
        name?: string;
        fields: HTMLElement[];
    };
}

/** Scope a property editor to the accepted canvas frame and restore field focus after a commit. */
export class CanvasPropertyEditor<Model, Edit, Draft = never> {
    private readonly button: HTMLButtonElement;
    private readonly menu: HTMLElement;
    private readonly owner: HTMLElement;
    private readonly message: HTMLElement;
    private readonly fields: HTMLElement;
    private target?: CanvasPropertyTarget;
    private request?: { id: number; refresh: boolean };
    private sequence = 0;
    private focusedField?: string;

    constructor(id: string, private readonly options: Options<Model, Edit, Draft>) {
        this.button = element<HTMLButtonElement>(id);
        this.menu = element(`${id}-editor`);
        this.owner = element(`${id}-owner`);
        this.message = element(`${id}-message`);
        this.fields = element(`${id}-fields`);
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

    update(available: boolean, target?: CanvasPropertyTarget): void {
        this.button.hidden = !available;
        this.button.disabled = !target;
        if (!available) {
            if (this.menu.matches(':popover-open')) this.menu.hidePopover();
            this.target = undefined;
            return;
        }
        if (this.target === target || (this.target && target && this.target.frame.session === target.frame.session
            && this.target.frame.token === target.frame.token && this.target.selection.length === target.selection.length
            && this.target.selection.every((node, index) => node === target.selection[index]))) return;
        this.rememberFocus();
        this.target = target;
        this.request = undefined;
        this.options.invalidate?.();
        if (!this.menu.matches(':popover-open')) return;
        if (target) this.send({ kind: 'measure' });
        else this.status('Updating layout…', true);
    }

    review(draft: Draft): void {
        if (!this.menu.matches(':popover-open')) return;
        this.rememberFocus();
        this.send({ kind: 'measure', draft });
    }

    receive(response: Reply<Model>): boolean {
        const request = this.request;
        if (response.request !== request?.id) return false;
        this.request = undefined;
        if (response.error) {
            if (request.refresh) this.clearModel();
            this.status(response.error, false, true);
            if (!request.refresh) this.restoreFocus();
            return true;
        }
        if (response.committed) {
            if (response.changed) this.status('Updating layout…', true);
            else this.send({ kind: 'measure' });
            return true;
        }
        const selection = this.target?.selection;
        if (!response.model || !selection?.length || !this.options.matches(response.model, selection)) {
            this.clearModel();
            this.status(this.options.empty, false);
            return true;
        }
        const presentation = this.options.render(response.model, selection, edit => {
            this.rememberFocus();
            this.send({ kind: 'commit', edit });
        }, draft => this.review(draft));
        this.owner.textContent = presentation.name ?? presentation.type;
        this.owner.title = presentation.type;
        this.fields.replaceChildren(...presentation.fields);
        this.status('', false);
        this.restoreFocus();
        return true;
    }

    private rememberFocus(): void {
        const active = document.activeElement;
        if (active instanceof HTMLElement && this.fields.contains(active)) {
            this.focusedField = active.dataset.propertyFocus ?? this.focusedField;
        }
    }

    private restoreFocus(): void {
        if (this.focusedField) {
            [...this.fields.querySelectorAll<HTMLElement>('[data-property-focus]')]
                .find(field => field.dataset.propertyFocus === this.focusedField)?.focus({ preventScroll: true });
        }
        this.focusedField = undefined;
    }

    private clearModel(): void {
        this.fields.replaceChildren();
        this.owner.textContent = this.owner.title = '';
        this.options.invalidate?.();
    }

    private send(operation: Operation<Edit, Draft>): void {
        const target = this.target;
        if (!target || this.request !== undefined) return;
        const request = ++this.sequence;
        this.request = { id: request, refresh: operation.kind === 'measure' && operation.draft === undefined };
        const status = operation.kind === 'measure' ? 'Measuring layout…'
            : this.options.commitStatus?.(operation.edit) ?? 'Applying layout…';
        this.status(status, true);
        this.options.send({ ...target, request, operation });
    }

    private status(text: string, busy: boolean, error = false): void {
        this.menu.setAttribute('aria-busy', String(busy));
        this.fields.inert = busy;
        this.message.textContent = text;
        this.message.hidden = !text;
        this.message.toggleAttribute('data-error', error);
    }
}
