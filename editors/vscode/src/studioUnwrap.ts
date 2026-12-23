import type { DesignerPanel } from './designerPanel';
import { StudioContext, choose } from './studioContext';
import { confirmLayoutReview } from './studioLayoutReview';
import type { UnwrapPlan, UnwrapPolicy, UnwrapPolicyCatalog } from './unwrapProtocol';

export async function reviewUnwrap(panel: DesignerPanel, stillActive: () => boolean): Promise<void> {
    const token = panel.currentToken;
    if (token === undefined || !panel.unwrapSelectionAvailable) {
        throw new Error('Select one authored container with children in the current design.');
    }
    const selection = panel.selectedIds;
    const context = new StudioContext(panel, token, () => stillActive()
        && panel.selectedIds === selection && !panel.runtimeSelection);
    const [wrapper] = selection;
    const request: { policy?: UnwrapPolicy } = {};
    if (panel.supportsKeepCanvasUnwrap) {
        const policy = await chooseUnwrapPolicy(context, wrapper);
        if (!policy) return;
        request.policy = policy;
    }
    const plan = await context.read<UnwrapPlan>('designer_unwrap_selection', {
        ...request, include_images: panel.panel.visible,
    });
    if (plan.layout.wrapper !== wrapper || !plan.model || (request.policy !== undefined && request.policy !== plan.policy)) {
        throw new Error('The container review expired. Open Unwrap Container again.');
    }
    const { layout, wrapperLabel, parentLabel, items, comparison, model } = plan;
    const count = layout.children.length;
    const move = `Move ${count} ${count === 1 ? 'child' : 'children'} from ${wrapperLabel} into ${parentLabel}`;
    const keep = request.policy === 'keep_canvas_positions';
    const accepted = await confirmLayoutReview(context, {
        title: 'Review Unwrap Container', applyLabel: 'Apply Unwrap',
        summary: `${move}${keep ? ', keeping their Canvas positions' : ''}.`,
        details: unwrapDetails(plan, keep),
        items, comparison,
    });
    if (accepted) await context.edit('designer_unwrap_selection_edit', { ...request, expected_model: model });
}

async function chooseUnwrapPolicy(context: StudioContext, wrapper: number): Promise<UnwrapPolicy | undefined> {
    const catalog = await context.read<UnwrapPolicyCatalog>('designer_unwrap_selection', { list_policies: true });
    if (catalog.panel !== wrapper) throw new Error('The selected container changed. Reopen Unwrap Container.');
    const choices = catalog.choices.filter(choice => !choice.reason);
    if (!choices.length) {
        throw new Error(catalog.choices.find(choice => choice.reason)?.reason ?? 'No compatible unwrap policy is available.');
    }
    if (choices.length === 1) return choices[0].policy;
    return (await choose('Unwrap Container', choices))?.policy;
}

function unwrapDetails(plan: UnwrapPlan, keep: boolean): { title: string; items: string[] } {
    const removed = plan.removedProperties.map(({ name, value }) => `${name} = ${value}`);
    if (!keep) return { title: 'Removed wrapper properties', items: removed };
    const anchors = (plan.anchors ?? []).map(({ label, property, value }) =>
        `${label} · ${value === null ? `Remove ${property}` : `${property} = ${value}`}`);
    return {
        title: 'Canvas positions and removed properties',
        items: [...anchors, ...removed.map(property => `Remove wrapper ${property}`)],
    };
}
