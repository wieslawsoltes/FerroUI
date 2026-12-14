import { canvasThemeLabels, type PreviewFinding, type PreviewSourceBuffer, type Range, type Snapshot, type Source } from './protocol';
import type { KeyboardFocus, KeyboardInput } from './previewKeyboardProtocol';

export const stageThemeLabels = { ...canvasThemeLabels, inherit: 'Application theme' } as const;
export type StageTheme = keyof typeof stageThemeLabels;
export const stageDirectionLabels = { inherit: 'Inherited direction', left_to_right: 'Left to right', right_to_left: 'Right to left' } as const;
export interface StageTextSettings { locale?: string; scale_percent?: number }
export const stagePointerLabels = { automatic: 'Current device', touch: 'Touch', pen: 'Pen' } as const;
export type StagePointerProfile = keyof typeof stagePointerLabels;
export type StagePointerDevice = 'mouse' | 'touch' | 'pen';

export type StageImage = NonNullable<Snapshot['image']>;
export type PrototypeImage = StageImage & { animating?: boolean };
export interface StageDefinitionOptions {
    target_type: string | null;
    sample_content: string;
    width: number;
    height: number;
    sample_content_override?: boolean;
}
export type StageTemplateConsumer = { owner: SourceAnchor; property: string } & (
    { kind: 'assigned' } | { kind: 'included'; source_uri: string; key?: string | null });
export interface StageDefinitionTarget {
    kind: 'definition';
    anchor: SourceAnchor;
    options: StageDefinitionOptions;
    consumer?: StageTemplateConsumer;
}
export interface StageConfiguration {
    name: string;
    source_uri: string;
    target: { kind: 'document' } | StageDefinitionTarget;
    environment: { width: number; height: number; theme: StageTheme; flow_direction: keyof typeof stageDirectionLabels };
    text?: StageTextSettings;
    pointer_input?: StagePointerProfile;
    layout: 'fixed' | 'size_that_fits' | 'fixed_width' | 'fixed_height';
    design_time_data: boolean;
    design_fixture?: string;
    states: StageState[];
    pinned: boolean;
    auto_update: boolean;
    mode: 'select' | 'live';
}
export interface StageInfo {
    id: number;
    epoch: number;
    configuration: StageConfiguration;
    status: { state: string; message?: string };
    layout_size: { width: number; height: number };
    rendered_revision: number | null;
    camera?: StageCamera;
    camera_revision?: number;
}
export interface StageCamera { zoom_percent: number | null; x: number; y: number }
export const fitStageCamera: StageCamera = { zoom_percent: null, x: 0, y: 0 };
export interface StageManifest {
    version: number;
    stages: StageConfiguration[];
    active: number | null;
    prototype?: PrototypeGraph;
    prototype_transitions?: PrototypeLinkTransition[];
}
export const prototypeEffects = {
    dissolve: 'Dissolve', slide_left: 'Slide left', slide_right: 'Slide right', slide_up: 'Slide up', slide_down: 'Slide down',
} as const;
export type PrototypeEasing = 'linear' | 'ease_in' | 'ease_out' | 'ease_in_out';
export type PrototypeTransition = { effect: keyof typeof prototypeEffects; duration_ms: number; easing?: PrototypeEasing };
export type PrototypeLinkTransition = { link: number; transition: PrototypeTransition };
export type OverlayOptions = { placement: { kind: string; x?: number; y?: number }; dim_background: boolean; dismiss_on_outside: boolean };
export type PrototypeAction = { kind: 'navigate'; stage: number } | { kind: 'back' | 'close_overlay' }
    | { kind: 'open_overlay' | 'swap_overlay'; stage: number; options: OverlayOptions };
export interface PrototypeGraph {
    flows: Array<{ name: string; start: number }>;
    links: Array<{ name: string; source: number; trigger: unknown; action: PrototypeAction }>;
}
export interface PrototypeHotspot { stage: number; label: string; anchor: unknown; uri?: string; range?: Range | null }
export type PrototypeEdit = { kind: 'flow'; index?: number }
    | { kind: 'interaction'; index?: number; source?: number; destination?: number };
export interface PrototypeScene {
    flow: string;
    screen: number;
    current: number;
    overlays: Array<{ stage: number; options: OverlayOptions }>;
    can_go_back: boolean;
    frame?: number;
    links?: number[];
    diagnostics?: string[];
    animating?: boolean;
}
export type PrototypeCommand = { action: 'start'; flow: string; reducedMotion?: boolean } | { action: 'activate'; link: number }
    | { action: 'setReducedMotion'; reducedMotion: boolean }
    | { action: 'back' | 'closeOverlay' | 'restart' | 'stop' };
