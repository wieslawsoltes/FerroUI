import type { DesignerPanel } from './designerPanel';
import type { PanelConversionChoices, PanelConversionPlan } from './panelConversionProtocol';
import { StudioContext, choose } from './studioContext';
import { confirmLayoutReview } from './studioLayoutReview';

export async function reviewPanelConversion(panel: DesignerPanel, stillActive: () => boolean): Promise<void> {
    const token = panel.currentToken;
    if (token === undefined || !panel.panelConversionSelectionAvailable) {
        throw new Error('Select one authored StackPanel, ReversibleStackPanel, WrapPanel, or FlexPanel in the current design.');
    }
    const selection = panel.selectedIds;
    const [node] = selection;
    const context = new StudioContext(panel, token, () => stillActive()
        && panel.selectedIds === selection && !panel.runtimeSelection);
    const catalog = await context.read<PanelConversionChoices>('designer_panel_conversion', { node });
    if (catalog.panel !== node) throw new Error('The selected panel changed. Reopen Convert Panel Type.');
    const choices = catalog.choices.filter(choice => !choice.reason);
    if (!choices.length) {
        throw new Error(catalog.choices.find(choice => choice.reason)?.reason ?? 'No compatible panel type is available.');
    }
    const choice = await choose('Convert Panel Type', choices);
    if (!choice) return;
    const plan = await context.read<PanelConversionPlan>('designer_panel_conversion', {
        node, target: choice.target, include_images: panel.panel.visible,
    });
    if (plan.panel !== node || plan.target !== choice.target || !plan.model) {
        throw new Error('The panel conversion review expired. Open Convert Panel Type again.');
    }
    if (!plan.patches.length) return;
    if (!plan.items.length) throw new Error('Review the converted panel in the current Design preview before applying it.');
    const { model, target, panelLabel, changes, items, comparison } = plan;
    const accepted = await confirmLayoutReview(context, {
        title: 'Review Panel Conversion', applyLabel: 'Apply Conversion',
        summary: `Convert ${panelLabel} to ${choice.label}.`,
        details: { title: 'Property changes', items: changes.map(({ property, before, after }) =>
            `${property} · ${before ?? 'Unset'} → ${after ?? 'Unset'}`) },
        items, comparison,
    });
    if (accepted) await context.edit('designer_panel_conversion_edit', { node, target, expected_model: model });
}
