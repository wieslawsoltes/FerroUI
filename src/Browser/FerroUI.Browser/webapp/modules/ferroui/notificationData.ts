// Not in the original. The data the system notifications of the page carry (#1276, #1868), shared
// by the page (notifications.ts) and the FerroUI service worker (ferroui-sw.ts), which reports
// their clicks. Nothing here touches the page.

export const LAUNCH_PARAMETER = "ferroui-notification";
export const ACTIVATED_MESSAGE = "ferroui-notification-activated";

// A button of a notification: the arguments string of its click, and the address it opens instead
// ("" for none).
export interface FerroNotificationButton {
    readonly argument: string;
    readonly uri: string;
}

// What a notification carries, for its clicks and its removal.
export interface FerroNotificationData {
    readonly ferroui: true;
    // The page that showed the notification: an id is one of that page.
    readonly session: string;
    readonly id: number;
    readonly argument: string;
    readonly buttons: FerroNotificationButton[];
    // The tag and the group of the application, "" for none.
    readonly tag: string;
    readonly group: string;
}

// What a click does: open `uri` when it is not empty, else deliver `argument`.
export interface FerroNotificationClick {
    readonly argument: string;
    readonly uri: string;
}

function own(data: unknown): Partial<FerroNotificationData> | null {
    const candidate = data as Partial<FerroNotificationData> | null | undefined;
    return candidate?.ferroui === true ? candidate : null;
}

function escapeTagPart(value: string): string {
    return value.replace(/%/g, "%25").replace(/:/g, "%3A");
}

// The tag of the browser for a notification, equal for the notifications that replace each other:
// from the tag and the group of the application, else from the id in the page that shows it. A
// group and a tag cannot run into each other.
export function browserTag(session: string, id: number, tag: string, group: string): string {
    if (tag === "") return `ferroui#${session}#${id}`;
    return `ferroui:${escapeTagPart(group)}:${escapeTagPart(tag)}`;
}

// Whether a notification of `data` matches a removal: `kind` 0 the id (of a notification of the
// page `session`), 1 the tag, 2 the tag and the group, 3 the group, 4 all. Notifications of others
// never match.
export function matchesRemoval(data: unknown, kind: number, session: string, id: number, tag: string, group: string): boolean {
    const notification = own(data);
    if (notification === null) return false;
    if (kind === 0) return notification.session === session && notification.id === id;
    if (kind === 1) return notification.tag === tag;
    if (kind === 2) return notification.tag === tag && notification.group === group;
    if (kind === 3) return notification.group === group;
    return kind === 4;
}

// What a click on a notification of `data` does: that of the button (`action` is its index), else
// the notification's arguments. null for a notification of others.
export function clickOf(data: unknown, action: string | undefined): FerroNotificationClick | null {
    const notification = own(data);
    if (notification === null) return null;
    const index = action ? Number(action) : -1;
    const buttons = Array.isArray(notification.buttons) ? notification.buttons : [];
    const button: Partial<FerroNotificationButton> | undefined =
        Number.isInteger(index) && index >= 0 ? buttons[index] : undefined;
    if (button !== undefined && typeof button.argument === "string") {
        return { argument: button.argument, uri: typeof button.uri === "string" ? button.uri : "" };
    }
    return { argument: typeof notification.argument === "string" ? notification.argument : "", uri: "" };
}

// The address of a page opened by a click: `scope` with the arguments in its fragment, which is
// never sent to a server.
export function launchAddress(scope: string, argument: string): string {
    const url = new URL(scope);
    url.hash = LAUNCH_PARAMETER + "=" + encodeURIComponent(argument);
    return url.href;
}

// The arguments a click put in the fragment `hash` of the address of a page, and the fragment
// without them; null when it has none.
export function launchArgumentOf(hash: string): { argument: string; rest: string } | null {
    const fragment = hash.startsWith("#") ? hash.slice(1) : hash;
    const prefix = LAUNCH_PARAMETER + "=";
    if (!fragment.startsWith(prefix)) return null;
    const end = fragment.indexOf("&");
    const value = end < 0 ? fragment.slice(prefix.length) : fragment.slice(prefix.length, end);
    try {
        return { argument: decodeURIComponent(value), rest: end < 0 ? "" : fragment.slice(end + 1) };
    } catch {
        return null;
    }
}
