import { build } from 'esbuild';
import { copyFile, mkdir, readFile, readdir, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';

const forPackage = process.argv[2] === '--package';
const outdir = resolve(forPackage ? process.argv[3] ?? 'dist' : 'dist');
const hostEntries = forPackage
    ? { extension: 'src/extension.ts' }
    : { extension: 'src/extension.ts', test: 'test/suite.ts', 'installed-test': 'test/installed.ts' };

const [host] = await Promise.all([
    build({
        entryPoints: hostEntries,
        outdir,
        bundle: true,
        platform: 'node',
        target: 'node20',
        external: ['vscode', 'playwright-core'],
        metafile: true,
        minify: forPackage,
        sourcemap: !forPackage,
    }),
    build({
        entryPoints: { designer: 'webview/main.ts', properties: 'webview/properties.ts', outline: 'webview/outline.ts',
            toolbox: 'webview/toolbox.ts', details: 'webview/details.ts', assets: 'webview/assets.ts', runtime: 'webview/runtime.ts',
            hosted: 'webview/hosted.ts', stages: 'webview/stages.ts', timeline: 'webview/timeline.ts', designData: 'webview/designData.ts',
            styles: 'webview/styles.ts', scenarioReview: 'webview/scenarioReview.ts', tokenReview: 'webview/tokenReview.ts',
            designHandoff: 'webview/designHandoff.ts' },
        outdir,
        bundle: true,
        platform: 'browser',
        target: 'chrome128',
        minify: forPackage,
        sourcemap: !forPackage,
    }),
]);

const codicons = 'node_modules/@vscode/codicons';
await mkdir(join(outdir, 'icons'), { recursive: true });
await Promise.all([
    copyFile('debugger/ferroui_android_art.py', join(outdir, 'ferroui_android_art.py')),
    ...['codicon.css', 'codicon.ttf'].map(file => copyFile(`${codicons}/dist/${file}`, join(outdir, 'icons', file))),
    ...['preview.svg', 'list-tree.svg', 'settings-gear.svg', 'extensions.svg', 'symbol-event.svg', 'library.svg', 'file-media.svg', 'history.svg', 'table.svg', 'paintcan.svg', 'account.svg']
        .map(file => copyFile(`${codicons}/src/icons/${file}`, join(outdir, 'icons', file))),
]);

const output = Object.entries(host.metafile.outputs)
    .find(([file]) => resolve(file) === join(outdir, 'extension.js'))?.[1];
if (!output) throw new Error('The build did not produce the extension bundle.');
const modules = Object.keys(output.inputs)
    .map(file => file.replaceAll('\\', '/').match(/(?:^|\/)node_modules\/((?:@[^/]+\/)?[^/]+)/)?.[1])
    .filter(Boolean);
const licenses = await Promise.all([...new Set(modules)].sort().map(async name => {
    const dir = `node_modules/${name}`;
    const files = await readdir(dir);
    const license = files.find(file => /^licen[sc]e(?:\.|$)/i.test(file));
    if (!license) throw new Error(`Missing bundled license for ${name}`);
    return `${name}\n${(await readFile(`${dir}/${license}`, 'utf8')).trim()}`;
}));
licenses.push(`Microsoft VS Code Codicons (https://github.com/microsoft/vscode-codicons)\n${(await readFile(`${codicons}/LICENSE`, 'utf8')).trim()}\n\n${(await readFile(`${codicons}/LICENSE-CODE`, 'utf8')).trim()}`);
await writeFile(join(outdir, 'THIRD-PARTY-NOTICES.txt'), `${licenses.join('\n\n')}\n`);
