import { CaretHelper } from "./caretHelper";
import { keyboardRectOf } from "./inputPaneGeometry";
import { FerroExports } from "./ferroExports";
import { subscribeGamepadEvents } from "./gamepad";
import { StorageItem } from "../storage/storageItem";
import {
    applyInputElementOptions, applyMaskedInput, applyTextInputOptions, isUnforwardedMaskedInsertion, rememberMaskedText,
    restoreMaskedText
} from "./inputOptions";
import { ViewBox, viewBoxOf, viewPoint } from "./pointerPosition";
import { isEditContextComposing, isEditContextTarget, isPasteOfKeyDown } from "./editContext";
import { readTextSelection, setTextInputState as writeTextInputState, subscribeTextInput, TextInputElement, writeTextSelection } from "./textInput";
import {
    errorNameOf,
    isElementLike,
    isNodeLike,
    isShadowRootLike,
    ownerDocumentOf,
    ownerWindowOf
} from "./realm";

enum RawInputModifiers {
    None = 0,
    Alt = 1,
    Control = 2,
    Shift = 4,
    Meta = 8,

    LeftMouseButton = 16,
    RightMouseButton = 32,
    MiddleMouseButton = 64,
    XButton1MouseButton = 128,
    XButton2MouseButton = 256,
    KeyboardMask = Alt | Control | Shift | Meta,

    PenInverted = 512,
    PenEraser = 1024,
    PenBarrelButton = 2048
}

interface WriteableClipboardItem {
    data: Record<string, string | Blob>;
}

interface WriteableClipboardSource {
    items: WriteableClipboardItem[];
}

interface ClipboardResult {
    error?: string;
    result?: ReadableDataItem[];
}

interface ClipboardPaste {
    keyDown: KeyboardEvent;
    promise: Promise<ClipboardResult>;
    complete: (result: ClipboardResult) => void;
}

// Differs from the original: an item of a drag operation also holds the data transfer of its
// event, whose getData reads string values while the event is dispatched.
type ReadableDataItem = {
    type: "clipboardItem";
    value: ClipboardItem;
} | {
    type: "dataTransferItem";
    value: DataTransferItem;
    dataTransfer?: DataTransfer;
} | {
    type: "string";
    value: string;
    // Not in the original: the format of a string read from a paste event (text/plain when absent).
    format?: string;
};

type ReadableDataValue = {
    type: "string";
    value: string;
} | {
    type: "bytes";
    value: Uint8Array;
} | {
    type: "file";
    value: StorageItem;
};

// Not in the original, which stamps a pointer event with the time the framework handles it: the
// milliseconds since the browser raised the event. The page handles input between the frames it
// draws, and a frame that takes long made a moving finger look as if it had stopped.
// Uses the event's owning window's clock so events from child popup windows (which have a later
// performance.timeOrigin) still compute accurate ages.
const eventAge = (args: Event): number => {
    const viewPerf = (args as UIEvent).view?.performance;
    const now = typeof viewPerf?.now === "function" ? viewPerf.now() : performance.now();
    return now - args.timeStamp;
};

// The box a pointer move was measured on, for its coalesced points (getCoalescedEvents).
const moveBoxes = new WeakMap<PointerEvent, ViewBox>();

// Not in the original: the hidden textarea of a client of the exact-edit connection (dom.ts).
const textInputElementClass = "ferroui-text-input-element";
interface SurroundingProjection {
    value: string;
    selection: [number, number];
}
const isTextInputElement = (target: EventTarget | null): boolean =>
    (target as Element | null)?.classList?.contains(textInputElementClass) === true;

// How long a paste with the keyboard waits for its paste event, in milliseconds: the event comes in
// a later task where the shortcut belongs to a menu of the application that shows the page.
const pasteEventWait = 500;

export class InputHelper {
    private static clipboardHandlerInstalled = false;
    private static readonly pasteDocuments = new WeakSet<Document>();
    private static activeWindow?: Window & typeof globalThis;
    private static pasteKeyDown?: KeyboardEvent;
    private static clipboardPaste?: ClipboardPaste;
    // Not in the original: whether the page may read the clipboard, as far as the browser tells. A
    // paste with the keyboard needs no such permission: it goes through the paste event unless the
    // permission is given, so that nobody is asked for it, and the first paste is not the answer to
    // a question.
    private static clipboardRead: PermissionState | "unknown" = "unknown";
    private static readonly textInputResets = new WeakMap<EventTarget, () => void>();
    private static readonly surroundingProjections = new WeakMap<HTMLInputElement, SurroundingProjection>();

    public static setActiveWindow(win?: (Window & typeof globalThis) | null): void {
        if (win != null && !win.closed) {
            this.activeWindow = win;
        } else {
            this.activeWindow = undefined;
        }
    }

    public static clearActiveWindowIf(win?: (Window & typeof globalThis) | null): void {
        if (win != null && this.activeWindow === win) {
            this.activeWindow = undefined;
        }
    }

    private static resolveClipboardWindow(fallback: Window): Window & typeof globalThis {
        const active = this.activeWindow;
        if (active != null && !active.closed) {
            try {
                if (active.document?.hasFocus?.()) {
                    return active;
                }
            } catch {
                // Ignore cross-origin or detached window errors.
            }
        }
        return fallback as Window & typeof globalThis;
    }

    public static registerDocumentPasteHandler(doc: Document | null | undefined): void {
        if (!doc || this.pasteDocuments.has(doc) || typeof doc.addEventListener !== "function") {
            return;
        }
        this.pasteDocuments.add(doc);
        doc.addEventListener("paste", args => {
            const paste = this.clipboardPaste;
            // Not in the original (#1871): the paste of a view element with an EditContext goes
            // to the selection of the document, not to the element (isPasteOfKeyDown).
            if (!paste || !isPasteOfKeyDown(args.target, paste.keyDown.target, doc.activeElement)) {
                return;
            }

            // Differs from the original, which resolves with the items of the event: they are read
            // after the event, when the browser no longer gives their values (getAsString never
            // calls back), so the read never completed. The string values are read now, and the
            // file items move to a copy that stays readable after the event.
            const clipboardData = args.clipboardData;
            const files = clipboardData == null ? null : this.copyFileItems(clipboardData);
            const strings: ReadableDataItem[] = clipboardData == null
                ? []
                : this.getDataTransferItems(clipboardData)
                    .filter((item) => item.kind === "string")
                    .map((item) => ({ type: "string", value: clipboardData.getData(item.type), format: item.type }));
            const fileItems: ReadableDataItem[] = this.getDataTransferItems(files)
                .map((item) => ({ type: "dataTransferItem", value: item }));
            const items: ReadableDataItem[] = [...strings, ...fileItems];
            args.preventDefault();
            this.completeClipboardPaste(paste, { result: items });
        });
    }

    public static initializeBackgroundHandlers() {
        if (this.clipboardHandlerInstalled) {
            return;
        }

        this.registerDocumentPasteHandler(globalThis.document);
        this.watchClipboardPermission();
        this.clipboardHandlerInstalled = true;
    }

