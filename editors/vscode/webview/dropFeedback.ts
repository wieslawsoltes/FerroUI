import type { DropLanding, PlacementParticipant } from '../src/dropLandingProtocol';
import { create, element, icon } from './dom';

type DropState = 'pending' | 'outside' | 'valid' | 'error';

export class DropFeedback {
    readonly element: HTMLElement;
    private readonly title = create('strong');
    private readonly detail = create('span');

    constructor(id: string) {
        this.element = element(id);
        const content = create('span');
        content.className = 'drop-feedback-content';
        content.append(this.title, this.detail);
        this.detail.className = 'drop-feedback-detail';
        this.element.append(icon('list-tree'), content);
    }

    show(text: string, state: DropState, landing?: DropLanding): void {
        const path = landing?.path.map(label) ?? [];
        const breadcrumb = path.length > 3 ? ['…', ...path.slice(-3)] : path;
        const title = breadcrumb.length ? breadcrumb.join(' › ') : text;
        const description = landing ? explainLanding(landing, text) : '';
        this.element.dataset.state = state;
        if (this.title.textContent !== title) this.title.textContent = title;
        if (this.detail.textContent !== description) this.detail.textContent = description;
        this.detail.hidden = !description;
        this.element.title = [path.join(' › '), description].filter(Boolean).join('\n');
        this.element.hidden = !title;
    }

    clear(): void { this.element.hidden = true; }
}

function explainLanding(landing: DropLanding, description: string): string {
    const { items, before, after, index } = landing;
    const moving = items.length > 1 ? `${items.length} controls` : items[0] && label(items[0]);
    const position = index === undefined ? undefined : `Position ${index + 1}`;
    const neighbors = before && after ? `Between ${label(before)} and ${label(after)}`
        : after ? `Before ${label(after)}` : before ? `After ${label(before)}` : undefined;
    const layout = index === undefined || / · /.test(description) ? description : undefined;
    return [moving, position, neighbors, layout].filter(Boolean).join(' · ');
}

function label(item: PlacementParticipant): string { return item.name || item.type; }
