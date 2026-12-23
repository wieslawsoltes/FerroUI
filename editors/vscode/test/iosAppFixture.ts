import { strict as assert } from 'node:assert';
import * as vscode from 'vscode';
import type { RuntimeSummary } from '../src/runtimeConnections';
import type { RuntimeNode } from '../src/runtimeProtocol';
import type { McpFixture } from './mcpFixture';
import { until } from './wait';

export function contactReviewDocument(folder: vscode.Uri) {
    return vscode.workspace.openTextDocument(vscode.Uri.joinPath(folder, 'src/iOS/FerroUI.iOS/examples/simulator_inspector.rs'));
}

export async function contactReviewCount({ invoke, content }: McpFixture, { runtime, generation }: RuntimeSummary): Promise<number> {
    const { result: [counter] } = content<{ result: RuntimeNode[] }>(await invoke('ferroui_runtime_query', {
        runtime, expected_generation: generation, tool: 'find_elements', arguments: { name: 'ReviewedCount' },
    }));
    const value = /^(\d+) contacts reviewed$/.exec(counter?.text ?? '');
    assert.ok(value, 'The Contact Review fixture reports its current count');
    return Number(value[1]);
}

export async function verifyContactReview(mcp: McpFixture, app: RuntimeSummary, document: vscode.TextDocument): Promise<number> {
    const { invoke, content } = mcp;
    const { runtime, generation } = app;
    assert.ok(generation);
    const request = { runtime, expected_generation: generation };
    const query = async <T>(tool: string, args: object = {}) => content<{ result: T }>(await invoke('ferroui_runtime_query', {
        ...request, tool, arguments: args,
    })).result;
    const windows = await query<RuntimeNode[]>('list_windows');
    assert.equal(windows.length, 1);
    const [window] = windows;
    const [tree] = await query<RuntimeNode[]>('get_tree', { node_id: window.node_id, depth: 12 });
    assert.equal(tree?.node_id, window.node_id);
    assert.ok(tree?.children?.length, 'The native window has a visual hierarchy');
    const screenshot = async () => {
        const reply = await invoke('ferroui_runtime_query', { ...request, tool: 'screenshot', arguments: { node_id: window.node_id } });
        assert.equal(content<{ generation: number }>(reply).generation, generation);
        const png = Buffer.from(reply.content.find(item => item.type === 'image')?.data ?? '', 'base64');
        assert.equal(png.subarray(1, 4).toString(), 'PNG');
        assert.ok(png.readUInt32BE(16) > 200 && png.readUInt32BE(20) > 400);
        return png;
    };
    const before = await screenshot();
    const [button] = await query<RuntimeNode[]>('find_elements', { name: 'ReviewContact' });
    assert.equal(button?.name, 'ReviewContact');
    const { source } = content<{ source: { uri: string; language: string; position: { line: number }; canApply: boolean } | null }>(
        await invoke('ferroui_runtime_source', { runtime, node: button.node_id }));
    assert.ok(source, 'The Contact Review control resolves to its authored source');
    assert.equal(source.uri, document.uri.toString());
    assert.equal(source.language, 'rust');
    assert.ok(document.lineAt(source.position.line).text.includes('ReviewContact'));
    assert.equal(source.canApply, true);

    const count = await contactReviewCount(mcp, app);
    content(await invoke('ferroui_runtime_call', { ...request, tool: 'click', arguments: { node_id: button.node_id } }));
    await until(async () => await contactReviewCount(mcp, app) === count + 1);
    await until(async () => !(await screenshot()).equals(before));
    return button.node_id;
}
