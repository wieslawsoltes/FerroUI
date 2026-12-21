import { FerroExports } from "./ferroExports";
import { viewBoxOf } from "./pointerPosition";
import {
    devicePixelRatioOf,
    errorNameOf,
    isInputElementLike,
    isSelectElementLike,
    ownerDocumentOf,
    ownerWindowOf
} from "./realm";

// Not in the original. The element bridge of a view (#1870, docs/porting/native-os-integration.md,
// section 3.11): real elements of the page placed over controls for the native features that need
// one, the pickers of the input elements, a select, autofill, the file chooser. The framework owns the
// logic (browser_element_bridge.rs); this module is the layer and its elements:
//
// - the layer is an element of no size over the canvas, created with the first element a feature
//   asks for, the last child of the view element, so its elements lie above the canvas, the
//   accessibility host and the native controls;
// - its elements are transparent and inert (`pointer-events: none`, hidden from assistive
//   technologies) until the framework arms a request; an armed element takes the presses over its
//   control, and the browser then runs the element's own action with the activation of that press;
// - a request runs synchronously (`run`) while the framework dispatches the pointer or key event that
//   asked for it, so the transient user activation of that event is still valid;
// - the events of an element (`input`, `change`, `cancel`, the focus leaving it, a press of an armed
//   element) go back to the framework with the request they belong to;
// - the input events of the elements stop at the layer, so the view never takes them for its own.

const LAYER_CLASS = "ferroui-element-bridge";

// The codes of browser_element_bridge.rs.
const ACTION_SHOW_PICKER = 0;
const ACTION_CLICK = 1;
const ACTION_FOCUS = 2;
// 3 arms the element and 4 only observes it (autofill.ts): neither runs anything here.

const RUN_RAN = 0;
const RUN_NO_ACTIVATION = 1;
const RUN_NOT_SUPPORTED = 2;
const RUN_FAILED = 3;

const EVENT_INPUT = 0;
const EVENT_CHANGE = 1;
const EVENT_CANCEL = 2;
const EVENT_BLUR = 3;
const EVENT_PRESSED = 4;

// Transparent and out of the way. 16 pixels: a phone zooms the page into a focused input whose text
// is smaller (the hidden input element of dom.ts has the same size for the same reason).
const ELEMENT_STYLE =
    "position:absolute;box-sizing:border-box;margin:0;padding:0;border:0;outline:none;" +
    "background:transparent;color:transparent;caret-color:transparent;opacity:0;font-size:16px;" +
    "pointer-events:none;display:none;left:0;top:0;width:0;height:0;";

// The input events that stop at the layer: their target is an element of the bridge, and the view
// element, which listens for them, must not take them for its own.
const STOPPED_EVENTS = [
    "keydown", "keyup", "keypress", "beforeinput", "input", "compositionstart", "compositionupdate",
    "compositionend", "paste", "copy", "cut", "contextmenu"
];

type BridgeElement = HTMLInputElement | HTMLSelectElement | HTMLButtonElement;

interface ElementState {
    readonly id: number;
    request: number;
    action: number;
    active: boolean;
}

class LayerState {
    readonly elements = new Map<number, BridgeElement>();
    readonly states = new WeakMap<Element, ElementState>();

    constructor(readonly layer: HTMLElement, readonly container: HTMLElement, readonly topLevelId: number) {}
}

const STATE = Symbol("ferroui-element-bridge");
type LayerWithState = HTMLElement & { [STATE]?: LayerState };

interface UserActivation { readonly isActive: boolean }

function stateOf(layer: HTMLElement): LayerState | undefined {
    return (layer as LayerWithState)[STATE];
}

function report(state: LayerState, element: BridgeElement, kind: number, value?: string): void {
    const elementState = state.states.get(element);
    if (!elementState || elementState.request === 0) return;
    FerroExports.ElementBridgeHelper?.OnEvent(state.topLevelId, elementState.id, elementState.request, kind, value ?? null);
}

function valueOf(element: BridgeElement): string {
    return "value" in element ? element.value : "";
}

function hasShowPicker(element: BridgeElement): element is BridgeElement & { showPicker: () => void } {
    return typeof (element as { showPicker?: unknown }).showPicker === "function";
}

