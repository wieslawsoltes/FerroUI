import { FerroExports } from "../ferroExports";
import { ownerWindowOf } from "../realm";
import { WebRenderTarget } from "./webRenderTarget";

export class SoftwareRenderTarget extends WebRenderTarget {
    private readonly context: CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D;
    constructor(canvas: HTMLCanvasElement | OffscreenCanvas) {
        // The type is stated: the checker resolves getContext on the union of the canvas types
        // differently depending on the order in which it meets the types of the program (the
        // linter's program does not need the assertion, the type check of the service worker's does).
        // eslint-disable-next-line @typescript-eslint/no-unnecessary-type-assertion
        const context = canvas.getContext("2d", {
            alpha: true
        }) as CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D | null;
        if (!context) {
            throw new Error("HTMLCanvasElement.getContext(2d) returned null.");
        }

        super(canvas, "software");
        this.context = context;
    }

    private static readonly INV_ALPHA: Float64Array = (() => {
        const table = new Float64Array(256);
        for (let a = 1; a < 255; a++) {
            table[a] = 255 / a;
        }
        return table;
    })();

    // The pixels as the canvas wants them. Kept between frames; replaced when the size changes.
    private straight?: Uint8ClampedArray<ArrayBuffer>;
    private imageData?: ImageData;
    private imageWidth = 0;
    private imageHeight = 0;

    public putPixelData(pointer: number, length: number, width: number, height: number): void {
        // The view is fetched per call: the buffer of the module memory is replaced when it grows.
        // In a module with threads it is over shared memory, which ImageData refuses: the pixels
        // reach the canvas through `straight`, an ordinary array.
        const source = FerroExports.heapU8().subarray(pointer, pointer + length);

        if (this.straight?.length !== length || this.imageWidth !== width || this.imageHeight !== height || this.imageData === undefined) {
            this.straight = new Uint8ClampedArray(new ArrayBuffer(length));
            const ownerWin = "ownerDocument" in this.canvas ? ownerWindowOf(this.canvas) : globalThis;
            const ImageDataCtor = ownerWin.ImageData ?? ImageData;
            this.imageData = new ImageDataCtor(this.straight, width, height);
            this.imageWidth = width;
            this.imageHeight = height;
        }

        SoftwareRenderTarget.unpremultiply(source, this.straight);

        (this.context).putImageData(this.imageData, 0, 0);
    }

    // The framework renders with premultiplied alpha; putImageData expects straight alpha.
    // Opaque and fully transparent pixels, nearly all of a frame, are bulk-copied via `target.set`
    // and skipped 4 bytes at a time via a Uint32Array scan.
    public static unpremultiply(source: Uint8Array, target: Uint8ClampedArray): void {
        const length = source.length;
        target.set(source);
        const inv = SoftwareRenderTarget.INV_ALPHA;
        if ((target.byteOffset & 3) === 0 && (length & 3) === 0) {
            const words = new Uint32Array(target.buffer, target.byteOffset, length >>> 2);
            for (let i = 0, n = words.length; i < n; i++) {
                const alpha = words[i] >>> 24;
                if (alpha !== 255 && alpha !== 0) {
                    const scale = inv[alpha];
                    const base = i << 2;
                    // Clamped and rounded by the target array.
                    target[base] = source[base] * scale;
                    target[base + 1] = source[base + 1] * scale;
                    target[base + 2] = source[base + 2] * scale;
                }
            }
            return;
        }
        for (let i = 0; i < length; i += 4) {
            const alpha = source[i + 3];
            if (alpha !== 255 && alpha !== 0) {
                const scale = inv[alpha];
                target[i] = source[i] * scale;
                target[i + 1] = source[i + 1] * scale;
                target[i + 2] = source[i + 2] * scale;
            }
        }
    }

    public static staticPutPixelData(target: SoftwareRenderTarget, pointer: number, length: number, width: number, height: number): void {
        target.putPixelData(pointer, length, width, height);
    }
}