    private static watchClipboardPermission(): void {
        // Browsers without this permission (Firefox, Safari) reject its name.
        globalThis.navigator?.permissions?.query({ name: "clipboard-read" as PermissionName }).then(status => {
            const update = () => { this.clipboardRead = status.state; };
            update();
            status.addEventListener("change", update);
        }, () => {
            // The state is not known: the read itself answers.
        });
    }

    private static copyFileItems(dataTransfer: DataTransfer): DataTransfer | null {
        const fileItems = this.getDataTransferItems(dataTransfer).filter((item) => item.kind === "file");
        if (fileItems.length === 0 || typeof DataTransfer === "undefined") {
            return null;
        }
        const copy = new DataTransfer();
        for (const item of fileItems) {
            const file = item.getAsFile();
            if (file != null) {
                copy.items.add(file);
            }
        }
        return copy;
    }

    private static getDataTransferItems(dataTransfer?: DataTransfer | null): DataTransferItem[] {
        const dataTransferList = dataTransfer?.items;
        return dataTransferList == null ? [] : Array.from(dataTransferList);
    }

    public static isClipboardFormatSupported(format: string): boolean {
        // Some browsers have no ClipboardItem (Firefox before 127): the formats below are assumed.
        const supports = typeof ClipboardItem === "undefined"
            ? undefined
            : (ClipboardItem as any).supports as ((type: string) => boolean) | undefined;
        if (supports) {
            return supports.call(ClipboardItem, format);
        }

        return format === "text/plain" || format === "text/html" || format === "image/png";
    }

    private static clipboardChangeListener?: () => void;

    // The clipboardchange event of the Clipboard API: in Chromium-based browsers, not yet in
    // Firefox or Safari. Nothing is read: the application asks for the data when it wants it.
    public static isClipboardChangeSupported(globalThis: any): boolean {
        const clipboard = globalThis?.navigator?.clipboard;
        return clipboard != null && "onclipboardchange" in clipboard;
    }

    public static listenToClipboardChanges(globalThis: any, listen: boolean): void {
        const clipboard = globalThis?.navigator?.clipboard;
        if (clipboard == null) {
            return;
        }
        if (listen && InputHelper.clipboardChangeListener === undefined) {
            InputHelper.clipboardChangeListener = () => FerroExports.InputHelper?.OnClipboardChange();
            clipboard.addEventListener("clipboardchange", InputHelper.clipboardChangeListener);
        } else if (!listen && InputHelper.clipboardChangeListener !== undefined) {
            clipboard.removeEventListener("clipboardchange", InputHelper.clipboardChangeListener);
            InputHelper.clipboardChangeListener = undefined;
        }
    }

    public static createWriteableClipboardSource(): WriteableClipboardSource {
        return { items: [] };
    }

    public static createWriteableClipboardItem(source: WriteableClipboardSource): WriteableClipboardItem {
        const item = { data: {} };
        source.items.push(item);
        return item;
    }

    public static addStringToWriteableClipboardItem(item: WriteableClipboardItem, format: string, value: string) {
        item.data[format] = value;
    }

    // The bytes are a view over the memory of the module, valid only during the call: they are
    // copied.
    public static addBytesToWriteableClipboardItem(item: WriteableClipboardItem, format: string, value: Uint8Array) {
        const bytes = value.slice(0, value.byteLength);
        const mimeType = format.startsWith("web ") ? format.slice(4) : format;
        item.data[format] = new Blob([bytes], { type: mimeType });
    }

    public static async readClipboard(window: Window): Promise<ClipboardResult> {
        const targetWin = this.resolveClipboardWindow(window);
        const clipboard = targetWin.navigator?.clipboard ?? window.navigator?.clipboard;

        try {
            // A browser may give the permission and have no function to read with.
            const canRead = this.clipboardRead === "granted" && Boolean(clipboard?.read ?? clipboard?.readText);
            if (!canRead && this.pasteKeyDown) {
                const pasted = await this.readClipboardFromPaste(targetWin);
                if (pasted.result !== undefined || this.clipboardRead === "denied") {
                    return pasted;
                }
                // The browser raised no paste event: the page asks.
            }
            // navigator.clipboard only exists in secure contexts.
            if (clipboard?.read) {
                const clipboardItems = await clipboard.read();
                const result: ClipboardResult = { result: clipboardItems.map((item) => ({ type: "clipboardItem", value: item })) };
                return result;
            } else if (clipboard?.readText) {
                const item: ReadableDataItem = {
                    type: "string",
                    value: await clipboard.readText()
                };
                const result: ClipboardResult = { result: [item] };
                return result;
            }
            return { error: "denied" };
        } catch (ex: unknown) {
            if (errorNameOf(ex) === "NotAllowedError") {
                const result: ClipboardResult = { error: "denied" };
                return result;
            }
            throw ex;
        }
    }

    private static readClipboardFromPaste(window: Window): Promise<ClipboardResult> | ClipboardResult {
        const keyDown = this.pasteKeyDown;
        if (!keyDown) {
            return { error: "denied" };
        }
        if (this.clipboardPaste?.keyDown === keyDown) {
            return this.clipboardPaste.promise;
        }
        if (this.clipboardPaste) {
            this.completeClipboardPaste(this.clipboardPaste, { error: "denied" });
        }
        let complete!: (result: ClipboardResult) => void;
        const promise = new Promise<ClipboardResult>(resolve => { complete = resolve; });
        const paste = { keyDown, promise, complete };
        this.clipboardPaste = paste;
        // A browser's default paste follows the keydown. Release the request
        // if the browser cancels it or focus moves away.
        window.setTimeout(() => this.completeClipboardPaste(paste, { error: "denied" }), pasteEventWait);
        return promise;
    }

    private static completeClipboardPaste(paste: ClipboardPaste, result: ClipboardResult): void {
        if (this.clipboardPaste === paste) {
            this.clipboardPaste = undefined;
            paste.complete(result);
        }
    }

    public static async writeClipboard(window: Window, source?: WriteableClipboardSource | null): Promise<string> {
        const targetWin = this.resolveClipboardWindow(window);
        const clipboard = targetWin.navigator?.clipboard ?? window.navigator?.clipboard;
        // navigator.clipboard only exists in secure contexts.
        if (!clipboard) {
            return "denied";
        }
        try {
            const items = source?.items ?? [];
            if (items.length === 0) {
                await clipboard.writeText("");
                return "";
            }

            if (clipboard.write) {
                const ClipboardItemCtor = targetWin.ClipboardItem ?? ClipboardItem;
                await clipboard.write(items.map(item => new ClipboardItemCtor(item.data)));
            } else {
                await this.writeFirstText(targetWin, items);
            }

            return "";
        } catch (error: unknown) {
            if (errorNameOf(error) === "NotAllowedError") {
                return "denied";
            }
            throw error;
        }
    }

    private static async writeFirstText(window: Window, items: WriteableClipboardItem[]): Promise<void> {
        for (const item of items) {
            for (const format in item.data) {
                if (!format.startsWith("text/")) {
                    continue;
                }

                let value = item.data[format];
                if (typeof value !== "string") {
                    value = "";
                }

                await window.navigator.clipboard.writeText(value);
                return;
            }
        }
    }

