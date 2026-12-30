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
    readonly inputProxies: readonly HTMLElement[];
    frame = 0;
    frameWindow: (Window & typeof globalThis) | null = null;
    focused = 0;
    pointerDownInMirror = false;
    autoEnabled = false;
    onClick?: (event: MouseEvent) => void;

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

/**
 * Returns true when the page explicitly opted into eager accessibility mirror
 * activation for browser automation tools (Playwright, Puppeteer, Cypress,
 * Selenium, WebdriverIO) via `?ferroui-a11y=1` / `?ferroui-a11y=true` or
 * `globalThis.__ferrouiEnableAccessibility === true`.
 *
 * Pages without an explicit opt-in keep on-demand mode untouched so only the
 * `.ferroui-enable-accessibility` button is present until activated.
 */
export function shouldAutoEnableAccessibility(win: Window & typeof globalThis): boolean {
    try {
        if ((win as { __ferrouiEnableAccessibility?: unknown }).__ferrouiEnableAccessibility === true ||
            (globalThis as { __ferrouiEnableAccessibility?: unknown }).__ferrouiEnableAccessibility === true) {
            return true;
        }
        const search = win.location?.search;
        if (typeof search === "string" && search.length > 1) {
            const params = new URLSearchParams(search);
            const flag = params.get("ferroui-a11y")?.toLowerCase();
            if (flag === "1" || flag === "true") {
                return true;
            }
        }
    } catch {
        // Ignore restricted or cross-origin location access.
    }
    return false;
}

