import * as vscode from 'vscode';
import type { LayoutPropertySample, LayoutSample, LayoutSampleComparison } from './layoutSampleProtocol';
import type { Bounds } from './protocol';

const format = new Intl.NumberFormat(undefined, { maximumFractionDigits: 2 });
const boxFields = { border: 'Border box', padding: 'Padding box', content: 'Content box', margin: 'Margin box' } as const;
const rectMetrics = { x: 'X', y: 'Y', width: 'Width', height: 'Height' } as const;
const escapes: Record<string, string> = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' };
const html = (value: string) => value.replace(/[&<>"']/g, character => escapes[character]);

export function showLayoutComparison(root: vscode.Uri, report: LayoutSampleComparison): void {
    const media = vscode.Uri.joinPath(root, 'media');
    const panel = vscode.window.createWebviewPanel('ferroui.layoutComparison', `Layout · ${report.label}`, vscode.ViewColumn.Beside,
        { localResourceRoots: [media] });
    const css = panel.webview.asWebviewUri(vscode.Uri.joinPath(media, 'layout-comparison.css'));
    const { reference, design } = report;
    const designSample = design.sample;
    const referenceLabel = html(reference.label);
    const referenceTitle = html(reference.kind === 'stage' ? `Stage · ${reference.label}` : reference.label);
    panel.webview.html = `<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src ${panel.webview.cspSource}">
<meta name="viewport" content="width=device-width, initial-scale=1">
<link rel="stylesheet" href="${css}">
<title>FerroUI Layout Comparison</title></head>
<body><main>
    <header>
        <h1>${html(report.label)}</h1>
        <p>Design ${viewport(designSample)} <span aria-hidden="true">·</span> ${referenceTitle} ${viewport(reference.sample)}</p>
        ${reference.detail ? `<p>${html(reference.detail)}</p>` : ''}
    </header>
    <section aria-label="Measured geometry" tabindex="0">
        <table><caption>Geometry in logical units <small>Width × height and (x, y)</small></caption>
        <thead><tr><th scope="col">Metric</th><th scope="col">Design</th><th scope="col">${referenceLabel}</th><th scope="col">Difference</th></tr></thead>
        <tbody>${geometryRows(designSample, reference.sample)}</tbody></table>
    </section>
    <section aria-label="Effective layout properties" tabindex="0">
        <table><caption>Effective properties and origins</caption>
        <thead><tr><th scope="col">Property</th><th scope="col">Design</th><th scope="col">${referenceLabel}</th></tr></thead>
        <tbody>${propertyRows(designSample, reference.sample)}</tbody></table>
    </section>
</main></body></html>`;
}

function viewport(sample: LayoutSample): string {
    return `${format.format(sample.viewport.width)}×${format.format(sample.viewport.height)}`;
}

function geometryRows(design: LayoutSample, current: LayoutSample): string {
    const visibility = (value: boolean) => value ? 'Visible' : 'Hidden';
    const rows = [`<tr><th scope="row">Visibility</th><td>${visibility(design.visible)}</td>
        <td>${visibility(current.visible)}</td><td>${design.visible === current.visible ? '—' : 'Changed'}</td></tr>`];
    for (const [field, label] of Object.entries(boxFields) as [keyof typeof boxFields, string][]) {
        const start = design[field];
        const end = current[field];
        const differences = (Object.keys(rectMetrics) as (keyof Bounds)[]).flatMap(axis => {
            if (format.format(start[axis]) === format.format(end[axis])) return [];
            const delta = end[axis] - start[axis];
            const magnitude = Math.abs(delta);
            return [`${rectMetrics[axis]} ${delta < 0 ? '−' : '+'}${magnitude < 0.01 ? '&lt;' + format.format(0.01) : format.format(magnitude)}`];
        });
        rows.push(`<tr><th scope="row">${label}</th><td>${box(start)}</td><td>${box(end)}</td>
            <td${differences.length ? ' class="changed"' : ''}>${differences.join('<br>') || '—'}</td></tr>`);
    }
    return rows.join('');
}

function box({ x, y, width, height }: Bounds): string {
    return `${format.format(width)}×${format.format(height)}<small>(${format.format(x)}, ${format.format(y)})</small>`;
}

function propertyRows(design: LayoutSample, current: LayoutSample): string {
    const a = new Map(design.properties.map(property => [property.name, property]));
    const b = new Map(current.properties.map(property => [property.name, property]));
    return [...new Set([...a.keys(), ...b.keys()])].map(name => {
        const from = a.get(name);
        const to = b.get(name);
        const changed = from?.value !== to?.value || JSON.stringify(from?.origin) !== JSON.stringify(to?.origin);
        return `<tr><th scope="row">${html(name)}</th><td>${propertyValue(from)}</td>
            <td${changed ? ' class="changed"' : ''}>${propertyValue(to)}</td></tr>`;
    }).join('');
}

function propertyValue(property: LayoutPropertySample | undefined): string {
    if (!property) return '—';
    const { name, origin } = property;
    let value = property.value;
    if ((name === 'Width' || name === 'Height') && value === 'NaN') value = 'Auto';
    if ((name === 'MaxWidth' || name === 'MaxHeight') && value === 'inf') value = 'Unbounded';
    const label = origin && html(origin.label);
    return `${html(value)}${label ? `<small>${label}</small>` : ''}`;
}
