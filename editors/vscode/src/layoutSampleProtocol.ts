import type { Bounds, Range } from './protocol';
import type { RuntimeSource } from './runtimeProtocol';
import type { SourceAnchor, StageConfiguration, StageTarget } from './stagesProtocol';

export interface LayoutPropertySample {
    name: string;
    value: string;
    origin?: { kind: string; label: string; priority: string; binding: boolean };
}

export interface LayoutSample {
    viewport: { width: number; height: number };
    border: Bounds;
    content: Bounds;
    padding: Bounds;
    margin: Bounds;
    visible: boolean;
    properties: LayoutPropertySample[];
}

interface AcceptedLayoutSource {
    source_uri: string;
    source_revision: string;
    projected_revision: string;
    active_block?: Range | null;
    sample: LayoutSample;
}

export interface DesignLayoutSample extends AcceptedLayoutSource {
    frame: number;
    node: number;
    anchor: SourceAnchor;
}

export interface StageLayoutSample extends AcceptedLayoutSource, StageTarget {
    configuration: StageConfiguration;
    rendered_revision: number;
}

export interface HostedLayoutSample extends AcceptedLayoutSource {
    revision: number;
    sequence: number;
}

export interface RuntimeLayoutSample {
    node_id: number;
    window_id: number;
    type: string;
    source: RuntimeSource | null;
    sample: LayoutSample;
}

export interface LayoutSampleComparison {
    label: string;
    design: DesignLayoutSample;
    reference: {
        kind: 'stage' | 'hosted' | 'runtime';
        label: string;
        detail?: string;
        sample: LayoutSample;
    };
}