// Roles that represent interactive or leaf controls hit-tested by `document.elementFromPoint` and
// browser automation (#2219). Structural containers and unnamed text nodes keep
// `pointer-events: none` so wrappers never occlude interactive controls or blank canvas, and so
// inner text inside a button never steals hit-testing from the button itself.
export const HIT_TESTABLE_ROLES: ReadonlySet<string> = new Set([
    "button",
    "checkbox",
    "columnheader",
    "combobox",
    "img",
    "link",
    "menuitem",
    "menuitemcheckbox",
    "option",
    "progressbar",
    "radio",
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

    // Makes `host` the accessibility host of the view in `container`, whose top-level is
    // `topLevelId`: assistive-technology activations go to the framework while real pointer events
    // bubble to `container` (`input.ts`) without double-activating controls (#2219).
    public static attach(host: HTMLElement, container: HTMLElement, topLevelId: number): void {
        const previous = (host as HostWithState)[STATE];
        if (previous?.onClick) {
            try {
                host.removeEventListener("click", previous.onClick);
            } catch {
                // Ignore closed popup dead-object errors.
            }
        }
        if (previous) {
            FerroAccessibility.attached.delete(previous.topLevelId);
        }
        const prefix = `ferroui-a11y-${container.getAttribute("data-containerId") ?? topLevelId}-`;
        const state = new AccessibilityState(host, container, topLevelId, prefix);
        host.addEventListener("pointerdown", (event) => {
            const target = event.target;
            if (isHtmlElementLike(target) && !target.classList.contains("ferroui-enable-accessibility")) {
                state.pointerDownInMirror = true;
            }
        }, true);
        const clearPointerDown = (): void => {
            if (state.pointerDownInMirror) {
                setTimeout(() => { state.pointerDownInMirror = false; }, 0);
            }
        };
        container.addEventListener("pointerup", clearPointerDown, true);
        container.addEventListener("pointercancel", clearPointerDown, true);
        const onClick = (event: MouseEvent) => {
            const target = event.target;
            if (!isHtmlElementLike(target)) {
                return;
            }
            if (target.classList.contains("ferroui-enable-accessibility")) {
                event.preventDefault();
                event.stopPropagation();
                FerroExports.AccessibilityHelper?.OnAction(state.topLevelId, 0, "enable");
                state.container.focus({ preventScroll: true });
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
            const id = Number(target.dataset.ferrouiId);
            if (id > 0) {
                event.preventDefault();
                event.stopPropagation();
                FerroExports.AccessibilityHelper?.OnAction(state.topLevelId, id, "click");
            }
        };
        state.onClick = onClick;
        (host as HostWithState)[STATE] = state;
        FerroAccessibility.attached.set(topLevelId, state);
        host.addEventListener("click", onClick);

        const win = ownerWindowOf(host) as Window & {
            ferroui?: { enableAccessibility?: () => number };
        };
        const api = win.ferroui ?? (win.ferroui = {});
        if (typeof api.enableAccessibility !== "function") {
            api.enableAccessibility = () => FerroAccessibility.enableAll();
        }
    }

    // Asks for one call of the framework at the next animation frame, when it has changes to send.
    public static requestUpdate(host: HTMLElement): void {
        const state = (host as HostWithState)[STATE];
        if (!state || state.frame !== 0) {
            return;
        }
        const win = ownerWindowOf(host);
        const raf = typeof win.requestAnimationFrame === "function"
            ? win.requestAnimationFrame.bind(win)
            : requestAnimationFrame;
        state.frameWindow = win;
        state.frame = raf(() => {
            state.frame = 0;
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
        });
    }

    // Applies a batch of changes (JSON, see `Batch`).
    public static apply(host: HTMLElement, json: string): void {
        const state = (host as HostWithState)[STATE];
        if (!state) {
            return;
        }
        const batch = JSON.parse(json) as Batch;
        // The container handles its own keys and reports its active descendant when it has focus.
        if (state.container.getAttribute("role") !== "application") {
            state.container.setAttribute("role", "application");
        }
        let focusDirty = batch.f !== undefined;
        const focusedId = batch.f ?? state.focused;
        for (const change of batch.c) {
            if (!focusDirty && change.i === focusedId &&
                (change.d === 1 || change.r !== undefined || change.n !== undefined ||
                    change.h !== undefined || change.ph !== undefined || change.s !== undefined)) {
                focusDirty = true;
            }
            FerroAccessibility.applyChange(state, change);
        }
        if (batch.f !== undefined) {
            state.focused = batch.f;
        }
        if (focusDirty) {
            FerroAccessibility.syncFocus(state);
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
        if (!state.autoEnabled && shouldAutoEnableAccessibility(ownerWindowOf(host))) {
            state.autoEnabled = true;
            const schedule = typeof queueMicrotask === "function"
                ? queueMicrotask
                : (cb: () => void) => {
                    void Promise.resolve().then(cb);
                };
            schedule(() => {
                const hasEnableButton =
                    host.querySelector(":scope > .ferroui-enable-accessibility") !== null ||
                    host.firstElementChild?.classList.contains("ferroui-enable-accessibility") === true;
                if ((host as HostWithState)[STATE] === state && hasEnableButton) {
                    FerroExports.AccessibilityHelper?.OnAction(state.topLevelId, 0, "enable");
                }
            });
        }
    }

    // Removes every element and the focus reference: the mirror is turned off.
    public static clear(host: HTMLElement): void {
        const state = (host as HostWithState)[STATE];
        if (!state) {
            return;
        }
        if (state.frame !== 0) {
            const win = state.frameWindow ?? ownerWindowOf(host);
            if (typeof win.cancelAnimationFrame === "function") {
                win.cancelAnimationFrame(state.frame);
            } else {
                cancelAnimationFrame(state.frame);
            }
            state.frame = 0;
            state.frameWindow = null;
        }
        state.elements.clear();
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
        const role = peer?.getAttribute("role");
        const textPeer = role === "textbox" || role === "combobox" ? peer : undefined;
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

    private static applyChange(state: AccessibilityState, change: NodeChange): void {
        if (change.d === 1) {
            const element = state.elements.get(change.i);
            if (element) {
                element.remove();
                FerroAccessibility.forget(state, element);
            }
            return;
        }

        let element = state.elements.get(change.i);
        const isNew = !element;
        if (!element) {
            const doc = ownerDocumentOf(state.host);
            element = doc.createElement("div");
            element.id = state.prefix + String(change.i);
            element.dataset.ferrouiId = String(change.i);
            element.style.cssText = ELEMENT_STYLE;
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
            setAttr("role", change.r);
            element.style.pointerEvents = isHitTestableRole(change.r) ? "auto" : "none";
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
        const currentRole = element.getAttribute("role") ?? "";
        if (VALUE_MIRROR_ROLES.has(currentRole)) {
            if (change.t !== undefined) {
                setAttr("data-ferroui-value", change.t);
            } else if (change.r !== undefined) {
                const text = element.firstChild;
                const textValue = text && text.nodeType === 3 ? (text.nodeValue ?? "") : "";
                setAttr("data-ferroui-value", textValue);
            }
        } else if (change.r !== undefined && !element.getAttribute("aria-valuenow")) {
            FerroAccessibility.setAttribute(targetElement, "data-ferroui-value", "");
        }
        if (change.b !== undefined) {
            const style = element.style;
            style.left = `${change.b[0]}px`;
            style.top = `${change.b[1]}px`;
            style.width = `${change.b[2]}px`;
            style.height = `${change.b[3]}px`;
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
        // Attach to the live DOM after attributes and layout styles are populated so new elements
        // avoid repeated live-DOM attribute mutations.
        if (change.p !== undefined && change.x !== undefined) {
            const parent = change.p === 0 ? state.host : state.elements.get(change.p);
            if (parent) {
                // The enable button, while shown, is the first element of the host.
                const offset = change.p === 0 && state.host.firstElementChild?.classList.contains("ferroui-enable-accessibility") === true ? 1 : 0;
                const before = parent.children[change.x + offset] ?? null;
                if (element.parentElement !== parent || before !== element) {
                    parent.insertBefore(element, before);
                }
            }
        }
    }

    private static forget(state: AccessibilityState, element: HTMLElement): void {
        state.elements.delete(Number(element.dataset.ferrouiId));
        for (const child of Array.from(element.children)) {
            FerroAccessibility.forget(state, child as HTMLElement);
        }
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
