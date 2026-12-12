import { ACTIVATED_MESSAGE, browserTag, launchArgumentOf, matchesRemoval } from "./notificationData";
import type { FerroNotificationButton, FerroNotificationData } from "./notificationData";

// Not in the original. The system notifications of the page (#1276, #1868) for
// BrowserAppNotificationManager (browser_app_notification_manager.rs): the Notifications API. Where
// a service worker controls the page, its registration shows a notification (`showNotification`,
// with the buttons as actions; the only way on Android, and on iOS and iPadOS for web apps on the
// Home Screen), and the FerroUI service worker (ferroui-sw.ts) reports its clicks; elsewhere it is a
// `new Notification`. A click while no page is open opens one with the arguments in the fragment of
// its address (`#ferroui-notification=`), never sent to a server.

interface ShowAction {
    action: string;
    title: string;
    icon?: string;
}

type ShowOptions = NotificationOptions & {
    image?: string;
    timestamp?: number;
    actions?: ShowAction[];
};

// The page: the ids of its notifications are its own.
const session = Date.now().toString(36) + "." + Math.floor(Math.random() * 0x100000000).toString(36);
const shown = new Map<string, { notification: Notification; data: FerroNotificationData }>();
// The function of the service the clicks go to, from its first show or register.
let onActivated: ((argument: string) => void) | null = null;
let messagesInstalled = false;

function activate(argument: string): void {
    onActivated?.(argument);
}

async function showFromWorker(title: string, options: ShowOptions): Promise<void> {
    const registration = await navigator.serviceWorker.getRegistration();
    await registration?.showNotification(title, options);
}

function showFromWorkerLater(title: string, options: ShowOptions): void {
    showFromWorker(title, options).catch(() => {
        // No registration or a refusal: nothing is shown.
    });
}

async function closeWorkerNotifications(matches: (data: unknown) => boolean): Promise<void> {
    const registration = await navigator.serviceWorker?.getRegistration();
    const notifications = await registration?.getNotifications() ?? [];
    for (const notification of notifications) {
        if (matches(notification.data)) notification.close();
    }
}

export class NotificationHelper {
    public static isSupported(): boolean {
        return typeof Notification !== "undefined";
    }

    public static permission(): number {
        const permission = Notification.permission;
        if (permission === "granted") return 0;
        if (permission === "denied") return 1;
        return 2;
    }

    // Asks within the gesture of the caller: the body of an async function runs at once, up to
    // its first await. Older Safari answers through the callback only.
    public static async requestPermission(): Promise<boolean> {
        return await new Promise<boolean>(resolve => {
            try {
                const answer = Notification.requestPermission(permission => resolve(permission === "granted")) as
                    Promise<NotificationPermission> | undefined;
                answer?.then(permission => resolve(permission === "granted"), () => resolve(false));
            } catch {
                resolve(false);
            }
        });
    }

    // `texts`: the title, the body, the tag and the group of the application, the icon, the image
    // and the arguments string; `flags` 1 silent, 2 until the user closes it; `buttons` four
    // strings each: the content, the arguments string, the icon and the invoke URI.
    public static show(id: number, texts: string[], flags: number, timestamp: number, buttons: string[]): string {
        const [title, body, tag, group, icon, image, argument] = texts;
        const actions: ShowAction[] = [];
        const dataButtons: FerroNotificationButton[] = [];
        for (let index = 0; index + 3 < buttons.length; index += 4) {
            const action: ShowAction = { action: String(index / 4), title: buttons[index] };
            if (buttons[index + 2]) action.icon = buttons[index + 2];
            actions.push(action);
            dataButtons.push({ argument: buttons[index + 1], uri: buttons[index + 3] });
        }
        const data: FerroNotificationData = { ferroui: true, session, id, argument, buttons: dataButtons, tag, group };
        const key = browserTag(session, id, tag, group);
        const options: ShowOptions = {
            body,
            tag: key,
            data,
            silent: (flags & 1) !== 0,
            requireInteraction: (flags & 2) !== 0
        };
        if (icon) options.icon = icon;
        if (image) options.image = image;
        if (timestamp >= 0) options.timestamp = timestamp;

        if (navigator.serviceWorker?.controller) {
            showFromWorkerLater(title || " ", { ...options, actions });
            return "";
        }
        try {
            const notification = new Notification(title || " ", options);
            notification.onclick = () => {
                globalThis.focus();
                notification.close();
                activate(argument);
            };
            notification.onclose = () => {
                if (shown.get(key)?.notification === notification) shown.delete(key);
            };
            shown.set(key, { notification, data });
            return "";
        } catch (error) {
            // Chrome on Android shows notifications only through a service worker.
            if (navigator.serviceWorker) {
                showFromWorkerLater(title || " ", { ...options, actions });
                return "";
            }
            return error instanceof Error ? error.message : String(error);
        }
    }

    public static remove(kind: number, id: number, tag: string, group: string): void {
        const matches = (data: unknown) => matchesRemoval(data, kind, session, id, tag, group);
        for (const [key, entry] of shown) {
            if (matches(entry.data)) {
                shown.delete(key);
                entry.notification.close();
            }
        }
        closeWorkerNotifications(matches).catch(() => {
            // No registration: nothing of it to close.
        });
    }

    // The clicks go to `handler` from now on; null stops them.
    public static listen(handler: ((argument: string) => void) | null): void {
        onActivated = handler;
        const container = navigator.serviceWorker;
        if (handler && container && !messagesInstalled) {
            messagesInstalled = true;
            container.addEventListener("message", (event: MessageEvent) => {
                const message = event.data as { type?: unknown; argument?: unknown } | null;
                if (message?.type === ACTIVATED_MESSAGE && typeof message.argument === "string") activate(message.argument);
            });
            container.startMessages();
        }
    }

    // The arguments a click put in the fragment of the address of this page, once: they are
    // removed from the address.
    public static takeLaunchArgument(): string | null {
        const address = globalThis.location;
        const launch = launchArgumentOf(address?.hash ?? "");
        if (launch === null) return null;
        const url = new URL(address.href);
        url.hash = launch.rest;
        globalThis.history?.replaceState(globalThis.history.state, "", url.href);
        return launch.argument;
    }
}