    public static getReadableDataItemFormats(item: ReadableDataItem): readonly string[] {
        /* eslint-disable indent */
        switch (item.type) {
            case "clipboardItem":
                return item.value.types;
            case "dataTransferItem":
                switch (item.value.kind) {
                    case "string":
                        return [item.value.type];
                    case "file":
                        return ["Files"];
                    default:
                        return [];
                }
            case "string":
                return [item.format ?? "text/plain"];
            default:
                return [];
        }
        /* eslint-enable indent */
    }

    // Asynchronous, used to read the clipboard.
    public static async tryGetReadableDataItemValueAsync(item: ReadableDataItem, format: string): Promise<ReadableDataValue | null> {
        const type = item.type;

        /* eslint-disable indent */
        switch (type) {
            case "clipboardItem": {
                const clipboardItem = item.value;
                if (!clipboardItem.types.includes(format)) {
                    return null;
                }

                const blob = await clipboardItem.getType(format);

                return format.startsWith("text/")
                    ? { type: "string", value: await blob.text() }
                    : { type: "bytes", value: await this.getBlobBytes(blob) };
            }

            case "dataTransferItem": {
                const dataTransferItem = item.value;

                switch (dataTransferItem.kind) {
                    case "string": {
                        if (format !== dataTransferItem.type) {
                            return null;
                        }

                        const stringValue = await new Promise<string>((resolve) => dataTransferItem.getAsString((str) => resolve(str)));
                        return { type: "string", value: stringValue };
                    }

                    case "file": {
                        if (format !== "Files") {
                            return null;
                        }

                        const file = dataTransferItem.getAsFile();
                        return file == null ? null : { type: "file", value: StorageItem.createFromFile(file) };
                    }

                    default:
                        return null;
                }
            }

            case "string": {
                if (item.format !== undefined && format !== item.format) {
                    return null;
                }

                return format.startsWith("text/")
                    ? { type: "string", value: item.value }
                    : { type: "bytes", value: await this.getBlobBytes(new Blob([item.value])) };
            }

            default:
                return null;
        }
        /* eslint-enable indent */
    }

    // Synchronous, used only to read a drag-and-drop item.
    public static tryGetReadableDataItemValue(item: ReadableDataItem, format: string): ReadableDataValue | null {
        const type = item.type;

        if (type !== "dataTransferItem") {
            return null;
        }

        const dataTransferItem = item.value;

        /* eslint-disable indent */
        switch (dataTransferItem.kind) {
            case "string": {
                if (format !== dataTransferItem.type) {
                    return null;
                }

                // Differs from the original, which reads the value with getAsString: its callback
                // runs after the event, so the value read here was always empty. getData of the
                // data transfer of the event answers synchronously (during a drop; in the other
                // events of the operation the browser protects the values and answers "").
                let stringValue = "";
                if (item.dataTransfer !== undefined) {
                    stringValue = item.dataTransfer.getData(format);
                } else {
                    dataTransferItem.getAsString(function (str) { stringValue = str; });
                }
                return { type: "string", value: stringValue };
            }

            case "file": {
                if (format !== "Files") {
                    return null;
                }

                const file = dataTransferItem.getAsFile();
                return file == null ? null : { type: "file", value: StorageItem.createFromFile(file) };
            }

            default:
                return null;
        }
        /* eslint-enable indent */
    }

    private static async getBlobBytes(blob: Blob): Promise<Uint8Array> {
        const bytes = (blob as any).bytes as (() => Promise<Uint8Array>) | undefined;
        return bytes
            ? await bytes.call(blob)
            : new Uint8Array(await blob.arrayBuffer());
    }

    public static subscribeInputEvents(element: HTMLInputElement, topLevelId: number) {
        this.registerDocumentPasteHandler(ownerDocumentOf(element));
        const markWindowActive = () => {
            this.setActiveWindow(ownerWindowOf(element));
        };
        element.addEventListener("pointerdown", markWindowActive, { capture: true, passive: true });
        element.addEventListener("focusin", markWindowActive, { capture: true, passive: true });
        element.addEventListener("keydown", markWindowActive, { capture: true, passive: true });

        const keySub = this.subscribeKeyEvents(element, topLevelId);
        const pointerSub = this.subscribePointerEvents(element, topLevelId);
        const textSub = this.subscribeTextEvents(element, topLevelId);
        const dndSub = this.subscribeDropEvents(element, topLevelId);
        const paneSub = this.subscribeKeyboardGeometryChange(element, topLevelId);
        // Not in the original, which never tells the framework that the view lost the focus.
        const focusSub = this.subscribeFocusEvents(element, topLevelId);
        // Not in the original: poll the browser Gamepad API when a controller is connected.
        const gamepadSub = subscribeGamepadEvents(element, (isDown, code, key) => {
            FerroExports.InputHelper?.OnGamepadKey?.(topLevelId, isDown, code, key);
        });

        return () => {
            element.removeEventListener("pointerdown", markWindowActive, { capture: true });
            element.removeEventListener("focusin", markWindowActive, { capture: true });
            element.removeEventListener("keydown", markWindowActive, { capture: true });
            keySub();
            pointerSub();
            textSub();
            dndSub();
            paneSub();
            focusSub();
            gamepadSub();
        };
    }

    // Not in the original, which never ends a subscription: the framework holds the function that
    // subscribeInputEvents returns and passes it back when the top-level is disposed.
    public static unsubscribeInputEvents(subscription: () => void) {
        try {
            subscription();
        } catch {
            // Ignore Firefox dead-object errors when tearing down a closed popup window.
        }
    }

    // Which default actions of the browser a key keeps while a view has the focus.
    //
    // The original answers the page asynchronously and, in effect, suppresses the default action
    // of almost every key. Here the framework answers synchronously whether it handled the key,
    // and the policy is:
    //
    // 1. A key that belongs to a composition of the input method, or is a dead key (an accent
    //    waiting for its letter), is left to the browser: preventing it would break the
    //    composition.
    // 2. A key the application handled does not also act on the page.
    // 3. Of the keys the application did not handle, these keep their default action:
    //    - every combination with Ctrl, Meta or Alt: the shortcuts of the browser and of the
    //      system (new tab, reload, address bar, zoom, history, developer tools, paste);
    //    - the function keys F1 to F24 (reload, full screen, developer tools);
    //    - Tab, so that the keyboard focus can leave the view when the application has nothing
    //      more to move it to.
    // 4. Every other key the application did not handle is prevented: characters (the framework
    //    has already received them as text, and they must not be typed into the hidden input
    //    element or start the quick find of the browser), and Space, the arrows, Page Up, Page
    //    Down, Home, End and Backspace, which would scroll the page or navigate its history.
    //
    // The default action of a key lies in the key going down; a key going up is prevented only
    // when the application handled it.
    //
    // One exception to 2: a key down whose handling started a read of the clipboard through the
    // paste event (unless the page can read it and has the permission) keeps its default action,
    // which is the paste.
    private static isComposingKey(args: KeyboardEvent): boolean {
        return args.isComposing || isEditContextComposing(args.target);
    }

