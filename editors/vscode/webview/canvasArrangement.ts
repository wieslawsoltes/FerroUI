import { arrangementOperations, type ArrangementModel, type ArrangementOperation, type ArrangementParameters, type ArrangementRequest, type ArrangementResponse } from '../src/arrangementProtocol';
import type { Bounds } from '../src/protocol';
import { arrangementActions } from './arrangementActions';
import type { Artboard } from './artboard';
import { CanvasPropertyEditor, type CanvasPropertyTarget } from './canvasPropertyEditor';
import { create, element, iconButton } from './dom';

type Commit = ArrangementParameters & { model: string };
const pixels = new Intl.NumberFormat(undefined, { maximumFractionDigits: 2 });

export function canvasArrangement(artboard: Artboard, post: (message: ArrangementRequest) => void) {
    let active: ArrangementOperation | undefined;
    const actions = arrangementActions(operation => editor.review(operation === 'gap' ? {} : { operation }));
    const editor = new CanvasPropertyEditor<ArrangementModel, Commit, ArrangementParameters>('canvas-arrangement', {
        empty: 'Select authored controls in the same Canvas or stack.',
        matches: (model, selected) => {
            const members = new Set(model.items.map(item => item.node));
            return members.size === selected.length && selected.every(node => members.has(node));
        },
        send: ({ operation, ...request }) => post({ type: 'arrangement', ...request, operation: operation.kind === 'measure'
            ? { kind: 'measure', ...(operation.draft ?? { operation: active }) } : { kind: 'commit', ...operation.edit } }),
        invalidate: () => { artboard.showArrangement(); actions.select(); },
        render: (model, _selection, apply, preview) => {
            const operation = model.operation ?? 'gap';
            active = operation === 'gap' ? undefined : operation;
            actions.select(operation);
            artboard.showArrangement(model.items.map(item => item.after));
            return {
                type: model.layout === 'stack' ? 'Stack spacing' : 'Canvas',
                name: operation === 'gap' ? (model.axis === 'horizontal' ? 'Row' : 'Column') : undefined,
                fields: [operation === 'gap' && model.gap !== undefined
                    ? gapEditor(model.gap, model, apply, gap => preview({ gap }))
                    : operationReview(model, operation, apply), reviewItems(model)],
            };
        },
    });
    element('canvas-arrangement-editor').addEventListener('beforetoggle', (event: ToggleEvent) => {
        if (event.newState === 'closed') active = undefined;
    });
    return {
        update(available: boolean, target: CanvasPropertyTarget | undefined, operationsAvailable: boolean) {
            if (!operationsAvailable) active = undefined;
            actions.update(operationsAvailable, target?.selection.length ?? 0);
            editor.update(available, target);
        },
        receive: (message: ArrangementResponse) => editor.receive(message),
    };
}

function gapEditor(gap: number, model: ArrangementModel, apply: (edit: Commit) => void, review: (gap: number) => void): HTMLFormElement {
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
    input.value = String(gap);
    input.dataset.propertyFocus = 'gap';
    const preview = iconButton('eye', 'Preview gap');
    preview.type = 'submit';
    preview.dataset.propertyFocus = 'gap';
    const commit = iconButton('check', 'Apply reviewed gap', () => apply({ gap, model: model.model }));
    commit.dataset.propertyFocus = 'gap';
    const status = create('small');
    status.className = 'arrangement-current-gaps';
    status.setAttribute('role', 'status');
    const existing = model.gaps?.map(value => pixels.format(value)).join(' · ');
    const spacing = model.spacing === undefined ? undefined : `Panel spacing · ${pixels.format(model.spacing)} px`;
    const reviewed = spacing ?? (existing ? `Current gaps · ${existing} px` : 'Review the proposed positions.');
    const update = () => {
        const changed = input.valueAsNumber !== gap;
        const valid = input.validity.valid && Number.isFinite(input.valueAsNumber);
        preview.disabled = !changed || !valid;
        commit.disabled = changed || !valid || model.edit_count === 0;
        status.textContent = changed ? 'Preview the new gap before applying.'
            : model.edit_count === 0 ? (spacing ? `${spacing} · Already matches` : 'The selection already has this gap.') : reviewed;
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

function operationReview(model: ArrangementModel, operation: ArrangementOperation, apply: (edit: Commit) => void): HTMLElement {
    const row = create('div');
    row.className = 'arrangement-review';
    const label = arrangementOperations[operation];
    const caption = create('span', label);
    const commit = iconButton('check', `Apply ${label.toLowerCase()}`, () => apply({ operation, model: model.model }));
    commit.dataset.propertyFocus = 'apply';
    commit.disabled = model.edit_count === 0;
    row.append(caption, commit);
    const description = model.edit_count === 0 ? 'The selection already has this layout.'
        : model.gap !== undefined ? `Proposed gap · ${pixels.format(model.gap)} px` : undefined;
    if (description) {
        const detail = create('small', description);
        detail.className = 'arrangement-current-gaps';
        row.append(detail);
    }
    return row;
}

function reviewItems(model: ArrangementModel): HTMLElement {
    const list = create('ol');
    list.className = 'arrangement-items';
    list.setAttribute('aria-label', model.operation?.startsWith('match_') ? 'Proposed dimensions' : 'Proposed positions in layout order');
    for (const item of model.items) {
        const row = create('li');
        const label = item.name ?? item.type;
        const before = formatMeasurement(model, item.before);
        const after = formatMeasurement(model, item.after);
        const position = create('span', before === after ? `${after} px` : `${before} → ${after} px`);
        row.setAttribute('aria-label', before === after ? `${label}, ${after} pixels` : `${label}, from ${before} to ${after} pixels`);
        row.append(create('span', label), position);
        list.append(row);
    }
    return list;
}

function formatMeasurement(model: ArrangementModel, bounds: Bounds): string {
    switch (model.operation) {
        case 'match_width': return pixels.format(bounds.width);
        case 'match_height': return pixels.format(bounds.height);
        case 'match_size': return `${pixels.format(bounds.width)} × ${pixels.format(bounds.height)}`;
        default: return pixels.format(model.axis === 'horizontal' ? bounds.x : bounds.y);
    }
}
