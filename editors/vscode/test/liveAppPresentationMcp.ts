import { strict as assert } from 'node:assert';
import type { LayoutSampleComparison } from '../src/layoutSampleProtocol';
import * as vscode from 'vscode';
import type { RuntimeNode, RuntimeViewChange, RuntimeViewSnapshot } from '../src/runtimeProtocol';
import type { AppRuntime } from '../src/runtimeTargets';
import { runtimeNodePath } from '../src/runtimeTree';
import type { McpFixture } from './mcpFixture';
import { until } from './wait';

export function liveAppView({ invoke, content }: McpFixture, runtime: AppRuntime) {
    return async () => content<RuntimeViewSnapshot>(await invoke('ferroui_live_app_view', { runtime }));
}

export function liveAppControl(view: RuntimeViewSnapshot, change: RuntimeViewChange) {
    return { runtime: view.runtime, expected_generation: view.generation, expected_revision: view.revision, change };
}

export async function verifyLiveAppPresentation(mcp: McpFixture, left: AppRuntime, right: AppRuntime, heading: number) {
    const { invoke, content } = mcp;
    const read = liveAppView(mcp, left);
    const readOther = liveAppView(mcp, right);
    const original = await read();
    const other = await readOther();
    assert.ok(original.window !== null && original.frame !== null);
    assert.ok(original.windows.some(window => window.node_id === original.window));
    const control = (view: RuntimeViewSnapshot, change: RuntimeViewChange) => invoke('ferroui_live_app_control', liveAppControl(view, change));
    const change = async (view: RuntimeViewSnapshot, action: RuntimeViewChange) => content<RuntimeViewSnapshot>(await control(view, action));
    type FrameAction = (frame: number) => Extract<RuntimeViewChange, { frame: number }>;
    const controlCurrentFrame = async (before: RuntimeViewSnapshot, action: FrameAction) => {
        let accepted: Awaited<ReturnType<typeof control>> | undefined;
        await until(async () => {
            const current = await read();
            assert.deepEqual([current.runtime, current.generation, current.revision, current.window],
                [before.runtime, before.generation, before.revision, before.window],
                'Frame polling must preserve the Live App editor identity');
            assert.ok(current.frame !== null);
            const result = await control(current, action(current.frame));
            // A native poll can replace pixels between reading the view and sending the tool call.
            if (result.isError && result.content[0]?.text === 'The Live App frame changed. Read the current view.') return false;
            accepted = result;
            return true;
        });
        assert.ok(accepted);
        return accepted;
    };
    const changeCurrentFrame = async (view: RuntimeViewSnapshot, action: FrameAction) =>
        content<RuntimeViewSnapshot>(await controlCurrentFrame(view, action));

    const filter = { action: 'filter', field: 'treeFilter', query: 'Heading' } as const;
    const configuration = vscode.workspace.getConfiguration('ferroui.mcp');
    const previousWrites = configuration.inspect<boolean>('allowWrites')?.globalValue;
    try {
        await configuration.update('allowWrites', false, vscode.ConfigurationTarget.Global);
        assert.match((await control(original, filter)).content[0]?.text ?? '', /allowWrites/);
        assert.equal((await read()).treeFilter, original.treeFilter);
    } finally { await configuration.update('allowWrites', previousWrites, vscode.ConfigurationTarget.Global); }

    const hierarchy = content<{ result: RuntimeNode[] }>(await invoke('ferroui_runtime_query', {
        runtime: left, expected_generation: original.generation, tool: 'get_tree',
        arguments: { node_id: original.window, tree: 'visual', depth: 10 },
    })).result;
    const branch = runtimeNodePath(hierarchy, heading)?.at(-2)?.node_id;
    assert.ok(branch !== undefined, 'The native heading has a branch in the accepted hierarchy');
    const initialView = await read();
    const fold = (frame: number) => ({ action: 'disclosure', node: branch, frame, expanded: false } as const);
    const closed = await changeCurrentFrame(initialView, fold);
    assert.deepEqual(closed.disclosure, { collapsed: [branch] });
    const filtered = await change(closed, filter);
    const stale = await control(original, { action: 'hierarchy', hierarchy: 'logical' });
    assert.match(stale.content[0]?.text ?? '', /Live App editor changed/);
    assert.equal(filtered.treeFilter, 'Heading');
    const foldedSearch = await changeCurrentFrame(filtered, fold);
    assert.deepEqual(foldedSearch.disclosure, { collapsed: [branch], search: { query: 'heading', collapsed: [branch] } });
    const currentHeading = await read();
    const selected = await changeCurrentFrame(currentHeading, frame => ({ action: 'select', node: heading, frame, view: 'properties' }));
    assert.deepEqual(selected.selection, { node: heading, view: 'properties' });
    assert.deepEqual(selected.disclosure, { collapsed: [branch], search: { query: 'heading', collapsed: [] } });
    const layout = { runtime: left, expected_generation: selected.generation, expected_revision: selected.revision };
    const comparison = content<LayoutSampleComparison>(await invoke('ferroui_live_app_compare_layout', layout));
    assert.equal(comparison.label, 'Heading');
    assert.equal(comparison.reference.kind, 'runtime');
    assert.ok(comparison.reference.sample.border.width > 0);
    assert.ok((await invoke('ferroui_live_app_compare_layout', { ...layout, expected_generation: selected.generation + 10_000 })).isError);
    content(await invoke('ferroui_runtime_open', { runtime: left }));
    const cleared = await change(await read(), { ...filter, query: '' });
    assert.deepEqual(cleared.disclosure.collapsed, [branch]);
    const inspecting = await change(cleared, { action: 'filter', field: 'propertyFilter', query: 'Text' });
    assert.equal(inspecting.propertyFilter, 'Text');
    const interacting = await change(inspecting, { action: 'mode', mode: 'interact' });
    assert.equal(interacting.mode, 'interact');
    const unknown = await control(interacting, { action: 'window', window: Number.MAX_SAFE_INTEGER });
    assert.match(unknown.content[0]?.text ?? '', /current Live App window/);
    const same = await change(interacting, { action: 'window', window: original.window });
    assert.equal(same.revision, interacting.revision);

    const automation = await change(same, { action: 'hierarchy', hierarchy: 'automation' });
    assert.equal(automation.hierarchy, 'automation');
    assert.deepEqual(automation.disclosure, { collapsed: [] });
    assert.equal(automation.selection, null);
    await until(async () => (await read()).frame !== null);
    const beforeRefresh = await read();
    const refreshing = await change(beforeRefresh, { action: 'refresh' });
    assert.equal(refreshing.generation, original.generation);
    assert.equal(refreshing.window, original.window);
    assert.equal(refreshing.frame, null);
    await until(async () => (await read()).frame !== null);
    const current = await read();
    assert.ok(current.frame! > beforeRefresh.frame!);
    const expired = await control(current, { action: 'select', node: original.window, frame: beforeRefresh.frame!, view: 'properties' });
    assert.match(expired.content[0]?.text ?? '', /Live App frame changed/);
    const expiredDisclosure = await control(current, fold(beforeRefresh.frame!));
    assert.match(expiredDisclosure.content[0]?.text ?? '', /Live App frame changed/);
    const missingBranch = await controlCurrentFrame(current, frame => ({ ...fold(frame), node: Number.MAX_SAFE_INTEGER }));
    assert.match(missingBranch.content[0]?.text ?? '', /Choose a branch/);
    const diagnostics = await changeCurrentFrame(current, frame => ({ action: 'select', node: original.window!, frame, view: 'diagnostics' }));
    assert.deepEqual(diagnostics.selection, { node: original.window, view: 'diagnostics' });
    const unchanged = await readOther();
    assert.equal(unchanged.generation, other.generation);
    assert.equal(unchanged.revision, other.revision, 'Presentation commands stay pinned to their own editor');
    console.log('Live App MCP verified checked selection, branch disclosure, filters, hierarchy, mode and refresh in two native app editors');
    return diagnostics;
}
