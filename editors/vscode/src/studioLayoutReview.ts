import type { LayoutReviewItem, LayoutReviewPresentation } from './layoutReviewProtocol';
import { choose, type StudioContext } from './studioContext';

const pixels = new Intl.NumberFormat(undefined, { maximumFractionDigits: 2 });

export async function confirmLayoutReview(context: StudioContext, presentation: LayoutReviewPresentation,
    textDetails?: string): Promise<boolean> {
    context.ensure();
    const [selection] = context.selection;
    if (presentation.comparison && context.selection.length === 1) {
        const accepted = await context.panel.showLayoutReview(context.token, selection, presentation);
        if (accepted !== undefined) return accepted;
    }
    context.ensure();
    const details = presentation.details?.items ?? [];
    const propertyChanges = details.slice(0, 3);
    if (details.length > propertyChanges.length) propertyChanges.push(`${details.length - propertyChanges.length} more changes`);
    const fallback = [...propertyChanges, boundsSummary(presentation.items)].filter(Boolean).join(' · ');
    return Boolean(await choose(presentation.title, [{
        label: presentation.applyLabel,
        description: presentation.summary,
        detail: textDetails ?? fallback,
    }]));
}

function boundsSummary(items: LayoutReviewItem[]): string {
    const format = ({ x, y, width, height }: LayoutReviewItem['before']) =>
        `(${pixels.format(x)}, ${pixels.format(y)}) ${pixels.format(width)} × ${pixels.format(height)}`;
    const details = items.slice(0, 3).map(({ label, before, after }) => `${label} ${format(before)} → ${format(after)} px`);
    if (items.length > details.length) details.push(`${items.length - details.length} more`);
    return details.join(' · ');
}