    private static shouldPreventDefault(args: KeyboardEvent, handled: boolean): boolean {
        if (this.clipboardPaste?.keyDown === args) {
            return false;
        }

        if (this.isComposingKey(args) || args.key === "Process" || args.key === "Dead" || args.keyCode === 229) {
            return false;
        }

        if (handled) {
            return true;
        }

        if (args.type !== "keydown") {
            return false;
        }

        if (args.ctrlKey || args.metaKey || args.altKey) {
            return false;
        }

        if (args.key === "Tab" || /^F\d{1,2}$/.test(args.key)) {
            return false;
        }

        return true;
    }

    private static readonly handledDeleteKeys = new WeakSet<EventTarget>();

    // Not in the original, which passes the key of the event as it is. A key pressed while the
    // input method composes belongs to the input method: the Enter or Space that picks a
    // candidate, the arrows that move through them. Chrome and Firefox report "Process" for it on
    // some systems and the literal key on others (macOS), with `isComposing` set (and in Chromium
    // with EditContext, `isEditContextComposing(args.target)` while `args.isComposing` is false).
    // The framework gets "Process" (`Key::ImeProcessed`, with the physical key in `code`) in both
    // cases, so a shortcut of the application on Enter does not run while a candidate is picked.
    private static keyOf(args: KeyboardEvent): string {
        return this.isComposingKey(args) ? "Process" : args.key;
    }

    public static subscribeKeyEvents(element: HTMLInputElement, topLevelId: number) {
        // Differs from the original, which awaits the answer of the framework and prevents the
        // default action afterwards: the answer is synchronous, so that the decision is made while
        // the event is still being dispatched. See shouldPreventDefault for the policy.
        const keyDownHandler = (args: KeyboardEvent) => {
            const previous = this.pasteKeyDown;
            const command = args.ctrlKey || args.metaKey;
            const composing = this.isComposingKey(args);
            const pasteShortcut = !composing && !args.altKey &&
                ((command && args.key.toLowerCase() === "v") || (!command && args.shiftKey && args.key === "Insert"));
            this.pasteKeyDown = pasteShortcut ? args : undefined;
            try {
                const handled: boolean =
                    FerroExports.InputHelper?.OnKeyDown(topLevelId, args.code, this.keyOf(args), this.getModifiers(args)) ?? false;
                // A browser that reports a delete key with the input method code keeps its
                // default action, which arrives as a delete input event after this key has
                // already deleted.
                if (handled && !composing && args.keyCode === 229 &&
                    (args.key === "Backspace" || args.key === "Delete")) {
                    this.handledDeleteKeys.add(element);
                } else {
                    this.handledDeleteKeys.delete(element);
                }
                if (this.shouldPreventDefault(args, handled)) {
                    args.preventDefault();
                }
            } finally {
                this.pasteKeyDown = previous;
            }
        };
        element.addEventListener("keydown", keyDownHandler);

        const keyUpHandler = (args: KeyboardEvent) => {
            this.handledDeleteKeys.delete(element);
            const handled: boolean =
                FerroExports.InputHelper?.OnKeyUp(topLevelId, args.code, this.keyOf(args), this.getModifiers(args)) ?? false;
            if (this.shouldPreventDefault(args, handled)) {
                args.preventDefault();
            }

            const paste = this.clipboardPaste;
            if (paste && paste.keyDown.code === args.code && paste.keyDown.target === args.target) {
                this.completeClipboardPaste(paste, { error: "denied" });
            }
        };

        element.addEventListener("keyup", keyUpHandler);

        return () => {
            try {
                element.removeEventListener("keydown", keyDownHandler);
                element.removeEventListener("keyup", keyUpHandler);
            } catch {
                // Ignore Firefox dead-object errors when tearing down a closed popup window.
            }
        };
    }

