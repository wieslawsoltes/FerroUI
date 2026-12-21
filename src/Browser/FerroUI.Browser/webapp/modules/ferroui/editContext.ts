import { FerroExports } from "./ferroExports";
import { viewBoxOf } from "./pointerPosition";
import type { ViewBox } from "./pointerPosition";
import { ownerWindowOf } from "./realm";

// Not in the original. The EditContext of a view (#1871, browser_text_input_method.rs): in a
// browser with `EditContext` (Chrome and Edge 121 and later) the text of a client goes through a
// context attached to the view element instead of the hidden input element, so the input method
// of the system and the virtual keyboard know the caret and the composed characters
// (`updateSelectionBounds`, `updateCharacterBounds`). The context mirrors the text of the client
// as the input element does (line breaks as spaces, UTF-16 offsets), and its events go back
// through the exports of the input element:
//
// - a composition (`compositionstart`, the `textupdate`s inside it, `compositionend`) is the
//   preedit and the commit of the client;
// - outside a composition a `textupdate` at the selection is inserted text, an empty one next to
//   the caret a deletion, and anything else a replacement of a range (an autocorrection);
// - after each, the context goes back to the text the framework published.
//
// A password keeps its password input and a client of the exact-edit connection its textarea.

export interface Projection {
    readonly value: string;
    readonly start: number;
    readonly end: number;
}

export interface TextUpdate {
    readonly updateRangeStart: number;
    readonly updateRangeEnd: number;
    readonly text: string;
}

export type TextUpdateKind =
    | { kind: "insert"; text: string }
    | { kind: "delete"; backward: boolean }
    | { kind: "replace" };

// What a `textupdate` outside a composition does to the projection of the client.
export function classifyTextUpdate(projection: Projection, update: TextUpdate): TextUpdateKind {
    const start = Math.min(projection.start, projection.end);
    const end = Math.max(projection.start, projection.end);
    const { updateRangeStart: from, updateRangeEnd: to, text } = update;
    if (text !== "" && from === start && to === end) return { kind: "insert", text };
    if (text === "" && from < to) {
        if (start !== end && from === start && to === end) return { kind: "delete", backward: true };
        if (start === end && to === start) return { kind: "delete", backward: true };
        if (start === end && from === start) return { kind: "delete", backward: false };
    }
    return { kind: "replace" };
}

// The range of a composition, as the start and the length of the text after it (the text after
// a composition does not move while it is composed). It starts at the selection and grows with
// every update that reaches outside it.
export interface CompositionRange {
    start: number;
    tail: number;
}

export function compositionRangeAt(value: string, selectionStart: number, selectionEnd: number): CompositionRange {
    const start = Math.min(selectionStart, selectionEnd);
    const end = Math.max(selectionStart, selectionEnd);
    return { start, tail: value.length - end };
}

// The range after `update`, which the context has applied: `length` is the length of its text now.
export function widenComposition(range: CompositionRange, update: TextUpdate, length: number): CompositionRange {
    const before = length - update.text.length + (update.updateRangeEnd - update.updateRangeStart);
    return {
        start: Math.min(range.start, update.updateRangeStart),
        tail: Math.max(0, Math.min(range.tail, before - update.updateRangeEnd))
    };
}

export function composedText(value: string, range: CompositionRange): string {
    return value.slice(range.start, Math.max(range.start, value.length - range.tail));
}

// A rectangle of the view (logical units) in client pixels: the inverse of `viewPoint`
// (pointerPosition.ts).
export function clientRect(box: ViewBox, x: number, y: number, width: number, height: number): { x: number; y: number; width: number; height: number } {
    return {
        x: box.left + (box.insetLeft + x / box.unitsX) * box.scaleX,
        y: box.top + (box.insetTop + y / box.unitsY) * box.scaleY,
        width: Math.max(1, width / box.unitsX * box.scaleX),
        height: Math.max(1, height / box.unitsY * box.scaleY)
    };
}

interface EditContextLike extends EventTarget {
    readonly text: string;
    readonly selectionStart: number;
    readonly selectionEnd: number;
    updateText: (rangeStart: number, rangeEnd: number, text: string) => void;
    updateSelection: (start: number, end: number) => void;
    updateControlBounds: (bounds: DOMRect) => void;
    updateSelectionBounds: (bounds: DOMRect) => void;
    updateCharacterBounds: (rangeStart: number, bounds: DOMRect[]) => void;
}

type EditableElement = HTMLElement & { editContext?: EditContextLike | null };

const OPTION_ATTRIBUTES = ["inputmode", "enterkeyhint", "autocapitalize"];
const composingEditContexts = new WeakSet<EventTarget>();

// Whether an event of the view element belongs to its `EditContext` (input.ts leaves those alone).
export function isEditContextTarget(target: EventTarget | null): boolean {
    return !!(target as EditableElement | null)?.editContext;
}

// Whether an active IME composition is running inside the `EditContext` attached to `target`.
// Chromium dispatches `keydown` on the EditContext host with `event.isComposing === false` while
// `EditContext` is composing, so `input.ts` checks this alongside `KeyboardEvent.isComposing` to
// map candidate-selection keys (such as Enter) to `"Process"` (`Key::ImeProcessed`).
export function isEditContextComposing(target: EventTarget | null): boolean {
    return target !== null && composingEditContexts.has(target);
}

