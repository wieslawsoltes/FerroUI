import type { LayerChange, LayerViewState, LayerViewsState } from './layerViews';
import type { ArrangementLayout, ArrangementRequest, ArrangementResponse } from './arrangementProtocol';
import type { CanvasGuidesState, CanvasSnapInput, GuideEdit, SnapLine } from './canvasGuidesProtocol';
import type { CanvasTextRequest, CanvasTextResponse } from './canvasTextProtocol';
import type { DropLanding } from './dropLandingProtocol';
import type { FlowLayoutRequest, FlowLayoutResponse } from './flowLayoutProtocol';
import type { ScrollLayoutRequest, ScrollLayoutResponse } from './scrollLayoutProtocol';
import type { SelectionNavigationRequest } from './selectionNavigationProtocol';
import type { SizingRequest, SizingResponse } from './sizingProtocol';
import type { SpacingRequest, SpacingResponse } from './spacingProtocol';
import type { GridCellRequest, GridCellResponse } from './gridCellsProtocol';
import type { GridTracksRequest, GridTracksResponse } from './gridTracksProtocol';
import type { MarqueeRequest } from './marqueeProtocol';
import type { GuideViewsState } from './guideViews';
import type { KeyframeLocation, TimelinePreviewPose, TimelinePreviewRange, TimelineTargetOverrides } from './timelineProtocol';
import type { NativeTransitionPosition } from './stateTransitionProtocol';
import type { LayoutReview, LayoutReviewDismiss, LayoutReviewResult } from './layoutReviewProtocol';

export interface Position { line: number; character: number }
export interface Range { start: Position; end: Position }
export interface TextEdit { range: Range; newText: string }
export interface EditResult {
    edits: TextEdit[];
    selection: Range | null;
    moduleEdit?: { uri: string; edits: TextEdit[]; version?: number };
    timelinePose?: TimelinePreviewPose;
    timelineProgramKey?: string;
    timelineKeys?: KeyframeLocation[];
    retainedSelection?: Range[];
    layerChange?: LayerChange;
}
export interface PreviewFinding {
    node: number;
    control: string;
    name: string | null;
    code: string;
    message: string;
    summary?: string;
    property?: string;
    range?: Range | null;
    overflow?: { boundary: string; left: number; top: number; right: number; bottom: number };
}
export type Language = 'xaml' | 'rust';

export interface Source {
    language: Language;
    uri: string;
    source: string;
    caret: Position;
    project?: number;
}
export interface PreviewSourceBuffer { uri: string; source: string | null }
export const canvasThemeLabels = { light: 'Light', dark: 'Dark', high_contrast: 'High contrast' } as const;
export type CanvasTheme = keyof typeof canvasThemeLabels;
export interface Viewport { width: number; height: number; dark: boolean; theme?: 'high_contrast' }

export function viewportTheme(viewport: Viewport): CanvasTheme {
    return viewport.theme ?? (viewport.dark ? 'dark' : 'light');
}

