import { flowFieldNeedsReview, type FlowLayoutEdit, type FlowLayoutField, type FlowLayoutModel, type FlowLayoutReviewPlan } from './flowLayoutProtocol';
import { choose, editText, type StudioContext } from './studioContext';
import { confirmLayoutReview } from './studioLayoutReview';

export function readFlowLayout(context: StudioContext, node: number): Promise<FlowLayoutModel | null> {
    return context.read('designer_flow_layout', { node });
}

export async function editFlowLayout(context: StudioContext, edit: FlowLayoutEdit, fromCanvas = false): Promise<void> {
    context.ensure();
    if (context.selection.length !== 1 || context.selection[0] !== edit.node) {
        throw new Error('Choose a flow setting for the current selected panel or child.');
    }
    if (!context.panel.supportsFlowLayoutReview || !flowFieldNeedsReview(edit.key)) {
        await context.edit('designer_flow_layout_edit', edit);
        return;
    }
    const plan = await context.read<FlowLayoutReviewPlan>('designer_flow_layout_review', {
        ...edit, include_images: context.panel.panel.visible,
    });
    if (!plan.patches.length) return;
    if (!plan.model || plan.field.node !== edit.field_node || plan.field.key !== edit.key || !plan.items.length) {
        throw new Error('Review the flow change in the current Design preview before applying it.');
    }
    const { field, panelLabel, items, comparison, model } = plan;
    const accepted = await confirmLayoutReview(context, {
        title: 'Review Panel Flow', applyLabel: 'Apply Flow Change',
        summary: `${panelLabel} · ${field.label} from ${field.before} to ${field.after}`,
        items, comparison, returnFocus: fromCanvas ? 'canvas-flow-layout' : undefined,
    });
    if (accepted) await context.edit('designer_flow_layout_edit', { ...edit, expected_model: model });
}

export async function chooseFlowLayout(context: StudioContext, node: number): Promise<void> {
    const model = await readFlowLayout(context, node);
    if (!model) throw new Error('Select an authored flow panel or one of its direct authored children.');
    const title = model.name ? 'Panel Flow · ' + model.name : 'Panel Flow · ' + model.type;
    const items = model.fields.filter(field => field.enabled).map(field => ({
        label: field.label, description: field.choices?.find(choice => choice.value === field.value)?.label ?? field.value,
        detail: field.group === 'child' ? 'Selected child' : undefined, field,
    }));
    if (!items.length) throw new Error(model.fields.find(field => field.disabledReason)?.disabledReason ?? 'No flow settings are editable.');
    const item = await choose(title, items);
    if (!item) return;
    context.ensure();
    const value = await chooseFlowValue(item.field);
    if (value !== undefined) {
        await editFlowLayout(context, { node, field_node: item.field.node, key: item.field.key, value });
    }
}

async function chooseFlowValue(field: FlowLayoutField): Promise<string | undefined> {
    if (field.kind === 'number') {
        const { minimum, allowAuto } = field;
        const numeric = minimum === undefined ? 'Enter a finite number' : `Enter a finite number of at least ${minimum}`;
        const prompt = allowAuto ? `${numeric}, or Auto` : numeric;
        const draft = await editText(prompt, field.value, input => {
            if (allowAuto && input.trim().toLowerCase() === 'auto') return;
            const value = Number(input);
            if (!input.trim() || !Number.isFinite(value) || (minimum !== undefined && value < minimum)) return `${prompt}.`;
        }, field.label);
        if (allowAuto && draft?.trim().toLowerCase() === 'auto') return 'Auto';
        return draft === undefined ? undefined : String(Number(draft));
    }
    const next = await choose(field.label, (field.choices ?? []).map(choice => ({
        ...choice, description: choice.value === field.value ? 'Current' : undefined,
    })));
    return next?.value;
}
