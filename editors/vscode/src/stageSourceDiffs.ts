import * as path from 'node:path';
import * as vscode from 'vscode';
import type { StageSourceComparison } from './stagesProtocol';

const scheme = 'ferroui-stage-source';

/** Keep both sides of the comparison fixed at the text the user reviewed. */
export class StageSourceDiffs implements vscode.Disposable {
    private serial = 0;
    private readonly sources = new Map<string, string>();
    private readonly subscriptions = [
        vscode.workspace.registerTextDocumentContentProvider(scheme, {
            provideTextDocumentContent: uri => this.sources.get(uri.toString()),
        }),
        vscode.workspace.onDidCloseTextDocument(document => {
            if (document.uri.scheme === scheme) this.sources.delete(document.uri.toString());
        }),
    ];

    async open(comparison: StageSourceComparison, viewColumn?: vscode.ViewColumn): Promise<void> {
        const id = ++this.serial;
        const store = (side: string, source: string) => {
            const uri = vscode.Uri.from({ scheme, path: `/${comparison.path}`, query: `${id}/${side}` });
            this.sources.set(uri.toString(), source);
            return uri;
        };
        const original = store('git', comparison.previous ?? '');
        const current = store('draft', comparison.current);
        const short = comparison.commit.slice(0, 8);
        const revision = comparison.previous === null ? `Added since ${short}` : short;
        try {
            await vscode.commands.executeCommand('vscode.diff', original, current,
                `${path.posix.basename(comparison.path)} · ${revision} ↔ Stage source`, { viewColumn, preview: false });
        } catch (error) {
            this.sources.delete(original.toString());
            this.sources.delete(current.toString());
            throw error;
        }
    }

    dispose(): void {
        this.subscriptions.forEach(subscription => subscription.dispose());
        this.sources.clear();
    }
}
