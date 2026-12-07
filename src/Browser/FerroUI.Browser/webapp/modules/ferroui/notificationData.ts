// Not in the original. The data the system notifications of the page carry (#1868), shared by the
// page (notifications.ts) and the FerroUI service worker (ferroui-sw.ts), which shows and clicks
// them. Nothing here touches the page.

export const LAUNCH_PARAMETER = "ferroui-notification";
export const ACTIVATED_MESSAGE = "ferroui-notification-activated";

// What a notification carries, for the click and for removal.
export interface FerroNotificationData {
    readonly ferroui: true;
    readonly id: number;
    readonly argument: string;
    readonly actions: string[];
    readonly appTag: string | null;
    readonly group: string | null;
}

// Whether a notification of `data` matches a removal: `kind` 0 the identifier, 1 the tag, 2 the tag
// and the group, 3 the group, 4 all.
export function matchesRemoval(data: unknown, kind: number, id: number, tag: string | null, group: string | null): boolean {
    const own = data as Partial<FerroNotificationData> | null | undefined;
    if (!own || own.ferroui !== true) return false;
    switch (kind) {
        case 0: return own.id === id;
        case 1: return own.appTag === tag;
        case 2: return own.appTag === tag && own.group === group;
        case 3: return own.group === group;
        case 4: return true;
        default: return false;
    }
}

// The arguments of a click: those of the button (`action` is its index), else the notification's.
export function argumentOf(data: unknown, action: string | undefined): string | null {
    const own = data as Partial<FerroNotificationData> | null | undefined;
    if (!own || own.ferroui !== true) return null;
    const index = action ? Number(action) : -1;
    if (Number.isInteger(index) && index >= 0 && Array.isArray(own.actions) && typeof own.actions[index] === "string") {
        return own.actions[index];
    }
    return typeof own.argument === "string" ? own.argument : "";
}
