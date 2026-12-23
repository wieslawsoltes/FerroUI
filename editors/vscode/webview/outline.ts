import { filterOutline } from '../src/outlineFilter';
import type { DragGesture, FromOutline, OutlineMode, OutlinePosition, OutlineRow, OutlineState, ToOutline } from '../src/protocol';
import { create, element } from './dom';
import { cancelDragOnEscape, cancelDragOnPointerEnd, dragGrip, DragSource, finishDrop, matchDrag, matchesPointer } from './drag';
import { DropFeedback } from './dropFeedback';
import { DropPreview } from './dropPreview';

interface OutlineSettings { mode?: OutlineMode; filter?: string }
declare function acquireVsCodeApi(): {
    postMessage(message: FromOutline): void;
    getState(): OutlineSettings | undefined;
    setState(state: OutlineSettings): void;
};
const vscode = acquireVsCodeApi();
const settings = vscode.getState();
const tree = element<HTMLUListElement>('outline-tree');
const header = element('outline-header');
const status = element('outline-message');
const mode = element<HTMLSelectElement>('outline-mode');
const layout = element<HTMLButtonElement>('outline-layout');
const authoredLayers = element<HTMLButtonElement>('outline-authored-layers');
const moveSelection = element<HTMLButtonElement>('outline-move');
const search = element<HTMLInputElement>('outline-search');
const dropFeedback = new DropFeedback('outline-drop-feedback');
const dropPreview = new DropPreview(vscode.postMessage);
search.value = settings?.filter ?? '';
let state: OutlineState = { nodes: [] };
let rows = new Map<string, OutlineRow>();
let children = new Map<string | null, OutlineRow[]>();
let shown = children;
let query = search.value.trim();
let elements = new Map<string, HTMLLIElement>();
const collapsed = new Set<string>();
const collapsedMatches = new Set<string>();
let key = '';
let structureKey = '';
let renderedRows: typeof shown | undefined;
let drag: DragGesture | undefined;
let dropPoint: { x: number; y: number } | undefined;
let marker: HTMLLIElement | undefined;
let expansion: ReturnType<typeof setTimeout> | undefined;
let hoverScroll: number | undefined;
let error: string | undefined;

const dragSource = new DragSource(tree, event => {
    const item = rowAt(event.target);
    if (item?.row.canMove && item.row.source !== undefined && state.frame && !(event.target as Element).closest('.twisty')) {
        return { frame: state.frame, origin: { type: 'node', node: item.row.source } };
    }
}, vscode.postMessage, gesture => { drag = gesture; });

layout.addEventListener('click', () => {
    if (state.frame) vscode.postMessage({ type: 'layout', frame: state.frame });
});
authoredLayers.addEventListener('click', () => {
    const selection = (state.selectedRows ?? []).flatMap(key => {
        const source = rows.get(key)?.source;
        return source === undefined ? [] : [source];
    });
    if (state.frame && selection.length) vscode.postMessage({ type: 'authoredLayers', frame: state.frame, selection });
});
moveSelection.addEventListener('click', () => {
    const selection = selectedMoveIds();
    if (state.frame && selection.length) vscode.postMessage({ type: 'moveSelection', frame: state.frame, selection });
});

function clearGesture(): void {
    drag = undefined;
    dragSource.clear();
    clearDrop();
}

function cancelDrop(): boolean {
    if (!drag) return false;
    const { id } = drag;
    clearGesture();
    vscode.postMessage({ type: 'endDrag', id, reason: 'cancel' });
    return true;
}

tree.addEventListener('pointerdown', event => { if (event.isPrimary) cancelDrop(); }, true);
cancelDragOnEscape(cancelDrop);
cancelDragOnPointerEnd(() => drag, cancelDrop);

window.addEventListener('message', ({ data }: MessageEvent<ToOutline>) => {
    if (data.type === 'drag') {
        if (drag?.id !== data.gesture.id) clearDrop();
        drag = data.gesture;
        return;
    }
    if (data.type === 'dragEnded') {
        dragSource.retire(data.id);
        if (drag?.id === data.id) {
            drag = undefined;
            clearDrop();
        }
        return;
    }
    if (data.type === 'placement') {
        if (matchDrag(state.frame, drag) && dropPreview.accept(data) && marker) {
            const state = data.error ? 'error' : 'valid';
            marker.dataset.dropState = state;
            dropFeedback.show(data.error ?? data.hint?.description ?? '', state, data.hint?.landing);
        }
        return;
    }
    if (data.type === 'state') {
        if (state.session !== data.state.session || state.mode !== data.state.mode) {
            collapsed.clear();
            collapsedMatches.clear();
            error = undefined;
        }
        const picked = state.selected !== data.state.selected || state.session !== data.state.session;
        state = data.state;
        mode.value = state.mode ?? 'source';
        search.disabled = state.session === undefined;
        tree.setAttribute('aria-multiselectable', String(state.mode === 'source'));
        layout.disabled = !state.frame || !state.selectedRows?.length;
        authoredLayers.hidden = !state.authoredLayerEditsAvailable;
        authoredLayers.disabled = !state.frame || !state.selectedRows?.length;
        const next = JSON.stringify(state.nodes);
        if (next !== key) {
            key = next;
            rows = new Map(state.nodes.map(row => [row.id, row]));
            children = groupChildren(state.nodes);
            refreshFilter();
        }
        moveSelection.disabled = !state.frame || !selectedMoveIds().length;
        if (picked) expandTo(state.selected);
        renderStructure();
        syncRows();
        refreshDrop();
        if (picked && state.selected !== undefined && !drag) elements.get(state.selected)?.scrollIntoView({ block: 'nearest' });
    } else error = data.error;
    updateStatus();
});