    public static subscribeTextEvents(
        element: HTMLInputElement,
        topLevelId: number) {
        let composing = false;
        const legacyInput = element.querySelector?.<HTMLInputElement>(":scope > .ferroui-input-element");
        const isLegacyEdit = (args: InputEvent) => legacyInput != null && args.target === legacyInput &&
            legacyInput.matches(":focus") && !composing && !args.isComposing;
        const isStandaloneDelete = (args: InputEvent) => isLegacyEdit(args) &&
            (args.inputType === "deleteContentBackward" || args.inputType === "deleteContentForward");
        // Undefined means the browser sent no beforeinput. Null marks a
        // beforeinput whose selection or owner was superseded.
        let pendingReplacement: { projection: SurroundingProjection; selection: [number, number] } | null | undefined;
        const invalidateReplacement = () => {
            if (pendingReplacement !== undefined) pendingReplacement = null;
        };
        const standaloneDelete = (args: InputEvent) => FerroExports.InputHelper?.OnStandaloneDelete?.(
            topLevelId, args.inputType === "deleteContentBackward") ?? false;
        let compositionCommit: string | undefined;
        let compositionCommitTimer: ReturnType<typeof setTimeout> | undefined;
        const clearCompositionCommit = () => {
            compositionCommit = undefined;
            if (compositionCommitTimer !== undefined) {
                clearTimeout(compositionCommitTimer);
                compositionCommitTimer = undefined;
            }
        };
        const resetComposition = () => {
            composing = false;
            clearCompositionCommit();
            invalidateReplacement();
        };
        this.textInputResets.set(element, resetComposition);
        legacyInput?.addEventListener("blur", invalidateReplacement);

        // Not in the original: the events of the textarea of a connection client bubble here too.
        // They belong to its own protocol (subscribeConnectionTextEvents), never to this path.
        // Not in the original (#1871): the view element with an EditContext reports its text through
        // the context (editContext.ts); its own input and composition events are not this path's.
        const compositionStartHandler = (args: CompositionEvent) => {
            if (isTextInputElement(args.target) || isEditContextTarget(args.target)) return;
            clearCompositionCommit();
            invalidateReplacement();
            composing = true;
            FerroExports.InputHelper?.OnCompositionStart(topLevelId);
        };
        element.addEventListener("compositionstart", compositionStartHandler);

        const beforeInputHandler = (args: InputEvent) => {
            if (isTextInputElement(args.target) || isEditContextTarget(args.target)) return;
            if (isUnforwardedMaskedInsertion(element.type, args.inputType)) {
                args.preventDefault();
                return;
            }
            if (legacyInput && isLegacyEdit(args) && args.inputType === "insertReplacementText") {
                const projection = this.surroundingProjections.get(legacyInput);
                pendingReplacement = projection && projection.value === legacyInput.value && !args.defaultPrevented
                    ? { projection, selection: readTextSelection(legacyInput) }
                    : null;
                return;
            }
            if (isStandaloneDelete(args) && this.handledDeleteKeys.has(element)) {
                if (args.cancelable) {
                    args.preventDefault();
                    this.handledDeleteKeys.delete(element);
                }
                return;
            }
            if (isStandaloneDelete(args)) {
                // Real keydown already prevents the browser default when it
                // handles the key. For a DOM-only edit, prefer the cancelable
                // event so deletion works at the edge of the proxy text too.
                if (args.cancelable && !args.defaultPrevented && standaloneDelete(args)) args.preventDefault();
                return;
            }
            const ranges = args.getTargetRanges();
            let start = -1;
            let end = -1;
            if (ranges.length > 0) {
                start = ranges[0].startOffset;
                end = ranges[0].endOffset;
            }

            if (args.inputType === "insertCompositionText") {
                start = 2;
                end = start + 2;
            }

            FerroExports.InputHelper?.OnBeforeInput(topLevelId, args.inputType, start, end);
        };
        element.addEventListener("beforeinput", beforeInputHandler);

        // Physical keys are already delivered synchronously by OnKeyDown and
        // their DOM default is prevented. Emoji pickers, dictation and virtual
        // keyboards can instead send insertText without a keydown. Forward the
        // insertion, never the input's potentially stale surrounding value.
        const forwardInput = (args: InputEvent) => {
            if (typeof args.inputType !== "string" || composing || args.isComposing || args.inputType.includes("Composition")) {
                return;
            }
            const isCompositionCommit = compositionCommit !== undefined && compositionCommit === args.data;
            clearCompositionCommit();
            const replacement = pendingReplacement;
            pendingReplacement = undefined;
            if (isStandaloneDelete(args) && this.handledDeleteKeys.delete(element)) {
                // The key has deleted: the proxy goes back to what the framework published.
                const current = legacyInput ? this.surroundingProjections.get(legacyInput) : undefined;
                if (legacyInput && current) {
                    if (legacyInput.value !== current.value) legacyInput.value = current.value;
                    writeTextSelection(legacyInput, ...current.selection);
                }
            } else if (isStandaloneDelete(args)) {
                standaloneDelete(args);
            } else if (legacyInput && isLegacyEdit(args) && args.inputType === "insertReplacementText") {
                const projection = this.surroundingProjections.get(legacyInput);
                if (projection && replacement !== null && (!replacement || replacement.projection === projection) && !isCompositionCommit) {
                    FerroExports.InputHelper?.OnReplacementText?.(topLevelId, projection.value, ...projection.selection,
                        ...(replacement?.selection ?? [-1, -1]), legacyInput.value, ...readTextSelection(legacyInput));
                }
                // An accepted edit publishes a new native projection. Restore
                // the latest projection even if the edit was blocked or stale.
                const current = this.surroundingProjections.get(legacyInput);
                if (current) {
                    if (legacyInput.value !== current.value) legacyInput.value = current.value;
                    writeTextSelection(legacyInput, ...current.selection);
                }
            } else if (args.inputType === "insertText" && !isCompositionCommit && args.data) {
                FerroExports.InputHelper?.OnTextInput(topLevelId, args.data);
            }
        };
        const inputHandler = (event: Event) => {
            const args = event as InputEvent;
            if (isTextInputElement(args.target) || isEditContextTarget(args.target)) return;
            forwardInput(args);
            // Outside a composition a masked element holds only the mask the framework wrote.
            if (!composing && !args.isComposing) restoreMaskedText(element);
        };
        element.addEventListener("input", inputHandler);

        const textKeyDownHandler = (args: KeyboardEvent) => {
            if (!args.isComposing && !isTextInputElement(args.target)) {
                clearCompositionCommit();
                invalidateReplacement();
            }
        };
        element.addEventListener("keydown", textKeyDownHandler);
        element.addEventListener("blur", clearCompositionCommit);

        const compositionUpdateHandler = (args: CompositionEvent) => {
            if (composing && !isTextInputElement(args.target) && !isEditContextTarget(args.target)) {
                FerroExports.InputHelper?.OnCompositionUpdate(topLevelId, args.data);
            }
        };
        element.addEventListener("compositionupdate", compositionUpdateHandler);

        const compositionEndHandler = (args: CompositionEvent) => {
            if (isTextInputElement(args.target) || isEditContextTarget(args.target)) return;
            const wasComposing = composing;
            composing = false;
            clearCompositionCommit();
            if (wasComposing) {
                FerroExports.InputHelper?.OnCompositionEnd(topLevelId, args.data);
            }
            // Some browsers send a final non-composing insertText in the same
            // event turn. An active end owns its commit; a canceled end and its
            // trailing input must both stay out of a replacement native client.
            // Set the guard after native dispatch, which can itself move focus.
            // Expire it so a later identical insertion remains independent.
            if (args.data) {
                compositionCommit = args.data;
                compositionCommitTimer = setTimeout(clearCompositionCommit, 0);
            }
            args.preventDefault();
            // Browsers differ in whether the commit reaches the element before or after this event.
            restoreMaskedText(element);
            if (element.type === "password") {
                setTimeout(() => {
                    if (!composing) restoreMaskedText(element);
                }, 0);
            }
        };
        element.addEventListener("compositionend", compositionEndHandler);

        const textInput = element.querySelector?.<TextInputElement>(`:scope > .${textInputElementClass}`) ?? null;
        const textInputSub = textInput ? this.subscribeConnectionTextEvents(textInput, topLevelId) : () => { };

        return () => {
            textInputSub();
            clearCompositionCommit();
            if (this.textInputResets.get(element) === resetComposition) {
                this.textInputResets.delete(element);
            }
            try {
                element.removeEventListener("compositionstart", compositionStartHandler);
                // Differs from the original, which leaves the "beforeinput" listener in place.
                element.removeEventListener("beforeinput", beforeInputHandler);
                element.removeEventListener("input", inputHandler);
                element.removeEventListener("keydown", textKeyDownHandler);
                element.removeEventListener("blur", clearCompositionCommit);
                legacyInput?.removeEventListener("blur", invalidateReplacement);
                element.removeEventListener("compositionupdate", compositionUpdateHandler);
                element.removeEventListener("compositionend", compositionEndHandler);
            } catch {
                // Ignore Firefox dead-object errors when tearing down a closed popup window.
            }
        };
    }

    // Not in the original: the protocol of the textarea of a client of the exact-edit connection
    // (textInput.ts; docs/porting/browser-platform.md, section 14).
    public static subscribeConnectionTextEvents(input: TextInputElement, topLevelId: number) {
        return subscribeTextInput(input, {
            beforeInput: (revision, type, value, anchor, active) =>
                FerroExports.InputHelper?.OnConnectionBeforeInput(topLevelId, revision, type, value, anchor, active) ?? 0,
            input: (revision, token, type, value, anchor, active) =>
                FerroExports.InputHelper?.OnConnectionInput(topLevelId, revision, token, type, value, anchor, active),
            compositionStart: (revision, value, anchor, active) =>
                FerroExports.InputHelper?.OnConnectionCompositionStart(topLevelId, revision, value, anchor, active) ?? 0,
            compositionUpdate: (token, data) =>
                FerroExports.InputHelper?.OnConnectionCompositionUpdate(topLevelId, token, data),
            compositionEnd: (token, data, value, anchor, active) =>
                FerroExports.InputHelper?.OnConnectionCompositionEnd(topLevelId, token, data, value, anchor, active),
            // A read through the paste event owns the event for its input.
            ownsPaste: () => this.clipboardPaste?.keyDown.target === input
        });
    }

