import { strict as assert } from 'node:assert';
import type { TextDocument } from 'vscode';
import type { OutlineNode } from '../src/protocol';
import type { SelectionDirection } from '../src/selectionNavigationProtocol';
import type { McpFixture } from './mcpFixture';

export async function verifySelectionNavigation({ invoke, content }: McpFixture, session: number, document: TextDocument): Promise<void> {
    const original = document.getText();
    const version = document.version;
    const wait = async () => content<{ revision: number; selection: number[] }>(await invoke('designer_wait', { session }));
    const outline = async () => {
        const { revision, nodes } = content<{ revision: number; nodes: OutlineNode[] }>(await invoke('designer_outline', { session }));
        const find = (name: string) => {
            const node = nodes.find(item => item.name === name);
            assert.ok(node, `${name} is authored in the preview`);
            return node.id;
        };
        return { revision, pending: find('Pending'), first: find('First'), second: find('Second') };
    };
    const select = async (node: number, expected_revision: number) =>
        content(await invoke('designer_select', { session, expected_revision, selection: [node] }));
    const navigate = async (direction: SelectionDirection, expected_revision: number) =>
        content<{ nodes: number[] }>(await invoke('designer_select_related', { session, expected_revision, direction })).nodes;
    const hide = async (node: number, expected_revision: number, hidden: boolean) => {
        const { layer_epoch, scope_epoch } = content<{ layer_epoch: number; scope_epoch: number }>(
            await invoke('designer_studio_query', { session, tool: 'designer_layers', arguments: {} }));
        content(await invoke('designer_studio_present', { session, expected_revision, tool: 'designer_layer',
            arguments: { action: 'set_hidden', nodes: [node], hidden, expected_layer_epoch: layer_epoch, expected_scope_epoch: scope_epoch } }));
    };

    const { revision, pending, first, second } = await outline();
    await select(pending, revision);
    const draft = content<{ nodes: number[] }>(await invoke('designer_studio_query', {
        session, tool: 'designer_layer_navigation', arguments: { nodes: [pending], direction: 'children' },
    }));
    assert.deepEqual(draft.nodes, [first, second]);
    assert.deepEqual((await wait()).selection, [pending], 'A native selection plan leaves the current selection in place');
    assert.deepEqual(await navigate('children', revision), draft.nodes);
    assert.deepEqual(await navigate('next', revision), [second]);
    assert.deepEqual(await navigate('next', revision), [first], 'Sibling traversal wraps in source order');
    assert.deepEqual(await navigate('previous', revision), [second]);
    assert.deepEqual(await navigate('peers', revision), [first, second]);
    assert.deepEqual(await navigate('parent', revision), [pending]);
    assert.equal((await wait()).revision, revision, 'Selection navigation retains the accepted native frame');

    await hide(second, revision, true);
    const current = await outline();
    assert.notEqual(current.revision, revision);
    await select(current.pending, current.revision);
    const stale = await invoke('designer_select_related', { session, expected_revision: revision, direction: 'children' });
    assert.ok(stale.isError, 'Selection navigation rejects a retired frame');
    assert.deepEqual((await wait()).selection, [current.pending]);
    assert.deepEqual(await navigate('children', current.revision), [current.first], 'Hidden siblings are skipped');
    await hide(current.second, current.revision, false);
    assert.equal(document.version, version);
    assert.equal(document.getText(), original);
}
