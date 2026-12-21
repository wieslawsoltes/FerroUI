// Not in the original. The share sheet of the browser (#1848, browser_share.rs): `navigator.share`
// with a title, a text, a URL and files, in a secure context and within the transient activation of
// the user gesture that the framework is dispatching. Desktop Firefox has no `navigator.share`.

interface ShareableItem {
    readonly handle?: { readonly kind?: string; getFile?: () => Promise<File> };
    readonly file?: File;
}

// The file of a storage item of the storage module (storageItem.ts), or none.
async function fileOf(item: ShareableItem | null | undefined): Promise<File | null> {
    if (!item) return null;
    if (typeof File !== "undefined" && item.file instanceof File) return item.file;
    const handle = item.handle;
    if (handle && handle.kind === "file" && typeof handle.getFile === "function") {
        try {
            return await handle.getFile();
        } catch {
            return null;
        }
    }
    return null;
}

// The data of `navigator.share`; files the browser cannot share are left out.
export function shareDataOf(
    title: string | null | undefined,
    text: string | null | undefined,
    url: string | null | undefined,
    files: File[],
    canShare: ((data: ShareData) => boolean) | undefined
): ShareData {
    const data: ShareData = {};
    if (title) data.title = title;
    if (text) data.text = text;
    if (url) data.url = url;
    if (files.length > 0 && (!canShare || canShare({ files }))) data.files = files;
    return data;
}

export class ShareHelper {
    public static isSupported(): boolean {
        const nav = globalThis.navigator as Navigator | undefined;
        return !!nav && typeof nav.share === "function" && globalThis.isSecureContext;
    }

    // An async function runs up to its first `await` within the call, so `navigator.share` is
    // still called within the transient activation when there are no storage items to read.
    public static async share(
        title: string | null | undefined,
        text: string | null | undefined,
        url: string | null | undefined,
        image: Uint8Array,
        items: ShareableItem[]
    ): Promise<void> {
        const nav = globalThis.navigator;
        const canShare = typeof nav.canShare === "function" ? (data: ShareData) => nav.canShare(data) : undefined;
        const files: File[] = [];
        if (image.length > 0) {
            // A copy: the bytes are a view of the memory of the module.
            files.push(new File([image.slice()], "image.png", { type: "image/png" }));
        }
        const share = async (all: File[]): Promise<void> => {
            const data = shareDataOf(title, text, url, all, canShare);
            if (data.title === undefined && data.text === undefined && data.url === undefined && data.files === undefined) {
                throw new DOMException("The browser cannot share these files", "NotSupportedError");
            }
            await nav.share(data);
        };
        if (items.length === 0) {
            // Within the gesture: nothing is awaited before the call.
            await share(files);
            return;
        }
        // Files of storage items are read first; the transient activation lasts for that.
        const read = await Promise.all(items.map(fileOf));
        for (const file of read) {
            if (file) files.push(file);
        }
        await share(files);
    }
}
