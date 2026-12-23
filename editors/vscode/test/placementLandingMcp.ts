import { strict as assert } from 'node:assert';
import * as vscode from 'vscode';
import type { DropHint, OutlineNode } from '../src/protocol';
import type { McpFixture } from './mcpFixture';
import { verifySelectionNavigation } from './selectionNavigationMcp';

export async function verifyPlacementLanding({ invoke, content }: McpFixture): Promise<void> {
    const open = async (path: string) => {
        const document = await vscode.workspace.openTextDocument(vscode.Uri.joinPath(vscode.workspace.workspaceFolders![0].uri, path));
        const { session } = content<{ session: number }>(await invoke('designer_open', { path }));
        const outline = async () => content<{ revision: number; nodes: OutlineNode[] }>(await invoke('designer_outline', { session }));
        const hint = async (args: object) => content<DropHint>(await invoke('designer_placement_hint', { session, ...args }));
        const close = async () => {
            const tabs = vscode.window.tabGroups.all.flatMap(group => group.tabs)
                .filter(tab => tab.label === path || tab.label === `Design · ${path}`);
            await vscode.window.tabGroups.close(tabs);
        };
        return { session, document, outline, hint, close };
    };

    const board = await open('NestedPlacementWorkbench.xaml');
    const original = board.document.getText();
    const version = board.document.version;
    content(await invoke('designer_view', { session: board.session, width: 800, height: 640 }));
    const { revision, nodes } = await board.outline();
    const moving = named(nodes, 'Moving');
    const source = { node: moving.id, expected_revision: revision };
    for (const name of ['GridTarget', 'StackTarget', 'WrapTarget', 'FlexTarget', 'DockTarget']) {
        const target = named(nodes, name);
        assert.ok(target.bounds, `${name} has measured bounds`);
        const { x, y, width, height } = target.bounds;
        const { landing, bounds } = await board.hint({ ...source, x: x + width * .8, y: y + height * .8 });
        assert.ok(landing && bounds, `${name} exposes an accepted measured landing`);
        assert.equal(landing.owner, target.id);
        assert.deepEqual(landing.path.map(item => item.name), ['Workspace', 'ReviewScroll', 'ReviewBody', name]);
        assert.deepEqual(landing.items.map(item => item.node), [moving.id]);
        if (name === 'GridTarget') assert.notEqual(landing.container, landing.owner, 'The edit uses the Grid.Children property element');
    }
    const body = named(nodes, 'ReviewBody');
    const tail = named(nodes, 'ScrollTail');
    assert.ok(body.bounds && tail.bounds);
    const scroll = await board.hint({ ...source, x: body.bounds.x + body.bounds.width * .8, y: tail.bounds.y + 12 });
    assert.equal(scroll.landing?.owner, body.id, 'The drop targets the authored scrolling body');
    const toolbox = content<{ assets: { id: string; title: string }[] }>(await invoke('designer_toolbox', { session: board.session }));
    const button = toolbox.assets.find(asset => asset.title === 'Button');
    assert.ok(button);
    const insertion = await board.hint({ expected_revision: revision, asset: button.id, anchor: named(nodes, 'StackTarget').id, position: 'inside' });
    assert.deepEqual(insertion.landing?.items, [{ type: 'Button' }], 'A draft insertion has a type and no authored ID');
    assert.equal(insertion.landing?.before?.node, named(nodes, 'StackPeer').id);
    assert.ok((await invoke('designer_placement_hint', { session: board.session, ...source, x: -1, y: 20 })).isError);

    const navigation = { session: board.session, expected_revision: revision };
    content(await invoke('designer_select', { ...navigation, selection: [named(nodes, 'GridPeer').id] }));
    const parent = content<{ nodes: number[] }>(await invoke('designer_select_related', { ...navigation, direction: 'parent' }));
    assert.deepEqual(parent.nodes, [named(nodes, 'GridTarget').id], 'Authored navigation skips the Grid.Children declaration');
    assert.equal(board.document.version, version);
    assert.equal(board.document.getText(), original);
    await board.close();

    for (const path of ['PlacementWorkbench.xaml', 'placement_workbench.rs']) {
        const view = await open(path);
        const original = view.document.getText();
        const version = view.document.version;
        const frame = await view.outline();
        const [first, second, resolved, heading, summary] = ['First', 'Second', 'Resolved', 'Heading', 'Summary']
            .map(name => named(frame.nodes, name));
        const request = { expected_revision: frame.revision, anchor: summary.id, position: 'before',
            selection: [second.id, first.id], moving_anchor: second.id };
        const { landing } = await view.hint(request);
        assert.ok(landing, `${path} reports the checked Outline placement`);
        assert.equal(landing.owner, resolved.id);
        assert.equal(landing.index, 1);
        assert.deepEqual(landing.items.map(item => item.node), [first.id, second.id]);
        assert.equal(landing.before?.node, heading.id);
        assert.equal(landing.after?.node, summary.id);
        assert.equal(view.document.version, version);

        const edit = { session: view.session, ...request };
        content(await invoke('designer_place', edit));
        const updated = await view.outline();
        const owner = named(updated.nodes, 'Resolved');
        assert.deepEqual(updated.nodes.filter(node => node.parent === owner.id).map(node => node.name), ['Heading', 'First', 'Second', 'Summary']);
        if (path.endsWith('.rs')) {
            assert.match(view.document.getText(), /\/\/ A source-only comment\./);
            assert.match(view.document.getText(), /on_click: \|_\| handle\(\)/);
        }
        assert.ok((await invoke('designer_place', edit)).isError, `${path} rejects an expired placement`);
        content(await invoke('designer_history', { session: view.session, expected_version: view.document.version, action: 'undo' }));
        assert.equal(view.document.getText(), original, `${path} restores the complete move in one Undo`);
        await verifySelectionNavigation({ invoke, content }, view.session, view.document);
        await view.close();
    }
}

function named(nodes: OutlineNode[], name: string): OutlineNode {
    const node = nodes.find(item => item.name === name);
    assert.ok(node, `Find ${name} in the authored Outline`);
    return node;
}
