import { strict as assert } from 'node:assert';
import * as vscode from 'vscode';
import type { OutlineNode } from '../src/protocol';
import type { SizingModel } from '../src/sizingProtocol';
import type { McpFixture } from './mcpFixture';

export async function verifySizingMcp({ invoke, content }: McpFixture): Promise<void> {
    for (const path of ['ResponsiveSizingWorkbench.xaml', 'responsive_sizing_workbench.rs']) {
        const document = await vscode.workspace.openTextDocument(vscode.Uri.joinPath(vscode.workspace.workspaceFolders![0].uri, path));
        const original = document.getText();
        const version = document.version;
        const xaml = path.endsWith('.xaml');
        const { session } = content<{ session: number }>(await invoke('designer_open', { path }));
        const viewport = async (width: number) => content(await invoke('designer_view', { session, width, height: 260 }));
        const read = async (name = 'Card') => {
            const { revision, nodes } = content<{ revision: number; nodes: OutlineNode[] }>(await invoke('designer_outline', { session }));
            const target = nodes.find(node => node.name === name);
            assert.ok(target, `${path} exposes ${name}`);
            const model = content<SizingModel | null>(await invoke('designer_studio_query', {
                session, tool: 'designer_sizing', arguments: { node: target.id },
            }));
            assert.equal(model?.node, target.id);
            const width = model?.axes.find(axis => axis.axis === 'width');
            const height = model?.axes.find(axis => axis.axis === 'height');
            assert.ok(width && height, `${path} exposes both sizing axes for ${name}`);
            return { revision, node: target.id, owner: model?.owner, width, height };
        };
        const edit = ({ revision, node }: Awaited<ReturnType<typeof read>>, args: object) =>
            invoke('designer_studio_edit', { session, expected_revision: revision, tool: 'designer_sizing_edit', arguments: { node, ...args } });
        const undo = async (expected: string) => {
            content(await invoke('designer_history', { session, expected_version: document.version, action: 'undo' }));
            assert.equal(document.getText(), expected, `${path} restores the previous sizing in one Undo`);
        };
        const fixed = (value: number) => ({ action: 'set_mode', axis: 'width', mode: 'fixed', value });
        const bound = await read('Protected');
        assert.equal(bound.width.supports.fixed.enabled, false);
        assert.ok((await edit(bound, fixed(100))).isError, `${path} preserves a binding or Rust expression`);
        const flow = await read('FlowCard');
        assert.equal(flow.owner?.type, 'StackPanel');
        assert.equal(flow.height.supports.fill.enabled, false);
        assert.ok((await edit(flow, { action: 'set_mode', axis: 'height', mode: 'fill' })).isError);

        await viewport(340);
        const base = await read();
        assert.equal(base.owner?.type, 'Grid');
        assert.equal(base.owner?.name, 'Workspace');
        assert.equal(base.width.mode, 'fixed');
        assert.equal(base.width.effective.size, 140);
        assert.equal(base.width.effective.min, 80);
        assert.equal(base.width.effective.max, 220);
        assert.equal(base.width.actual, 140);
        assert.ok((base.width.slot ?? 0) > 140);
        content(await edit(base, fixed(140)));
        assert.equal(document.version, version);
        assert.equal(document.getText(), original);

        const frame = await read();
        content(await edit(frame, fixed(168)));
        const preferred = xaml ? 'Width="140"' : 'width: 140.0';
        assert.equal(document.getText(), original.replace(preferred, xaml ? 'Width="168"' : 'width: 168.0'));
        assert.ok((await edit(frame, fixed(112))).isError, `${path} rejects an edit from the previous frame`);
        await undo(original);

        content(await edit(await read(), { action: 'set_mode', axis: 'width', mode: 'fit_content' }));
        const fitSource = original.replace(preferred, xaml ? 'Width="NaN"' : 'width: ::core::primitive::f64::NAN');
        assert.equal(document.getText(), fitSource);
        const fit = await read();
        assert.equal(fit.width.mode, 'fit_content');
        assert.equal(fit.width.actual, 96);

        content(await edit(fit, { action: 'set_mode', axis: 'width', mode: 'fill' }));
        const fillSource = xaml ? fitSource.replace('HorizontalAlignment="Left"', 'HorizontalAlignment="Stretch"')
            : fitSource.replace('HorizontalAlignment::Left', '::ferroui_base::layout::HorizontalAlignment::Stretch');
        assert.equal(document.getText(), fillSource);
        const wide = await read();
        assert.equal(wide.width.mode, 'fill');
        assert.equal(wide.width.actual, 220, `${path} clamps Fill to the authored maximum`);
        await viewport(180);
        assert.equal((await read()).width.actual, 180, `${path} follows the narrower Grid allocation`);
        assert.equal(document.getText(), fillSource);
        await viewport(340);

        content(await edit(await read(), { action: 'set_limit', axis: 'width', limit: 'max', value: 192 }));
        const limited = xaml ? fillSource.replace('MaxWidth="220"', 'MaxWidth="192"') : fillSource.replace('max_width: 220.0', 'max_width: 192.0');
        assert.equal(document.getText(), limited);
        const constrained = await read();
        assert.equal(constrained.width.actual, 192);
        content(await edit(constrained, { action: 'set_limit', axis: 'width', limit: 'max', value: null }));
        assert.equal((await read()).width.effective.max, null);
        await undo(limited);
        await undo(fillSource);
        await undo(fitSource);
        await undo(original);

        const tabs = vscode.window.tabGroups.all.flatMap(group => group.tabs)
            .filter(tab => tab.label === path || tab.label === `Design · ${path}`);
        await vscode.window.tabGroups.close(tabs);
    }
    console.log('VS Code MCP applied checked responsive sizing in XAML and RSX, measured reflow, and preserved one-step Undo');
}
