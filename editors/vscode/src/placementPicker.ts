import * as vscode from 'vscode';
import type { DesignerPanel } from './designerPanel';
import type { DropLanding, PlacementParticipant } from './dropLandingProtocol';
import type { DragOrigin, FrameTarget, OutlineNode, OutlinePosition, Placement } from './protocol';

const positions: readonly OutlinePosition[] = ['before', 'inside', 'after'];

export async function choosePlacement(panel: DesignerPanel, frame: FrameTarget, origin: DragOrigin, title: string,
    chooseTarget = false): Promise<Placement | undefined> {
    const selected = () => panel.selectedNode ?? panel.nodes[0];
    const anchor = chooseTarget ? await chooseDestination(panel.nodes, origin, title) : selected();
    if (chooseTarget && !anchor) return undefined;
    if (!anchor) throw new Error('Select an authored control for placement.');
    const label = nodeLabel(anchor);
    const checkTarget = () => {
        if (!panel.canUse(frame) || (!chooseTarget && selected()?.id !== anchor.id)) {
            throw new Error('The selected target changed. Choose placement again.');
        }
    };
    checkTarget();
    const results = await Promise.allSettled(positions.map(async position => {
        const placement: Placement = { origin, target: { type: 'outline', node: anchor.id, position } };
        const hint = await panel.previewPlacement(frame, placement);
        const prefix = position[0].toUpperCase() + position.slice(1);
        return { label: `${prefix} ${label}`, description: hint.description, detail: landingDetail(hint.landing), placement };
    }));
    checkTarget();
    const options = results.flatMap(result => result.status === 'fulfilled' ? [result.value] : []);
    if (!options.length) throw new Error(`Choose a control that accepts placement near ${label}.`);
    const item = await vscode.window.showQuickPick(options, { title: `Place ${title}`, matchOnDescription: true, matchOnDetail: true });
    if (item) checkTarget();
    return item?.placement;
}

function landingDetail(landing?: DropLanding): string | undefined {
    if (!landing) return;
    const label = (item: PlacementParticipant) => item.name ?? item.type;
    const path = landing.path.map(label).join(' › ');
    const boundary = landing.after ? `Before ${label(landing.after)}`
        : landing.before ? `After ${label(landing.before)}` : undefined;
    return [path, boundary].filter(Boolean).join(' · ');
}

async function chooseDestination(nodes: readonly OutlineNode[], origin: DragOrigin, title: string): Promise<OutlineNode | undefined> {
    const moving = new Set(origin.type === 'nodes' ? origin.nodes : origin.type === 'node' ? [origin.node] : []);
    const byId = new Map(nodes.map(node => [node.id, node]));
    const destinations = nodes.flatMap(node => {
        if (!node.canInsert && !node.canMove) return [];
        const parents: string[] = [];
        for (let current: OutlineNode | undefined = node; current; current = current.parent === null ? undefined : byId.get(current.parent)) {
            if (moving.has(current.id)) return [];
            if (current !== node) parents.push(nodeLabel(current));
        }
        const path = parents.reverse().join(' › ');
        const location = `Line ${node.range.start.line + 1}`;
        return [{ label: nodeLabel(node), description: path ? `${path} · ${location}` : location, node }];
    });
    if (!destinations.length) throw new Error('There are no authored destinations for this placement.');
    const item = await vscode.window.showQuickPick(destinations, {
        title: `Choose destination for ${title}`, placeHolder: 'Search the source hierarchy', matchOnDescription: true,
    });
    return item?.node;
}

function nodeLabel(node: OutlineNode): string { return node.name ?? node.label; }
