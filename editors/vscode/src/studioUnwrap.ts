import type { DesignerPanel } from './designerPanel';
import { StudioContext } from './studioContext';
import { confirmLayoutReview } from './studioLayoutReview';
import type { UnwrapPlan } from './unwrapProtocol';

export async function reviewUnwrap(panel: DesignerPanel, stillActive: () => boolean): Promise<void> {
    const token = panel.currentToken;
    if (token === undefined || !panel.unwrapSelectionAvailable) {
        throw new Error('Select one authored container with children in the current design.');
    }
    const selection = panel.selectedIds;
    const context = new StudioContext(panel, token, () => stillActive()
        && panel.selectedIds === selection && !panel.runtimeSelection);
    const plan = await context.read<UnwrapPlan>('designer_unwrap_selection', { include_images: panel.panel.visible });
    if (plan.layout.wrapper !== selection[0] || !plan.model) {
        throw new Error('The container review expired. Open Unwrap Container again.');
    }
    const { layout, wrapperLabel, parentLabel, removedProperties, items, comparison, model } = plan;
    const count = layout.children.length;
    const accepted = await confirmLayoutReview(context, {
        title: 'Review Unwrap Container', applyLabel: 'Apply Unwrap',
        summary: `Move ${count} ${count === 1 ? 'child' : 'children'} from ${wrapperLabel} into ${parentLabel}.`,
        details: { title: 'Removed wrapper properties', items: removedProperties.map(({ name, value }) => `${name} = ${value}`) },
        items, comparison,
    }, fallbackDetail(plan));
    if (accepted) await context.edit('designer_unwrap_selection_edit', { expected_model: model });
}

function fallbackDetail(plan: UnwrapPlan): string {
    const children = plan.items.slice(0, 4).map(item => item.label);
    if (children.length < plan.items.length) children.push(`${plan.items.length - children.length} more`);
    const props = plan.removedProperties.slice(0, 4).map(property => property.name);
    if (props.length < plan.removedProperties.length) props.push(`${plan.removedProperties.length - props.length} more`);
    const removal = props.length ? ` · Removes wrapper properties ${props.join(', ')}` : '';
    return `Moves ${children.join(', ')} into the parent layout${removal}`;
}
