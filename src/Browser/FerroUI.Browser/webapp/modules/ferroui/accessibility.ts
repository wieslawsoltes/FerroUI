import { FerroExports } from "./ferroExports";
import { isHtmlElementLike, ownerDocumentOf, ownerWindowOf } from "./realm";

// Not in the original, whose browser backend draws to its canvas only: a screen reader finds nothing
// in the page, and the element picker of the developer tools finds the canvas. The framework mirrors
// the automation tree of a view (its automation peers, the tree UI Automation, AT-SPI and the
// Android access helper read on the other platforms) into the accessibility host of the view, an
// element of no size over the canvas (docs/porting/browser-accessibility.md):
//
// - one element per peer, nested as the peers are, absolutely positioned at the bounds of its peer
//   (relative to its parent element), with the ARIA role, name, states and value of the peer, and
//   the class and automation id of its control as `data-ferroui-type` and `data-ferroui-name`;
// - the elements are transparent and take no pointer events, while a screen reader reads the
//   elements and the element picker finds them;
// - the container names the focused peer with `aria-activedescendant`. The DOM inputs that take
//   focus for text entry carry the focused text peer's name and a reference to its mirror;
// - a click on an element (what a screen reader does to activate it) is sent to the framework, which
//   invokes, toggles, selects, expands or focuses its peer.
//
// The framework sends what changed once per animation frame (`requestUpdate`, then `apply` with a
// batch): the elements are created once and only the changed attributes are written.
//
// By default the mirror is built on demand, as Flutter and Uno Platform do on the web: a page cannot
// tell whether a screen reader runs, so the host holds a visually hidden "Enable accessibility" button
// that a screen reader finds first; activating it (or `FerroView::set_accessibility_enabled`, or a
// click on the button from the console of the developer tools) builds the mirror.

/** A change of one element: its id, then only the fields that changed. */
interface NodeChange {
    i: number;
    // Removed, with its descendants.
    d?: 1;
    // The parent element (0: the host) and the index among the elements of the parent.
    p?: number;
    x?: number;
    // ARIA role ("" for none), name, description, text content (the value or the text of a text
    // element), placeholder.
    r?: string;
    n?: string;
    h?: string;
    t?: string;
    ph?: string;
    // The bounds, relative to the parent element, in CSS pixels.
    b?: [number, number, number, number];
    // The ARIA states: each a string, or "" to remove the attribute.
    s?: Record<string, string>;
    // The class name and the automation id of the control.
    ct?: string;
    ci?: string;
}

/** What the frames of the mirror cost, when a probe asks for it: their number and their time. */
interface AccessibilityWork {
    frames: number;
    ms: number;
}

interface Batch {
    // The changes in tree order: a parent comes before its children.
    c: NodeChange[];
    // The focused element (0 for none), when it changed.
    f?: number;
}

class AccessibilityState {
    readonly elements = new Map<number, HTMLElement>();
    readonly roles = new Map<number, string>();
    readonly bounds = new Map<number, [number, number, number, number]>();
    readonly inputProxies: readonly HTMLElement[];
    frame = 0;
    frameIsTimeout = false;
    frameWindow: (Window & typeof globalThis) | null = null;
    focused = 0;
    enabled = false;
    pointerDownInMirror = false;
    autoEnabled = false;
    usesSharedStyle = false;
    styledRoot: unknown = null;
    windowTarget: (Window & typeof globalThis) | null = null;
    onPointerDown?: (event: Event) => void;
    onClearPointerDown?: () => void;
    onClick?: (event: MouseEvent) => void;
    onFocusIn?: (event: FocusEvent) => void;
    onInput?: (event: Event) => void;
    onChange?: (event: Event) => void;

    constructor(
        readonly host: HTMLElement,
        readonly container: HTMLElement,
        readonly topLevelId: number,
        readonly prefix: string
    ) {
        this.inputProxies = Array.from(container.querySelectorAll<HTMLElement>(
            ":scope > .ferroui-input-element, :scope > .ferroui-text-input-element"
        ));
    }
}

const STATE = Symbol("ferroui-accessibility");
type HostWithState = HTMLElement & { [STATE]?: AccessibilityState };

const VALUE_MIRROR_ROLES: ReadonlySet<string> = new Set([
    "textbox",
    "combobox",
    "spinbutton"
]);

const RANGE_ROLES: ReadonlySet<string> = new Set([
    "slider",
    "spinbutton"
]);

const A11Y_STYLE_ID = "ferroui-a11y-style";
const A11Y_NODE_CLASS = "ferroui-a11y-node";

