// Not in the original. The haptic feedback of the page (#1838, browser_platform_feedback.rs):
// `navigator.vibrate`, feature-detected. Chromium on Android vibrates; Safari has no `vibrate` and
// desktop Firefox removed it. The browser refuses a vibration before the user has interacted with
// the page (sticky activation), and warns about it, so that case is not asked.

interface StickyActivation { readonly hasBeenActive: boolean }

export class FeedbackHelper {
    public static vibrate(pattern: ArrayLike<number>): boolean {
        const nav = globalThis.navigator as (Navigator & { userActivation?: StickyActivation }) | undefined;
        if (!nav || typeof nav.vibrate !== "function") return false;
        if (nav.userActivation && !nav.userActivation.hasBeenActive) return false;
        try {
            return nav.vibrate(Array.from(pattern));
        } catch {
            return false;
        }
    }
}
