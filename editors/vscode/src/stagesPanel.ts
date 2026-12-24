import { Buffer } from 'node:buffer';
import { createHash } from 'node:crypto';
import { setTimeout as delay } from 'node:timers/promises';
import * as path from 'node:path';
import * as vscode from 'vscode';
import type { BuiltProjects } from './builtProjects';
import type { DesignerPanel } from './designerPanel';
import { DesignerDependencies, dirtyPreviewSources, xamlPath } from './designerDependencies';
import { NativePreview } from './nativePreview';
import { errorMessage, type Range, type Source } from './protocol';
import { fitStageCamera, type FromStages, type NativeStageChange, type PrototypeCommand, type PrototypeEdit, type PrototypeInput, type PrototypeScene, type StageCamera, type StageChange, type StageComparisonRequest, type StageDocument, type StageInfo, type StageKeyboard, type StageManifest, type StageModel, type StagePointerInput, type StageTarget, type StagesRequest, type ToStages } from './stagesProtocol';
import type { DefinitionStageAddition, SourceAnchor } from './stagesProtocol';
import { pickStageCheck } from './stageChecksPicker';
import { chooseStageBreakpoint } from './stageBreakpointPicker';
import type { StageBreakpointEdit, StageBreakpointEditResult } from './stageBreakpointProtocol';
import { chooseStageComparison, reviewStageComparison } from './stageComparisonPicker';
import { StageSourceDiffs } from './stageSourceDiffs';
import { dimensions, editStageEnvironment } from './stageEnvironmentPicker';
import { StageFrames } from './stageFrames';
import { editPrototype } from './stagePrototypeEditor';
import { chooseStageState } from './stageStatePicker';
import { editStageSample } from './stageTemplateVariants';
import { sameStageSource, stageSourceUris, stageUsesSource, retargetStageManifest, type StageFileMove } from './stageSourceMoves';
import { StageViewState, type SavedStageView } from './stageViewState';
import { choose, editText } from './studioContext';
import { applyTextEdits, asRange, languageOf, sourceOf } from './textDocument';
import { stagesHtml, webviewOptions } from './view';
import { isWorkspaceFile, resolveWorkspaceFile } from './workspacePaths';

const stageView = 'ferroui.stages';
type EditorStageChange = StageChange | DefinitionStageAddition;

export class StagesPanel implements vscode.Disposable {
    private readonly subscriptions: vscode.Disposable[];
    private readonly views = new Set<StageSession>();
    private readonly sourceDiffs = new StageSourceDiffs();

    constructor(private readonly context: vscode.ExtensionContext, private readonly output: vscode.OutputChannel,
        private readonly projects: BuiltProjects) {
        const xaml = vscode.workspace.createFileSystemWatcher('**/*.[xX][aA][mM][lL]');
        const fileChanged = (uri: vscode.Uri) => this.views.forEach(session => session.fileChanged(uri));
        this.subscriptions = [
            this.sourceDiffs,
            xaml, xaml.onDidChange(fileChanged), xaml.onDidCreate(fileChanged), xaml.onDidDelete(fileChanged),
            vscode.workspace.onDidRenameFiles(event => {
                for (const move of event.files) {
                    if (!xamlPath(move.oldUri) || !xamlPath(move.newUri) || !vscode.workspace.getWorkspaceFolder(move.newUri)) continue;
                    this.views.forEach(session => session.followMove(move));
                }
            }),
            vscode.commands.registerCommand('ferroui.openStages', () => {
                const editor = vscode.window.activeTextEditor;
                if (!editor || !languageOf(editor.document)) {
                    void vscode.window.showErrorMessage('Open a FerroUI XAML or Rust file to compare stages.');
                    return;
                }
                this.open(editor.document, editor.selection.active);
            }),
            vscode.window.registerWebviewPanelSerializer(stageView, { deserializeWebviewPanel: async (panel, state) => {
                try {
                    const serialized = state as { uri?: unknown } | undefined;
                    if (typeof serialized?.uri !== 'string') { panel.dispose(); return; }
                    const uri = vscode.Uri.parse(serialized.uri, true);
                    if (!await isWorkspaceFile(uri) || this.find(uri)) { panel.dispose(); return; }
                    this.attach(panel, await vscode.workspace.openTextDocument(uri), new vscode.Position(0, 0));
                } catch { panel.dispose(); }
            } }),
        ];
    }

    open(document: vscode.TextDocument, caret: vscode.Position, empty = false): StageSession {
        const previous = this.find(document.uri);
        if (previous) { previous.panel.reveal(); return previous; }
        const panel = vscode.window.createWebviewPanel(stageView, `Stages · ${path.basename(document.fileName)}`,
            { viewColumn: vscode.ViewColumn.Beside, preserveFocus: true },
            { ...webviewOptions(this.context.extensionUri), retainContextWhenHidden: true });
        return this.attach(panel, document, caret, empty);
    }

    async addDefinition(panel: DesignerPanel, token: number, signal: AbortSignal): Promise<StageModel> {
        const configuration = await panel.captureStageDefinition(token, signal);
        const document = panel.document;
        if (configuration.target.kind !== 'definition' || !sameStageSource(document.uri, vscode.Uri.parse(configuration.source_uri, true))) {
            throw new Error('The rendered definition no longer matches this source.');
        }
        const validate = () => {
            signal.throwIfAborted();
            if (!panel.canPinDefinition(token)) throw new Error('The definition changed. Pin it from the current Design preview.');
        };
        validate();
        const board = this.open(document, new vscode.Position(0, 0), true);
        const { epoch } = await board.wait(signal);
        return board.addDefinition({ action: 'addDefinition', configuration, epoch }, signal, validate);
    }

    board(uri: vscode.Uri): StageSession {
        const board = this.find(uri);
        if (!board) throw new Error('Open Stages for this design first.');
        return board;
    }

    async layoutTargets(uri: vscode.Uri, signal: AbortSignal): Promise<StageInfo[]> {
        const model = await this.find(uri)?.inspect(signal);
        return model?.stages.filter(card => card.status.state === 'ready'
            && sameStageSource(uri, vscode.Uri.parse(card.configuration.source_uri, true))) ?? [];
    }

