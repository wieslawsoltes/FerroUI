import { strict as assert } from 'node:assert';
import * as vscode from 'vscode';
import type { StageBreakpointModel } from '../src/stageBreakpointProtocol';
import type { StageComparison, StageComparisonPlan, StageInfo, StageModel } from '../src/stagesProtocol';
import type { McpFixture } from './mcpFixture';
import { until } from './wait';

const xaml = [
    '<Grid xmlns="https://github.com/ferroui" xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"',
    '      xmlns:d="http://schemas.microsoft.com/expression/blend/2008" x:Name="Surface"',
    '      d:Fixtures=\'{"default":"Content","fixtures":[{"name":"Content","data":{"Title":"🍃 A long localized label"}},{"name":"Empty","data":{"Title":""}}]}\'>',
    '  <VisualStateManager.VisualStateGroups>',
    '    <VisualStateGroup x:Name="Width">',
    '      <VisualState x:Name="Compact">',
    '        <VisualState.StateTriggers><AdaptiveTrigger MinWindowWidth="0"/></VisualState.StateTriggers>',
    '        <VisualState.Setters><Setter Target="Headline.Opacity" Value="0.6"/></VisualState.Setters>',
    '      </VisualState>',
    '      <VisualState x:Name="Wide">',
    '        <VisualState.StateTriggers><AdaptiveTrigger MinWindowWidth="640"/></VisualState.StateTriggers>',
    '        <VisualState.Setters><Setter Target="Headline.Opacity" Value="1"/></VisualState.Setters>',
    '      </VisualState>',
    '    </VisualStateGroup>',
    '  </VisualStateManager.VisualStateGroups>',
    '  <TextBlock x:Name="Headline" Text="{ReflectionBinding Title}"/>',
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

export async function verifyStageBreakpoints({ invoke, content }: McpFixture): Promise<void> {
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
            assert.equal(empty.rules.find(row => row.id === rule.id)?.status, 'winning');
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
        await vscode.window.tabGroups.close(vscode.window.tabGroups.all.flatMap(group => group.tabs)
            .filter(tab => tab.label === path || tab.label === `Design · ${path}` || tab.label === `Stages · ${path}`));
    }
    console.log('VS Code MCP compared native breakpoint boundaries in XAML and Rust and applied a checked edit with one Undo');
}
