import { createHash } from 'node:crypto';
import * as vscode from 'vscode';
import type { DesignerPanel } from './designerPanel';
import type { HostedDesign } from './hostedDesign';
import type { HostedAnimationFrame } from './hostedAnimationProtocol';
import type { DesignLayoutSample, HostedLayoutSample, LayoutSampleComparison, StageLayoutSample } from './layoutSampleProtocol';
import type { StagesPanel } from './stagesPanel';
import { stageDirectionLabels, stageThemeLabels, type StageTarget } from './stagesProtocol';
import { sameStageSource } from './stageSourceMoves';
import { asRange } from './textDocument';

type LayoutReferenceTarget = { kind: 'stage'; target: StageTarget }
    | { kind: 'hosted'; generation: number; frame: HostedAnimationFrame };

export async function compareStageLayout(panel: DesignerPanel, stages: StagesPanel, token: number,
    node: number, target: StageTarget, signal: AbortSignal): Promise<LayoutSampleComparison> {
    const design = await panel.layoutSample(token, node, signal);
    const stage = await stages.board(panel.document.uri).layoutSample(target, design.anchor, signal);
    if (stage.id !== target.id || stage.epoch !== target.epoch) throw new Error('The stage changed. Compare the current frames.');
    checkLayoutSource(panel, token, node, design, stage, signal);
    const { configuration } = stage;
    const { theme, flow_direction } = configuration.environment;
    const detail = [stageThemeLabels[theme], flow_direction !== 'inherit' && stageDirectionLabels[flow_direction],
        configuration.design_fixture, ...configuration.states.map(state => state.state)].filter(Boolean).join(' · ');
    return {
        label: selectionLabel(panel, node),
        design,
        reference: { kind: 'stage', label: configuration.name, detail, sample: stage.sample },
    };
}

export async function compareHostedLayout(panel: DesignerPanel, hosted: HostedDesign, token: number, node: number,
    generation: number, frame: HostedAnimationFrame, signal: AbortSignal): Promise<LayoutSampleComparison> {
    const design = await panel.layoutSample(token, node, signal);
    const { sample, fixture } = await hosted.layoutSample(panel.document.uri, generation, frame, design.anchor, signal);
    if (sample.revision !== frame.revision || sample.sequence !== frame.sequence) throw new Error('The application preview changed. Compare the current frames.');
    checkLayoutSource(panel, token, node, design, sample, signal);
    return {
        label: selectionLabel(panel, node),
        design,
        reference: { kind: 'hosted', label: 'App Preview',
            detail: [fixture, 'App measurement'].filter(Boolean).join(' · '), sample: sample.sample },
    };
}

function checkLayoutSource(panel: DesignerPanel, token: number, node: number, design: DesignLayoutSample,
    reference: StageLayoutSample | HostedLayoutSample, signal: AbortSignal): void {
    signal.throwIfAborted();
    const document = panel.document;
    if (panel.currentToken !== token || design.frame !== token || design.node !== node) {
        throw new Error('The rendered design changed. Compare the current frames.');
    }
    const currentRevision = createHash('sha256').update(document.getText(), 'utf8').digest('base64');
    const sameSource = [design.source_uri, reference.source_uri].every(uri => sameStageSource(document.uri, vscode.Uri.parse(uri, true)));
    const sameBlock = design.active_block ? reference.active_block && asRange(design.active_block).isEqual(asRange(reference.active_block))
        : !reference.active_block;
    if (!sameSource || currentRevision !== design.source_revision || design.source_revision !== reference.source_revision
        || design.projected_revision !== reference.projected_revision || !sameBlock) {
        throw new Error('Choose a preview rendered from the current source and the same RSX invocation, if applicable.');
    }
}

function selectionLabel(panel: DesignerPanel, node: number): string {
    const outline = panel.snapshot?.nodes.find(item => item.id === node);
    return outline?.name || outline?.label || 'Selection';
}

export async function chooseLayoutReference(panel: DesignerPanel, stages: StagesPanel, hosted: HostedDesign,
    signal: AbortSignal): Promise<LayoutReferenceTarget | undefined> {
    const cards = await stages.layoutTargets(panel.document.uri, signal);
    const choices: (vscode.QuickPickItem & { reference: LayoutReferenceTarget })[] = cards
        .map(card => ({
            label: `$(layout) ${card.configuration.name}`, reference: { kind: 'stage', target: { id: card.id, epoch: card.epoch } },
            description: `${card.layout_size.width}×${card.layout_size.height}`,
        }));
    const app = hosted.layoutTarget(panel.document.uri);
    if (app) choices.push({ label: '$(preview) App Preview', description: app.fixture ?? undefined,
        reference: { kind: 'hosted', generation: app.generation, frame: { revision: app.revision, sequence: app.sequence } } });
    if (!choices.length) throw new Error('Render a stage or open a supported XAML App Preview for this source first.');
    const choice = await vscode.window.showQuickPick(choices, { title: 'Compare Layout', placeHolder: 'Choose a native preview to compare' });
    const reference = choice?.reference;
    if (reference?.kind !== 'hosted') return reference;
    const current = hosted.layoutTarget(panel.document.uri);
    if (current?.generation !== reference.generation || current.revision !== reference.frame.revision) {
        throw new Error('The App Preview source changed. Compare the current frames.');
    }
    return { ...reference, frame: { revision: current.revision, sequence: current.sequence } };
}