    private attach(panel: vscode.WebviewPanel, document: vscode.TextDocument, caret: vscode.Position, empty = false): StageSession {
        const session = new StageSession(panel, document, caret, this.context, this.output, this.projects, this.sourceDiffs, empty);
        this.views.add(session);
        panel.onDidDispose(() => this.views.delete(session));
        return session;
    }

    private find(uri: vscode.Uri): StageSession | undefined {
        return [...this.views].find(session => sameStageSource(session.uri, uri));
    }

    dispose(): void {
        this.subscriptions.forEach(subscription => subscription.dispose());
        this.views.forEach(session => session.panel.dispose());
    }
}

class StageSession {
    private readonly dependencies = new DesignerDependencies(false, () => this.schedule());
    private readonly viewState = new StageViewState();
    private readonly frames = new StageFrames(
        async target => (await this.getClient()).stageImage(target),
        (target, image) => this.post({ type: 'image', ...target, image }),
        error => this.report(error),
    );
    private prototypeFrameRequest?: { client: NativePreview; model: StageModel; frame: number };
    private prototypeFrameTimer?: ReturnType<typeof setTimeout>;
    private capturingPrototype = false;
    private readonly subscriptions: vscode.Disposable[];
    private cacheKey: string;
    private primary: vscode.Uri;
    private readonly sourceMoves: StageFileMove[] = [];
    private nativeManifest?: StageManifest;
    private client?: Promise<NativePreview>;
    private model?: StageModel;
    private modelVersion?: number;
    private modelGeneration?: number;
    private timer?: ReturnType<typeof setTimeout>;
    private generation = 0;
    private ready = false;
    private busy = false;
    private editingBreakpoint = false;
    private disposed = false;
    private workbenchReducedMotion = false;
    private prototypeReducedMotion = false;
    private restore?: SavedStageView;
    private cameraSave?: ReturnType<typeof setTimeout>;

    constructor(readonly panel: vscode.WebviewPanel, private document: vscode.TextDocument,
        private readonly caret: vscode.Position, private readonly context: vscode.ExtensionContext, private readonly output: vscode.OutputChannel,
        private readonly projects: BuiltProjects, private readonly sourceDiffs: StageSourceDiffs, empty: boolean) {
        this.primary = document.uri;
        this.cacheKey = `ferroui.stages:${this.primary.toString()}`;
        const saved = context.workspaceState.get<StageManifest | SavedStageView>(this.cacheKey);
        this.restore = saved ? ('manifest' in saved ? saved : { manifest: saved })
            : empty ? { manifest: { version: 4, stages: [], active: null } } : undefined;
        this.subscriptions = [
            panel.onDidDispose(() => this.dispose()),
            panel.onDidChangeViewState(() => {
                if (!panel.visible || this.modelGeneration !== this.generation) this.schedule();
            }),
            panel.webview.onDidReceiveMessage((message: StagesRequest) => { void this.receive(message); }),
            projects.onDidChange(() => this.schedule()),
            vscode.workspace.onDidChangeTextDocument(event => {
                const language = languageOf(event.document);
                if (!language || !event.contentChanges.length) return;
                this.fileChanged(event.document.uri);
            }),
            vscode.workspace.onDidCloseTextDocument(closed => { if (closed.isDirty) this.fileChanged(closed.uri); }),
        ];
        panel.webview.options = webviewOptions(context.extensionUri);
        panel.webview.html = stagesHtml(panel.webview, context.extensionUri);
    }

    get uri(): vscode.Uri { return this.primary; }

    followMove(move: StageFileMove): void {
        const primary = sameStageSource(this.primary, move.oldUri);
        if (!primary && !this.busy && !this.usesSource(move.oldUri)) return;
        if (primary) {
            this.primary = move.newUri;
            this.panel.title = `Stages · ${path.basename(this.primary.fsPath)}`;
        }
        this.sourceMoves.push(move);
        this.schedule();
    }

    private usesSource(uri: vscode.Uri): boolean {
        return stageUsesSource(this.restore?.manifest ?? this.nativeManifest, uri, this.sourceMoves);
    }

    fileChanged(uri: vscode.Uri): void {
        if (this.dependencies.change(uri) || sameStageSource(this.primary, uri) || this.usesSource(uri)) this.schedule();
    }

    async wait(signal: AbortSignal): Promise<StageModel> {
        const timeout = AbortSignal.any([signal, AbortSignal.timeout(15_000)]);
        for (;;) {
            timeout.throwIfAborted();
            if (this.disposed) throw new Error('The Stages board was closed.');
            if (!this.busy && !this.timer && this.model && this.modelGeneration === this.generation && this.modelVersion === this.document.version) return this.model;
            if (!this.busy && !this.timer) await this.sync();
            await delay(80, undefined, { signal: timeout });
        }
    }

    capture(id: number, epoch: number, signal: AbortSignal) {
        return this.readStage({ id, epoch }, signal, (client, stage) => client.stageImage(stage));
    }

    hotspots(id: number, epoch: number, signal: AbortSignal) {
        return this.readStage({ id, epoch }, signal, (client, stage) => client.stagePrototypeElements(stage));
    }

    checks(id: number, epoch: number, signal: AbortSignal) {
        return this.readStage({ id, epoch }, signal, (client, stage) => client.stageChecks(stage));
    }

    breakpoints(target: StageTarget, signal: AbortSignal) {
        return this.readStage(target, signal, (client, stage) => client.stageBreakpoints(stage));
    }

