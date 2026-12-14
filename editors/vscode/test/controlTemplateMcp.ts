import { strict as assert } from 'node:assert';
import * as vscode from 'vscode';
import type { OutlineNode } from '../src/protocol';
import type { TemplateExtractionDraft, TemplateExtractionOwner } from '../src/templateExtractionReview';
import type { McpFixture } from './mcp';

interface Model {
    model: string;
    slots: {
        property: string;
        value: { kind: string; key?: string };
        canCopyInline: boolean;
        localDefinition?: number;
        includedDefinition?: { uri: string; property?: string; key?: string };
        extractionOwners?: TemplateExtractionOwner[];
    }[];
    resources: { key: string; node: number }[];
    includedResources: { key: string }[];
}

export async function verifyControlTemplate(fixture: McpFixture): Promise<void> {
    const { invoke, content } = fixture;
    const root = vscode.workspace.workspaceFolders![0].uri;
    const path = 'ControlTemplateWorkbench.xaml';
    const source = await vscode.workspace.openTextDocument(vscode.Uri.joinPath(root, path));
    const original = source.getText();
    const { session } = content<{ session: number }>(await invoke('designer_open', { path }));
    const read = async (name: string) => {
        content(await invoke('designer_wait', { session }));
        const { revision, nodes } = content<{ revision: number; nodes: OutlineNode[] }>(await invoke('designer_outline', { session }));
        const node = nodes.find(node => node.name === name)?.id;
        assert.ok(node);
        const model = content<Model>(await invoke('designer_studio_query', { session, tool: 'designer_item_templates',
            arguments: { node, property: 'Template' }, selection: [node] }));
        assert.equal(model.slots[0]?.property, 'Template');
        return { revision, node, model };
    };
    const apply = (report: Awaited<ReturnType<typeof read>>, action: object, present = false) =>
        invoke(present ? 'designer_studio_present' : 'designer_studio_edit', { session, expected_revision: report.revision,
            tool: 'designer_item_template', selection: [report.node], arguments: {
                node: report.node, property: 'Template', expected_model: report.model.model, ...action,
            } });
    const undo = async () => {
        content(await invoke('designer_history', { session, expected_version: source.version, action: 'undo' }));
        assert.equal(source.getText(), original);
    };
    content(await invoke('designer_wait', { session }));
    const { nodes } = content<{ nodes: OutlineNode[] }>(await invoke('designer_outline', { session }));
    const shared = nodes.find(node => node.name === 'SharedAction');
    assert.ok(shared);
    const inspection = content<{ controlTemplate: boolean }>(await invoke('designer_inspect', { session, node: shared.id }));
    assert.equal(inspection.controlTemplate, true);
    const ready = await read('SharedAction');
    assert.ok(!ready.model.resources.some(resource => resource.key === 'InputOnly'));
    assert.ok(ready.model.includedResources.some(resource => resource.key === 'SharedButton'));
    assert.equal(ready.model.slots[0].includedDefinition?.property, 'Template');
    assert.ok(ready.model.slots[0].canCopyInline);
    const opened = content<{ opened_session: number }>(await apply(ready, { action: 'preview' }, true));
    assert.notEqual(opened.opened_session, session);
    const definition = content<{ revision: number }>(await invoke('designer_wait', { session: opened.opened_session }));
    const { scope } = content<{ scope: { definition: { title: string } } }>(await invoke('designer_studio_query', {
        session: opened.opened_session, tool: 'designer_definition_scope', arguments: {},
    }));
    assert.equal(scope.definition.title, 'SharedButton');
    content(await invoke('designer_studio_present', { session: opened.opened_session, expected_revision: definition.revision,
        tool: 'designer_definition', arguments: { action: 'exit' } }));

    content(await apply(await read('SharedAction'), { action: 'copy_inline' }));
    assert.match(source.getText(), /<Button\.Template>\s*<(?:\w+:)?ControlTemplate[^>]*TargetType="Button"/);
    assert.match(source.getText(), /TemplateBinding Content/);
    assert.ok(!source.getText().includes('Template="{StaticResource SharedButton}"'));
    await undo();
    const nativeImage = () => nativeTemplateFrame(fixture, session);
    const local = await read('LocalAction');
    assert.equal(local.model.slots[0].canCopyInline, true);
    const before = await nativeImage();
    content(await apply(local, { action: 'copy_inline' }));
    assert.match(source.getText(), /x:Key="LocalButton_LocalInk" Color="#FF20657B"/);
    assert.match(source.getText(), /StaticResource 'LocalButton_LocalInk'/);
    assert.match(source.getText(), /Name="SecondLocalAction"[^>]+Template="\{StaticResource LocalButton\}"/);
    assert.equal(await nativeImage(), before);
    await undo();

    const inherited = await read('InheritedAction');
    assert.equal(inherited.model.slots[0].value.kind, 'unset');
    assert.ok(inherited.model.slots[0].localDefinition);
    assert.equal(inherited.model.slots[0].canCopyInline, true);
    content(await apply(inherited, { action: 'preview' }, true));
    const scoped = content<{ revision: number }>(await invoke('designer_wait', { session }));
    content(await invoke('designer_studio_present', { session, expected_revision: scoped.revision,
        tool: 'designer_definition', arguments: { action: 'exit' } }));
    const inheritedBefore = await nativeImage();
    content(await apply(await read('InheritedAction'), { action: 'copy_inline' }));
    assert.match(source.getText(), /x:Key="ControlTemplate_LocalInk" Color="#FF20657B"/);
    assert.match(source.getText(), /StaticResource 'ControlTemplate_LocalInk'/);
    assert.equal(await nativeImage(), inheritedBefore);
    await undo();

    const themed = await read('ThemedAction');
    assert.equal(themed.model.slots[0].value.kind, 'unset');
    assert.ok(themed.model.slots[0].includedDefinition?.uri.endsWith('/Templates/ControlTemplates.xaml'));
    assert.equal(themed.model.slots[0].includedDefinition?.key, undefined);
    assert.equal(themed.model.slots[0].canCopyInline, true);
    const themeCanvas = content<{ opened_session: number }>(await apply(themed, { action: 'preview' }, true));
    assert.notEqual(themeCanvas.opened_session, session);
    const themeDefinition = content<{ revision: number }>(await invoke('designer_wait', { session: themeCanvas.opened_session }));
    content(await invoke('designer_studio_present', { session: themeCanvas.opened_session, expected_revision: themeDefinition.revision,
        tool: 'designer_definition', arguments: { action: 'exit' } }));
    const themedBefore = await nativeImage();
    content(await apply(await read('ThemedAction'), { action: 'copy_inline' }));
    assert.match(source.getText(), /Name="ThemedAction"[^>]*Theme="\{StaticResource SharedButtonTheme\}"[^>]*>\s*<Button\.Template>/);
    assert.equal(await nativeImage(), themedBefore);
    await undo();

    const unset = await read('PlainAction');
    content(await apply(unset, { action: 'create_inline' }));
    assert.match(source.getText(), /<ControlTemplate TargetType="Button"><Border \/><\/ControlTemplate>/);
    assert.ok((await apply(unset, { action: 'reset' })).isError);
    await undo();
    await verifyInlineExtraction(fixture);
    console.log('Control template authoring opened and copied assigned and inherited templates, preserved native frames, and restored source with Undo');
}

