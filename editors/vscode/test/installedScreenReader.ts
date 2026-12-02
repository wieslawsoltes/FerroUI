export type InstalledKey = 'Enter' | 'Tab' | 'Shift+Tab' | 'Escape' | 'Home' | 'ArrowRight';

export interface InstalledScreenReader {
    readonly name: 'NVDA' | 'Orca' | 'VoiceOver';
    press(key: InstalledKey): Promise<void>;
    reportFocus(): Promise<void>;
    enterFocusMode?(): Promise<void>;
    hear(terms: readonly string[], action: () => Promise<void>): Promise<void>;
    hearFocus?(terms: readonly string[], focus: () => Promise<void>): Promise<void>;
    close(): Promise<void>;
}