export class ElementBridge {
    public static createLayer(container: HTMLElement, topLevelId: number): HTMLElement {
        const layer = ownerDocumentOf(container).createElement("div");
        layer.classList.add(LAYER_CLASS);
        // No size of its own, like the native and accessibility hosts of dom.ts: its elements are
        // positioned from its corner and overflow it, and the rest of the view is the canvas.
        layer.style.cssText = "position:absolute;left:0;top:0;width:0;height:0;overflow:visible;";
        const state = new LayerState(layer, container, topLevelId);
        (layer as LayerWithState)[STATE] = state;
        const stop = (args: Event) => {
            if (args.target !== layer) args.stopPropagation();
        };
        for (const type of STOPPED_EVENTS) {
            layer.addEventListener(type, stop);
        }
        container.appendChild(layer);
        return layer;
    }

    public static removeLayer(layer: HTMLElement): void {
        const state = stateOf(layer);
        if (state) {
            for (const element of state.elements.values()) {
                if (element.ownerDocument.activeElement === element) {
                    state.container.focus({ preventScroll: true });
                }
            }
            state.elements.clear();
        }
        layer.remove();
    }

    public static createElement(layer: HTMLElement, id: number, tag: string): void {
        const state = stateOf(layer);
        if (!state || state.elements.has(id)) return;
        const element = ownerDocumentOf(layer).createElement(tag) as BridgeElement;
        element.style.cssText = ELEMENT_STYLE;
        element.tabIndex = -1;
        element.setAttribute("aria-hidden", "true");
        element.setAttribute("data-ferroui-element", String(id));
        const elementState: ElementState = { id, request: 0, action: -1, active: false };
        state.states.set(element, elementState);
        element.addEventListener("input", () => report(state, element, EVENT_INPUT, valueOf(element)));
        element.addEventListener("change", () => report(state, element, EVENT_CHANGE, valueOf(element)));
        element.addEventListener("cancel", () => report(state, element, EVENT_CANCEL));
        element.addEventListener("blur", () => report(state, element, EVENT_BLUR));
        element.addEventListener("pointerdown", () => {
            if (elementState.active) report(state, element, EVENT_PRESSED);
        });
        // Desktop browsers open the picker of a date or time input only from its button, and a select
        // or a color input only from a click: an armed picker opens with the click of the press, which
        // has the activation. A browser that opens the picker itself ignores the second request.
        element.addEventListener("click", () => {
            if (elementState.active && elementState.action === ACTION_SHOW_PICKER && hasShowPicker(element)) {
                try {
                    element.showPicker();
                } catch {
                    // The browser's own action of the press stays.
                }
            }
        });
        state.elements.set(id, element);
        layer.appendChild(element);
    }

    public static setAttribute(layer: HTMLElement, id: number, name: string, value: string | null | undefined): void {
        const element = stateOf(layer)?.elements.get(id);
        if (!element) return;
        if (value === null || value === undefined) {
            element.removeAttribute(name);
        } else if (element.getAttribute(name) !== value) {
            element.setAttribute(name, value);
        }
    }

    public static setValue(layer: HTMLElement, id: number, value: string): void {
        const element = stateOf(layer)?.elements.get(id);
        if (element && "value" in element && element.value !== value) {
            // A file input takes no value but the empty one.
            try {
                element.value = value;
            } catch {
                // Left as it is.
            }
        }
    }

    public static clearOptions(layer: HTMLElement, id: number): void {
        const element = stateOf(layer)?.elements.get(id);
        if (isSelectElementLike(element)) element.replaceChildren();
    }

    public static addOption(layer: HTMLElement, id: number, value: string, label: string): void {
        const element = stateOf(layer)?.elements.get(id);
        if (isSelectElementLike(element)) {
            const option = ownerDocumentOf(element).createElement("option");
            option.value = value;
            option.text = label;
            element.add(option);
        }
    }

    // The box of the canvas against the layer: the offset of the canvas's border-box corner from the
    // layer's corner in client pixels, then the scale, the inset and the units of `ViewBox`
    // (pointerPosition.ts), and the device pixel ratio. browser_element_bridge.rs places the elements.
    public static measure(layer: HTMLElement): number[] {
        const state = stateOf(layer);
        if (!state) return [];
        const box = viewBoxOf(state.container);
        const corner = layer.getBoundingClientRect();
        const ratio = devicePixelRatioOf(layer);
        return [
            box.left - corner.left, box.top - corner.top, box.scaleX, box.scaleY, box.insetLeft, box.insetTop,
            box.unitsX, box.unitsY, ratio
        ];
    }

