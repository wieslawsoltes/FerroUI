import type { GridTrackHandle, GridTracksCatalog, GridTracksRequest, GridTracksResponse } from '../src/gridTracksProtocol';
import type { FrameTarget, Point } from '../src/protocol';
import type { Artboard } from './artboard';
import { create, element } from './dom';
import { trackMoveGesture, type TrackMoveDraft } from './gridTrackMove';
import { GridTrackSelection } from './gridTrackSelection';
import { startLayoutHandleDrag } from './layoutHandleDrag';

interface Context { frame: FrameTarget; selection: number[]; width: number; height: number }
const pixels = new Intl.NumberFormat(undefined, { maximumFractionDigits: 2 });

export class GridTracksOverlay {
    readonly toggle = element<HTMLButtonElement>('grid-tracks-button');
    private readonly overlay = element('grid-tracks-overlay');
    private readonly lines = element<HTMLCanvasElement>('grid-track-lines');
    private readonly marks = element('grid-track-marks');
    private readonly value = element('grid-track-value');
    private readonly trackSelection: GridTrackSelection;
    private context?: Context;
    private catalog?: GridTracksCatalog;
    private pending?: number;
    private sequence = 0;
    private focusedTrack?: string;
    private cancelDrag?: () => void;
    enabled = false;

    constructor(private readonly artboard: Artboard, private readonly post: (message: GridTracksRequest) => void,
        private readonly report: (error: string) => void) {
        this.trackSelection = new GridTrackSelection(operation => this.send(operation), report);
    }

    get hasHandles(): boolean { return Boolean(this.catalog?.geometry?.handles.length); }

    setEnabled(enabled: boolean): void {
        this.enabled = enabled;
        this.toggle.setAttribute('aria-pressed', String(enabled));
    }

    update(selecting: boolean, context?: Context): void {
        this.toggle.disabled = !selecting || context?.selection.length !== 1;
        const next = this.enabled && !this.toggle.disabled ? context : undefined;
        if (sameContext(this.context, next)) return;
        this.cancelDrag?.();
        if (document.activeElement instanceof HTMLButtonElement && this.marks.contains(document.activeElement)) {
            this.focusedTrack = document.activeElement.dataset.track;
        }
        this.trackSelection.clearFrame(this.enabled && selecting);
        this.overlay.hidden = true;
        this.context = next;
        this.catalog = undefined;
        this.pending = undefined;
        if (next) this.send({ kind: 'measure' });
    }

    receive(response: GridTracksResponse): void {
        if (response.request !== this.pending) return;
        this.pending = undefined;
        if (response.error) this.report(response.error);
        if (response.catalog) this.present(response.catalog);
    }

    private present(catalog: GridTracksCatalog): void {
        const { geometry } = catalog;
        const context = this.context;
        if (!geometry || !context || catalog.panel == null) return;
        this.catalog = catalog;
        this.lines.width = context.width;
        this.lines.height = context.height;
        this.drawRails();
        const labels = geometry.labels.map(label => {
            const element = create('span', label.text);
            element.className = 'grid-track-label';
            element.setAttribute('aria-hidden', 'true');
            place(element, label.position, context);
            return element;
        });
        const buttons = geometry.handles.map(handle => this.grip(handle, context, catalog.panel!, catalog.writable));
        const restore = document.activeElement === document.body || this.marks.contains(document.activeElement);
        this.marks.replaceChildren(...labels, ...buttons);
        this.trackSelection.present(catalog, geometry.handles.map((handle, index) => [handle, buttons[index]]));
        this.overlay.hidden = false;
        if (this.focusedTrack && restore) buttons.find(button => button.dataset.track === this.focusedTrack)?.focus({ preventScroll: true });
        this.focusedTrack = undefined;
    }

