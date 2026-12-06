import type { SizingAxis, SizingEdit, SizingModel } from './sizingProtocol';
import { choose, editText, type StudioContext } from './studioContext';

const axisNames = { width: 'Width', height: 'Height' };
const actions = [
    { key: 'fixed', label: 'Set fixed size…' },
    { key: 'fit_content', label: 'Fit content' },
    { key: 'fill', label: 'Fill available space' },
    { key: 'min', label: 'Set or reset minimum…' },
    { key: 'max', label: 'Set or reset maximum…' },
] as const;

export function readSizing(context: StudioContext, node: number): Promise<SizingModel | null> {
    return context.read('designer_sizing', { node });
}

export async function editSizing(context: StudioContext, edit: SizingEdit): Promise<void> {
    context.ensure();
    if (context.selection.length !== 1 || context.selection[0] !== edit.node) {
        throw new Error('Choose a sizing command for the current selected control.');
    }
    await context.edit('designer_sizing_edit', edit);
}

export async function chooseSizing(context: StudioContext, node: number): Promise<void> {
    const model = await readSizing(context, node);
    if (model?.node !== node) throw new Error('The selected control has no native sizing model.');
    const dimension = await choose('Responsive Sizing', model.axes.map(axis => ({
        label: axisNames[axis.axis], description: axis.behaviorDescription, axis,
    })));
    if (!dimension) return;
    context.ensure();
    const { axis } = dimension;
    const items = actions.filter(item => axis.supports[item.key].enabled);
    if (!items.length) throw new Error(actions.map(item => axis.supports[item.key].disabledReason).find(Boolean)
        ?? 'No sizing commands are available for this dimension.');
    const item = await choose(dimension.label, items);
    if (!item) return;
    context.ensure();
    const change = await sizingChange(node, axis, item.key);
    if (change) await editSizing(context, change);
}

async function sizingChange(node: number, sizing: SizingAxis, key: (typeof actions)[number]['key']): Promise<SizingEdit | undefined> {
    const { axis, effective, actual } = sizing;
    if (key === 'fit_content' || key === 'fill') return { node, axis, action: 'set_mode', mode: key };
    const limit = key !== 'fixed';
    const initial = limit ? effective[key] : effective.size ?? actual;
    const prompt = limit ? 'Enter a size in logical pixels or clear the value to reset' : 'Enter a fixed size in logical pixels';
    const input = await editText(prompt, initial == null ? '' : String(initial), draft => {
        const value = draft.trim();
        if (!value && limit) return;
        if (!value || !Number.isFinite(Number(value)) || Number(value) < 0) return 'Enter a finite nonnegative number.';
    }, axisNames[axis]);
    if (input === undefined) return;
    if (key === 'fixed') return { node, axis, action: 'set_mode', mode: 'fixed', value: Number(input) };
    return { node, axis, action: 'set_limit', limit: key, value: input.trim() ? Number(input) : null };
}
