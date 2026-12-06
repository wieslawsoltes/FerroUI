import type { CanvasAction, CanvasSnapshot, DesignerViewState, FrameTarget, FromDesigner, RuntimeRow, ToDesigner } from '../src/protocol';
import { arrangementTarget } from '../src/arrangementProtocol';
import { isPanelConversionCandidate } from '../src/panelConversionProtocol';
import type { PreviewKeyboardResult } from '../src/previewKeyboardProtocol';
import { templateLabels } from '../src/itemTemplateLabels';
import { Artboard } from './artboard';
import { canvasArrangement } from './canvasArrangement';
import { CanvasDrag } from './canvasDrag';
import { ResizeHandles } from './resizeHandles';
import { ResizeSnapHints } from './resizeSnapHints';
import { CanvasInput } from './canvasInput';
import { canvasFlowLayout } from './canvasFlowLayout';
import { canvasScrollLayout } from './canvasScrollLayout';
import { CanvasGuides } from './canvasGuides';
import { CanvasMarquee } from './canvasMarquee';
import { canvasSizing } from './canvasSizing';
import { CanvasText } from './canvasText';
import { CanvasViewport } from './canvasViewport';
import { Counterpart } from './counterpart';
import { DefinitionBreadcrumb } from './definitionBreadcrumb';
import { anchorPopover, element } from './dom';
import { FocusOverlay } from './focusOverlay';
import { GridCellsOverlay } from './gridCellsOverlay';
import { GridTracksOverlay } from './gridTracksOverlay';
import { SpacingOverlay } from './spacingOverlay';
import { PreviewInteraction } from './previewInteraction';
import { QueuedPreviewKeyboard } from './queuedPreviewKeyboard';
import { SelectionNavigation } from './selectionNavigation';
import { LayoutReviewDialog } from './layoutReview';
import { ViewportMenu } from './viewportMenu';

declare function acquireVsCodeApi(): { postMessage(message: FromDesigner): void; setState(state: DesignerViewState): void };
const vscode = acquireVsCodeApi();
const status = element('status');
const preview = element('preview');
const blocks = element<HTMLSelectElement>('blocks');
const previewTab = element('preview-tab');
const sourceTab = element('source-tab');
const zoomMenu = element('zoom-menu');
const zoomOut = element<HTMLButtonElement>('zoom-out');
const zoomIn = element<HTMLButtonElement>('zoom-in');
const zoomButton = element<HTMLButtonElement>('zoom-button');
const zoomValue = element('zoom-value');
const fitSelection = element<HTMLButtonElement>('fit-selection');
const selectionLabel = element<HTMLButtonElement>('selection-label');
const selectionActions = element('selection-actions');
const authoredLayers = element<HTMLButtonElement>('canvas-authored-layers');
const actionsMenu = element('actions-menu');
const wrapSelection = element<HTMLButtonElement>('menu-wrap-selection');
const unwrapSelection = element<HTMLButtonElement>('menu-unwrap-selection');
const compareLayout = element<HTMLButtonElement>('menu-layout-comparison');
const convertPanel = element<HTMLButtonElement>('menu-convert-panel');
const selectedControl = element('selected-control');
const recording = element('canvas-recording');
const recordingValue = recording.querySelector('span:last-child')!;
const seconds = new Intl.NumberFormat(undefined, { maximumFractionDigits: 3 });
type SnapshotMessage = Extract<ToDesigner, { type: 'snapshot' }>;
let staged: SnapshotMessage | undefined;
const canvasActions: Extract<ToDesigner, { type: 'canvasAction' }>[] = [];
let snapshot: CanvasSnapshot | undefined;
let selected: number | undefined;
let selection: number[] = [];
let runtime: RuntimeRow | undefined;
let token = 0;
let acceptedFrame: FrameTarget | undefined;
let current = false;
let applying = false;
let sourceKey: string | undefined;
let editError: string | undefined;
let tab: 'preview' | 'counterpart' = 'preview';
let keyboardScope: number | undefined;
let keyboardReply: PreviewKeyboardResult | undefined;

