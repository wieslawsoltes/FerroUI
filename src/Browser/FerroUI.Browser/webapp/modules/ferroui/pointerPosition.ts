import { getComputedStyleOf, isNodeLike, ownerWindowOf } from "./realm";

// Not in the original. The position of a pointer in the view, for every pointer, wheel and drag
// event and for the coalesced points of a move (docs/porting/browser-platform.md, section 8).
//
// The original passes `offsetX` and `offsetY` of the event and takes them for logical units of the
// view. That holds only when three things agree: the target of the event has its padding corner at
// the corner of the picture (the target is the canvas when the pointer is not captured and the
// element of the view while it is), the canvas has no border or padding, and the device pixel ratio
// the framework renders at is the ratio of the canvas's backing size to its CSS size. Here the
// position is measured from where the picture is: the client coordinates of the event, less the
// corner of the canvas's content box, converted with the scale of what is drawn there.

// What the position is computed from, measured once per event.
export interface ViewBox {
    // The corner of the canvas's border box in client coordinates.
    left: number;
    top: number;
    // How many client pixels one CSS pixel of the canvas covers (a transform or `zoom` of an
    // ancestor makes it differ from 1).
    scaleX: number;
    scaleY: number;
    // Border plus padding of the canvas, left and top, in its own CSS pixels.
    insetLeft: number;
    insetTop: number;
    // Logical units of the view per CSS pixel of the content box.
    unitsX: number;
    unitsY: number;
}

// The computed style properties the box needs (a live `CSSStyleDeclaration` in the page).
export interface BoxStyle {
    boxSizing: string;
    width: string;
    height: string;
    borderLeftWidth: string;
    borderRightWidth: string;
    borderTopWidth: string;
    borderBottomWidth: string;
    paddingLeft: string;
    paddingRight: string;
    paddingTop: string;
    paddingBottom: string;
}

export interface ClientRect {
    left: number;
    top: number;
    width: number;
    height: number;
}

// The size the framework renders the view at: the backing size of the canvas in device pixels and
// the scaling (device pixels per logical unit); the client size of the view is their quotient.
export interface RenderSize {
    width: number;
    height: number;
    scaling: number;
}

const px = (value: string): number => {
    const parsed = parseFloat(value);
    return Number.isFinite(parsed) ? parsed : 0;
};

const ratio = (numerator: number, denominator: number): number =>
    numerator > 0 && denominator > 0 ? numerator / denominator : 1;

// The box of a canvas with bounding rectangle `rect`, computed style `style`, rendered at `render`.
// Pure: the page passes `getBoundingClientRect()` and `getComputedStyle()` of the canvas.
export function measureViewBox(rect: ClientRect, style: BoxStyle, render: RenderSize): ViewBox {
    const borderLeft = px(style.borderLeftWidth);
    const borderTop = px(style.borderTopWidth);
    const borderX = borderLeft + px(style.borderRightWidth);
    const borderY = borderTop + px(style.borderBottomWidth);
    const paddingLeft = px(style.paddingLeft);
    const paddingTop = px(style.paddingTop);
    const paddingX = paddingLeft + px(style.paddingRight);
    const paddingY = paddingTop + px(style.paddingBottom);
    let contentWidth = px(style.width);
    let contentHeight = px(style.height);
    if (style.boxSizing === "border-box") {
        contentWidth -= borderX + paddingX;
        contentHeight -= borderY + paddingY;
    }
    contentWidth = Math.max(0, contentWidth);
    contentHeight = Math.max(0, contentHeight);
    const scaling = render.scaling > 0 ? render.scaling : 1;
    return {
        left: rect.left,
        top: rect.top,
        scaleX: ratio(rect.width, contentWidth + borderX + paddingX),
        scaleY: ratio(rect.height, contentHeight + borderY + paddingY),
        insetLeft: borderLeft + paddingLeft,
        insetTop: borderTop + paddingTop,
        // The backing store is stretched over the content box, so a CSS pixel there shows
        // (backing size / CSS size) device pixels, which are (1 / scaling) logical units each.
        unitsX: ratio(render.width / scaling, contentWidth),
        unitsY: ratio(render.height / scaling, contentHeight)
    };
}

