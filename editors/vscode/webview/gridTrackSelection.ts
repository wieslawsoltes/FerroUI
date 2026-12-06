import type { GridTrackAddress, GridTrackRange, GridTracksCatalog, GridTracksRequest } from '../src/gridTracksProtocol';
import { element } from './dom';

const limit = 128;
type TrackButton = [GridTrackAddress, HTMLButtonElement];

export class GridTrackSelection {
    private readonly toolbar = element('grid-track-actions');
    private readonly mode = element<HTMLButtonElement>('grid-track-select');
    private readonly edit = element<HTMLButtonElement>('grid-track-edit-selection');
    private readonly move = element<HTMLButtonElement>('grid-track-move-selection');
    private readonly clear = element<HTMLButtonElement>('grid-track-clear-selection');
    private readonly count = element('grid-track-selection-count');
    private readonly selected = new Map<string, GridTrackAddress>();
    private readonly eligible = new Set<string>();
    private readonly editable = new Set<string>();
    private readonly reorderAxes = new Map<GridTrackAddress['axis'], number>();
    private buttons: TrackButton[] = [];
    private anchor?: GridTrackAddress;
    private panel?: number;
    private selecting = false;

    constructor(private readonly send: (op: GridTracksRequest['operation']) => void, private readonly report: (error: string) => void) {
        this.mode.onclick = () => {
            this.selecting = !this.selecting;
            if (!this.selecting) this.reset();
            this.refresh();
        };
        this.edit.onclick = () => this.apply();
        this.move.onclick = () => this.pickDestination(this.selectedRange());
        this.clear.onclick = () => { this.mode.focus(); this.reset(); this.refresh(); };
        this.toolbar.addEventListener('keydown', event => { this.keyboard(event); });
    }

    get active(): boolean { return !this.toolbar.hidden && this.selecting; }

    clearFrame(keepMode: boolean): void {
        this.panel = undefined;
        this.toolbar.hidden = true;
        this.buttons = [];
        this.eligible.clear();
        this.editable.clear();
        this.reorderAxes.clear();
        this.reset();
        if (!keepMode) this.selecting = false;
        this.refresh();
    }

    present(catalog: GridTracksCatalog, buttons: TrackButton[]): void {
        if (!(catalog.batchEditable || catalog.reorderEditable) || !catalog.writable || catalog.panel == null) return;
        this.panel = catalog.panel;
        this.buttons = buttons;
        if (catalog.reorderEditable) for (const axis of catalog.axes) {
            if (axis.tracks && axis.tracks.length > 1) this.reorderAxes.set(axis.axis, axis.tracks.length);
        }
        for (const [track] of buttons) {
            const axis = catalog.axes.find(axis => axis.axis === track.axis);
            const key = trackKey(track);
            if (catalog.batchEditable && axis?.tracks?.[track.index]?.editable) this.editable.add(key);
            if (this.editable.has(key) || this.reorderAxes.has(track.axis)) this.eligible.add(key);
        }
        this.toolbar.hidden = !this.eligible.size;
        this.refresh();
    }

    click(event: MouseEvent, track: GridTrackAddress): boolean {
        if (this.toolbar.hidden || !(this.selecting || event.ctrlKey || event.metaKey || event.shiftKey)) return false;
        this.choose(track, event.shiftKey);
        return true;
    }

    keyboard(event: KeyboardEvent, track?: GridTrackAddress): boolean {
        if (this.toolbar.hidden || event.isComposing || event.altKey) return false;
        if (event.key === 'Escape' && (this.selected.size || this.selecting)) {
            if (!this.selected.size) this.selecting = false;
            if ([this.edit, this.move, this.clear].some(button => button === document.activeElement)) this.mode.focus();
            this.reset();
            this.refresh();
        } else if (track && event.key === 'Enter' && (event.ctrlKey || event.metaKey)) {
            if (!event.repeat) this.apply(track);
        } else if (track && ((event.key === 'Enter' && event.shiftKey) || (event.key === ' ' && (event.ctrlKey || event.metaKey)))) {
            if (!event.repeat) this.choose(track, event.shiftKey);
        } else return false;
        event.preventDefault();
        event.stopPropagation();
        return true;
    }

    suppressResize(event: MouseEvent): boolean {
        return !this.toolbar.hidden && (this.selecting || event.ctrlKey || event.metaKey || event.shiftKey);
    }

    reorderRange(track: GridTrackAddress): GridTrackRange | undefined {
        if (!this.reorderAxes.has(track.axis)) return;
        return this.selected.has(trackKey(track)) ? this.selectedRange() : { axis: track.axis, start: track.index, count: 1 };
    }

    pickDestination(range?: GridTrackRange): void {
        if (range && this.panel !== undefined) this.send({ kind: 'moveTracks', panel: this.panel, ...range });
    }

    private apply(fallback?: GridTrackAddress): void {
        if (this.panel === undefined) return;
        const tracks = this.selected.size ? [...this.selected.values()]
            : fallback && this.editable.has(trackKey(fallback)) ? [fallback] : [];
        if (tracks.some(track => !this.editable.has(trackKey(track)))) {
            this.report('Select tracks with editable lengths to apply a length together.');
            return;
        }
        if (tracks.length) this.send({ kind: 'editBatch', panel: this.panel, tracks });
    }

    private choose(track: GridTrackAddress, range: boolean): void {
        const key = trackKey(track);
        if (!this.eligible.has(key)) return;
        const next = new Map(this.selected);
        if (range && this.anchor?.axis === track.axis) {
            const start = Math.min(this.anchor.index, track.index);
            const end = Math.max(this.anchor.index, track.index);
            for (const [address] of this.buttons) {
                const candidate = trackKey(address);
                if (address.axis === track.axis && address.index >= start && address.index <= end && this.eligible.has(candidate)) {
                    next.set(candidate, address);
                }
            }
        } else if (!range && next.has(key)) next.delete(key);
        else next.set(key, track);
        if (next.size > limit) {
            this.report(`Select up to ${limit} Grid tracks at a time.`);
            return;
        }
        this.selected.clear();
        for (const [key, address] of next) this.selected.set(key, address);
        if (!range || this.anchor?.axis !== track.axis) this.anchor = track;
        this.refresh();
    }

    private reset(): void {
        this.selected.clear();
        this.anchor = undefined;
    }

    private refresh(): void {
        this.mode.setAttribute('aria-pressed', String(this.selecting));
        const size = this.selected.size;
        this.count.textContent = size ? `${size} ${size === 1 ? 'track' : 'tracks'}` : '';
        this.count.hidden = !size;
        this.edit.hidden = !size || [...this.selected.keys()].some(key => !this.editable.has(key));
        this.clear.hidden = !size;
        this.move.hidden = !this.selectedRange();
        for (const [track, button] of this.buttons) {
            if (!this.eligible.has(trackKey(track))) continue;
            button.setAttribute('aria-pressed', String(this.selected.has(trackKey(track))));
            button.toggleAttribute('data-track-selecting', this.selecting);
        }
    }

    private selectedRange(): GridTrackRange | undefined {
        const tracks = [...this.selected.values()];
        const axis = tracks[0]?.axis;
        const total = axis && this.reorderAxes.get(axis);
        if (!axis || !total || tracks.length >= total || tracks.some(track => track.axis !== axis)) return;
        const indices = tracks.map(track => track.index).sort((a, b) => a - b);
        if (indices.at(-1)! - indices[0] + 1 !== indices.length) return;
        return { axis, start: indices[0], count: indices.length };
    }
}

function trackKey({ axis, index }: GridTrackAddress): string { return `${axis}:${index}`; }