const viewport = new CanvasViewport((fit, scale, hasImage) => {
    const percent = `${Math.round(scale * 100)}%`;
    zoomValue.textContent = fit ? 'Fit' : percent;
    zoomButton.title = fit ? `Fit to view · ${percent}` : `Canvas zoom · ${percent}`;
    zoomButton.disabled = !hasImage;
    zoomIn.disabled = !hasImage || scale >= 8;
    zoomOut.disabled = !hasImage || scale <= 0.125;
});
const definition = new DefinitionBreadcrumb(vscode.postMessage,
    () => (tab === 'preview' ? viewport.element : sourceTab).focus({ preventScroll: true }));
const input = new CanvasInput(viewport, reveal, stepSelection);
const artboard: Artboard = new Artboard(viewport, () => !input.panning && interaction.mode === 'select', select);
const marquee = new CanvasMarquee(artboard, () => input.panning, vscode.postMessage);
const selectionNavigation = new SelectionNavigation(viewport.element, vscode.postMessage);
const sizingEditor = canvasSizing(vscode.postMessage);
const flowEditor = canvasFlowLayout(vscode.postMessage, () => Boolean(snapshot?.flowLayoutReviewAvailable));
const scrollEditor = canvasScrollLayout(artboard, vscode.postMessage);
const arrangementEditor = canvasArrangement(artboard, vscode.postMessage);
const layoutReview = new LayoutReviewDialog(vscode.postMessage);
const canvasText = new CanvasText(artboard, () => input.panning, vscode.postMessage, error => {
    editError = error;
    showCurrentStatus();
});
const interaction = new PreviewInteraction(artboard, () => input.panning, action => {
    if (!current || applying) return;
    vscode.postMessage({ type: 'interaction', token, action });
    pauseCanvas(keyboardScope);
}, updateSelection);
const keyboard = new QueuedPreviewKeyboard(preview, previewTab, request => vscode.postMessage({ ...request, token }), error => {
    editError = error;
    showCurrentStatus();
});
element('viewport-button').before(keyboard.button);
const guides = new CanvasGuides(viewport, artboard, () => input.panning, vscode.postMessage, error => showStatus('error', error));
const captureSnap = () => guides.snapCapture;
const drag = new CanvasDrag(artboard, () => current && !applying && !input.panning && interaction.mode === 'select', vscode.postMessage, captureSnap);
const resizeHints = new ResizeSnapHints(vscode.postMessage);
const resize = new ResizeHandles(artboard, gesture => {
    if (current && !applying && !input.panning && interaction.mode === 'select') vscode.postMessage({ type: 'resize', token, ...gesture });
}, captureSnap, resizeHints);
const size = new ViewportMenu(viewport => vscode.postMessage({ type: 'viewport', viewport }));
const counterpart = new Counterpart(apply);
const focusOverlay = new FocusOverlay(token => vscode.postMessage({ type: 'focusOrder', token }), node => select(node, true));
const spacing = new SpacingOverlay(artboard, vscode.postMessage, error => {
    editError = error;
    showCurrentStatus();
});
const gridTracks = new GridTracksOverlay(artboard, vscode.postMessage, error => {
    editError = error;
    showCurrentStatus();
});
const gridCells = new GridCellsOverlay(artboard, vscode.postMessage, error => {
    editError = error;
    showCurrentStatus();
});
preview.addEventListener('pointerdown', clearEditError, true);
preview.addEventListener('keydown', clearEditError, true);