function parseA11yQueryFlag(query: string | undefined): boolean {
    if (typeof query !== "string" || query.length === 0) {
        return false;
    }
    const q = query.startsWith("?") ? query : `?${query}`;
    const params = new URLSearchParams(q);
    if (!params.has("ferroui-a11y")) {
        return false;
    }
    const flag = (params.get("ferroui-a11y") ?? "").trim().toLowerCase();
    return flag === "" || flag === "1" || flag === "true";
}

function checkWindowOptIn(win: (Window & typeof globalThis) | null | undefined): boolean {
    if (!win) {
        return false;
    }
    if ((win as { __ferrouiEnableAccessibility?: unknown }).__ferrouiEnableAccessibility === true) {
        return true;
    }
    const search = win.location?.search;
    if (parseA11yQueryFlag(search)) {
        return true;
    }
    const hash = win.location?.hash;
    if (typeof hash === "string") {
        const qIndex = hash.indexOf("?");
        if (qIndex >= 0 && parseA11yQueryFlag(hash.slice(qIndex))) {
            return true;
        }
    }
    return false;
}

/**
 * Returns true when the page explicitly opted into eager accessibility mirror
 * activation for browser automation tools (Playwright, Puppeteer, Cypress,
 * Selenium, WebdriverIO) via `?ferroui-a11y` / `?ferroui-a11y=1` /
 * `?ferroui-a11y=true` (search or hash query) or
 * `globalThis.__ferrouiEnableAccessibility === true`.
 *
 * Pages without an explicit opt-in keep on-demand mode untouched so only the
 * `.ferroui-enable-accessibility` button is present until activated.
 */
export function shouldAutoEnableAccessibility(win?: (Window & typeof globalThis) | null): boolean {
    try {
        if ((globalThis as { __ferrouiEnableAccessibility?: unknown }).__ferrouiEnableAccessibility === true) {
            return true;
        }
        if (checkWindowOptIn(win)) {
            return true;
        }
        const opener = (win as { opener?: (Window & typeof globalThis) | null } | null | undefined)?.opener;
        if (opener && opener !== win && checkWindowOptIn(opener)) {
            return true;
        }
    } catch {
        // Ignore restricted or cross-origin location/opener access.
    }
    return false;
}

// Roles that represent interactive or leaf controls hit-tested by `document.elementFromPoint` and
// browser automation (#2219). Structural containers and unnamed text nodes keep
// `pointer-events: none` so wrappers never occlude interactive controls or blank canvas, and so
// inner text inside a button never steals hit-testing from the button itself.
export const HIT_TESTABLE_ROLES: ReadonlySet<string> = new Set([
    "button",
    "cell",
    "checkbox",
    "columnheader",
    "combobox",
    "gridcell",
    "link",
    "menuitem",
    "menuitemcheckbox",
    "menuitemradio",
    "option",
    "radio",
    "row",
    "scrollbar",
    "slider",
    "spinbutton",
    "switch",
    "tab",
    "textbox",
    "treeitem"
]);

export function isHitTestableRole(role: string): boolean {
    return HIT_TESTABLE_ROLES.has(role);
}

const ELEMENT_STYLE =
    "position:absolute;box-sizing:border-box;margin:0;padding:0;border:0;overflow:visible;" +
    "color:transparent;background:transparent;pointer-events:none;white-space:pre;" +
    "font-size:1px;line-height:1px;outline:none;user-select:none;-webkit-user-select:none;" +
    "cursor:inherit;touch-action:none";

interface ShadowRootLike {
    host?: unknown;
    appendChild?: (node: Node) => Node;
    getElementById?: (id: string) => Element | null;
    querySelector?: (selector: string) => Element | null;
}

function ensureSharedStyle(host: HTMLElement): boolean {
    try {
        const doc = ownerDocumentOf(host);
        const rootNode: unknown = typeof host.getRootNode === "function" ? host.getRootNode() : null;
        if (rootNode !== null && rootNode !== doc && typeof (rootNode as ShadowRootLike).host === "object" && (rootNode as ShadowRootLike).host !== null) {
            const shadow = rootNode as ShadowRootLike;
            if (typeof shadow.appendChild !== "function") {
                return false;
            }
            const existing = typeof shadow.getElementById === "function"
                ? shadow.getElementById(A11Y_STYLE_ID)
                : (typeof shadow.querySelector === "function" ? shadow.querySelector(`#${A11Y_STYLE_ID}`) : null);
            if (existing === null) {
                const style = doc.createElement("style");
                style.id = A11Y_STYLE_ID;
                style.textContent = `.${A11Y_NODE_CLASS}{${ELEMENT_STYLE}}`;
                shadow.appendChild(style);
            }
            return true;
        }
        const head = (doc as { head?: HTMLElement | null }).head;
        if (!head || typeof head.appendChild !== "function" || typeof doc.getElementById !== "function") {
            return false;
        }
        if (!doc.getElementById(A11Y_STYLE_ID)) {
            const style = doc.createElement("style");
            style.id = A11Y_STYLE_ID;
            style.textContent = `.${A11Y_NODE_CLASS}{${ELEMENT_STYLE}}`;
            head.appendChild(style);
        }
        return true;
    } catch {
        return false;
    }
}