export function withViewportTheme(viewport: Viewport, theme: CanvasTheme): Viewport {
    return { ...viewport, dark: theme !== 'light', theme: theme === 'high_contrast' ? theme : undefined };
}
export interface DesignDataPresentation { enabled: boolean; fixture?: string }
export const DEFAULT_VIEWPORT: Viewport = { width: 800, height: 520, dark: false };
export const MIN_VIEWPORT_SIZE = 64;
export const MAX_VIEWPORT_SIZE = 1536;
export interface DesignerViewState {
    version: 1;
    uri: string;
    caret: Position;
    viewport: Viewport;
    designData?: DesignDataPresentation;
    layerViews?: LayerViewsState;
    guideViews?: GuideViewsState;
}
export function isViewport(value: unknown): value is Viewport {
    if (!value || typeof value !== 'object') return false;
    const { width, height, dark, theme } = value as Partial<Viewport>;
    const validSize = (size: unknown): boolean => typeof size === 'number' && Number.isInteger(size)
        && size >= MIN_VIEWPORT_SIZE && size <= MAX_VIEWPORT_SIZE;
    return validSize(width) && validSize(height) && typeof dark === 'boolean'
        && (theme === undefined || (theme === 'high_contrast' && dark));
}
export interface Bounds { x: number; y: number; width: number; height: number }
export type RuntimeTreeMode = 'visual' | 'logical' | 'combined';
export type OutlineMode = 'source' | RuntimeTreeMode;
export interface RuntimeRow {
    inspector_id: number;
    source_id: number | null;
    parent: number | null;
    type: string;
    name: string | null;
    bounds: Bounds | null;
    visual: boolean;
    logical: boolean;
    logical_parent: number | null;
}
export interface Property { name: string; value: string; editable: boolean }
export interface PropertyComponents {
    labels: string[];
    values: number[] | null;
    relative: boolean;
    percent: boolean;
    linkable: boolean;
}
export interface PropertyField {
    name: string;
    group: string;
    kind: 'boolean' | 'number' | 'enum' | 'color' | 'thickness' | 'object' | 'text';
    options: string[];
    authored: string | null;
    effective: string | null;
    origin: string | null;
    range: Range | null;
    editable: boolean;
    canReset: boolean;
    canBind?: boolean;
    canPromote?: boolean;
    canEditBrush?: boolean;
    canRecord?: boolean;
    canTrace?: boolean;
    canvasText?: string;
    mixed?: boolean;
    components?: PropertyComponents;
}
export interface EventField {
    name: string;
    argumentType: string;
    handler: string | null;
    range: Range | null;
    editable: boolean;
}
export interface ResourceRow {
    id: number;
    name: string;
    key?: string | null;
    typeName: string;
    scope: string;
    range: Range;
    usages: number;
    visible: boolean;
    properties: string[];
}
export type DetailsView = 'events' | 'resources';
export type DesignerView = 'canvas' | 'outline' | 'properties' | 'toolbox' | DetailsView | 'assets' | 'studio' | 'timeline' | 'data' | 'library' | 'columns' | 'styles' | 'behaviors';
export interface DetailsState {
    frame?: FrameTarget;
    target?: NodeTarget;
    language?: Language;
    label?: string;
    events?: EventField[];
    codeBehind?: boolean;
    commandBinding?: boolean;
    reviewResources?: boolean;
    resources?: ResourceRow[];
    message?: string;
}
export type FromDetails = { type: 'ready' }
    | { type: 'reveal'; frame: FrameTarget; range: Range }
    | { type: 'extractDictionary'; request: number; frame: FrameTarget; resource: number }
    | { type: 'renameResource'; request: number; frame: FrameTarget; range: Range }
    | { type: 'moveResource'; request: number; frame: FrameTarget; range: Range }
    | { type: 'commandBinding'; request: number; target: NodeTarget }
    | { type: 'handler'; request: number; target: NodeTarget; event: string; action: 'create' | 'reveal'; range?: Range }
    | { type: 'edit'; request: number; target: NodeTarget; operation: NodeOperation };
export type ToDetails = { type: 'state'; state: DetailsState }
    | { type: 'edit'; request: number; error?: string };
export type InspectionTarget = { type: 'source'; node: number } | { type: 'selection'; nodes: number[] } | { type: 'runtime'; id: number };
export type PropertyTraceTarget = Exclude<InspectionTarget, { type: 'selection' }>;
export interface Inspection {
    properties: PropertyField[];
    events: EventField[];
    itemTemplates?: boolean;
    controlTemplate?: boolean;
    rustCommandBinding?: boolean;
}
export interface OutlineNode {
    id: number;
    parent: number | null;
    label: string;
    name: string | null;
    range: Range;
    nameRange: Range;
    layerStart?: number;
    bounds: Bounds | null;
    properties: Property[];
    addableProperties: string[];
    canInsert: boolean;
    canRemove: boolean;
    canMove: boolean;
    canSetImageSource?: boolean;
    imageSourceProperties?: string[];
    selectable?: boolean;
}

export function imageSourceProperties(node: OutlineNode | undefined): readonly string[] {
    return node?.imageSourceProperties ?? (node?.canSetImageSource ? ['Source'] : []);
}
export interface DefinitionPreviewInfo { title: string; kind: string; stageable: boolean }
export interface Snapshot {
    nodes: OutlineNode[];
    blocks: Range[];
    activeBlock: Range | null;
    counterpart: { source: string | null; editable: boolean; reason: string | null };
    image: { png: string; width: number; height: number } | null;
    renderError: string | null;
    notices: string[];
    dependencies?: string[];
    projectAssets?: Asset[];
    mappedRustAnimations?: boolean;
    rustAnimationOwners?: number[];
    timelinePose?: TimelinePreviewPose;
    definitionScope?: number;
    definitionInfo?: DefinitionPreviewInfo;
    definitionSelection?: number[];
    layerView?: LayerViewState;
    rustTemplate?: import('./itemTemplateLabels').TemplateProperty;
}
export type NodeOperation =
    | { type: 'setProperty'; node: number; name: string; value: string }
    | { type: 'resetProperty'; node: number; name: string }
    | { type: 'setEvent'; node: number; name: string; value: string | null }
    | { type: 'applyResource'; frame: number; node: number; resource: number; property: string; dynamic: boolean }
    | { type: 'removeNode'; node: number };