anchorPopover(zoomButton, zoomMenu);
zoomOut.addEventListener('click', () => viewport.step(-1));
zoomIn.addEventListener('click', () => viewport.step(1));
for (const preset of zoomMenu.querySelectorAll<HTMLButtonElement>('[data-scale]')) {
    preset.addEventListener('click', () => { viewport.zoom(Number(preset.dataset.scale)); zoomMenu.hidePopover(); });
}
element('fit').addEventListener('click', () => { viewport.fit(); zoomMenu.hidePopover(); });
element('actual').addEventListener('click', () => { viewport.zoom(1); zoomMenu.hidePopover(); });
fitSelection.addEventListener('click', () => {
    const bounds = runtime?.bounds ?? selectedNode()?.bounds;
    if (bounds) viewport.fitSelection(bounds);
    zoomMenu.hidePopover();
});
selectionLabel.addEventListener('click', reveal);
anchorPopover(element('actions-button'), actionsMenu);
wrapSelection.addEventListener('click', () => {
    actionsMenu.hidePopover();
    vscode.postMessage({ type: 'wrapSelection', token });
});
unwrapSelection.addEventListener('click', () => {
    actionsMenu.hidePopover();
    vscode.postMessage({ type: 'unwrapSelection', token });
});
compareLayout.addEventListener('click', () => {
    actionsMenu.hidePopover();
    vscode.postMessage({ type: 'compareLayout', token });
});
convertPanel.addEventListener('click', () => {
    actionsMenu.hidePopover();
    vscode.postMessage({ type: 'convertPanel', token });
});
authoredLayers.addEventListener('click', () => vscode.postMessage({ type: 'authoredLayers', token, selection }));
focusOverlay.toggle.addEventListener('click', () => {
    focusOverlay.setEnabled(!focusOverlay.enabled);
    actionsMenu.hidePopover();
    updateSelection();
});
const layoutTools = [spacing, gridTracks, gridCells];
for (const tool of layoutTools) {
    tool.toggle.addEventListener('click', () => {
        setLayoutTool(tool, !tool.enabled);
        updateSelection();
    });
}
marquee.toggle.addEventListener('click', () => {
    marquee.setEnabled(!marquee.enabled);
    updateSelection();
    if (marquee.enabled) viewport.element.focus({ preventScroll: true });
});
const actions = [
    ['toolbox', 'toolbox-button', { type: 'dock', view: 'toolbox' }],
    ['outline', 'outline-button', { type: 'dock', view: 'outline' }],
    ['properties', 'properties-button', { type: 'dock', view: 'properties' }],
    ['refresh', 'refresh', { type: 'refresh' }],
] satisfies [string, string, FromDesigner][];
for (const [action, id, message] of actions) {
    element(id).addEventListener('click', () => vscode.postMessage(message));
    element(`menu-${action}`).addEventListener('click', () => {
        actionsMenu.hidePopover();
        vscode.postMessage(message);
    });
}
for (const view of ['events', 'resources', 'styles', 'assets', 'studio', 'timeline', 'data', 'library'] as const) {
    element(`menu-${view}`).addEventListener('click', () => {
        actionsMenu.hidePopover();
        vscode.postMessage({ type: 'dock', view });
    });
}
blocks.addEventListener('change', () => vscode.postMessage({ type: 'block', token, index: blocks.selectedIndex }));
previewTab.addEventListener('click', () => showDesign(true));
sourceTab.addEventListener('click', () => showDesign(false));
window.addEventListener('message', event => receive(event.data as ToDesigner));
vscode.postMessage({ type: 'ready' });

function showDesign(show: boolean): void {
    tab = show ? 'preview' : 'counterpart';
    preview.hidden = !show;
    element('canvas-tools').hidden = !show;
    element('counterpart').hidden = show;
    previewTab.setAttribute('aria-pressed', String(show));
    sourceTab.setAttribute('aria-pressed', String(!show));
    if (show) guides.schedule();
    updateSelection();
}