function resolveMirrorElement(host: HTMLElement, target: EventTarget | null): HTMLElement | null {
    let cur = target as (Node & { parentElement?: HTMLElement | null; nodeType?: number }) | null;
    while (cur && cur !== host) {
        if (isHtmlElementLike(cur) && cur.dataset?.ferrouiId) {
            return cur;
        }
        cur = cur.parentElement ?? null;
    }
    return null;
}

interface FerroBrowserApi {
    enableAccessibility?: () => number;
    disableAccessibility?: () => number;
    isAccessibilityEnabled?: () => boolean;
}

interface PendingPlacement {
    element: HTMLElement;
    parentId: number;
    index: number;
    offset: number;
}

export class FerroAccessibility {
    private static readonly attached = new Map<number, AccessibilityState>();

    /**
     * Activates accessibility mirroring for every currently attached FerroUI
     * top-level view in this page. Intended for browser E2E test suites
     * (`window.ferroui.enableAccessibility()`). Returns the number of views
     * notified.
     */
    public static enableAll(): number {
        let count = 0;
        for (const state of FerroAccessibility.attached.values()) {
            FerroExports.AccessibilityHelper?.OnAction(state.topLevelId, 0, "enable");
            count += 1;
        }
        return count;
    }

    /**
     * Disables accessibility mirroring for every currently attached FerroUI
     * top-level view in this page (`window.ferroui.disableAccessibility()`).
     */
    public static disableAll(): number {
        let count = 0;
        for (const state of FerroAccessibility.attached.values()) {
            FerroExports.AccessibilityHelper?.OnAction(state.topLevelId, 0, "disable");
            count += 1;
        }
        return count;
    }

    /**
     * Returns true when at least one attached FerroUI top-level view currently
     * has its accessibility mirror active.
     */
    public static isAnyEnabled(): boolean {
        for (const state of FerroAccessibility.attached.values()) {
            if (state.enabled) {
                return true;
            }
        }
        return false;
    }

    /** Programmatically sets text value on a mirrored control (`OnAction("setValue:...")`). */
    public static setValue(host: HTMLElement, id: number, value: string): void {
        const state = (host as HostWithState)[STATE];
        if (state && id > 0) {
            FerroExports.AccessibilityHelper?.OnAction(state.topLevelId, id, `setValue:${value}`);
        }
    }

    /** Programmatically sets numeric range value on a mirrored slider/spinbutton. */
    public static setRangeValue(host: HTMLElement, id: number, value: number): void {
        const state = (host as HostWithState)[STATE];
        if (state && id > 0 && Number.isFinite(value)) {
            FerroExports.AccessibilityHelper?.OnAction(state.topLevelId, id, `setRangeValue:${value}`);
        }
    }

    /** Programmatically moves FerroUI keyboard focus to a mirrored control. */
    public static focusNode(host: HTMLElement, id: number): void {
        const state = (host as HostWithState)[STATE];
        if (state && id > 0) {
            FerroExports.AccessibilityHelper?.OnAction(state.topLevelId, id, "focus");
        }
    }

    /** Programmatically scrolls a mirrored control into view in FerroUI. */
    public static scrollIntoView(host: HTMLElement, id: number): void {
        const state = (host as HostWithState)[STATE];
        if (state && id > 0) {
            FerroExports.AccessibilityHelper?.OnAction(state.topLevelId, id, "scrollIntoView");
        }
    }

