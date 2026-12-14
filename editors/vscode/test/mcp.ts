import { strict as assert } from 'node:assert';
import { verifyEventHandlers } from './eventHandlersMcp';
import { verifyDictionaryExtraction } from './dictionaryExtractionMcp';
import { verifyFileMoveMcp } from './fileMoveMcp';
import * as vscode from 'vscode';
import { verifyCanvasInteraction, verifyCanvasScroll } from './canvasInteraction';
import { verifyScrollLayoutMcp } from './scrollLayoutMcp';
import { verifyCanvasKeyboard } from './canvasKeyboard';
import { verifyCanvasMarquee } from './canvasMarqueeMcp';
import { verifyCanvasGuides } from './canvasGuidesMcp';
import { verifyCanvasSnapping } from './canvasSnappingMcp';
import { verifyCanvasText } from './canvasTextMcp';
import { verifyPlacementLanding } from './placementLandingMcp';
import { verifySpacing } from './spacingMcp';
import { verifyWrapping } from './wrapMcp';
import { verifyUnwrapping } from './unwrapMcp';
import { verifyCanvasUnwrap } from './unwrapCanvasMcp';
import { verifyPanelConversion } from './panelConversionMcp';
import { verifyProjectMcp } from './projectMcp';
import { verifyScenarioMcp } from './scenarioMcp';
import { verifyWorkspaceMcp } from './workspaceMcp';
import { verifyTimelineMcp } from './studioTimelineMcp';
import { verifyTimelineColorMcp } from './studioTimelineColorMcp';
import { verifyTimelineRelativeMcp } from './studioTimelineRelativeMcp';
import { verifyTimelineTransformMcp } from './studioTimelineTransformMcp';
import { verifyTimelineRecording } from './studioTimelineRecordingMcp';
import { verifyTimelineGeometry } from './studioTimelineGeometryMcp';
import { verifyTimelinePlayback } from './studioTimelinePlaybackMcp';
import { verifyTimelineResource } from './studioTimelineResourceMcp';
import { verifyStateTransition } from './studioStateTransitionMcp';
import { verifyDesignData } from './designDataMcp';
import { verifyLayerViews } from './layerViewsMcp';
import { verifyAuthoredLayers } from './authoredLayersMcp';
import { verifyLayerIdentity } from './layerIdentityMcp';
import { verifyBindingMcp } from './studioBindingMcp';
import { verifyGridBatchMcp } from './studioGridBatchMcp';
import { verifyGridCellMcp } from './studioGridCellMcp';
import { verifyGridMcp } from './studioGridMcp';
import { verifyGridReorderMcp } from './studioGridReorderMcp';
import { verifySizingMcp } from './studioSizingMcp';
import { verifyArrangementMcp } from './studioArrangementMcp';
import { verifyStackArrangementMcp } from './studioStackArrangementMcp';
import { verifyFlowLayoutMcp } from './studioFlowLayoutMcp';
import { verifyWrapFlowMcp } from './studioWrapFlowMcp';
import { verifyDockFlowMcp } from './studioDockFlowMcp';
import { verifyColumnsMcp } from './studioColumnsMcp';
import { verifyRsxColumns } from './rsxColumnsMcp';
import { verifyRsxModuleColumns } from './rsxModuleColumnsMcp';
import { verifyRsxTreeDataGrid } from './rsxTreeDataGridMcp';
import { verifyStudioBehaviors } from './studioBehaviorsMcp';
import { verifyRsxBehaviors } from './rsxBehaviorsMcp';
import { verifyRsxItemTemplates } from './rsxItemTemplatesMcp';
import { verifySharedRsxTemplates } from './rsxSharedTemplatesMcp';
import { verifyItemTemplatesMcp } from './studioItemTemplatesMcp';
import { verifyIncludedItemTemplatesMcp } from './includedItemTemplatesMcp';
import { verifyIncludedTemplateCopiesMcp } from './includedTemplateCopiesMcp';
import { verifyResourceRename } from './resourceRename';
import { verifyThemeResourceRename } from './themeResourceRename';
import { verifyResourceMove } from './resourceMoveMcp';
import { verifyIncludedStylesMcp } from './includedStylesMcp';
import { verifyPropertyTraceMcp } from './propertyTraceMcp';
import { verifyStylesMcp } from './stylesMcp';
import { verifyRustStylesMcp } from './rsxStylesMcp';
import { verifyRsxSharedColorsMcp } from './rsxSharedColorsMcp';
import { verifyRsxModuleColorsMcp } from './rsxModuleColorsMcp';
import { verifyHighContrastPalette } from './highContrastPalette';
import { verifyPreviewChecks } from './previewChecksMcp';
import { verifyStageStates } from './stageStateMcp';
import { verifyStageKeyboard } from './stageKeyboardMcp';
import { verifyStageComparisons } from './stageComparisonMcp';
import { verifyStageBreakpoints } from './stageBreakpointsMcp';
import { verifyStageSourceComparison } from './stageSourceComparisonMcp';
import { verifyStageOrder } from './stageOrderMcp';
import { verifyStageCamera } from './stageCameraMcp';
import { verifyStagePointer } from './stagePointerMcp';
import { verifyPrototypeMcp } from './prototypeMcp';
import { verifyStageContrast } from './stageContrastMcp';
import { verifyStageText } from './stageTextMcp';
import { verifyDesignTokens } from './designTokenMcp';
import { verifyPropertyTransitions } from './propertyTransitionMcp';
import { verifyRustPropertyTransitions } from './rsxPropertyTransitionMcp';
import { verifyBrushMcp } from './studioBrushMcp';
import { verifyFocusOverlay } from './studioFocusMcp';
import { verifyResourcePromotion } from './studioResourceMcp';
import { verifyRsxAnimation } from './rsxAnimationMcp';
import { verifyRsxColorConstants } from './rsxColorConstantsMcp';
import { verifyCurveComponentMcp } from './curveComponentMcp';
import { verifyRsxPrograms } from './rsxProgramsMcp';
import { verifyRsxStates } from './rsxStatesMcp';
import { verifyRsxStateTriggers } from './rsxStateTriggersMcp';
import { verifyRsxControlRename } from './rsxRenameMcp';
import { verifyRsxPlacement } from './rsxPlacementMcp';
import { verifyXamlFormatting } from './xamlFormattingMcp';
import { verifyProjectImageSource } from './projectImageSourceMcp';
import { verifyProjectLibrary } from './projectLibraryMcp';
import { verifyAssetImport } from './assetImportMcp';
import { verifyDesignHandoff } from './designHandoffMcp';
import { verifyAssetMove } from './assetMoveMcp';
import { verifyControlTemplate } from './controlTemplateMcp';
import { verifyCollaboration } from './collaborationMcp';
import { verifyManagedApps } from './managedAppsMcp';
import { verifyCommandBindings } from './commandBindingsMcp';
import { verifyRsxCommandBindings } from './rsxCommandBindingsMcp';
import { verifyLibraryScopes } from './libraryScopesMcp';
import { openEditorMcp } from './mcpFixture';
export type { McpFixture } from './mcpFixture';

