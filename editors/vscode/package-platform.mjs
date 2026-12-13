import { chmod, copyFile, mkdir, mkdtemp, readdir, readFile, rename, rm, stat, writeFile } from 'node:fs/promises';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { packageVsix, runNode } from './package-vsix.mjs';
import { verifyNativeExecutable } from './verify-native-executable.mjs';

const SUPPORTED_TARGETS = new Set([
    'darwin-arm64',
    'darwin-x64',
    'linux-x64',
    'linux-arm64',
    'win32-x64',
    'win32-arm64',
]);

function parseArgs(argv) {
    const positional = [];
    let target = process.env.FERROUI_VSIX_TARGET || `${process.platform}-${process.arch}`;
    for (let index = 0; index < argv.length; index++) {
        const arg = argv[index];
        if (arg === '--target') {
            target = argv[++index];
            if (!target) throw new Error('Expected a target after --target (for example darwin-x64 or win32-arm64).');
        } else if (arg.startsWith('--target=')) {
            target = arg.slice('--target='.length);
        } else {
            positional.push(arg);
        }
    }
    return { directory: positional[0], output: positional[1], target };
}

const { directory, output, target } = parseArgs(process.argv.slice(2));
const sourceRevision = process.env.FERROUI_VSIX_SOURCE_REVISION;
if (!directory || !SUPPORTED_TARGETS.has(target)) {
    throw new Error(`Pass the directory containing both native binaries and a supported target (${[...SUPPORTED_TARGETS].join(', ')}).`);
}
const [platform, arch] = target.split('-');
if (sourceRevision && !/^[0-9a-f]{40}$/.test(sourceRevision)) throw new Error('The VSIX documentation revision must be a full Git commit.');

const extension = fileURLToPath(new URL('./', import.meta.url));
const manifest = JSON.parse(await readFile(join(extension, 'package.json'), 'utf8'));
const defaultName = `${manifest.name}-${target}-${manifest.version}.vsix`;
let destination = output ? resolve(output) : join(extension, defaultName);
if (output && (await existingInfo(destination))?.isDirectory()) destination = join(destination, defaultName);
await mkdir(dirname(destination), { recursive: true });

const controller = new AbortController();
const interrupt = () => controller.abort(new Error('VSIX packaging was interrupted.'));
const signals = ['SIGINT', 'SIGTERM', 'SIGHUP'];
for (const name of signals) process.on(name, interrupt);
let staging;
try {
    // Keep staging and the final artifact on one volume so publication is a rename.
    staging = await mkdtemp(join(dirname(destination), '.ferroui-vsix-'));
    const cwd = join(staging, 'extension');
    const bin = join(cwd, 'bin');
    await mkdir(bin, { recursive: true });
    for (const helper of ['ferroui-xaml-lsp', 'ferroui-designer-preview']) {
        const name = helper + (platform === 'win32' ? '.exe' : '');
        const source = resolve(directory, name);
        if (!(await existingInfo(source))?.isFile()) throw new Error(`Expected a native executable at ${source}.`);
        const staged = join(bin, name);
        await copyFile(source, staged);
        await verifyNativeExecutable(staged, platform, arch, source);
        if (platform !== 'win32') await chmod(staged, 0o755);
    }
    await stageAssets(cwd);
    delete manifest.scripts['vscode:prepublish'];
    await writeFile(join(cwd, 'package.json'), `${JSON.stringify(manifest, null, 2)}\n`);
    const built = await runNode(extension, [join(extension, 'build.mjs'), '--package', join(cwd, 'dist')], controller.signal);
    if (built !== 0) throw new Error(`Extension bundle build exited with code ${built}.`);
    const artifact = join(staging, 'extension.vsix');
    const docs = sourceRevision ? ['--githubBranch', sourceRevision] : [];
    const packed = await packageVsix(cwd, ['--target', target, '--out', artifact, ...docs], controller.signal);
    if (packed !== 0) throw new Error(`VSIX packaging exited with code ${packed}.`);
    controller.signal.throwIfAborted();
    await rename(artifact, destination);
    console.log(`Published ${destination}`);
} finally {
    try { if (staging) await rm(staging, { recursive: true, force: true, maxRetries: 3 }); }
    finally { for (const name of signals) process.off(name, interrupt); }
}

async function stageAssets(cwd) {
    const assets = ['.vscodeignore', 'package.nls.json', 'README.md', 'CHANGELOG.md', 'LICENSE', 'media/icon.png',
        'language-configuration.json', 'syntaxes/ferroui-xaml.tmLanguage.json'];
    for (const [folder, suffix] of [['media', '.css'], ['media/showcase', '.png'], ['media/walkthrough', '.md'], ['schemas', '.json'], ['snippets', '.json']]) {
        const entries = await readdir(join(extension, folder), { withFileTypes: true });
        assets.push(...entries.filter(file => file.isFile() && file.name.endsWith(suffix)).map(file => join(folder, file.name)));
    }
    for (const asset of assets) {
        const target = join(cwd, asset);
        await mkdir(dirname(target), { recursive: true });
        await copyFile(join(extension, asset), target);
    }
}

async function existingInfo(path) {
    try { return await stat(path); }
    catch (error) {
        if (error.code === 'ENOENT') return undefined;
        throw error;
    }
}