    /**
     * Detaches all DOM listeners, cancels pending animation frames, clears mirrored
     * elements and container ARIA state, and removes the host from the active registry
     * so closed views and popups never leak listeners, stale DOM nodes, or memory.
     */
    public static detach(host: HTMLElement): void {
        const state = (host as HostWithState)[STATE];
        if (!state) {
            return;
        }
        FerroAccessibility.cancelScheduledFrame(state);
        try {
            if (state.onPointerDown) {
                host.removeEventListener("pointerdown", state.onPointerDown, true);
            }
            if (state.onClick) {
                host.removeEventListener("click", state.onClick);
            }
            if (state.onFocusIn) {
                host.removeEventListener("focusin", state.onFocusIn, true);
            }
            if (state.onInput) {
                host.removeEventListener("input", state.onInput, true);
            }
            if (state.onChange) {
                host.removeEventListener("change", state.onChange, true);
            }
            if (state.onClearPointerDown) {
                state.container.removeEventListener("pointerup", state.onClearPointerDown, true);
                state.container.removeEventListener("pointercancel", state.onClearPointerDown, true);
                state.windowTarget?.removeEventListener?.("pointerup", state.onClearPointerDown, true);
                state.windowTarget?.removeEventListener?.("pointercancel", state.onClearPointerDown, true);
                state.windowTarget?.removeEventListener?.("blur", state.onClearPointerDown);
            }
        } catch {
            // Ignore closed popup dead-object errors during listener removal.
        }
        try {
            for (const child of Array.from(host.children)) {
                child.remove();
            }
        } catch {
            // Ignore closed popup dead-object errors during DOM child cleanup.
        }
        try {
            state.focused = 0;
            FerroAccessibility.syncFocus(state);
            if (state.container.getAttribute("role") === "application") {
                state.container.removeAttribute("role");
            }
        } catch {
            // Ignore closed popup dead-object errors during container ARIA reset.
        }
        state.elements.clear();
        state.roles.clear();
        state.bounds.clear();
        state.enabled = false;
        state.focused = 0;
        if (FerroAccessibility.attached.get(state.topLevelId) === state) {
            FerroAccessibility.attached.delete(state.topLevelId);
        }
        (host as HostWithState)[STATE] = undefined;
    }

    // Makes `host` the accessibility host of the view in `container`, whose top-level is
    // `topLevelId`: assistive-technology activations go to the framework while real pointer events
    // bubble to `container` (`input.ts`) without double-activating controls (#2219).
    public static attach(host: HTMLElement, container: HTMLElement, topLevelId: number): void {
        if ((host as HostWithState)[STATE]) {
            FerroAccessibility.detach(host);
        }
        const prefix = `ferroui-a11y-${container.getAttribute("data-containerId") ?? topLevelId}-`;
        const state = new AccessibilityState(host, container, topLevelId, prefix);
        state.styledRoot = typeof host.getRootNode === "function" ? host.getRootNode() : null;
        state.usesSharedStyle = ensureSharedStyle(host);

        const win = ownerWindowOf(host) as (Window & typeof globalThis & {
            ferroui?: FerroBrowserApi;
        }) | null;
        state.windowTarget = win;

        const onPointerDown = (event: Event): void => {
            const target = event.target;
            if (isHtmlElementLike(target) && !target.classList.contains("ferroui-enable-accessibility")) {
                state.pointerDownInMirror = true;
            }
        };
        const onClearPointerDown = (): void => {
            if (state.pointerDownInMirror) {
                setTimeout(() => { state.pointerDownInMirror = false; }, 0);
            }
        };
        const onClick = (event: MouseEvent): void => {
            const target = event.target;
            if (isHtmlElementLike(target) && target.classList.contains("ferroui-enable-accessibility")) {
                event.preventDefault();
                event.stopPropagation();
                FerroExports.AccessibilityHelper?.OnAction(state.topLevelId, 0, "enable");
                state.container.focus({ preventScroll: true });
                return;
            }
            const mirrorEl = resolveMirrorElement(host, target);
            if (!mirrorEl) {
                return;
            }
            // Real mouse/touch/pen clicks over a hit-testable mirrored element already reached the
            // framework via `container`'s pointer listeners (`input.ts`); ignore the trailing DOM
            // `click` so the control is not invoked twice (#2219). Screen-reader activations and
            // programmatic `element.click()` carry no pointer press (`pointerType === ""`,
            // `detail === 0`) and dispatch `OnAction("click")`.
            const pointerType = (event as Partial<PointerEvent>).pointerType;
            const fromPointer = state.pointerDownInMirror ||
                (typeof pointerType === "string" && pointerType.length > 0) ||
                event.detail > 0;
            state.pointerDownInMirror = false;
            if (fromPointer) {
                return;
            }
            const id = Number(mirrorEl.dataset.ferrouiId);
            if (id > 0) {
                event.preventDefault();
                event.stopPropagation();
                FerroExports.AccessibilityHelper?.OnAction(state.topLevelId, id, "click");
            }
        };
        const onFocusIn = (event: FocusEvent): void => {
            const mirrorEl = resolveMirrorElement(host, event.target);
            if (!mirrorEl) {
                return;
            }
            const id = Number(mirrorEl.dataset.ferrouiId);
            if (id > 0 && id !== state.focused) {
                FerroExports.AccessibilityHelper?.OnAction(state.topLevelId, id, "focus");
            }
        };
        const handleValueEvent = (event: Event): void => {
            const mirrorEl = resolveMirrorElement(host, event.target);
            if (!mirrorEl) {
                return;
            }
            const id = Number(mirrorEl.dataset.ferrouiId);
            if (!(id > 0)) {
                return;
            }
            const role = state.roles.get(id) ?? mirrorEl.getAttribute("role") ?? "";
            const rawVal = (mirrorEl as unknown as { value?: unknown }).value;
            const strVal = typeof rawVal === "string"
                ? rawVal
                : (mirrorEl.getAttribute("data-ferroui-value") ?? mirrorEl.textContent ?? "");
            if (RANGE_ROLES.has(role)) {
                const trimmed = strVal.trim();
                if (trimmed.length === 0) {
                    if (role === "spinbutton") {
                        FerroExports.AccessibilityHelper?.OnAction(state.topLevelId, id, "setValue:");
                    }
                    return;
                }
                const parsed = Number(trimmed);
                if (Number.isFinite(parsed)) {
                    FerroExports.AccessibilityHelper?.OnAction(state.topLevelId, id, `setRangeValue:${parsed}`);
                }
            } else if (VALUE_MIRROR_ROLES.has(role)) {
                FerroExports.AccessibilityHelper?.OnAction(state.topLevelId, id, `setValue:${strVal}`);
            }
        };

        state.onPointerDown = onPointerDown;
        state.onClearPointerDown = onClearPointerDown;
        state.onClick = onClick;
        state.onFocusIn = onFocusIn;
        state.onInput = handleValueEvent;
        state.onChange = handleValueEvent;
        (host as HostWithState)[STATE] = state;
        FerroAccessibility.attached.set(topLevelId, state);

        host.addEventListener("pointerdown", onPointerDown, true);
        host.addEventListener("click", onClick);
        host.addEventListener("focusin", onFocusIn, true);
        host.addEventListener("input", handleValueEvent, true);
        host.addEventListener("change", handleValueEvent, true);
        container.addEventListener("pointerup", onClearPointerDown, true);
        container.addEventListener("pointercancel", onClearPointerDown, true);
        win?.addEventListener?.("pointerup", onClearPointerDown, true);
        win?.addEventListener?.("pointercancel", onClearPointerDown, true);
        win?.addEventListener?.("blur", onClearPointerDown);

        if (win) {
            const api = win.ferroui ?? (win.ferroui = {});
            if (typeof api.enableAccessibility !== "function") {
                api.enableAccessibility = () => FerroAccessibility.enableAll();
            }
            if (typeof api.disableAccessibility !== "function") {
                api.disableAccessibility = () => FerroAccessibility.disableAll();
            }
            if (typeof api.isAccessibilityEnabled !== "function") {
                api.isAccessibilityEnabled = () => FerroAccessibility.isAnyEnabled();
            }
        }
    }

