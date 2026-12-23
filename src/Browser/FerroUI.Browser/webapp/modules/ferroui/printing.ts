import { FerroExports } from "./ferroExports";

// Printing in the browser (#1892): a print-only document of pages and window.print().
//
// The framework makes a document with `begin`, adds its pages (an SVG of the recorded drawing, or
// a PNG where SVG cannot express a page) with their size in inches, and prints it with `print`:
// the document is a hidden element of the body that only print media shows, the size of each page
// is an @page rule (named pages where the sizes differ), and the document is removed after the
// print dialog closes (afterprint). While it prints, a class on the root element hides everything
// else of the page; it is set in beforeprint as well, for a browser that prints later than
// print() returns. Print to PDF downloads the PDF the framework wrote.

export interface PrintDocumentElement {
    root: HTMLDivElement;
    style: HTMLStyleElement;
    urls: string[];
    images: HTMLImageElement[];
    pageRules: Map<string, string>;
    firstPage?: string;
    grayscale: boolean;
}

const ROOT_CLASS = "ferroui-print-document";
const PAGE_CLASS = "ferroui-print-page";
const PRINTING_CLASS = "ferroui-printing";

// The length of a page side in CSS, in inches with at most 4 decimals.
export function inches(value: number): string {
    const rounded = Math.round(value * 10000) / 10000;
    return `${rounded}in`;
}

// The name of the @page rule of a page size.
export function pageName(widthIn: number, heightIn: number): string {
    const key = (value: number) => String(Math.round(value * 1000));
    return `ferroui-page-${key(widthIn)}x${key(heightIn)}`;
}

// The style sheet of a document: nothing of it on screen; in print, only it, page after page.
export function documentStyle(document: PrintDocumentElement): string {
    const rules: string[] = [
        `@media screen { .${ROOT_CLASS} { display: none !important; } }`,
        "@media print {",
        `  html.${PRINTING_CLASS}, html.${PRINTING_CLASS} body { margin: 0 !important; padding: 0 !important; background: #fff !important; }`,
        `  html.${PRINTING_CLASS} body > *:not(.${ROOT_CLASS}) { display: none !important; }`,
        `  .${ROOT_CLASS} { display: block !important; ${document.grayscale ? "filter: grayscale(1);" : ""} }`,
        `  .${PAGE_CLASS} { position: relative; overflow: hidden; break-after: page; page-break-after: always; break-inside: avoid; }`,
        `  .${PAGE_CLASS}:last-child { break-after: auto; page-break-after: auto; }`,
        `  .${PAGE_CLASS} > svg, .${PAGE_CLASS} > img { display: block; width: 100%; height: 100%; }`,
        "}"
    ];
    if (document.firstPage !== undefined) {
        rules.push(`@page { ${document.pageRules.get(document.firstPage) ?? ""} }`);
    }
    for (const [name, rule] of document.pageRules) {
        rules.push(`@page ${name} { ${rule} }`);
    }
    return rules.join("\n");
}

export class Printing {
    // A new, empty print document, attached to the body and hidden on screen.
    public static begin(grayscale: boolean): PrintDocumentElement {
        const root = document.createElement("div");
        root.className = ROOT_CLASS;
        root.setAttribute("aria-hidden", "true");
        const style = document.createElement("style");
        const printDocument: PrintDocumentElement = { root, style, urls: [], images: [], pageRules: new Map(), grayscale };
        style.textContent = documentStyle(printDocument);
        document.head.appendChild(style);
        document.body.appendChild(root);
        return printDocument;
    }

    private static addPage(printDocument: PrintDocumentElement, widthIn: number, heightIn: number): HTMLDivElement {
        const name = pageName(widthIn, heightIn);
        if (!printDocument.pageRules.has(name)) {
            printDocument.pageRules.set(name, `size: ${inches(widthIn)} ${inches(heightIn)}; margin: 0;`);
        }
        printDocument.firstPage ??= name;
        printDocument.style.textContent = documentStyle(printDocument);
        const page = document.createElement("div");
        page.className = PAGE_CLASS;
        page.style.width = inches(widthIn);
        page.style.height = inches(heightIn);
        page.style.setProperty("page", name);
        printDocument.root.appendChild(page);
        return page;
    }