function controlCanvas(request: number, action: CanvasAction): void {
    const { zoom, scale, pan_x, pan_y, pan_tool, focus_order, spacing_helpers, grid_tracks, grid_cells } = action;
    const geometry = changesGeometry(action);
    if (geometry && !artboard.isCurrent) {
        vscode.postMessage({ type: 'canvasResult', request, error: 'Render an artboard before changing its zoom or pan.' });
        return;
    }
    const bounds = runtime?.bounds ?? selectedNode()?.bounds;
    if (zoom === 'fit_selection' && (!bounds?.width || !bounds.height)) {
        vscode.postMessage({ type: 'canvasResult', request, error: 'Select a control with visible bounds first.' });
        return;
    }
    if (action.mode) interaction.setMode(action.mode);
    if (geometry) {
        showDesign(true);
        if (zoom === 'fit') viewport.fit();
        else if (zoom === 'fit_selection') viewport.fitSelection(bounds!);
        else if (zoom === 'actual') viewport.zoom(1);
        else if (scale !== undefined) viewport.zoom(scale);
        if (pan_x !== undefined || pan_y !== undefined) viewport.panBy(pan_x ?? 0, pan_y ?? 0);
    }
    if (action.tab !== undefined) showDesign(action.tab === 'preview');
    else if (action.mode === 'interact') showDesign(true);
    if (pan_tool !== undefined) input.setTool(pan_tool);
    if (action.marquee !== undefined) marquee.setEnabled(action.marquee);
    if (focus_order !== undefined) focusOverlay.setEnabled(focus_order);
    if (spacing_helpers !== undefined) setLayoutTool(spacing, spacing_helpers);
    if (grid_tracks !== undefined) setLayoutTool(gridTracks, grid_tracks);
    if (grid_cells !== undefined) setLayoutTool(gridCells, grid_cells);
    updateSelection();
    vscode.postMessage({ type: 'canvasResult', request, state: { tab, mode: interaction.mode, ...viewport.state, panTool: input.panTool,
        focusOrder: focusOverlay.enabled, spacingHelpers: spacing.enabled, gridTracks: gridTracks.enabled,
        gridCells: gridCells.enabled, marquee: marquee.enabled } });
}

function setLayoutTool(tool: (typeof layoutTools)[number], enabled: boolean): void {
    if (enabled) for (const other of layoutTools) if (other !== tool) other.setEnabled(false);
    tool.setEnabled(enabled);
}

function changesGeometry(action: CanvasAction): boolean {
    return action.zoom !== undefined || action.scale !== undefined || action.pan_x !== undefined || action.pan_y !== undefined;
}

function reveal(): void {
    if (interaction.mode === 'select' && artboard.isCurrent && !runtime && selected !== undefined) select(selected, true);
}

function stepSelection(direction: number): void {
    if (interaction.mode !== 'select') return;
    const node = artboard.stepSelection(direction);
    if (node) select(node.id, false);
}

function select(id: number, openSource: boolean, extend = false): void {
    if (!current || applying) return;
    vscode.postMessage({ type: 'select', token, id, openSource, extend });
}

function apply(source: string): void {
    if (!current || applying) return;
    applying = true;
    updateSelection();
    vscode.postMessage({ type: 'apply', token, source });
}

function selectedNode() { return snapshot?.nodes.find(node => node.id === selected); }

