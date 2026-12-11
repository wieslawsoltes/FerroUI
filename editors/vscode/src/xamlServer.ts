import * as vscode from 'vscode';
import { LanguageClient, TransportKind } from 'vscode-languageclient/node';
import type { DictionaryMethod } from './dictionaryProtocol';
import type { HandlerMethod } from './eventHandlerProtocol';
import type { FileMoveDraft, FileMovePlan, FileMoveRustResolution } from './fileMoveProtocol';
import { errorMessage } from './protocol';
import { projectDefinition } from './projectNavigation';
import type { ProjectMetadata } from './reloadProcess';
import { commandFor } from './tools';
import { xamlFormattingEdits } from './xamlFormatting';

export const xamlLanguage = 'ferroui-xaml';

export class XamlServer implements vscode.Disposable {
    private client?: LanguageClient;
    private transition = Promise.resolve();
    private disposed = false;
    private readonly watch = vscode.workspace.createFileSystemWatcher('**/*.[xX][aA][mM][lL]');
    private readonly libraryChanged = new vscode.EventEmitter<void>();
    readonly onProjectLibraryChange = this.libraryChanged.event;
    private readonly projects = new Map<string, ProjectMetadata>();
    private reviewedMove?: { from: string; to: string };
    private readonly statusBar: vscode.StatusBarItem;
    private readonly editorWatcher: vscode.Disposable;
    private state: 'idle' | 'starting' | 'ready' | 'restricted' | 'error' = 'idle';
    private lastError?: string;
    private notifiedFailure = false;
    eventDefinition?: (document: vscode.TextDocument, at: vscode.Position, token: vscode.CancellationToken) => Promise<vscode.Location | undefined>;

    constructor(private readonly context: vscode.ExtensionContext, private readonly channel: vscode.LogOutputChannel) {
        this.statusBar = vscode.window.createStatusBarItem('ferroui.languageServer', vscode.StatusBarAlignment.Right, 95);
        this.statusBar.name = 'FerroUI XAML Language Server';
        this.statusBar.command = 'ferroui.showLanguageOutput';
        this.editorWatcher = vscode.Disposable.from(
            vscode.window.onDidChangeActiveTextEditor(() => this.updateStatusBar()),
            vscode.workspace.onDidCloseTextDocument(() => this.updateStatusBar()),
        );
    }

    get running(): boolean { return this.client !== undefined; }

    get status(): { state: 'idle' | 'starting' | 'ready' | 'restricted' | 'error'; error?: string } {
        return { state: this.state, error: this.lastError };
    }

    start(restart = false): Promise<void> {
        if (restart) this.notifiedFailure = false;
        this.transition = this.transition.then(async () => {
            if (this.disposed) return;
            if (!vscode.workspace.isTrusted) {
                await this.stop();
                this.setState('restricted');
                return;
            }
            if (this.client && !restart) return;
            await this.stop();
            this.setState('starting');
            const command = await commandFor('languageServer', this.context);
            if (this.disposed) return;
            const client: LanguageClient = new LanguageClient('ferrouiXaml', 'FerroUI XAML', {
                command, transport: TransportKind.stdio,
            }, {
                documentSelector: [{ language: xamlLanguage, scheme: 'file' }],
                initializationOptions: {
                    ferrouiHandlerCommands: true, ferrouiExtractionCommands: vscode.workspace.isTrusted, ferrouiProjectLibrary: true,
                },
                middleware: {
                    provideDocumentFormattingEdits: (document, options, token) =>
                        xamlFormattingEdits(client, document, options, token),
                    provideDocumentRangeFormattingEdits: (document, range, options, token) =>
                        xamlFormattingEdits(client, document, options, token, range),
                    workspace: {
                        willRenameFiles: (event, next) => {
                            const [file] = event.files;
                            const prepared = event.files.length === 1 && this.reviewedMove?.from === file.oldUri.toString()
                                && this.reviewedMove.to === file.newUri.toString();
                            return prepared ? Promise.resolve(undefined) : next(event);
                        },
                    },
                    provideDefinition: async (document, position, token, next) => {
                        const declaration = await this.eventDefinition?.(document, position, token);
                        if (declaration) return declaration;
                        try {
                            const locations = await projectDefinition(client, document, position, token);
                            if (locations) return locations;
                        } catch (error) {
                            if (token.isCancellationRequested) return [];
                            this.channel.appendLine(`Rust source navigation: ${errorMessage(error)}`);
                            return [];
                        }
                        return next(document, position, token);
                    },
                },
                synchronize: { configurationSection: 'ferroui', fileEvents: this.watch },
                outputChannel: this.channel,
            });
            this.client = client;
            try {
                client.onNotification('ferroui/projectLibraryChanged', () => this.libraryChanged.fire());
                await client.start();
                for (const metadata of this.projects.values()) await this.publishMetadata(client, metadata);
                if (restart) this.libraryChanged.fire();
                this.notifiedFailure = false;
                this.setState('ready');
            } catch (error) {
                await this.stop();
                throw error;
            }
        }).catch(error => {
            const message = errorMessage(error);
            this.channel.appendLine(`XAML language server: ${message}`);
            this.setState('error', message);
            this.notifyStartFailure(message);
        });
        return this.transition;
    }

