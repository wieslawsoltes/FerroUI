import { strict as assert } from 'node:assert';
import * as vscode from 'vscode';
import type { KeyboardFocus, KeyboardInput } from '../src/previewKeyboardProtocol';
import type { McpFixture } from './mcpFixture';

interface KeyboardFrame {
    session: number;
    revision: number;
    version: number;
    selection: number[];
    keyboard_available: boolean;
    focus?: KeyboardFocus | null;
}

export async function verifyCanvasKeyboard({ invoke, content }: McpFixture): Promise<void> {
    for (const [path, source] of [
        ['CanvasKeyboard.xaml', `<StackPanel xmlns="https://github.com/ferroui" Spacing="8">
  <Button Content="Disabled" IsEnabled="False"/>
  <TextBox Name="ReviewNote" Text="Draft"/>
  <CheckBox Name="Approval" Content="Approve"/>
</StackPanel>
`],
        ['canvas_keyboard.rs', `fn review() {
    let _ = rsx! { StackPanel { spacing: 8.0,
        Button { is_enabled: false, "Disabled" }
        TextBox { name: "ReviewNote", text: "Draft" }
        CheckBox { name: "Approval", "Approve" }
    } };
    // The other RSX invocation and surrounding Rust stay untouched.
    let _ = rsx! { TextBlock { "Other view" } };
}
`],
    ] as const) {
        content(await invoke('ferroui_workspace_create', { path, source }));
        const { session } = content<KeyboardFrame>(await invoke('designer_open', { path }));
        const uri = vscode.Uri.joinPath(vscode.workspace.workspaceFolders![0].uri, path);
        const document = await vscode.workspace.openTextDocument(uri);
        const editor = vscode.window.visibleTextEditors.find(editor => editor.document === document);
        const selection = editor?.selections;
        const version = document.version;
        const canvas = (mode: 'select' | 'interact') => invoke('designer_canvas', { session, tab: 'preview', mode });
        content(await canvas('interact'));
        const initial = content<KeyboardFrame>(await invoke('designer_wait', { session }));
        assert.ok(initial.keyboard_available);
        let revision = initial.revision;
        const input = (input: KeyboardInput, expected_revision = revision) =>
            invoke('designer_canvas_keyboard', { session, expected_revision, input });
        const send = async (action: KeyboardInput) => {
            const frame = content<KeyboardFrame>(await input(action));
            assert.ok(frame.revision > revision, 'Keyboard input publishes a new native frame');
            assert.equal(frame.version, version);
            assert.deepEqual(frame.selection, initial.selection);
            revision = frame.revision;
            return frame.focus;
        };
        const key = (key: string) => send({ kind: 'key', key });
        const note = { name: 'ReviewNote', role: 'Edit' };
        assert.deepEqual(await send({ kind: 'focus' }), note);
        assert.ok((await input({ kind: 'text', text: 'Stale' }, initial.revision)).isError);
        await key('Ctrl+A');
        await send({ kind: 'text', text: 'Review 🦀' });
        await key('Space');
        await send({ kind: 'text', text: '東京' });
        assert.equal((await key('Tab'))?.role, 'CheckBox');
        await key('Space');
        assert.deepEqual(await key('Shift+Tab'), note);
        const { nodes } = content<{ nodes: { id: number; name?: string }[] }>(await invoke('designer_outline', { session }));
        const inspect = async (name: string, property: string) => {
            const node = nodes.find(node => node.name === name);
            assert.ok(node, name);
            const { properties } = content<{ properties: { name: string; effective: string }[] }>(
                await invoke('designer_inspect', { session, node: node.id }));
            return properties.find(field => field.name === property)?.effective;
        };
        assert.equal(await inspect('ReviewNote', 'Text'), 'Review 🦀 東京');
        assert.equal((await inspect('Approval', 'IsChecked'))?.toLowerCase(), 'true');
        assert.equal(document.version, version);
        assert.equal(document.getText(), source);
        assert.deepEqual(editor?.selections, selection);
        content(await canvas('select'));
        const tabs = vscode.window.tabGroups.all.flatMap(group => group.tabs)
            .filter(tab => tab.label === path || tab.label === `Design · ${path}`);
        await vscode.window.tabGroups.close(tabs);
    }
    console.log('Design keyboard input traversed XAML and RSX, entered Unicode and activated a checkbox with source and selection preserved');
}