function updateSelection(): void {
    const node = selectedNode();
    const enabled = current && !applying;
    const selecting = interaction.mode === 'select';
    const image = artboard.isCurrent ? snapshot?.image : undefined;
    wrapSelection.hidden = !snapshot?.wrapAvailable;
    unwrapSelection.hidden = !snapshot?.unwrapAvailable || !node?.unwrapCandidate || selection.length !== 1
        || snapshot.definitionScope !== undefined || Boolean(snapshot.rustTemplate);
    unwrapSelection.disabled = !enabled || !image || !selecting || Boolean(runtime);
    compareLayout.hidden = !snapshot?.layoutSamplesAvailable || selection.length !== 1;
    compareLayout.disabled = !enabled || !image || !selecting || Boolean(runtime);
    convertPanel.hidden = !snapshot?.panelConversionAvailable || selection.length !== 1 || !isPanelConversionCandidate(node);
    convertPanel.disabled = !enabled || !image || !selecting || Boolean(runtime);
    layoutReview.update(enabled && image && !runtime && selecting && tab === 'preview' ? token : undefined, selection);
    definition.update(snapshot, enabled ? token : undefined);
    wrapSelection.disabled = !enabled || !image || !selecting || !selection.length || Boolean(runtime);
    guides.setAvailable(Boolean(enabled && image), selecting);
    focusOverlay.update(Boolean(snapshot?.focusOrderAvailable), selecting, enabled && image
        ? { token, width: image.width, height: image.height, nodes: snapshot!.nodes } : undefined);
    const layoutContext = enabled && image && acceptedFrame && !runtime
        ? { frame: acceptedFrame, width: image.width, height: image.height, selection } : undefined;
    spacing.update(Boolean(snapshot?.spacingAvailable), selecting && tab === 'preview', layoutContext);
    gridTracks.update(selecting && tab === 'preview', layoutContext);
    gridCells.toggle.hidden = !snapshot?.gridCellsAvailable;
    gridCells.update(Boolean(snapshot?.gridCellsAvailable && selecting && tab === 'preview'), layoutContext);
    marquee.update(selecting && tab === 'preview' ? layoutContext : undefined);
    selectionNavigation.update(selecting && tab === 'preview' && snapshot?.layerNavigationAvailable
        && node?.bounds ? layoutContext : undefined);
    const sizingAvailable = Boolean(selecting && tab === 'preview' && snapshot?.sizingAvailable
        && artboard.hasFrame && selection.length === 1 && node?.bounds && !runtime);
    sizingEditor.update(sizingAvailable, sizingAvailable ? layoutContext : undefined);
    const flowAvailable = Boolean(selecting && tab === 'preview' && snapshot?.flowLayoutAvailable
        && artboard.hasFrame && selection.length === 1 && node?.bounds && node.flowLayout && !runtime);
    flowEditor.update(flowAvailable, flowAvailable ? layoutContext : undefined);
    const scrollAvailable = Boolean(selecting && tab === 'preview' && snapshot?.scrollLayoutAvailable
        && artboard.hasFrame && selection.length === 1 && node?.scrollLayout && !runtime);
    scrollEditor.update(scrollAvailable, scrollAvailable ? layoutContext : undefined);
    const arrangement = selecting && tab === 'preview' && snapshot?.arrangementAvailable && artboard.hasFrame && !runtime
        ? arrangementTarget(snapshot.nodes, selection, snapshot.arrangementStackAvailable) : undefined;
    arrangementEditor.update(Boolean(arrangement), arrangement ? layoutContext : undefined,
        arrangement?.layout === 'canvas' && Boolean(snapshot?.arrangementOperationsAvailable));
    const authoredLayersAvailable = Boolean(selecting && tab === 'preview' && snapshot?.authoredLayerEditsAvailable
        && node && selection.length && !runtime);
    authoredLayers.hidden = !authoredLayersAvailable;
    authoredLayers.disabled = !layoutContext;
    const textBounds = node?.bounds;
    canvasText.update(selecting && tab === 'preview' && layoutContext && selection.length === 1
        && node && node.selectable !== false && textBounds && textBounds.width > 0 && textBounds.height > 0
        ? { ...layoutContext, node: node.id, bounds: textBounds } : undefined);
    viewport.element.dataset.mode = interaction.mode;
    const canInteract = enabled && artboard.isCurrent && Boolean(snapshot?.interactive);
    const keyboardOffer = snapshot?.keyboardScope;
    const usingPreview = !selecting && tab === 'preview';
    keyboard.follow(usingPreview ? keyboardOffer : undefined, 'Design',
        usingPreview && keyboardScope !== undefined && (canInteract || keyboard.capturing));
    interaction.setAvailable(canInteract, keyboardOffer !== undefined);
    resize.update(enabled && selecting && !runtime && selection.length === 1
        && !layoutTools.some(tool => tool.hasHandles) && !marquee.enabled ? node : undefined);
    if (artboard.isCurrent) {
        if (!selecting) artboard.select(undefined);
        else if (runtime) artboard.inspect(runtime.bounds);
        else artboard.select(node, snapshot?.nodes.filter(item => item.id !== selected && selection.includes(item.id)));
        selectionActions.hidden = !selecting || !(node?.bounds || scrollAvailable || authoredLayersAvailable) || Boolean(runtime);
        if (node) selectedControl.textContent = selection.length > 1 ? `${selection.length} controls selected`
            : node.name ? `${node.label} · ${node.name}` : node.label;
    }
    selectionLabel.disabled = !enabled || !artboard.isCurrent;
    const bounds = runtime?.bounds ?? node?.bounds;
    fitSelection.disabled = !enabled || !artboard.isCurrent || !bounds?.width || !bounds.height;
    counterpart.setEnabled(enabled);
    blocks.disabled = !enabled;
}