    updateProject(metadata: ProjectMetadata): void {
        this.projects.set(metadata.manifest, metadata);
        this.transition = this.transition.then(async () => {
            if (this.client && !this.disposed && this.projects.get(metadata.manifest) === metadata) {
                await this.publishMetadata(this.client, metadata);
            }
        });
    }

    async handlerRequest<T>(method: HandlerMethod, params: object): Promise<T> {
        await this.start();
        const client = this.client;
        if (client?.initializeResult?.capabilities.experimental?.ferrouiEventHandlers !== true) {
            throw new Error('Use a FerroUI XAML language server that supports event handlers.');
        }
        return client.sendRequest<T>(`ferroui/${method}`, params);
    }

    async commandBindingRequest<T>(method: 'commandBindings' | 'planCommandBinding', params: object): Promise<T> {
        await this.start();
        const client = this.client;
        if (client?.initializeResult?.capabilities.experimental?.ferrouiCommandBindings !== true) {
            throw new Error('Update the FerroUI XAML language server to edit command bindings.');
        }
        return client.sendRequest<T>(`ferroui/${method}`, params);
    }

    async dictionaryRequest<T>(method: DictionaryMethod, params: object): Promise<T> {
        await this.start();
        const client = this.client;
        if (client?.initializeResult?.capabilities.experimental?.ferrouiDictionaryExtraction !== true) {
            throw new Error('Use a FerroUI XAML language server that supports resource extraction.');
        }
        return client.sendRequest<T>(`ferroui/${method}`, params);
    }

    async resourceRenameRequest<T>(method: 'resourceRenameTarget' | 'planResourceRename', params: object): Promise<T> {
        await this.start();
        const client = this.client;
        if (client?.initializeResult?.capabilities.experimental?.ferrouiResourceRename !== true) {
            throw new Error('Use a FerroUI XAML language server that supports reviewed resource renames.');
        }
        return client.sendRequest<T>(`ferroui/${method}`, params);
    }

    async resourceMoveRequest<T>(method: 'resourceMoveTarget' | 'planResourceMove', params: object, signal?: AbortSignal): Promise<T> {
        await this.start();
        signal?.throwIfAborted();
        const client = this.client;
        if (client?.initializeResult?.capabilities.experimental?.ferrouiResourceMove !== true) {
            throw new Error('Update the FerroUI XAML language server to review resource moves.');
        }
        const cancellation = new vscode.CancellationTokenSource();
        const abort = () => cancellation.cancel();
        signal?.addEventListener('abort', abort);
        try {
            return await client.sendRequest<T>(`ferroui/${method}`, params, cancellation.token);
        } finally {
            signal?.removeEventListener('abort', abort);
            cancellation.dispose();
        }
    }

    async projectLibraryRequest<T>(method: 'projectLibrary' | 'resolveProjectLibrary', params: object, signal: AbortSignal): Promise<T> {
        await this.start();
        signal.throwIfAborted();
        const client = this.client;
        if (client?.initializeResult?.capabilities.experimental?.ferrouiProjectLibrary !== true) {
            throw new Error('Update the FerroUI XAML language server to browse project definitions.');
        }
        const cancellation = new vscode.CancellationTokenSource();
        const abort = () => cancellation.cancel();
        signal.addEventListener('abort', abort, { once: true });
        try { return await client.sendRequest<T>(`ferroui/${method}`, params, cancellation.token); }
        finally {
            signal.removeEventListener('abort', abort);
            cancellation.dispose();
        }
    }

    async registeredPropertyRequest<T>(method: 'registeredPropertyTarget' | 'planRegisteredPropertyRename', params: object): Promise<T> {
        await this.start();
        const client = this.client;
        if (client?.initializeResult?.capabilities.experimental?.ferrouiRegisteredPropertyRename !== true) {
            throw new Error('Use a FerroUI XAML language server that supports reviewed property renames.');
        }
        return client.sendRequest<T>(`ferroui/${method}`, params);
    }

    async registeredTypeRequest<T>(method: 'registeredTypeTarget' | 'planRegisteredTypeRename' | 'completeRegisteredTypeRename', params: object): Promise<T> {
        await this.start();
        const client = this.client;
        if (client?.initializeResult?.capabilities.experimental?.ferrouiRegisteredTypeRename !== true) {
            throw new Error('Use a FerroUI XAML language server that supports reviewed type renames.');
        }
        return client.sendRequest<T>(`ferroui/${method}`, params);
    }

    async planFileMove(from: vscode.Uri, to: vscode.Uri, sourceDrafts: readonly FileMoveDraft[]): Promise<FileMovePlan> {
        await this.start();
        const client = this.client;
        if (client?.initializeResult?.capabilities.experimental?.ferrouiFileMoveSaved !== true) {
            throw new Error('Update the FerroUI XAML language server to review Rust, stage set, and scenario references.');
        }
        return client.sendRequest<FileMovePlan>('ferroui/planFileMove', { from: from.toString(), to: to.toString(), sourceDrafts });
    }

