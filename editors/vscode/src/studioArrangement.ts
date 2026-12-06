import * as vscode from 'vscode';
import type { ArrangementModel } from './arrangementProtocol';
import { choose, editText, type StudioContext } from './studioContext';

const pixels = new Intl.NumberFormat(undefined, { maximumFractionDigits: 2 });

export function readArrangement(context: StudioContext, gap?: number): Promise<ArrangementModel | null> {
    if (gap !== undefined && !validGap(gap)) throw new Error('Enter a finite nonnegative gap.');
    return context.read('designer_arrangement', gap === undefined ? {} : { gap });
}

export async function editArrangement(context: StudioContext, gap: number, model: string): Promise<void> {
    if (!validGap(gap) || typeof model !== 'string' || !model) throw new Error('Read a current arrangement before applying it.');
    await context.edit('designer_arrangement_edit', { gap, expected_model: model });
}

export async function chooseArrangement(context: StudioContext): Promise<void> {
    const suggested = await readArrangement(context);
    if (!suggested) throw new Error('Select measurable siblings on the same Canvas.');
    const input = await editText('Enter a gap in logical pixels', String(suggested.gap), draft => {
        if (!draft.trim() || !validGap(Number(draft))) return 'Enter a finite nonnegative gap.';
    }, 'Smart Arrangement');
    if (input === undefined) return;
    context.ensure();
    const gap = Number(input);
    const plan = gap === suggested.gap ? suggested : await readArrangement(context, gap);
    if (!plan) throw new Error('The selected controls no longer have an accepted arrangement.');
    if (plan.edit_count === 0) {
        void vscode.window.setStatusBarMessage('FerroUI: the selection already has this arrangement.', 3000);
        return;
    }
    const property = plan.axis === 'horizontal' ? 'x' : 'y';
    const moved = plan.items.filter(item => item.before[property] !== item.after[property]);
    const detail = moved.slice(0, 4).map(item =>
        (item.name ?? item.type) + ' ' + pixels.format(item.before[property]) + ' → ' + pixels.format(item.after[property]) + ' px');
    if (moved.length > detail.length) detail.push(String(moved.length - detail.length) + ' more');
    const axis = plan.axis === 'horizontal' ? 'Horizontal' : 'Vertical';
    const apply = await choose('Review Smart Arrangement', [{
        label: 'Apply Smart Arrangement',
        description: axis + ' · ' + plan.items.length + ' controls · ' + pixels.format(plan.gap) + ' px gap',
        detail: detail.join(' · '),
    }]);
    if (apply) await editArrangement(context, plan.gap, plan.model);
}

function validGap(gap: number): boolean {
    return Number.isFinite(gap) && gap >= 0;
}