    async editBreakpoint(request: StageBreakpointEdit, signal: AbortSignal): Promise<StageBreakpointEditResult> {
        if (!vscode.workspace.isTrusted) throw new Error('Editing responsive rules requires a trusted workspace.');
        if (this.editingBreakpoint) throw new Error('A responsive rule edit is already in progress.');
        this.editingBreakpoint = true;
        try {
            const model = await this.wait(signal);
            const stage = this.currentInputStage(model, request);
            const generation = this.generation;
            const plan = await this.readStage(request, signal, client => client.planStageBreakpointEdit(request));
            const uri = vscode.Uri.parse(plan.uri, true);
            if (!sameStageSource(uri, vscode.Uri.parse(stage.configuration.source_uri, true))) {
                throw new Error('The breakpoint edit does not belong to this stage’s source.');
            }
            const document = await vscode.workspace.openTextDocument(uri);
            const version = document.version;
            signal.throwIfAborted();
            this.currentInputStage(model, request);
            const revision = createHash('sha256').update(document.getText(), 'utf8').digest('base64');
            if (!languageOf(document) || revision !== plan.sourceRevision) {
                throw new Error('The breakpoint source changed. Open the rule on the current stage to retry.');
            }
            await applyTextEdits(document, version, plan.edits);
            if (plan.edits.length && generation === this.generation) this.schedule();
            return { uri: document.uri.toString(), version: document.version, edits: plan.edits.length };
        } finally {
            this.editingBreakpoint = false;
        }
    }

    planComparison(request: StageComparisonRequest, signal: AbortSignal) {
        return this.readStage(request.base, signal, client => client.planStageComparison(request));
    }

    layoutSample(target: StageTarget, anchor: SourceAnchor, signal: AbortSignal) {
        return this.readStage(target, signal, client => client.stageLayoutSample(target, anchor));
    }

    async compareSource(target: StageTarget, reference: string, open: boolean, signal: AbortSignal) {
        if (!vscode.workspace.isTrusted) throw new Error('Source comparison requires a trusted workspace.');
        // Source comparison can use the retained card while an invalid draft has no new frame.
        const stage = () => this.model?.stages.find(card => card.id === target.id && card.epoch === target.epoch);
        const source = stage()?.configuration.source_uri;
        if (this.disposed || source === undefined) throw new Error('Read the current stage ID and epoch.');
        const uri = vscode.Uri.parse(source, true);
        const folder = vscode.workspace.getWorkspaceFolder(uri);
        if (!folder || !await isWorkspaceFile(uri)) throw new Error('Open the source file inside the current workspace.');
        const document = await vscode.workspace.openTextDocument(uri);
        const version = document.version;
        signal.throwIfAborted();
        const comparison = await (await this.getClient()).stageSourceComparison({
            workspace: folder.uri.fsPath, path: document.uri.fsPath, reference, current: document.getText(),
        });
        signal.throwIfAborted();
        if (this.disposed || stage()?.configuration.source_uri !== source || this.sourceMoves.some(move => sameStageSource(uri, move.oldUri))
            || document.isClosed || document.version !== version) {
            throw new Error('The stage or source changed. Compare the current draft again.');
        }
        if (open) await this.sourceDiffs.open(comparison, this.panel.viewColumn);
        return { stage: target.id, epoch: target.epoch, comparison };
    }

    stateOptions(id: number, epoch: number, signal: AbortSignal) {
        return this.readStage({ id, epoch }, signal, (client, stage) => client.stageStateOptions(stage));
    }

    fixtureOptions(id: number, epoch: number, signal: AbortSignal) {
        return this.readStage({ id, epoch }, signal, (client, stage) => client.stageFixtureOptions(stage));
    }

    async keyboard(target: StageKeyboard, signal: AbortSignal) {
        const model = await this.wait(signal);
        return this.applyKeyboard(await this.getClient(), model, target, signal);
    }

    async contact(target: StagePointerInput, signal: AbortSignal) {
        const model = await this.wait(signal);
        signal.throwIfAborted();
        await this.applyContact(await this.getClient(), model, target, true);
        signal.throwIfAborted();
        return { interacted: true };
    }

    private async applyContact(client: NativePreview, model: StageModel, target: StagePointerInput, automation: boolean) {
        // An unrelated card can be publishing a new model while a contact is
        // captured. Deliver against the current card identity and let the helper
        // reject it if that specific card has changed.
        const accepted = automation ? model : this.model ?? model;
        const stage = this.currentInputStage(accepted, target, !automation);
        const generation = this.generation;
        await client.stageContact(target, automation);
        if (generation === this.generation) this.frames.request(stage);
    }

    private async applyKeyboard(client: NativePreview, model: StageModel, target: StageKeyboard, signal: AbortSignal,
        allowBoardChange = false) {
        signal.throwIfAborted();
        const stage = this.currentInputStage(model, target, allowBoardChange);
        // Pointer and keyboard requests enter the same native stdio queue. A
        // click sent just before a key can establish the native focus target.
        const focus = await client.stageKeyboard(target);
        this.currentInputStage(model, target, allowBoardChange);
        this.post({ type: 'keyboardFocus', id: stage.id, epoch: stage.epoch, focus });
        this.frames.request(stage);
        signal.throwIfAborted();
        return focus;
    }

    private currentInputStage(model: StageModel, target: StageTarget, allowBoardChange = false): StageInfo {
        if ((this.busy && !allowBoardChange) || this.timer || this.disposed || this.model !== model
            || this.modelGeneration !== this.generation || this.modelVersion !== this.document.version) {
            throw new Error('The stage changed. Use its current frame.');
        }
        const stage = model.stages.find(entry => entry.id === target.id && entry.epoch === target.epoch);
        if (!stage) throw new Error('Read the current stage ID and epoch.');
        return stage;
    }

    private async readStage<T>(target: StageTarget, signal: AbortSignal, read: (client: NativePreview, target: StageTarget) => Promise<T>): Promise<T> {
        const model = await this.wait(signal);
        if (!model.stages.some(stage => stage.id === target.id && stage.epoch === target.epoch)) throw new Error('Read the current stage ID and epoch.');
        const generation = this.generation;
        const value = await read(await this.getClient(), target);
        signal.throwIfAborted();
        if (this.model !== model || generation !== this.generation || this.modelVersion !== this.document.version || this.disposed) {
            throw new Error('The stage changed. Open its current frame.');
        }
        return value;
    }