    private grip(handle: GridTrackHandle, context: Context, panel: number, writable: boolean): HTMLButtonElement {
        const { axis, index, vector, position, value, disabledReason } = handle;
        const button = create('button');
        button.type = 'button';
        button.className = 'grid-track-grip';
        button.dataset.track = `${panel}:${axis}:${index}`;
        button.toggleAttribute('data-resizable', writable && !disabledReason);
        button.setAttribute('aria-disabled', String(!writable));
        button.title = `${handle.label} · ${pixels.format(value)} px${disabledReason ? ` · ${disabledReason}` : ''}`;
        button.setAttribute('aria-label', button.title);
        const angle = Math.atan2(vector.y, vector.x);
        const quadrant = (Math.round(angle / (Math.PI / 4)) + 8) % 4;
        button.style.setProperty('--axis', `${angle}rad`);
        button.style.setProperty('--grip-cursor', ['ew-resize', 'nwse-resize', 'ns-resize', 'nesw-resize'][quadrant]);
        place(button, position, context);
        let suppressClick = false;
        const apply = (delta: Point) => this.send({ kind: 'resize', panel, axis, index, delta });
        const magnitude = vector.x * vector.x + vector.y * vector.y;
        const project = (delta: Point) => Math.max(-value, (delta.x * vector.x + delta.y * vector.y) / magnitude);
        button.onclick = event => {
            event.stopPropagation();
            if (!writable || this.cancelDrag || (suppressClick && event.detail !== 0)) return;
            if (!this.trackSelection.click(event, handle)) this.send({ kind: 'edit', panel, axis, index });
        };
        button.ondblclick = event => event.stopPropagation();
        button.onkeydown = event => {
            const range = event.altKey && event.key === 'Enter' && this.trackSelection.reorderRange(handle);
            if (range && !event.isComposing && !this.cancelDrag) {
                event.preventDefault();
                event.stopPropagation();
                if (!event.repeat) this.trackSelection.pickDestination(range);
                return;
            }
            if (this.trackSelection.keyboard(event, handle)) return;
            const direction = arrowDirection(event.key);
            if (!direction || !writable || disabledReason || this.cancelDrag || this.trackSelection.active
                || event.metaKey || event.ctrlKey || event.altKey) return;
            const sign = Math.sign(direction.x * vector.x + direction.y * vector.y);
            if (!sign) return;
            event.preventDefault();
            event.stopPropagation();
            const step = event.shiftKey ? 10 : 1;
            const change = Math.max(-value, sign * step);
            if (change) apply({ x: vector.x * change, y: vector.y * change });
        };
        button.onpointerdown = event => {
            event.stopPropagation();
            suppressClick = false;
            if (!writable || this.pending || this.cancelDrag) return;
            if ((event.altKey || this.trackSelection.active) && !event.ctrlKey && !event.metaKey && !event.shiftKey && this.catalog) {
                const range = this.trackSelection.reorderRange(handle);
                const draft = range && trackMoveGesture(this.catalog, handle, range);
                if (range && draft) {
                    this.cancelDrag = startLayoutHandleDrag(this.artboard, button, event, delta => {
                        suppressClick = true;
                        const move = draft(delta);
                        if (!move || move.destination === range.start) {
                            this.drawRails();
                            this.value.hidden = true;
                            return;
                        }
                        this.drawRails(move.guide);
                        place(this.value, { x: position.x + delta.x, y: position.y + delta.y }, context);
                        this.value.textContent = `${axis === 'rows' ? 'Row' : 'Column'} ${move.destination + 1}`;
                        this.value.hidden = false;
                    }, delta => {
                        suppressClick = true;
                        const move = draft(delta);
                        if (move && move.destination !== range.start) {
                            this.send({ kind: 'reorder', panel, ...range, destination: move.destination });
                        }
                    }, () => {
                        this.cancelDrag = undefined;
                        this.value.hidden = true;
                        this.drawRails();
                    });
                    return;
                }
            }
            if (event.altKey || disabledReason || !magnitude || this.trackSelection.suppressResize(event)) return;
            this.cancelDrag = startLayoutHandleDrag(this.artboard, button, event, delta => {
                const change = project(delta);
                const point = { x: position.x + vector.x * change, y: position.y + vector.y * change };
                place(button, point, context);
                place(this.value, point, context);
                this.value.textContent = `${pixels.format(value + change)} px`;
                this.value.hidden = false;
                suppressClick = true;
            }, delta => {
                suppressClick = true;
                const change = project(delta);
                if (change) apply({ x: vector.x * change, y: vector.y * change });
            }, () => {
                this.cancelDrag = undefined;
                this.value.hidden = true;
                place(button, position, context);
            });
        };
        return button;
    }

    private drawRails(insertion?: TrackMoveDraft['guide']): void {
        const geometry = this.catalog?.geometry;
        if (!geometry) return;
        const draw = this.lines.getContext('2d')!;
        draw.clearRect(0, 0, this.lines.width, this.lines.height);
        const colors = getComputedStyle(this.overlay);
        draw.strokeStyle = colors.getPropertyValue('--grid-track-color');
        draw.globalAlpha = 0.8;
        draw.lineWidth = 1;
        draw.beginPath();
        for (const { start, end } of geometry.lines) {
            draw.moveTo(start.x, start.y);
            draw.lineTo(end.x, end.y);
        }
        draw.stroke();
        if (!insertion) return;
        draw.strokeStyle = colors.getPropertyValue('--grid-track-insert-color');
        draw.globalAlpha = 1;
        draw.lineWidth = 3;
        draw.beginPath();
        draw.moveTo(insertion.start.x, insertion.start.y);
        draw.lineTo(insertion.end.x, insertion.end.y);
        draw.stroke();
    }

    private send(operation: GridTracksRequest['operation']): void {
        if (!this.context || this.pending !== undefined) return;
        const { frame, selection } = this.context;
        const request = ++this.sequence;
        this.pending = request;
        this.post({ type: 'gridTracks', frame, selection, operation, request });
    }
}

function sameContext(a?: Context, b?: Context): boolean {
    if (!a || !b) return a === b;
    return a.frame.session === b.frame.session && a.frame.token === b.frame.token && a.selection[0] === b.selection[0];
}

function place(element: HTMLElement, point: Point, context: Context): void {
    element.style.left = `${point.x / context.width * 100}%`;
    element.style.top = `${point.y / context.height * 100}%`;
}

function arrowDirection(key: string): Point | undefined {
    switch (key) {
        case 'ArrowLeft': return { x: -1, y: 0 };
        case 'ArrowRight': return { x: 1, y: 0 };
        case 'ArrowUp': return { x: 0, y: -1 };
        case 'ArrowDown': return { x: 0, y: 1 };
    }
}
