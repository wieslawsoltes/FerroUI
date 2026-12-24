import type { GridTrackRange, GridTracksCatalog } from './gridTracksProtocol';
import { choose, type StudioContext } from './studioContext';

export async function reorderGridTracks(context: StudioContext, grid: GridTracksCatalog, range: GridTrackRange,
    destination: number | 'choose'): Promise<void> {
    context.ensure();
    const { axis, start, count } = range;
    const { panel } = grid;
    if (panel == null || !grid.writable || !grid.reorderEditable) {
        throw new Error('Open an editable Grid with track reordering support.');
    }
    const tracks = grid.axes.find(item => item.axis === axis)?.tracks;
    if (!tracks || !Number.isSafeInteger(start) || !Number.isSafeInteger(count)
        || start < 0 || count < 1 || count > 128 || start + count > tracks.length) {
        throw new Error('Choose a contiguous range of up to 128 tracks from one Grid axis.');
    }
    if (destination === 'choose') {
        const label = axis === 'rows' ? 'Row' : 'Column';
        const remaining = tracks.map(({ length }, index) => ({ index, length }))
            .filter(({ index }) => index < start || index >= start + count);
        const choices = remaining.map(({ index, length }, destination) => ({
            label: `Before ${label} ${index + 1}`, description: length, destination,
        }));
        choices.push({ label: 'At the end', description: '', destination: remaining.length });
        const options = choices.filter(choice => choice.destination !== start);
        if (!options.length) return;
        const picked = await choose(axis === 'rows' ? 'Move Grid Rows' : 'Move Grid Columns', options);
        if (!picked) return;
        destination = picked.destination;
    }
    if (!Number.isSafeInteger(destination) || destination < 0 || destination > tracks.length - count) {
        throw new Error('Choose a destination within the current Grid axis.');
    }
    if (destination !== start) {
        await context.edit('designer_grid_track_edit', { action: 'reorder', panel, axis, start, count, destination });
    }
}
