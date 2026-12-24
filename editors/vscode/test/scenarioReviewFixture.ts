import { execFile } from 'node:child_process';
import { join } from 'node:path';
import { promisify } from 'node:util';

const run = promisify(execFile);

export async function makeScenarioReviewBranch(folder: string, paths: string[]): Promise<string> {
    const git = async (...args: string[]) => (await run('git', [
        '-c', 'user.name=FerroUI Test', '-c', 'user.email=tests@example.invalid',
        '-c', 'commit.gpgSign=false', '-c', 'core.autocrlf=false', '-c', `core.hooksPath=${join(folder, 'no-hooks')}`, ...args,
    ], { cwd: folder, windowsHide: true })).stdout.trim();
    await git('init', '-q', '--initial-branch=main');
    await git('add', '--', ...paths);
    await git('commit', '-qm', 'Accept the initial image');
    const fork = await git('rev-parse', 'HEAD');
    await git('branch', 'review');
    await git('commit', '-q', '--allow-empty', '-m', 'Advance main');
    await git('switch', '-q', 'review');
    return fork;
}
