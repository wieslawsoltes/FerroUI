import { createHash } from 'node:crypto';
import * as vscode from 'vscode';
import type { DesignerWorkbench } from './designerWorkbench';
import type { HotReload } from './hotReload';
import type { RuntimeLayoutSample } from './layoutSampleProtocol';
import type { Snapshot } from './protocol';
import { revision } from './reloadProcess';
import type { RuntimeClient } from './runtimeClient';
import type { RuntimeTarget } from './runtimeConnections';
import { runtimeKind } from './runtimeTargets';
import type { RuntimeNode, RuntimeProperty, RuntimeSource } from './runtimeProtocol';
import { runtimeSourceUri } from './runtimeSourcePaths';
import { readRuntimeTemplates } from './runtimeTemplates';
import { sameStageSource } from './stageSourceMoves';
import { asRange, languageOf } from './textDocument';

interface AuthoredSource {
    anchor: RuntimeSource;
    document: vscode.TextDocument;
    position: vscode.Position;
    version: number;
}

export async function resolveRuntimeSource(anchor: RuntimeSource | null): Promise<AuthoredSource | undefined> {
    if (!anchor) return;
    const uri = await runtimeSourceUri(anchor);
    if (!uri) return;
    const document = await vscode.workspace.openTextDocument(uri);
    if ((anchor.language === 'rust' || anchor.revision !== undefined) && !matchesRecordedRevision(document, anchor)) return;
    const position = sourcePosition(document, anchor);
    return position && { anchor, document, position, version: document.version };
}

export class RuntimeSourceEditor {
    constructor(private readonly designer: DesignerWorkbench, private readonly reload: HotReload) {}

    async read(client: RuntimeClient, node: number, signal?: AbortSignal): Promise<AuthoredSource | undefined> {
        if (!Number.isSafeInteger(node) || !await client.supports('get_source')) return;
        const anchor = await client.call<RuntimeSource | null>('get_source', { node_id: node }, signal);
        return this.resolve(anchor);
    }

    resolve(anchor: RuntimeSource | null): Promise<AuthoredSource | undefined> {
        return resolveRuntimeSource(anchor);
    }

    async revealTemplate(client: RuntimeClient, node: number, id: string, signal: AbortSignal, isCurrent: () => boolean) {
        const templates = await readRuntimeTemplates(client, node, signal);
        const template = templates.find(template => template.id === id);
        if (!template || !isCurrent()) throw new Error('The template changed. Open the current template catalog.');
        if (!template.source) throw new Error('The app has no recorded source for this template.');
        const source = await this.resolve(template.source);
        signal.throwIfAborted();
        if (!isCurrent()) throw new Error('The application connection changed.');
        if (!source) throw new Error('The template source is unavailable in the current workspace or revision.');
        const { document, position } = source;
        const existing = vscode.window.visibleTextEditors.find(editor => editor.document === document);
        await vscode.window.showTextDocument(document, {
            selection: new vscode.Range(position, position), viewColumn: existing?.viewColumn ?? vscode.ViewColumn.Beside,
        });
        return { uri: document.uri.toString(), version: document.version, position: { line: position.line, character: position.character } };
    }

    describe(source: AuthoredSource, target: RuntimeTarget) {
        const { anchor, document, position } = source;
        return { uri: document.uri.toString(), language: anchor.language ?? 'xaml', version: document.version,
            position: { line: position.line, character: position.character }, canApply: this.canApply(source, target) };
    }

    canApply({ anchor, document }: AuthoredSource, target: RuntimeTarget): boolean {
        if (document.isDirty || document.isClosed) return false;
        if (anchor.language === 'rust') return document.languageId === 'rust' && matchesRevision(document, anchor.revision);
        if (!document.uri.fsPath.toLowerCase().endsWith('.xaml')) return false;
        const accepted = runtimeKind(target) === 'managed'
            ? this.reload.xamlRevision(document.uri.fsPath, target === 'managed' ? undefined : target.slice('managed:'.length)) : undefined;
        if (anchor.revision === undefined) return matchesRevision(document, accepted);
        return (!accepted || accepted === anchor.revision) && matchesRecordedRevision(document, anchor);
    }

    async compareLayout(runtime: RuntimeLayoutSample, signal: AbortSignal, ensureCurrent: () => void) {
        const anchor = runtime.source;
        if (!anchor?.revision) throw new Error('The live control has no recorded source fingerprint.');
        if (anchor.language === 'rust' && anchor.columnEncoding !== 'unicodeScalar') {
            throw new Error('The running Rust control has no verified source coordinates.');
        }
        const source = await this.resolve(anchor);
        ensureCurrent();
        if (!source || languageOf(source.document) !== (anchor.language ?? 'xaml')) {
            throw new Error('The live control’s recorded source does not match the current workspace. Save the source and let the app reload it.');
        }
        const { document, version } = source;
        const check = () => {
            signal.throwIfAborted();
            ensureCurrent();
            if (document.isClosed || document.version !== version) {
                throw new Error('The source changed during layout comparison. Compare the current control again.');
            }
        };
        const { design, target, frame, snapshot } = await this.designNode(source, runtime.type, signal);
        check();
        if (anchor.language === 'rust' && !matchesInvocation(source, snapshot)) {
            throw new Error('The running Rust control does not match the current Design RSX invocation.');
        }
        if (!snapshot.image) throw new Error('Design could not render this source. The live measurement is available from the app inspector.');
        const result = await design.layoutSample(frame, target.id, signal);
        check();
        const expectedSource = createHash('sha256').update(document.getText(), 'utf8').digest('base64');
        const sameBlock = snapshot.activeBlock ? result.active_block && asRange(snapshot.activeBlock).isEqual(asRange(result.active_block)) : !result.active_block;
        if (design.currentToken !== frame || result.frame !== frame || result.node !== target.id || !sameBlock
            || result.source_revision !== expectedSource || !sameStageSource(document.uri, vscode.Uri.parse(result.source_uri, true))) {
            throw new Error('The rendered Design source changed. Compare the current control again.');
        }
        return result;
    }

