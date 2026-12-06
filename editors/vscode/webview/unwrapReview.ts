import type { UnwrapImage, UnwrapReview, UnwrapReviewResult } from '../src/unwrapProtocol';
import { create, element } from './dom';

const pixels = new Intl.NumberFormat(undefined, { maximumFractionDigits: 2 });

export class UnwrapReviewDialog {
    private readonly dialog = element<HTMLDialogElement>('unwrap-review');
    private readonly before = element<HTMLImageElement>('unwrap-before');
    private readonly after = element<HTMLImageElement>('unwrap-after');
    private current?: { request: number; token: number; wrapper: number };

    constructor(private readonly respond: (result: UnwrapReviewResult) => void) {
        element('unwrap-cancel').addEventListener('click', () => this.finish(false));
        element('unwrap-apply').addEventListener('click', () => this.finish(true));
        this.dialog.addEventListener('cancel', event => {
            event.preventDefault();
            this.finish(false);
        });
    }

    open(message: UnwrapReview): void {
        this.finish(false);
        const { plan } = message;
        if (!plan.comparison) {
            this.respond({ type: 'unwrapReviewResult', request: message.request, apply: false });
            return;
        }
        this.current = { request: message.request, token: message.token, wrapper: plan.layout.wrapper };
        element('unwrap-summary').textContent =
            `Move ${plan.layout.children.length} ${plan.layout.children.length === 1 ? 'child' : 'children'} from ${plan.wrapperLabel} into ${plan.parentLabel}.`;
        setImage(this.before, plan.comparison.before);
        setImage(this.after, plan.comparison.after);
        const properties = element('unwrap-properties');
        properties.hidden = plan.removedProperties.length === 0;
        element('unwrap-property-list').replaceChildren(...plan.removedProperties.map(({ name, value }) =>
            create('li', `${name} = ${value}`)));
        element('unwrap-geometry-list').replaceChildren(...plan.items.map(({ label, before, after }) =>
            create('li', `${label} · ${dimensions(before)} → ${dimensions(after)}`)));
        element<HTMLDetailsElement>('unwrap-geometry').open = false;
        this.dialog.showModal();
        element('unwrap-cancel').focus();
    }

    update(token: number | undefined, selection: readonly number[]): void {
        if (this.current && (this.current.token !== token || selection.length !== 1
            || selection[0] !== this.current.wrapper)) this.finish(false);
    }

    private finish(apply: boolean): void {
        const current = this.current;
        if (!current) return;
        this.current = undefined;
        this.dialog.close();
        this.before.removeAttribute('src');
        this.after.removeAttribute('src');
        this.respond({ type: 'unwrapReviewResult', request: current.request, apply });
    }
}

function setImage(element: HTMLImageElement, image: UnwrapImage): void {
    element.width = image.width;
    element.height = image.height;
    element.src = `data:image/png;base64,${image.png}`;
}

function dimensions(bounds: UnwrapReview['plan']['items'][number]['before']): string {
    const [x, y, width, height] = [bounds.x, bounds.y, bounds.width, bounds.height].map(value => pixels.format(value));
    return `(${x}, ${y}) · ${width} × ${height} px`;
}
