import { constants } from 'node:fs';
import { access } from 'node:fs/promises';
import * as path from 'node:path';
import * as vscode from 'vscode';
import { inspectTool, type ToolInfo } from './tools';
import type { XamlServer } from './xamlServer';

export interface ExtensionHealthReport {
    extensionVersion: string;
    vscodeVersion: string;
    target: string;
    workspaceTrusted: boolean;
    mode: 'full' | 'limited';
    workspaceFolders: number;
    tools: {
        languageServer: ToolInfo;
        preview: ToolInfo;
    };
    languageServerStatus: { state: 'idle' | 'starting' | 'ready' | 'restricted' | 'error'; error?: string };
    cargoPath?: string;
    rustAnalyzer: 'active' | 'installed' | 'missing';
    healthy: boolean;
}

async function findCargo(): Promise<string | undefined> {
    const executable = process.platform === 'win32' ? 'cargo.exe' : 'cargo';
    for (const dir of (process.env.PATH ?? '').split(path.delimiter).filter(Boolean)) {
        const candidate = path.join(dir, executable);
        try {
            await access(candidate, constants.X_OK);
            return candidate;
        } catch {
            // Continue searching PATH.
        }
    }
    return undefined;
}

export async function collectExtensionHealth(
    context: vscode.ExtensionContext,
    server: XamlServer,
): Promise<ExtensionHealthReport> {
    const [languageServer, preview, cargoPath] = await Promise.all([
        inspectTool('languageServer', context),
        inspectTool('preview', context),
        findCargo(),
    ]);
    const rustAnalyzerExt = vscode.extensions.getExtension('rust-lang.rust-analyzer');
    const rustAnalyzer = !rustAnalyzerExt ? 'missing' : rustAnalyzerExt.isActive ? 'active' : 'installed';
    const languageServerStatus = server.status;
    const workspaceTrusted = vscode.workspace.isTrusted;
    const mode = workspaceTrusted ? 'full' : 'limited';
    const healthy = workspaceTrusted && languageServer.ok && preview.ok && languageServerStatus.state !== 'error';
    return {
        extensionVersion: String((context.extension.packageJSON as { version?: string }).version ?? 'unknown'),
        vscodeVersion: vscode.version,
        target: `${process.platform}-${process.arch}`,
        workspaceTrusted,
        mode,
        workspaceFolders: vscode.workspace.workspaceFolders?.length ?? 0,
        tools: { languageServer, preview },
        languageServerStatus,
        cargoPath,
        rustAnalyzer,
        healthy,
    };
}

function formatToolLine(label: string, info: ToolInfo): string {
    if (info.ok) {
        return `  [OK] ${label} (${info.source}): ${info.resolvedPath}`;
    }
    return `  [MISSING] ${label} (${info.source}): ${info.error ?? info.binary}`;
}

export async function showExtensionHealth(
    context: vscode.ExtensionContext,
    server: XamlServer,
    output: vscode.OutputChannel,
): Promise<ExtensionHealthReport> {
    const report = await collectExtensionHealth(context, server);
    const lines = [
        '=== FerroUI Designer Health Check ===',
        `Extension: v${report.extensionVersion} (${report.target})`,
        `VS Code:   ${report.vscodeVersion}`,
        `Workspace: ${report.workspaceTrusted
            ? 'trusted (full mode)'
            : 'UNTRUSTED — limited mode (XAML grammar, snippets, and JSON schemas active; native helpers, MCP, collaboration, and Cargo tasks paused until trusted)'} (${report.workspaceFolders} folder${report.workspaceFolders === 1 ? '' : 's'})`,
        'Native helpers:',
        formatToolLine('ferroui-xaml-lsp', report.tools.languageServer),
        formatToolLine('ferroui-designer-preview', report.tools.preview),
        `XAML server: ${report.languageServerStatus.state}${report.languageServerStatus.error ? ` (${report.languageServerStatus.error})` : ''}`,
        `Cargo:       ${report.cargoPath ? `available (${report.cargoPath})` : 'not found on PATH (needed for App Preview, Hot Reload, and project schemas)'}`,
        `rust-analyzer: ${report.rustAnalyzer}${report.rustAnalyzer === 'missing' ? ' (recommended for Rust & RSX navigation)' : ''}`,
        `Summary:     ${report.healthy
            ? 'All core Designer components are ready.'
            : report.mode === 'limited'
                ? 'Running in limited mode (untrusted workspace). Trust this workspace to enable native preview, LSP, MCP, and Cargo tasks.'
                : 'Action required — see items above.'}`,
        '',
    ];
    output.appendLine(lines.join('\n'));
    output.show(true);

    if (context.extensionMode !== vscode.ExtensionMode.Test) {
        if (report.healthy) {
            void vscode.window.showInformationMessage(
                `FerroUI Designer v${report.extensionVersion} (${report.target}) is ready. Full report written to FerroUI Designer output.`,
            );
        } else {
            const actions: string[] = [];
            if (!report.workspaceTrusted) actions.push('Manage Workspace Trust');
            if (!report.tools.languageServer.ok || !report.tools.preview.ok) actions.push('Configure Paths');
            if (report.languageServerStatus.state === 'error') actions.push('Restart XAML Server');
            const summary = report.mode === 'limited'
                ? 'FerroUI Designer is running in limited mode because this workspace is untrusted. Declarative syntax, snippets, and JSON schemas remain active.'
                : 'FerroUI Designer health check found issues. See the FerroUI Designer output channel for details.';
            void vscode.window.showWarningMessage(
                summary,
                ...actions,
            ).then(choice => {
                if (choice === 'Manage Workspace Trust') {
                    void vscode.commands.executeCommand('workbench.trust.manage');
                } else if (choice === 'Configure Paths') {
                    void vscode.commands.executeCommand('workbench.action.openSettings', '@ext:FerroUI.ferroui path');
                } else if (choice === 'Restart XAML Server') {
                    void vscode.commands.executeCommand('ferroui.restartLanguageServer');
                }
            });
        }
    }
    return report;
}
