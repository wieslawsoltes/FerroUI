export interface OffsetEdit {
    start: number;
    end: number;
    text: string;
}

export function lineDiffEdits(before: string, after: string): OffsetEdit[];
