import type { GridTrackHandle, GridTrackRange, GridTracksCatalog } from '../src/gridTracksProtocol';
import type { Point } from '../src/protocol';

export interface TrackMoveDraft {
    destination: number;
    guide: { start: Point; end: Point };
}

export function trackMoveGesture(catalog: GridTracksCatalog, origin: GridTrackHandle,
    range: GridTrackRange): ((delta: Point) => TrackMoveDraft | undefined) | undefined {
    const { geometry } = catalog;
    const axis = catalog.axes.find(axis => axis.axis === range.axis);
    if (!geometry || !axis?.tracks) return;
    const handles = geometry.handles.filter(handle => handle.axis === range.axis);
    if (handles.length !== axis.tracks.length || handles.length <= range.count) return;
    const lateral = geometry.handles.find(handle => handle.axis !== range.axis)?.vector;
    if (!lateral) return;
    const { vector, position } = origin;
    const determinant = cross(vector, lateral);
    if (!Number.isFinite(determinant) || determinant === 0) return;
    const along = (delta: Point) => cross(delta, lateral) / determinant;
    const across = (delta: Point) => cross(vector, delta) / determinant;
    const relative = (point: Point) => ({ x: point.x - position.x, y: point.y - position.y });
    const project = (x: number, y: number) => ({
        x: position.x + x * vector.x + y * lateral.x,
        y: position.y + x * vector.y + y * lateral.y,
    });
    const rail = geometry.lines.find(({ start, end }) => {
        const from = relative(start), to = relative(end);
        return Math.abs(along(from) - along(to)) < 0.0001 && Math.abs(across(from) - across(to)) > 0.0001;
    });
    if (!rail) return;
    const near = across(relative(rail.start)), far = across(relative(rail.end));
    const remaining = handles.filter(handle => handle.index < range.start || handle.index >= range.start + range.count)
        .sort((a, b) => a.index - b.index)
        .map(handle => ({ end: along(relative(handle.position)), value: handle.value }));
    return delta => {
        const crossAxisPosition = across(delta);
        if (crossAxisPosition < Math.min(near, far) || crossAxisPosition > Math.max(near, far)) return;
        const at = along(delta);
        const before = remaining.findIndex(track => at < track.end - track.value / 2);
        const destination = before < 0 ? remaining.length : before;
        const boundary = before < 0 ? remaining.at(-1)!.end : remaining[before].end - remaining[before].value;
        return { destination, guide: { start: project(boundary, near), end: project(boundary, far) } };
    };
}

function cross(a: Point, b: Point): number { return a.x * b.y - a.y * b.x; }
