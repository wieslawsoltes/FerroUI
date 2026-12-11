import { errorMessage, type DragGesture, type DragMessage, type DragOrigin, type DragUpdate, type PlacementResult } from './protocol';
import type { DesignerPanel } from './designerPanel';

export class DesignerDrag {
    private active?: DragGesture;
    private ending?: ReturnType<typeof setTimeout>;
    private expiry?: ReturnType<typeof setTimeout>;

    constructor(
        private readonly publish: (update: DragUpdate) => void,
        private readonly ownsImage: (origin: Extract<DragOrigin, { type: 'image' }>) => boolean,
        private readonly authorizeImage: (panel: DesignerPanel, origin: Extract<DragOrigin, { type: 'image' }>) => Promise<void>,
    ) {}

    async receive(panel: DesignerPanel, message: DragMessage,
        respond: (result: PlacementResult) => void = result => panel.post(result)): Promise<void> {
        if (message.type === 'beginDrag') {
            const gesture = message.gesture;
            if (!gesture || !/^[a-f0-9-]{36}$/.test(gesture.id) || !panel.canUse(gesture.frame)) return;
            if (!Number.isSafeInteger(gesture.pointerId) || typeof gesture.pointerType !== 'string') return;
            const origin = gesture.origin;
            const movable = (id: number) => panel.nodes.some(node => node.id === id && node.canMove);
            if (!origin || !(origin.type === 'asset' ? panel.assets.some(asset => asset.id === origin.control)
                : origin.type === 'image' ? this.ownsImage(origin)
                    : origin.type === 'node' && movable(origin.node))) return;
            clearTimeout(this.ending);
            clearTimeout(this.expiry);
            this.ending = undefined;
            // The Outline or canvas may still be displaying an earlier selection.
            const selection = panel.selectedIds;
            const accepted: DragGesture = origin.type === 'node' && selection.length > 1
                && selection.includes(origin.node) && selection.every(movable)
                ? { ...gesture, origin: { type: 'nodes', nodes: [...selection], anchor: origin.node, grab: origin.grab } } : gesture;
            this.active = accepted;
            this.expiry = setTimeout(() => this.clear(), 25_000);
            this.publish({ type: 'drag', gesture: accepted });
            return;
        }
        const gesture = this.active;
        if (!gesture || gesture.id !== message.id || gesture.frame.session !== panel.session) return;
        if (message.type === 'endDrag') {
            if (message.reason === 'cancel') {
                this.clear();
            } else {
                // A release and its drop can arrive on different webview message queues.
                this.ending ??= setTimeout(() => this.clear(), 250);
            }
            return;
        }
        const valid = panel.canUse(message.frame) && message.frame.token === gesture.frame.token;
        const placement = { origin: gesture.origin, target: message.target };
        if (message.type === 'drop') {
            this.clear();
            if (!valid) throw new Error('The design changed during the drag. Use the current view to retry.');
            if (gesture.origin.type === 'image') await this.authorizeImage(panel, gesture.origin);
            await panel.place(message.frame, placement);
        } else {
            const response = { type: 'placement', id: gesture.id, sequence: message.sequence } as const;
            try {
                if (!valid) throw new Error('The design changed during the drag. Use the current view to retry.');
                const hint = await panel.previewPlacement(message.frame, placement);
                if (this.active === gesture) respond({ ...response, hint });
            } catch (error) {
                if (this.active === gesture) respond({ ...response, error: errorMessage(error) });
            }
        }
    }

    clear(): void {
        clearTimeout(this.ending);
        clearTimeout(this.expiry);
        this.ending = this.expiry = undefined;
        const ended = this.active;
        this.active = undefined;
        if (ended) this.publish({ type: 'dragEnded', id: ended.id });
    }
}