function showStatus(kind: 'busy' | 'error' | 'notice' | 'ready', text = ''): void {
    status.dataset.state = kind;
    if (status.textContent !== text) status.textContent = text;
    status.hidden = !text;
    if (!artboard.hasFrame) element('empty-state').textContent = kind === 'error' ? 'Preview unavailable' : 'Rendering preview…';
}

function pauseCanvas(retainedKeyboardScope?: number): void {
    if (keyboardScope !== retainedKeyboardScope) {
        keyboardScope = undefined;
        keyboardReply = undefined;
    }
    current = false;
    artboard.pause();
    drag.setFrame(undefined);
    updateSelection();
}

function showPreviewError(message: string): void {
    showStatus('error', `${message}${artboard.hasFrame ? ' Showing the previous frame.' : ''}`);
}

function showCurrentStatus(): void {
    if (editError) showStatus('error', editError);
    else if (snapshot) showStatus(snapshot.notices.length ? 'notice' : 'ready', snapshot.notices.join(' · '));
}

function clearEditError(): void {
    if (!current || !editError) return;
    editError = undefined;
    showCurrentStatus();
}

function flushCanvasActions(): void {
    for (const { request, action } of canvasActions.splice(0)) controlCanvas(request, action);
}

function stageSnapshot(message: SnapshotMessage): void {
    if (current && token === message.frame.token && (!message.snapshot.image || artboard.isCurrent)) {
        selected = message.selected;
        selection = message.selection ?? [];
        runtime = message.runtime;
        if (artboard.isCurrent) guides.present(message.guides);
        updateSelection();
        return;
    }
    staged = message;
    pauseCanvas(message.snapshot.keyboardScope);
    preview.setAttribute('aria-busy', 'true');
    const image = message.snapshot.image;
    if (image) {
        void artboard.decode(image).then(frame => presentSnapshot(message, frame), () => presentSnapshot(message));
    } else {
        presentSnapshot(message);
    }
}

function presentSnapshot(message: SnapshotMessage, bitmap?: ImageBitmap | null): void {
    if (staged !== message) {
        bitmap?.close();
        return;
    }
    staged = undefined;
    if (sourceKey !== message.sourceKey) editError = undefined;
    sourceKey = message.sourceKey;
    snapshot = message.snapshot;
    token = message.frame.token;
    acceptedFrame = message.frame;
    selected = message.selected;
    selection = message.selection ?? [];
    runtime = message.runtime;
    current = true;
    const hasImage = bitmap !== undefined;
    keyboardScope = hasImage ? snapshot.keyboardScope : undefined;
    if (hasImage) {
        artboard.present(snapshot, message.viewport, bitmap);
        guides.present(message.guides);
    }
    drag.setFrame(hasImage ? message.frame : undefined);
    size.show(message.viewport, Boolean(message.snapshot.highContrastTheme));
    counterpart.show(snapshot.counterpart, message.sourceKey);
    const active = snapshot.activeBlock?.start;
    const selectedBlock = snapshot.blocks.findIndex(({ start }) => start.line === active?.line && start.character === active?.character);
    const template = snapshot.rustTemplate && templateLabels[snapshot.rustTemplate];
    blocks.replaceChildren(...snapshot.blocks.map((span, index) => {
        return new Option(index === selectedBlock && template ? template : `RSX · line ${span.start.line + 1}`, String(index));
    }));
    blocks.hidden = snapshot.blocks.length <= 1;
    blocks.selectedIndex = selectedBlock;
    blocks.title = template && active ? `${template} · line ${active.line + 1}` : 'RSX invocations';
    blocks.toggleAttribute('data-template', Boolean(template));
    const error = snapshot.renderError ?? (snapshot.image && !hasImage ? 'The preview image could not be decoded.' : undefined);
    if (error) showPreviewError(error);
    else showCurrentStatus();
    preview.setAttribute('aria-busy', 'false');
    updateSelection();
    if (keyboardReply) {
        keyboard.receive(keyboardReply);
        keyboardReply = undefined;
    }
    flushCanvasActions();
}