    // Adds a page drawn as SVG (the markup the framework wrote).
    public static addSvgPage(printDocument: PrintDocumentElement, svg: string, widthIn: number, heightIn: number): void {
        const page = Printing.addPage(printDocument, widthIn, heightIn);
        const parsed = new DOMParser().parseFromString(svg, "image/svg+xml").documentElement;
        page.appendChild(document.importNode(parsed, true));
    }

    // Adds a page printed as an image: the PNG of `length` bytes at `pointer` of the module memory.
    public static addImagePage(printDocument: PrintDocumentElement, pointer: number, length: number, widthIn: number, heightIn: number): void {
        const page = Printing.addPage(printDocument, widthIn, heightIn);
        const bytes = FerroExports.heapU8().slice(pointer, pointer + length);
        const url = URL.createObjectURL(new Blob([bytes], { type: "image/png" }));
        printDocument.urls.push(url);
        const image = document.createElement("img");
        image.alt = "";
        image.src = url;
        printDocument.images.push(image);
        page.appendChild(image);
    }

    // Prints the document with the browser's print dialog and removes it once the dialog closed.
    // Settles when the dialog closed; the browser does not tell whether the user printed.
    public static async print(printDocument: PrintDocumentElement): Promise<void> {
        try {
            await Promise.all(printDocument.images.map(async (image) => await image.decode().catch(() => undefined)));
            await Printing.printAndWait();
        } finally {
            Printing.end(printDocument);
        }
    }

    private static async printAndWait(): Promise<void> {
        const html = document.documentElement;
        return await new Promise<void>((resolve) => {
            let printed = false;
            const query = typeof matchMedia === "function" ? matchMedia("print") : undefined;
            const before = () => html.classList.add(PRINTING_CLASS);
            const finish = () => {
                if (printed) { return; }
                printed = true;
                window.removeEventListener("beforeprint", before);
                window.removeEventListener("afterprint", finish);
                window.removeEventListener("focus", focused);
                query?.removeEventListener?.("change", changed);
                html.classList.remove(PRINTING_CLASS);
                resolve();
            };
            const changed = (event: MediaQueryListEvent) => { if (!event.matches) { finish(); } };
            // A browser that fires no afterprint: the page has the focus again once the dialog closed.
            const focused = () => setTimeout(finish, 500);
            window.addEventListener("beforeprint", before);
            window.addEventListener("afterprint", finish);
            query?.addEventListener?.("change", changed);
            html.classList.add(PRINTING_CLASS);
            window.print();
            // print() blocks until the dialog closed in most desktop browsers, which have fired
            // afterprint by now; elsewhere it returns at once and afterprint (or the focus) follows.
            if (!printed) {
                window.addEventListener("focus", focused);
            }
        });
    }

    // Removes the document, its style and its image URLs.
    public static end(printDocument: PrintDocumentElement): void {
        printDocument.root.remove();
        printDocument.style.remove();
        for (const url of printDocument.urls) {
            URL.revokeObjectURL(url);
        }
        printDocument.urls = [];
        printDocument.images = [];
    }

    // Downloads the `length` bytes at `pointer` of the module memory as the file `fileName`.
    public static download(pointer: number, length: number, fileName: string, mimeType: string): void {
        const bytes = FerroExports.heapU8().slice(pointer, pointer + length);
        const url = URL.createObjectURL(new Blob([bytes], { type: mimeType }));
        const link = document.createElement("a");
        link.href = url;
        link.download = fileName;
        link.rel = "noopener";
        link.style.display = "none";
        document.body.appendChild(link);
        link.click();
        link.remove();
        // The download has started from the URL; it is released a little later.
        setTimeout(() => URL.revokeObjectURL(url), 60000);
    }
}