    // Asks for one call of the framework at the next animation frame, when it has changes to send.
    public static requestUpdate(host: HTMLElement): void {
        const state = (host as HostWithState)[STATE];
        if (!state || state.frame !== 0) {
            return;
        }
        const win = ownerWindowOf(host);
        const invokeFrame = (): void => {
            state.frame = 0;
            state.frameIsTimeout = false;
            state.frameWindow = null;
            // A probe of the page's tests (scripts/browser/navigation-cost.mjs) counts the frames of
            // the mirror and the time the framework takes for them; nothing is counted without one.
            const work = (globalThis as { __ferroAccessibilityWork?: AccessibilityWork }).__ferroAccessibilityWork;
            const start = work ? performance.now() : 0;
            FerroExports.AccessibilityHelper?.OnFrame(state.topLevelId);
            if (work) {
                work.frames += 1;
                work.ms += performance.now() - start;
            }
        };
        if (typeof win?.requestAnimationFrame === "function") {
            state.frameWindow = win;
            state.frameIsTimeout = false;
            state.frame = win.requestAnimationFrame(invokeFrame);
        } else if (typeof requestAnimationFrame === "function") {
            state.frameWindow = null;
            state.frameIsTimeout = false;
            state.frame = requestAnimationFrame(invokeFrame);
        } else {
            state.frameWindow = null;
            state.frameIsTimeout = true;
            state.frame = Number(setTimeout(invokeFrame, 16));
        }
    }

    private static cancelScheduledFrame(state: AccessibilityState): void {
        if (state.frame === 0) {
            return;
        }
        if (state.frameIsTimeout) {
            clearTimeout(state.frame);
        } else {
            const win = state.frameWindow ?? ownerWindowOf(state.host);
            if (typeof win?.cancelAnimationFrame === "function") {
                win.cancelAnimationFrame(state.frame);
            } else if (typeof cancelAnimationFrame === "function") {
                cancelAnimationFrame(state.frame);
            }
        }
        state.frame = 0;
        state.frameIsTimeout = false;
        state.frameWindow = null;
    }