    async apply(client: RuntimeClient, node: RuntimeNode, name: string, value: string, signal: AbortSignal,
        runtimeTarget: RuntimeTarget, isCurrent: () => boolean, expectedVersion?: number): Promise<void> {
        const source = await this.read(client, node.node_id, signal);
        if (!source || !this.canApply(source, runtimeTarget) || (expectedVersion !== undefined && source.document.version !== expectedVersion)) {
            throw new Error('Save the source and wait for the running app to accept that revision before applying a value.');
        }
        const { anchor, document } = source;
        const version = document.version;
        const guard = () => {
            if (!isCurrent() || document.version !== version || !this.canApply(source, runtimeTarget)) {
                throw new Error('The runtime selection or its source revision changed. Choose the current control to retry.');
            }
        };
        const properties = await client.call<RuntimeProperty[]>('get_properties', { node_id: node.node_id, properties: [name] }, signal);
        if (!properties.some(property => property.name === name && !property.binding && !property.read_only) || value.trimStart().startsWith('{')) {
            throw new Error('Choose an editable literal value for this authored control.');
        }
        guard();
        const { design, target, frame } = await this.designNode(source, node.type, signal);
        const authored = target.properties.find(property => property.name === name);
        if ((anchor.language === 'rust' && !authored?.editable) || authored?.value.trimStart().startsWith('{')) {
            throw new Error('Choose a mapped authored literal in the designer.');
        }
        await design.agentEdit(frame, { type: 'setProperty', node: target.id, name, value }, signal, guard);
    }

    private async designNode({ anchor, document, position }: AuthoredSource, nativeType: string, signal: AbortSignal) {
        const design = await this.designer.openDocument(document.uri, position);
        const snapshot = await design.waitForSnapshot(signal);
        const type = nativeType.split(/[.:]/).at(-1);
        const matching = snapshot.nodes.filter(candidate => candidate.label.split(':').at(-1) === type
            && (anchor.language === 'rust' ? asRange(candidate.nameRange).start.isEqual(position)
                : asRange(candidate.range).start.isEqual(position) || asRange(candidate.nameRange).contains(position)));
        const target = matching.length === 1 ? matching[0] : undefined;
        const frame = design.currentToken;
        if (!target || frame === undefined) throw new Error('The running element has no matching control in the current designer scope.');
        return { design, target, frame, snapshot };
    }
}

function matchesInvocation({ anchor, document, position }: AuthoredSource, snapshot: Snapshot): boolean {
    const active = snapshot.activeBlock && asRange(snapshot.activeBlock);
    const invocation = anchor.invocation;
    if (!active?.contains(position) || !invocation || !Number.isSafeInteger(invocation.index) || invocation.index < 0) return false;
    const start = sourcePosition(document, { ...invocation, columnEncoding: 'unicodeScalar' });
    if (!start) return false;
    // The compiler points at the full macro path. Design blocks start on the rsx identifier.
    const block = snapshot.blocks.map(asRange).find(range => !range.start.isBefore(start));
    return block?.isEqual(active) === true;
}

function matchesRecordedRevision(document: vscode.TextDocument, anchor: RuntimeSource): boolean {
    return matchesRevision(document, anchor.revision, anchor.language !== 'rust');
}

function matchesRevision(document: vscode.TextDocument, expected: string | undefined, stripBom = false): boolean {
    if (typeof expected !== 'string' || !/^[0-9a-f]{16}$/.test(expected)) return false;
    const text = document.getText();
    return revision(Buffer.from(text)) === expected
        || (stripBom && text.startsWith('\uFEFF') && revision(Buffer.from(text.slice(1))) === expected);
}

export function sourcePosition(document: vscode.TextDocument, source: Omit<RuntimeSource, 'uri'>): vscode.Position | undefined {
    if (!Number.isSafeInteger(source.line) || !Number.isSafeInteger(source.column) || source.line < 1 || source.column < 1
        || source.line > document.lineCount) return;
    const line = source.line - 1;
    let character = source.column - 1;
    if (source.columnEncoding === 'unicodeScalar') {
        const scalars = Array.from(document.lineAt(line).text);
        if (character > scalars.length) return;
        character = scalars.slice(0, character).join('').length;
    }
    const position = new vscode.Position(line, character);
    if (document.validatePosition(position).isEqual(position)) return position;
}
