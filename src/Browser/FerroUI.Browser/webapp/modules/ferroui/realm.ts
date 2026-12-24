// Cross-realm DOM and Window helpers for multi-window browser support.
//
// Objects created in a child browsing context (`window.open("about:blank", ...)`) belong to that
// child window's realm: `instanceof Window`, `instanceof Node`, `instanceof Element`,
// `instanceof HTMLElement`, `instanceof HTMLSelectElement`, `instanceof WebGL2RenderingContext`,
// and `instanceof DOMException` against the opener window's constructors all return `false`.
// Likewise, elements, styles, observers, timers, and `performance.now()` must be queried against
// the node's own `ownerDocument` / `defaultView` rather than the opener's global `window`/`document`.

export function isWindowLike(value: unknown): value is Window {
    if (typeof Window === "function" && value instanceof Window) {
        return true;
    }
    return value != null &&
        typeof value === "object" &&
        "document" in value &&
        (value as { document?: unknown }).document != null &&
        typeof (value as { document?: { nodeType?: unknown } }).document?.nodeType === "number";
}

export function isDocumentLike(value: unknown): value is Document {
    if (typeof Document === "function" && value instanceof Document) {
        return true;
    }
    return value != null &&
        typeof value === "object" &&
        (value as { nodeType?: unknown }).nodeType === 9;
}

export function isNodeLike(value: unknown): value is Node {
    if (typeof Node === "function" && value instanceof Node) {
        return true;
    }
    return value != null &&
        typeof value === "object" &&
        typeof (value as { nodeType?: unknown }).nodeType === "number";
}

export function isElementLike(value: unknown): value is Element {
    if (typeof Element === "function" && value instanceof Element) {
        return true;
    }
    return isNodeLike(value) && value.nodeType === 1;
}

export function isHtmlElementLike(value: unknown): value is HTMLElement {
    if (typeof HTMLElement === "function" && value instanceof HTMLElement) {
        return true;
    }
    return isElementLike(value) && "style" in value;
}

export function isShadowRootLike(value: unknown): value is ShadowRoot {
    if (typeof ShadowRoot === "function" && value instanceof ShadowRoot) {
        return true;
    }
    return isNodeLike(value) && value.nodeType === 11 && "host" in value;
}

export function isSelectElementLike(value: unknown): value is HTMLSelectElement {
    if (typeof HTMLSelectElement === "function" && value instanceof HTMLSelectElement) {
        return true;
    }
    return isElementLike(value) && value.tagName === "SELECT";
}

export function isInputElementLike(value: unknown): value is HTMLInputElement {
    if (typeof HTMLInputElement === "function" && value instanceof HTMLInputElement) {
        return true;
    }
    return isElementLike(value) && value.tagName === "INPUT";
}

export function isVideoElementLike(value: unknown): value is HTMLVideoElement {
    if (typeof HTMLVideoElement === "function" && value instanceof HTMLVideoElement) {
        return true;
    }
    return isElementLike(value) &&
        value.tagName === "VIDEO" &&
        typeof (value as { videoWidth?: unknown }).videoWidth === "number";
}

export function isWebGl2ContextLike(value: unknown): value is WebGL2RenderingContext {
    if (typeof WebGL2RenderingContext === "function" && value instanceof WebGL2RenderingContext) {
        return true;
    }
    return value != null &&
        typeof value === "object" &&
        typeof (value as { createVertexArray?: unknown }).createVertexArray === "function" &&
        typeof (value as { texStorage2D?: unknown }).texStorage2D === "function";
}

export function ownerDocumentOf(node: unknown): Document {
    const ownerDoc = (node as { ownerDocument?: Document | null } | null | undefined)?.ownerDocument;
    if (ownerDoc != null) {
        return ownerDoc;
    }
    if (isDocumentLike(node)) {
        return node;
    }
    if (isWindowLike(node)) {
        return node.document;
    }
    return globalThis.document;
}