function receive(message: ToDesigner): void {
    switch (message.type) {
        case 'viewState': vscode.setState(message.state); return;
        case 'releaseKeyboard': keyboard.leave(); return;
        case 'keyboardResult':
            if (current || 'error' in message) keyboard.receive(message);
            else keyboardReply = message;
            return;
        case 'recording': {
            recording.hidden = message.time === undefined;
            if (message.time !== undefined) {
                const time = `${seconds.format(message.time)} s`;
                const label = `Recording animation at ${time}`;
                if (recording.title !== label) {
                    recording.title = label;
                    recording.setAttribute('aria-label', label);
                    recordingValue.textContent = time;
                }
            }
            return;
        }
        case 'canvasAction':
            if (staged && (canvasActions.length || changesGeometry(message.action))) canvasActions.push(message);
            else controlCanvas(message.request, message.action);
            return;
        case 'drag': drag.setGesture(message.gesture); return;
        case 'dragEnded': drag.retireGesture(message.id); return;
        case 'placement': drag.show(message); return;
        case 'pending':
        case 'error':
            staged = undefined;
            pauseCanvas(message.type === 'pending' ? message.keyboardScope : undefined);
            preview.setAttribute('aria-busy', String(message.type === 'pending'));
            if (message.type === 'error') showPreviewError(message.message);
            else if (!artboard.hasFrame) showStatus('busy');
            flushCanvasActions();
            return;
        case 'snapshot': stageSnapshot(message); return;
        case 'guides':
            if (staged?.frame.token === message.state.frame.token && staged.frame.session === message.state.frame.session) staged.guides = message.state;
            else if (current && artboard.isCurrent && message.state.frame.token === token) guides.present(message.state);
            return;
        case 'guideResult': guides.result(message); return;
        case 'resizeHint': resizeHints.receive(message); return;
        case 'spacingResult':
            spacing.receive(message);
            if (message.catalog) updateSelection();
            return;
        case 'gridTracksResult':
            gridTracks.receive(message);
            if (message.catalog) updateSelection();
            return;
        case 'gridCellResult':
            gridCells.receive(message);
            if (message.model) updateSelection();
            return;
        case 'sizingResult': sizingEditor.receive(message); return;
        case 'flowLayoutResult':
            if (!flowEditor.receive(message) && message.error && message.reviewedNode !== undefined
                && selection.length === 1 && selection[0] === message.reviewedNode
                && current && message.frame.token === token && message.frame.session === acceptedFrame?.session) {
                showStatus('notice', message.error);
            }
            return;
        case 'scrollLayoutResult': scrollEditor.receive(message); return;
        case 'arrangementResult': arrangementEditor.receive(message); return;
        case 'layoutReview':
            if (current && !applying && !runtime && artboard.isCurrent
                && tab === 'preview' && interaction.mode === 'select'
                && message.token === token && selection.length === 1 && selection[0] === message.selection) {
                layoutReview.open(message);
            } else vscode.postMessage({ type: 'layoutReviewResult', request: message.request, apply: false });
            return;
        case 'layoutReviewDismiss': layoutReview.dismiss(message.request); return;
        case 'canvasTextResult': canvasText.receive(message); return;
        case 'focusOrder':
            if (message.overlay) focusOverlay.show(message.token, message.overlay);
            else if (message.token === token && message.error) showStatus('notice', message.error);
            return;
        case 'selection':
            if (staged && message.token === staged.frame.token) {
                staged.selected = message.selected;
                staged.selection = message.selection;
                staged.runtime = message.runtime;
            } else if (current && message.token === token) {
                selected = message.selected;
                selection = message.selection ?? [];
                runtime = message.runtime;
            }
            break;
        case 'edit':
            editError = message.error;
            if (editError) showStatus('error', editError);
            else if (applying) counterpart.accepted();
            applying = false;
            break;
    }
    updateSelection();
}
