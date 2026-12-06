import type { FrameTarget } from '../src/protocol';
import { anchorPopover, element } from './dom';

interface Target { frame: FrameTarget; selection: number[] }
type Operation<Edit> = { kind: 'measure' } | { kind: 'commit'; edit: Edit };
interface Reply<Model> {
    request: number;
    model?: Model | null;
    committed?: boolean;
    changed?: boolean;
    error?: string;
}
interface Options<Model, Edit> {
    empty: string;
    matches(model: Model, selected: number): boolean;
    send(request: Target & { request: number; operation: Operation<Edit> }): void;
    invalidate?(): void;
    render(model: Model, selected: number, apply: (edit: Edit) => void): {
        type: string;
        name?: string;
        fields: HTMLElement[];
    };
}

/** Scope a property editor to the accepted canvas frame and restore field focus after a commit. */
export class CanvasPropertyEditor<Model, Edit> {
    private readonly button: HTMLButtonElement;
    private readonly menu: HTMLElement;
    private readonly owner: HTMLElement;
    private readonly message: HTMLElement;
    private readonly fields: HTMLElement;
    private target?: Target;
    private request?: { id: number; kind: Operation<Edit>['kind'] };
    private sequence = 0;
    private focusedField?: string;

    constructor(id: string, private readonly options: Options<Model, Edit>) {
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
        this.options.invalidate?.();
        if (!this.menu.matches(':popover-open')) return;
        if (target) this.send({ kind: 'measure' });
        else this.status('Updating layout…', true);
    }

    receive(response: Reply<Model>): void {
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
        const selected = this.target?.selection[0];
        if (!response.model || selected === undefined || !this.options.matches(response.model, selected)) {
            this.clearModel();
            this.status(this.options.empty, false);
            return;
        }
        const presentation = this.options.render(response.model, selected, edit => {
            this.rememberFocus();
            this.send({ kind: 'commit', edit });
        });
        this.owner.textContent = presentation.name ?? presentation.type;
        this.owner.title = presentation.type;
        this.fields.replaceChildren(...presentation.fields);
        this.status('', false);
        this.restoreFocus();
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

    private send(operation: Operation<Edit>): void {
        const target = this.target;
        if (!target || this.request !== undefined) return;
        const request = ++this.sequence;
        this.request = { id: request, kind: operation.kind };
        this.status(operation.kind === 'measure' ? 'Measuring layout…' : 'Applying layout…', true);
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
