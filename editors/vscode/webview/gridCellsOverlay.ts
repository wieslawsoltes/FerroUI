import type { GridCellModel, GridCellRange, GridCellRequest, GridCellResponse } from '../src/gridCellsProtocol';
import type { FrameTarget, Point } from '../src/protocol';
import type { Artboard } from './artboard';
import { create, element, icon } from './dom';
import { type CellHandle, cellCorners, dragCell, stepCell } from './gridCellGeometry';
import { startLayoutHandleDrag } from './layoutHandleDrag';

interface Context { frame: FrameTarget; selection: number[]; width: number; height: number }
type Corners = GridCellModel['geometry']['occupied'];

const handles: ReadonlyArray<[CellHandle, string, string]> = [
    ['move', 'Move Grid cell range', 'move'],
    ['start', 'Resize Grid cell range from start', 'circle-small-filled'],
    ['end', 'Resize Grid cell range from end', 'circle-small-filled'],
];

export class GridCellsOverlay {
    readonly toggle = element<HTMLButtonElement>('grid-cells-button');
    private readonly overlay = element('grid-cells-overlay');
    private readonly outline = element<HTMLCanvasElement>('grid-cell-outline');
    private readonly controls = element('grid-cell-handles');
    private readonly label = element('grid-cell-label');
    private context?: Context;
    private model?: GridCellModel;
    private pending?: number;
    private focused?: { node: number; handle: string };
    private stopDrag?: () => void;
    private next = 0;
    enabled = false;

    constructor(private readonly artboard: Artboard, private readonly post: (message: GridCellRequest) => void,
        private readonly report: (error: string) => void) {}

    get hasHandles(): boolean { return Boolean(this.model?.writable); }

    setEnabled(enabled: boolean): void {
        this.enabled = enabled;
        this.toggle.setAttribute('aria-pressed', String(enabled));
    }

    update(available: boolean, context?: Context): void {
        this.toggle.disabled = !available || context?.selection.length !== 1;
        const next = this.enabled && !this.toggle.disabled ? context : undefined;
        const previous = this.context;
        if (previous === next || (previous && next && previous.frame.session === next.frame.session
            && previous.frame.token === next.frame.token && previous.selection[0] === next.selection[0])) return;
        this.stopDrag?.();
        const active = document.activeElement;
        if (active instanceof HTMLButtonElement && active.dataset.cellHandle && this.model && this.controls.contains(active)) {
            this.focused = { node: this.model.node, handle: active.dataset.cellHandle };
        }
        this.context = next;
        this.model = undefined;
        this.pending = undefined;
        this.overlay.hidden = true;
        if (next) this.send({ kind: 'measure' });
        else this.outline.width = this.outline.height = 1;
    }

    receive(response: GridCellResponse): void {
        if (response.request !== this.pending) return;
        this.pending = undefined;
        if (response.error) this.report(response.error);
        if (response.model && this.context) this.present(response.model, this.context);
        else if (response.model === null) this.report('Select a direct authored child of a Grid to show its cell range.');
    }

    private present(model: GridCellModel, context: Context): void {
        if (model.node !== context.selection[0]) return;
        this.model = model;
        this.outline.width = context.width;
        this.outline.height = context.height;
        const [start, , end] = model.geometry.occupied;
        this.overlay.toggleAttribute('data-inverted', (end.x - start.x) * (end.y - start.y) < 0);
        const buttons = model.writable ? handles.map(([kind, title, glyph]) => this.button(model, kind, title, glyph)) : [];
        this.controls.replaceChildren(...buttons);
        this.label.title = model.disabledReason ?? '';
        this.overlay.hidden = false;
        this.draw(model.cell, model.geometry.occupied, context);
        if (this.focused?.node === model.node && document.activeElement === document.body) {
            buttons.find(button => button.dataset.cellHandle === this.focused?.handle)?.focus({ preventScroll: true });
        }
        this.focused = undefined;
        if (model.disabledReason) this.report(model.disabledReason);
    }

