export type InstalledKey = 'Enter' | 'Tab' | 'Shift+Tab' | 'Escape' | 'Home' | 'ArrowRight';

export interface InstalledScreenReader {
    press(key: InstalledKey): Promise<void>;
    reportFocus(): Promise<void>;
    enterFocusMode?(): Promise<void>;
    hear(terms: readonly string[], action: () => Promise<void>): Promise<void>;
    close(): Promise<void>;
}
