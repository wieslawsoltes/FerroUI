import type { DragMessage, DropTarget, FrameTarget, PlacementResult } from '../src/protocol';

type PreviewRequest = Extract<DragMessage, { type: 'previewDrop' }>;

/** Coalesce candidates per surface and keep late replies away from the latest target. */
export class DropPreview {
    private sequence = 0;
    private key?: string;
    private queued?: PreviewRequest;
    private inFlight?: PreviewRequest;
    private timer?: ReturnType<typeof setTimeout>;

    constructor(private readonly send: (request: PreviewRequest) => void) {}

    request(id: string, frame: FrameTarget, target: DropTarget, candidate: string): void {
        const key = `${id}:${frame.session}:${frame.token}:${candidate}`;
        if (key === this.key) return;
        this.key = key;
        this.queued = { type: 'previewDrop', id, frame, target, sequence: ++this.sequence };
        this.schedule();
    }

    accept(result: PlacementResult): boolean {
        if (result.id !== this.inFlight?.id || result.sequence !== this.inFlight.sequence) return false;
        this.inFlight = undefined;
        this.schedule();
        return result.sequence === this.sequence;
    }

    clear(): void {
        clearTimeout(this.timer);
        this.timer = this.queued = this.inFlight = undefined;
        this.key = undefined;
        this.sequence++;
    }

    private schedule(): void {
        if (this.timer !== undefined || this.inFlight || !this.queued) return;
        this.timer = setTimeout(() => {
            this.timer = undefined;
            const request = this.queued;
            if (!request) return;
            this.queued = undefined;
            this.inFlight = request;
            this.send(request);
        }, 55);
    }
}