export async function verifyMcp(document: vscode.TextDocument): Promise<void> {
    const { request, invoke, content, close } = await openEditorMcp();
    const config = vscode.workspace.getConfiguration('ferroui.mcp');
    const original = document.getText();
    try {
        const { tools } = await request<{ tools: { name: string }[] }>('tools/list');
        assert.ok(tools.some(tool => tool.name === 'designer_place'));
        assert.ok(tools.some(tool => tool.name === 'ferroui_workspace_view'));
        assert.match((await invoke('ferroui_workspace_view', { view: 'project' })).content[0]?.text ?? '', /allowWrites/);
        assert.ok(tools.some(tool => tool.name === 'ferroui_runtime_source'));
        assert.ok(tools.some(tool => tool.name === 'ferroui_runtime_templates'));
        assert.ok(tools.some(tool => tool.name === 'ferroui_runtime_template_source'));
        for (const name of ['targets', 'run', 'debug', 'stop']) assert.ok(tools.some(tool => tool.name === `ferroui_ios_simulator_${name}`));
        for (const name of ['targets', 'run', 'attach', 'debug', 'stop']) assert.ok(tools.some(tool => tool.name === `ferroui_android_${name}`));
        for (const name of ['targets', 'run', 'attach', 'stop']) assert.ok(tools.some(tool => tool.name === `ferroui_browser_${name}`));
        if (process.platform !== 'darwin') {
            assert.deepEqual(content(await invoke('ferroui_ios_simulator_targets')), { supported: false, devices: [], apps: [] });
        }
        for (const name of ['open', 'refresh', 'animations', 'animation', 'timeline_view', 'timeline_set_graph', 'timeline_set_layout', 'timeline_set_viewport', 'timeline_track_action', 'timeline_set_work_area', 'image', 'input', 'keyboard', 'curve', 'keyframe_draft', 'keyframe',
            'keyframe_group_draft', 'keyframe_group', 'clip_placement_draft', 'clip_placement', 'clip_draft', 'clip_edit',
            'state_group_draft', 'state_group', 'property_transitions', 'property_transition_draft', 'property_transition',
            'palette', 'palette_edit_draft', 'palette_edit',
            'palette_source', 'palette_references', 'palette_show', 'styles', 'style_edit_draft', 'style_edit',
            'style_resources', 'style_source', 'style_show', 'templates', 'template_source', 'template_copy_draft', 'template_copy']) {
            assert.ok(tools.some(tool => tool.name === `designer_hosted_${name}`));
        }
        assert.match((await invoke('designer_hosted_open', { session: 1 })).content[0]?.text ?? '', /allowWrites/);
        assert.ok(tools.some(tool => tool.name === 'designer_timeline_view'));
        const viewport = { action: 'fit', ruler: 'clips' };
        const work_area = { scope: 'clips', action: 'disable' };
        assert.match((await invoke('designer_timeline_set_work_area', { session: 1, expected_revision: 1, work_area }))
            .content[0]?.text ?? '', /allowWrites/);
        assert.match((await invoke('designer_timeline_set_frame_rate', { session: 1, expected_revision: 1,
            frame_snap: { program: 1, frame_rate: 24 } })).content[0]?.text ?? '', /allowWrites/);
        assert.match((await invoke('designer_hosted_timeline_set_work_area', { session: 1, expected_revision: 1,
            expected_generation: 1, expected_sequence: 1, work_area })).content[0]?.text ?? '', /allowWrites/);
        const filter = { action: 'filter', program: 1, query: 'Opacity', selectedOnly: false };
        assert.match((await invoke('designer_timeline_track_action', { session: 1, expected_revision: 1, track: filter }))
            .content[0]?.text ?? '', /allowWrites/);
        assert.match((await invoke('designer_hosted_timeline_track_action', { session: 1, expected_revision: 1,
            expected_generation: 1, expected_sequence: 1, track: { action: 'select', program: 1, target: 1, property: 'Opacity' } }))
            .content[0]?.text ?? '', /allowWrites/);
        assert.match((await invoke('designer_timeline_set_viewport', { session: 1, expected_revision: 1, viewport }))
            .content[0]?.text ?? '', /allowWrites/);
        assert.match((await invoke('designer_hosted_timeline_set_viewport', { session: 1, expected_revision: 1,
            expected_generation: 1, viewport })).content[0]?.text ?? '', /allowWrites/);
        assert.match((await invoke('designer_timeline_set_graph', { session: 1, expected_revision: 1,
            graph_mode: 'velocity' })).content[0]?.text ?? '', /allowWrites/);
        assert.match((await invoke('designer_hosted_timeline_set_graph', { session: 1, expected_generation: 1,
            expected_revision: 1, graph_mode: 'velocity' })).content[0]?.text ?? '', /allowWrites/);
        assert.match((await invoke('designer_timeline_set_layout', { session: 1, expected_revision: 1,
            layout: 'clips' })).content[0]?.text ?? '', /allowWrites/);
        assert.match((await invoke('designer_hosted_timeline_set_layout', { session: 1, expected_generation: 1,
            expected_revision: 1, layout: 'clips' })).content[0]?.text ?? '', /allowWrites/);
        assert.match((await invoke('designer_hosted_refresh', { session: 1, expected_generation: 1,
            expected_revision: 1 })).content[0]?.text ?? '', /allowWrites/);
        assert.match((await invoke('designer_hosted_input', { session: 1, expected_generation: 1,
            expected_revision: 1, expected_sequence: 1, input: { type: 'text', text: 'Draft' } })).content[0]?.text ?? '', /allowWrites/);
        assert.match((await invoke('designer_hosted_keyboard', { session: 1, expected_generation: 1,
            expected_revision: 1, expected_sequence: 1, input: { kind: 'focus' } })).content[0]?.text ?? '', /allowWrites/);
        assert.match((await invoke('designer_canvas_keyboard', { session: 1, expected_revision: 1,
            input: { kind: 'focus' } })).content[0]?.text ?? '', /allowWrites/);
        assert.match((await invoke('designer_canvas_marquee', { session: 1, expected_revision: 1,
            start: { x: 0, y: 0 }, end: { x: 10, y: 10 } })).content[0]?.text ?? '', /allowWrites/);
        assert.match((await invoke('designer_select_related', { session: 1, expected_revision: 1, direction: 'parent' }))
            .content[0]?.text ?? '', /allowWrites/);
        assert.match((await invoke('designer_canvas_text_edit', { session: 1, expected_revision: 1,
            node: 1, property: 'Text', text: 'Draft' })).content[0]?.text ?? '', /allowWrites/);
        const guideWrite = { session: 1, expected_revision: 0, expected_epoch: 0, edit: { action: 'clear' } };
        assert.match((await invoke('designer_canvas_guides_edit', guideWrite)).content[0]?.text ?? '', /allowWrites/);
        assert.match((await invoke('designer_stage_input', { session: 1, stage: 1, expected_epoch: 0,
            input: { kind: 'focus' } })).content[0]?.text ?? '', /allowWrites/);
        assert.match((await invoke('designer_stage_pointer', { session: 1, stage: 1, expected_epoch: 0,
            input: { contact: 1, phase: 'down', device: 'pen', x: 0.5, y: 0.5 } })).content[0]?.text ?? '', /allowWrites/);
        assert.match((await invoke('designer_stage_prototype_input', { session: 1, expected_frame: 1,
            input: { kind: 'keyboard', input: { kind: 'focus' } } })).content[0]?.text ?? '', /allowWrites/);
        const hostedKey = { session: 1, expected_generation: 1, expected_revision: 1, expected_sequence: 1,
            arguments: { program: 1, target: 1, property: 'BoxShadow', previous: 2, time: 2, value: '8 14 24 2 #60244B90', easing: 'Linear' } };
        assert.match((await invoke('designer_hosted_keyframe', hostedKey)).content[0]?.text ?? '', /allowWrites/);
        const keyDraft = await invoke('designer_hosted_keyframe_draft', hostedKey);
        assert.ok(keyDraft.isError && !keyDraft.content[0]?.text?.includes('allowWrites'));
        const sampleKey = { ...hostedKey, arguments: { program: 1, target: 1, property: 'Opacity', time: .5, sample: true } };
        assert.match((await invoke('designer_hosted_keyframe', sampleKey)).content[0]?.text ?? '', /allowWrites/);
        const mixedKey = { ...sampleKey, arguments: { ...sampleKey.arguments, value: '.3', easing: 'Linear' } };
        assert.match((await invoke('designer_hosted_keyframe_draft', mixedKey)).content[0]?.text ?? '', /matching input form/);
        const transition = { ...hostedKey, arguments: {
            owner: 1, command: { action: 'add', property: 'Opacity', timing: { duration: .6 } },
        } };
        assert.match((await invoke('designer_hosted_property_transition', transition)).content[0]?.text ?? '', /allowWrites/);
        const transitionDraft = await invoke('designer_hosted_property_transition_draft', transition);
        assert.ok(transitionDraft.isError && !transitionDraft.content[0]?.text?.includes('allowWrites'));
        const palette = { ...hostedKey, arguments: {
            target: { address: 'ferres://sample/View.xaml', owner: 1 }, edit: { action: 'set', node: 2, color: '#FFFF0000' },
        } };
        assert.match((await invoke('designer_hosted_palette_edit', palette)).content[0]?.text ?? '', /allowWrites/);
        const paletteDraft = await invoke('designer_hosted_palette_edit_draft', palette);
        assert.ok(paletteDraft.isError && !paletteDraft.content[0]?.text?.includes('allowWrites'));
        const style = { ...hostedKey, arguments: {
            target: { address: 'ferres://sample/View.xaml', node: 2 }, edit: { action: 'setter', property: 'Width', value: '148' },
        } };
        assert.match((await invoke('designer_hosted_style_edit', style)).content[0]?.text ?? '', /allowWrites/);
        const styleDraft = await invoke('designer_hosted_style_edit_draft', style);
        assert.ok(styleDraft.isError && !styleDraft.content[0]?.text?.includes('allowWrites'));
        const template = { session: 1, expected_generation: 1, expected_revision: 1, expected_sequence: 1, node: 2 };
        assert.match((await invoke('designer_hosted_template_copy', template)).content[0]?.text ?? '', /allowWrites/);
        const templateDraft = await invoke('designer_hosted_template_copy_draft', template);
        assert.ok(templateDraft.isError && !templateDraft.content[0]?.text?.includes('allowWrites'));
        const group = { ...hostedKey, arguments: { program: 1, command: {
            action: 'move_keyframes', keyframes: [{ target: 1, property: 'Opacity', time: .5 }], offset: .1,
        } } };
        assert.match((await invoke('designer_hosted_keyframe_group', group)).content[0]?.text ?? '', /allowWrites/);
        const groupDraft = await invoke('designer_hosted_keyframe_group_draft', group);
        assert.ok(groupDraft.isError && !groupDraft.content[0]?.text?.includes('allowWrites'));
        const clipPlacement = { session: 1, expected_generation: 1, expected_revision: 1, expected_sequence: 1,
            arguments: { programs: [1, 2], start: .25, gap: -.125 } };
        assert.match((await invoke('designer_hosted_clip_placement', clipPlacement)).content[0]?.text ?? '', /allowWrites/);
        const clipDraft = await invoke('designer_hosted_clip_placement_draft', clipPlacement);
        assert.ok(clipDraft.isError && !clipDraft.content[0]?.text?.includes('allowWrites'));
        const wholeClip = { ...hostedKey, arguments: { action: 'rename', program: 1, name: 'Draft clip' } };
        assert.match((await invoke('designer_hosted_clip_edit', wholeClip)).content[0]?.text ?? '', /allowWrites/);
        const clipEditDraft = await invoke('designer_hosted_clip_draft', wholeClip);
        assert.ok(clipEditDraft.isError && !clipEditDraft.content[0]?.text?.includes('allowWrites'));
        const createState = { ...hostedKey, arguments: { action: 'upsert', model: {
            owner: 1, name: 'Design status', states: [{ name: 'Ready', setters: [{ property: 'Opacity', value: '1', target: '' }] }],
            transitions: [{ from: null, to: 'Ready', duration: .5, easing: { kind: 'Linear' } }],
        } } };
        assert.match((await invoke('designer_hosted_state_group', createState)).content[0]?.text ?? '', /allowWrites/);
        const visualStateDraft = await invoke('designer_hosted_state_group_draft', createState);
        assert.ok(visualStateDraft.isError && !visualStateDraft.content[0]?.text?.includes('allowWrites'));
        // Earlier fixtures can leave completed reload receipts in the shared history.
        const unrelatedApp = 'browser:00000000-0000-4000-8000-000000000000';
        assert.deepEqual(content(await invoke('ferroui_reload_history', { app_session: unrelatedApp, limit: 1 })), { records: [] });
        const runtimeEdit = { node: 1, property: 'Text', value: 'Draft', expected_generation: 0, expected_version: 1 };
        assert.match((await invoke('ferroui_runtime_apply_source', runtimeEdit)).content[0]?.text ?? '', /allowWrites/);
        const { designs } = content<{ designs: { uri: string; session: number }[] }>(await invoke('ferroui_designs'));
        const session = designs.find(design => design.uri === document.uri.toString())!.session;
        const { revision, nodes } = content<{ revision: number; nodes: { name: string | null; id: number }[] }>(await invoke('designer_outline', { session }));
        const button = nodes.find(node => node.name === 'saveButton');
        assert.ok(button);
        const studio = content<{ tools: { name: string }[]; edits: { name: string }[] }>(await invoke('designer_studio_tools', { session }));
        assert.ok(studio.tools.some(tool => tool.name === 'designer_ast'));
        assert.ok(studio.tools.some(tool => tool.name === 'designer_events'));
        assert.ok(studio.edits.some(tool => tool.name === 'designer_program'));
        content(await invoke('designer_studio_query', { session, tool: 'designer_ast', arguments: { depth: 2 } }));
        const combined = content<{ nodes: { visual: boolean; logical: boolean }[] }>(
            await invoke('designer_studio_query', { session, tool: 'designer_tree', arguments: { tree: 'combined' } }));
        assert.ok(combined.nodes.some(row => row.visual && row.logical));
        const inspector = content<{ properties: { name: string; group: string }[]; events: { name: string }[] }>(
            await invoke('designer_inspect', { session, node: button.id }));
        assert.ok(inspector.properties.some(field => field.name === 'Width' && field.group === 'Layout'));
        assert.ok(inspector.events.some(field => field.name === 'Click'));
        const assets = content<{ assets: { id: string }[] }>(await invoke('designer_assets', { session }));
        assert.ok(assets.assets.some(asset => asset.id === 'Assets/Preview Image.png'));
        const toolbox = content<{ assets: { id: string; category: string }[] }>(await invoke('designer_toolbox', { session }));
        const reviewAction = toolbox.assets.find(asset => asset.id === 'project-file:Review Action');
        assert.equal(reviewAction?.category, 'Project snippets');
        const image = await invoke('designer_preview_image', { session });
        assert.equal(image.isError, false);
        assert.equal(Buffer.from(image.content.find(item => item.type === 'image')!.data!, 'base64').subarray(1, 4).toString(), 'PNG');
        const edit = { session, expected_revision: revision, label: 'Test agent edit', edits: [{ SetAttribute: { node: button.id, name: 'Content', value: 'MCP edited this buffer' } }] };
        const denied = await invoke('designer_apply', edit);
        assert.ok(denied.isError && denied.content[0]?.text?.includes('allowWrites'));
        const designData = { session, expected_revision: revision, tool: 'designer_design_data_edit',
            arguments: { action: 'set_value', node: button.id, property: 'Content', value: 'Studio sample' } };
        assert.ok((await invoke('designer_studio_edit', designData)).isError);
        assert.ok((await invoke('ferroui_workspace_create', { path: 'Denied.rs', source: 'fn main() {}' })).isError);
        await config.update('allowWrites', true, vscode.ConfigurationTarget.Global);
        await verifyCollaboration({ invoke, content });
        await verifyManagedApps({ invoke, content });
        const rsxKeyframeClipboard = await verifyRsxAnimation({ invoke, content });
        await verifyRsxColorConstants({ invoke, content });
        await verifyCurveComponentMcp({ invoke, content });
        await verifyRsxPrograms({ invoke, content });
        await verifyRsxStates({ invoke, content });
        await verifyRsxStateTriggers({ invoke, content });
        await verifyRsxControlRename({ invoke, content });
        await verifyRsxPlacement({ invoke, content });
        await verifyXamlFormatting({ invoke, content });
        await verifyProjectImageSource({ invoke, content });
        await verifyProjectLibrary({ invoke, content });
        await verifyAssetImport({ invoke, content });
        await verifyDesignHandoff({ invoke, content });
        await verifyAssetMove({ invoke, content });
        await verifyColumnsMcp({ invoke, content });
        await verifyRsxColumns({ invoke, content });
        await verifyRsxModuleColumns({ invoke, content });
        await verifyRsxTreeDataGrid({ invoke, content });
        await verifyStudioBehaviors({ invoke, content });
        await verifyRsxBehaviors({ invoke, content });
        await verifyRsxItemTemplates({ invoke, content });
        await verifySharedRsxTemplates({ invoke, content });
        await verifyItemTemplatesMcp({ invoke, content });
        await verifyControlTemplate({ invoke, content });
        await verifyCommandBindings({ invoke, content });
        await verifyRsxCommandBindings({ invoke, content });
        await verifyLibraryScopes({ invoke, content });
        await verifyIncludedItemTemplatesMcp({ invoke, content });
        await verifyIncludedTemplateCopiesMcp({ invoke, content });
        await verifyResourceRename({ invoke, content });
        await verifyPropertyTraceMcp({ invoke, content });
        await verifyStylesMcp({ invoke, content });
        await verifyRustStylesMcp({ invoke, content });
        await verifyRsxSharedColorsMcp({ invoke, content });
        await verifyRsxModuleColorsMcp({ invoke, content });
        await verifyIncludedStylesMcp({ invoke, content });
        await verifyHighContrastPalette({ invoke, content });
        await verifyThemeResourceRename({ invoke, content });
        await verifyResourceMove({ invoke, content });
        await vscode.window.showTextDocument(document, { preserveFocus: false });
        designData.expected_revision = content<{ revision: number }>(await invoke('designer_wait', { session })).revision;
        assert.match((await invoke('ferroui_runtime_apply_source', runtimeEdit)).content[0]?.text ?? '', /managed FerroUI application/);
        const stages = content<{ epoch: number; stages: Array<{ id: number; epoch: number }> }>(await invoke('designer_stages_open', { session }));
        assert.equal(stages.stages.length, 2);
        const first = stages.stages[0];
        const stageImage = await invoke('designer_stage_image', { session, stage: first.id, expected_epoch: first.epoch });
        assert.equal(Buffer.from(stageImage.content.find(item => item.type === 'image')!.data!, 'base64').subarray(1, 4).toString(), 'PNG');
        const changedStages = content<{ stages: unknown[] }>(await invoke('designer_stage_change', { session, expected_epoch: stages.epoch,
            arguments: { action: 'add', name: 'Agent comparison', width: 420, height: 350, dark: true } }));
        assert.equal(changedStages.stages.length, 3);
        assert.ok((await invoke('designer_stage_change', { session, expected_epoch: stages.epoch, arguments: { action: 'remove', id: first.id } })).isError);
        const board = vscode.window.tabGroups.all.flatMap(group => group.tabs).find(tab => tab.label === 'Stages · SettingsView.xaml');
        if (board) await vscode.window.tabGroups.close(board);
        content(await invoke('designer_studio_edit', designData));
        assert.match(document.getText(), /d:Content="Studio sample"/);
        assert.ok((await invoke('designer_studio_edit', designData)).isError);
        content(await invoke('designer_history', { session, expected_version: document.version, action: 'undo' }));
        assert.equal(document.getText(), original);
        const snippetFrame = content<{ revision: number }>(await invoke('designer_wait', { session }));
        const snippet = { session, expected_revision: snippetFrame.revision, asset: reviewAction!.id, anchor: button.id, position: 'after' };
        content(await invoke('designer_placement_hint', snippet));
        content(await invoke('designer_place', snippet));
        assert.match(document.getText(), /Content="Review selected item"/);
        content(await invoke('designer_history', { session, expected_version: document.version, action: 'undo' }));
        assert.equal(document.getText(), original);
        const layoutFrame = content<{ revision: number; nodes: { label: string; id: number }[] }>(
            await invoke('designer_outline', { session }));
        const borders = layoutFrame.nodes.filter(node => node.label === 'Border');
        const selection = [button.id, borders[1].id];
        const arguments_ = { operation: 'reset_alignment' };
        const layout = content<{ model: string; edit_count: number }>(await invoke('designer_studio_query', {
            session, tool: 'designer_selection_layout', arguments: arguments_, selection,
        }));
        assert.ok(layout.edit_count >= 2);
        content(await invoke('designer_studio_edit', { session, expected_revision: layoutFrame.revision,
            tool: 'designer_selection_layout_edit', arguments: { ...arguments_, expected_model: layout.model }, selection }));
        assert.ok(!document.getText().includes('HorizontalAlignment='));
        content(await invoke('designer_history', { session, expected_version: document.version, action: 'undo' }));
        assert.equal(document.getText(), original);
        edit.expected_revision = content<{ revision: number }>(await invoke('designer_wait', { session })).revision;
        content(await invoke('designer_apply', edit));
        assert.ok(document.isDirty && document.getText().includes('Content="MCP edited this buffer"'));
        assert.equal((await invoke('designer_apply', edit)).isError, true);
        content(await invoke('designer_history', { session, expected_version: document.version, action: 'undo' }));
        assert.equal(document.getText(), original);
        const latest = content<{ revision: number }>(await invoke('designer_inspect', { session, node: button.id }));
        content(await invoke('designer_set_event', { session, node: button.id, expected_revision: latest.revision,
            event: 'Click', action: 'set', handler: 'OnSave' }));
        assert.match(document.getText(), /Click="OnSave"/);
        content(await invoke('designer_history', { session, expected_version: document.version, action: 'undo' }));
        assert.equal(document.getText(), original);
        await verifyTimelineMcp({ invoke, content }, session, document, rsxKeyframeClipboard);
        await verifyTimelineColorMcp({ invoke, content }, session, document);
        await verifyTimelineRelativeMcp({ invoke, content }, session, document);
        await verifyTimelineTransformMcp({ invoke, content }, session, document);
        await verifyTimelineRecording({ invoke, content }, session, document);
        await verifyTimelineGeometry({ invoke, content }, session, document);
        await verifyTimelinePlayback({ invoke, content }, session, document);
        await verifyTimelineResource({ invoke, content }, session, document);
        await verifyStateTransition({ invoke, content }, session, document);
        await verifyDesignData({ invoke, content }, session, document);
        await verifyLayerViews({ invoke, content }, session, document);
        await verifyAuthoredLayers({ invoke, content });
        await verifyLayerIdentity({ invoke, content });
        await verifyCanvasGuides({ invoke, content });
        await verifyCanvasSnapping({ invoke, content });
        await verifyCanvasMarquee({ invoke, content });
        await verifyCanvasText({ invoke, content });
        await verifyPlacementLanding({ invoke, content });
        await verifySpacing({ invoke, content });
        await verifyWrapping({ invoke, content });
        await verifyUnwrapping({ invoke, content });
        await verifyCanvasUnwrap({ invoke, content });
        await verifyPanelConversion({ invoke, content });
        await verifyBindingMcp({ invoke, content });
        await verifyGridMcp({ invoke, content });
        await verifyGridBatchMcp({ invoke, content });
        await verifyGridReorderMcp({ invoke, content });
        await verifyGridCellMcp({ invoke, content });
        await verifySizingMcp({ invoke, content });
        await verifyArrangementMcp({ invoke, content });
        await verifyStackArrangementMcp({ invoke, content });
        await verifyFlowLayoutMcp({ invoke, content });
        await verifyWrapFlowMcp({ invoke, content });
        await verifyDockFlowMcp({ invoke, content });
        await verifyResourcePromotion({ invoke, content });
        await verifyPreviewChecks({ invoke, content });
        await verifyStageStates({ invoke, content });
        await verifyStageKeyboard({ invoke, content });
        await verifyStageComparisons({ invoke, content });
        await verifyStageBreakpoints({ invoke, content });
        await verifyStageSourceComparison({ invoke, content });
        await verifyStageOrder({ invoke, content });
        await verifyStageCamera({ invoke, content });
        await verifyStagePointer({ invoke, content });
        await verifyPrototypeMcp({ invoke, content });
        await verifyStageContrast({ invoke, content });
        await verifyStageText({ invoke, content });
        await verifyDesignTokens({ invoke, content });
        await verifyPropertyTransitions({ invoke, content });
        await verifyRustPropertyTransitions({ invoke, content });
        await verifyBrushMcp({ invoke, content });
        await verifyFocusOverlay({ invoke, content });
        // Make the returning canvas present a fresh bitmap before it can acknowledge zoom.
        content(await invoke('designer_view', { session, width: 710, height: 410 }));
        const resized = content<{ width: number; height: number }>(await invoke('designer_preview_image', { session }));
        assert.deepEqual([resized.width, resized.height], [710, 410]);
        const canvas = content<{ tab: string; scale: number; panTool: boolean }>(await invoke('designer_canvas', { session, tab: 'preview', scale: 2, pan_tool: true }));
        assert.deepEqual([canvas.tab, canvas.scale, canvas.panTool], ['preview', 2, true]);
        assert.equal(content<{ tab: string }>(await invoke('designer_canvas', { session, tab: 'counterpart', pan_tool: false })).tab, 'counterpart');
        await verifyCanvasInteraction({ invoke, content }, session, document);
        const language = content<{ result: { items: { name: string; range: { start: { line: number } } }[] } }>(
            await invoke('ferroui_workspace_language', { path: 'SettingsView.xaml', action: 'symbols' }));
        const saveLine = document.positionAt(original.indexOf('x:Name="saveButton"')).line;
        assert.ok(language.result.items.some(item => item.name === 'saveButton' && item.range.start.line === saveLine),
            JSON.stringify(language.result));
        const rust = content<{ session: number }>(await invoke('designer_open', { path: 'views.rs' }));
        const frame = content<{ revision: number; blocks: { active: boolean }[] }>(await invoke('designer_wait', { session: rust.session }));
        assert.equal(frame.blocks.length, 2);
        const rustSource = await vscode.workspace.openTextDocument(vscode.Uri.joinPath(vscode.workspace.workspaceFolders![0].uri, 'views.rs'));
        const authoredRust = rustSource.getText();
        const named = content<{ nodes: { name?: string; id: number }[] }>(await invoke('designer_outline', { session: rust.session }))
            .nodes.find(node => node.name === 'saveButton');
        assert.ok(named);
        const rename = { session: rust.session, node: named.id, expected_revision: frame.revision, value: 'ZapiszŁódź' };
        assert.ok((await invoke('designer_rename_rsx_control', { ...rename, value: 'Invalid Name' })).isError);
        content(await invoke('designer_rename_rsx_control', rename));
        assert.equal(rustSource.getText(), authoredRust.replace('name: "saveButton"', 'name: "ZapiszŁódź"'));
        assert.ok((await invoke('designer_rename_rsx_control', rename)).isError);
        await vscode.commands.executeCommand('workbench.action.findInFiles');
        content(await invoke('designer_history', { session: rust.session, expected_version: rustSource.version, action: 'undo' }));
        assert.equal(rustSource.getText(), authoredRust);
        await verifyCanvasInteraction({ invoke, content }, rust.session, rustSource);
        const interactRevision = content<{ revision: number }>(await invoke('designer_wait', { session: rust.session })).revision;
        const selected = content<{ blocks: { active: boolean }[] }>(await invoke('designer_block', { session: rust.session,
            expected_revision: interactRevision, index: 1 }));
        assert.deepEqual(selected.blocks.map(block => block.active), [false, true]);
        await verifyCanvasScroll({ invoke, content });
        await verifyScrollLayoutMcp({ invoke, content });
        await verifyCanvasKeyboard({ invoke, content });
        await verifyWorkspaceMcp({ invoke, content });
        await verifyProjectMcp({ invoke, content });
        await verifyScenarioMcp({ invoke, content });
        await verifyDictionaryExtraction({ invoke, content });
        await verifyFileMoveMcp({ invoke, content });
        await verifyEventHandlers({ invoke, content });
        console.log('VS Code MCP discovery, project Toolbox placement, shared Studio queries, PNG content, write permissions, stale revisions and editor undo passed');
    } finally {
        await config.update('allowWrites', undefined, vscode.ConfigurationTarget.Global);
        close();
    }
}
