import { strict as assert } from 'node:assert';
import { realpath } from 'node:fs/promises';
import * as vscode from 'vscode';
import type { StageChecks, StageComparison, StageComparisonPlan, StageDefinitionOptions, StageInfo, StageModel } from '../src/stagesProtocol';
import type { McpFixture } from './mcpFixture';

const sourcePath = 'PinnedTemplateConsumer.xaml';
const dictionaryPath = 'PinnedTemplateDictionary.xaml';
const consumer = `<UserControl xmlns="https://github.com/ferroui"
    xmlns:d="http://schemas.microsoft.com/expression/blend/2008"
    d:Fixtures='{"default":"Customers","fixtures":[{"name":"Customers","data":{"Items":["Northwind"]}},{"name":"Trial","data":{"Items":["Cedar Systems"]}}]}'>
  <UserControl.Resources><ResourceDictionary><ResourceDictionary.MergedDictionaries>
    <ResourceInclude Source="${dictionaryPath}" />
  </ResourceDictionary.MergedDictionaries></ResourceDictionary></UserControl.Resources>
  <ListBox Name="Directory" ItemsSource="{Binding Items}" ItemTemplate="{StaticResource PinnedCustomerRow}" />
</UserControl>`;
const dictionary = `<ResourceDictionary xmlns="https://github.com/ferroui" xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml">
  <DataTemplate x:Key="PinnedCustomerRow">
    <Border Padding="10" Background="#FFEAF4FE"><TextBlock Name="CustomerName" Text="{Binding}" /></Border>
  </DataTemplate>
</ResourceDictionary>`;

