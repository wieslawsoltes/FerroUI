import { spawn, spawnSync } from 'node:child_process';
import { readFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const extension = new URL('./', import.meta.url);

export async function packageVsix(cwd, args, signal) {
    const { repository } = JSON.parse(await readFile(new URL('package.json', extension), 'utf8'));
    const revision = spawnSync('git', ['rev-parse', '--verify', 'HEAD'], { cwd: fileURLToPath(extension), encoding: 'utf8' });
    const ref = revision.status === 0 ? revision.stdout.trim() : 'HEAD';
    const source = repository.url.replace(/\.git$/, '');
    const packager = fileURLToPath(new URL('node_modules/@vscode/vsce/vsce', extension));
    return runNode(cwd, [packager, 'package', '--no-dependencies',
        '--baseContentUrl', `${source}/blob/${ref}/${repository.directory}`,
        '--baseImagesUrl', `${source}/raw/${ref}/${repository.directory}`, ...args], signal);
}

export function runNode(cwd, args, signal) {
    signal?.throwIfAborted();
    return new Promise((resolveExit, reject) => {
        const command = spawn(process.execPath, args, { cwd, stdio: 'inherit', signal });
        let error;
        command.once('error', failure => { error = failure; });
        command.once('close', code => {
            if (error) reject(error);
            else resolveExit(code ?? 1);
        });
    });
}

if (process.argv[1] && pathToFileURL(resolve(process.argv[1])).href === import.meta.url) {
    process.exitCode = await packageVsix(fileURLToPath(extension), process.argv.slice(2));
}