tree.addEventListener('click', event => {
    const item = rowAt(event.target);
    if (!item) return;
    if ((event.target as Element).closest('.twisty') && shown.has(item.row.id)) {
        toggle(item.row.id);
        return;
    }
    select(item.row.id, false, event.ctrlKey || event.metaKey || event.shiftKey);
});
tree.addEventListener('dblclick', event => {
    const item = rowAt(event.target);
    if (item && !(event.target as Element).closest('.twisty')) select(item.row.id, true);
});
tree.addEventListener('keydown', event => {
    const item = rowAt(event.target);
    if (!item) return;
    const { id, parent, canMove, source } = item.row;
    const frame = state.frame;
    if (event.altKey && canMove && source !== undefined && frame && (event.key === 'ArrowUp' || event.key === 'ArrowDown')) {
        event.preventDefault();
        const above = event.key === 'ArrowUp';
        const siblings = (children.get(parent) ?? []).filter(row => row.canMove);
        const origin = originOf(item.row);
        const moving = origin.type === 'nodes' ? origin.nodes : [source];
        const index = siblings.findIndex(row => row.id === id);
        const candidates = above ? siblings.slice(0, index).reverse() : siblings.slice(index + 1);
        const sibling = candidates.find(row => row.source !== undefined && !moving.includes(row.source));
        if (sibling?.source !== undefined) vscode.postMessage({ type: 'reorder', frame, origin, anchor: sibling.source, position: above ? 'before' : 'after' });
        return;
    }
    const visible = [...elements.keys()];
    const index = visible.indexOf(id);
    let next: string | undefined;
    switch (event.key) {
        case 'ArrowDown': next = visible[index + 1]; break;
        case 'ArrowUp': next = visible[index - 1]; break;
        case 'Home': next = visible[0]; break;
        case 'End': next = visible.at(-1); break;
        case 'ArrowLeft': if (shown.has(id) && !collapsedRows().has(id)) toggle(id); else next = parent ?? undefined; break;
        case 'ArrowRight': if (collapsedRows().has(id)) toggle(id); else next = shown.get(id)?.[0]?.id; break;
        case 'Enter': select(id, true); break;
        case ' ': select(id, false, event.ctrlKey || event.metaKey || event.shiftKey); break;
        default: return;
    }
    event.preventDefault();
    if (next !== undefined) elements.get(next)?.focus();
});

window.addEventListener('pointermove', event => {
    if (!drag || !matchesPointer(drag, event)) return;
    if (!(event.buttons & 1)) {
        vscode.postMessage({ type: 'endDrag', id: drag.id, reason: 'release' });
        clearDrop();
        return;
    }
    dropPoint = { x: event.clientX, y: event.clientY };
    refreshDrop();
});
window.addEventListener('scroll', updateDropMarker);
window.addEventListener('resize', refreshDrop);
// The held position belongs to the dock viewport while its rows scroll or refresh.
document.documentElement.addEventListener('pointerleave', event => { if (matchesPointer(drag, event)) clearDrop(); });
tree.addEventListener('pointerup', event => {
    if (event.button !== 0 || !matchesPointer(drag, event)) return;
    const target = dropTarget({ x: event.clientX, y: event.clientY });
    if (target && finishDrop(state.frame, drag, { type: 'outline', node: target.node, position: target.position }, vscode.postMessage)) {
        clearGesture();
    }
});
mode.addEventListener('change', () => {
    const value = mode.value as OutlineMode;
    saveSettings();
    vscode.postMessage({ type: 'mode', mode: value });
});
search.addEventListener('input', filterChanged);
search.addEventListener('keydown', event => {
    if (event.key === 'Escape' && search.value) {
        event.preventDefault();
        search.value = '';
        filterChanged();
    } else if (event.key === 'ArrowDown' || event.key === 'Enter') {
        event.preventDefault();
        tree.querySelector<HTMLElement>('[tabindex="0"]')?.focus();
    }
});
if (settings?.mode) vscode.postMessage({ type: 'mode', mode: settings.mode });
vscode.postMessage({ type: 'ready' });

