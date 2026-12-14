// Not in the original. The part of a view that an on-screen keyboard covers, from the visual
// viewport, for browsers without the VirtualKeyboard API (Safari on iOS, Firefox on Android).
// There the keyboard does not resize the layout viewport: the visual viewport ends above it.

export interface ElementBox {
    readonly top: number;
    readonly bottom: number;
    readonly width: number;
}

export interface VisualViewportBox {
    readonly offsetTop: number;
    readonly height: number;
    readonly scale: number;
}

// The visual viewport also shrinks when the browser shows its toolbars (up to about 60 CSS
// pixels on phones); a covered strip lower than this is not taken for a keyboard.
export const minimumKeyboardHeight = 80;

// The covered rectangle in the coordinates of the element (x, y, width, height), all zero when
// nothing is covered, or null when the page is pinch-zoomed: the visual viewport then shows a
// magnified part of the page and says nothing about a keyboard.
export function keyboardRectOf(element: ElementBox, viewport: VisualViewportBox): [number, number, number, number] | null {
    if (!Number.isFinite(viewport.scale) || Math.abs(viewport.scale - 1) > 0.01) { return null; }
    const visibleBottom = viewport.offsetTop + viewport.height;
    // The keyboard covers the element from the bottom of the visible part down, not more than all of it.
    const covered = Math.min(element.bottom - element.top, element.bottom - visibleBottom);
    if (!Number.isFinite(covered) || covered < minimumKeyboardHeight) { return [0, 0, 0, 0]; }
    return [0, Math.max(0, visibleBottom - element.top), element.width, covered];
}
