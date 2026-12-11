import type { AndroidBridge } from './androidBridge';

export async function inspectAndroidDevice(bridge: AndroidBridge, signal: AbortSignal) {
    signal.throwIfAborted();
    const { status, name } = bridge.device;
    switch (status) {
        case 'device': break;
        case 'unauthorized':
            return { status, detail: 'Unlock the Android device and approve the USB debugging prompt.' };
        case 'offline':
            return { status, detail: 'Reconnect the Android device and check its ADB connection.' };
        case 'no permissions':
            return { status, detail: 'Check the Android SDK USB permissions on the workspace host.' };
        default:
            return { status, detail: `Start Android normally. ADB reports ${status}.` };
    }
    try {
        const boot = await bridge.command(['shell', 'getprop', 'sys.boot_completed'], signal, 4000, 4096);
        return boot.trim() === '1' ? { status: 'ready', detail: 'ADB reached the booted Android device.' }
            : { status: 'booting', detail: 'Wait for Android to finish starting before using this device.' };
    } catch {
        signal.throwIfAborted();
        return { status: 'unreachable', detail: `ADB could not query ${name}. Check the device connection and try again.` };
    }
}

export async function requireAndroidReady(bridge: AndroidBridge, signal: AbortSignal): Promise<void> {
    const state = await inspectAndroidDevice(bridge, signal);
    if (state.status !== 'ready') throw new Error(state.detail);
}
