import type { LayoutReview, LayoutReviewImage, LayoutReviewItem, LayoutReviewPresentation, LayoutReviewResult } from '../src/layoutReviewProtocol';
import { create, element } from './dom';

const pixels = new Intl.NumberFormat(undefined, { maximumFractionDigits: 2 });

export class LayoutReviewDialog {
    private readonly dialog = element<HTMLDialogElement>('layout-review');
    private readonly before = element<HTMLImageElement>('layout-review-before');
    private readonly after = element<HTMLImageElement>('layout-review-after');
    private readonly cancel = element('layout-review-cancel');
    private current?: Pick<LayoutReview, 'request' | 'token' | 'selection'> & Pick<LayoutReviewPresentation, 'returnFocus'>;

    constructor(private readonly respond: (result: LayoutReviewResult) => void) {
        this.cancel.addEventListener('click', () => this.finish(false));
        element('layout-review-apply').addEventListener('click', () => this.finish(true));
        this.dialog.addEventListener('cancel', event => {
            event.preventDefault();
            this.finish(false);
        });
    }

    open({ request, token, selection, dark, presentation }: LayoutReview): void {
        this.finish(false);
        const { comparison, details } = presentation;
        if (!comparison) {
            this.respond({ type: 'layoutReviewResult', request, apply: false });
            return;
        }
        this.current = { request, token, selection, returnFocus: presentation.returnFocus };
        this.dialog.dataset.theme = dark ? 'dark' : 'light';
        element('layout-review-title').textContent = presentation.title;
        element('layout-review-summary').textContent = presentation.summary;
        element('layout-review-apply-label').textContent = presentation.applyLabel;
        setImage(this.before, comparison.before);
        setImage(this.after, comparison.after);
        const properties = element<HTMLDetailsElement>('layout-review-details');
        properties.hidden = !details?.items.length;
        properties.open = false;
        element('layout-review-detail-title').textContent = details?.title ?? '';
        element('layout-review-details-list').replaceChildren(...(details?.items ?? []).map(item => create('li', item)));
        element('layout-review-geometry-list').replaceChildren(...presentation.items.map(({ label, before, after }) =>
            create('li', `${label} · ${dimensions(before)} → ${dimensions(after)}`)));
        element<HTMLDetailsElement>('layout-review-geometry').open = false;
        this.dialog.showModal();
        this.cancel.focus();
    }

    update(token: number | undefined, selection: readonly number[]): void {
        if (this.current && (this.current.token !== token || selection.length !== 1
            || selection[0] !== this.current.selection)) this.finish(false);
    }

    dismiss(request: number): void {
        if (this.current && this.current.request <= request) this.finish(false);
    }

    private finish(apply: boolean): void {
        const current = this.current;
        if (!current) return;
        this.current = undefined;
        this.dialog.close();
        this.before.removeAttribute('src');
        this.after.removeAttribute('src');
        if (current.returnFocus) {
            const target = element<HTMLButtonElement>(current.returnFocus);
            if (!target.hidden && !target.disabled) target.focus({ preventScroll: true });
        }
        this.respond({ type: 'layoutReviewResult', request: current.request, apply });
    }
}

function setImage(element: HTMLImageElement, image: LayoutReviewImage): void {
    element.width = image.width;
    element.height = image.height;
    element.src = `data:image/png;base64,${image.png}`;
}

function dimensions(bounds: LayoutReviewItem['before']): string {
    const [x, y, width, height] = [bounds.x, bounds.y, bounds.width, bounds.height].map(value => pixels.format(value));
    return `(${x}, ${y}) · ${width} × ${height} px`;
}
