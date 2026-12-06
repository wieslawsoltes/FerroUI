import * as vscode from 'vscode';
import type {
    StageBreakpointEdit, StageBreakpointField, StageBreakpointModel, StageBreakpointSource,
} from './stageBreakpointProtocol';
import type { StageComparison } from './stagesProtocol';
import { choose, editText } from './studioContext';

type BreakpointIntent =
    | { kind: 'reveal'; source: StageBreakpointSource }
    | { kind: 'edit'; request: Omit<StageBreakpointEdit, 'id' | 'epoch'> }
    | { kind: 'compare'; comparison: StageComparison };

type Action = vscode.QuickPickItem & { field?: StageBreakpointField; operation?: 'edit' | 'compare' | 'reveal' };

const states = {
    winning: ['pass-filled', 'Winning'],
    matching: ['pass', 'Matching'],
    inactive: ['circle-outline', 'Inactive'],
    unknown: ['question', 'State unavailable'],
} as const;
const size = new Intl.NumberFormat(undefined, { maximumFractionDigits: 3 });
const dimensions = ({ width, height }: StageBreakpointModel['viewport']) =>
    `${size.format(width)} × ${size.format(height)}`;

export async function chooseStageBreakpoint(name: string, model: StageBreakpointModel): Promise<BreakpointIntent | undefined> {
    if (!model.rules.length) {
        void vscode.window.showInformationMessage('This stage has no authored responsive rules.');
        return;
    }
    const title = `Responsive breakpoints · ${name}`;
    const stage = [
        `Viewport ${dimensions(model.viewport)}`,
        dimensions(model.measured) !== dimensions(model.viewport) && `Measured ${dimensions(model.measured)}`,
        model.fixture,
    ].filter(Boolean).join(' · ');
    const picked = await vscode.window.showQuickPick(model.rules.map(rule => {
        const [icon, status] = states[rule.status] ?? states.unknown;
        const measured = rule.measured && `Measured ${dimensions(rule.measured)}`;
        return {
            label: `$(${icon}) ${rule.label}`,
            description: [status, rule.scope === 'viewport' ? 'Viewport' : 'Control', rule.owner, rule.group]
                .filter(Boolean).join(' · '),
            detail: [rule.condition, measured, rule.classes.length && `Classes ${rule.classes.join(' ')}`, ...rule.settings]
                .filter(Boolean).join(' · '),
            rule,
        };
    }), { title, matchOnDescription: true, matchOnDetail: true, placeHolder: stage });
    if (!picked) return;
    const { rule } = picked;
    const actions: Action[] = [];
    if (rule.source) actions.push({ label: '$(go-to-file) Reveal rule in source', operation: 'reveal' });
    if (rule.fields.length) actions.push({ label: 'Rule fields', kind: vscode.QuickPickItemKind.Separator });
    for (const field of rule.fields) {
        const authored = field.authored === null ? 'Default' :
            field.authored !== field.value ? `Authored · ${field.authored}` : undefined;
        actions.push({
            label: `$(${field.reason ? 'lock' : 'edit'}) ${field.label}`,
            description: field.value, detail: field.reason ?? authored, field, operation: 'edit',
        });
    }
    const probes = rule.fields.filter(field => field.probes.length || field.probeReason);
    if (probes.length) actions.push({ label: 'Viewport comparisons', kind: vscode.QuickPickItemKind.Separator });
    for (const field of probes) {
        actions.push({
            label: `$(split-horizontal) Compare around ${field.label}`,
            description: field.probes.map(dimensions).join(' · '),
            detail: field.probeReason ?? undefined, field, operation: 'compare',
        });
    }
    if (!actions.length) {
        void vscode.window.showInformationMessage(rule.condition);
        return;
    }
    const action = await choose(`${rule.label} · ${name}`, actions);
    if (!action) return;
    if (action.operation === 'reveal' && rule.source) return { kind: 'reveal', source: rule.source };
    const field = action.field;
    if (!field) return;
    if (action.operation === 'compare') {
        if (field.probeReason || !field.probes.length) {
            if (field.probeReason) void vscode.window.showInformationMessage(field.probeReason);
            return;
        }
        return { kind: 'compare', comparison: { kind: 'matrix', matrix: { sizes: field.probes } } };
    }
    if (field.reason) {
        if (field.source && await vscode.window.showInformationMessage(field.reason, 'Reveal Source')) {
            return { kind: 'reveal', source: field.source };
        }
        if (!field.source) void vscode.window.showInformationMessage(field.reason);
        return;
    }
    const value = await editField(field);
    if (value === undefined || (field.authored !== null && value === field.value)) return;
    return { kind: 'edit', request: { rule: rule.id, field: field.id, value, expected_model: model.model } };
}

async function editField(field: StageBreakpointField): Promise<string | undefined> {
    if (field.kind === 'choice' || field.kind === 'boolean') {
        return (await choose(field.label, field.choices.map(value => ({
            label: value, description: value === field.value ? 'Current' : undefined,
        }))))?.label;
    }
    if (field.kind === 'text') return await editText('Enter the authored value', field.value, undefined, field.label);
    const unit = field.id === 'MinRatio' || field.id === 'MaxRatio' ? 'an exact aspect ratio' : 'an exact value in logical pixels';
    const prompt = `Enter ${unit}${field.allowInfinity ? ' or Infinity' : ''}`;
    const infinity = (value: string) => value.trim().toLowerCase() === 'infinity';
    const input = await editText(prompt, field.value, text => {
        if (field.allowInfinity && infinity(text)) return;
        const value = Number(text);
        if (!text.trim() || !Number.isFinite(value)) {
            return field.allowInfinity ? 'Enter a finite number or Infinity.' : 'Enter a finite number.';
        }
        if (typeof field.minimum === 'number' && value < field.minimum) return `Enter at least ${field.minimum}.`;
    }, field.label);
    if (input === undefined) return;
    return field.allowInfinity && infinity(input) ? 'Infinity' : String(Number(input));
}
