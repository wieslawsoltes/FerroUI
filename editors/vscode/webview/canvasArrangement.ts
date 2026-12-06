import type { ArrangementModel, ArrangementRequest } from '../src/arrangementProtocol';
import type { Artboard } from './artboard';
import { CanvasPropertyEditor } from './canvasPropertyEditor';
import { create, iconButton } from './dom';

type Commit = { gap: number; model: string };
const pixels = new Intl.NumberFormat(undefined, { maximumFractionDigits: 2 });

export function canvasArrangement(artboard: Artboard,
    post: (message: ArrangementRequest) => void): CanvasPropertyEditor<ArrangementModel, Commit, number> {
    return new CanvasPropertyEditor('canvas-arrangement', {
        empty: 'Select a row or column of authored controls in the same Canvas.',
        matches: (model, selected) => {
            const members = new Set(model.items.map(item => item.node));
            return members.size === selected.length && selected.every(node => members.has(node));
        },
        send: ({ operation, ...request }) => post({ type: 'arrangement', ...request, operation: operation.kind === 'measure'
            ? { kind: 'measure', gap: operation.draft } : { kind: 'commit', ...operation.edit } }),
        invalidate: () => artboard.showArrangement(),
        render: (model, _selection, apply, preview) => {
            artboard.showArrangement(model.items.map(item => item.after));
            return {
                type: 'Canvas', name: model.axis === 'horizontal' ? 'Row' : 'Column',
                fields: [gapEditor(model, apply, preview), reviewItems(model)],
            };
        },
    });
}

function gapEditor(model: ArrangementModel, apply: (edit: Commit) => void, review: (gap: number) => void): HTMLFormElement {
    const form = create('form');
    form.className = 'arrangement-gap';
    const label = create('label', 'Gap (px)');
    label.htmlFor = 'arrangement-gap';
    const input = create('input');
    input.id = label.htmlFor;
    input.type = 'number';
    input.min = '0';
    input.step = 'any';
    input.required = true;
    input.value = String(model.gap);
    input.dataset.propertyFocus = 'gap';
    const preview = iconButton('eye', 'Preview gap');
    preview.type = 'submit';
    preview.dataset.propertyFocus = 'gap';
    const commit = iconButton('check', 'Apply reviewed gap', () => apply({ gap: model.gap, model: model.model }));
    commit.dataset.propertyFocus = 'gap';
    const status = create('small');
    status.className = 'arrangement-current-gaps';
    status.setAttribute('role', 'status');
    const existing = model.gaps.map(gap => pixels.format(gap)).join(' · ');
    const update = () => {
        const changed = input.valueAsNumber !== model.gap;
        const valid = input.validity.valid && Number.isFinite(input.valueAsNumber);
        preview.disabled = !changed || !valid;
        commit.disabled = changed || !valid || model.edit_count === 0;
        status.textContent = changed ? 'Preview the new gap before applying.'
            : model.edit_count === 0 ? 'The selection already has this gap.' : `Current gaps · ${existing} px`;
    };
    input.addEventListener('input', update);
    form.addEventListener('submit', event => {
        event.preventDefault();
        if (!preview.disabled) review(input.valueAsNumber);
    });
    form.append(label, input, preview, commit, status);
    update();
    return form;
}

function reviewItems(model: ArrangementModel): HTMLElement {
    const list = create('ol');
    list.className = 'arrangement-items';
    list.setAttribute('aria-label', 'Proposed positions in layout order');
    const component = model.axis === 'horizontal' ? 'x' : 'y';
    for (const item of model.items) {
        const row = create('li');
        const label = item.name ?? item.type;
        const before = pixels.format(item.before[component]);
        const after = pixels.format(item.after[component]);
        const position = create('span', before === after ? `${after} px` : `${before} → ${after} px`);
        row.setAttribute('aria-label', before === after ? `${label}, ${after} pixels` : `${label}, from ${before} to ${after} pixels`);
        row.append(create('span', label), position);
        list.append(row);
    }
    return list;
}