// The position in logical units of the view of the client point (`clientX`, `clientY`).
export function viewPoint(box: ViewBox, clientX: number, clientY: number): [number, number] {
    return [
        ((clientX - box.left) / box.scaleX - box.insetLeft) * box.unitsX,
        ((clientY - box.top) / box.scaleY - box.insetTop) * box.unitsY
    ];
}

// The canvas of each view element and the size it is rendered at, registered by the canvas surface.
export interface ViewCanvas {
    readonly canvas: HTMLCanvasElement;
    readonly width: number;
    readonly height: number;
    readonly scaling: number;
}

interface ViewCanvasEntry {
    view: ViewCanvas;
    style: CSSStyleDeclaration;
    cached?: ViewBox;
    cachedW: number;
    cachedH: number;
    cachedS: number;
    cachedGen: number;
    observer?: ResizeObserver;
}

const viewCanvases = new WeakMap<Element, ViewCanvasEntry>();
let layoutGeneration = 0;
const listenedWindows = new WeakSet<object>();

function bumpLayoutGeneration(): void {
    layoutGeneration++;
}

function ensureWindowListeners(win: Window & typeof globalThis): void {
    if (listenedWindows.has(win) || typeof win.addEventListener !== "function") {
        return;
    }
    listenedWindows.add(win);
    win.addEventListener("resize", bumpLayoutGeneration, { passive: true });
    win.addEventListener("scroll", bumpLayoutGeneration, { capture: true, passive: true });
}

export function setViewCanvas(container: Element, view: ViewCanvas): void {
    const previous = viewCanvases.get(container);
    previous?.observer?.disconnect();
    const win = ownerWindowOf(view.canvas);
    ensureWindowListeners(win);
    const entry: ViewCanvasEntry = {
        view,
        style: getComputedStyleOf(view.canvas),
        cached: undefined,
        cachedW: -1,
        cachedH: -1,
        cachedS: -1,
        cachedGen: -1
    };
    const ResizeObserverCtor = win.ResizeObserver ?? globalThis.ResizeObserver;
    if (typeof ResizeObserverCtor === "function" && isNodeLike(view.canvas)) {
        const observer = new ResizeObserverCtor(() => { entry.cached = undefined; });
        observer.observe(view.canvas);
        entry.observer = observer;
    }
    // The computed style is live: measured lazily and cached until layout, resize, scroll, or render size changes.
    viewCanvases.set(container, entry);
}

export function clearViewCanvas(container: Element, view: ViewCanvas): void {
    const existing = viewCanvases.get(container);
    if (existing?.view === view) {
        existing.observer?.disconnect();
        viewCanvases.delete(container);
    }
}

export function invalidateViewBox(container: Element): void {
    const existing = viewCanvases.get(container);
    if (existing) {
        existing.cached = undefined;
    }
}

// The box of the view of `container` as it is now. A view without a canvas (none created yet)
// takes the box of its element, at one logical unit per CSS pixel.
export function viewBoxOf(container: Element): ViewBox {
    const entry = viewCanvases.get(container);
    if (entry == null) {
        const rect = container.getBoundingClientRect();
        return { left: rect.left, top: rect.top, scaleX: 1, scaleY: 1, insetLeft: 0, insetTop: 0, unitsX: 1, unitsY: 1 };
    }
    const { view, style } = entry;
    if (entry.cached !== undefined &&
        entry.cachedGen === layoutGeneration &&
        entry.cachedW === view.width &&
        entry.cachedH === view.height &&
        entry.cachedS === view.scaling) {
        return entry.cached;
    }
    const box = measureViewBox(view.canvas.getBoundingClientRect(), style, view);
    entry.cached = box;
    entry.cachedW = view.width;
    entry.cachedH = view.height;
    entry.cachedS = view.scaling;
    entry.cachedGen = layoutGeneration;
    return box;
}