    async applyChange(change: StageChange, signal: AbortSignal): Promise<StageModel> {
        if ((change as EditorStageChange).action === 'addDefinition') throw new Error('Pin a definition from its current Design preview.');
        return this.commitChange(change, signal);
    }

    addDefinition(change: DefinitionStageAddition, signal: AbortSignal, validate: () => void): Promise<StageModel> {
        return this.commitChange(change, signal, validate);
    }

    private async commitChange(change: EditorStageChange, signal: AbortSignal, validate?: () => void): Promise<StageModel> {
        const before = await this.wait(signal);
        validate?.();
        if (before.epoch !== change.epoch || this.busy) throw new Error('Read the current Stages board first.');
        if (change.action === 'camera') {
            signal.throwIfAborted();
            this.setCamera(before, change.target, change.camera);
            return before;
        }
        const generation = this.generation;
        this.busy = true;
        this.dependencies.start();
        try {
            const client = await this.getClient();
            const check = () => {
                signal.throwIfAborted();
                if (generation !== this.generation || this.disposed) throw new Error('The stage set changed. Repeat the change on its current board.');
                validate?.();
            };
            const model = await this.editStageSet(change, client, check);
            this.nativeManifest = model.manifest;
            this.viewState.reconcile(model, change.action === 'restore' ? { manifest: change.manifest } : undefined);
            if (this.dependencies.accept(model.dependencies ?? [])) this.schedule();
            await this.publish(model, client, generation);
            return model;
        } finally {
            this.dependencies.stop();
            this.busy = false;
            if (generation !== this.generation) this.schedule();
        }
    }

    private async editStageSet(change: Exclude<EditorStageChange, { action: 'camera' }>, client: NativePreview, check: () => void) {
        if (change.action === 'restore') {
            const manifest = change.manifest;
            if (!Array.isArray(manifest?.stages) || manifest.stages.length > 16
                || manifest.stages.some(stage => typeof stage?.source_uri !== 'string')) {
                throw new Error('Open a valid Studio stage set with up to 16 stages.');
            }
            const { active, additional, localSources } = await this.stageDocuments(this.document, client, manifest);
            check();
            return client.syncStages(active, manifest, additional, localSources);
        }
        const request = await this.nativeChange(change, client);
        check();
        return client.editStages(request);
    }

    private async nativeChange(change: Exclude<EditorStageChange, { action: 'camera' | 'restore' }>, client: NativePreview): Promise<NativeStageChange> {
        if (change.action === 'addDefinition') {
            const paths = [...new Set(stageSourceUris(change.configuration))];
            const sources = await Promise.all(paths.map(uri => uri === change.configuration.source_uri
                ? this.stageDocument(this.document, uri, client) : this.readStageDocument(uri, client)));
            const localSources = dirtyPreviewSources(paths.map(uri => vscode.Uri.parse(uri, true)));
            return { ...change, sources, localSources };
        }
        if (change.action !== 'add') return change;
        const { action, epoch, name, width, height, dark, sourcePath } = change;
        if (sourcePath === undefined) return { action, epoch, name, width, height, dark };
        if (typeof sourcePath !== 'string') throw new Error('Choose a source file inside the workspace.');
        const document = await vscode.workspace.openTextDocument(await resolveWorkspaceFile(sourcePath));
        const language = languageOf(document);
        if (!language) throw new Error('Choose a FerroUI XAML or Rust file.');
        const caret = vscode.window.visibleTextEditors.find(editor => editor.document === document)?.selection.active
            ?? new vscode.Position(0, 0);
        const source = await client.inProject(sourceOf(document, language, caret), this.projects.forDocument(document.uri));
        const localSources = client.capabilities.stageIncludes ? dirtyPreviewSources([document.uri]) : undefined;
        return { action, epoch, name, width, height, dark, source: stageDocument(source, document.uri), localSources };
    }

    async controlPrototype(epoch: number, command: PrototypeCommand, signal: AbortSignal, frame?: number) {
        const model = await this.wait(signal);
        if (model.epoch !== epoch) throw new Error('Read the current stage set before controlling its flow.');
        const client = await this.getClient();
        this.checkPrototypeFrame(model, frame);
        const preference = command.action === 'start' || command.action === 'setReducedMotion' ? command.reducedMotion ?? false : undefined;
        const request = preference !== undefined && client.capabilities.prototypeTransitions
            ? { ...command, reducedMotion: preference || this.workbenchReducedMotion } : command;
        const scene = await client.stagePrototype(epoch, request, frame);
        this.checkPrototypeFrame(model);
        if (preference !== undefined) this.prototypeReducedMotion = preference;
        this.publishPrototype(client, model, scene);
        return scene;
    }

    async inspect(signal: AbortSignal): Promise<StageModel> {
        const model = await this.wait(signal);
        const frame = model.prototype?.frame;
        if (model.prototype?.animating && frame !== undefined) {
            const client = await this.getClient();
            this.checkPrototypeFrame(model, frame);
            const scene = await client.prototypeState(frame);
            this.checkPrototypeFrame(model, frame);
            signal.throwIfAborted();
            if (!scene?.animating) this.publishPrototype(client, model, scene);
        }
        return model;
    }

    async prototypeImage(frame: number, signal: AbortSignal) {
        const model = await this.wait(signal);
        const client = await this.getClient();
        this.checkPrototypeFrame(model, frame);
        const image = await client.prototypeImage(frame);
        this.checkPrototypeFrame(model, frame);
        signal.throwIfAborted();
        return image;
    }

    async prototypeInput(frame: number, input: PrototypeInput, signal: AbortSignal) {
        const model = await this.wait(signal);
        const client = await this.getClient();
        signal.throwIfAborted();
        return this.applyPrototypeInput(client, model, frame, input, true);
    }

