import type { IosDevice, IosDeviceBridge } from './iosDeviceBridge';

type Unavailable = Exclude<IosDevice['status'], 'ready' | 'connectable'>;
type Readiness = { status: 'ready'; detail: string; installed: boolean; running: boolean }
    | { status: Unavailable | 'unreachable'; detail: string };

const unavailable: Record<Unavailable, string> = {
    unpaired: 'Pair this iPhone or iPad in Xcode.',
    developerMode: 'Enable Developer Mode on this iPhone or iPad.',
    unavailable: 'Connect and unlock this iPhone or iPad and check its connection in Xcode.',
};

export function iosDeviceRoute(device: IosDevice): { status: Unavailable; detail: string } | undefined {
    const { status } = device;
    if (status !== 'ready' && status !== 'connectable') return { status, detail: unavailable[status] };
}

export function describeIosDevice({ id, name, system, status }: IosDevice) { return { id, name, system, status }; }

export async function inspectIosDeviceApp(bridge: IosDeviceBridge, device: IosDevice, bundleId: string, signal: AbortSignal): Promise<Readiness> {
    signal.throwIfAborted();
    const blocked = iosDeviceRoute(device);
    if (blocked) return blocked;
    try {
        const { installed, processes } = await bridge.appState(device, bundleId, signal);
        return { status: 'ready', detail: 'Xcode reached the selected device.', installed, running: processes.length > 0 };
    } catch (error) {
        signal.throwIfAborted();
        return { status: 'unreachable', detail: error instanceof Error ? error.message : String(error) };
    }
}
