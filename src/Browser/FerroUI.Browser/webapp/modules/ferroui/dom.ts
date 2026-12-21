import { FerroExports } from "./ferroExports";
import { isWindowLike, ownerDocumentOf } from "./realm";

export class FerroDOM {
    public static getGlobalThis() {
        return globalThis;
    }

    public static addClass(element: HTMLElement, className: string): void {
        element.classList.add(className);
    }

    static getFirstElementById(className: string, parent: HTMLElement | Window): Element | null {
        const parentNode = isWindowLike(parent)
            ? parent.document
            : ownerDocumentOf(parent);

        return parentNode.getElementById(className);
    }

    static getFirstElementByClassName(className: string, parent: HTMLElement | Window): Element | null {
        const parentNode = isWindowLike(parent)
            ? parent.document
            : parent;

        const elements = parentNode.getElementsByClassName(className);
        return elements ? elements[0] : null;
    }

    static createFerroCanvas(host: HTMLElement): HTMLCanvasElement {
        const containerId = host.getAttribute("data-containerId") ?? "0000";
        const doc = ownerDocumentOf(host);

        const canvas = doc.createElement("canvas");
        canvas.id = `canvas${containerId}`;
        canvas.classList.add("ferroui-canvas");
        canvas.style.width = "100%";
        canvas.style.height = "100%";
        canvas.style.position = "absolute";
        // Explicit stacking order (#2219): hidden IME inputs (-1) < canvas (0) < accessibility
        // mirror (1) < native controls (2).
        canvas.style.zIndex = "0";

        return canvas;
    }

    static attachCanvas(host: HTMLElement, canvas: HTMLCanvasElement): void {
        host.prepend(canvas);
    }

    static detachCanvas(host: HTMLElement, canvas: HTMLCanvasElement): void {
        if (canvas.parentNode === host) {
            host.removeChild(canvas);
        }
    }