    private async applyPrototypeInput(client: NativePreview, model: StageModel, frame: number, input: PrototypeInput, automation: boolean) {
        this.checkPrototypeFrame(model, frame);
        const report = await client.prototypeInput(frame, input, automation);
        this.checkPrototypeFrame(model, frame);
        this.publishPrototype(client, model, report.scene);
        if (report.scene?.frame !== undefined && (input.kind === 'keyboard' || report.scene.frame !== frame)) {
            this.post({ type: 'prototypeFocus', frame: report.scene.frame, focus: report.focus });
        }
        return report;
    }

    private checkPrototypeFrame(model: StageModel, frame?: number): void {
        if (this.model !== model || this.modelGeneration !== this.generation || this.modelVersion !== this.document.version
            || this.disposed || (frame !== undefined && model.prototype?.frame !== frame)) {
            throw new Error('The prototype changed. Use its current frame.');
        }
    }

    private publishPrototype(client: NativePreview, model: StageModel, scene: PrototypeScene | null): void {
        const previous = model.prototype;
        model.prototype = scene;
        if (previous?.frame !== scene?.frame || scene?.frame === undefined || previous?.animating !== scene?.animating
            || previous?.links?.join() !== scene?.links?.join()
            || previous?.diagnostics?.join('\n') !== scene?.diagnostics?.join('\n')) {
            this.post({ type: 'prototype', scene });
        }
        if (client.capabilities.prototypeNativePlayer && scene?.frame !== undefined) {
            this.prototypeFrameRequest = { client, model, frame: scene.frame };
            this.schedulePrototypeFrame();
        }
    }

    private schedulePrototypeFrame(): void {
        if (this.disposed || !this.prototypeFrameRequest || this.capturingPrototype || this.prototypeFrameTimer) return;
        this.prototypeFrameTimer = setTimeout(async () => {
            this.prototypeFrameTimer = undefined;
            const request = this.prototypeFrameRequest;
            this.prototypeFrameRequest = undefined;
            if (!request || this.disposed) return;
            const { client, model, frame } = request;
            this.capturingPrototype = true;
            try {
                this.checkPrototypeFrame(model, frame);
                const image = await client.prototypeImage(frame);
                this.checkPrototypeFrame(model, frame);
                this.post({ type: 'prototypeImage', frame, image });
                if (image.animating && this.panel.visible) {
                    this.prototypeFrameRequest ??= request;
                } else if (image.animating === false && model.prototype?.animating) {
                    model.prototype = { ...model.prototype, animating: false };
                    this.post({ type: 'prototype', scene: model.prototype });
                }
            } catch (error) {
                if (this.model === model && this.modelGeneration === this.generation && model.prototype?.frame === frame) this.report(error);
            } finally {
                this.capturingPrototype = false;
                this.schedulePrototypeFrame();
            }
        }, 24);
    }

    private schedule(): void {
        if (this.modelGeneration === this.generation) {
            if (this.model?.keyboardInput || this.model?.pointerInput || this.model?.breakpoints) this.post({ type: 'inputUnavailable' });
            if (this.model?.pointerInput) void this.client?.then(client => client.cancelStageContacts()).catch(() => {});
        }
        this.frames.clear();
        this.generation++;
        clearTimeout(this.timer);
        this.timer = undefined;
        if (this.ready && this.panel.visible && !this.disposed) this.timer = setTimeout(() => { this.timer = undefined; void this.sync(); }, 170);
    }

    private async sync(): Promise<void> {
        if (this.busy || this.disposed) return;
        const generation = this.generation;
        const uri = this.primary;
        this.busy = true;
        this.dependencies.start();
        try {
            const client = await this.getClient();
            const retargeted = this.document.uri.toString() !== uri.toString();
            if (retargeted && !await isWorkspaceFile(uri)) throw new Error('Open the moved stage source inside its workspace.');
            const document = !retargeted && !this.document.isClosed
                ? this.document : await vscode.workspace.openTextDocument(uri);
            if (generation !== this.generation || this.disposed) return;
            const pending = this.restore;
            const moveCount = this.sourceMoves.length;
            const { manifest, bindings } = retargetStageManifest(pending?.manifest ?? this.nativeManifest, this.sourceMoves);
            const replaceBoard = pending !== undefined || (bindings !== undefined && !client.capabilities.stageSourceMoves);
            const { active, additional, localSources } = await this.stageDocuments(document, client, manifest);
            if (generation !== this.generation || this.disposed) return;
            const model = await client.syncStages(active, replaceBoard ? manifest : undefined, additional, localSources,
                replaceBoard ? undefined : bindings);
            this.document = document;
            this.nativeManifest = model.manifest;
            this.viewState.reconcile(model, replaceBoard ? pending ?? (this.model && this.viewState.snapshot(this.model)) : undefined);
            this.sourceMoves.splice(0, moveCount);
            if (pending === this.restore) this.restore = undefined;
            if (this.dependencies.accept(model.dependencies ?? [])) this.schedule();
            await this.publish(model, client, generation);
        } catch (error) { if (generation === this.generation) this.report(error); }
        finally {
            this.dependencies.stop();
            this.busy = false;
            if (generation !== this.generation) this.schedule();
        }
    }

    private async publish(model: StageModel, client: NativePreview, generation: number): Promise<void> {
        if (generation !== this.generation || this.disposed) return;
        model.keyboardInput = client.capabilities.stageKeyboard === true;
        model.pointerInput = client.capabilities.stagePointerInput === true;
        model.stageArrangement = client.capabilities.stageArrangement === true;
        model.sourceComparison = client.capabilities.stageSourceComparison === true && vscode.workspace.isTrusted;
        model.definitionStageCapture = client.capabilities.definitionStageCapture === true;
        model.breakpoints = client.capabilities.stageBreakpoints === true;
        model.prototypeTransitions = client.capabilities.prototypeTransitions === true;
        this.model = model;
        this.modelVersion = this.document.version;
        this.modelGeneration = generation;
        const key = `ferroui.stages:${this.document.uri.toString()}`;
        const previousKey = this.cacheKey;
        this.cacheKey = key;
        await this.saveViewState(model);
        if (previousKey !== key) await this.context.workspaceState.update(previousKey, undefined);
        if (generation !== this.generation || this.model !== model || this.disposed) return;
        this.post({ type: 'model', uri: this.document.uri.toString(), model });
        this.publishPrototype(client, model, model.prototype);
        this.frames.setStages(model.stages);
    }

