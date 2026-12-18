import type { SizingAxis, SizingEdit, SizingLimit, SizingMode } from '../src/sizingProtocol';
import { create, iconButton } from './dom';

const modeLabels: Record<SizingMode, string> = {
    fixed: 'Fixed', fit_content: 'Fit Content', fill: 'Fill', automatic: 'Parent controlled',
};
const editableModes = ['fixed', 'fit_content', 'fill'] as const;
const number = new Intl.NumberFormat(undefined, { maximumFractionDigits: 2 });
type Apply = (edit: SizingEdit) => void;

export function sizingAxis(axis: SizingAxis, node: number, apply: Apply): HTMLElement {
    const heading = axis.axis === 'width' ? 'Width' : 'Height';
    const section = create('section');
    section.className = 'sizing-axis';
    section.setAttribute('aria-label', `${heading} sizing`);
    const summary = create('div');
    summary.className = 'sizing-summary';
    const measured = axis.actual === undefined ? '' : `${number.format(axis.actual)} px`;
    const sizes = [extent('Desired', axis.desired), extent('Slot', axis.slot)].filter(Boolean);
    const actual = create('span', measured);
    actual.title = sizes.join(' · ');
    summary.append(create('strong', heading), actual);
    const note = create('small', [axis.behaviorDescription, ...sizes].filter(Boolean).join(' · '));
    note.className = 'sizing-note';
    const limits = create('div');
    limits.className = 'sizing-limits';
    limits.append(limitField(axis, node, 'min', apply), limitField(axis, node, 'max', apply));
    section.append(summary, note, modeField(axis, node, apply), limits);
    return section;
}

function modeField(axis: SizingAxis, node: number, apply: Apply): HTMLFormElement {
    const form = create('form');
    form.className = 'sizing-mode';
    const mode = create('select');
    mode.setAttribute('aria-label', `${axis.axis} sizing mode`);
    mode.dataset.propertyFocus = `${axis.axis}-mode`;
    if (axis.mode === 'automatic') mode.add(new Option(modeLabels.automatic, 'automatic'));
    for (const option of editableModes) {
        const choice = new Option(modeLabels[option], option);
        const { enabled, disabledReason } = axis.supports[option];
        choice.disabled = !enabled && option !== axis.mode;
        if (disabledReason) choice.title = disabledReason;
        mode.add(choice);
    }
    mode.value = axis.mode;
    mode.disabled = !editableModes.some(option => axis.supports[option].enabled);
    mode.title = editableModes.flatMap(option => {
        const reason = axis.supports[option].disabledReason;
        return reason ? [`${modeLabels[option]} · ${reason}`] : [];
    }).join('\n');
    const initial = axis.effective.size ?? axis.actual;
    const input = numericField(`Fixed ${axis.axis} in pixels`, `${axis.axis}-fixed`, initial);
    input.title = axis.authored.size === undefined ? 'Effective value' : `Authored: ${axis.authored.size}`;
    const confirm = iconButton('check', `Apply ${axis.axis} sizing`);
    confirm.type = 'submit';
    confirm.dataset.propertyFocus = mode.dataset.propertyFocus;
    const sync = () => {
        const next = mode.value as SizingMode;
        const fixed = next === 'fixed';
        form.toggleAttribute('data-fixed', fixed);
        input.hidden = !fixed;
        input.disabled = !fixed || !axis.supports.fixed.enabled;
        const changed = next !== axis.mode || (fixed && input.valueAsNumber !== initial);
        confirm.disabled = next === 'automatic' || !axis.supports[next].enabled
            || !changed || (fixed && !input.validity.valid);
    };
    mode.onchange = () => { sync(); if (mode.value === 'fixed' && !input.disabled) input.focus(); };
    input.oninput = sync;
    form.onsubmit = event => {
        event.preventDefault();
        if (confirm.disabled) return;
        const modeValue = mode.value;
        const target = { action: 'set_mode' as const, node, axis: axis.axis };
        if (modeValue === 'fixed') apply({ ...target, mode: modeValue, value: input.valueAsNumber });
        else if (modeValue === 'fit_content' || modeValue === 'fill') apply({ ...target, mode: modeValue });
    };
    form.append(mode, input, confirm);
    sync();
    return form;
}

function limitField(axis: SizingAxis, node: number, limit: SizingLimit, apply: Apply): HTMLFormElement {
    const form = create('form');
    form.className = 'sizing-limit';
    const label = limit === 'min' ? 'Min' : 'Max';
    const name = `${limit === 'min' ? 'Minimum' : 'Maximum'} ${axis.axis}`;
    const key = `${axis.axis}-${limit}`;
    const effective = axis.effective[limit] ?? undefined;
    const field = numericField(`${name} in pixels`, key, effective);
    field.id = `sizing-${key}`;
    field.placeholder = 'None';
    const { enabled, disabledReason } = axis.supports[limit];
    field.disabled = !enabled;
    field.title = disabledReason ?? (axis.authored[limit] === undefined ? 'Effective value' : `Authored: ${axis.authored[limit]}`);
    const caption = create('label', label);
    caption.htmlFor = field.id;
    const target = { node, axis: axis.axis, action: 'set_limit' as const, limit };
    const confirm = iconButton('check', `Apply ${name.toLowerCase()}`);
    confirm.type = 'submit';
    confirm.dataset.propertyFocus = key;
    const reset = iconButton('discard', `Reset ${name.toLowerCase()}`, () => apply({ ...target, value: null }));
    reset.dataset.propertyFocus = key;
    reset.disabled = !enabled || axis.authored[limit] === undefined;
    const sync = () => {
        confirm.disabled = !enabled || !field.validity.valid || field.valueAsNumber === effective;
        confirm.hidden = confirm.disabled;
        reset.hidden = !confirm.hidden;
    };
    field.oninput = sync;
    form.onsubmit = event => {
        event.preventDefault();
        if (!confirm.disabled) apply({ ...target, value: field.valueAsNumber });
    };
    form.append(caption, field, confirm, reset);
    sync();
    return form;
}

function numericField(label: string, key: string, value?: number): HTMLInputElement {
    const field = create('input');
    field.type = 'number';
    field.min = '0';
    field.step = 'any';
    field.required = true;
    field.value = value === undefined ? '' : String(value);
    field.setAttribute('aria-label', label);
    field.dataset.propertyFocus = key;
    return field;
}

function extent(label: string, value?: number): string | undefined {
    return value === undefined ? undefined : `${label} ${number.format(value)} px`;
}
