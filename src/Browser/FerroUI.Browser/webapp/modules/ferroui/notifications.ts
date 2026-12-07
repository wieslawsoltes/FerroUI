import { FerroExports } from "./ferroExports";
import { ACTIVATED_MESSAGE, LAUNCH_PARAMETER, matchesRemoval } from "./notificationData";
import type { FerroNotificationData } from "./notificationData";

// Not in the original. The system notifications of the page (#1868, browser_notifications.rs): the
// Notifications API. Where a service worker controls the page a notification is shown by it
// (`showNotification`, with buttons as actions; the only way on Android, and on iOS and iPadOS for
// web apps on the Home Screen) and the FerroUI service worker (ferroui-sw.ts) reports its clicks;
// elsewhere it is a `new Notification`. A click while no page is open opens one with the arguments
// in the fragment of its address (`#ferroui-notification=`), never sent to a server.

type ShowOptions = NotificationOptions & {
    image?: string;
    timestamp?: number;
    actions?: Array<{ action: string; title: string }>;
};

const shown = new Map<string, { notification: Notification; data: FerroNotificationData }>();
let listening = false;
let messagesInstalled = false;

function activate(argument: string): void {
    if (listening) FerroExports.NotificationHelper?.OnActivated(argument);
}

function showFromWorker(title: string, options: ShowOptions): void {
    navigator.serviceWorker.getRegistration()
        .then(registration => registration?.showNotification(title, options as NotificationOptions))
        .catch(() => {
            // No registration or a refusal: nothing is shown.
        });
}

export class NotificationHelper {
    public static isSupported(): boolean {
        return typeof Notification !== "undefined";
    }

    public static permission(): number {
        switch (Notification.permission) {
            case "granted": return 0;
            case "denied": return 1;
            default: return 2;
        }
    }

    // Called within the gesture of the caller; older Safari answers through the callback only.
    public static requestPermission(): Promise<boolean> {
        return new Promise(resolve => {
            try {
                const answer = Notification.requestPermission(permission => resolve(permission === "granted")) as
                    Promise<NotificationPermission> | undefined;
                answer?.then(permission => resolve(permission === "granted"), () => resolve(false));
            } catch {
                resolve(false);
            }
        });
    }

    public static show(id: number, texts: string[], flags: number, timestamp: number, titles: string[], args: string[]): string {
        const [title, body, tag, appTag, group, icon, image, argument] = texts;
        const data: FerroNotificationData = {
            ferroui: true,
            id,
            argument: argument ?? "",
            actions: args,
            appTag: appTag || null,
            group: group || null
        };
        const options: ShowOptions = {
            body,
            tag,
            data,
            silent: (flags & 1) !== 0,
            requireInteraction: (flags & 2) !== 0
        };
        if (icon) options.icon = icon;
        if (image) options.image = image;
        if (timestamp >= 0) options.timestamp = timestamp;

        if (navigator.serviceWorker?.controller) {
            options.actions = titles.map((title, index) => ({ action: String(index), title }));
            showFromWorker(title || " ", options);
            return "";
        }
        try {
            const notification = new Notification(title || " ", options);
            notification.onclick = () => {
                globalThis.focus();
                notification.close();
                activate(data.argument);
            };
            notification.onclose = () => {
                if (shown.get(tag)?.notification === notification) shown.delete(tag);
            };
            shown.set(tag, { notification, data });
            return "";
        } catch (error) {
            // Chrome on Android shows notifications only through a service worker.
            if (navigator.serviceWorker) {
                options.actions = titles.map((title, index) => ({ action: String(index), title }));
                showFromWorker(title || " ", options);
                return "";
            }
            return error instanceof Error ? error.message : String(error);
        }
    }

    public static remove(kind: number, id: number, tag: string | null | undefined, group: string | null | undefined): void {
        for (const [key, entry] of shown) {
            if (matchesRemoval(entry.data, kind, id, tag ?? null, group ?? null)) {
                entry.notification.close();
                shown.delete(key);
            }
        }
        navigator.serviceWorker?.getRegistration()
            .then(registration => registration?.getNotifications())
            .then(notifications => {
                for (const notification of notifications ?? []) {
                    if (matchesRemoval(notification.data, kind, id, tag ?? null, group ?? null)) notification.close();
                }
            })
            .catch(() => {
                // No registration: nothing of it to close.
            });
    }

    public static listen(listen: boolean): void {
        listening = listen;
        const container = navigator.serviceWorker;
        if (listen && container && !messagesInstalled) {
            messagesInstalled = true;
            container.addEventListener("message", (event: MessageEvent) => {
                const message = event.data as { type?: string; argument?: unknown } | null;
                if (message?.type === ACTIVATED_MESSAGE && typeof message.argument === "string") activate(message.argument);
            });
            container.startMessages();
        }
    }

    // The arguments a click put in the fragment of the address of this page, once; removed from it.
    public static takeLaunchArgument(): string | null {
        const hash = globalThis.location?.hash ?? "";
        if (!hash.includes(LAUNCH_PARAMETER)) return null;
        const parameters = new URLSearchParams(hash.slice(1));
        const argument = parameters.get(LAUNCH_PARAMETER);
        parameters.delete(LAUNCH_PARAMETER);
        const rest = parameters.toString();
        const url = new URL(globalThis.location.href);
        url.hash = rest;
        globalThis.history?.replaceState(globalThis.history.state, "", url.href);
        return argument;
    }
}