export interface StageModel {
    epoch: number;
    manifest: StageManifest;
    stages: StageInfo[];
    prototype: PrototypeScene | null;
    dependencies?: string[];
    keyboardInput?: boolean;
    pointerInput?: boolean;
    availableThemes?: StageTheme[];
    textEnvironment?: boolean;
    prototypeTransitions?: boolean;
    comparisonSizes?: StageMatrixSize[];
    definitionStageCapture?: boolean;
    breakpoints?: boolean;
    sourceComparison?: boolean;
    stageArrangement?: boolean;
    cameraZooms?: number[];
}
export interface StageTarget { id: number; epoch: number }
export interface StageMove { target: StageTarget; index: number }
export interface StageAccessibleNode {
    runtime_id: number;
    depth: number;
    control: string;
    name: string;
    role: string;
    control_element: boolean;
    enabled: boolean;
    offscreen: boolean;
    range: Range | null;
}
export interface StageChecks {
    uri: string;
    findings: (PreviewFinding & { range: Range | null })[];
    accessibility?: { tree: StageAccessibleNode[]; tab_order: StageAccessibleNode[]; truncated: boolean };
}
export interface SourceAnchor { path: { namespace: string; type_name: string; name: string | null; key: string | null }[] }
export interface StageState { owner: SourceAnchor; group: string; state: string }
export interface StageStateOptions { owner: SourceAnchor; owner_name: string; group: string; states: string[] }
export interface StageMatrixSize { name: string; width: number; height: number }
export interface StageMatrix {
    sizes?: StageMatrixSize[];
    sample_sizes?: StageMatrixSize[];
    sample_contents?: { name: string; content: string }[];
    design_fixtures?: string[];
    themes?: StageTheme[];
    directions?: Array<keyof typeof stageDirectionLabels>;
    design_time_data?: boolean[];
    state_groups?: Array<{ owner: SourceAnchor; group: string; states: string[] }>;
}
export type StageComparison = { kind: 'preset'; preset: 'sizes' | 'themes' | 'orientations' | 'directions' }
    | { kind: 'matrix'; matrix: StageMatrix };
export interface StageComparisonRequest { base: StageTarget; comparison: StageComparison }
export interface StageComparisonPlan { epoch: number; available: number; configurations: StageConfiguration[] }
export interface StageSourceComparisonRequest { workspace: string; path: string; reference: string; current: string }
export interface StageSourceComparison {
    path: string;
    reference: string;
    commit: string;
    previous: string | null;
    current: string;
}
export interface StagePointer extends StageTarget { x: number; y: number }
export interface StageContact {
    contact: number;
    phase: 'down' | 'move' | 'up' | 'cancel';
    device: StagePointerDevice;
    x: number;
    y: number;
    pressure?: number;
    tiltX?: number;
    tiltY?: number;
    twist?: number;
}
export interface StagePointerInput extends StageTarget { input: StageContact }
export type StageInput = KeyboardInput;
export interface StageKeyboard extends StageTarget { input: StageInput }
export type StageFocus = KeyboardFocus;
export type PrototypeInput = { kind: 'keyboard'; input: StageInput } | { kind: 'pointer'; input: StageContact };
export interface PrototypeInputResult { scene: PrototypeScene | null; focus: StageFocus | null }
export interface StagePick { range?: Range; uri?: string; interacted?: boolean; prototype?: PrototypeScene }
interface AddStage { action: 'add'; name: string; width: number; height: number; dark: boolean; epoch: number }
type ExistingStageChange = (
    { action: 'remove' | 'refresh'; id: number }
    | { action: 'update'; id: number; configuration: StageConfiguration }
    | { action: 'duplicate'; target: StageTarget }
    | ({ action: 'move' } & StageMove)
    | ({ action: 'compare' } & StageComparisonRequest)
    | { action: 'setPrototype'; graph: PrototypeGraph; transitions?: PrototypeLinkTransition[] }) & { epoch: number };
export type StageChange = ExistingStageChange | (AddStage & { sourcePath?: string })
    | { action: 'camera'; epoch: number; target: StageTarget; camera: StageCamera }
    | { action: 'restore'; epoch: number; manifest: StageManifest };
export type StageDocument = Source & { workspaceRoot?: string };
export type DefinitionStageAddition = { action: 'addDefinition'; epoch: number; configuration: StageConfiguration };
export type NativeStageChange = ExistingStageChange | (AddStage & { source?: StageDocument; localSources?: PreviewSourceBuffer[] })
    | (DefinitionStageAddition & { sources: StageDocument[]; localSources?: PreviewSourceBuffer[] });
export type FromStages = { type: 'ready' | 'add' | 'saveManifest' | 'loadManifest' }
    | ({ type: 'pointer' } & StagePointer) | ({ type: 'checks' } & StageTarget)
    | ({ type: 'keyboard' } & StageKeyboard)
    | ({ type: 'contact' } & StagePointerInput)
    | ({ type: 'chooseStageZoom' } & StageTarget)
    | ({ type: 'stageScroll'; camera: StageCamera; revision: number } & StageTarget)
    | { type: 'edit'; epoch: number; id: number; field: 'name' | 'environment' | 'mode' | 'layout' | 'pause'
        | 'refresh' | 'remove' | 'export' | 'designData' | 'state' | 'compare' | 'compareSource' | 'breakpoints' | 'templateSample'
        | 'duplicate' | 'moveEarlier' | 'moveLater' };
export type StagesRequest = FromStages | { type: 'prototype'; command?: PrototypeCommand; frame?: number }
    | ({ type: 'moveStage'; epoch: number } & StageMove)
    | { type: 'prototypeMotionPreference'; reduced: boolean }
    | { type: 'prototypeInput'; frame: number; input: PrototypeInput }
    | { type: 'editPrototype'; epoch: number; edit: PrototypeEdit }
    | { type: 'revealTrigger'; epoch: number; index: number };
export type ToStages = { type: 'model'; model: StageModel; uri: string }
    | ({ type: 'image'; image: StageImage } & StageTarget) | { type: 'status'; message: string }
    | ({ type: 'keyboardFocus'; focus: StageFocus | null } & StageTarget)
    | ({ type: 'stageCamera'; camera: StageCamera; revision: number } & StageTarget)
    | { type: 'inputUnavailable' }
    | { type: 'prototype'; scene: PrototypeScene | null }
    | { type: 'prototypeImage'; frame: number; image: PrototypeImage }
    | { type: 'prototypeFocus'; frame: number; focus: StageFocus | null };
