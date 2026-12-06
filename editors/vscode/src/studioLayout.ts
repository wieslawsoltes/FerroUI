import * as vscode from 'vscode';
import type { DesignerPanel } from './designerPanel';
import { StudioContext } from './studioContext';
import { chooseArrangement } from './studioArrangement';
import { chooseFlowLayout } from './studioFlowLayout';
import { chooseSizing } from './studioSizing';
import { chooseWrapper } from './studioWrap';
import { reviewUnwrap } from './studioUnwrap';
import { reviewPanelConversion } from './studioPanelConversion';
import { editAuthoredLayers } from './studioLayerAuthoring';

const commands = [
    ['align_left', 'Align left edges', 2], ['align_horizontal_center', 'Align horizontal centers', 2],
    ['align_right', 'Align right edges', 2], ['align_top', 'Align top edges', 2],
    ['align_vertical_center', 'Align vertical centers', 2], ['align_bottom', 'Align bottom edges', 2],
    ['match_width', 'Match width', 2], ['match_height', 'Match height', 2], ['match_size', 'Match size', 2],
    ['distribute_horizontal', 'Distribute horizontally', 3], ['distribute_vertical', 'Distribute vertically', 3],
    ['reset_margin', 'Reset margins', 1], ['reset_alignment', 'Reset alignment', 1],
    ['reset_width', 'Reset width', 1], ['reset_height', 'Reset height', 1], ['reset_size', 'Reset size', 1],
    ['reset_all', 'Reset local layout values', 1],
] as const;

export async function chooseLayout(panel: DesignerPanel, stillActive: () => boolean): Promise<void> {
    const token = panel.currentToken;
    const accepted = panel.selectedIds;
    const selection = [...accepted];
    if (token === undefined || panel.status || !selection.length) throw new Error('Select authored controls in the current preview.');
    const options: { label: string; operation: string }[] = commands.filter(([, , count]) => selection.length >= count)
        .map(([operation, label]) => ({ label, operation }));
    if (panel.supportsSelectionWrapping) options.push({ label: 'Wrap Selection…', operation: 'wrap' });
    if (panel.unwrapSelectionAvailable) options.push({ label: 'Unwrap Container…', operation: 'unwrap' });
    if (panel.panelConversionSelectionAvailable) options.push({ label: 'Convert Panel Type…', operation: 'convert' });
    if (panel.authoredLayerSelectionAvailable) options.push({ label: '$(layers) Authored Layers…', operation: 'layers' });
    if (panel.supportsResponsiveSizing && selection.length === 1) options.unshift({ label: 'Responsive Sizing…', operation: 'sizing' });
    if (panel.flowLayoutSelectionAvailable) options.unshift({ label: 'Panel Flow…', operation: 'flow' });
    if (panel.arrangementSelectionAvailable) options.unshift({ label: 'Smart Arrangement…', operation: 'arrangement' });
    const choice = await vscode.window.showQuickPick(options, {
        title: 'FerroUI Layout',
        placeHolder: selection.length > 1 ? `${selection.length} selected controls` : 'Choose a layout action',
    });
    if (!choice) return;
    const current = () => stillActive() && panel.currentToken === token && selection.length === panel.selectedIds.length
        && selection.every((id, index) => id === panel.selectedIds[index]);
    if (!current()) throw new Error('The preview or selection changed. Choose the layout command again.');
    if (choice.operation === 'wrap') return chooseWrapper(panel, current);
    if (choice.operation === 'unwrap') return reviewUnwrap(panel, current);
    if (choice.operation === 'convert') return reviewPanelConversion(panel, current);
    if (choice.operation === 'layers') return editAuthoredLayers(panel, current);
    if (choice.operation === 'sizing') return chooseSizing(new StudioContext(panel, token, current), selection[0]);
    if (choice.operation === 'flow') {
        return chooseFlowLayout(new StudioContext(panel, token, () => current() && panel.selectedIds === accepted), selection[0]);
    }
    if (choice.operation === 'arrangement') {
        return chooseArrangement(new StudioContext(panel, token, () => current() && panel.selectedIds === accepted));
    }
    const signal = AbortSignal.timeout(15_000);
    const args = { operation: choice.operation };
    const plan = await panel.studioQuery('designer_selection_layout', args, selection, signal) as {
        model?: string; edit_count?: number;
    };
    if (!current() || typeof plan.model !== 'string') throw new Error('The layout plan expired. Choose the command again.');
    if (plan.edit_count === 0) {
        void vscode.window.setStatusBarMessage('FerroUI: the selection already has this layout.', 3000);
        return;
    }
    await panel.studioEdit(token, 'designer_selection_layout_edit', { ...args, expected_model: plan.model }, selection, signal);
}
