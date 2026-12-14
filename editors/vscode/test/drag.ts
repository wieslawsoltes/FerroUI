import { strict as assert } from 'node:assert';
import { randomUUID } from 'node:crypto';
import { setTimeout as delay } from 'node:timers/promises';
import type * as vscode from 'vscode';
import { DesignerDrag } from '../src/designerDrag';
import type { DesignerPanel } from '../src/designerPanel';
import { runEditorHistory } from '../src/editorHistory';
import type { DragGesture, DragOrigin, DragStartGesture, DropTarget } from '../src/protocol';
import { until } from './wait';

export async function verifyDrag(panel: DesignerPanel): Promise<void> {
    const original = panel.document.getText();
    let active: DragGesture | undefined;
    let retired: string | undefined;
    const drag = new DesignerDrag(update => {
        if (update.type === 'drag') active = update.gesture;
        else {
            retired = update.id;
            if (active?.id === update.id) active = undefined;
        }
    }, () => false, async () => {});
    const begin = async (origin: DragStartGesture['origin'], accepted: DragOrigin = origin) => {
        assert.notEqual(panel.currentToken, undefined);
        const frame = { session: panel.session, token: panel.currentToken! };
        const gesture = { id: randomUUID(), frame, origin, pointerId: 1, pointerType: 'mouse' };
        await drag.receive(panel, { type: 'beginDrag', gesture });
        assert.deepEqual(active, { ...gesture, origin: accepted });
        return gesture;
    };
    const drop = ({ id, frame }: DragGesture, target: DropTarget) =>
        drag.receive(panel, { type: 'drop', id, frame, target });
    const undo = async () => {
        await undoDrop(panel.document, original);
        return panel.waitForSnapshot(AbortSignal.timeout(15_000));
    };
    try {
        const snapshot = await panel.waitForSnapshot(AbortSignal.timeout(15_000));
        assert.ok(snapshot.image);
        const container = snapshot.nodes.find(node => node.label === 'StackPanel' && node.canInsert);
        assert.ok(container?.bounds);
        const bounds = container.bounds;
        const point = { type: 'canvas', x: bounds.x + bounds.width / 2, y: bounds.y + 2 } as const;
        const asset = { type: 'asset', control: 'TextBlock' } as const;

        const first = await begin(asset);
        assert.ok((await panel.previewPlacement(first.frame, { origin: first.origin, target: point })).bounds);
        await drag.receive(panel, { type: 'endDrag', id: first.id, reason: 'release' });
        await drop(first, point);
        const inserted = panel.document.getText();
        assert.match(inserted, /Text="Text"/);
        await drop(first, point);
        assert.equal(panel.document.getText(), inserted, 'A drag commits at most one source edit');

        const current = await undo();
        const save = current.nodes.find(node => node.name === 'saveButton');
        const title = current.nodes.find(node => node.properties.some(property => property.value === 'Workspace settings'));
        assert.ok(save?.canMove && title);
        await drop(await begin({ type: 'node', node: save.id }), { type: 'outline', node: title.id, position: 'before' });
        assert.ok(panel.document.getText().indexOf('saveButton') < panel.document.getText().indexOf('Workspace settings'));
        const restored = await undo();
        const firstControl = restored.nodes.find(node => node.properties.some(property => property.value === 'Workspace settings'));
        const secondControl = restored.nodes.find(node => node.name === 'saveButton');
        assert.ok(firstControl?.canMove && secondControl?.canMove && panel.currentToken !== undefined);
        const nodes = [firstControl.id, secondControl.id];
        await panel.selectNodes({ session: panel.session, token: panel.currentToken }, nodes);
        const grab = { x: 15, y: 25 };
        const group = await begin({ type: 'node', node: secondControl.id, grab },
            { type: 'nodes', nodes, anchor: secondControl.id, grab });
        await drag.receive(panel, { type: 'endDrag', id: group.id, reason: 'cancel' });

        const released = await begin(asset);
        await drag.receive(panel, { type: 'endDrag', id: released.id, reason: 'release' });
        await delay(170);
        await drag.receive(panel, { type: 'endDrag', id: released.id, reason: 'release' });
        await delay(130);
        assert.equal(active, undefined, 'Repeated release notifications do not extend a completed drag');
        assert.equal(retired, released.id, 'The release identifies the gesture that ended');
        await drop(released, point);
        assert.equal(panel.document.getText(), original);

        const cancelled = await begin(asset);
        await drag.receive(panel, { type: 'endDrag', id: cancelled.id, reason: 'cancel' });
        assert.equal(active, undefined, 'Explicit cancellation retires the gesture immediately');
        assert.equal(retired, cancelled.id);
        await drop(cancelled, point);
        assert.equal(panel.document.getText(), original);
    } finally {
        drag.clear();
    }
    console.log('VS Code drag placement hints, drops on canvas and Outline, cancellation and undo passed');
}

export async function verifyRsxImageDrag(panel: DesignerPanel): Promise<void> {
    const original = panel.document.getText();
    const snapshot = await panel.waitForSnapshot(AbortSignal.timeout(15_000));
    const parent = snapshot.nodes.find(node => node.label === 'StackPanel' && node.canInsert);
    const token = panel.currentToken;
    assert.ok(parent && token !== undefined);
    const origin = { type: 'image', source: 'Assets/Preview%20Image.png', asset: 'Assets/Preview Image.png' } as const;
    const frame = { session: panel.session, token };
    const gesture = { id: randomUUID(), frame, origin, pointerId: 2, pointerType: 'pen' };
    let active: DragGesture | undefined;
    const drag = new DesignerDrag(update => { active = update.type === 'drag' ? update.gesture : undefined; }, candidate => candidate === origin,
        async (_panel, asset) => { assert.equal(asset, origin); });
    try {
        await drag.receive(panel, { type: 'beginDrag', gesture });
        assert.equal(active, gesture);
        await drag.receive(panel, { type: 'drop', id: gesture.id, frame, target: { type: 'outline', node: parent.id, position: 'inside' } });
        assert.match(panel.document.getText(), /include_bytes!\("Assets\/Preview Image\.png"\)/);
        assert.equal(active, undefined);
        await undoDrop(panel.document, original);
    } finally { drag.clear(); }
    console.log('VS Code accepted an authorized RSX raster drag and undid its embedded image insertion');
}

async function undoDrop(document: vscode.TextDocument, original: string): Promise<void> {
    const version = document.version;
    await runEditorHistory(document, 'undo', () => assert.equal(document.version, version), AbortSignal.timeout(5000));
    await until(() => document.version !== version);
    assert.equal(document.getText(), original);
}
