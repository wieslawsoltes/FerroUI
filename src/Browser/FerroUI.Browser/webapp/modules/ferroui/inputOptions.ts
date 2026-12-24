// InputScope attributes advise the IME on the same persistent textarea, keeping
// its UTF-16 selection and native composition intact.
export function applyTextInputOptions(
    input: HTMLElement,
    inputMode: string,
    enterKeyHint: string,
    capitalization: string,
    suggestions: boolean,
    sensitive: boolean,
    language: string
): void {
    const set = (name: string, value: string | null): void => {
        if (input.getAttribute(name) === value) return;
        if (value === null) input.removeAttribute(name);
        else input.setAttribute(name, value);
    };
    set("inputmode", inputMode);
    set("enterkeyhint", enterKeyHint);
    set("autocapitalize", capitalization);
    set("spellcheck", suggestions && !sensitive ? "true" : "false");
    set("autocorrect", suggestions && !sensitive ? "on" : "off");
    set("writingsuggestions", suggestions && !sensitive ? "true" : "false");
    // This element proxies framework content; browser form autofill is not a
    // document edit and must not inject saved credentials into the hidden input.
    set("autocomplete", "off");
    set("lang", language || null);
}

// Not in the original, whose input element gets no hints. The keyboard hints of a client without
// the exact-edit connection (TextBox), on the single-line input element: the keyboard
// (`inputmode`), the label of its Enter key, capitalization and language. Never suggestions or
// correction, which that element cannot apply as checked edits, and nothing that the mask of a
// password input owns (`applyMaskedInput`): `autocapitalize` is left to it while the input is masked.
export function applyInputElementOptions(
    input: HTMLElement & { type?: string },
    inputMode: string,
    enterKeyHint: string,
    capitalization: string,
    language: string
): void {
    const set = (name: string, value: string | null): void => {
        if (input.getAttribute(name) === value) return;
        if (value === null) input.removeAttribute(name);
        else input.setAttribute(name, value);
    };
    set("inputmode", inputMode);
    set("enterkeyhint", enterKeyHint);
    if (input.type !== "password") set("autocapitalize", capitalization);
    set("lang", language || null);
}

// The hidden input of a masked field is a password input, which browsers keep out of spelling,
// suggestion and autofill services. Changing the type keeps the element, its focus and its value.
export function applyMaskedInput(input: HTMLInputElement, masked: boolean): void {
    const set = (name: string, value: string | null): void => {
        if (input.getAttribute(name) === value) return;
        if (value === null) input.removeAttribute(name);
        else input.setAttribute(name, value);
    };
    set("spellcheck", "false");
    set("autocorrect", masked ? "off" : null);
    set("autocapitalize", masked ? "off" : "none");
    // Not in the original: while the element stands for a field of an autofill form (autofill.ts),
    // the field's token stays.
    set("autocomplete", input.getAttribute("data-ferroui-autofill") ?? (masked ? "new-password" : null));
    input.type = masked ? "password" : "text";
}

// The input handler forwards `insertText` and then mirrors the mask again. Any other insertion
// (a paste, a drop, a replacement) is not forwarded, so in a masked field it would stay in the
// element as real text.
export function isUnforwardedMaskedInsertion(elementType: string, inputType: string): boolean {
    return elementType === "password" &&
        inputType.startsWith("insert") &&
        inputType !== "insertText" &&
        !inputType.includes("Composition");
}

type MaskedInput = Pick<HTMLInputElement, "type" | "value" | "setSelectionRange">;
const maskedTexts = new WeakMap<MaskedInput, { value: string; start: number; end: number }>();

// The last mask the framework wrote into a password input; it never holds real text.
export function rememberMaskedText(input: MaskedInput, value: string, start: number, end: number): void {
    if (input.type === "password") maskedTexts.set(input, { value, start, end });
    else maskedTexts.delete(input);
}

// Composed text can stay in the element when its commit changes nothing in the framework, or
// arrives after the end of the composition. The element goes back to the mask.
export function restoreMaskedText(input: MaskedInput): void {
    if (input.type !== "password") return;
    const masked = maskedTexts.get(input);
    const value = masked?.value ?? "";
    if (input.value === value) return;
    input.value = value;
    input.setSelectionRange(masked?.start ?? 0, masked?.end ?? 0);
}