    // Applies a batch of changes (JSON, see `Batch`).
    public static apply(host: HTMLElement, json: string): void {
        const state = (host as HostWithState)[STATE];
        if (!state) {
            return;
        }
        const batch = JSON.parse(json) as Batch;
        state.enabled = true;
        const currentRoot: unknown = typeof state.host.getRootNode === "function" ? state.host.getRootNode() : null;
        if (currentRoot !== state.styledRoot) {
            state.styledRoot = currentRoot;
            state.usesSharedStyle = ensureSharedStyle(state.host);
        }
        // The container handles its own keys and reports its active descendant when it has focus.
        if (state.container.getAttribute("role") !== "application") {
            state.container.setAttribute("role", "application");
        }
        let focusDirty = batch.f !== undefined;
        const focusedId = batch.f ?? state.focused;
        const pendingPlacements = new Map<HTMLElement, PendingPlacement>();
        const reparentedIds = new Set<number>();
        for (const change of batch.c) {
            if (change.d !== 1 && change.p !== undefined) {
                reparentedIds.add(change.i);
            }
        }
        for (const change of batch.c) {
            if (!focusDirty && change.i === focusedId &&
                (change.d === 1 || change.r !== undefined || change.n !== undefined ||
                    change.h !== undefined || change.ph !== undefined || change.s !== undefined)) {
                focusDirty = true;
            }
            if (FerroAccessibility.applyChange(state, change, pendingPlacements, reparentedIds)) {
                focusDirty = true;
            }
        }
        if (pendingPlacements.size > 0) {
            FerroAccessibility.reconcilePlacements(state, pendingPlacements);
        }
        if (batch.f !== undefined) {
            state.focused = batch.f;
        }
        if (focusDirty) {
            FerroAccessibility.syncFocus(state);
        }
    }

    /**
     * Reconciles all element placements for a batch per touched parent so arbitrary sibling
     * permutations (e.g. `[1, 2, 3, 4] -> [3, 2, 4, 1]` where untouched elements omit `p`/`x`),
     * single-item forward moves, insertions, and cross-parent reparenting all converge to the
     * exact target DOM child order without intermediate index-shift corruption.
     */
    private static reconcilePlacements(
        state: AccessibilityState,
        pendingPlacements: Map<HTMLElement, PendingPlacement>
    ): void {
        const byParent = new Map<number, PendingPlacement[]>();
        for (const placement of pendingPlacements.values()) {
            const list = byParent.get(placement.parentId);
            if (list) {
                list.push(placement);
            } else {
                byParent.set(placement.parentId, [placement]);
            }
        }
        for (const [parentId, placements] of byParent.entries()) {
            const parent = parentId === 0 ? state.host : state.elements.get(parentId);
            if (!parent) {
                continue;
            }
            const offset = placements[0].offset;
            const unmoved: HTMLElement[] = [];
            for (let idx = offset; idx < parent.children.length; idx += 1) {
                const child = parent.children[idx] as HTMLElement;
                if (!pendingPlacements.has(child)) {
                    unmoved.push(child);
                }
            }
            const total = unmoved.length + placements.length;
            const desired: Array<HTMLElement | undefined> = Array.from({ length: total });
            const overflow: HTMLElement[] = [];
            const sortedPlacements = placements.slice().sort((a, b) => a.index - b.index);
            for (const placement of sortedPlacements) {
                const slot = Math.max(0, Math.min(total - 1, placement.index));
                if (desired[slot] === undefined) {
                    desired[slot] = placement.element;
                } else {
                    overflow.push(placement.element);
                }
            }
            let unmovedCursor = 0;
            let overflowCursor = 0;
            for (let slot = 0; slot < total; slot += 1) {
                if (desired[slot] !== undefined) {
                    continue;
                }
                if (unmovedCursor < unmoved.length) {
                    desired[slot] = unmoved[unmovedCursor];
                    unmovedCursor += 1;
                } else if (overflowCursor < overflow.length) {
                    desired[slot] = overflow[overflowCursor];
                    overflowCursor += 1;
                }
            }
            for (let slot = 0; slot < total; slot += 1) {
                const el = desired[slot];
                if (!el) {
                    continue;
                }
                const existing = parent.children[slot + offset] ?? null;
                if (existing !== el) {
                    parent.insertBefore(el, existing);
                }
            }
        }
    }

