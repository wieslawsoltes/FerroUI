import { strict as assert } from 'node:assert';
import * as vscode from 'vscode';
import type { StageBreakpointModel } from '../src/stageBreakpointProtocol';
import type { StageComparison, StageComparisonPlan, StageInfo, StageModel } from '../src/stagesProtocol';
import type { McpFixture } from './mcpFixture';
import { until } from './wait';

const xaml = [
    '<Grid xmlns="https://github.com/ferroui" xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"',
    '      xmlns:d="http://schemas.microsoft.com/expression/blend/2008" x:Name="Surface"',
    '      d:Fixtures=\'{"default":"Content","fixtures":[{"name":"Content","data":{"Title":"🍃 A long localized label","BaseOpacity":0.85}},{"name":"Empty","data":{"Title":"","BaseOpacity":0.4}}]}\'>',
    '  <VisualStateManager.VisualStateGroups>',
    '    <VisualStateGroup x:Name="Width">',
    '      <VisualState x:Name="Compact">',
    '        <VisualState.StateTriggers><AdaptiveTrigger MinWindowWidth="0"/></VisualState.StateTriggers>',
    '        <VisualState.Setters><Setter Target="Headline.Opacity" Value="0.6"/></VisualState.Setters>',
    '      </VisualState>',
    '      <VisualState x:Name="Wide">',
    '        <VisualState.StateTriggers><AdaptiveTrigger MinWindowWidth="640"/></VisualState.StateTriggers>',
    '        <VisualState.Setters>',
    '          <!-- 🍃 Preserve the authored setter and its neighbors. -->',
    '          <Setter Target="Headline.Opacity" Value="1"/>',
    '          <Setter Target="Headline.MaxWidth" Value="800"/>',
    '          <Setter Target="Headline.Text" Value="{ReflectionBinding Title}"/>',
    '        </VisualState.Setters>',
    '      </VisualState>',
    '    </VisualStateGroup>',
    '  </VisualStateManager.VisualStateGroups>',
    '  <TextBlock x:Name="Headline" Opacity="{ReflectionBinding BaseOpacity}" Text="{ReflectionBinding Title}"/>',
    '</Grid>', '',
].join('\r\n');

const rust = [
    'use ferroui_view::behavior::{adaptive, adaptive_class, breakpoint_range, Comparison};',
    'fn view() -> Element {',
    '  rsx! { Grid { name: "Surface",',
    '    behaviors: [adaptive(None, None, [adaptive_class("wide", false, None,',
    '      breakpoint_range(Some(/* 🍃 boundary */ 640.0), Comparison::GreaterThanOrEqual, None, Comparison::LessThan),',
    '      breakpoint_range(None, Comparison::GreaterThanOrEqual, None, Comparison::LessThan))])],',
    '    TextBlock { text: "Responsive layout" }',
    '  } }', '}', '',
].join('\r\n');

export async function verifyStageBreakpoints(fixture: McpFixture): Promise<void> {
    const { invoke, content } = fixture;
    for (const [path, original, field, line] of [
        ['BreakpointReview.xaml', xaml, 'MinWindowWidth', 0],
        ['breakpoint_review.rs', rust, 'MinWidth', 2],
    ] as const) {
        const uri = vscode.Uri.joinPath(vscode.workspace.workspaceFolders![0].uri, path);
        await vscode.workspace.fs.writeFile(uri, Buffer.from(original));
        const document = await vscode.workspace.openTextDocument(uri);
        const { session } = content<{ session: number }>(await invoke('designer_open', { path, line, character: 12 }));
        const inspect = async (card: StageInfo) => content<StageBreakpointModel>(await invoke('designer_stage_breakpoints', {
            session, stage: card.id, expected_epoch: card.epoch,
        }));
        const initial = content<StageModel>(await invoke('designer_stages_open', { session }));
        const board = content<StageModel>(await invoke('designer_stage_change', { session, expected_epoch: initial.epoch,
            arguments: { action: 'update', id: initial.stages[0].id, configuration: { ...initial.stages[0].configuration,
                environment: { ...initial.stages[0].configuration.environment, width: 720, height: 440 },
                layout: 'fixed', text: { locale: 'de-DE', scale_percent: 125 },
                ...(field === 'MinWindowWidth' ? { design_time_data: true, design_fixture: 'Content' } : {}),
            } },
        }));
        const base = board.stages[0];
        const baseline = await inspect(base);
        const rule = baseline.rules.find(rule => rule.fields.some(item => item.id === field && item.value === '640'));
        assert.ok(rule?.source);
        assert.equal(rule.status, 'winning');
        const boundary = rule.fields.find(item => item.id === field)!;
        assert.deepEqual(boundary.probes?.map(size => size.width), [639, 640, 641]);
        const comparison: StageComparison = { kind: 'matrix', matrix: { sizes: boundary.probes } };
        const plan = content<StageComparisonPlan>(await invoke('designer_stage_comparison', {
            session, stage: base.id, expected_epoch: base.epoch, comparison,
        }));
        assert.ok(plan.configurations.every(stage => stage.text?.locale === 'de-DE'
            && stage.design_fixture === base.configuration.design_fixture));
        const compared = content<StageModel>(await invoke('designer_stage_change', {
            session, expected_epoch: plan.epoch, arguments: {
                action: 'compare', base: { id: base.id, epoch: base.epoch }, comparison,
            },
        }));
        const states = await Promise.all(compared.stages.slice(board.stages.length).map(async card =>
            (await inspect(card)).rules.find(row => row.id === rule.id)?.status));
        assert.deepEqual(states, ['inactive', 'winning', 'winning']);
        if (field === 'MinWindowWidth') {
            assert.equal(baseline.fixture, 'Content');
            const last = compared.stages.at(-1)!;
            const switched = content<StageModel>(await invoke('designer_stage_change', {
                session, expected_epoch: compared.epoch, arguments: {
                    action: 'update', id: last.id, configuration: { ...last.configuration, design_fixture: 'Empty' },
                },
            }));
            const empty = await inspect(switched.stages.at(-1)!);
            assert.equal(empty.fixture, 'Empty');
            const emptyRule = empty.rules.find(row => row.id === rule.id);
            assert.equal(emptyRule?.status, 'winning');
            const emptyOpacity = emptyRule.overrides?.find(item => item.label === 'Headline.Opacity');
            assert.equal(Number(emptyOpacity?.effective), 1);
            assert.equal(Number(emptyOpacity?.base), 0.4);
            assert.equal((await inspect(switched.stages[0])).fixture, 'Content');
        }
        assert.equal(document.getText(), original);

        const edit = { session, stage: base.id, expected_epoch: base.epoch, rule: rule.id, field, value: '700', expected_model: baseline.model };
        const version = document.version;
        content(await invoke('designer_stage_breakpoint_edit', edit));
        assert.equal(document.version, version + 1);
        assert.ok(document.getText().includes(field === 'MinWindowWidth' ? 'MinWindowWidth="700"' : 'Some(/* 🍃 boundary */ 700.0)'));
        assert.ok(!document.getText().replaceAll('\r\n', '').includes('\n'));
        assert.ok((await invoke('designer_stage_breakpoint_edit', edit)).isError);
        content(await invoke('designer_history', { session, action: 'undo', expected_version: document.version }));
        await until(() => document.getText() === original);
        if (field === 'MinWindowWidth') {
            await verifyStateOverrides(fixture, session, document, base.id, compared.stages[board.stages.length].id);
        }
        await vscode.window.tabGroups.close(vscode.window.tabGroups.all.flatMap(group => group.tabs)
            .filter(tab => tab.label === path || tab.label === `Design · ${path}` || tab.label === `Stages · ${path}`));
    }
    console.log('VS Code MCP compared native breakpoint boundaries in XAML and Rust and applied a checked edit with one Undo');
}