    private saveViewState(model: StageModel): Thenable<void> {
        clearTimeout(this.cameraSave);
        this.cameraSave = undefined;
        return this.context.workspaceState.update(this.cacheKey, this.viewState.snapshot(model));
    }

    private setCamera(model: StageModel, target: StageTarget, camera: StageCamera, scrollRevision?: number): void {
        if (this.disposed || this.model !== model) throw new Error('Read the current Stages board first.');
        const state = this.viewState.setCamera(model, target, camera, scrollRevision);
        if (!state) return;
        if (scrollRevision === undefined) this.post({ type: 'stageCamera', id: target.id, epoch: target.epoch, ...state });
        clearTimeout(this.cameraSave);
        this.cameraSave = setTimeout(() => {
            if (this.model) void Promise.resolve(this.saveViewState(this.model)).catch(error => this.report(error));
        }, 180);
    }

    private async chooseZoom(model: StageModel, target: StageTarget): Promise<void> {
        const stage = model.stages.find(stage => stage.id === target.id && stage.epoch === target.epoch);
        if (!stage || !model.cameraZooms) return;
        const choice = await choose(`Zoom ${stage.configuration.name}`, [
            { label: 'Fit', description: 'Fit preview in the card', zoom: null },
            ...model.cameraZooms.map(zoom => ({ label: `${zoom}%`, zoom })),
        ]);
        // A sibling can update during the picker. The selected card still has
        // to exist with the exact epoch shown when the picker was opened.
        if (choice && this.model) this.setCamera(this.model, target, { ...fitStageCamera, zoom_percent: choice.zoom });
    }

    private async receive(message: StagesRequest): Promise<void> {
        if (message.type === 'ready') { this.ready = true; this.schedule(); return; }
        if (message.type === 'stageScroll' || message.type === 'chooseStageZoom') {
            const model = this.model;
            if (!model || this.disposed) return;
            try {
                const target = { id: message.id, epoch: message.epoch };
                if (message.type === 'stageScroll' && Number.isSafeInteger(message.revision)) this.setCamera(model, target, message.camera, message.revision);
                else if (message.type === 'chooseStageZoom') await this.chooseZoom(model, target);
            } catch (error) { if (message.type === 'chooseStageZoom') this.report(error); }
            return;
        }
        if (message.type === 'prototypeMotionPreference') {
            this.workbenchReducedMotion = message.reduced === true;
            const model = this.model;
            if (model?.prototypeTransitions && model.prototype?.frame !== undefined) {
                try {
                    await this.controlPrototype(model.epoch, { action: 'setReducedMotion', reducedMotion: this.prototypeReducedMotion },
                        AbortSignal.timeout(15_000), model.prototype.frame);
                } catch (error) {
                    if (model === this.model && model.prototype) this.report(error);
                }
            }
            return;
        }
        if (!this.model || this.disposed) return;
        const compareSource = message.type === 'edit' && message.field === 'compareSource';
        if (!compareSource && ((this.busy && message.type !== 'contact' && message.type !== 'keyboard') || this.timer
            || this.modelGeneration !== this.generation || this.modelVersion !== this.document.version)) return;
        const model = this.model;
        const generation = this.generation;
        try {
            if (message.type === 'moveStage') {
                const { epoch, index, target } = message;
                await this.applyChange({ action: 'move', epoch, index, target }, AbortSignal.timeout(15_000));
                return;
            }
            const client = await this.getClient();
            if (message.type === 'prototype') {
                const command = message.command ?? await this.chooseFlow(model);
                if (command && generation === this.generation) {
                    await this.controlPrototype(model.epoch, command, AbortSignal.timeout(15_000), message.frame);
                }
                return;
            }
            if (message.type === 'prototypeInput') {
                await this.applyPrototypeInput(client, model, message.frame, message.input, false);
                return;
            }
            if (message.type === 'editPrototype' || message.type === 'revealTrigger') {
                if (message.epoch !== model.epoch) throw new Error('The prototype changed. Use its current graph.');
                if (message.type === 'revealTrigger') {
                    await this.revealPrototypeTrigger(model, message.index, generation);
                } else {
                    const change = await this.editPrototype(model, message.edit);
                    if (change && generation === this.generation && model === this.model) {
                        await this.applyChange(change, AbortSignal.timeout(15_000));
                    }
                }
                return;
            }
            if (message.type === 'keyboard') {
                await this.applyKeyboard(client, model, message, AbortSignal.timeout(15_000), true);
                return;
            }
            if (message.type === 'contact') {
                await this.applyContact(client, model, message, false);
                return;
            }
            if (message.type === 'pointer') {
                const stage = this.currentInputStage(model, message);
                const result = await client.stagePointer(message);
                this.currentInputStage(model, message);
                if (result.prototype) {
                    model.prototype = result.prototype;
                    this.post({ type: 'prototype', scene: result.prototype });
                }
                if (result.range && result.uri) {
                    await this.revealStageSource(result.uri, result.range, generation);
                }
                if (result.interacted) this.frames.request(stage);
                return;
            }
            if (message.type === 'checks') {
                const stage = this.currentInputStage(model, message);
                const checks = await this.checks(message.id, message.epoch, AbortSignal.timeout(15_000));
                const range = await pickStageCheck(stage.configuration.name, checks);
                if (range) {
                    this.currentInputStage(model, message);
                    await this.revealStageSource(checks.uri, range, generation);
                }
                return;
            }
            if (message.type === 'saveManifest') {
                const uri = await vscode.window.showSaveDialog({ filters: { 'FerroUI stage set': ['ferrostages', 'json'] } });
                if (uri) await vscode.workspace.fs.writeFile(uri, Buffer.from(JSON.stringify(model.manifest, null, 2) + '\n'));
                return;
            }
            if (message.type === 'loadManifest') {
                const [uri] = await vscode.window.showOpenDialog({ canSelectMany: false, filters: { 'FerroUI stage set': ['ferrostages', 'json'] } }) ?? [];
                if (!uri) return;
                if ((await vscode.workspace.fs.stat(uri)).size > 1024 * 1024) throw new Error('The stage set exceeds 1 MiB.');
                const manifest = JSON.parse(Buffer.from(await vscode.workspace.fs.readFile(uri)).toString('utf8')) as StageManifest;
                await this.applyChange({ action: 'restore', epoch: model.epoch, manifest }, AbortSignal.timeout(15_000));
                return;
            }
            const change = message.type === 'add' ? await this.add(model) : message.type === 'edit'
                ? await this.change(client, model, message) : undefined;
            if (!change || generation !== this.generation || model !== this.model) return;
            await this.applyChange(change, AbortSignal.timeout(15_000));
        } catch (error) {
            if (message.type === 'prototypeInput' && model.prototype?.frame !== message.frame) return;
            if (message.type !== 'contact' || (message.input.phase === 'down' && generation === this.generation)) this.report(error);
        }
    }

