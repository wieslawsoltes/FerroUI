import test from 'node:test';
import { strict as assert } from 'node:assert';
import { createRequire } from 'node:module';
import { readFile } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const extensionRoot = dirname(fileURLToPath(new URL('./', import.meta.url)));
const require = createRequire(import.meta.url);

test('package.json declares limited untrusted workspace mode with restricted executable/network settings', async () => {
    const manifest = JSON.parse(await readFile(join(extensionRoot, 'package.json'), 'utf8'));
    const untrusted = manifest.capabilities?.untrustedWorkspaces;
    assert.equal(untrusted?.supported, 'limited');
    assert.ok(typeof untrusted?.description === 'string' && untrusted.description.length > 0);
    const restricted = new Set(untrusted?.restrictedConfigurations ?? []);
    for (const setting of [
        'ferroui.languageServer.path',
        'ferroui.preview.path',
        'ferroui.hotReload.cargoPath',
        'ferroui.mcp.enableDesigner',
        'ferroui.mcp.stdioServers',
        'ferroui.collaboration.bindAddress',
    ]) {
        assert.ok(restricted.has(setting), `Expected ${setting} in capabilities.untrustedWorkspaces.restrictedConfigurations`);
    }
});

test('untrusted workspace limited mode spawns zero native processes on activation, XAML open, health, and MCP', async () => {
    const Module = require('node:module');
    const childProcess = require('node:child_process');
    const manifest = JSON.parse(await readFile(join(extensionRoot, 'package.json'), 'utf8'));

    let spawnCalls = 0;
    let execFileCalls = 0;
    const origSpawn = childProcess.spawn;
    const origExecFile = childProcess.execFile;
    const origLoad = Module._load;

    const commands = new Map();
    const openDocListeners = [];
    const outputLines = [];
    const statusItems = [];

    const makeDisposable = () => ({ dispose() {} });
    const apiProxy = obj => new Proxy(obj, {
        get(target, prop, receiver) {
            if (prop in target) return Reflect.get(target, prop, receiver);
            if (typeof prop === 'string' && /^(onDid|onWill|register)/.test(prop)) {
                return () => makeDisposable();
            }
            return undefined;
        },
    });
    class EventEmitter {
        #listeners = new Set();
        event = listener => {
            this.#listeners.add(listener);
            return { dispose: () => this.#listeners.delete(listener) };
        };
        fire(value) { for (const fn of this.#listeners) fn(value); }
        dispose() { this.#listeners.clear(); }
    }

    const xamlDoc = {
        languageId: 'ferroui-xaml',
        uri: { scheme: 'file', fsPath: '/untrusted/MainView.xaml', toString: () => 'file:///untrusted/MainView.xaml' },
        version: 1,
        isClosed: false,
        getText: () => '<Border xmlns="https://github.com/ferroui" />',
    };

    const fakeVscode = {
        version: '1.102.0',
        ExtensionMode: { Production: 1, Development: 2, Test: 3 },
        StatusBarAlignment: { Left: 1, Right: 2 },
        ThemeColor: class ThemeColor { constructor(id) { this.id = id; } },
        ThemeIcon: class ThemeIcon { constructor(id, color) { this.id = id; this.color = color; } },
        MarkdownString: class MarkdownString { constructor(value = '') { this.value = value; } },
        Position: class Position { constructor(line, character) { this.line = line; this.character = character; } },
        Range: class Range { constructor(start, end) { this.start = start; this.end = end; } },
        Location: class Location { constructor(uri, range) { this.uri = uri; this.range = range; } },
        TreeItem: class TreeItem { constructor(label) { this.label = label; } },
        TreeItemCollapsibleState: { None: 0, Collapsed: 1, Expanded: 2 },
        TestRunProfileKind: { Run: 1, Debug: 2, Coverage: 3 },
        ViewColumn: { Active: -1, Beside: -2, One: 1, Two: 2 },
        DiagnosticSeverity: { Error: 0, Warning: 1, Information: 2, Hint: 3 },
        Uri: {
            file: p => ({ scheme: 'file', fsPath: p, path: p, toString: () => `file://${p}` }),
            parse: s => ({ scheme: 'file', fsPath: s, path: s, toString: () => s }),
            joinPath: (base, ...parts) => ({ scheme: base.scheme, fsPath: join(base.fsPath ?? '', ...parts), toString: () => join(base.fsPath ?? '', ...parts) }),
        },
        EventEmitter,
        Disposable: { from: (...items) => ({ dispose: () => items.forEach(i => i?.dispose?.()) }) },
        workspace: apiProxy({
            isTrusted: false,
            workspaceFolders: [{ uri: { scheme: 'file', fsPath: '/untrusted', toString: () => 'file:///untrusted' }, name: 'untrusted', index: 0 }],
            textDocuments: [xamlDoc],
            getConfiguration: () => ({ get: (_k, def) => def }),
            getWorkspaceFolder: () => undefined,
            createFileSystemWatcher: () => apiProxy({ dispose() {} }),
            onDidOpenTextDocument: fn => { openDocListeners.push(fn); return makeDisposable(); },
            fs: { stat: async () => ({ type: 1 }), readFile: async () => new Uint8Array() },
        }),
        window: apiProxy({
            state: { focused: true },
            activeTextEditor: { document: xamlDoc },
            visibleTextEditors: [],
            activeColorTheme: { kind: 2 },
            tabGroups: apiProxy({ all: [] }),
            createOutputChannel: () => ({
                append: text => outputLines.push(text),
                appendLine: text => outputLines.push(text),
                show() {},
                dispose() {},
            }),
            createStatusBarItem: () => {
                const item = { text: '', tooltip: '', command: '', shown: false, show() { this.shown = true; }, hide() { this.shown = false; }, dispose() {} };
                statusItems.push(item);
                return item;
            },
            createTreeView: () => apiProxy({ dispose() {} }),
            showInformationMessage: async () => undefined,
            showWarningMessage: async () => undefined,
            showErrorMessage: async () => undefined,
        }),
        tasks: apiProxy({ taskExecutions: [] }),
        commands: {
            registerCommand: (id, handler) => { commands.set(id, handler); return makeDisposable(); },
            executeCommand: async () => undefined,
        },
        languages: apiProxy({
            createDiagnosticCollection: () => ({ set() {}, delete() {}, clear() {}, dispose() {} }),
        }),
        lm: apiProxy({}),
        tests: {
            createTestController: () => ({
                items: { replace() {}, forEach() {}, get() {}, add() {}, delete() {} },
                createRunProfile: () => makeDisposable(),
                dispose() {},
            }),
        },
        debug: apiProxy({ activeDebugSession: undefined }),
        extensions: apiProxy({
            getExtension: () => undefined,
        }),
        McpStdioServerDefinition: class McpStdioServerDefinition {},
    };

    for (const className of [
        'CompletionItem', 'CompletionList', 'CodeLens', 'DocumentLink', 'CallHierarchyItem',
        'TypeHierarchyItem', 'InlayHint', 'InlayHintLabelPart', 'Diagnostic', 'DiagnosticRelatedInformation',
        'SemanticTokens', 'SemanticTokensLegend', 'SemanticTokensEdits', 'SemanticTokensEdit',
        'SnippetString', 'WorkspaceEdit', 'FileSystemError', 'CancellationTokenSource',
        'RelativePattern', 'CodeAction', 'CodeActionKind', 'Hover', 'SignatureHelp',
        'SignatureInformation', 'ParameterInformation', 'SymbolInformation', 'DocumentSymbol',
        'SelectionRange', 'FoldingRange', 'Color', 'ColorInformation', 'ColorPresentation',
        'LinkedEditingRanges', 'DocumentHighlight', 'TextEdit', 'NotebookEdit', 'InlineValueText',
        'InlineValueVariableLookup', 'InlineValueEvaluatableExpression', 'InlineCompletionItem',
        'InlineCompletionList', 'DocumentDropEdit', 'DocumentPasteEdit', 'DataTransferItem',
        'CancellationError', 'FileDecoration', 'NotebookCellData', 'NotebookData',
    ]) {
        fakeVscode[className] = class VscodeStub { constructor(...args) { this.args = args; } };
    }

    const fakeChildProcess = {
        ...childProcess,
        spawn: (...args) => { spawnCalls++; return origSpawn(...args); },
        execFile: (...args) => { execFileCalls++; return origExecFile(...args); },
    };

    const extensionBundle = join(extensionRoot, 'dist/extension.js');
    delete require.cache[extensionBundle];
    Module._load = function patchedLoad(request, parent, isMain) {
        if (request === 'vscode') return fakeVscode;
        if (request === 'node:child_process' || request === 'child_process') return fakeChildProcess;
        return origLoad.call(this, request, parent, isMain);
    };

    const subscriptions = [];
    const fakeContext = {
        extensionPath: extensionRoot,
        extensionUri: fakeVscode.Uri.file(extensionRoot),
        extensionMode: fakeVscode.ExtensionMode.Test,
        extension: { packageJSON: manifest },
        subscriptions,
        workspaceState: { get: (_k, d) => d, update: async () => {} },
        globalState: { get: (_k, d) => d, update: async () => {} },
        secrets: { get: async () => undefined, store: async () => {}, delete: async () => {} },
    };

    try {
        const ext = require(extensionBundle);
        ext.activate(fakeContext);
        for (const fn of openDocListeners) fn(xamlDoc);
        // Allow microtask transition chain on XamlServer.start() to settle
        await new Promise(resolve => setTimeout(resolve, 25));

        await commands.get('ferroui.restartLanguageServer')();
        const health = await commands.get('ferroui.showHealth')();
        const mcpDefs = await commands.get('ferroui.test.mcpDefinitions')();

        assert.equal(spawnCalls, 0, 'Untrusted workspace must never spawn native processes');
        assert.equal(execFileCalls, 0, 'Untrusted workspace must never execFile native processes');
        assert.equal(health.workspaceTrusted, false);
        assert.equal(health.mode, 'limited');
        assert.equal(health.healthy, false);
        assert.equal(health.languageServerStatus.state, 'restricted');
        assert.deepEqual(mcpDefs, [], 'MCP server definitions must be empty in untrusted mode');
        assert.ok(outputLines.join('\n').includes('limited mode'), 'Health output must mention limited mode');
        assert.ok(statusItems.some(s => s.text.includes('Restricted') && s.command === 'workbench.trust.manage'));

        await ext.deactivate();
        for (const sub of subscriptions) sub?.dispose?.();
    } finally {
        Module._load = origLoad;
        delete require.cache[extensionBundle];
    }
});
