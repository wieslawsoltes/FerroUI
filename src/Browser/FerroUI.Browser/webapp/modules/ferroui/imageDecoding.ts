import { FerroExports } from "./ferroExports";

// Decoding of images off the thread of the page (#1908): the bytes go to one worker
// (image-decode-worker.js, started on the first image), which decodes them with createImageBitmap
// or ImageDecoder and answers with the pixels (RGBA, not premultiplied). `decode` answers with a
// promise the framework awaits through CompletionHelper; it is rejected with NotSupportedError
// when the browser cannot decode in a worker, and the framework then decodes on its own.

export interface DecodedPixels {
    width: number;
    height: number;
    pixels: Uint8Array;
}

interface Pending {
    resolve: (decoded: DecodedPixels) => void;
    reject: (error: DOMException) => void;
}

export class ImageDecoding {
    private static worker?: Worker;
    private static unavailable = false;
    private static next = 0;
    private static readonly pending = new Map<number, Pending>();

    private static ensureWorker(): Worker | undefined {
        if (ImageDecoding.worker !== undefined || ImageDecoding.unavailable) {
            return ImageDecoding.worker;
        }
        if (typeof Worker === "undefined") {
            ImageDecoding.unavailable = true;
            return undefined;
        }
        try {
            const worker = new Worker(new URL("./image-decode-worker.js", import.meta.url), { type: "module" });
            worker.onmessage = (event: MessageEvent) => ImageDecoding.answer(event.data);
            worker.onerror = () => ImageDecoding.fail("The image decoder worker failed");
            worker.onmessageerror = () => ImageDecoding.fail("The image decoder worker sent an invalid answer");
            ImageDecoding.worker = worker;
            return worker;
        } catch {
            ImageDecoding.unavailable = true;
            return undefined;
        }
    }

    private static answer(data: { id: number; width?: number; height?: number; pixels?: ArrayBuffer; errorName?: string; errorMessage?: string }): void {
        const pending = ImageDecoding.pending.get(data.id);
        if (pending === undefined) {
            return;
        }
        ImageDecoding.pending.delete(data.id);
        if (data.pixels !== undefined && data.width !== undefined && data.height !== undefined) {
            pending.resolve({ width: data.width, height: data.height, pixels: new Uint8Array(data.pixels) });
        } else {
            pending.reject(new DOMException(data.errorMessage ?? "The image was not decoded", data.errorName ?? "EncodingError"));
        }
    }

    // The worker is gone: every request waiting fails, and later images are decoded by the framework.
    private static fail(message: string): void {
        ImageDecoding.worker?.terminate();
        ImageDecoding.worker = undefined;
        ImageDecoding.unavailable = true;
        const waiting = [...ImageDecoding.pending.values()];
        ImageDecoding.pending.clear();
        for (const pending of waiting) {
            pending.reject(new DOMException(message, "NotSupportedError"));
        }
    }

    // Decodes the `length` bytes at `pointer` of the module memory, copied before this returns, to
    // `width` and `height` (0 for the image's own size).
    public static async decode(pointer: number, length: number, width: number, height: number, quality: string): Promise<DecodedPixels> {
        const bytes = FerroExports.heapU8().slice(pointer, pointer + length);
        const worker = ImageDecoding.ensureWorker();
        if (worker === undefined) {
            return await Promise.reject(new DOMException("Images cannot be decoded in a worker", "NotSupportedError"));
        }
        return await new Promise<DecodedPixels>((resolve, reject) => {
            const id = ++ImageDecoding.next;
            ImageDecoding.pending.set(id, { resolve, reject });
            worker.postMessage({ id, bytes: bytes.buffer, width, height, quality }, [bytes.buffer]);
        });
    }

    public static width(decoded: DecodedPixels): number {
        return decoded.width;
    }

    public static height(decoded: DecodedPixels): number {
        return decoded.height;
    }

    public static pixelsLength(decoded: DecodedPixels): number {
        return decoded.pixels.length;
    }

    // Copies the pixels into the module memory at `pointer`, where the framework reserved
    // `pixelsLength` bytes.
    public static copyPixels(decoded: DecodedPixels, pointer: number): void {
        FerroExports.heapU8().set(decoded.pixels, pointer);
    }
}