    public static subscribePointerEvents(
        element: HTMLInputElement,
        topLevelId: number
    ) {
        // Not in the original, which takes the events of the native controls (elements in the
        // native host of the view) as events of the view: with their coordinates, which are relative
        // to the native control, and with the implicit capture of a press, which moves the release
        // to the element of the view so that the native control never gets its click. Events whose
        // target is inside a native control are left to it; while the view captures the pointer the
        // target is the element of the view. The same holds for the elements of the element bridge
        // (elementBridge.ts), which take pointer events only while a request is armed.
        const isForNativeControl = (args: Event) => {
            const target = args.target;
            if (!isElementLike(target) || target === element) {
                return false;
            }
            if (target.parentElement === element && target.tagName === "CANVAS") {
                return false;
            }
            const nativeHost = target.closest(".ferroui-native-host, .ferroui-element-bridge");
            return nativeHost !== null && nativeHost !== target && element.contains(nativeHost);
        };

        // Differs from the original, which passes `offsetX` and `offsetY`: those are relative to the
        // target of the event, and the target changes with the capture of the pointer. Every
        // position is measured on the canvas instead (pointerPosition.ts).
        const positionOf = (args: MouseEvent) => viewPoint(viewBoxOf(element), args.clientX, args.clientY);

        const pointerMoveHandler = (args: PointerEvent) => {
            if (isForNativeControl(args)) {
                return;
            }
            const box = viewBoxOf(element);
            const hasCoalesced = args.buttons !== 0 || args.pointerType !== "mouse";
            if (hasCoalesced) {
                moveBoxes.set(args, box);
            }
            const [x, y] = viewPoint(box, args.clientX, args.clientY);
            FerroExports.InputHelper?.OnPointerMove(
                topLevelId, args.pointerType, args.pointerId, x, y,
                args.pressure, args.tiltX, args.tiltY, args.twist ?? 0,
                args.width ?? 0, args.height ?? 0,
                this.getModifiers(args), eventAge(args), hasCoalesced ? args : null);
            args.preventDefault();
        };

        // Not in the original: the touches that are down, for the pinch of Safari's gesture events
        // below, and the time of the last wheel event with Control.
        const touches = new Set<number>();
        let lastControlWheel = -Infinity;
        const trackTouch = (args: PointerEvent, down: boolean) => {
            if (args.pointerType !== "touch") { return; }
            if (down) { touches.add(args.pointerId); } else { touches.delete(args.pointerId); }
        };

        const pointerDownHandler = (args: PointerEvent) => {
            trackTouch(args, true);
            if (isForNativeControl(args)) {
                return;
            }
            const root = element.getRootNode();
            const focusScope = isShadowRootLike(root) ? root : element.ownerDocument;
            const focused = focusScope.activeElement;
            const [x, y] = positionOf(args);
            // Not in the original. A primary touch starts a new touch sequence: no other touch
            // is down then. Touches whose end the page never received (it was hidden, or the
            // browser dropped the events) are cancelled before this one goes down.
            if (args.pointerType === "touch" && args.isPrimary && args.isTrusted) {
                FerroExports.InputHelper?.OnTouchSequenceStart(topLevelId, args.pointerId);
            }
            FerroExports.InputHelper?.OnPointerDown(
                topLevelId, args.pointerType, args.pointerId, args.button, x, y,
                args.pressure, args.tiltX, args.tiltY, args.twist ?? 0,
                args.width ?? 0, args.height ?? 0,
                this.getModifiers(args), eventAge(args));
            // Canceling the pointer event also cancels the browser's focus assignment.
            // A press on non-focusable canvas content still enters the view.
            if (args.isPrimary && args.button === 0 &&
                focusScope.activeElement === focused && !element.contains(focused)) {
                element.focus({ preventScroll: true });
            }
            args.preventDefault();
        };

        const pointerUpHandler = (args: PointerEvent) => {
            trackTouch(args, false);
            if (isForNativeControl(args)) {
                return;
            }
            const [x, y] = positionOf(args);
            FerroExports.InputHelper?.OnPointerUp(
                topLevelId, args.pointerType, args.pointerId, args.button, x, y,
                args.pressure, args.tiltX, args.tiltY, args.twist ?? 0,
                args.width ?? 0, args.height ?? 0,
                this.getModifiers(args), eventAge(args));
            args.preventDefault();
        };

        // Not in the original. After a touch the browser makes a tap of its own: a press, which moves
        // the focus to the element of the view, and a click. Canceling the pointer events takes the
        // mouse events of that tap away, but on iOS not its focus: the hidden input element, which got
        // the focus in the release of the touch, lost it again, and the on-screen keyboard closed, or
        // never opened, while the text box of the application stayed focused. Whether the tap came
        // before or after the focus depended on its timing. The view takes every touch itself, so it
        // ends here. An element of a native control and the mirror of the automation tree keep theirs.
        const touchEndHandler = (args: Event) => {
            if (!args.cancelable || isForNativeControl(args) ||
                (isElementLike(args.target) && args.target.closest(".ferroui-accessibility-host") !== null)) {
                return;
            }
            args.preventDefault();
        };

        const pointerCancelHandler = (args: PointerEvent) => {
            trackTouch(args, false);
            if (isForNativeControl(args)) {
                return;
            }
            const [x, y] = positionOf(args);
            FerroExports.InputHelper?.OnPointerCancel(
                topLevelId, args.pointerType, args.pointerId, x, y,
                args.pressure, args.tiltX, args.tiltY, args.twist ?? 0,
                args.width ?? 0, args.height ?? 0,
                this.getModifiers(args), eventAge(args));
        };

        const pointerLeaveHandler = (args: PointerEvent) => {
            if (isForNativeControl(args)) {
                return;
            }
            const [x, y] = positionOf(args);
            FerroExports.InputHelper?.OnPointerLeave?.(
                topLevelId, args.pointerType, args.pointerId, x, y,
                this.getModifiers(args), eventAge(args));
        };

        // Differs from the original, which does not pass the unit of the deltas: a browser reports
        // them in pixels, lines or pages (deltaMode), and the framework converts them.
        const wheelHandler = (args: WheelEvent) => {
            if (isForNativeControl(args)) {
                return;
            }
            if (args.ctrlKey) { lastControlWheel = args.timeStamp; }
            const [x, y] = positionOf(args);
            FerroExports.InputHelper?.OnWheel(
                topLevelId, x, y, args.deltaX, args.deltaY, args.deltaMode, this.getModifiers(args));
            args.preventDefault();
        };

        // Not in the original. Safari on macOS reports the pinch of a trackpad as gesture events
        // (`gesturestart`, `gesturechange`, `gestureend`, with the scale since the start) instead
        // of the wheel events with Control that other browsers send for it, and zooms the whole
        // page when they are not prevented. The pinch reaches the framework as those wheel
        // events, with Chromium's step: deltaY = -100 * ln(scale / previous scale) pixels. A pinch
        // of touches (Safari on iOS) arrives as touch pointers and is left to them; a browser
        // that also sends the wheel events is not counted twice.
        // WebKit's GestureEvent, which the DOM types of TypeScript do not have.
        type GestureEvent = MouseEvent & { readonly scale?: number };
        let gestureScale = 1;
        const validScale = (scale: unknown): scale is number => typeof scale === "number" && Number.isFinite(scale) && scale > 0;
        const gestureStartHandler = (args: Event) => {
            args.preventDefault();
            const scale = (args as GestureEvent).scale;
            gestureScale = validScale(scale) ? scale : 1;
        };
        const gestureChangeHandler = (args: Event) => {
            args.preventDefault();
            const gesture = args as GestureEvent;
            const scale = gesture.scale;
            if (!validScale(scale)) { return; }
            const previous = gestureScale;
            gestureScale = scale;
            if (touches.size > 0 || args.timeStamp - lastControlWheel < 100 || isForNativeControl(args)) { return; }
            const [x, y] = positionOf(gesture);
            let modifiers = RawInputModifiers.Control;
            if (gesture.altKey) { modifiers |= RawInputModifiers.Alt; }
            if (gesture.shiftKey) { modifiers |= RawInputModifiers.Shift; }
            if (gesture.metaKey) { modifiers |= RawInputModifiers.Meta; }
            FerroExports.InputHelper?.OnWheel(topLevelId, x, y, 0, -100 * Math.log(scale / previous), 0, modifiers);
        };
        const gestureEndHandler = (args: Event) => {
            args.preventDefault();
            gestureScale = 1;
        };

        element.addEventListener("pointermove", pointerMoveHandler);
        element.addEventListener("pointerdown", pointerDownHandler);
        element.addEventListener("pointerup", pointerUpHandler);
        element.addEventListener("wheel", wheelHandler);
        element.addEventListener("pointercancel", pointerCancelHandler);
        element.addEventListener("gesturestart", gestureStartHandler);
        element.addEventListener("gesturechange", gestureChangeHandler);
        element.addEventListener("gestureend", gestureEndHandler);
        element.addEventListener("pointerleave", pointerLeaveHandler);
        element.addEventListener("touchend", touchEndHandler, { passive: false });

        return () => {
            // Differs from the original, which removes a "pointerover" listener that was never
            // added and so leaves the "pointermove" listener in place.
            try {
                element.removeEventListener("pointermove", pointerMoveHandler);
                element.removeEventListener("pointerdown", pointerDownHandler);
                element.removeEventListener("pointerup", pointerUpHandler);
                element.removeEventListener("pointercancel", pointerCancelHandler);
                element.removeEventListener("pointerleave", pointerLeaveHandler);
                element.removeEventListener("wheel", wheelHandler);
                element.removeEventListener("gesturestart", gestureStartHandler);
                element.removeEventListener("gesturechange", gestureChangeHandler);
                element.removeEventListener("gestureend", gestureEndHandler);
                element.removeEventListener("touchend", touchEndHandler);
            } catch {
                // Ignore Firefox dead-object errors when tearing down a closed popup window.
            }
        };
    }