function saveSettings(): void {
    vscode.setState({ mode: mode.value as OutlineMode, filter: search.value });
}

function filterChanged(): void {
    saveSettings();
    const next = search.value.trim();
    if (next === query) return;
    query = next;
    collapsedMatches.clear();
    clearDrop();
    refreshFilter();
    renderStructure();
    updateStatus();
}

function groupChildren(nodes: readonly OutlineRow[]): Map<string | null, OutlineRow[]> {
    const groups = new Map<string | null, OutlineRow[]>();
    for (const row of nodes) {
        const siblings = groups.get(row.parent) ?? [];
        siblings.push(row);
        groups.set(row.parent, siblings);
    }
    return groups;
}

function refreshFilter(): void {
    shown = query ? groupChildren(filterOutline(state.nodes, query)) : children;
}

function collapsedRows(): Set<string> {
    return query ? collapsedMatches : collapsed;
}

function renderStructure(): void {
    const openKey = `${state.session}:${[...collapsedRows()].join(',')}`;
    if (structureKey === openKey && renderedRows === shown) return;
    structureKey = openKey;
    renderedRows = shown;
    render();
}

function updateStatus(): void {
    const empty = state.session === undefined ? 'Open a FerroUI designer to browse its controls.'
        : state.nodes.length === 0 ? 'This preview has no controls in this hierarchy.'
        : query && !shown.size ? 'No controls match the filter.' : '';
    const text = error ?? state.message ?? empty;
    status.textContent = text;
    status.hidden = !text;
    status.classList.toggle('error', Boolean(error));
}

function render(focus = (document.activeElement as HTMLElement | null)?.dataset.node): void {
    elements = new Map();
    const visible: HTMLLIElement[] = [];
    function add(parent: string | null, level: number): void {
        for (const row of shown.get(parent) ?? []) {
            const item = create('li');
            item.setAttribute('role', 'treeitem');
            item.setAttribute('aria-level', String(level + 1));
            item.dataset.node = row.id;
            item.style.setProperty('--level', String(level));
            const branch = shown.has(row.id);
            const open = !collapsedRows().has(row.id);
            const twisty = glyph(branch ? (open ? 'chevron-down' : 'chevron-right') : '', 'twisty');
            if (branch) item.setAttribute('aria-expanded', String(open));
            const label = create('span', row.label);
            label.className = 'outline-label';
            item.append(twisty, glyph(row.canInsert || branch ? 'symbol-structure' : 'symbol-field'), label);
            if (row.name) item.append(Object.assign(create('span', row.name), { className: 'outline-name' }));
            if (row.runtime) {
                const runtime = row.runtime;
                const provenance = runtime.visual && runtime.logical ? 'Visual and logical' : runtime.visual ? 'Visual' : 'Logical';
                const origin = create('span', runtime.source_id === null ? 'Runtime' : 'Source');
                origin.className = 'outline-origin';
                origin.title = provenance;
                item.append(origin);
            }
            if (row.source !== undefined) item.append(dragGrip());
            visible.push(item);
            elements.set(row.id, item);
            if (open) add(row.id, level + 1);
        }
    }
    add(null, 0);
    tree.replaceChildren(...visible);
    syncRows();
    if (focus) elements.get(focus)?.focus({ preventScroll: true });
}

function syncRows(): void {
    const tabbable = state.selected !== undefined && elements.has(state.selected) ? state.selected : elements.keys().next().value;
    for (const [id, element] of elements) {
        element.tabIndex = id === tabbable ? 0 : -1;
        element.toggleAttribute('data-movable', Boolean(state.frame && rows.get(id)?.canMove));
        element.setAttribute('aria-selected', String(state.selectedRows?.includes(id) ?? state.selected === id));
    }
}

function glyph(name: string, variant = ''): HTMLSpanElement {
    const span = create('span');
    span.className = `codicon codicon-${name} ${variant}`;
    span.setAttribute('aria-hidden', 'true');
    return span;
}

function rowAt(target: EventTarget | null) {
    const item = target instanceof Element ? target.closest<HTMLLIElement>('[data-node]') : undefined;
    const row = item && rows.get(item.dataset.node ?? '');
    return item && row ? { item, row } : undefined;
}

function select(id: string, openSource = false, extend = false): void {
    if (!state.frame) return;
    error = undefined;
    vscode.postMessage({ type: 'select', frame: state.frame, id, openSource, extend });
}

function toggle(id: string): void {
    const hidden = collapsedRows();
    if (!hidden.delete(id)) hidden.add(id);
    renderStructure();
    elements.get(id)?.focus({ preventScroll: true });
}