    static createFerroHost(host: HTMLElement) {
        const containerId = Math.random().toString(36).replace(/[^a-z]+/g, "").substr(2, 10);
        const doc = ownerDocumentOf(host);

        // Root element
        host.classList.add("ferroui-container");
        host.tabIndex = 0;
        host.setAttribute("data-containerId", containerId);
        host.oncontextmenu = function () { return false; };
        host.style.overflow = "hidden";
        host.style.touchAction = "none";
        // Not in the original (#1844): a scroll that reaches the edge of the view never moves on to
        // the page, so neither the browser's pull-to-refresh nor its bounce of the page or its
        // swipe navigation starts from the view; the view draws the overscroll of the platform.
        host.style.overscrollBehavior = "none";

        // Canvas is lazily created depending on the rendering mode. See createFerroCanvas usage.

        // Native controls host
        const nativeHost = doc.createElement("div");
        nativeHost.id = `nativeHost${containerId}`;
        nativeHost.classList.add("ferroui-native-host");
        nativeHost.style.left = "0px";
        nativeHost.style.top = "0px";
        // Not in the original, whose host covers the view (100% by 100%): the element picker of the
        // browser's developer tools then found the host at every point of the view, over the canvas,
        // and `pointer-events: none` would not help (the picker hit-tests through it). The host has
        // no size of its own; its native controls are positioned absolutely from its corner, the
        // corner of the view, and overflow it, so they are where they were and the rest of the view
        // is the canvas.
        nativeHost.style.width = "0px";
        nativeHost.style.height = "0px";
        nativeHost.style.overflow = "visible";
        nativeHost.style.position = "absolute";
        nativeHost.style.zIndex = "2";

        // Not in the original: the accessibility host, where the automation tree of the view is
        // mirrored (accessibility.ts). Like the native host it has no size of its own; its elements
        // are positioned from its corner, the corner of the view. It lies over the canvas and under
        // the native controls.
        const accessibilityHost = doc.createElement("div");
        accessibilityHost.id = `accessibilityHost${containerId}`;
        accessibilityHost.classList.add("ferroui-accessibility-host");
        accessibilityHost.style.left = "0px";
        accessibilityHost.style.top = "0px";
        accessibilityHost.style.width = "0px";
        accessibilityHost.style.height = "0px";
        accessibilityHost.style.overflow = "visible";
        accessibilityHost.style.position = "absolute";
        accessibilityHost.style.zIndex = "1";

        // IME
        const inputElement = doc.createElement("input");
        inputElement.id = `inputElement${containerId}`;
        inputElement.classList.add("ferroui-input-element");
        // Not in the original: the element takes the focus only when the framework gives it, so
        // that Tab leaves the view in one step instead of stopping on a hidden element.
        inputElement.tabIndex = -1;
        inputElement.autocapitalize = "none";
        inputElement.type = "text";
        inputElement.spellcheck = false;
        inputElement.style.padding = "0";
        inputElement.style.margin = "0";
        inputElement.style.borderWidth = "0";
        inputElement.style.position = "absolute";
        inputElement.style.overflow = "hidden";
        inputElement.style.borderStyle = "hidden";
        inputElement.style.outline = "none";
        inputElement.style.background = "transparent";
        inputElement.style.color = "transparent";
        inputElement.style.display = "none";
        inputElement.style.height = "20px";
        // Not in the original, whose element has the default font of an input (13.33 pixels): a
        // mobile browser zooms the page into a focused input whose text is smaller than 16 pixels
        // (Safari on iOS always, Chrome on Android to a legible size), and the view, which takes
        // every touch (`touch-action: none`), then cannot be pinched back to scale 1 when the
        // keyboard hides. The text of the element is transparent, so the size shows nowhere.
        inputElement.style.fontSize = "16px";
        inputElement.style.zIndex = "-1";
        inputElement.onpaste = function () { return false; };
        inputElement.oncopy = function () { return false; };
        inputElement.oncut = function () { return false; };

        // Not in the original: the hidden element of a client of the exact-edit connection
        // (docs/porting/browser-platform.md, section 14), today RichEditBox. Every other client keeps
        // the input element above. One persistent textarea keeps the newlines of the document and
        // its UTF-16 offsets, which an input of type text loses, and its native composition; it is
        // never replaced. Its paste is not blocked: a paste the framework does not take in its
        // keydown (a context menu, a virtual keyboard) arrives as a checked edit (textInput.ts).
        const textInputElement = doc.createElement("textarea");
        textInputElement.id = `textInputElement${containerId}`;
        textInputElement.classList.add("ferroui-text-input-element");
        textInputElement.tabIndex = -1;
        textInputElement.autocapitalize = "none";
        textInputElement.rows = 1;
        textInputElement.wrap = "off";
        textInputElement.spellcheck = false;
        textInputElement.style.padding = "0";
        textInputElement.style.margin = "0";
        textInputElement.style.borderWidth = "0";
        textInputElement.style.position = "absolute";
        textInputElement.style.overflow = "hidden";
        textInputElement.style.resize = "none";
        textInputElement.style.borderStyle = "hidden";
        textInputElement.style.outline = "none";
        textInputElement.style.background = "transparent";
        textInputElement.style.color = "transparent";
        textInputElement.style.display = "none";
        textInputElement.style.height = "20px";
        textInputElement.style.fontSize = "16px";
        textInputElement.style.zIndex = "-1";
        textInputElement.oncopy = function () { return false; };
        textInputElement.oncut = function () { return false; };

        host.prepend(textInputElement);
        host.prepend(inputElement);
        host.prepend(nativeHost);
        host.prepend(accessibilityHost);

        return {
            host,
            nativeHost,
            accessibilityHost,
            inputElement
        };
    }

    public static isFullscreen(globalThis: Window): boolean {
        return globalThis.document.fullscreenElement != null;
    }

    public static async setFullscreen(globalThis: Window, isFullscreen: boolean) {
        try {
            if (isFullscreen) {
                const doc = globalThis.document.documentElement;
                await doc.requestFullscreen?.();
            } else if (globalThis.document.fullscreenElement != null) {
                await globalThis.document.exitFullscreen?.();
            }
        } catch {
            // Fullscreen transitions require a transient user gesture in browsers; ignore
            // rejections when requested programmatically (e.g. via InsetsManager on startup).
        }
    }