    // Not in the original. The focus leaves a view when it goes to something else in the document
    // outside the element of the view; going from the element to the hidden input element inside
    // it (or back) is not a loss, and neither is the window or the tab being deactivated.
    // "focusout" is the form of "blur" that also reports the elements inside.
    public static subscribeFocusEvents(
        element: HTMLInputElement,
        topLevelId: number
    ) {
        const focusOutHandler = (args: FocusEvent) => {
            const next = args.relatedTarget;
            if (isNodeLike(next)) {
                if (element.contains(next)) {
                    return;
                }
            } else if (!element.ownerDocument.hasFocus()) {
                // Nothing in the document takes the focus because the window or the tab is being
                // deactivated. The view keeps its focused element: when the window comes back the
                // browser focuses the same element again, and nothing would tell the framework.
                return;
            }

            FerroExports.InputHelper?.OnLostFocus(topLevelId);
        };
        element.addEventListener("focusout", focusOutHandler);

        return () => {
            try {
                element.removeEventListener("focusout", focusOutHandler);
            } catch {
                // Ignore Firefox dead-object errors when tearing down a closed popup window.
            }
        };
    }

    public static subscribeDropEvents(
        element: HTMLInputElement,
        topLevelId: number
    ) {
        const handler = (args: DragEvent) => {
            const dataTransfer = args.dataTransfer;
            if (dataTransfer == null) {
                return;
            }

            const items: ReadableDataItem[] =
                this.getDataTransferItems(dataTransfer).map((item) => ({ type: "dataTransferItem", value: item, dataTransfer }));

            // Measured on the canvas, as the pointer events are (pointerPosition.ts).
            const [x, y] = viewPoint(viewBoxOf(element), args.clientX, args.clientY);
            FerroExports.InputHelper?.OnDragDrop(topLevelId, args.type, x, y, this.getModifiers(args), dataTransfer, items);
        };
        const overAndDropHandler = (args: DragEvent) => {
            args.preventDefault();
            handler(args);
        };
        element.addEventListener("dragover", overAndDropHandler);
        element.addEventListener("dragenter", handler);
        element.addEventListener("dragleave", handler);
        element.addEventListener("drop", overAndDropHandler);

        return () => {
            try {
                element.removeEventListener("dragover", overAndDropHandler);
                element.removeEventListener("dragenter", handler);
                element.removeEventListener("dragleave", handler);
                element.removeEventListener("drop", overAndDropHandler);
            } catch {
                // Ignore Firefox dead-object errors when tearing down a closed popup window.
            }
        };
    }

    // Differs from the original, which passes `offsetX` and `offsetY` (see subscribePointerEvents):
    // the points are measured on the box the move itself was measured on.
    public static getCoalescedEvents(pointerEvent: PointerEvent): number[] {
        const box = moveBoxes.get(pointerEvent);
        return pointerEvent.getCoalescedEvents()
            .flatMap(e => {
                const [x, y] = box != null ? viewPoint(box, e.clientX, e.clientY) : [e.offsetX, e.offsetY];
                return [x, y, e.pressure, e.tiltX, e.tiltY, e.twist ?? 0];
            });
    }

    public static subscribeKeyboardGeometryChange(
        element: HTMLInputElement,
        topLevelId: number) {
        const win = ownerWindowOf(element);
        const nav = win.navigator ?? globalThis.navigator;
        if (nav != null && "virtualKeyboard" in nav) {
            // (nav as any).virtualKeyboard.overlaysContent = true;
            const listener = (event: any) => {
                const elementRect = element.getBoundingClientRect();
                const keyboardRect = event.target.boundingRect as DOMRect;

                FerroExports.InputHelper?.OnKeyboardGeometryChange(
                    topLevelId,
                    keyboardRect.x - elementRect.x,
                    keyboardRect.y - elementRect.y,
                    keyboardRect.width,
                    keyboardRect.height);
            };
            (nav as any).virtualKeyboard.addEventListener("geometrychange", listener);
            return () => {
                try {
                    (nav as any).virtualKeyboard.removeEventListener("geometrychange", listener);
                } catch {
                    // Ignore Firefox dead-object errors when tearing down a closed popup window.
                }
            };
        }

        // Not in the original, which reports no keyboard without the VirtualKeyboard API. There
        // (Safari on iOS, Firefox on Android) the keyboard shows as a visual viewport that ends
        // above it (`keyboardRectOf`). Only changes are reported.
        const viewport = win.visualViewport ?? globalThis.visualViewport;
        if (viewport != null) {
            let last = "0,0,0,0";
            const update = () => {
                const rect = keyboardRectOf(element.getBoundingClientRect(), viewport);
                if (rect == null || rect.join() === last) { return; }
                last = rect.join();
                FerroExports.InputHelper?.OnKeyboardGeometryChange(topLevelId, rect[0], rect[1], rect[2], rect[3]);
            };
            viewport.addEventListener("resize", update);
            viewport.addEventListener("scroll", update);
            return () => {
                try {
                    viewport.removeEventListener("resize", update);
                    viewport.removeEventListener("scroll", update);
                } catch {
                    // Ignore Firefox dead-object errors when tearing down a closed popup window.
                }
            };
        }

        return () => { };
    }

