import { FerroExports } from "./ferroExports";

// Not in the original. The autofill of a view (#1820, docs/porting/native-os-integration.md,
// section 3.1): the forms that mirror the autofill sessions of the framework
// (browser_autofill.rs). A browser fills and saves only real inputs of a form:
//
// - a form per session, an element of no size in the view element, `novalidate`, whose submit
//   event is always cancelled, so nothing navigates and no value leaves the page;
// - the fields of the form are inputs of the element bridge (elementBridge.ts), in the form
//   through their `form` attribute;
// - the focused field is the hidden input element of the view: `attachInput` puts it into the form
//   with the field's `autocomplete` token, so the browser shows its suggestions for it, and a value
//   the browser fills into it goes to the framework instead of the input handler;
// - `submit` is the commit of a session, the moment the browser offers to save; a submit the
//   browser starts itself (an implicit submission) is reported;
// - while a conditional passkey request waits (passkeys.ts), the token of a sign-in field ends in
//   `webauthn` ("username webauthn"), so the browser lists passkeys in its suggestions.

const INPUT_ELEMENT_CLASS = "ferroui-input-element";
// The token the hidden input stands for; `applyMaskedInput` (inputOptions.ts) keeps it.
export const AUTOFILL_ATTRIBUTE = "data-ferroui-autofill";

interface ViewState {
    readonly topLevelId: number;
    readonly forms: Map<number, HTMLFormElement>;
    submitting: boolean;
}

const STATE = Symbol("ferroui-autofill");
type ContainerWithState = HTMLElement & { [STATE]?: ViewState };

function inputElementOf(container: HTMLElement): HTMLInputElement | null {
    return container.querySelector<HTMLInputElement>(`:scope > .${INPUT_ELEMENT_CLASS}`);
}

function matchesAutofill(element: Element): boolean {
    for (const selector of [":autofill", ":-webkit-autofill"]) {
        try {
            if (element.matches(selector)) return true;
        } catch {
            // A browser without the pseudo-class.
        }
    }
    return false;
}

// A value the browser filled in: autofill sends a plain `input` event, typing an InputEvent. A
// replacement of the whole text is a fill when the element shows it is autofilled.
export function isAutofillInput(event: Event, element: Element): boolean {
    const isInputEvent = typeof InputEvent !== "undefined" && event instanceof InputEvent;
    if (!isInputEvent) return true;
    return (event as InputEvent).inputType === "insertReplacementText" && matchesAutofill(element);
}

// The `name` of an input of a token: its field name, without a trailing `webauthn`.
export function fieldName(token: string): string {
    return token.trim().split(/\s+/)[0];
}

function stateOf(container: HTMLElement): ViewState | undefined {
    return (container as ContainerWithState)[STATE];
}

export class FormAutofill {
    public static createForm(container: HTMLElement, topLevelId: number, form: number): string {
        let state = stateOf(container);
        if (!state) {
            state = { topLevelId, forms: new Map(), submitting: false };
            (container as ContainerWithState)[STATE] = state;
            const listenerState = state;
            // Before the input handler of the view (input.ts), which listens on the view element
            // as the event bubbles: a fill of the hidden input element is not typed text.
            container.addEventListener("input", (args: Event) => {
                const target = args.target;
                if (!(target instanceof HTMLInputElement) || !target.classList.contains(INPUT_ELEMENT_CLASS)) return;
                if (target.getAttribute(AUTOFILL_ATTRIBUTE) === null || !isAutofillInput(args, target)) return;
                args.stopImmediatePropagation();
                FerroExports.AutofillHelper?.OnFill(listenerState.topLevelId, target.value);
            }, true);
        }
        const existing = state.forms.get(form);
        if (existing) return existing.id;

        const containerId = container.getAttribute("data-containerId") ?? String(topLevelId);
        const element = document.createElement("form");
        element.id = `ferroui-autofill-${containerId}-${form}`;
        element.noValidate = true;
        element.setAttribute("autocomplete", "on");
        // No size, like the hosts of dom.ts: its inputs lie in the layer of the element bridge.
        element.style.cssText = "position:absolute;left:0;top:0;width:0;height:0;margin:0;padding:0;overflow:hidden;";
        const viewState = state;
        element.addEventListener("submit", (args: Event) => {
            args.preventDefault();
            if (!viewState.submitting) FerroExports.AutofillHelper?.OnSubmit(viewState.topLevelId, form);
        });
        state.forms.set(form, element);
        container.appendChild(element);
        return element.id;
    }

    public static removeForm(container: HTMLElement, form: number): void {
        const state = stateOf(container);
        const element = state?.forms.get(form);
        if (!state || !element) return;
        state.forms.delete(form);
        element.remove();
    }

    public static attachInput(container: HTMLElement, formId: string | null | undefined, token: string | null | undefined): void {
        const input = inputElementOf(container);
        if (!input) return;
        if (formId && token) {
            input.setAttribute(AUTOFILL_ATTRIBUTE, token);
            input.setAttribute("autocomplete", token);
            input.setAttribute("name", fieldName(token));
            input.setAttribute("form", formId);
            return;
        }
        input.removeAttribute(AUTOFILL_ATTRIBUTE);
        input.removeAttribute("name");
        input.removeAttribute("form");
        // What the mask of the element (applyMaskedInput) has without a field.
        if (input.type === "password") input.setAttribute("autocomplete", "new-password");
        else input.removeAttribute("autocomplete");
    }

    public static submit(container: HTMLElement, form: number): void {
        const state = stateOf(container);
        const element = state?.forms.get(form);
        if (!state || !element) return;
        state.submitting = true;
        try {
            if (typeof element.requestSubmit === "function") {
                element.requestSubmit();
            } else {
                element.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
            }
        } finally {
            state.submitting = false;
        }
    }
}
