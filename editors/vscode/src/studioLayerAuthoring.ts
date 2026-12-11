import * as vscode from 'vscode';
import type { DesignerPanel } from './designerPanel';
import { StudioContext } from './studioContext';

type LayerAction = 'show' | 'hide' | 'raise' | 'lower' | 'front' | 'back';

interface LayerStatus {
    node: number;
    label: string;
    visibility: { authored: string | null; visible: boolean; localVisible: boolean; hiddenByAncestor: boolean;
        available: boolean; reason: string | null };
    design: { hidden: boolean; locked: boolean; outsideIsolation: boolean };
    clipped: boolean | null;
    obscured: boolean | null;
    zIndex: number;
}

interface LayerChange { node: number; label: string; property: string; value: string }
interface LayerChoice { id: LayerAction; label: string; reason: string | null; changes: LayerChange[] }
interface LayerAuthoringModel { model: string; items: LayerStatus[]; actions: LayerChoice[] }
type LayerItem = vscode.QuickPickItem & { choice?: LayerChoice };

const icons: Record<LayerAction, string> = {
    show: 'eye', hide: 'eye-closed', raise: 'arrow-up', lower: 'arrow-down', front: 'fold-up', back: 'fold-down',
};

function layerStatus(item: LayerStatus): LayerItem {
    const { visibility, design } = item;
    const detail = [
        visibility.authored !== null && `IsVisible = ${visibility.authored}`,
        visibility.hiddenByAncestor && visibility.localVisible && 'Hidden by an application ancestor',
        `ZIndex ${item.zIndex}`,
        design.hidden && 'Hidden in preview',
        design.locked && 'Locked in preview',
        design.outsideIsolation && 'Outside preview isolation',
        item.clipped && 'Clipped by an ancestor or the viewport',
        item.obscured && 'Center covered in native hit test',
        !visibility.available && visibility.reason,
    ].filter(Boolean).join(' · ');
    return {
        label: `$(${visibility.visible ? 'eye' : 'eye-closed'}) ${item.label}`,
        description: visibility.visible ? 'Visible' : 'Hidden',
        detail,
    };
}

export async function editAuthoredLayers(panel: DesignerPanel, stillActive: () => boolean,
    expectedSelection?: readonly number[]): Promise<void> {
    const token = panel.currentToken;
    if (token === undefined || !panel.authoredLayerSelectionAvailable) {
        throw new Error('Select authored controls in the current Design preview to edit their visibility or stacking.');
    }
    const selected = panel.selectedIds;
    if (expectedSelection !== undefined && (!Array.isArray(expectedSelection)
        || selected.length !== expectedSelection.length || selected.some((node, index) => node !== expectedSelection[index]))) {
        throw new Error('The authored layer selection changed. Open Authored Layers again.');
    }
    await chooseAuthoredLayers(new StudioContext(panel, token, () => stillActive()
        && panel.authoredLayerSelectionAvailable && panel.selectedIds === selected));
}

export async function chooseAuthoredLayers(context: StudioContext): Promise<void> {
    const selected = context.selection;
    const model = await context.read<LayerAuthoringModel>('designer_layer_authoring');
    if (!model.model || model.items.length !== selected.length
        || model.items.some(({ node }, index) => node !== selected[index])) {
        throw new Error('The authored layer selection changed. Open Authored Layers again.');
    }

    const actions = (visibility: boolean): LayerItem[] => model.actions
        .filter(({ id }) => (id === 'show' || id === 'hide') === visibility)
        .map(choice => ({
            label: `$(${icons[choice.id]}) ${choice.label}`,
            description: choice.reason ? 'Unavailable' : undefined,
            detail: choice.reason ?? undefined,
            choice,
        }));
    const separator = (label: string): LayerItem => ({ label, kind: vscode.QuickPickItemKind.Separator });
    const result = await vscode.window.showQuickPick([
        separator('Source visibility'), ...actions(true),
        separator('Stacking order'), ...actions(false),
        separator('Selected layers'), ...model.items.map(layerStatus),
    ], { title: 'Authored Layers', placeHolder: 'Choose a source edit', matchOnDetail: true });
    if (!result?.choice) return;
    context.ensure();
    const { choice } = result;
    if (choice.reason) {
        void vscode.window.showInformationMessage(choice.reason);
        return;
    }
    if (!choice.changes.length) {
        void vscode.window.setStatusBarMessage('FerroUI: the authored layers already use this setting.', 3000);
        return;
    }
    const detail = choice.changes.map(({ label, property, value }) => `${label} · ${property} = ${value}`).join('\n');
    const apply = await vscode.window.showInformationMessage(choice.label, { modal: true, detail }, 'Apply to Source');
    if (apply === 'Apply to Source') {
        await context.edit('designer_layer_authoring_edit', { action: choice.id, expected_model: model.model });
    }
}
