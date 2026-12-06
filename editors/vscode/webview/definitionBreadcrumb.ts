import { templateLabels } from '../src/itemTemplateLabels';
import type { CanvasSnapshot, FromDesigner } from '../src/protocol';
import { element } from './dom';

const icons: Record<string, string> = {
    ControlTemplate: 'symbol-structure',
    DataTemplate: 'symbol-interface',
    Style: 'paintcan',
    ControlTheme: 'color-mode',
    UserControl: 'symbol-class',
    CustomControl: 'symbol-class',
    Resource: 'symbol-property',
    ResourceDictionary: 'folder-library',
};

export class DefinitionBreadcrumb {
    private readonly nav = element('definition-breadcrumb');
    private readonly parent = element('definition-parent');
    private readonly title = element('definition-title');
    private readonly icon = this.nav.querySelector<HTMLElement>('.definition-location > .codicon')!;
    private readonly back = element<HTMLButtonElement>('return-document');
    private readonly pin = element<HTMLButtonElement>('pin-definition');
    private token?: number;

    constructor(post: (message: FromDesigner) => void, restoreFocus: () => void) {
        this.back.addEventListener('click', () => {
            if (this.token === undefined) return;
            post({ type: 'leaveDefinition', token: this.token });
            restoreFocus();
        });
        this.pin.addEventListener('click', () => {
            if (this.token !== undefined && !this.pin.hidden && !this.pin.disabled) {
                post({ type: 'pinDefinition', token: this.token });
            }
        });
    }

    update(snapshot: CanvasSnapshot | undefined, token: number | undefined): void {
        this.token = token;
        const rust = snapshot?.rustTemplate;
        const definition = snapshot?.definitionScope;
        this.nav.hidden = definition === undefined && !rust;
        if (this.nav.hidden) return;
        const info = snapshot?.definitionInfo;
        const node = snapshot?.nodes.find(node => node.id === definition);
        const title = rust ? templateLabels[rust] : info?.title ?? node?.name ?? node?.label ?? 'Definition';
        if (this.title.textContent !== title) this.title.textContent = this.title.title = title;
        const glyph = info && icons[info.kind];
        this.icon.className = `codicon codicon-${glyph ?? 'symbol-structure'}`;
        const parent = rust ? 'Rust view' : 'Document';
        if (this.parent.textContent !== parent) this.parent.textContent = parent;
        const label = rust ? 'Return to the owning Rust view' : 'Return to document preview';
        this.back.title = label;
        this.back.setAttribute('aria-label', label);
        this.back.disabled = token === undefined;
        this.pin.hidden = !snapshot?.definitionStageCapture || !info?.stageable || definition === undefined;
        this.pin.disabled = token === undefined || !snapshot?.image || Boolean(snapshot.renderError);
    }
}
