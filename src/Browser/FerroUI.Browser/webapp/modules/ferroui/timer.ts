import { FerroExports } from "./ferroExports";

export class TimerHelper {
    private static active = false;
    private static rafId = 0;

    private static readonly render = (time: number): void => {
        TimerHelper.rafId = 0;
        if (!TimerHelper.active) {
            return;
        }
        FerroExports.TimerHelper?.JsExportOnAnimationFrame(time);
        if (TimerHelper.active && TimerHelper.rafId === 0) {
            TimerHelper.rafId = self.requestAnimationFrame(TimerHelper.render);
        }
    };

    public static runAnimationFrames(): void {
        TimerHelper.setAnimationFramesActive(true);
    }

    // Not in the original: allows `BrowserRenderTimer` to pause `requestAnimationFrame`
    // when `DefaultRenderLoop` enters idle sleep and re-arm it on the next wakeup.
    public static setAnimationFramesActive(active: boolean): void {
        TimerHelper.active = active;
        if (active) {
            if (TimerHelper.rafId === 0) {
                TimerHelper.rafId = self.requestAnimationFrame(TimerHelper.render);
            }
        } else if (TimerHelper.rafId !== 0) {
            self.cancelAnimationFrame(TimerHelper.rafId);
            TimerHelper.rafId = 0;
        }
    }

    // Not in the original. The clock of the timestamps of the animation frames of this thread
    // (each worker has a time origin of its own), for a frame that is rendered out of turn.
    public static now(): number {
        return performance.now();
    }

    // Not in the original. The wall clock, in milliseconds since the Unix epoch: the runtime
    // platform reports "now" from it.
    public static dateNow(): number {
        return Date.now();
    }
}