export function ownerWindowOf(node: unknown): Window & typeof globalThis {
    const ownerDoc = (node as { ownerDocument?: Document | null } | null | undefined)?.ownerDocument;
    const view = ownerDoc?.defaultView ?? (isDocumentLike(node) ? node.defaultView : undefined);
    if (view != null) {
        return view;
    }
    if (isWindowLike(node)) {
        return node as Window & typeof globalThis;
    }
    const primary = (globalThis as { window?: Window & typeof globalThis }).window;
    return primary ?? (globalThis as Window & typeof globalThis);
}

export function isCrossWindowNode(node: unknown): boolean {
    if (node == null || typeof node !== "object") {
        return false;
    }
    const ownerDoc = (node as { ownerDocument?: Document | null }).ownerDocument;
    if (ownerDoc == null) {
        return false;
    }
    const view = ownerDoc.defaultView;
    return view != null && (view as unknown) !== globalThis;
}

export function getComputedStyleOf(element: Element): CSSStyleDeclaration {
    const win = ownerWindowOf(element);
    if (typeof win.getComputedStyle === "function") {
        return win.getComputedStyle(element);
    }
    return globalThis.getComputedStyle(element);
}

export function devicePixelRatioOf(node: unknown): number {
    const win = ownerWindowOf(node);
    const dpr = win.devicePixelRatio;
    if (Number.isFinite(dpr) && dpr > 0) {
        return dpr;
    }
    const fallback = (globalThis as { devicePixelRatio?: number }).devicePixelRatio;
    return typeof fallback === "number" && Number.isFinite(fallback) && fallback > 0 ? fallback : 1;
}

export function errorNameOf(error: unknown): string {
    if (error != null && typeof error === "object" && "name" in error) {
        const name = (error as { name?: unknown }).name;
        if (typeof name === "string") {
            return name;
        }
    }
    return "";
}

const CROSS_REALM_WEBGL_CTORS = [
    "WebGL2RenderingContext",
    "WebGLRenderingContext",
    "WebGLTexture",
    "WebGLBuffer",
    "WebGLRenderbuffer",
    "WebGLFramebuffer",
    "WebGLProgram",
    "WebGLShader",
    "WebGLUniformLocation",
    "WebGLVertexArrayObject"
] as const;

let crossRealmWebGlPatched = false;

/**
 * Installs `Symbol.hasInstance` hooks on the opener realm's WebGL constructors so
 * `wasm-bindgen` (`dyn_into::<WebGl2RenderingContext>()`, used by Vello WebGL2) and
 * Emscripten's GL runtime (`instanceof WebGLRenderingContext` / `WebGLTexture` / etc.)
 * recognize WebGL contexts and resources created inside `window.open()` child realms.
 */
export function installCrossRealmWebGlHasInstance(
    scope: Record<string, unknown> = globalThis as unknown as Record<string, unknown>
): void {
    const isGlobal = scope === (globalThis as unknown as Record<string, unknown>);
    if (isGlobal) {
        if (crossRealmWebGlPatched) {
            return;
        }
        crossRealmWebGlPatched = true;
    }
    const defaultHasInstance = Function.prototype[Symbol.hasInstance];
    for (const name of CROSS_REALM_WEBGL_CTORS) {
        const ctor = scope[name];
        if (typeof ctor !== "function") {
            continue;
        }
        const expectedTag = `[object ${name}]`;
        try {
            Object.defineProperty(ctor, Symbol.hasInstance, {
                configurable: true,
                value(candidate: unknown): boolean {
                    if (defaultHasInstance.call(ctor, candidate)) {
                        return true;
                    }
                    if (candidate == null || typeof candidate !== "object") {
                        return false;
                    }
                    return Object.prototype.toString.call(candidate) === expectedTag;
                }
            });
        } catch {
            // Frozen or non-extensible global constructor: degrade gracefully.
        }
    }
}