    public static setBounds(layer: HTMLElement, id: number, left: number, top: number, width: number, height: number): void {
        const element = stateOf(layer)?.elements.get(id);
        if (!element) return;
        if (!(width >= 0 && height >= 0)) {
            element.style.display = "none";
            return;
        }
        element.style.left = `${left}px`;
        element.style.top = `${top}px`;
        element.style.width = `${width}px`;
        element.style.height = `${height}px`;
        element.style.display = "block";
    }

    public static setActive(layer: HTMLElement, id: number, active: boolean): void {
        const state = stateOf(layer);
        const element = state?.elements.get(id);
        const elementState = element ? state?.states.get(element) : undefined;
        if (!element || !elementState) return;
        elementState.active = active;
        element.style.pointerEvents = active ? "auto" : "none";
        if (active) element.removeAttribute("aria-hidden");
        else element.setAttribute("aria-hidden", "true");
    }

    public static setRequest(layer: HTMLElement, id: number, request: number, action: number): void {
        const state = stateOf(layer);
        const element = state?.elements.get(id);
        const elementState = element ? state?.states.get(element) : undefined;
        if (!elementState) return;
        elementState.request = request;
        elementState.action = action;
    }

    // Called while the framework dispatches the event that asked for the action.
    public static run(layer: HTMLElement, id: number, action: number): number {
        const element = stateOf(layer)?.elements.get(id);
        if (!element) return RUN_FAILED;
        if (action === ACTION_FOCUS) {
            element.focus({ preventScroll: true });
            return element.ownerDocument.activeElement === element ? RUN_RAN : RUN_FAILED;
        }
        if (action !== ACTION_SHOW_PICKER && action !== ACTION_CLICK) return RUN_NOT_SUPPORTED;
        if (ElementBridge.userActivation(layer) === 0) return RUN_NO_ACTIVATION;
        if (action === ACTION_CLICK) {
            element.click();
            return RUN_RAN;
        }
        if (!hasShowPicker(element)) return RUN_NOT_SUPPORTED;
        try {
            element.showPicker();
            return RUN_RAN;
        } catch (error) {
            const name = errorNameOf(error);
            if (name === "NotAllowedError") return RUN_NO_ACTIVATION;
            // A picker the browser does not have for the element, or one it refuses in a
            // cross-origin frame: the element's own action of a press may still have it.
            if (name === "NotSupportedError" || name === "SecurityError") return RUN_NOT_SUPPORTED;
            return RUN_FAILED;
        }
    }

    public static releaseFocus(layer: HTMLElement, id: number): void {
        const state = stateOf(layer);
        const element = state?.elements.get(id);
        if (state && element && element.ownerDocument.activeElement === element) {
            state.container.focus({ preventScroll: true });
        }
    }

    public static userActivation(target?: Node | null): number {
        const win = ownerWindowOf(target);
        const winNav = win.navigator as (Navigator & { userActivation?: UserActivation }) | undefined;
        const primaryNav = globalThis.navigator as (Navigator & { userActivation?: UserActivation }) | undefined;
        const activation = winNav?.userActivation ?? primaryNav?.userActivation;
        if (!activation) return -1;
        if (activation.isActive) return 1;
        if (primaryNav?.userActivation && primaryNav.userActivation !== activation && primaryNav.userActivation.isActive) {
            return 1;
        }
        return 0;
    }

    public static reset(layer: HTMLElement, id: number): void {
        const state = stateOf(layer);
        const element = state?.elements.get(id);
        const elementState = element ? state?.states.get(element) : undefined;
        if (!state || !element || !elementState) return;
        if (element.ownerDocument.activeElement === element) {
            state.container.focus({ preventScroll: true });
        }
        elementState.request = 0;
        elementState.action = -1;
        elementState.active = false;
        // Everything a feature set goes: attributes, value, options.
        for (const name of element.getAttributeNames()) {
            if (name !== "style" && name !== "tabindex" && name !== "data-ferroui-element") {
                element.removeAttribute(name);
            }
        }
        element.setAttribute("aria-hidden", "true");
        if (isSelectElementLike(element)) element.replaceChildren();
        if (isInputElementLike(element)) element.value = "";
        element.style.cssText = ELEMENT_STYLE;
    }
}
