import { constants } from 'node:fs';
import { access } from 'node:fs/promises';
import * as path from 'node:path';
import * as vscode from 'vscode';

export type Tool = 'languageServer' | 'preview';
const binaries: Record<Tool, string> = {
    languageServer: 'ferroui-xaml-lsp',
    preview: 'ferroui-designer-preview',
};

export function toolSetting(tool: Tool): string {
    return `ferroui.${tool}.path`;
}

export function binaryName(tool: Tool): string {
    return binaries[tool] + (process.platform === 'win32' ? '.exe' : '');
}

export interface ToolInfo {
    tool: Tool;
    setting: string;
    binary: string;
    source: 'configured' | 'bundled' | 'path' | 'missing';
    resolvedPath?: string;
    ok: boolean;
    error?: string;
}

async function findOnPath(executable: string): Promise<string | undefined> {
    const entries = (process.env.PATH ?? '').split(path.delimiter).filter(Boolean);
    for (const dir of entries) {
        const candidate = path.join(dir, executable);
        try {
            await access(candidate, constants.X_OK);
            return candidate;
        } catch {
            // Try the next PATH directory.
        }
    }
    return undefined;
}

export async function inspectTool(tool: Tool, context: Pick<vscode.ExtensionContext, 'extensionPath'>): Promise<ToolInfo> {
    const setting = toolSetting(tool);
    const binary = binaryName(tool);
    const configured = vscode.workspace.getConfiguration().get<string>(setting, '').trim();
    if (configured) {
        if (!path.isAbsolute(configured)) {
            return { tool, setting, binary, source: 'configured', resolvedPath: configured, ok: false,
                error: `Set ${setting} to an absolute executable path.` };
        }
        try {
            await access(configured, constants.X_OK);
            return { tool, setting, binary, source: 'configured', resolvedPath: configured, ok: true };
        } catch {
            return { tool, setting, binary, source: 'configured', resolvedPath: configured, ok: false,
                error: `Configured ${setting} ("${configured}") was not found or is not executable.` };
        }
    }
    const bundled = path.join(context.extensionPath, 'bin', binary);
    try {
        await access(bundled, constants.X_OK);
        return { tool, setting, binary, source: 'bundled', resolvedPath: bundled, ok: true };
    } catch {
        // Fall back to PATH lookup.
    }
    const onPath = await findOnPath(binary);
    if (onPath) {
        return { tool, setting, binary, source: 'path', resolvedPath: onPath, ok: true };
    }
    return {
        tool, setting, binary, source: 'missing', ok: false,
        error: `${binary} was not found in extension bin/ or on PATH. Install a platform VSIX or configure ${setting}.`,
    };
}

export async function commandFor(tool: Tool, context: Pick<vscode.ExtensionContext, 'extensionPath'>): Promise<string> {
    const config = toolSetting(tool);
    const configured = vscode.workspace.getConfiguration().get<string>(config, '').trim();
    if (configured) {
        if (!path.isAbsolute(configured)) {
            throw new Error(`Set ${config} to an absolute executable path.`);
        }
        try {
            await access(configured, constants.X_OK);
        } catch {
            throw new Error(`Configured ${config} ("${configured}") was not found or is not executable.`);
        }
        return configured;
    }
    const name = binaryName(tool);
    const bundled = path.join(context.extensionPath, 'bin', name);
    try {
        await access(bundled, constants.X_OK);
        return bundled;
    } catch {
        return name;
    }
}
