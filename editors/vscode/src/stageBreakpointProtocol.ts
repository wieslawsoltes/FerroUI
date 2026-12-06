import type { Range, TextEdit } from './protocol';
import type { StageMatrixSize, StageTarget } from './stagesProtocol';

export interface StageBreakpointSource { uri: string; range: Range }

export interface StageBreakpointField {
    id: string;
    label: string;
    kind: 'number' | 'text' | 'boolean' | 'choice';
    value: string;
    authored: string | null;
    minimum: number | null;
    allowInfinity: boolean;
    choices: string[];
    reason: string | null;
    source: StageBreakpointSource | null;
    probes: StageMatrixSize[];
    probeReason: string | null;
}

interface BreakpointSize { width: number; height: number }

export interface StageBreakpointOverride {
    id: string;
    label: string;
    authored: string | null;
    value?: string | null;
    kind?: 'number' | 'boolean' | 'text';
    choices?: string[];
    active?: boolean;
    effective: string | null;
    effectiveOrigin?: string | null;
    base: string | null;
    baseOrigin: string | null;
    source: StageBreakpointSource | null;
    reason: string | null;
}

export interface StageBreakpointRule {
    id: string;
    label: string;
    owner: string;
    kind: string;
    scope: 'viewport' | 'control';
    status: 'winning' | 'matching' | 'inactive' | 'unknown';
    condition: string;
    group: string | null;
    measured: BreakpointSize | null;
    classes: string[];
    settings: string[];
    source: StageBreakpointSource | null;
    fields: StageBreakpointField[];
    overrides?: StageBreakpointOverride[];
}

export interface StageBreakpointModel {
    model: string;
    uri: string;
    rules: StageBreakpointRule[];
    viewport: BreakpointSize;
    measured: BreakpointSize;
    fixture: string | null;
}

export interface StageBreakpointEdit extends StageTarget {
    rule: string;
    field: string;
    value: string;
    expected_model: string;
}

export interface StageBreakpointEditPlan { uri: string; sourceRevision: string; edits: TextEdit[] }
export interface StageBreakpointEditResult { uri: string; version: number; edits: number }