    private button(model: GridCellModel, kind: CellHandle, title: string, glyph: string): HTMLButtonElement {
        const button = create('button');
        button.type = 'button';
        button.className = 'grid-cell-grip';
        button.dataset.cellHandle = kind;
        button.title = `${title} · Arrow keys or Enter to set exact values`;
        button.setAttribute('aria-label', title);
        button.setAttribute('aria-describedby', this.label.id);
        button.setAttribute('aria-keyshortcuts', 'ArrowUp ArrowDown ArrowLeft ArrowRight Enter');
        button.append(icon(glyph));
        let suppressClick = false;
        button.onclick = event => {
            event.stopPropagation();
            if (!suppressClick || event.detail === 0) this.send({ kind: 'edit', panel: model.panel, node: model.node });
        };
        button.ondblclick = event => event.stopPropagation();
        button.onkeydown = event => {
            const step = arrowStep(event.key);
            if (!step || this.stopDrag || event.isComposing || event.altKey || event.ctrlKey || event.metaKey) return;
            event.preventDefault();
            event.stopPropagation();
            this.commit(model, stepCell(model, kind, step.x, step.y));
        };
        button.onpointerdown = event => {
            event.stopPropagation();
            if (this.pending || this.stopDrag || !this.context) return;
            const context = this.context;
            suppressClick = false;
            this.stopDrag = startLayoutHandleDrag(this.artboard, button, event, delta => {
                suppressClick = true;
                const cell = dragCell(model, kind, delta);
                this.draw(cell, cellCorners(cell, model.geometry), context, true);
            }, delta => {
                suppressClick = true;
                this.commit(model, dragCell(model, kind, delta));
            }, () => {
                this.stopDrag = undefined;
                this.draw(model.cell, model.geometry.occupied, context);
            });
        };
        return button;
    }

    private draw(cell: GridCellRange, points: Corners, context: Context, drafting = false): void {
        const brush = this.outline.getContext('2d')!;
        const color = getComputedStyle(this.overlay).getPropertyValue('--grid-cell-color').trim();
        brush.clearRect(0, 0, context.width, context.height);
        brush.strokeStyle = brush.fillStyle = color;
        brush.lineWidth = 2;
        brush.beginPath();
        brush.moveTo(points[0].x, points[0].y);
        for (const point of points.slice(1)) brush.lineTo(point.x, point.y);
        brush.closePath();
        brush.globalAlpha = 0.18;
        brush.fill();
        brush.globalAlpha = 1;
        brush.stroke();
        const center = { x: (points[0].x + points[2].x) / 2, y: (points[0].y + points[2].y) / 2 };
        for (const button of this.controls.children) {
            if (!(button instanceof HTMLButtonElement)) continue;
            const kind = button.dataset.cellHandle;
            place(button, kind === 'start' ? points[0] : kind === 'end' ? points[2] : center, context, 12);
        }
        const label = `R${cell.row} · C${cell.column} · ${cell.rowSpan} × ${cell.columnSpan}`;
        this.label.textContent = label;
        place(this.label, center, context, 48, 34);
        this.overlay.toggleAttribute('data-drafting', drafting);
    }

    private commit(model: GridCellModel, cell: GridCellRange): void {
        if (cell.row === model.cell.row && cell.column === model.cell.column
            && cell.rowSpan === model.cell.rowSpan && cell.columnSpan === model.cell.columnSpan) return;
        this.send({ kind: 'commit', panel: model.panel, node: model.node, cell });
    }

    private send(operation: GridCellRequest['operation']): void {
        if (!this.context || this.pending !== undefined) return;
        const request = ++this.next;
        this.pending = request;
        this.post({ type: 'gridCell', frame: this.context.frame, selection: this.context.selection, request, operation });
    }
}

function place(element: HTMLElement, point: Point, context: Context, inset: number, bottom = 12): void {
    element.style.left = `clamp(${inset}px, ${point.x / context.width * 100}%, calc(100% - ${inset}px))`;
    element.style.top = `clamp(12px, ${point.y / context.height * 100}%, calc(100% - ${bottom}px))`;
}

function arrowStep(key: string): Point | undefined {
    switch (key) {
        case 'ArrowLeft': return { x: -1, y: 0 };
        case 'ArrowRight': return { x: 1, y: 0 };
        case 'ArrowUp': return { x: 0, y: -1 };
        case 'ArrowDown': return { x: 0, y: 1 };
    }
}
