import { strict as assert } from 'node:assert';
import * as vscode from 'vscode';
import type { MarqueeArea } from '../src/marqueeProtocol';
import type { OutlineNode } from '../src/protocol';
import type { McpFixture } from './mcpFixture';

export async function verifyCanvasMarquee({ invoke, content }: McpFixture): Promise<void> {
    for (const path of ['PlacementWorkbench.xaml', 'placement_workbench.rs']) {
        const document = await vscode.workspace.openTextDocument(vscode.Uri.joinPath(vscode.workspace.workspaceFolders![0].uri, path));
        const original = document.getText();
        const version = document.version;
        const { session } = content<{ session: number }>(await invoke('designer_open', { path }));
        const canvas = content<{ marquee: boolean }>(await invoke('designer_canvas', { session, tab: 'preview', mode: 'select', marquee: true }));
        assert.equal(canvas.marquee, true);

        const { revision, nodes } = content<{ revision: number; nodes: OutlineNode[] }>(await invoke('designer_outline', { session }));
        const first = nodes.find(node => node.name === 'First');
        const second = nodes.find(node => node.name === 'Second');
        const heading = nodes.find(node => node.name === 'Heading');
        assert.ok(first?.bounds && second && heading, `${path} exposes the nested authored controls`);
        const { x, y, width, height } = first.bounds;
        assert.ok(width > 0 && height > 0, `${path} measures the first control`);
        const inside = { start: { x: x + width / 4, y: y + height / 4 }, end: { x: x + width / 2, y: y + height / 2 } };
        const enclosing = { start: { x: x - 0.25, y: y - 0.25 }, end: { x: x + width + 0.25, y: y + height + 0.25 } };
        const apply = async (area: Omit<MarqueeArea, 'mode'>, mode?: MarqueeArea['mode']) => content<{ nodes: number[] }>(
            await invoke('designer_canvas_marquee', { session, expected_revision: revision, ...area, mode })).nodes;
        const wait = async () => content<{ revision: number; selection: number[] }>(await invoke('designer_wait', { session }));

        assert.deepEqual(await apply(inside), [], `${path} requires containment left to right`);
        const crossing = await apply({ start: { x: inside.end.x, y: inside.start.y }, end: { x: inside.start.x, y: inside.end.y } });
        assert.ok(crossing.includes(first.id) && !crossing.includes(second.id) && !crossing.includes(heading.id),
            `${path} selects intersecting controls right to left`);
        assert.deepEqual((await wait()).selection, crossing);
        assert.deepEqual(await apply(enclosing), [first.id]);

        content(await invoke('designer_select', { session, expected_revision: revision, selection: [heading.id] }));
        assert.deepEqual(await apply(enclosing, 'add'), [heading.id, first.id], `${path} keeps the original selection order`);
        assert.deepEqual(await apply(enclosing, 'toggle'), [heading.id]);
        assert.deepEqual(await apply(enclosing, 'toggle'), [heading.id, first.id]);
        assert.deepEqual(await apply(enclosing, 'subtract'), [heading.id]);
        assert.deepEqual((await wait()).selection, [heading.id]);

        content(await invoke('designer_view', { session, refresh: true }));
        const current = await wait();
        assert.notEqual(current.revision, revision);
        const stale = await invoke('designer_canvas_marquee', { session, expected_revision: revision, ...enclosing });
        assert.ok(stale.isError, `${path} rejects a stale marquee`);
        assert.deepEqual((await wait()).selection, current.selection);
        assert.equal(document.version, version);
        assert.equal(document.getText(), original);

        const tabs = vscode.window.tabGroups.all.flatMap(group => group.tabs)
            .filter(tab => tab.label === path || tab.label === `Design · ${path}`);
        await vscode.window.tabGroups.close(tabs);
    }
    console.log('VS Code MCP applied directional marquee modes to nested XAML and RSX controls, rejected stale frames, and preserved source');
}
