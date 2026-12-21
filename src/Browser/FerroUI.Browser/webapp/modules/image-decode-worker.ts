// The worker that decodes images for the framework (#1908), off the thread of the page.
//
// A request carries the encoded bytes (transferred), the decode size (0 for the image's own) and
// the resize quality. The image is decoded with createImageBitmap, resized by the browser when a
// decode size is given (resizeWidth, resizeHeight; one of them keeps the aspect ratio), or with
// ImageDecoder where createImageBitmap is missing, then drawn into an OffscreenCanvas whose pixels
// (RGBA, not premultiplied) are transferred back.

type Quality = "pixelated" | "low" | "medium" | "high";

interface DecodeRequest {
    id: number;
    bytes: ArrayBuffer;
    width: number;
    height: number;
    quality: Quality;
}

interface DecodedSource {
    image: CanvasImageSource;
    width: number;
    height: number;
    // Whether the browser already decoded to the decode size.
    resized: boolean;
    close: () => void;
}

const scope = self as unknown as {
    onmessage: ((event: MessageEvent<DecodeRequest>) => void) | null;
    postMessage: (message: unknown, transfer?: Transferable[]) => void;
};

function notSupported(message: string): DOMException {
    return new DOMException(message, "NotSupportedError");
}

// The MIME type of the encoded image, from its first bytes, for ImageDecoder.
export function sniffType(bytes: Uint8Array): string | undefined {
    const starts = (...signature: number[]) => signature.every((value, index) => bytes[index] === value);
    if (starts(0x89, 0x50, 0x4e, 0x47)) { return "image/png"; }
    if (starts(0xff, 0xd8, 0xff)) { return "image/jpeg"; }
    if (starts(0x47, 0x49, 0x46, 0x38)) { return "image/gif"; }
    if (starts(0x42, 0x4d)) { return "image/bmp"; }
    if (starts(0x52, 0x49, 0x46, 0x46) && bytes[8] === 0x57 && bytes[9] === 0x45 && bytes[10] === 0x42 && bytes[11] === 0x50) {
        return "image/webp";
    }
    if (bytes[4] === 0x66 && bytes[5] === 0x74 && bytes[6] === 0x79 && bytes[7] === 0x70) {
        const brand = String.fromCharCode(bytes[8], bytes[9], bytes[10], bytes[11]);
        if (brand === "avif" || brand === "avis") { return "image/avif"; }
    }
    if (starts(0x00, 0x00, 0x01, 0x00)) { return "image/x-icon"; }
    return undefined;
}

// The size the pixels are drawn at: both sizes exactly, one of them with the aspect ratio kept, or
// the image's own.
export function targetSize(naturalWidth: number, naturalHeight: number, width: number, height: number): [number, number] {
    if (width > 0 && height > 0) {
        return [width, height];
    }
    if (width > 0) {
        return [width, Math.max(1, Math.round(naturalHeight * width / naturalWidth))];
    }
    if (height > 0) {
        return [Math.max(1, Math.round(naturalWidth * height / naturalHeight)), height];
    }
    return [naturalWidth, naturalHeight];
}

async function decodeSource(request: DecodeRequest): Promise<DecodedSource> {
    const { bytes, width, height, quality } = request;
    if (typeof createImageBitmap === "function") {
        const blob = new Blob([bytes]);
        const options: ImageBitmapOptions = { imageOrientation: "from-image", premultiplyAlpha: "none" };
        const resize = width > 0 || height > 0;
        if (resize) {
            if (width > 0) { options.resizeWidth = width; }
            if (height > 0) { options.resizeHeight = height; }
            options.resizeQuality = quality;
            try {
                const bitmap = await createImageBitmap(blob, options);
                return { image: bitmap, width: bitmap.width, height: bitmap.height, resized: true, close: () => bitmap.close() };
            } catch {
                // A browser that refuses the resize options: decoded at its own size, resized when drawn.
                delete options.resizeWidth;
                delete options.resizeHeight;
                delete options.resizeQuality;
            }
        }
        const bitmap = await createImageBitmap(blob, options);
        return { image: bitmap, width: bitmap.width, height: bitmap.height, resized: false, close: () => bitmap.close() };
    }
    const Decoder = (self as unknown as { ImageDecoder?: any }).ImageDecoder;
    if (Decoder !== undefined) {
        const type = sniffType(new Uint8Array(bytes));
        if (type === undefined || !(await Decoder.isTypeSupported(type))) {
            throw notSupported("The image type is not supported by ImageDecoder");
        }
        const decoder = new Decoder({ data: bytes, type, preferAnimation: false });
        try {
            const { image } = await decoder.decode({ frameIndex: 0 });
            return { image, width: image.displayWidth, height: image.displayHeight, resized: false, close: () => image.close() };
        } finally {
            decoder.close();
        }
    }
    throw notSupported("Neither createImageBitmap nor ImageDecoder is available in workers");
}

async function decode(request: DecodeRequest): Promise<{ pixels: ArrayBuffer; width: number; height: number }> {
    if (typeof OffscreenCanvas === "undefined") {
        throw notSupported("OffscreenCanvas is not available in workers");
    }
    const source = await decodeSource(request);
    try {
        const [width, height] = source.resized
            ? [source.width, source.height]
            : targetSize(source.width, source.height, request.width, request.height);
        const canvas = new OffscreenCanvas(width, height);
        const context = canvas.getContext("2d", { willReadFrequently: true });
        if (context === null) {
            throw notSupported("The canvas of the decoded image could not be created");
        }
        context.imageSmoothingEnabled = request.quality !== "pixelated";
        context.imageSmoothingQuality = request.quality === "pixelated" ? "low" : request.quality;
        context.drawImage(source.image, 0, 0, width, height);
        const data = context.getImageData(0, 0, width, height);
        return { pixels: data.data.buffer as ArrayBuffer, width, height };
    } finally {
        source.close();
    }
}

scope.onmessage = (event: MessageEvent<DecodeRequest>) => {
    const request = event.data;
    decode(request).then(
        ({ pixels, width, height }) => scope.postMessage({ id: request.id, width, height, pixels }, [pixels]),
        (reason: unknown) => {
            const error = reason instanceof Error || reason instanceof DOMException
                ? { name: reason.name, message: reason.message }
                : { name: "", message: String(reason) };
            scope.postMessage({ id: request.id, errorName: error.name, errorMessage: error.message });
        });
};