async function verifyInlineExtraction(fixture: McpFixture): Promise<void> {
    const { invoke, content } = fixture;
    const path = 'ControlTemplateExtraction.xaml';
    const uri = vscode.Uri.joinPath(vscode.workspace.workspaceFolders![0].uri, path);
    const original = [
        '<StackPanel Name="ReviewPanel" xmlns="https://github.com/ferroui"',
        '            xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml" Spacing="8">',
        '  <StackPanel.Resources>',
        '    <SolidColorBrush x:Key="ReviewInk" Color="#FF20657B" />',
        '  </StackPanel.Resources>',
        '  <Button Name="ReviewAction" Height="48" Content="Review 🍃">',
        '    <Button.Template>',
        '      <ControlTemplate TargetType="Button">',
        '        <!-- Preserve the template comment. -->',
        '        <Border Background="{StaticResource ReviewInk}" Padding="12,4">',
        '          <ContentPresenter Content="{TemplateBinding Content}" />',
        '        </Border>',
        '      </ControlTemplate>',
        '    </Button.Template>',
        '  </Button>',
        '  <Button Name="Sibling" Height="48" Content="Confirm" />',
        '</StackPanel>', '',
    ].join('\r\n');
    await vscode.workspace.fs.writeFile(uri, Buffer.from(original));
    const document = await vscode.workspace.openTextDocument(uri);
    const { session } = content<{ session: number }>(await invoke('designer_open', { path }));
    const before = await nativeTemplateFrame(fixture, session);
    const { revision, nodes } = content<{ revision: number; nodes: OutlineNode[] }>(await invoke('designer_outline', { session }));
    const node = nodes.find(node => node.name === 'ReviewAction')?.id;
    const resource_owner = nodes.find(node => node.name === 'ReviewPanel')?.id;
    const sibling = nodes.find(node => node.name === 'Sibling')?.id;
    assert.ok(node && resource_owner && sibling);
    const slot = { node, property: 'Template' };
    const query = (arguments_: object) => invoke('designer_studio_query', {
        session, tool: 'designer_item_templates', selection: [node], arguments: { ...slot, ...arguments_ },
    });
    const report = content<Model>(await query({}));
    assert.equal(report.slots[0]?.value.kind, 'inline');
    assert.ok(report.slots[0].extractionOwners?.some(owner => owner.node === resource_owner));
    const choice = { key: 'SharedReviewTemplate', resource_owner };
    const draftRequest = { ...choice, action: 'extract_resource_draft', expected_model: report.model };
    assert.ok((await query({ ...draftRequest, key: 'ReviewInk' })).isError);
    assert.ok((await query({ ...draftRequest, resource_owner: sibling })).isError);
    const draft = content<TemplateExtractionDraft>(await query(draftRequest));
    assert.equal(draft.before, original);
    assert.equal(draft.resourceOwner, resource_owner);
    assert.equal(draft.key, choice.key);
    assert.match(draft.after, /<ControlTemplate\b[^>]*\bx:Key="SharedReviewTemplate"/);
    assert.match(draft.after, /<Button\.Template>\s*<(?:\w+:)?StaticResource\b[^>]*\bResourceKey="SharedReviewTemplate"/);
    assert.match(draft.after, /<!-- Preserve the template comment\. -->/);
    assert.equal(document.getText(), original);

    const apply = (model = draft.model) => invoke('designer_studio_edit', {
        session, expected_revision: revision, tool: 'designer_item_template', selection: [node],
        arguments: { ...slot, ...choice, action: 'extract_resource', expected_model: model },
    });
    const version = document.version;
    assert.ok((await apply('stale-extraction')).isError);
    assert.equal(document.version, version);
    content(await apply());
    assert.equal(document.version, version + 1);
    assert.equal(document.getText(), draft.after);
    assert.equal(await nativeTemplateFrame(fixture, session), before);
    const updated = content<{ nodes: OutlineNode[] }>(await invoke('designer_outline', { session }));
    const consumer = updated.nodes.find(node => node.name === 'ReviewAction')?.id;
    assert.ok(consumer);
    const assigned = content<Model>(await invoke('designer_studio_query', {
        session, tool: 'designer_item_templates', selection: [consumer], arguments: { node: consumer, property: 'Template' },
    }));
    assert.equal(assigned.slots[0]?.value.kind, 'resource');
    assert.equal(assigned.slots[0].value.key, choice.key);
    assert.equal(assigned.slots[0].extractionOwners?.length ?? 0, 0);
    assert.ok((await apply()).isError);

    content(await invoke('designer_wait', { session }));
    const current = content<{ revision: number; nodes: OutlineNode[] }>(await invoke('designer_outline', { session }));
    const other = current.nodes.find(node => node.name === 'Sibling')?.id;
    assert.ok(other);
    const reusable = content<Model>(await invoke('designer_studio_query', {
        session, tool: 'designer_item_templates', selection: [other], arguments: { node: other, property: 'Template' },
    }));
    const resource = reusable.resources.find(resource => resource.key === choice.key)?.node;
    assert.ok(resource);
    content(await invoke('designer_studio_edit', {
        session, expected_revision: current.revision, tool: 'designer_item_template', selection: [other],
        arguments: { action: 'assign_resource', node: other, property: 'Template', resource, expected_model: reusable.model },
    }));
    assert.match(document.getText(), /Name="Sibling"[^>]*Template="\{StaticResource 'SharedReviewTemplate'\}"/);
    await nativeTemplateFrame(fixture, session);
    content(await invoke('designer_history', { session, expected_version: document.version, action: 'undo' }));
    assert.equal(document.getText(), draft.after);
    content(await invoke('designer_history', { session, expected_version: document.version, action: 'undo' }));
    assert.equal(document.getText(), original);
    assert.equal(await nativeTemplateFrame(fixture, session), before);
    console.log('Inline template extraction reviewed an eligible scope and preserved the native frame with one Undo');
}

async function nativeTemplateFrame({ invoke, content }: McpFixture, session: number): Promise<string> {
    const { status } = content<{ status: string }>(await invoke('designer_wait', { session }));
    assert.equal(status, 'Ready');
    const image = (await invoke('designer_preview_image', { session })).content
        .find(item => item.type === 'image')?.data;
    assert.ok(image);
    return image;
}
