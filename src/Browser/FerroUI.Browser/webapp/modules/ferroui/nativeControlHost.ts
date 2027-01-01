import { ownerDocumentOf } from "./realm";

class NativeControlHostTopLevelAttachment {
    _child?: HTMLElement;
    _host?: HTMLElement;
    // Not in the original (#2672): the element lies below the canvas.
    _below?: boolean;
}

// The stacking of the native controls in the view: over the canvas and the accessibility mirror,
// or (#2672) below the canvas and the hidden input elements, where a control shows through the
// place its host clears in the scene.
const ABOVE_CANVAS = "2";
const BELOW_CANVAS = "-2";

// Takes the pointer input of the view while a part of it goes to the native controls below the
// canvas; clipped to the rest.
const INPUT_SHIELD = "ferroui-input-shield";

// The input of a view with native controls below its canvas.
interface InputRegion {
    // The clip of the shield: everything but the native controls.
    clip: string;
    // A pointer that went down in the view is still down.
    isHeld: boolean;
}
const INPUT_REGIONS = new WeakMap<HTMLElement, InputRegion>();

export class NativeControlHost {
    public static createDefaultChild(parent?: HTMLElement): HTMLElement {
        return ownerDocumentOf(parent).createElement("div");
    }

    public static createAttachment(): NativeControlHostTopLevelAttachment {
        return new NativeControlHostTopLevelAttachment();
    }

    public static initializeWithChildHandle(element: NativeControlHostTopLevelAttachment, child: HTMLElement): void {
        element._child = child;
        element._child.style.position = "absolute";
    }

    public static attachTo(element: NativeControlHostTopLevelAttachment, host?: HTMLElement): void {
        if (element._host && element._child && element._child.parentNode === element._host) {
            element._host.removeChild(element._child);
        }

        element._host = host;

        if (element._host && element._child) {
            const targetDoc = ownerDocumentOf(element._host);
            if (element._child.ownerDocument !== targetDoc && typeof targetDoc.adoptNode === "function") {
                targetDoc.adoptNode(element._child);
            }
            element._host.appendChild(element._child);
            NativeControlHost.place(element);
        }
    }

    // Not in the original (#2672). The element is not moved in the page: a frame that is moved
    // loads its document again.
    public static setBelowSurface(element: NativeControlHostTopLevelAttachment, value: boolean): void {
        element._below = value;
        NativeControlHost.place(element);
    }

    private static place(element: NativeControlHostTopLevelAttachment): void {
        const host = element._host;
        const child = element._child;
        if (!host || !child) {
            return;
        }
        if (element._below) {
            // The host gives up its own stacking context, so that its controls are ordered among
            // the elements of the view one by one, and the view becomes one: nothing of it goes
            // below its own background.
            host.style.zIndex = "auto";
            if (host.parentElement) {
                host.parentElement.style.isolation = "isolate";
            }
            child.style.zIndex = BELOW_CANVAS;
        } else if (element._below === false) {
            child.style.zIndex = ABOVE_CANVAS;
        }
    }

    // Not in the original (#2672): where the pointer goes to the native controls below the canvas,
    // as left, top, width and height of its rectangles in CSS pixels of the view. The canvas lies
    // over them and would take every event, so it takes none while there is such a place: an
    // element over it, which draws nothing and ends where the controls begin, takes them for the
    // view. With no rectangle the canvas takes its events again.
    public static setInputRegion(host: HTMLElement, rectangles: Float64Array): void {
        const view = host.parentElement;
        if (!view) {
            return;
        }
        let canvas: HTMLElement | undefined;
        let accessibility: HTMLElement | undefined;
        let shield: HTMLElement | undefined;
        for (const child of Array.from(view.children) as HTMLElement[]) {
            if (child.classList.contains("ferroui-canvas")) {
                canvas = child;
            } else if (child.classList.contains("ferroui-accessibility-host")) {
                accessibility = child;
            } else if (child.classList.contains(INPUT_SHIELD)) {
                shield = child;
            }
        }
        if (rectangles.length === 0 || !canvas) {
            shield?.remove();
            canvas?.style.removeProperty("pointer-events");
            accessibility?.style.removeProperty("clip-path");
            return;
        }

        const clip = NativeControlHost.everythingBut(rectangles);
        const region = NativeControlHost.inputRegion(view, host);
        region.clip = clip;
        if (!shield) {
            shield = ownerDocumentOf(host).createElement("div");
            shield.classList.add(INPUT_SHIELD);
            shield.setAttribute("aria-hidden", "true");
            shield.style.position = "absolute";
            shield.style.left = "0px";
            shield.style.top = "0px";
            shield.style.width = "100%";
            shield.style.height = "100%";
            shield.style.zIndex = "0";
            view.appendChild(shield);
        }
        shield.style.clipPath = region.isHeld ? "none" : clip;
        canvas.style.pointerEvents = "none";
        // The elements of the mirror take the pointer where something else of the view lies
        // behind the native control.
        if (accessibility) {
            accessibility.style.clipPath = clip;
        }
    }

    // The view has the whole of a drag that began in it. The browser gives the moves over a frame
    // to the page in the frame, so the shield covers the native controls too until the release.
    private static inputRegion(view: HTMLElement, host: HTMLElement): InputRegion {
        const known = INPUT_REGIONS.get(view);
        if (known) {
            return known;
        }
        const region: InputRegion = { clip: "none", isHeld: false };
        INPUT_REGIONS.set(view, region);
        const clip = (value: string) => {
            for (const child of Array.from(view.children) as HTMLElement[]) {
                if (child.classList.contains(INPUT_SHIELD)) {
                    child.style.clipPath = value;
                }
            }
        };
        view.addEventListener("pointerdown", (e: PointerEvent) => {
            // What goes down in a native control stays there.
            if (!host.contains(e.target as Node | null)) {
                region.isHeld = true;
                clip("none");
            }
        }, true);
        const moved = (e: PointerEvent) => {
            if (region.isHeld && e.buttons === 0) {
                region.isHeld = false;
                clip(region.clip);
            }
        };
        // A move without a button follows a release nobody heard of.
        for (const name of ["pointerup", "pointercancel", "pointermove"] as const) {
            view.addEventListener(name, moved, true);
        }
        return region;
    }

    // The clip of everything but `rectangles`, which do not overlap. Every view is smaller than
    // the outer rectangle.
    private static everythingBut(rectangles: Float64Array): string {
        let path = "M-100000-100000H100000V100000H-100000Z";
        for (let i = 0; i + 3 < rectangles.length; i += 4) {
            const [x, y, width, height] = rectangles.subarray(i, i + 4);
            path += `M${x} ${y}h${width}v${height}h${-width}Z`;
        }
        return `path(evenodd, "${path}")`;
    }

    public static showInBounds(element: NativeControlHostTopLevelAttachment, x: number, y: number, width: number, height: number): void {
        if (element._child) {
            element._child.style.top = `${y}px`;
            element._child.style.left = `${x}px`;
            element._child.style.width = `${width}px`;
            element._child.style.height = `${height}px`;
            element._child.style.display = "block";
        }
    }

    public static hideWithSize(element: NativeControlHostTopLevelAttachment, width: number, height: number): void {
        if (element._child) {
            element._child.style.width = `${width}px`;
            element._child.style.height = `${height}px`;
            element._child.style.display = "none";
        }
    }

    public static releaseChild(element: NativeControlHostTopLevelAttachment): void {
        if (element._child) {
            element._child = undefined;
        }
    }
}