    // Shows or removes the visually hidden button that turns the mirror on (built on demand).
    public static setEnableButton(host: HTMLElement, shown: boolean): void {
        const state = (host as HostWithState)[STATE];
        if (!state) {
            return;
        }
        const existing = host.querySelector(":scope > .ferroui-enable-accessibility");
        if (!shown) {
            existing?.remove();
            return;
        }
        // When the page explicitly opted into auto-enable (`?ferroui-a11y=1` or global flag),
        // schedule activation directly without creating and immediately removing the enable button.
        if (!state.autoEnabled && shouldAutoEnableAccessibility(ownerWindowOf(host))) {
            state.autoEnabled = true;
            existing?.remove();
            const schedule = typeof queueMicrotask === "function"
                ? queueMicrotask
                : (cb: () => void) => {
                    void Promise.resolve().then(cb);
                };
            schedule(() => {
                if ((host as HostWithState)[STATE] === state && !state.enabled) {
                    FerroExports.AccessibilityHelper?.OnAction(state.topLevelId, 0, "enable");
                }
            });
            return;
        }
        if (existing) {
            return;
        }
        const button = ownerDocumentOf(host).createElement("button");
        button.type = "button";
        button.id = `${state.prefix}enable`;
        button.className = "ferroui-enable-accessibility";
        button.tabIndex = -1;
        button.textContent = "Enable accessibility";
        const keepNativeActivation = (event: KeyboardEvent): void => {
            if (event.key === "Enter" || event.key === " ") {
                // Let the browser activate its button without forwarding the key to the view.
                event.stopPropagation();
            }
        };
        button.addEventListener("keydown", keepNativeActivation);
        button.addEventListener("keyup", keepNativeActivation);
        // Visually hidden and out of the Tab order (Tab stays the view's): a screen reader reaches it
        // with its reading cursor, which finds it first, and activates it.
        button.style.cssText =
            "position:absolute;left:0;top:0;width:1px;height:1px;margin:-1px;padding:0;border:0;" +
            "overflow:hidden;clip:rect(0 0 0 0);clip-path:inset(50%);white-space:nowrap";
        host.prepend(button);
    }

    // Removes every element and the focus reference: the mirror is turned off.
    public static clear(host: HTMLElement): void {
        const state = (host as HostWithState)[STATE];
        if (!state) {
            return;
        }
        FerroAccessibility.cancelScheduledFrame(state);
        state.elements.clear();
        state.roles.clear();
        state.bounds.clear();
        state.enabled = false;
        for (const child of Array.from(host.children)) {
            if (!child.classList.contains("ferroui-enable-accessibility")) {
                child.remove();
            }
        }
        state.focused = 0;
        FerroAccessibility.syncFocus(state);
        state.container.removeAttribute("role");
    }

    private static syncFocus(state: AccessibilityState): void {
        const peer = state.elements.get(state.focused);
        FerroAccessibility.setAttribute(state.container, "aria-activedescendant", peer?.id ?? "");

        // Text entry focuses one of the persistent DOM inputs. Give either one the text peer's
        // name and a link to its mirror, whose value can include more than the current IME context.
        const role = peer ? (state.roles.get(state.focused) ?? peer.getAttribute("role")) : undefined;
        const textPeer = role === "textbox" || role === "combobox" || role === "spinbutton" ? peer : undefined;
        const placeholder = textPeer?.getAttribute("aria-placeholder") ?? "";
        const name = textPeer?.getAttribute("aria-label") ?? placeholder;
        const description = textPeer?.getAttribute("aria-description") ?? "";
        const readOnly = textPeer?.getAttribute("aria-readonly") ?? "";
        for (const input of state.inputProxies) {
            FerroAccessibility.setAttribute(input, "aria-label", name);
            FerroAccessibility.setAttribute(input, "aria-description", description);
            FerroAccessibility.setAttribute(input, "aria-placeholder", placeholder);
            FerroAccessibility.setAttribute(input, "aria-readonly", readOnly);
            FerroAccessibility.setAttribute(input, "aria-controls", textPeer?.id ?? "");
        }
    }

