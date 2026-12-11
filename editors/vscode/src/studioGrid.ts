import * as vscode from 'vscode';
import { action, choose, editText, type StudioContext, type StudioItem } from './studioContext';
import type { GridTrackAddress, GridTrackAxis, GridTracksCatalog } from './gridTracksProtocol';
import { reorderGridTracks } from './studioGridReorder';

const axisLabels: Record<GridTrackAxis, string> = { rows: 'Rows', columns: 'Columns' };
const trackLabels: Record<GridTrackAxis, string> = { rows: 'Row', columns: 'Column' };
const batchLabel = 'Set Multiple Track Lengths…';
const maxBatchTracks = 128;

export async function readGridTracks(context: StudioContext): Promise<GridTracksCatalog | undefined> {
    const node = context.node;
    if (node === undefined) return;
    const model = await context.read<GridTracksCatalog>('designer_grid_tracks', { node });
    if (context.panel.language === 'rust' && !context.panel.snapshot?.counterpart.editable) model.writable = false;
    return model;
}

export async function gridItems(context: StudioContext): Promise<StudioItem[]> {
    const grid = await readGridTracks(context);
    if (!grid?.panel) return [{ id: 'grid:empty', label: 'Select a Grid or one of its children' }];
    const panel = grid.panel;
    return [
        action('grid:source', 'Reveal Grid in Source', () => context.reveal(panel), 'go-to-file'),
        ...(canPickBatch(grid) ? [action('grid:batch', batchLabel, () => chooseGridTracks(context, grid), 'list-selection')] : []),
        ...grid.axes.map((axis): StudioItem => ({
            id: `grid:${axis.axis}`,
            label: axisLabels[axis.axis],
            description: axis.tracks ? String(axis.tracks.length) : undefined,
            children: async () => axis.tracks
                ? axis.tracks.map((track, index) => ({
                    id: `grid:${axis.axis}:${index}`,
                    label: `${trackLabels[axis.axis]} ${index + 1}`, description: track.length,
                    run: grid.writable ? () => editGridTrack(context, grid, axis.axis, index) : undefined,
                }))
                : [{ id: `grid:${axis.axis}:error`, label: axis.error ?? 'Grid definitions unavailable', icon: 'info' }],
        })),
    ];
}

export async function chooseGridTrack(context: StudioContext): Promise<void> {
    const grid = await readGridTracks(context);
    if (!grid?.panel) throw new Error('Select a Grid or one of its children.');
    if (!grid.writable) throw new Error('Track editing requires a current Grid with an editable source mapping.');
    const choices = trackChoices(grid);
    if (!choices.length) throw new Error(grid.axes.find(axis => axis.error)?.error ?? 'Grid definitions unavailable.');
    const batch = { label: batchLabel };
    const choice = await choose<(typeof choices)[number] | typeof batch>('Edit Grid tracks',
        canPickBatch(grid) ? [batch, ...choices] : choices);
    if (!choice) return;
    if ('axis' in choice) await editGridTrack(context, grid, choice.axis, choice.index);
    else await chooseGridTracks(context, grid);
}

export async function editGridTrack(context: StudioContext, grid: GridTracksCatalog, axis: GridTrackAxis, index: number): Promise<void> {
    context.ensure();
    const { panel } = grid;
    const tracks = grid.axes.find(item => item.axis === axis)?.tracks;
    const track = tracks?.[index];
    if (panel == null || !grid.writable || !tracks || !track) throw new Error('Choose a track from the current editable Grid.');
    const kinds: { label: string; action: 'set' | 'insert' | 'remove' | 'move'; index: number }[] = [];
    if (track.editable) kinds.push({ label: 'Set track length…', action: 'set', index });
    kinds.push({ label: 'Insert track before…', action: 'insert', index },
        { label: 'Insert track after…', action: 'insert', index: index + 1 });
    if (tracks.length > 1) {
        if (grid.reorderEditable) kinds.push({ label: 'Move Track…', action: 'move', index });
        kinds.push({ label: 'Remove track', action: 'remove', index });
    }
    const selected = await choose(`Grid · ${trackLabels[axis]} ${index + 1}`, kinds);
    if (!selected) return;
    context.ensure();
    if (selected.action === 'move') {
        await reorderGridTracks(context, grid, { axis, start: index, count: 1 }, 'choose');
        return;
    }
    const args = { panel, axis, action: selected.action, index: selected.index };
    if (selected.action === 'remove') {
        await context.edit('designer_grid_track_edit', args);
        return;
    }
    const length = await editGridLength(selected.action === 'set' ? track.length : '*');
    if (length) await context.edit('designer_grid_track_edit', { ...args, length });
}

export async function editGridTracks(context: StudioContext, grid: GridTracksCatalog, tracks: GridTrackAddress[]): Promise<void> {
    context.ensure();
    if (!grid.panel || !grid.writable || !grid.batchEditable) throw new Error('Open an editable Grid with batch track authoring.');
    if (!Array.isArray(tracks) || tracks.length < 1 || tracks.length > maxBatchTracks) {
        throw new Error('Select between 1 and 128 editable Grid tracks.');
    }
    const selected = tracks.map(({ axis, index }) => {
        const definition = grid.axes.find(item => item.axis === axis)?.tracks?.[index];
        if (!Number.isSafeInteger(index) || index < 0 || !definition?.editable) {
            throw new Error('Select editable track lengths from the current Grid.');
        }
        return { axis, index, length: definition.length };
    });
    if (new Set(selected.map(({ axis, index }) => `${axis}:${index}`)).size !== selected.length) {
        throw new Error('Select each Grid track once.');
    }
    const initial = selected.every(track => track.length === selected[0].length) ? selected[0].length : undefined;
    const length = await editGridLength(initial);
    if (!length || length === initial) return;
    await context.edit('designer_grid_track_edit', { action: 'set_batch', panel: grid.panel,
        tracks: selected.map(({ axis, index }) => ({ axis, index, length })) });
}

function trackChoices(grid: GridTracksCatalog) {
    return grid.axes.flatMap(({ axis, tracks = [] }) => tracks.map(({ length, editable }, index) => ({
        label: `${trackLabels[axis]} ${index + 1}`, description: length, axis, index, editable,
    })));
}

function canPickBatch(grid: GridTracksCatalog): boolean {
    return Boolean(grid.writable && grid.batchEditable && trackChoices(grid).filter(item => item.editable).length > 1);
}

async function chooseGridTracks(context: StudioContext, grid: GridTracksCatalog): Promise<void> {
    context.ensure();
    const choices = trackChoices(grid).filter(item => item.editable);
    const tracks = await vscode.window.showQuickPick(choices, { title: 'Set Multiple Track Lengths', canPickMany: true,
        matchOnDescription: true, placeHolder: 'Choose the rows and columns to edit', ignoreFocusOut: true });
    if (tracks?.length) await editGridTracks(context, grid, tracks);
}

async function editGridLength(value?: string): Promise<string | undefined> {
    const input = await editText('Track length in logical pixels, star units, or Auto', value, draft => {
        const length = draft.trim();
        if (length.toLowerCase() === 'auto' || length === '*') return;
        const number = length.endsWith('*') ? length.slice(0, -1).trimEnd() : length;
        if (!/^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?$/.test(number)
            || !Number.isFinite(Number(number)) || Number(number) < 0) {
            return 'Enter a finite nonnegative length such as 120, Auto, or 2*.';
        }
    });
    return input?.trim();
}
