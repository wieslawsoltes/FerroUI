import { stat } from 'node:fs/promises';
import * as path from 'node:path';
import * as vscode from 'vscode';
import type { DesignHandoffActions, HandoffAction } from './designHandoffActions';
import type { HandoffFile, HandoffPlan, HandoffState } from './designHandoffProtocol';
import type { DesignerPanel } from './designerPanel';
import { errorMessage } from './protocol';
import { handoffHtml, webviewOptions } from './view';

type Action = HandoffAction | 'refresh' | 'manifest';
const actions = new Set<Action>(['copy', 'place', 'source', 'preview', 'openAsset', 'refresh', 'manifest']);

interface AcceptedReview {
    plan: HandoffPlan;
    identity: string;
    project: DesignerPanel['publishedAssetProject'];
    manifestStamp: string;
    stale: boolean;
}

export class DesignHandoffReview implements vscode.Disposable {
    private readonly panel: vscode.WebviewPanel;
    private readonly lifetime = new AbortController();
    private readonly subscriptions: vscode.Disposable[];
    private readonly manifest: vscode.Uri;
    private accepted?: AcceptedReview;
    private observed = new Set<string>();
    private revision = 0;
    private draftRevision = 0;
    private busy = false;
    private current = false;
    private status = '';
    private error = false;

    constructor(root: vscode.Uri, private readonly service: DesignHandoffActions, private readonly design: DesignerPanel,
        private readonly file: HandoffFile, private readonly name: string, onClose: () => void) {
        const document = path.basename(design.document.fileName);
        this.panel = vscode.window.createWebviewPanel('ferroui.designHandoff', `Handoff · ${document}`,
            vscode.ViewColumn.Active, { ...webviewOptions(root), retainContextWhenHidden: true });
        this.manifest = vscode.Uri.parse(file.uri);
        const watcher = vscode.workspace.createFileSystemWatcher(new vscode.RelativePattern(
            path.dirname(this.manifest.fsPath), path.basename(this.manifest.fsPath)));
        const fileChanged = () => { void this.manifestChanged(); };
        this.subscriptions = [
            this.panel.onDidDispose(() => {
                this.lifetime.abort();
                this.subscriptions.forEach(subscription => subscription.dispose());
                onClose();
            }),
            this.panel.webview.onDidReceiveMessage(message => { void this.receive(message); }),
            design.onDidChange(() => this.update()),
            vscode.workspace.onDidChangeTextDocument(event => {
                const uri = event.document.uri.toString();
                if (event.contentChanges.length && (uri === file.uri || this.observed.has(uri))) {
                    this.draftRevision++;
                    this.invalidate();
                }
            }),
            watcher, watcher.onDidCreate(fileChanged), watcher.onDidChange(fileChanged), watcher.onDidDelete(fileChanged),
        ];
        this.panel.webview.html = handoffHtml(this.panel.webview, root);
    }

    reveal(): void { this.panel.reveal(); }
    start(): Promise<void> { return this.receive({ action: 'refresh' }); }

    private async receive(message: { action?: string; id?: unknown }): Promise<void> {
        if (message?.action === 'ready') { this.publish(); return; }
        const action = message?.action as Action;
        if (!actions.has(action) || this.busy || this.lifetime.signal.aborted || !vscode.workspace.isTrusted) return;
        this.busy = true;
        this.status = '';
        this.error = false;
        this.publish();
        const signal = AbortSignal.any([this.lifetime.signal, AbortSignal.timeout(action === 'place' ? 120_000 : 55_000)]);
        try {
            if (action === 'refresh') await this.refresh(signal);
            else if (action === 'manifest') await vscode.window.showTextDocument(this.manifest, { preview: false, viewColumn: vscode.ViewColumn.Beside });
            else {
                const row = this.accepted?.plan.rows.find(row => row.id === message.id);
                if (!this.isCurrent() || !row?.review) throw new Error('Refresh the handoff before applying a mapping.');
                const result = await this.service.apply(this.design, this.file, { action, id: row.id, review: row.review }, signal);
                if (result?.placed || (result?.uri && action === 'copy')) {
                    this.status = result.placed ? `Placed ${row.name}.` : `Copied ${row.name}.`;
                    await this.refresh(signal);
                }
            }
        } catch (error) {
            const message = errorMessage(error);
            this.status = this.status ? `${this.status} ${message}` : message;
            this.error = true;
        } finally {
            this.busy = false;
            this.publish();
        }
    }

    private async refresh(signal: AbortSignal) {
        const draft = this.draftRevision;
        try {
            const manifestStamp = await this.manifestStamp();
            const identity = this.design.handoffIdentity();
            const project = this.design.publishedAssetProject;
            const plan = await this.service.plan(this.design, this.file, signal);
            if (await this.manifestStamp() !== manifestStamp || draft !== this.draftRevision) {
                throw new Error('The handoff source changed during review. Refresh the handoff review.');
            }
            signal.throwIfAborted();
            this.accepted = { plan, identity, project, manifestStamp, stale: false };
            const folder = vscode.workspace.getWorkspaceFolder(this.design.document.uri);
            this.observed = new Set(plan.rows.flatMap(row =>
                row.definition && folder ? [vscode.Uri.joinPath(folder.uri, row.definition.path).toString()] : []));
            this.revision++;
        } catch (error) {
            this.invalidate();
            throw error;
        }
    }

    private async manifestStamp(): Promise<string> {
        const file = await stat(this.manifest.fsPath, { bigint: true });
        return `${file.dev}:${file.ino}:${file.size}:${file.mtimeNs}:${file.ctimeNs}`;
    }

    private async manifestChanged(): Promise<void> {
        const accepted = this.accepted;
        if (!accepted || accepted.stale || this.lifetime.signal.aborted) return;
        // A platform watcher can deliver the event for a file we already reviewed.
        const stamp = await this.manifestStamp().catch(() => undefined);
        if (accepted === this.accepted && stamp !== accepted.manifestStamp) this.invalidate();
    }

    private invalidate(): void {
        if (this.accepted) this.accepted.stale = true;
        this.update();
    }

    private isCurrent() {
        return !this.design.isDisposed && this.accepted !== undefined && !this.accepted.stale
            && this.accepted.identity === this.design.handoffIdentity() && this.accepted.project === this.design.publishedAssetProject;
    }

    private update() {
        if (this.current !== this.isCurrent()) this.publish();
    }

    private publish() {
        if (this.lifetime.signal.aborted) return;
        this.current = this.isCurrent();
        const stale = this.accepted && !this.current && !this.busy && !this.error;
        const state: HandoffState = {
            type: 'handoff', manifest: this.name, document: path.basename(this.design.document.fileName),
            revision: this.revision, busy: this.busy, current: this.current, rows: this.accepted?.plan.rows,
            status: stale ? 'The source changed. Refresh the handoff review.' : this.status,
            error: this.error,
        };
        void this.panel.webview.postMessage(state);
    }

    dispose(): void { this.panel.dispose(); }
}
