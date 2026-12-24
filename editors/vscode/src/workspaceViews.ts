export const workspaceViewIds = {
    project: 'ferroui.project',
    diagnostics: 'ferroui.diagnostics',
    app_sessions: 'ferroui.appSessions',
    collaboration: 'ferroui.collaboration',
} as const;

export type WorkspaceView = keyof typeof workspaceViewIds;