    /** Returns true if removing this node invalidated the active `state.focused` element. */
    private static applyChange(
        state: AccessibilityState,
        change: NodeChange,
        pendingPlacements: Map<HTMLElement, PendingPlacement>,
        reparentedIds: ReadonlySet<number>
    ): boolean {
        if (change.d === 1) {
            const element = state.elements.get(change.i);
            if (element) {
                pendingPlacements.delete(element);
                element.remove();
                return FerroAccessibility.forget(state, element, pendingPlacements, reparentedIds);
            }
            return false;
        }

        let element = state.elements.get(change.i);
        const isNew = !element;
        if (!element) {
            const doc = ownerDocumentOf(state.host);
            element = doc.createElement("div");
            element.id = state.prefix + String(change.i);
            element.dataset.ferrouiId = String(change.i);
            if (state.usesSharedStyle) {
                element.className = A11Y_NODE_CLASS;
            } else {
                element.style.cssText = ELEMENT_STYLE;
            }
            // The text of the element: always its first node, before the elements of its children.
            element.appendChild(doc.createTextNode(change.t ?? ""));
            state.elements.set(change.i, element);
        }

        const targetElement = element;
        const setAttr = isNew
            ? (name: string, value: string): void => {
                if (value.length > 0) { targetElement.setAttribute(name, value); }
            }
            : (name: string, value: string): void => {
                FerroAccessibility.setAttribute(targetElement, name, value);
            };

        if (change.r !== undefined) {
            state.roles.set(change.i, change.r);
            setAttr("role", change.r);
            const pe = isHitTestableRole(change.r) ? "auto" : "none";
            if (!state.usesSharedStyle || pe === "auto" || element.style.pointerEvents !== "") {
                element.style.pointerEvents = pe;
            }
        }
        if (change.n !== undefined) {
            setAttr("aria-label", change.n);
        }
        if (change.h !== undefined) {
            setAttr("aria-description", change.h);
        }
        if (change.ph !== undefined) {
            setAttr("aria-placeholder", change.ph);
        }
        if (!isNew && change.t !== undefined) {
            const text = element.firstChild;
            if (text && text.nodeType === 3) {
                text.nodeValue = change.t;
            }
        }
        if (change.t !== undefined || change.r !== undefined) {
            const currentRole = state.roles.get(change.i) ?? "";
            if (VALUE_MIRROR_ROLES.has(currentRole)) {
                if (change.t !== undefined) {
                    setAttr("data-ferroui-value", change.t);
                } else {
                    const text = element.firstChild;
                    const textValue = text && text.nodeType === 3 ? (text.nodeValue ?? "") : "";
                    setAttr("data-ferroui-value", textValue);
                }
            } else if (change.r !== undefined && !element.getAttribute("aria-valuenow")) {
                FerroAccessibility.setAttribute(targetElement, "data-ferroui-value", "");
            }
        }
        if (change.b !== undefined) {
            const prev = state.bounds.get(change.i);
            const next = change.b;
            if (!prev || prev[0] !== next[0] || prev[1] !== next[1] || prev[2] !== next[2] || prev[3] !== next[3]) {
                state.bounds.set(change.i, next);
                const style = element.style;
                if (!prev || prev[0] !== next[0]) style.left = `${next[0]}px`;
                if (!prev || prev[1] !== next[1]) style.top = `${next[1]}px`;
                if (!prev || prev[2] !== next[2]) style.width = `${next[2]}px`;
                if (!prev || prev[3] !== next[3]) style.height = `${next[3]}px`;
            }
        }
        if (change.s !== undefined) {
            for (const [name, value] of Object.entries(change.s)) {
                setAttr(name, value);
                if (name === "aria-valuenow") {
                    setAttr("data-ferroui-value", value);
                }
            }
        }
        if (change.ct !== undefined) {
            setAttr("data-ferroui-type", change.ct);
        }
        if (change.ci !== undefined) {
            setAttr("data-ferroui-name", change.ci);
            setAttr("data-testid", change.ci);
        }
        // Record placement to reconcile once per parent after all nodes in the batch are populated.
        if (change.p !== undefined && change.x !== undefined) {
            // The enable button, while shown, is the first element of the host.
            const offset = change.p === 0 && state.host.firstElementChild?.classList.contains("ferroui-enable-accessibility") === true ? 1 : 0;
            pendingPlacements.set(element, {
                element,
                parentId: change.p,
                index: change.x,
                offset
            });
        }
        return false;
    }

    private static forget(
        state: AccessibilityState,
        element: HTMLElement,
        pendingPlacements?: Map<HTMLElement, PendingPlacement>,
        reparentedIds?: ReadonlySet<number>
    ): boolean {
        pendingPlacements?.delete(element);
        const id = Number(element.dataset.ferrouiId);
        let clearedFocus = false;
        if (id > 0 && id === state.focused) {
            state.focused = 0;
            clearedFocus = true;
        }
        state.elements.delete(id);
        state.roles.delete(id);
        state.bounds.delete(id);
        for (const child of Array.from(element.children)) {
            const childEl = child as HTMLElement;
            const childId = Number(childEl.dataset.ferrouiId);
            if (reparentedIds !== undefined && childId > 0 && reparentedIds.has(childId)) {
                // Surviving child reparented in the same frame: detach without wiping state/descendants.
                childEl.remove();
                continue;
            }
            if (FerroAccessibility.forget(state, childEl, pendingPlacements, reparentedIds)) {
                clearedFocus = true;
            }
        }
        return clearedFocus;
    }

    private static setAttribute(element: HTMLElement, name: string, value: string): void {
        if (element.getAttribute(name) === (value || null)) {
            return;
        }
        if (value === "") {
            element.removeAttribute(name);
        } else {
            element.setAttribute(name, value);
        }
    }
}
