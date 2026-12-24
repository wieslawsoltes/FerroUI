import type { ScrollLayoutAxis, ScrollLayoutModel, ScrollLayoutRequest } from '../src/scrollLayoutProtocol';
import type { Artboard } from './artboard';
import { CanvasPropertyEditor } from './canvasPropertyEditor';
import { create } from './dom';

const pixels = new Intl.NumberFormat(undefined, { maximumFractionDigits: 2 });
const percent = new Intl.NumberFormat(undefined, { style: 'percent', maximumFractionDigits: 1 });

export function canvasScrollLayout(artboard: Artboard,
    post: (message: ScrollLayoutRequest) => void): CanvasPropertyEditor<ScrollLayoutModel, never> {
    return new CanvasPropertyEditor('canvas-scroll-layout', {
        empty: 'Select a measured ScrollViewer or an authored control in its scroll content.',
        matches: (model, [selected]) => model.node === selected,
        send: ({ frame, selection, request }) => post({ type: 'scrollLayout', frame, selection, request }),
        invalidate: () => artboard.showScrollViewport(),
        render: model => {
            artboard.showScrollViewport(model.viewportBounds);
            return { name: model.name, type: 'ScrollViewer', fields: model.axes.map(axis => scrollAxis(axis, model.units)) };
        },
    });
}

function scrollAxis(axis: ScrollLayoutAxis, units: ScrollLayoutModel['units']): HTMLElement {
    const section = create('section');
    section.className = 'scroll-layout-axis';
    const name = axis.axis === 'horizontal' ? 'Horizontal' : 'Vertical';
    section.setAttribute('aria-label', `${name} scroll layout`);
    const header = create('div');
    header.className = 'scroll-layout-heading';
    const policyText = `Scrollbar ${axis.policy.toLowerCase()}`;
    const unitLabel = units === 'logical' ? 'Logical units' : 'Native units';
    const policy = create('span', units === 'pixels' ? policyText : `${unitLabel} · ${policyText}`);
    header.append(create('strong', name), policy);

    const extent = create('div');
    extent.className = 'scroll-layout-track';
    extent.setAttribute('role', 'img');
    extent.setAttribute('aria-label', `${percent.format(axis.visibleFraction)} of the content visible, starting at ${percent.format(axis.startFraction)}`);
    const viewport = create('span');
    viewport.style.insetInlineStart = percentStyle(axis.startFraction);
    viewport.style.inlineSize = percentStyle(axis.visibleFraction);
    extent.append(viewport);

    const measurements = create('dl');
    measurements.className = 'scroll-layout-values';
    for (const [label, value] of [
        ['Viewport', axis.viewport], ['Extent', axis.extent], ['Offset', axis.offset], ['Overflow', axis.overflow],
    ] as const) {
        const pair = create('div');
        pair.append(create('dt', label), create('dd', `${pixels.format(value)}${units === 'pixels' ? ' px' : ''}`));
        measurements.append(pair);
    }
    section.append(header, extent, measurements);
    return section;
}

function percentStyle(fraction: number): string {
    return `${100 * Math.max(0, Math.min(1, fraction))}%`;
}