// Whether a paste event belongs to the key down that started a read of the clipboard through it
// (input.ts: browsers without the asynchronous Clipboard API). An element gets its own paste, but
// Chromium dispatches the paste of an element with an EditContext at the selection of the
// document: the element holds no text of the page, so the selection is outside it (the body),
// while the element keeps the focus. Such a paste belongs to the key down as long as the view
// element it went to still has the focus and its context.
export function isPasteOfKeyDown(pasteTarget: EventTarget | null, keyDownTarget: EventTarget | null, focused: Element | null): boolean {
    if (pasteTarget === keyDownTarget) return true;
    return keyDownTarget !== null && keyDownTarget === focused && isEditContextTarget(keyDownTarget);
}

class EditContextState {
    projection: Projection = { value: "", start: 0, end: 0 };
    composition: CompositionRange | null = null;
    caret: DOMRect | null = null;
    attached = false;
    options: string[] | null = null;

    constructor(readonly container: EditableElement, readonly context: EditContextLike, readonly topLevelId: number) {}

    // The context goes back to the text the framework published.
    restore(): void {
        const { value, start, end } = this.projection;
        if (this.context.text !== value) this.context.updateText(0, this.context.text.length, value);
        if (this.context.selectionStart !== start || this.context.selectionEnd !== end) {
            this.context.updateSelection(start, end);
        }
    }

    applyOptions(): void {
        if (!this.attached || !this.options) return;
        OPTION_ATTRIBUTES.forEach((name, index) => {
            const value = this.options?.[index];
            if (value) this.container.setAttribute(name, value);
            else this.container.removeAttribute(name);
        });
    }
}

export class EditContextHelper {
    public static isSupported(): boolean {
        return typeof (globalThis as { EditContext?: unknown }).EditContext === "function";
    }

    public static create(container: HTMLElement, topLevelId: number): EditContextState | null {
        const win = ownerWindowOf(container) as { EditContext?: new () => EditContextLike };
        const constructor = win.EditContext ?? (globalThis as { EditContext?: new () => EditContextLike }).EditContext;
        if (!constructor) return null;
        const context = new constructor();
        const state = new EditContextState(container, context, topLevelId);
        const exports = () => FerroExports.InputHelper;

        context.addEventListener("compositionstart", () => {
            state.composition = compositionRangeAt(context.text, context.selectionStart, context.selectionEnd);
            composingEditContexts.add(container);
            exports()?.OnCompositionStart(topLevelId);
        });
        context.addEventListener("textupdate", (event: Event) => {
            const update = event as Event & TextUpdate;
            if (state.composition) {
                state.composition = widenComposition(state.composition, update, context.text.length);
                exports()?.OnCompositionUpdate(topLevelId, composedText(context.text, state.composition));
                return;
            }
            const before = state.projection;
            const change = classifyTextUpdate(before, update);
            if (change.kind === "insert") {
                exports()?.OnTextInput(topLevelId, change.text);
            } else if (change.kind === "delete") {
                exports()?.OnStandaloneDelete?.(topLevelId, change.backward);
            } else {
                const after = event as Event & { selectionStart: number; selectionEnd: number };
                exports()?.OnReplacementText?.(topLevelId, before.value, before.start, before.end,
                    update.updateRangeStart, update.updateRangeEnd, context.text, after.selectionStart, after.selectionEnd);
            }
            state.restore();
        });
        context.addEventListener("compositionend", (event: Event) => {
            const range = state.composition;
            state.composition = null;
            composingEditContexts.delete(container);
            const data = (event as CompositionEvent).data;
            const committed = typeof data === "string" ? data : range ? composedText(context.text, range) : "";
            exports()?.OnCompositionEnd(topLevelId, committed);
            state.restore();
        });
        context.addEventListener("characterboundsupdate", (event: Event) => {
            const request = event as Event & { rangeStart: number; rangeEnd: number };
            const caret = state.caret;
            if (!caret) return;
            const count = Math.max(0, request.rangeEnd - request.rangeStart);
            context.updateCharacterBounds(request.rangeStart, Array.from({ length: count }, () => caret));
        });
        return state;
    }

    public static attach(state: EditContextState, attach: boolean): void {
        if (attach) {
            state.container.editContext = state.context;
            state.attached = true;
            state.restore();
            state.applyOptions();
            state.context.updateControlBounds(state.container.getBoundingClientRect());
            return;
        }
        if (state.container.editContext === state.context) state.container.editContext = null;
        if (state.attached && state.options) {
            for (const name of OPTION_ATTRIBUTES) state.container.removeAttribute(name);
        }
        state.attached = false;
        state.composition = null;
        composingEditContexts.delete(state.container);
    }

    public static setText(state: EditContextState, text: string, start: number, end: number): void {
        state.projection = { value: text.replace(/[\r\n]/g, " "), start, end };
        // A composition owns the text until it ends; the projection is applied then.
        if (!state.composition) state.restore();
    }

    public static setBounds(state: EditContextState, x: number, y: number, width: number, height: number): void {
        const rect = clientRect(viewBoxOf(state.container), x, y, width, height);
        const DomRectCtor = ownerWindowOf(state.container).DOMRect ?? DOMRect;
        state.caret = new DomRectCtor(rect.x, rect.y, rect.width, rect.height);
        state.context.updateControlBounds(state.container.getBoundingClientRect());
        state.context.updateSelectionBounds(state.caret);
    }

    public static selectionStart(state: EditContextState): number {
        return state.context.selectionStart;
    }

    public static selectionEnd(state: EditContextState): number {
        return state.context.selectionEnd;
    }

    public static setOptions(state: EditContextState, inputMode: string, enterKeyHint: string, capitalization: string): void {
        state.options = [inputMode, enterKeyHint, capitalization];
        state.applyOptions();
    }
}