export async function verifyDefinitionStages({ invoke, content }: McpFixture): Promise<void> {
    for (const [path, source] of [[sourcePath, consumer], [dictionaryPath, dictionary]]) {
        content(await invoke('ferroui_workspace_create', { path, source }));
    }
    const root = vscode.workspace.workspaceFolders![0].uri;
    const consumerDocument = await vscode.workspace.openTextDocument(vscode.Uri.joinPath(root, sourcePath));
    const dictionaryDocument = await vscode.workspace.openTextDocument(vscode.Uri.joinPath(root, dictionaryPath));
    const source = content<{ session: number }>(await invoke('designer_open', { path: sourcePath }));
    const revision = async (session: number) => {
        const result = content<{ status: string; revision: number }>(await invoke('designer_wait', { session }));
        assert.equal(result.status, 'Ready');
        return result.revision;
    };
    const present = async <T>(session: number, tool: string, arguments_: object) =>
        content<T>(await invoke('designer_studio_present', { session, expected_revision: await revision(session), tool, arguments: arguments_ }));
    await present(source.session, 'designer_design_data_edit', { action: 'fixture', name: 'Trial' });
    const { nodes } = content<{ nodes: { id: number; name?: string }[] }>(await invoke('designer_outline', { session: source.session }));
    const node = nodes.find(entry => entry.name === 'Directory')?.id;
    assert.ok(node);
    const { model } = content<{ model: string }>(await invoke('designer_studio_query', {
        session: source.session, tool: 'designer_item_templates', arguments: { node },
    }));
    const { opened_session: session } = await present<{ opened_session: number }>(source.session, 'designer_item_template', {
        action: 'preview', node, property: 'ItemTemplate', expected_model: model,
    });
    assert.ok(session && session !== source.session);
    const accepted = await revision(session);
    const { scope } = content<{ scope: { definition: { title: string }; preview_options: StageDefinitionOptions } }>(
        await invoke('designer_studio_query', { session, tool: 'designer_definition_scope', arguments: {} }));
    assert.equal(scope.definition.title, 'PinnedCustomerRow');

    const pin = { session, expected_revision: accepted };
    const pinned = content<StageModel>(await invoke('designer_stage_pin_definition', pin));
    assert.equal(pinned.stages.length, 1, 'Pinning creates no document fallback cards');
    const [base] = pinned.stages;
    const { configuration } = base;
    const { target } = configuration;
    assert.equal(base.status.state, 'ready', JSON.stringify(base.status));
    assert.equal(configuration.pinned, true);
    assert.equal(target.kind, 'definition');
    assert.deepEqual(target.options, scope.preview_options);
    assert.equal(target.anchor.path.at(-1)?.key, 'PinnedCustomerRow');
    assert.equal(target.consumer?.kind, 'included');
    assert.equal(target.consumer.owner.path.at(-1)?.name, 'Directory');
    assert.equal(target.consumer.property, 'ItemTemplate');
    assert.equal(await realpath(vscode.Uri.parse(target.consumer.source_uri).fsPath), await realpath(consumerDocument.uri.fsPath));
    assert.equal(configuration.design_fixture, 'Trial');
    const stage = ({ id, epoch }: StageInfo) => ({ session, stage: id, expected_epoch: epoch });
    const names = async (card: StageInfo) => (content<StageChecks>(await invoke('designer_stage_checks', stage(card))))
        .accessibility?.tree.map(row => row.name);
    assert.ok((await names(base))?.includes('Cedar Systems'));
    assert.deepEqual(content<string[]>(await invoke('designer_stage_fixtures', stage(base))), ['Customers', 'Trial']);

    const compare = async (board: StageModel, comparison: StageComparison) => {
        const card = board.stages[0];
        const draft = content<StageComparisonPlan>(await invoke('designer_stage_comparison', { ...stage(card), comparison }));
        const result = content<StageModel>(await invoke('designer_stage_change', { session, expected_epoch: draft.epoch,
            arguments: { action: 'compare', base: { id: card.id, epoch: card.epoch }, comparison } }));
        assert.deepEqual(result.manifest.stages.slice(board.stages.length), draft.configurations);
        assert.ok(result.stages.every(entry => entry.status.state === 'ready'), JSON.stringify(result.stages));
        return result;
    };
    const fixtureVariants = await compare(pinned, { kind: 'matrix', matrix: { design_fixtures: ['Customers', 'Trial'] } });
    assert.ok((await names(fixtureVariants.stages[1]))?.includes('Northwind'));
    assert.ok((await names(fixtureVariants.stages[2]))?.includes('Cedar Systems'));
    const expanded = await compare(fixtureVariants, { kind: 'matrix', matrix: {
        sample_sizes: [{ name: 'Compact', width: 220, height: 100 }, { name: 'Wide', width: 480, height: 160 }],
        sample_contents: [{ name: 'Manual', content: 'Manual sample' }],
    } });
    const samples = expanded.stages.slice(fixtureVariants.stages.length);
    assert.deepEqual(samples.map(({ configuration: row }) => row.target.kind === 'definition' && row.target.options), [
        { ...target.options, width: 220, height: 100, sample_content: 'Manual sample', sample_content_override: true },
        { ...target.options, width: 480, height: 160, sample_content: 'Manual sample', sample_content_override: true },
    ]);
    assert.ok(samples.every(({ configuration: row }) => row.environment.width === configuration.environment.width));
    assert.ok((await names(samples[0]))?.includes('Manual sample'));
    const images = await Promise.all(samples.map(async card => {
        const reply = await invoke('designer_stage_image', stage(card));
        assert.equal(reply.isError, false);
        return reply.content.find(item => item.type === 'image')?.data;
    }));
    assert.ok(images.every(Boolean));
    assert.notEqual(images[0], images[1], 'Changing the template host size must change the native image');

    const exited = await present<{ revision: number }>(session, 'designer_definition', { action: 'exit' });
    assert.ok(exited.revision > accepted);
    assert.ok((await invoke('designer_stage_pin_definition', pin)).isError);
    const manifest = JSON.parse(JSON.stringify(expanded.manifest)) as StageModel['manifest'];
    const current = content<StageModel>(await invoke('designer_stages', { session }));
    assert.deepEqual(current.manifest, manifest);
    const restored = content<StageModel>(await invoke('designer_stage_change', { session, expected_epoch: current.epoch,
        arguments: { action: 'restore', manifest } }));
    assert.deepEqual(restored.manifest, manifest);
    assert.ok((await names(restored.stages[0]))?.includes('Cedar Systems'));
    assert.ok((await names(restored.stages.at(-1)!))?.includes('Manual sample'));
    assert.equal(consumerDocument.getText().trimEnd(), consumer);
    assert.equal(dictionaryDocument.getText().trimEnd(), dictionary);
    const labels = new Set([sourcePath, dictionaryPath, `Design · ${sourcePath}`, `Design · ${dictionaryPath}`, `Stages · ${dictionaryPath}`]);
    await vscode.window.tabGroups.close(vscode.window.tabGroups.all.flatMap(group => group.tabs).filter(tab => labels.has(tab.label)));
    console.log('VS Code MCP pinned an included XAML template, rendered its native fixture and sample variants, and restored the checked stage set');
}