    async planAssetMove(from: vscode.Uri, to: vscode.Uri, sourceDrafts: readonly FileMoveDraft[]): Promise<FileMovePlan> {
        await this.start();
        const client = this.client;
        if (client?.initializeResult?.capabilities.experimental?.ferrouiAssetMove !== true) {
            throw new Error('Update the FerroUI XAML language server to review asset moves.');
        }
        return client.sendRequest<FileMovePlan>('ferroui/planAssetMove', { from: from.toString(), to: to.toString(), sourceDrafts });
    }

    async completeFileMove(from: vscode.Uri, to: vscode.Uri, sourceDrafts: readonly FileMoveDraft[], review: string, resolutions: FileMoveRustResolution[]): Promise<FileMovePlan> {
        const client = this.client;
        if (client?.initializeResult?.capabilities.experimental?.ferrouiFileMoveRustSymbols !== true) {
            throw new Error('Update the FerroUI XAML language server to review compiled Rust symbols.');
        }
        return client.sendRequest<FileMovePlan>('ferroui/completeFileMove', {
            from: from.toString(), to: to.toString(), sourceDrafts, review, resolutions,
        });
    }

    async withReviewedFileMove<T>(from: vscode.Uri, to: vscode.Uri, apply: () => PromiseLike<T>): Promise<T> {
        if (this.reviewedMove) throw new Error('A reviewed XAML file move is already being applied.');
        this.reviewedMove = { from: from.toString(), to: to.toString() };
        try { return await apply(); }
        finally { this.reviewedMove = undefined; }
    }

    private async publishMetadata(client: LanguageClient, metadata: ProjectMetadata) {
        if (client.initializeResult?.capabilities.experimental?.ferrouiProjectMetadata !== true) return;
        try { await client.sendRequest('ferroui/projectMetadata', metadata); }
        catch (error) { this.channel.appendLine(`Project XAML metadata: ${errorMessage(error)}`); }
    }

    private setState(state: 'idle' | 'starting' | 'ready' | 'restricted' | 'error', error?: string): void {
        this.state = state;
        this.lastError = error;
        this.updateStatusBar();
    }

    private updateStatusBar(): void {
        if (this.disposed) return;
        const active = vscode.window.activeTextEditor?.document.languageId === xamlLanguage;
        const hasOpenXaml = active || vscode.workspace.textDocuments.some(document => document.languageId === xamlLanguage);
        if (this.state === 'idle' || (!active && !(hasOpenXaml && (this.state === 'error' || this.state === 'restricted')))) {
            this.statusBar.hide();
            return;
        }
        if (this.state === 'starting') {
            this.statusBar.command = 'ferroui.showLanguageOutput';
            this.statusBar.text = '$(loading~spin) FerroUI XAML';
            this.statusBar.tooltip = 'Starting FerroUI XAML language server…';
            this.statusBar.backgroundColor = undefined;
        } else if (this.state === 'ready') {
            this.statusBar.command = 'ferroui.showLanguageOutput';
            this.statusBar.text = '$(check) FerroUI XAML';
            this.statusBar.tooltip = 'FerroUI XAML language server running (click to show output)';
            this.statusBar.backgroundColor = undefined;
        } else if (this.state === 'restricted') {
            this.statusBar.command = 'workbench.trust.manage';
            this.statusBar.text = '$(shield) FerroUI XAML (Restricted)';
            this.statusBar.tooltip = 'Limited mode in untrusted workspace: grammar, snippets, and schemas active; click to manage Workspace Trust for native helpers.';
            this.statusBar.backgroundColor = undefined;
        } else {
            this.statusBar.command = 'ferroui.showLanguageOutput';
            this.statusBar.text = '$(warning) FerroUI XAML';
            this.statusBar.tooltip = this.lastError
                ? `FerroUI XAML language server unavailable: ${this.lastError}`
                : 'FerroUI XAML language server unavailable (click to show output)';
            this.statusBar.backgroundColor = new vscode.ThemeColor('statusBarItem.warningBackground');
        }
        this.statusBar.show();
    }

    private notifyStartFailure(message: string): void {
        if (this.disposed || this.notifiedFailure || this.context.extensionMode === vscode.ExtensionMode.Test) return;
        this.notifiedFailure = true;
        void vscode.window.showWarningMessage(
            `FerroUI XAML language server could not start: ${message}`,
            'Show Output',
            'Configure Path',
            'Retry',
        ).then(choice => {
            if (choice === 'Show Output') this.channel.show(true);
            else if (choice === 'Configure Path') void vscode.commands.executeCommand('workbench.action.openSettings', 'ferroui.languageServer.path');
            else if (choice === 'Retry') void this.start(true);
        });
    }

    private async stop(): Promise<void> {
        const client = this.client;
        this.client = undefined;
        if (client) await client.dispose();
    }

    dispose(): void {
        this.disposed = true;
        this.statusBar.dispose();
        this.editorWatcher.dispose();
        this.watch.dispose();
        this.libraryChanged.dispose();
        void this.transition.then(() => this.stop()).catch(error => this.channel.appendLine(errorMessage(error)));
    }
}
