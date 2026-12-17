// Safe Web Storage helpers (`sessionStorage` / `localStorage`) for multi-window FerroUI
// browser application state persistence (window snapshots, restore queues, user state).
//
// Guards every storage operation against `SecurityError` (sandboxed iframes / blocked third-party
// storage) and `QuotaExceededError` (private browsing / full storage) so apps degrade cleanly.

function safeStorage(kind: "session" | "local"): Storage | null {
    try {
        const storage = kind === "session" ? globalThis.sessionStorage : globalThis.localStorage;
        return storage ?? null;
    } catch {
        return null;
    }
}

export class AppStateHelper {
    public static isSessionStorageAvailable(): boolean {
        const storage = safeStorage("session");
        if (!storage) {
            return false;
        }
        try {
            const probe = "__ferroui_storage_probe__";
            storage.setItem(probe, "1");
            storage.removeItem(probe);
            return true;
        } catch {
            return false;
        }
    }

    public static isLocalStorageAvailable(): boolean {
        const storage = safeStorage("local");
        if (!storage) {
            return false;
        }
        try {
            const probe = "__ferroui_storage_probe__";
            storage.setItem(probe, "1");
            storage.removeItem(probe);
            return true;
        } catch {
            return false;
        }
    }

    public static saveSession(key: string, value: string): boolean {
        const storage = safeStorage("session");
        if (!storage) {
            return false;
        }
        try {
            storage.setItem(key, value);
            return true;
        } catch {
            return false;
        }
    }

    public static loadSession(key: string): string | null {
        const storage = safeStorage("session");
        if (!storage) {
            return null;
        }
        try {
            return storage.getItem(key);
        } catch {
            return null;
        }
    }

    public static removeSession(key: string): void {
        const storage = safeStorage("session");
        if (!storage) {
            return;
        }
        try {
            storage.removeItem(key);
        } catch {
            // Ignore storage access errors.
        }
    }

    public static savePersistent(key: string, value: string): boolean {
        const storage = safeStorage("local");
        if (!storage) {
            return false;
        }
        try {
            storage.setItem(key, value);
            return true;
        } catch {
            return false;
        }
    }

    public static loadPersistent(key: string): string | null {
        const storage = safeStorage("local");
        if (!storage) {
            return null;
        }
        try {
            return storage.getItem(key);
        } catch {
            return null;
        }
    }

    public static removePersistent(key: string): void {
        const storage = safeStorage("local");
        if (!storage) {
            return;
        }
        try {
            storage.removeItem(key);
        } catch {
            // Ignore storage access errors.
        }
    }
}
