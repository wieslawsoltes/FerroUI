import type { FrameTarget, Point } from './protocol';

export const marqueeModes = ['replace', 'add', 'toggle', 'subtract'] as const;
export type MarqueeMode = typeof marqueeModes[number];

export interface MarqueeArea {
    start: Point;
    end: Point;
    mode: MarqueeMode;
}

export interface MarqueeRequest extends MarqueeArea {
    type: 'marquee';
    frame: FrameTarget;
    initial: number[];
}