async function verifyStateOverrides({ invoke, content }: McpFixture, session: number,
    document: vscode.TextDocument, wideId: number, compactId: number): Promise<void> {
    const read = async () => {
        const { stages } = content<StageModel>(await invoke('designer_stages', { session }));
        const wideCard = stages.find(card => card.id === wideId);
        const compactCard = stages.find(card => card.id === compactId);
        assert.ok(wideCard && compactCard);
        const inspect = async (card: StageInfo, threshold: string) => {
            const review = content<StageBreakpointModel>(await invoke('designer_stage_breakpoints', {
                session, stage: card.id, expected_epoch: card.epoch,
            }));
            const rule = review.rules.find(row => row.fields.some(field => field.id === 'MinWindowWidth' && field.value === threshold));
            const opacity = rule?.overrides?.find(item => item.label.includes('Opacity'));
            assert.ok(rule && opacity);
            return { card, review, rule, opacity };
        };
        const [wide, compact] = await Promise.all([inspect(wideCard, '640'), inspect(compactCard, '0')]);
        return { wide, compact };
    };

    const before = await read();
    assert.equal(before.wide.opacity.authored, '1');
    assert.equal(Number(before.wide.opacity.effective), 1);
    assert.equal(Number(before.wide.opacity.base), 0.85);
    assert.equal(before.wide.opacity.active, true);
    assert.ok(before.wide.opacity.source && !before.wide.opacity.reason);
    assert.equal(Number(before.compact.opacity.effective), 0.6);
    assert.equal(Number(before.compact.opacity.base), 0.85);
    const bound = before.wide.rule.overrides?.find(item => item.label.includes('Text'));
    assert.ok(bound?.reason);
    const width = before.wide.rule.overrides?.find(item => item.label.includes('MaxWidth'));
    assert.ok(width?.source && !width.reason);

    const request = {
        session, stage: wideId, expected_epoch: before.wide.card.epoch, expected_model: before.wide.review.model,
        rule: before.wide.rule.id, field: before.wide.opacity.id, value: '0.75',
    };
    const version = document.version;
    const change = (args: object) => invoke('designer_stage_breakpoint_edit', args);
    assert.ok((await change({ ...request, field: bound.id, value: 'Replacement' })).isError);
    assert.ok((await change({ ...request, value: 'UnavailableOpacity' })).isError);
    assert.ok((await change({ ...request, field: width.id, value: 'inf' })).isError);
    assert.ok((await change({
        ...request, stage: compactId, expected_epoch: before.compact.card.epoch,
    })).isError);
    assert.equal(document.version, version);
    content(await change(request));
    assert.equal(document.version, version + 1);
    assert.equal(document.getText(), xaml.replace('Value="1"/>', 'Value="0.75"/>'));

    const after = await read();
    assert.equal(after.wide.opacity.authored, '0.75');
    assert.equal(Number(after.wide.opacity.effective), 0.75);
    assert.equal(after.wide.opacity.base, before.wide.opacity.base);
    assert.equal(after.wide.opacity.baseOrigin, before.wide.opacity.baseOrigin);
    assert.equal(after.compact.opacity.effective, before.compact.opacity.effective);
    assert.equal(after.compact.opacity.base, before.compact.opacity.base);
    assert.ok((await change({ ...request, expected_epoch: after.wide.card.epoch })).isError);
    content(await invoke('designer_history', { session, action: 'undo', expected_version: document.version }));
    await until(() => document.getText() === xaml);
    console.log('VS Code MCP edited one XAML state setter and preserved its base, sibling stage, CRLF and Undo');
}