function expandTo(node?: string): void {
    let row = node === undefined ? undefined : rows.get(node);
    while (row && row.parent !== null) {
        collapsedRows().delete(row.parent);
        row = rows.get(row.parent);
    }
}

function selectedMoveIds(): number[] {
    const nodes: number[] = [];
    for (const id of state.selectedRows ?? []) {
        const row = rows.get(id);
        if (!row?.canMove || row.source === undefined) return [];
        nodes.push(row.source);
    }
    return nodes;
}

function originOf(row: OutlineRow): Extract<DragGesture['origin'], { type: 'node' | 'nodes' }> {
    const nodes = selectedMoveIds();
    return nodes.length > 1 && nodes.includes(row.source!) ? { type: 'nodes', nodes, anchor: row.source! }
        : { type: 'node', node: row.source! };
}

function dropTarget({ x, y }: { x: number; y: number }) {
    if (!matchDrag(state.frame, drag)) return undefined;
    const found = rowAt(document.elementFromPoint(x, y));
    if (!found) return undefined;
    const { row, item } = found;
    if (row.source === undefined || state.mode !== 'source') return undefined;
    if (drag.origin.type === 'node' || drag.origin.type === 'nodes') {
        const moving = drag.origin.type === 'nodes' ? drag.origin.nodes : [drag.origin.node];
        for (let ancestor: OutlineRow | undefined = row; ancestor; ancestor = rows.get(ancestor.parent ?? '')) {
            if (ancestor.source !== undefined && moving.includes(ancestor.source)) return undefined;
        }
    }
    const rect = item.getBoundingClientRect();
    const fraction = (y - rect.top) / rect.height;
    const position: OutlinePosition = row.canInsert && (row.parent === null || fraction >= .25 && fraction <= .75)
        ? 'inside' : fraction < .5 ? 'before' : 'after';
    if (position !== 'inside' && !row.canMove) return undefined;
    return { id: row.id, node: row.source, position, item };
}

function refreshDrop(): void {
    updateDropMarker();
    if (dropPoint) hoverScroll ??= requestAnimationFrame(scrollAtEdge);
}

function scrollAtEdge(now: number, previous = now - 16): void {
    hoverScroll = undefined;
    if (!dropPoint || !matchDrag(state.frame, drag) || state.mode !== 'source') return;
    if (dropPoint.x < 0 || dropPoint.x >= innerWidth) return;
    const top = header.getBoundingClientRect().bottom;
    const above = dropPoint.y - top;
    const below = innerHeight - dropPoint.y;
    const edge = Math.min(28, (innerHeight - top) / 3);
    const distance = Math.min(above, below);
    if (distance < 0 || distance >= edge) return;
    const viewport = document.scrollingElement;
    if (!viewport) return;
    const upward = above < below;
    const limit = viewport.scrollHeight - viewport.clientHeight;
    if (upward ? viewport.scrollTop <= 0 : Math.ceil(viewport.scrollTop) >= limit) return;
    const elapsed = Math.min(now - previous, 32);
    const maxSpeed = .65; // CSS pixels per millisecond
    const pixels = Math.max(1, Math.round(elapsed * maxSpeed * (1 - distance / edge)));
    viewport.scrollBy({ top: upward ? -pixels : pixels, behavior: 'instant' });
    hoverScroll = requestAnimationFrame(time => scrollAtEdge(time, now));
}

function updateDropMarker(): void {
    if (!dropPoint) return;
    const target = dropTarget(dropPoint);
    if (!target) { clearMarker(); clearLanding(); return; }
    if (marker === target.item && marker.dataset.drop === target.position) return;
    clearMarker();
    marker = target.item;
    marker.dataset.drop = target.position;
    marker.dataset.dropState = 'pending';
    dropFeedback.show('Checking destination…', 'pending');
    if (matchDrag(state.frame, drag)) {
        const { node, position } = target;
        dropPreview.request(drag.id, state.frame!, { type: 'outline', node, position }, `${node}:${position}`);
    }
    if (target.position === 'inside' && collapsedRows().has(target.id)) {
        expansion = setTimeout(() => {
            collapsedRows().delete(target.id);
            renderStructure();
            refreshDrop();
        }, 480);
    }
}

function clearDrop(): void {
    dropPoint = undefined;
    if (hoverScroll !== undefined) cancelAnimationFrame(hoverScroll);
    hoverScroll = undefined;
    clearMarker();
    clearLanding();
}

function clearMarker(): void {
    if (marker) {
        delete marker.dataset.drop;
        delete marker.dataset.dropState;
    }
    marker = undefined;
    clearTimeout(expansion);
}

function clearLanding(): void {
    dropPreview.clear();
    dropFeedback.clear();
}
