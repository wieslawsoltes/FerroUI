import * as vscode from 'vscode';
import { arrangementMinimumSelection, arrangementOperations, type ArrangementModel, type ArrangementOperation,
    type ArrangementParameters } from './arrangementProtocol';
import type { Bounds } from './protocol';
import { choose, editText, type StudioContext } from './studioContext';

const pixels = new Intl.NumberFormat(undefined, { maximumFractionDigits: 2 });
const axisNames = { horizontal: 'Horizontal', vertical: 'Vertical', both: 'Width and height' };
const sizeFields: Partial<Record<ArrangementOperation, readonly (keyof Bounds)[]>> = {
    match_width: ['width'], match_height: ['height'], match_size: ['width', 'height'],
};

export function readArrangement(context: StudioContext, parameters: ArrangementParameters = {}): Promise<ArrangementModel | null> {
    return context.read('designer_arrangement', arrangementArguments(parameters));
}

export async function editArrangement(context: StudioContext, parameters: ArrangementParameters, model: string): Promise<void> {
    if (typeof model !== 'string' || !model) throw new Error('Read a current arrangement before applying it.');
    await context.edit('designer_arrangement_edit', { ...arrangementArguments(parameters), expected_model: model });
}

export async function chooseArrangement(context: StudioContext): Promise<void> {
    const operation = context.panel.arrangementSelectionLayout === 'canvas' && context.panel.supportsSmartArrangementOperations
        ? await chooseOperation(context.selection.length) : 'gap';
    if (!operation) return;
    context.ensure();
    const plan = operation === 'gap' ? await chooseGapPlan(context) : await readArrangement(context, { operation });
    if (plan === undefined) return;
    if (!plan) throw new Error('The selected controls no longer have an accepted arrangement.');
    if (plan.edit_count === 0) {
        void vscode.window.setStatusBarMessage('FerroUI: the selection already has this arrangement.', 3000);
        return;
    }
    const axis = axisNames[plan.axis];
    const gap = plan.gap === undefined ? '' : ' · ' + pixels.format(plan.gap) + ' px gap';
    const label = plan.layout === 'stack' ? 'Stack spacing' : arrangementOperations[operation];
    const spacing = plan.spacing !== undefined && plan.spacing !== plan.gap ? ' · ' + pixels.format(plan.spacing) + ' px spacing' : '';
    const apply = await choose('Review Smart Arrangement', [{
        label: 'Apply Smart Arrangement',
        description: label + ' · ' + axis + ' · ' + plan.items.length + ' controls' + gap + spacing,
        detail: reviewChanges(plan, operation),
    }]);
    if (apply) await editArrangement(context, { operation, gap: operation === 'gap' ? plan.gap : undefined }, plan.model);
}

function reviewChanges(plan: ArrangementModel, operation: ArrangementOperation): string {
    const fields: readonly (keyof Bounds)[] = sizeFields[operation] ?? [plan.axis === 'horizontal' ? 'x' : 'y'];
    const changed = plan.items.filter(item => fields.some(field => item.before[field] !== item.after[field]));
    const format = (bounds: Bounds) => fields.map(field => pixels.format(bounds[field])).join(' × ');
    const detail = changed.slice(0, 4).map(item =>
        (item.name ?? item.type) + ' ' + format(item.before) + ' → ' + format(item.after) + ' px');
    if (changed.length > detail.length) detail.push(String(changed.length - detail.length) + ' more');
    return detail.join(' · ');
}

async function chooseOperation(selectionLength: number): Promise<ArrangementOperation | undefined> {
    const operations = Object.keys(arrangementOperations) as ArrangementOperation[];
    const options = operations.filter(operation => selectionLength >= arrangementMinimumSelection(operation)).map(operation => ({
        operation, label: arrangementOperations[operation],
    }));
    return (await choose('Smart Arrangement', options))?.operation;
}

async function chooseGapPlan(context: StudioContext): Promise<ArrangementModel | null | undefined> {
    const suggested = await readArrangement(context);
    if (suggested?.gap === undefined) throw new Error('Select measurable siblings in the same layout.');
    const input = await editText('Enter a visual gap in logical pixels', String(suggested.gap), draft => {
        if (!draft.trim() || !validGap(Number(draft))) return 'Enter a finite nonnegative gap.';
    }, 'Smart Arrangement');
    if (input === undefined) return;
    context.ensure();
    const gap = Number(input);
    return gap === suggested.gap ? suggested : readArrangement(context, { gap });
}

function arrangementArguments({ operation = 'gap', gap }: ArrangementParameters): ArrangementParameters {
    if (!Object.hasOwn(arrangementOperations, operation)) throw new Error('Choose a supported arrangement operation.');
    if (operation !== 'gap') {
        if (gap !== undefined) throw new Error('Only Equal Gaps accepts an exact gap.');
        return { operation };
    }
    if (gap !== undefined && !validGap(gap)) throw new Error('Enter a finite nonnegative gap.');
    return gap === undefined ? {} : { gap };
}

function validGap(gap: number): boolean {
    return Number.isFinite(gap) && gap >= 0;
}
