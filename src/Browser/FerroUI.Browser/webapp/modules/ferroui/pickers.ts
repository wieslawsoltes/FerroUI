// Not in the original. The pickers of the page (#1855, browser_platform_picker.rs): the pickers of
// the input elements and of `<select>`, on the elements of the element bridge (elementBridge.ts).
// The controls use them by default where the primary pointer is coarse (a phone or a tablet).

export class PickerHelper {
    public static isCoarsePointer(): boolean {
        return typeof globalThis.matchMedia === "function" && globalThis.matchMedia("(pointer: coarse)").matches;
    }
}