    public static clearInput(inputElement: HTMLInputElement) {
        // Native reset/client changes clear the hidden input. Text events are
        // subscribed on its containing view, and no DOM blur is required when
        // focus moves between two native TextBoxes using that same input.
        for (let target: Element | null = inputElement; target; target = target.parentElement) {
            const reset = this.textInputResets.get(target);
            if (reset) {
                reset();
                break;
            }
        }
        this.surroundingProjections.delete(inputElement);
        inputElement.value = "";
    }

    // Not in the original: the textarea of a connection client beside the input element.
    public static getTextInputElement(inputElement: HTMLElement): TextInputElement | null {
        return inputElement.parentElement?.querySelector<TextInputElement>(`:scope > .${textInputElementClass}`) ?? null;
    }

    public static clearTextInput(input: TextInputElement, revision: number) {
        writeTextInputState(input, "", 0, 0, revision);
    }

    public static setTextInputState(input: TextInputElement, text: string, anchor: number, active: number, revision: number) {
        if (!input) {
            return;
        }

        const prevValue = input.value;
        writeTextInputState(input, text, anchor, active, revision);
        if (input.value !== prevValue) {
            input.style.width = "20px";
            input.style.width = `${input.scrollWidth}px`;
        }
    }

    public static setInputOptions(input: TextInputElement, inputMode: string, enterKeyHint: string,
        capitalization: string, suggestions: boolean, sensitive: boolean, language: string): void {
        applyTextInputOptions(input, inputMode, enterKeyHint, capitalization, suggestions, sensitive, language);
    }

    // Not in the original: the keyboard hints of a client of the input element (TextBox).
    public static setInputElementOptions(input: HTMLInputElement, inputMode: string, enterKeyHint: string,
        capitalization: string, language: string): void {
        applyInputElementOptions(input, inputMode, enterKeyHint, capitalization, language);
    }

    public static focusElement(inputElement: HTMLElement) {
        inputElement.focus({ preventScroll: true });
    }

    public static setCursor(inputElement: HTMLInputElement, kind: string) {
        if (kind === "default") {
            inputElement.style.removeProperty("cursor");
        } else {
            inputElement.style.cursor = kind;
        }
    }

    public static setBounds(inputElement: HTMLInputElement, x: number, y: number, caretWidth: number, caretHeight: number, caret: number) {
        inputElement.style.left = (x).toFixed(0) + "px";
        inputElement.style.top = (y).toFixed(0) + "px";

        const { left, top } = CaretHelper.getCaretCoordinates(inputElement, caret);

        inputElement.style.left = (x - left).toFixed(0) + "px";
        inputElement.style.top = (y - top).toFixed(0) + "px";
    }

    public static hide(inputElement: HTMLInputElement) {
        inputElement.style.display = "none";
    }

    public static show(inputElement: HTMLInputElement) {
        inputElement.style.display = "block";
    }

    public static setSurroundingText(inputElement: HTMLInputElement, text: string, start: number, end: number) {
        if (!inputElement) {
            return;
        }

        // A single-line input strips line breaks from its value. Preserve
        // one proxy character for every UTF-16 unit in a line delimiter.
        const projected = text.replace(/[\r\n]/g, " ");
        const valueChanged = inputElement.value !== projected;
        if (valueChanged) inputElement.value = projected;
        writeTextSelection(inputElement, start, end);
        this.surroundingProjections.set(inputElement, { value: projected, selection: readTextSelection(inputElement) });
        rememberMaskedText(inputElement, projected, start, end);
        if (valueChanged) {
            inputElement.style.width = "20px";
            inputElement.style.width = `${inputElement.scrollWidth}px`;
        }
    }

    // Not in the original: a change of the selection alone. The value is not written, the
    // element is not resized or focused, and an element whose value is not the last projection
    // (the browser is editing it) is left alone.
    public static setSelection(inputElement: HTMLInputElement, start: number, end: number) {
        if (!inputElement) {
            return;
        }

        const projection = this.surroundingProjections.get(inputElement);
        if (!projection || projection.value !== inputElement.value) {
            return;
        }
        writeTextSelection(inputElement, start, end);
        this.surroundingProjections.set(inputElement, { value: projection.value, selection: readTextSelection(inputElement) });
        rememberMaskedText(inputElement, projection.value, start, end);
    }

    public static setInputMasked(inputElement: HTMLInputElement, masked: boolean) {
        if (!inputElement) {
            return;
        }

        applyMaskedInput(inputElement, masked);
    }

    private static getModifiers(args: KeyboardEvent | PointerEvent | WheelEvent | DragEvent): number {
        let modifiers = RawInputModifiers.None;

        if (args.ctrlKey) { modifiers |= RawInputModifiers.Control; }
        if (args.altKey) { modifiers |= RawInputModifiers.Alt; }
        if (args.shiftKey) { modifiers |= RawInputModifiers.Shift; }
        if (args.metaKey) { modifiers |= RawInputModifiers.Meta; }

        const buttons = (args as PointerEvent).buttons;
        if (buttons) {
            if (buttons & 1) { modifiers |= RawInputModifiers.LeftMouseButton; }
            // Differs from the original, which compares the type of the event ("pointerdown", ...)
            // with "pen" and so never reports the barrel button: the kind of the pointer decides.
            if (buttons & 2) { modifiers |= ((args as PointerEvent).pointerType === "pen" ? RawInputModifiers.PenBarrelButton : RawInputModifiers.RightMouseButton); }
            if (buttons & 4) { modifiers |= RawInputModifiers.MiddleMouseButton; }
            if (buttons & 8) { modifiers |= RawInputModifiers.XButton1MouseButton; }
            if (buttons & 16) { modifiers |= RawInputModifiers.XButton2MouseButton; }
            if (buttons & 32) { modifiers |= RawInputModifiers.PenEraser | RawInputModifiers.PenInverted; }
        }
        if ((args as PointerEvent).pointerType === "pen" && (args as PointerEvent).button === 5) {
            modifiers |= RawInputModifiers.PenEraser | RawInputModifiers.PenInverted;
        }

        return modifiers;
    }

    public static setPointerCapture(containerElement: HTMLInputElement, pointerId: number): void {
        containerElement.setPointerCapture(pointerId);
    }

    public static releasePointerCapture(containerElement: HTMLInputElement, pointerId: number): void {
        if (containerElement.hasPointerCapture(pointerId)) {
            containerElement.releasePointerCapture(pointerId);
        }
    }
}
