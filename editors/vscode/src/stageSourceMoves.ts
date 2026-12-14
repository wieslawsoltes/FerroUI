import * as path from 'node:path';
import { pathToFileURL } from 'node:url';
import * as vscode from 'vscode';
import type { StageConfiguration, StageManifest } from './stagesProtocol';

export interface StageFileMove { oldUri: vscode.Uri; newUri: vscode.Uri }

export function sameStageSource(first: vscode.Uri, second: vscode.Uri): boolean {
    return first.scheme === 'file' && second.scheme === 'file' && path.relative(first.fsPath, second.fsPath) === '';
}

export function stageUsesSource(manifest: StageManifest | undefined, uri: vscode.Uri, moves: readonly StageFileMove[]): boolean {
    return manifest?.stages.some(stage => stageSourceUris(stage).some(path => {
        const source = vscode.Uri.parse(path, true);
        return sameStageSource(relocated(source, moves) ?? source, uri);
    })) ?? false;
}

export function stageSourceUris({ source_uri, target }: StageConfiguration): string[] {
    return target?.kind === 'definition' && target.consumer?.kind === 'included'
        ? [source_uri, target.consumer.source_uri] : [source_uri];
}

export function retargetStageManifest(manifest: StageManifest | undefined, moves: readonly StageFileMove[]) {
    if (!manifest || !moves.length) return { manifest, bindings: undefined };
    const bindings: Record<string, string> = Object.create(null);
    const retarget = (source: string): string => {
        const destination = relocated(vscode.Uri.parse(source, true), moves);
        if (!destination) return source;
        return bindings[source] = pathToFileURL(destination.fsPath).toString();
    };
    const stages = manifest.stages.map(stage => {
        const target = stage.target;
        return {
            ...stage, source_uri: retarget(stage.source_uri),
            target: target?.kind === 'definition' && target.consumer?.kind === 'included' ? {
                ...target, consumer: { ...target.consumer, source_uri: retarget(target.consumer.source_uri) },
            } : target,
        };
    });
    if (!Object.keys(bindings).length) return { manifest, bindings: undefined };
    return { manifest: { ...manifest, stages }, bindings };
}

function relocated(source: vscode.Uri, moves: readonly StageFileMove[]): vscode.Uri | undefined {
    let destination: vscode.Uri | undefined;
    for (const move of moves) {
        if (sameStageSource(source, move.oldUri)) source = destination = move.newUri;
    }
    return destination;
}