    private async revealStageSource(source: string, selection: Range, generation: number): Promise<void> {
        const uri = vscode.Uri.parse(source, true);
        if (uri.toString() !== this.document.uri.toString() && !await isWorkspaceFile(uri)) return;
        const document = await vscode.workspace.openTextDocument(uri);
        if (generation !== this.generation || this.disposed) return;
        const editor = vscode.window.visibleTextEditors.find(editor => editor.document === document);
        const sourceGroup = vscode.window.tabGroups.all.find(group => group.viewColumn !== this.panel.viewColumn
            && group.tabs.some(tab => tab.input instanceof vscode.TabInputText && tab.input.uri.toString() === this.document.uri.toString()));
        await vscode.window.showTextDocument(document, { viewColumn: editor?.viewColumn ?? sourceGroup?.viewColumn ?? vscode.ViewColumn.Beside,
            preserveFocus: true, selection: asRange(selection) });
    }

    private async editPrototype(model: StageModel, edit: PrototypeEdit): Promise<StageChange | undefined> {
        const prototype = await editPrototype(model, stage => this.hotspots(stage.id, stage.epoch, AbortSignal.timeout(15_000)), edit);
        if (prototype) return { action: 'setPrototype', ...prototype, epoch: model.epoch };
    }

    private async revealPrototypeTrigger(model: StageModel, index: number, generation: number): Promise<void> {
        const link = model.manifest.prototype?.links[index];
        const stage = link && model.stages[link.source];
        if (!stage) throw new Error('Choose an interaction with a current source stage.');
        const key = JSON.stringify(link.trigger);
        const trigger = (await this.hotspots(stage.id, stage.epoch, AbortSignal.timeout(15_000)))
            .find(candidate => JSON.stringify(candidate.anchor) === key);
        if (!trigger?.uri || !trigger.range) throw new Error('The trigger is unavailable in the current native preview.');
        await this.revealStageSource(trigger.uri, trigger.range, generation);
    }

    private async stageDocuments(document: vscode.TextDocument, client: NativePreview, manifest?: StageManifest) {
        const language = languageOf(document);
        if (!language) throw new Error('Open a FerroUI XAML or Rust source for this Stages board.');
        const uri = document.uri;
        const source = await client.inProject(sourceOf(document, language, document.validatePosition(this.caret)), this.projects.forDocument(uri));
        const active = stageDocument(source, uri);
        const additional = await this.stageSources(manifest, active.uri, client);
        const localSources = client.capabilities.stageIncludes
            ? dirtyPreviewSources([uri, ...additional.map(source => vscode.Uri.parse(source.uri, true))]) : undefined;
        return { active, additional, localSources };
    }

    private async stageSources(manifest: StageManifest | undefined, active: string, client: NativePreview) {
        const paths = [...new Set((manifest?.stages ?? []).flatMap(stageSourceUris))].filter(uri => uri !== active);
        if (paths.length > 32) throw new Error('A stage set can reference up to 32 template and consumer sources.');
        return Promise.all(paths.map(uri => this.readStageDocument(uri, client)));
    }

    private async readStageDocument(path: string, client: NativePreview): Promise<StageDocument> {
        const uri = vscode.Uri.parse(path, true);
        if (!await isWorkspaceFile(uri)) throw new Error('Open a stage set whose source files are inside this workspace.');
        return this.stageDocument(await vscode.workspace.openTextDocument(uri), path, client);
    }

    private async stageDocument(document: vscode.TextDocument, path: string, client: NativePreview): Promise<StageDocument> {
        const uri = document.uri;
        const language = languageOf(document);
        if (!language) throw new Error('A stage source must be a FerroUI XAML or Rust file.');
        const source = { ...sourceOf(document, language, new vscode.Position(0, 0)), uri: path };
        return stageDocument(await client.inProject(source, this.projects.forDocument(uri)), uri);
    }

    private async chooseFlow(model: StageModel) {
        const flows = model.manifest.prototype?.flows ?? [];
        if (!flows.length) throw new Error('Add a flow with Edit Prototype first.');
        const flow = await choose('Prototype flow', flows.map(flow => ({ label: flow.name, description: model.stages[flow.start]?.configuration.name })));
        return flow ? { action: 'start' as const, flow: flow.label } : undefined;
    }

    private async add(model: StageModel): Promise<StageChange | undefined> {
        const source = await choose('Stage source', [{ label: 'Current design', other: false }, { label: 'Another workspace file…', other: true }]);
        if (!source) return;
        let sourcePath: string | undefined;
        if (source.other) {
            const [uri] = await vscode.window.showOpenDialog({ canSelectMany: false, filters: { 'FerroUI source': ['xaml', 'rs'] } }) ?? [];
            if (!uri) return;
            sourcePath = uri.fsPath;
        }
        const name = await editText('Stage name', 'Comparison');
        if (!name) return;
        const bounds = await dimensions(800, 520);
        if (bounds) return { action: 'add', epoch: model.epoch, name, ...bounds, dark: false, sourcePath };
    }