export type Operation = NodeOperation | { type: 'applyCounterpart'; source: string }
    | { type: 'apply'; label: string; edits: object[] }
    | { type: 'place'; frame: number; placement: Placement }
    | ({ type: 'resize'; frame: number } & ResizeGesture);
export interface ResizeGesture { node: number; handle: number; dx: number; dy: number; snap?: CanvasSnapInput }

// Node IDs and tokens are local to a designer session.
export interface FrameTarget { session: number; token: number }
export interface NodeTarget extends FrameTarget { node: number; selection?: number[] }
export interface PropertiesState {
    session?: number;
    target?: NodeTarget;
    node?: OutlineNode;
    message?: string;
    runtime?: RuntimeRow;
    frame?: FrameTarget;
    fields?: PropertyField[];
    itemTemplates?: boolean;
    controlTemplate?: boolean;
    propertyTrace?: boolean;
    selectionCount?: number;
    recordingTime?: number;
}
export type PropertyAuthoring =
    | { action: 'binding' | 'promoteResource' | 'brush'; property: string }
    | { action: 'itemTemplate' }
    | { action: 'controlTemplate' };
export type FromProperties = { type: 'ready' }
    | { type: 'toolbox' }
    | { type: 'reveal'; frame: FrameTarget; range: Range }
    | { type: 'trace'; frame: FrameTarget; target: PropertyTraceTarget; property: string }
    | { type: 'author'; authoring: PropertyAuthoring; request: number; target: NodeTarget }
    | { type: 'edit'; request: number; target: NodeTarget; operation: NodeOperation };
export type ToProperties = { type: 'state'; state: PropertiesState }
    | { type: 'edit'; request: number; error?: string };

export interface Asset { id: string; title: string; category: string; description: string; icon: string; rust: boolean }
export interface PublishedAsset { address: string; assembly: string; key: string; sourceRoot?: string }
export interface PublishedAssetInput { uri: string; raster: boolean }
export interface ProjectAsset {
    id: string;
    label: string;
    path: string;
    kind: string;
    relative: string;
    thumbnail: boolean;
    source?: string;
    published?: boolean;
    movable?: boolean;
}
export interface AssetsState {
    frame?: FrameTarget;
    folder?: string;
    assets: ProjectAsset[];
    canInsert: boolean;
    imageTarget?: NodeTarget;
    message?: string;
}
export type FromAssets = { type: 'ready' } | DragMessage
    | { type: 'preview' | 'open' | 'copy' | 'move'; id: string }
    | { type: 'setImageSource'; target: NodeTarget; id: string }
    | { type: 'insert'; frame: FrameTarget; id: string; choosePlacement?: true | 'destination' };
export type ToAssets = DragUpdate | { type: 'state'; state: AssetsState }
    | { type: 'thumbnail'; id: string; uri?: string }
    | { type: 'assetStatus'; message?: string; error?: boolean };
export interface Point { x: number; y: number }
export type DragOrigin = { type: 'asset'; control: string } | { type: 'node'; node: number; grab?: Point }
    | { type: 'nodes'; nodes: number[]; anchor: number; grab?: Point }
    | { type: 'image'; source: string; asset?: string };
export type OutlinePosition = 'before' | 'inside' | 'after';
export type DropTarget = { type: 'canvas'; snap?: CanvasSnapInput } & Point | { type: 'outline'; node: number; position: OutlinePosition };
export interface Placement { origin: DragOrigin; target: DropTarget }
export interface DropHint { bounds: Bounds | null; description: string; snapLines?: SnapLine[]; landing?: DropLanding }
export interface DragPointer { pointerId: number; pointerType: string }
export interface DragGesture extends DragPointer { id: string; frame: FrameTarget; origin: DragOrigin }
export type DragStartGesture = Omit<DragGesture, 'origin'> & { origin: Exclude<DragOrigin, { type: 'nodes' }> };
export type DragMessage = { type: 'beginDrag'; gesture: DragStartGesture } | { type: 'endDrag'; id: string; reason: 'release' | 'cancel' }
    | { type: 'drop'; id: string; frame: FrameTarget; target: DropTarget }
    | { type: 'previewDrop'; id: string; frame: FrameTarget; target: DropTarget; sequence: number };
export type DragUpdate = { type: 'drag'; gesture: DragGesture } | { type: 'dragEnded'; id: string };
export type PlacementResult = { type: 'placement'; id: string; sequence: number; hint?: DropHint; error?: string };

