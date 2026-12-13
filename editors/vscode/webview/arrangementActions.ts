import { arrangementMinimumSelection, arrangementOperations, type ArrangementOperation } from '../src/arrangementProtocol';
import { create, element, iconButton } from './dom';

const groups = [
    ['Gap', [['gap', 'arrow-swap']]],
    ['Alignment', [
        ['align_left', 'layout-sidebar-left'], ['align_horizontal_center', 'layout-centered'],
        ['align_right', 'layout-sidebar-right'], ['align_top', 'layout-sidebar-left', true],
        ['align_vertical_center', 'layout-centered', true], ['align_bottom', 'layout-sidebar-right', true],
    ]],
    ['Distribution', [['distribute_horizontal', 'split-horizontal'], ['distribute_vertical', 'split-vertical']]],
    ['Size', [['match_width', 'arrow-both'], ['match_height', 'arrow-both', true], ['match_size', 'screen-full']]],
] as const;

export function arrangementActions(review: (operation: ArrangementOperation) => void) {
    const toolbar = create('div');
    toolbar.className = 'arrangement-actions';
    toolbar.hidden = true;
    const buttons = new Map<ArrangementOperation, HTMLButtonElement>();
    for (const [label, items] of groups) {
        const group = create('div');
        group.className = 'arrangement-action-group';
        group.setAttribute('role', 'group');
        group.setAttribute('aria-label', label);
        for (const [operation, glyph, rotate] of items) {
            const button = iconButton(glyph, arrangementOperations[operation], () => review(operation));
            button.setAttribute('aria-pressed', 'false');
            if (rotate) button.classList.add('arrangement-rotate');
            buttons.set(operation, button);
            group.append(button);
        }
        toolbar.append(group);
    }
    element('canvas-arrangement-message').before(toolbar);
    return {
        update(available: boolean, selectionCount: number) {
            toolbar.hidden = !available;
            for (const [action, button] of buttons) {
                button.disabled = selectionCount < arrangementMinimumSelection(action);
            }
        },
        select(operation?: ArrangementOperation) {
            for (const [action, button] of buttons) {
                button.setAttribute('aria-pressed', String(action === operation));
            }
        },
    };
}
