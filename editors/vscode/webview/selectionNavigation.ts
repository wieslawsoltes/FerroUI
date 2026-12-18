import type { FrameTarget } from '../src/protocol';
import { selectionDirections, type SelectionDirection, type SelectionNavigationRequest } from '../src/selectionNavigationProtocol';
import { anchorPopover, element } from './dom';

const shortcuts = new Map<string, SelectionDirection>([
    ['ArrowUp', 'parent'], ['ArrowDown', 'children'], ['ArrowLeft', 'previous'], ['ArrowRight', 'next'],
]);

export class SelectionNavigation {
    private readonly button = element<HTMLButtonElement>('selection-navigation');
    private readonly menu = element('selection-navigation-menu');
    private target?: { frame: FrameTarget; selection: number[] };

    constructor(canvas: HTMLElement, private readonly post: (message: SelectionNavigationRequest) => void) {
        anchorPopover(this.button, this.menu);
        for (const direction of selectionDirections) {
            element(`selection-${direction}`).onclick = () => {
                this.menu.hidePopover();
                this.button.focus({ preventScroll: true });
                this.navigate(direction);
            };
        }
        canvas.addEventListener('keydown', event => {
            if (event.target !== canvas || !this.target || !event.altKey || event.shiftKey
                || event.ctrlKey || event.metaKey || event.isComposing || event.defaultPrevented) return;
            const direction = shortcuts.get(event.key);
            if (!direction) return;
            event.preventDefault();
            if (!event.repeat) this.navigate(direction);
        });
    }

    update(target?: { frame: FrameTarget; selection: number[] }): void {
        this.target = target?.selection.length ? target : undefined;
        this.button.hidden = !this.target;
        if (!this.target && this.menu.matches(':popover-open')) this.menu.hidePopover();
    }

    private navigate(direction: SelectionDirection): void {
        if (this.target) this.post({ type: 'navigateSelection', ...this.target, direction });
    }
}
