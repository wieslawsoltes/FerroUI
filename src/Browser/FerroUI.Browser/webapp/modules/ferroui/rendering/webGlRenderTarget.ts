import { FerroExports } from "../ferroExports";
import { BrowserRenderingMode } from "./renderingMode";
import { WebRenderTarget } from "./webRenderTarget";
interface EmscriptenGlContext {
    handle: number;
}

interface EmscriptenGL {
    registerContext: (ctx: WebGLRenderingContext, attrs: WebGLContextAttributes) => number;
    currentContext?: EmscriptenGlContext;
    makeContextCurrent: (handle: number) => boolean;
    deleteContext?: (handle: number) => void;
}

function getGL(): EmscriptenGL {
    return FerroExports.runtime?.GL as EmscriptenGL;
}
export interface FrameGlContext {
    context: WebGLRenderingContext;
    generation: number;
    lost: boolean;
}

export class WebGlRenderTarget extends WebRenderTarget {
    public contextHandle?: number;
    public attrs: WebGLContextAttributes;
    public fboId?: number;
    public stencil?: number;
    public sample?: number;
    public depth?: number;
    private static _gl: EmscriptenGL | null = null;
    private static readonly frameContexts = new Map<number, FrameGlContext>();

    // `failIfMajorPerformanceCaveat` is not in the original, which always refuses such a context
    // (`BrowserPlatformOptions::fail_if_major_performance_caveat`).
    constructor(public canvas: HTMLCanvasElement | OffscreenCanvas, mode: BrowserRenderingMode,
        failIfMajorPerformanceCaveat = true) {
        // Skia only understands WebGL context wrapped in Emscripten.
        if (WebGlRenderTarget._gl == null) { WebGlRenderTarget._gl = getGL(); }
        if (!WebGlRenderTarget._gl) {
            throw new Error("Module.GL object wasn't initialized, WebGL can't be used.");
        }

        const attrs: WebGLContextAttributes | any =
            {
                alpha: true,
                depth: true,
                stencil: true,
                antialias: false,
                premultipliedAlpha: true,
                preserveDrawingBuffer: false,
                // A context with a major performance caveat (a software WebGL) is refused unless the
                // application allows it; the next rendering mode is tried then.
                failIfMajorPerformanceCaveat,
                // attrs used by Emscripten:
                majorVersion: mode === BrowserRenderingMode.WebGL1 ? 1 : 2,
                minorVersion: 0,
                enableExtensionsByDefault: 1,
                explicitSwapControl: 0
            };

        const context = (mode === BrowserRenderingMode.WebGL1
            ? canvas.getContext("webgl", attrs)
            : canvas.getContext("webgl2", attrs)) as WebGLRenderingContext;
        if (!context) {
            throw new Error("HTMLCanvasElement.getContext returned null.");
        }

        // Emscripten skips `WEBGL_debug_renderer_info` when `enableExtensionsByDefault` is set
        // (it filters out `*debug*` extensions), yet Skia / Emscripten's `glGetString` still
        // queries `UNMASKED_VENDOR_WEBGL` (0x9245) and `UNMASKED_RENDERER_WEBGL` (0x9246),
        // emitting two `WebGL: INVALID_ENUM: getParameter` console errors. Enable the extension
        // when supported; otherwise return `null` cleanly for those enums.
        const UNMASKED_VENDOR_WEBGL = 0x9245;
        const UNMASKED_RENDERER_WEBGL = 0x9246;
        let debugRendererInfo: unknown = null;
        if (typeof context.getExtension === "function") {
            try {
                debugRendererInfo = context.getExtension("WEBGL_debug_renderer_info");
            } catch {
                debugRendererInfo = null;
            }
        }
        if (debugRendererInfo == null && typeof context.getParameter === "function") {
            const rawGetParameter = context.getParameter.bind(context);
            context.getParameter = (pname: GLenum): any => {
                if (pname === UNMASKED_VENDOR_WEBGL || pname === UNMASKED_RENDERER_WEBGL) {
                    return null;
                }
                return rawGetParameter(pname);
            };
        }

        const handle = WebGlRenderTarget._gl.registerContext(context, attrs);
        (context as any).gl_handle = handle;
        super(canvas, "webgl");
        const frameContext: FrameGlContext = {
            context,
            generation: 1,
            lost: typeof context.isContextLost === "function" ? context.isContextLost() : false
        };
        WebGlRenderTarget.frameContexts.set(handle, frameContext);
        canvas.addEventListener("webglcontextlost", event => {
            event.preventDefault();
            frameContext.lost = true;
        });
        canvas.addEventListener("webglcontextrestored", () => {
            frameContext.lost = false;
            frameContext.generation++;
        });

        this.contextHandle = handle;
        this.fboId = context.getParameter(context.FRAMEBUFFER_BINDING)?.id ?? 0;
        this.stencil = context.getParameter(context.STENCIL_BITS);
        this.sample = context.getParameter(context.SAMPLES);
        this.depth = context.getParameter(context.DEPTH_BITS);
        this.attrs = attrs;
    }

    // Not in the original, where a context lives as long as the page. The context leaves the
    // table of Emscripten's GL object, which is what keeps a WebGL context alive after its view
    // is closed. Whatever drew with it (Skia's context) has been released before, with this
    // context current.
    public release(): void {
        super.release();
        const handle = this.contextHandle;
        this.contextHandle = undefined;
        if (handle != null) { WebGlRenderTarget.frameContexts.delete(handle); }
        if (handle != null) { WebGlRenderTarget._gl?.deleteContext?.(handle); }
    }

    public static getCurrentContext(): number {
        return WebGlRenderTarget._gl?.currentContext?.handle ?? 0;
    }

    public static makeContextCurrent(handle: number): boolean {
        if (WebGlRenderTarget._gl == null) { return false; }
        const ret = WebGlRenderTarget._gl.makeContextCurrent(handle);
        return handle === 0 || ret;
    }

    public static frameContext(handle: number): FrameGlContext | undefined {
        // The context of a canvas of this thread: of the page, or of the render worker, which takes
        // media frames transferred from the page (#601). Which route a producer uses is decided by
        // where the compositor's context lives (`renders_on_render_thread`).
        return WebGlRenderTarget.frameContexts.get(handle);
    }

    public static frameGeneration(handle: number): number {
        return WebGlRenderTarget.frameContext(handle)?.generation ?? 0;
    }

    public static contextLost(handle: number): boolean {
        const frameContext = WebGlRenderTarget.frameContexts.get(handle);
        return !frameContext || frameContext.lost;
    }
}
