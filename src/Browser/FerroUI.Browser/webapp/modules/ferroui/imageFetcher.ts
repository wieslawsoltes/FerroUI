import { FerroExports } from "./ferroExports";

// The fetcher of http and https images (#1906): fetch() with an AbortController.
//
// The framework starts a request with `start`, then waits with `wait` for news: a promise that
// settles when a chunk of the body arrives, when the request ends, or after the heartbeat, so that
// the framework notices a cancelled image while the server has not answered yet. It reads what
// arrived (`received`, `total`, `status`, `state`), copies the body into the module memory once
// the request is complete (`bodyLength`, `copyBody`) and stops a request it no longer wants with
// `abort`. No function of the framework is passed to the page.
//
// fetch() follows the rules of the page: an image of another origin needs the CORS headers of its
// server, unlike an <img> element, which may show an image it cannot read.

// The state of a request: running, complete (the body is read; `status` tells whether it is the
// image) and failed (the network failed, or the request was aborted).
const RUNNING = 0;
const COMPLETE = 1;
const FAILED = 2;

export interface ImageFetchRequest {
    readonly controller: AbortController;
    received: number;
    // The length the response declares, -1 while unknown.
    total: number;
    // The HTTP status, 0 until the response arrives.
    status: number;
    state: number;
    errorName: string;
    errorMessage: string;
    chunks: Uint8Array[];
    // Whether something happened since the last `wait`.
    changed: boolean;
    notify?: () => void;
}

export class ImageFetcher {
    public static start(url: string): ImageFetchRequest {
        const request: ImageFetchRequest = {
            controller: new AbortController(),
            received: 0,
            total: -1,
            status: 0,
            state: RUNNING,
            errorName: "",
            errorMessage: "",
            chunks: [],
            changed: false
        };
        void ImageFetcher.run(url, request);
        return request;
    }

    private static async run(url: string, request: ImageFetchRequest): Promise<void> {
        try {
            const response = await fetch(url, { signal: request.controller.signal, credentials: "same-origin" });
            request.status = response.status;
            const length = response.headers.get("Content-Length");
            if (length !== null && /^\d+$/.test(length.trim())) {
                request.total = Number(length.trim());
            }
            if (!response.ok) {
                // The status is the outcome; the body of an error page is not an image.
                await response.body?.cancel().catch(() => undefined);
                ImageFetcher.finish(request, COMPLETE);
                return;
            }
            ImageFetcher.changed(request);
            const reader = response.body?.getReader();
            if (reader === undefined) {
                // A browser without streamed bodies.
                ImageFetcher.append(request, new Uint8Array(await response.arrayBuffer()));
            } else {
                for (;;) {
                    const { done, value } = await reader.read();
                    if (done) {
                        break;
                    }
                    if (value !== undefined && value.length > 0) {
                        ImageFetcher.append(request, value);
                    }
                }
            }
            ImageFetcher.finish(request, COMPLETE);
        } catch (reason: unknown) {
            request.chunks = [];
            if (reason instanceof Error || reason instanceof DOMException) {
                request.errorName = reason.name;
                request.errorMessage = reason.message;
            } else {
                request.errorName = "";
                request.errorMessage = String(reason);
            }
            ImageFetcher.finish(request, FAILED);
        }
    }

    private static append(request: ImageFetchRequest, chunk: Uint8Array): void {
        request.chunks.push(chunk);
        request.received += chunk.length;
        ImageFetcher.changed(request);
    }

    private static finish(request: ImageFetchRequest, state: number): void {
        request.state = state;
        ImageFetcher.changed(request);
    }

    private static changed(request: ImageFetchRequest): void {
        request.changed = true;
        const notify = request.notify;
        request.notify = undefined;
        notify?.();
    }

    // Settles when something happened since the last call, or after `heartbeatMs`. Never rejects.
    public static async wait(request: ImageFetchRequest, heartbeatMs: number): Promise<void> {
        return await new Promise<void>((resolve) => {
            if (request.changed || request.state !== RUNNING) {
                request.changed = false;
                resolve();
                return;
            }
            const timer = setTimeout(() => {
                request.notify = undefined;
                resolve();
            }, heartbeatMs);
            request.notify = () => {
                clearTimeout(timer);
                request.changed = false;
                resolve();
            };
        });
    }

    public static state(request: ImageFetchRequest): number {
        return request.state;
    }

    public static status(request: ImageFetchRequest): number {
        return request.status;
    }

    public static received(request: ImageFetchRequest): number {
        return request.received;
    }

    public static total(request: ImageFetchRequest): number {
        return request.total;
    }

    public static errorName(request: ImageFetchRequest): string {
        return request.errorName;
    }

    public static errorMessage(request: ImageFetchRequest): string {
        return request.errorMessage;
    }

    // The length of the body read so far.
    public static bodyLength(request: ImageFetchRequest): number {
        return request.received;
    }

    // Copies the body into the module memory at `pointer`, where the framework reserved
    // `bodyLength` bytes, and lets go of the chunks.
    public static copyBody(request: ImageFetchRequest, pointer: number): void {
        const heap = FerroExports.heapU8();
        let offset = pointer;
        for (const chunk of request.chunks) {
            heap.set(chunk, offset);
            offset += chunk.length;
        }
        request.chunks = [];
    }

    // Stops a request the framework no longer wants. The chunks read so far are dropped.
    public static abort(request: ImageFetchRequest): void {
        request.notify = undefined;
        request.chunks = [];
        if (request.state === RUNNING) {
            request.controller.abort();
        }
    }
}
