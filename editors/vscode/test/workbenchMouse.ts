import { strict as assert } from 'node:assert';
import type { Frame, Locator, Mouse, Page } from 'playwright-core';

interface Point { x: number; y: number }
type PointerEventKind = 'pointerdown' | 'pointermove';
interface PointerSample extends Point { target: string; buttons: number; trusted: boolean }
interface PointerObserver { controller: AbortController; count: number; held: boolean; last?: PointerSample }
type ObservedWindow = Window & { ferrouiTestPointers?: Partial<Record<PointerEventKind, PointerObserver>> };

export type WorkbenchPointer = Pick<Mouse, 'move' | 'down' | 'up'> & { escape(): Promise<void> };

export function rendererPointer(page: Page): WorkbenchPointer {
    return {
        move: (x, y, options) => page.mouse.move(x, y, options),
        down: () => page.mouse.down(),
        up: () => page.mouse.up(),
        escape: () => page.keyboard.press('Escape'),
    };
}

export async function point(locator: Locator, x = .5, y = .5): Promise<Point> {
    await locator.scrollIntoViewIfNeeded({ timeout: 6_000 });
    const bounds = await locator.boundingBox();
    assert.ok(bounds, 'Find the displayed bounds of ' + locator);
    return { x: bounds.x + bounds.width * x, y: bounds.y + bounds.height * y };
}

async function observe(frame: Frame, type: PointerEventKind): Promise<void> {
    await frame.evaluate(type => {
        const scope = window as ObservedWindow;
        const observers = scope.ferrouiTestPointers ??= {};
        observers[type]?.controller.abort();
        const observer: PointerObserver = { controller: new AbortController(), count: 0, held: false };
        observers[type] = observer;
        window.addEventListener(type, event => {
            observer.count++;
            observer.held ||= event.isTrusted && (event.buttons & 1) !== 0;
            observer.last = {
                x: event.clientX, y: event.clientY, buttons: event.buttons, trusted: event.isTrusted,
                target: event.target instanceof Element ? event.target.id || event.target.localName : '',
            };
        }, { capture: true, signal: observer.controller.signal });
    }, type);
}

async function stopObserving(frame: Frame, type: PointerEventKind) {
    return frame.evaluate(type => {
        const observers = (window as ObservedWindow).ferrouiTestPointers;
        const observer = observers?.[type];
        observer?.controller.abort();
        if (observers) delete observers[type];
        const hint = document.querySelector<HTMLElement>('#drop-hint');
        return { count: observer?.count ?? 0, held: observer?.held ?? false, last: observer?.last,
            viewport: { width: innerWidth, height: innerHeight }, visibility: document.visibilityState,
            preview: document.querySelector('#artboard')?.getAttribute('class'), hint: hint?.dataset.state };
    }, type).catch(() => undefined);
}

export async function observeEscape(frame: Frame) {
    const probe = await frame.evaluateHandle(() => {
        const controller = new AbortController();
        const receipt = { count: 0, last: undefined as { target: string; trusted: boolean } | undefined };
        window.addEventListener('keydown', event => {
            if (event.key !== 'Escape') return;
            receipt.count++;
            receipt.last = {
                target: event.target instanceof Element ? event.target.id || event.target.localName : '',
                trusted: event.isTrusted,
            };
        }, { capture: true, signal: controller.signal });
        return { controller, receipt };
    }).catch(() => undefined);
    return async () => {
        if (!probe) return null;
        try {
            return await probe.evaluate(({ controller, receipt }) => {
                controller.abort();
                return receipt;
            }).catch(() => null);
        } finally { await probe.dispose().catch(() => {}); }
    };
}

interface DragOptions { route: string; cancel?: boolean; hold?: () => Promise<void> }

export async function drag(pointer: WorkbenchPointer, origin: () => Promise<Point>, target: () => Promise<Point>,
    source: Frame, destination: Frame, marker: Locator, { route, cancel, hold }: DragOptions): Promise<void> {
    const collect = () => {
        const sourceMotion = stopObserving(source, 'pointermove');
        return Promise.all([stopObserving(source, 'pointerdown'), sourceMotion,
            source === destination ? sourceMotion : stopObserving(destination, 'pointermove')]);
    };
    let receipts: Awaited<ReturnType<typeof collect>> | undefined;
    let phase = 'preparing the source press';
    let pressed = false;
    let failed = false;
    let from: Point | undefined;
    let landing: Point | undefined;
    try {
        await Promise.all([observe(source, 'pointerdown'), observe(source, 'pointermove'),
            ...(source === destination ? [] : [observe(destination, 'pointermove')])]);
        from = await origin();
        await pointer.move(from.x, from.y);
        pressed = true;
        await pointer.down();
        phase = 'starting the source drag';
        await pointer.move(from.x + 7, from.y);
        await source.locator('body.drag-source').waitFor({ state: 'attached', timeout: 5_000 });
        phase = 'moving into the destination';
        landing = await target();
        await pointer.move(landing.x, landing.y, { steps: 8 });
        phase = 'waiting for the placement marker';
        try { await marker.waitFor({ state: 'visible', timeout: 2_000 }); }
        catch {
            // Scrolling a compact dock can shift the landing row after the source takes focus.
            const settled = await target();
            landing = { x: settled.x + 1, y: settled.y };
            await pointer.move(landing.x, landing.y);
            await marker.waitFor({ state: 'visible', timeout: 6_000 });
        }
        phase = 'checking the received mouse input';
        receipts = await collect();
        assert.ok(receipts[0]?.held, 'The source received a trusted mouse press.');
        assert.ok(receipts[2]?.held, 'The landing view received motion with the mouse button held.');
        phase = 'checking the held gesture';
        await hold?.();
        if (cancel) {
            phase = 'cancelling with Escape';
            await pointer.escape();
        }
    } catch (error) {
        failed = true;
        const [sourceInput, sourceMotion, destinationInput] = receipts ?? await collect();
        throw new Error(`${route} failed while ${phase}.\n${JSON.stringify({ from, landing, sourceInput, sourceMotion, destinationInput })}\n${String(error)}`,
            { cause: error });
    } finally {
        if (failed && pressed) await pointer.escape().catch(error => console.error(`${route} cleanup could not cancel the drag. ${String(error)}`));
        if (pressed) await pointer.up().catch(error => {
            const message = `${route} failed while releasing the mouse button. ${String(error)}`;
            if (!failed) throw new Error(message, { cause: error });
            console.error(message);
        });
    }
}
