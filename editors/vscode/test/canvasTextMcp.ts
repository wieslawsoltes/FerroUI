import { strict as assert } from 'node:assert';
import * as vscode from 'vscode';
import { authoredCanvasText, type CanvasTextField } from '../src/canvasTextProtocol';
import type { OutlineNode } from '../src/protocol';
import type { McpFixture } from './mcpFixture';

export async function verifyCanvasText({ invoke, content }: McpFixture): Promise<void> {
    assert.equal(authoredCanvasText('One\r\nTwo', 'One\nTwo'), 'One\r\nTwo');
    assert.equal(authoredCanvasText('One\rTwo', 'One\nSecond'), 'One\rSecond');
    assert.equal(authoredCanvasText('One\r\nTwo', 'One\nSecond\nThree'), 'One\r\nSecond\r\nThree');
    assert.equal(authoredCanvasText('One\r\nTwo\rThree', 'One\nTwo\nThree'), 'One\r\nTwo\rThree');
    for (const path of ['PlacementWorkbench.xaml', 'placement_workbench.rs']) {
        const document = await vscode.workspace.openTextDocument(vscode.Uri.joinPath(vscode.workspace.workspaceFolders![0].uri, path));
        const original = document.getText();
        const version = document.version;
        const { session } = content<{ session: number }>(await invoke('designer_open', { path }));
        const outline = async () => content<{ revision: number; nodes: OutlineNode[] }>(await invoke('designer_outline', { session }));
        const { revision, nodes } = await outline();
        const first = nodes.find(node => node.name === 'First');
        const heading = nodes.find(node => node.name === 'Heading');
        const pending = nodes.find(node => node.name === 'Pending');
        assert.ok(first && heading && pending, `${path} exposes the authoring targets`);

        const target = { session, expected_revision: revision, node: first.id };
        const select = async (selection: number[], expected_revision = revision) =>
            content(await invoke('designer_select', { session, expected_revision, selection }));
        const read = async (node = first.id, expected_revision = revision) => content<{ field?: CanvasTextField }>(
            await invoke('designer_canvas_text', { session, expected_revision, node }));
        await select([first.id, heading.id]);
        assert.ok((await invoke('designer_canvas_text', target)).isError, `${path} requires a sole selected control`);
        await select([pending.id]);
        assert.deepEqual(await read(pending.id), {}, `${path} offers no text for the selected panel`);
        const field = { property: 'Text', text: 'First request' };
        assert.ok((await invoke('designer_canvas_text_edit', { ...target, node: pending.id, ...field })).isError);

        await select([first.id]);
        assert.deepEqual(await read(), { field });
        assert.ok((await invoke('designer_canvas_text_edit', { ...target, ...field, property: 'Content' })).isError);
        const noChange = content(await invoke('designer_canvas_text_edit', { ...target, ...field }));
        assert.deepEqual(noChange, { committed: true });
        assert.equal(document.version, version);

        const text = '{Binding OrderTitle} & <"\u{1F9ED}"\\\nLine two';
        const literal = path.endsWith('.xaml')
            ? '"{}{Binding OrderTitle} &amp; &lt;&quot;\u{1F9ED}&quot;\\&#10;Line two"'
            : JSON.stringify(text);
        const expected = original.replace('"First request"', literal);
        assert.deepEqual(content(await invoke('designer_canvas_text_edit', { ...target, property: field.property, text })), { committed: true });
        assert.equal(document.getText(), expected, `${path} edits only the authored literal`);
        assert.ok((await invoke('designer_canvas_text_edit', { ...target, ...field })).isError, `${path} rejects stale text edits`);
        assert.equal(document.getText(), expected);

        const accepted = await outline();
        const current = accepted.nodes.find(node => node.name === 'First');
        assert.ok(current);
        await select([current.id], accepted.revision);
        assert.deepEqual(await read(current.id, accepted.revision), { field: { property: field.property, text } });
        content(await invoke('designer_history', { session, expected_version: document.version, action: 'undo' }));
        assert.equal(document.getText(), original, `${path} restores the literal in one Undo`);

        const tabs = vscode.window.tabGroups.all.flatMap(group => group.tabs)
            .filter(tab => tab.label === path || tab.label === `Design · ${path}`);
        await vscode.window.tabGroups.close(tabs);
    }
    console.log('VS Code MCP edited checked XAML and RSX canvas text, preserved literal encoding, and restored source in one Undo');
}