    private static visibilityHook?: () => boolean;
    private static themeSyncHook?: (isDarkMode: boolean) => void;

    public static setMultiWindowHooks(
        visibilityHook?: () => boolean,
        themeSyncHook?: (isDarkMode: boolean) => void
    ): void {
        this.visibilityHook = visibilityHook;
        this.themeSyncHook = themeSyncHook;
    }

    public static initGlobalDomEvents(globalThis: Window): void {
        // Init Safe Area properties.
        globalThis.document.documentElement.style.setProperty("--ferro-sat", "env(safe-area-inset-top)");
        globalThis.document.documentElement.style.setProperty("--ferro-sar", "env(safe-area-inset-right)");
        globalThis.document.documentElement.style.setProperty("--ferro-sab", "env(safe-area-inset-bottom)");
        globalThis.document.documentElement.style.setProperty("--ferro-sal", "env(safe-area-inset-left)");

        // Subscribe on DarkMode changes.
        if (globalThis.matchMedia !== undefined) {
            const colorSchemeMedia = globalThis.matchMedia("(prefers-color-scheme: dark)");
            const prefersContrastMedia = globalThis.matchMedia("(prefers-contrast: more)");
            // Not in the original: forced colours (the high contrast of the system the browser
            // applies) is high contrast too, with the system colours of the page (#560).
            const forcedColorsMedia = globalThis.matchMedia("(forced-colors: active)");
            const reducedMotionMedia = globalThis.matchMedia("(prefers-reduced-motion: reduce)");

            // Differs from the original, where `prefers-contrast: more` is high contrast as well: the
            // high contrast of a theme is forced colours, and more contrast is reported on its own
            // (#1833). Each change reports all three, read when it happens.
            const report = () => {
                FerroDOM.themeSyncHook?.(colorSchemeMedia.matches);
                FerroExports.DomHelper?.ContrastChanged(
                    colorSchemeMedia.matches, forcedColorsMedia.matches, prefersContrastMedia.matches);
            };
            colorSchemeMedia.addEventListener("change", report);
            prefersContrastMedia.addEventListener("change", report);
            forcedColorsMedia.addEventListener("change", report);

            // A change of reduced motion updates the cached setting of the animations and is an
            // accessibility change (not in the original, #1833).
            reducedMotionMedia.addEventListener("change", (args: MediaQueryListEvent) => {
                FerroExports.DomHelper?.AnimationsEnabledChanged?.(!args.matches);
            });
        }

        globalThis.addEventListener("languagechange", () => {
            FerroExports.DomHelper?.LanguageChanged(globalThis.navigator.language);
        });

        // Not in the original: a mobile browser scrolls the document to bring a focused input into
        // the part of the page the on-screen keyboard leaves (Safari on iOS even when the page
        // cannot scroll), and does not always scroll it back when the keyboard hides, which leaves
        // the view shifted with nothing to scroll it back with. When the keyboard has gone (the
        // visual viewport grows back to the height of the layout viewport) and the document has no
        // content to scroll, any offset it is left at is such a leftover and is undone. A page
        // that scrolls (a view embedded in a longer document) is left alone.
        const visualViewport = globalThis.visualViewport;
        if (visualViewport) {
            let lastHeight = visualViewport.height;
            visualViewport.addEventListener("resize", () => {
                const root = globalThis.document.scrollingElement ?? globalThis.document.documentElement;
                const grown = visualViewport.height > lastHeight;
                lastHeight = visualViewport.height;
                const keyboardHidden = grown && visualViewport.height >= globalThis.innerHeight - 1;
                const nothingToScroll = root.scrollHeight <= root.clientHeight && root.scrollWidth <= root.clientWidth;
                if (keyboardHidden && nothingToScroll && (globalThis.scrollX !== 0 || globalThis.scrollY !== 0)) {
                    globalThis.scrollTo(0, 0);
                }
            });
        }

        globalThis.document.addEventListener("visibilitychange", () => {
            if (FerroDOM.visibilityHook?.() === true) {
                return;
            }
            FerroExports.DomHelper?.DocumentVisibilityChanged(globalThis.document.visibilityState);
        });

        // Report initial value.
        if (globalThis.document.visibilityState === "visible") {
            globalThis.setTimeout(() => {
                if (FerroDOM.visibilityHook?.() === true) {
                    return;
                }
                FerroExports.DomHelper?.DocumentVisibilityChanged(globalThis.document.visibilityState);
            }, 10);
        }
    }

