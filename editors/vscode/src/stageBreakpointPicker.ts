import * as vscode from 'vscode';
import type {
    StageBreakpointEdit, StageBreakpointField, StageBreakpointModel, StageBreakpointOverride, StageBreakpointSource,
} from './stageBreakpointProtocol';
import type { StageComparison } from './stagesProtocol';
import { choose, editText } from './studioContext';

type BreakpointIntent =
    | { kind: 'reveal'; source: StageBreakpointSource }
    | { kind: 'edit'; request: Omit<StageBreakpointEdit, 'id' | 'epoch'> }
    | { kind: 'compare'; comparison: StageComparison };

type Action = vscode.QuickPickItem & (
    | { operation?: undefined }
    | { operation: 'reveal' }
    | { operation: 'revealOverride' }
    | { operation: 'edit' | 'compare'; field: StageBreakpointField }
    | { operation: 'override'; override: StageBreakpointOverride }
);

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
    if (rule.overrides?.length) {
        actions.push({ label: 'State property overrides', kind: vscode.QuickPickItemKind.Separator });
        actions.push(...rule.overrides.map(overrideAction));
        if (rule.overrides.some(override => override.source)) {
            actions.push({ label: '$(go-to-file) Reveal state setter…', operation: 'revealOverride' });
        }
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
    if (!action?.operation) return;
    if (action.operation === 'reveal') return rule.source ? { kind: 'reveal', source: rule.source } : undefined;
    if (action.operation === 'revealOverride') {
        const setters = (rule.overrides ?? []).flatMap(override => override.source
            ? [{ label: override.label, description: override.authored ?? undefined, source: override.source }]
            : []);
        const setter = await choose('Reveal state setter', setters);
        return setter ? { kind: 'reveal', source: setter.source } : undefined;
    }
    if (action.operation === 'override') {
        const { override } = action;
        if (override.reason) return revealProtected(override.reason, override.source);
        const initial = override.value ?? override.authored ?? '';
        const value = await editOverride(override, initial);
        if (value === undefined || value === initial) return;
        return { kind: 'edit', request: { rule: rule.id, field: override.id, value, expected_model: model.model } };
    }
    const { field } = action;
    if (action.operation === 'compare') {
        if (field.probeReason || !field.probes.length) {
            if (field.probeReason) void vscode.window.showInformationMessage(field.probeReason);
            return;
        }
        return { kind: 'compare', comparison: { kind: 'matrix', matrix: { sizes: field.probes } } };
    }
    if (field.reason) return revealProtected(field.reason, field.source);
    const value = await editField(field);
    if (value === undefined || (field.authored !== null && value === field.value)) return;
    return { kind: 'edit', request: { rule: rule.id, field: field.id, value, expected_model: model.model } };
}

function overrideAction(override: StageBreakpointOverride): Action {
    const authored = displayValue(override.authored);
    const effective = displayValue(override.effective, override.effectiveOrigin);
    const base = displayValue(override.base, override.baseOrigin);
    return {
        label: `$(${override.reason ? 'lock' : 'edit'}) ${override.label}`,
        description: [override.active === undefined ? undefined : override.active ? 'Active' : 'Inactive',
            `Authored ${authored}`, `Effective ${effective}`].filter(Boolean).join(' · '),
        detail: [`Base ${base}`, override.reason].filter(Boolean).join(' · '),
        operation: 'override', override,
    };
}

function displayValue(value: string | null, origin?: string | null): string {
    const label = value === '' ? 'empty string' : value ?? 'unavailable';
    return origin ? `${label} (${origin})` : label;
}

async function revealProtected(reason: string, source: StageBreakpointSource | null): Promise<BreakpointIntent | undefined> {
    if (!source) {
        void vscode.window.showInformationMessage(reason);
        return;
    }
    if (await vscode.window.showInformationMessage(reason, 'Reveal Source')) return { kind: 'reveal', source };
}

async function editOverride(override: StageBreakpointOverride, initial: string): Promise<string | undefined> {
    const choices = override.choices ?? (override.kind === 'boolean' ? ['True', 'False'] : []);
    if (choices.length) {
        return (await choose(override.label, choices.map(value => ({
            label: value, description: value === initial ? 'Authored' : undefined,
        }))))?.label;
    }
    return await editText(override.kind === 'number' ? 'Enter a XAML number' : 'Enter a XAML literal',
        initial, undefined, override.label);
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