export type OutlineRow = Omit<Pick<OutlineNode, 'id' | 'parent' | 'label' | 'name' | 'canMove' | 'canInsert'>, 'id' | 'parent'> & {
    id: string;
    parent: string | null;
    source?: number;
    runtime?: RuntimeRow;
};
export interface OutlineState {
    frame?: FrameTarget;
    session?: number;
    mode?: OutlineMode;
    nodes: OutlineRow[];
    selected?: string;
    selectedRows?: string[];
    authoredLayerEditsAvailable?: boolean;
    message?: string;
}
export interface ToolboxState { frame?: FrameTarget; assets: Asset[]; canInsert: boolean; message?: string }
export type FromOutline = { type: 'ready' } | DragMessage
    | { type: 'mode'; mode: OutlineMode }
    | { type: 'layout'; frame: FrameTarget }
    | { type: 'authoredLayers'; frame: FrameTarget; selection: number[] }
    | { type: 'moveSelection'; frame: FrameTarget; selection: number[] }
    | { type: 'select'; frame: FrameTarget; id: string; openSource: boolean; extend?: boolean }
    | { type: 'reorder'; frame: FrameTarget; origin: Extract<DragOrigin, { type: 'node' | 'nodes' }>; anchor: number; position: 'before' | 'after' };
export type ToOutline = { type: 'state'; state: OutlineState } | DragUpdate | PlacementResult | { type: 'edit'; error?: string };
export type FromToolbox = { type: 'ready' } | DragMessage
    | { type: 'insert'; frame: FrameTarget; control: string; choosePlacement?: true | 'destination' };
export type ToToolbox = DragUpdate | { type: 'state'; state: ToolboxState } | { type: 'edit'; error?: string };

export type CanvasNode = Pick<OutlineNode, 'id' | 'label' | 'name' | 'bounds' | 'canMove'>
    & { selectable?: boolean; flowLayout?: boolean; scrollLayout?: boolean; arrangementParent?: number;
        arrangementLayout?: ArrangementLayout; unwrapCandidate?: boolean };
export interface CanvasPresentation {
    image: NonNullable<Snapshot['image']>;
    nodes: Array<{ id: number; bounds: Bounds | null; canInsert: boolean; canMove: boolean; selectable: boolean }>;
    notices: string[];
    selection: number[];
    definitionScope?: number | null;
    definitionInfo?: DefinitionPreviewInfo | null;
    layerView?: LayerViewState;
    timelinePosition?: { time: number; elapsed?: number; all?: boolean; completed?: boolean; playing: boolean;
        pose?: TimelinePreviewPose | null; previewRange?: TimelinePreviewRange | null };
    timelineTargets?: TimelineTargetOverrides;
    transitionPosition?: NativeTransitionPosition;
    openDefinition?: import('./includedTemplate').IncludedTemplatePreview | import('./stylesProtocol').StyleNavigation;
    openRustTemplate?: RustTemplateNavigation;
    navigationSession?: number;
    returnToConsumer?: string;
}
export interface RustTemplateNavigation {
    property: import('./itemTemplateLabels').TemplateProperty;
    range: Range;
    uri?: string;
}

export type DefinitionNavigation = NonNullable<CanvasPresentation['openDefinition']>
    | (RustTemplateNavigation & { uri: string })
    | string;
export type StudioPresentation = Omit<CanvasPresentation, 'image' | 'nodes' | 'notices' | 'selection' | 'layerView'>;
export type CanvasSnapshot = Omit<Snapshot, 'nodes'> & { nodes: CanvasNode[]; interactive?: boolean;
    keyboardScope?: number; focusOrderAvailable?: boolean; spacingAvailable?: boolean; gridCellsAvailable?: boolean;
    definitionStageCapture?: boolean; layoutSamplesAvailable?: boolean;
    wrapAvailable?: boolean; unwrapAvailable?: boolean; keepCanvasUnwrapAvailable?: boolean; panelConversionAvailable?: boolean;
    highContrastTheme?: boolean; layerNavigationAvailable?: boolean; authoredLayerEditsAvailable?: boolean; sizingAvailable?: boolean;
    flowLayoutAvailable?: boolean; flowLayoutReviewAvailable?: boolean; scrollLayoutAvailable?: boolean; arrangementAvailable?: boolean;
    arrangementOperationsAvailable?: boolean; arrangementStackAvailable?: boolean };