    // Differs from the original, which returns left, top, bottom, right while the framework reads
    // left, top, right, bottom, so that the bottom inset became the right one and the other way
    // round.
    public static getSafeAreaPadding(globalThis: Window): number[] {
        const style = getComputedStyle(globalThis.document.documentElement);
        const top = parseFloat(style.getPropertyValue("--ferro-sat"));
        const bottom = parseFloat(style.getPropertyValue("--ferro-sab"));
        const left = parseFloat(style.getPropertyValue("--ferro-sal"));
        const right = parseFloat(style.getPropertyValue("--ferro-sar"));

        return [left, top, right, bottom];
    }

    // Dark mode, forced colours and (not in the original, #1833) `prefers-contrast: more`, which
    // the original counts as forced colours.
    public static getDarkMode(globalThis: Window): number[] {
        if (globalThis.matchMedia === undefined) return [0, 0, 0];

        const colorSchemeMedia = globalThis.matchMedia("(prefers-color-scheme: dark)");
        const prefersContrastMedia = globalThis.matchMedia("(prefers-contrast: more)");
        const forcedColorsMedia = globalThis.matchMedia("(forced-colors: active)");
        return [
            colorSchemeMedia.matches ? 1 : 0,
            forcedColorsMedia.matches ? 1 : 0,
            prefersContrastMedia.matches ? 1 : 0
        ];
    }

    // Not in the original (#560): while the browser forces colours, the CSS system colours of the
    // page as ARGB, in the order Canvas, CanvasText, ButtonFace, ButtonText, Highlight,
    // HighlightText, LinkText, GrayText (the window, window text, button face, button text,
    // highlight, highlight text, hyperlink and disabled text colours of the system); none
    // otherwise, or when a colour cannot be read.
    public static getSystemColors(globalThis: Window): number[] {
        if (globalThis.matchMedia === undefined || !globalThis.matchMedia("(forced-colors: active)").matches) return [];
        const body = globalThis.document.body;
        if (body === null) return [];

        const probe = globalThis.document.createElement("div");
        probe.style.display = "none";
        body.appendChild(probe);
        const keywords = ["Canvas", "CanvasText", "ButtonFace", "ButtonText", "Highlight", "HighlightText", "LinkText", "GrayText"];
        const rgba = /rgba?\(\s*([\d.]+)[,\s]+([\d.]+)[,\s]+([\d.]+)(?:[,\s/]+([\d.]+))?\s*\)/;
        const colors: number[] = [];
        for (const keyword of keywords) {
            probe.style.color = keyword;
            const match = rgba.exec(globalThis.getComputedStyle(probe).color);
            if (match === null) {
                probe.remove();
                return [];
            }
            const channel = (text: string): number => Math.max(0, Math.min(255, Math.round(parseFloat(text))));
            const alpha = match[4] === undefined ? 255 : Math.max(0, Math.min(255, Math.round(parseFloat(match[4]) * 255)));
            colors.push(((alpha << 24) | (channel(match[1]) << 16) | (channel(match[2]) << 8) | channel(match[3])) >>> 0);
        }
        probe.remove();
        return colors;
    }

    public static getNavigatorLanguage(globalThis: Window): string | null {
        return globalThis.navigator?.language ?? null;
    }

    public static getNavigatorPlatform(globalThis: Window): string | null {
        return globalThis.navigator?.platform ?? null;
    }

    // Whether the user lets animations play (not in the original): asked for each animation,
    // so that a change of the preference applies to the next one.
    public static getAnimationsEnabled(globalThis: Window): boolean {
        return globalThis.matchMedia === undefined ||
            !globalThis.matchMedia("(prefers-reduced-motion: reduce)").matches;
    }
}
