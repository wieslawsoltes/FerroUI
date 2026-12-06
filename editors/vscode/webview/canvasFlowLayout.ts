import { flowFieldNeedsReview, type FlowLayoutEdit, type FlowLayoutField, type FlowLayoutModel, type FlowLayoutRequest } from '../src/flowLayoutProtocol';
import { CanvasPropertyEditor } from './canvasPropertyEditor';
import { create, iconButton } from './dom';

const directionIcons: Record<string, string> = {
    Horizontal: 'arrow-right', Vertical: 'arrow-down',
    Row: 'arrow-right', Column: 'arrow-down', RowReverse: 'arrow-left', ColumnReverse: 'arrow-up',
    Left: 'arrow-left', Top: 'arrow-up', Right: 'arrow-right', Bottom: 'arrow-down',
};
type Apply = (edit: FlowLayoutEdit) => void;

export function canvasFlowLayout(post: (message: FlowLayoutRequest) => void,
    reviewAvailable: () => boolean): CanvasPropertyEditor<FlowLayoutModel, FlowLayoutEdit> {
    return new CanvasPropertyEditor('canvas-flow-layout', {
        empty: 'Select an authored StackPanel, WrapPanel, FlexPanel, DockPanel, or a direct child.',
        matches: (model, [selected]) => (model.child ?? model.panel) === selected,
        send: request => post({ type: 'flowLayout', ...request }),
        commitStatus: edit => reviewAvailable() && flowFieldNeedsReview(edit.key) ? 'Preparing layout review…' : 'Applying layout…',
        render: (model, [selected], apply) => ({
            name: model.name,
            type: model.type,
            fields: flowGroups(model, selected, apply, reviewAvailable()),
        }),
    });
}

function flowGroups(model: FlowLayoutModel, node: number, apply: Apply, reviewAvailable: boolean): HTMLElement[] {
    const main = model.mainAxis === 'horizontal' ? 'Horizontal' : 'Vertical';
    const cross = model.mainAxis === 'horizontal' ? 'Vertical' : 'Horizontal';
    const groups = {
        flow: model.mainAxis ? 'Flow' : 'Panel',
        main: model.mainAxis ? `Main axis · ${main}` : 'Main axis',
        cross: model.mainAxis ? `Cross axis · ${cross}` : 'Cross axis',
        child: 'Selected child',
    };
    return (Object.keys(groups) as (keyof typeof groups)[]).flatMap(group => {
        const fields = model.fields.filter(field => field.group === group);
        if (!fields.length) return [];
        const section = create('fieldset');
        section.className = 'flow-layout-group';
        section.append(create('legend', groups[group]), ...fields.map(field => {
            const review = reviewAvailable && flowFieldNeedsReview(field.key);
            return flowField(field, review, value => {
                if (field.enabled && field.value !== value) apply({ node, field_node: field.node, key: field.key, value });
            });
        }));
        return [section];
    });
}

function flowField(field: FlowLayoutField, review: boolean, apply: (value: string) => void): HTMLElement {
    const title = field.disabledReason ?? (field.authored === undefined ? 'Effective value' : `Authored: ${field.authored}`);
    const focus = `${field.group}-${field.key}`;
    if (field.kind === 'choice' && ['Direction', 'Orientation', 'DockPanel.Dock'].includes(field.key)
        && field.choices?.length && field.choices.every(choice => directionIcons[choice.value])) {
        return directionField(field, focus, title, review, apply);
    }
    const form = create('form');
    form.className = 'flow-layout-field';
    form.title = title;
    const editor = field.kind === 'choice' ? choiceField(field) : valueField(field);
    editor.id = `flow-layout-${focus}`;
    editor.dataset.propertyFocus = focus;
    editor.disabled = !field.enabled;
    if (field.disabledReason) editor.setAttribute('aria-description', field.disabledReason);
    const label = create('label', field.label);
    label.htmlFor = editor.id;
    form.append(label, editor);
    if (editor instanceof HTMLInputElement && field.kind === 'toggle') {
        editor.addEventListener('change', () => {
            const value = editor.checked ? 'True' : 'False';
            editor.checked = field.value === 'True';
            apply(value);
        });
        return form;
    }
    const submit = iconButton(review ? 'preview' : 'check', `${review ? 'Review' : 'Apply'} ${field.label.toLowerCase()}`);
    submit.type = 'submit';
    submit.dataset.propertyFocus = focus;
    const automatic = field.allowAuto ? iconButton('discard', `Set ${field.label.toLowerCase()} to Auto`, () => apply('Auto')) : undefined;
    if (automatic) {
        automatic.disabled = !field.enabled || field.value === 'Auto';
        automatic.dataset.propertyFocus = focus;
    }
    const update = () => {
        submit.disabled = !field.enabled || !editor.validity.valid || editor.value === field.value;
        if (automatic) {
            submit.hidden = submit.disabled;
            automatic.hidden = !submit.hidden;
        }
    };
    editor.addEventListener('input', update);
    form.addEventListener('submit', event => {
        event.preventDefault();
        if (!submit.disabled) apply(editor.value);
    });
    form.append(submit);
    if (automatic) form.append(automatic);
    update();
    return form;
}

function directionField(field: FlowLayoutField, focus: string, title: string, review: boolean, apply: (value: string) => void): HTMLElement {
    const row = create('div');
    row.className = 'flow-layout-field';
    row.title = title;
    const directions = create('div');
    directions.className = 'segments flow-layout-directions';
    directions.setAttribute('role', 'group');
    directions.setAttribute('aria-label', field.label);
    if (field.disabledReason) directions.setAttribute('aria-description', field.disabledReason);
    for (const choice of field.choices ?? []) {
        const button = iconButton(directionIcons[choice.value], choice.label, () => apply(choice.value));
        const current = choice.value === field.value;
        button.disabled = !field.enabled;
        button.setAttribute('aria-pressed', String(current));
        if (review && !current && field.enabled) {
            button.title = `Review ${choice.label.toLowerCase()} layout`;
            button.setAttribute('aria-description', 'Review the proposed layout before applying the change.');
        }
        button.dataset.propertyFocus = `${focus}-${choice.value}`;
        directions.append(button);
    }
    row.append(create('span', field.label), directions);
    if (field.key === 'DockPanel.Dock' && field.disabledReason) {
        const note = create('small', field.disabledReason);
        note.className = 'flow-layout-note';
        row.append(note);
    }
    return row;
}

function choiceField(field: FlowLayoutField): HTMLSelectElement {
    const editor = create('select');
    for (const choice of field.choices ?? []) editor.add(new Option(choice.label, choice.value));
    if (![...editor.options].some(choice => choice.value === field.value)) editor.add(new Option(field.value, field.value));
    editor.value = field.value;
    return editor;
}

function valueField(field: FlowLayoutField): HTMLInputElement {
    const editor = create('input');
    if (field.kind === 'toggle') {
        editor.type = 'checkbox';
        editor.checked = field.value === 'True';
    } else {
        editor.type = 'number';
        if (field.minimum !== undefined) editor.min = String(field.minimum);
        editor.step = 'any';
        editor.required = true;
        if (field.allowAuto) editor.placeholder = 'Auto';
        editor.value = field.value === 'Auto' && field.allowAuto ? '' : field.value;
    }
    return editor;
}
