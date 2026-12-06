import type { Bounds } from './protocol';

export interface PlacementParticipant {
    node?: number;
    type: string;
    name?: string;
}

interface LandingNode extends PlacementParticipant {
    node: number;
}

interface LandingNeighbor extends LandingNode {
    bounds?: Bounds;
}

export interface DropLanding {
    owner: number;
    container: number;
    index?: number;
    path: LandingNode[];
    items: PlacementParticipant[];
    before?: LandingNeighbor;
    after?: LandingNeighbor;
    ownerBounds?: Bounds;
}
