import * as vscode from 'vscode';
import { errorMessage } from './protocol';
import type { RuntimeSummary } from './runtimeConnections';
import type { AppRuntime } from './runtimeTargets';

export function connectApp<T>(title: string, choose: () => T | Promise<T | undefined>,
    launch: (request: T, signal: AbortSignal) => Promise<RuntimeSummary>, open: (runtime: AppRuntime) => void | Promise<void>): Promise<void> {
    return withAppTarget(title, choose, launch, result => open(result.runtime));
}

export async function withAppTarget<T, R>(title: string, choose: () => T | Promise<T | undefined>,
    request: (target: T, signal: AbortSignal) => Promise<R>, show: (result: R) => void | Promise<void>): Promise<void> {
    try {
        const target = await choose();
        if (!target) return;
        const result = await vscode.window.withProgress({ title, location: vscode.ProgressLocation.Notification, cancellable: true },
            async (_, token) => {
                const controller = new AbortController();
                const subscription = token.onCancellationRequested(() => controller.abort());
                if (token.isCancellationRequested) controller.abort();
                try { return await request(target, controller.signal); }
                catch (error) { if (!controller.signal.aborted) throw error; }
                finally { subscription.dispose(); }
            });
        if (result !== undefined) await show(result);
    } catch (error) { void vscode.window.showErrorMessage(errorMessage(error)); }
}
