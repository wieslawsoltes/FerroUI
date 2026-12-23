import type { Bounds, FrameTarget } from './protocol';

export interface ScrollLayoutAxis {
    axis: 'horizontal' | 'vertical';
    viewport: number;
    extent: number;
    offset: number;
    overflow: number;
    visibleFraction: number;
    startFraction: number;
    policy: 'Disabled' | 'Auto' | 'Hidden' | 'Visible';
}

export interface ScrollLayoutModel {
    node: number;
    owner: number;
    name?: string;
    units: 'pixels' | 'logical' | 'native';
    viewportBounds?: Bounds;
    axes: ScrollLayoutAxis[];
}

export interface ScrollLayoutRequest {
    type: 'scrollLayout';
    frame: FrameTarget;
    selection: number[];
    request: number;
}

export interface ScrollLayoutResponse {
    type: 'scrollLayoutResult';
    request: number;
    model?: ScrollLayoutModel | null;
    error?: string;
}