    private async change(client: NativePreview, model: StageModel, message: Extract<FromStages, { type: 'edit' }>): Promise<StageChange | undefined> {
        const { id, field, epoch } = message;
        const index = model.stages.findIndex(stage => stage.id === id && stage.epoch === epoch);
        const stage = model.stages[index];
        if (!stage) throw new Error('The stage changed. Use its current controls.');
        if (field === 'remove' || field === 'refresh') return { id, epoch: model.epoch, action: field };
        if (field === 'duplicate') return { target: { id, epoch }, epoch: model.epoch, action: 'duplicate' };
        if (field === 'moveEarlier' || field === 'moveLater') {
            const targetIndex = index + (field === 'moveEarlier' ? -1 : 1);
            if (model.stages[targetIndex]) return { action: 'move', target: { id, epoch }, index: targetIndex, epoch: model.epoch };
            return;
        }
        if (field === 'compare') {
            const base = { id, epoch };
            const reviewed = await chooseStageComparison(stage, model,
                () => this.stateOptions(id, epoch, AbortSignal.timeout(15_000)),
                () => this.fixtureOptions(id, epoch, AbortSignal.timeout(15_000)),
                comparison => this.planComparison({ base, comparison }, AbortSignal.timeout(15_000)));
            if (reviewed) return { action: 'compare', base, ...reviewed };
            return;
        }
        if (field === 'breakpoints') {
            const target = { id, epoch };
            const name = stage.configuration.name;
            const rules = await this.breakpoints(target, AbortSignal.timeout(15_000));
            const choice = await chooseStageBreakpoint(name, rules);
            if (!choice) return;
            this.currentInputStage(model, target);
            if (choice.kind === 'reveal') {
                await this.revealStageSource(choice.source.uri, choice.source.range, this.generation);
            } else if (choice.kind === 'edit') {
                await this.editBreakpoint({ ...target, ...choice.request }, AbortSignal.timeout(15_000));
            } else {
                if (stage.configuration.layout !== 'fixed') throw new Error('Choose a fixed stage size to compare breakpoint dimensions.');
                const reviewed = await reviewStageComparison(name, choice.comparison,
                    comparison => this.planComparison({ base: target, comparison }, AbortSignal.timeout(15_000)));
                if (reviewed) return { action: 'compare', base: target, ...reviewed };
            }
            return;
        }
        if (field === 'compareSource') {
            const reference = await editText('Git branch, tag, or commit', 'HEAD');
            if (reference?.trim()) await this.compareSource({ id, epoch }, reference, true, AbortSignal.timeout(15_000));
            return;
        }
        if (field === 'export') {
            const image = await client.stageImage({ id, epoch });
            const uri = await vscode.window.showSaveDialog({ filters: { 'PNG image': ['png'] } });
            if (uri) await vscode.workspace.fs.writeFile(uri, Buffer.from(image.png, 'base64'));
            return;
        }
        const configuration = structuredClone(stage.configuration);
        switch (field) {
            case 'name': {
                const value = await editText('Stage name', configuration.name);
                if (!value) return;
                configuration.name = value;
                break;
            }
            case 'mode': configuration.mode = configuration.mode === 'select' ? 'live' : 'select'; break;
            case 'pause': configuration.auto_update = !configuration.auto_update; break;
            case 'designData': {
                if (!client.capabilities.designFixtures) {
                    configuration.design_time_data = !configuration.design_time_data;
                    break;
                }
                const fixtures = await client.stageFixtureOptions({ id, epoch });
                const choice = await choose('Stage design data', [
                    { label: 'Application values', enabled: false, fixture: undefined },
                    { label: 'View default', enabled: true, fixture: undefined },
                    ...fixtures.map(fixture => ({ label: fixture, enabled: true, fixture })),
                ]);
                if (!choice) return;
                configuration.design_time_data = choice.enabled;
                if (choice.enabled) configuration.design_fixture = choice.fixture;
                break;
            }
            case 'state': {
                const states = await chooseStageState(await client.stageStateOptions({ id, epoch }), configuration.states);
                if (!states) return;
                configuration.states = states;
                break;
            }
            case 'layout': {
                const layout = await choose('Stage sizing', [
                    { label: 'Fixed width and height', value: 'fixed' }, { label: 'Fit content', value: 'size_that_fits' },
                    { label: 'Fixed width, fit height', value: 'fixed_width' }, { label: 'Fixed height, fit width', value: 'fixed_height' },
                ] as const);
                if (!layout) return;
                configuration.layout = layout.value;
                break;
            }
            case 'environment': {
                if (!await editStageEnvironment(configuration, model)) return;
                break;
            }
            case 'templateSample': {
                if (!model.definitionStageCapture || configuration.target.kind !== 'definition' || !await editStageSample(configuration.target)) return;
                break;
            }
        }
        return { id, epoch: model.epoch, action: 'update', configuration };
    }

    private getClient(): Promise<NativePreview> {
        this.client ??= NativePreview.start(this.context, this.output);
        return this.client;
    }

    private report(error: unknown): void { this.post({ type: 'status', message: errorMessage(error) }); }
    private post(message: ToStages): void { if (!this.disposed) void this.panel.webview.postMessage(message); }
    private dispose(): void {
        this.disposed = true;
        if (this.cameraSave && this.model) void Promise.resolve(this.saveViewState(this.model)).catch(error => this.output.appendLine(errorMessage(error)));
        clearTimeout(this.timer);
        clearTimeout(this.prototypeFrameTimer);
        this.prototypeFrameRequest = undefined;
        this.frames.clear();
        void this.client?.then(client => client.dispose(), () => {});
        this.dependencies.dispose();
        this.subscriptions.forEach(subscription => subscription.dispose());
    }
}

function stageDocument(source: Source, uri: vscode.Uri): StageDocument {
    const folder = vscode.workspace.getWorkspaceFolder(uri);
    return { ...source, workspaceRoot: folder?.uri.scheme === 'file' ? folder.uri.fsPath : undefined };
}