export interface CanvasFocusOrder {
    badges: { node: number; group: number; rank: number; label: string; bounds: Bounds; groupEntry: boolean }[];
    links: [number, number][];
    labels: { node: number; target: number; label: string; from: Point; to: Point }[];
}
export type CanvasMode = 'select' | 'interact';
export type CanvasInteraction =
    | ({ kind: 'click' } & Point)
    | ({ kind: 'scroll'; dx: number; dy: number } & Point)
    | { kind: 'text'; text: string }
    | { kind: 'key'; key: string };
export interface CanvasAction {
    tab?: 'preview' | 'counterpart';
    mode?: CanvasMode;
    zoom?: 'fit' | 'fit_selection' | 'actual';
    scale?: number;
    pan_x?: number;
    pan_y?: number;
    pan_tool?: boolean;
    focus_order?: boolean;
    spacing_helpers?: boolean;
    grid_tracks?: boolean;
    grid_cells?: boolean;
    marquee?: boolean;
}
export interface CanvasState {
    tab: 'preview' | 'counterpart';
    mode: CanvasMode;
    scale: number;
    fit: boolean;
    scrollX: number;
    scrollY: number;
    panTool: boolean;
    focusOrder: boolean;
    spacingHelpers: boolean;
    gridTracks?: boolean;
    gridCells?: boolean;
    marquee?: boolean;
}
export type CanvasKeyboardRequest = import('./previewKeyboardProtocol').PreviewKeyboardRequest & { token: number };

export type FromDesigner = DragMessage | SpacingRequest | GridTracksRequest | GridCellRequest | MarqueeRequest | CanvasTextRequest
    | SelectionNavigationRequest | CanvasKeyboardRequest | SizingRequest | FlowLayoutRequest | ScrollLayoutRequest | ArrangementRequest | LayoutReviewResult
    | { type: 'ready' | 'refresh' }
    | { type: 'dock'; view: Exclude<DesignerView, 'canvas'> }
    | { type: 'viewport'; viewport: Viewport }
    | { type: 'canvasResult'; request: number; state?: CanvasState; error?: string }
    | { type: 'focusOrder'; token: number }
    | { type: 'wrapSelection'; token: number }
    | { type: 'unwrapSelection'; token: number }
    | { type: 'compareLayout'; token: number }
    | { type: 'convertPanel'; token: number }
    | { type: 'authoredLayers'; token: number; selection: number[] }
    | { type: 'leaveDefinition'; token: number }
    | { type: 'pinDefinition'; token: number }
    | { type: 'guideEdit'; frame: FrameTarget; epoch: number; edit: GuideEdit; request: number }
    | { type: 'block'; token: number; index: number }
    | { type: 'select'; token: number; id: number; openSource: boolean; extend?: boolean }
    | { type: 'interaction'; token: number; action: CanvasInteraction }
    | ({ type: 'resize'; token: number } & ResizeGesture)
    | ({ type: 'previewResize'; frame: FrameTarget; request: number } & ResizeGesture)
    | { type: 'apply'; token: number; source: string };

export type ToDesigner = DragUpdate | PlacementResult | SpacingResponse | GridTracksResponse | GridCellResponse | LayoutReview | LayoutReviewDismiss
    | CanvasTextResponse | SizingResponse | FlowLayoutResponse | ScrollLayoutResponse | ArrangementResponse
    | import('./previewKeyboardProtocol').PreviewKeyboardResult
    | { type: 'viewState'; state: DesignerViewState }
    | { type: 'recording'; time?: number }
    | { type: 'canvasAction'; request: number; action: CanvasAction }
    | { type: 'pending'; keyboardScope?: number }
    | { type: 'releaseKeyboard' }
    | { type: 'snapshot'; frame: FrameTarget; sourceKey: string; snapshot: CanvasSnapshot; viewport: Viewport; selected: number | undefined; selection?: number[]; runtime?: RuntimeRow; guides?: CanvasGuidesState }
    | { type: 'guides'; state: CanvasGuidesState }
    | { type: 'guideResult'; frame: FrameTarget; request: number; selected?: number | null; error?: string }
    | { type: 'resizeHint'; request: number; preview?: ResizeGesture & { bounds?: Bounds; snapLines: SnapLine[] } }
    | { type: 'error'; message: string }
    | { type: 'selection'; token: number; selected: number | undefined; selection?: number[]; runtime?: RuntimeRow }
    | { type: 'focusOrder'; token: number; overlay?: CanvasFocusOrder; error?: string }
    | { type: 'edit'; error?: string };

export function errorMessage(error: unknown): string {
    return error instanceof Error ? error.message : String(error);
}
