import test from 'node:test';
import { strict as assert } from 'node:assert';
import { access, readdir, readFile } from 'node:fs/promises';
import { dirname, join, normalize } from 'node:path';
import { fileURLToPath } from 'node:url';

const extensionRoot = dirname(fileURLToPath(new URL('./', import.meta.url)));
const repoRoot = normalize(join(extensionRoot, '../..'));

async function readJson(relativePath) {
    return JSON.parse(await readFile(join(extensionRoot, relativePath), 'utf8'));
}

function collectRegexStrings(node, results = []) {
    if (Array.isArray(node)) {
        for (const item of node) collectRegexStrings(item, results);
    } else if (node && typeof node === 'object') {
        for (const [key, value] of Object.entries(node)) {
            if (['match', 'begin', 'end', 'while', 'start', 'end', 'increaseIndentPattern', 'decreaseIndentPattern', 'beforeText', 'afterText', 'wordPattern'].includes(key) && typeof value === 'string') {
                results.push({ key, pattern: value });
            } else {
                collectRegexStrings(value, results);
            }
        }
    }
    return results;
}

test('package.json and package-lock.json versions stay synchronized', async () => {
    const manifest = await readJson('package.json');
    const lock = await readJson('package-lock.json');
    assert.match(manifest.version, /^\d+\.\d+\.\d+$/);
    assert.equal(lock.version, manifest.version);
    assert.equal(lock.packages[''].version, manifest.version);
});

test('all menu, keybinding, viewsWelcome, and walkthrough ferroui.* commands are declared', async () => {
    const manifest = await readJson('package.json');
    const declared = new Set(manifest.contributes.commands.map(entry => entry.command));
    assert.equal(declared.size, manifest.contributes.commands.length, 'Duplicate command declarations in package.json');

    for (const binding of manifest.contributes.keybindings ?? []) {
        if (binding.command.startsWith('ferroui.')) {
            assert.ok(declared.has(binding.command), `Undeclared keybinding command: ${binding.command}`);
        }
    }
    for (const [menu, entries] of Object.entries(manifest.contributes.menus ?? {})) {
        for (const entry of entries) {
            if (entry.command?.startsWith('ferroui.')) {
                assert.ok(declared.has(entry.command), `Undeclared menu[${menu}] command: ${entry.command}`);
            }
        }
    }
    for (const welcome of manifest.contributes.viewsWelcome ?? []) {
        for (const match of welcome.contents.matchAll(/command:(ferroui\.[A-Za-z0-9_.]+)/g)) {
            assert.ok(declared.has(match[1]), `Undeclared viewsWelcome command: ${match[1]}`);
        }
    }
    for (const walkthrough of manifest.contributes.walkthroughs ?? []) {
        for (const step of walkthrough.steps ?? []) {
            for (const match of (step.description ?? '').matchAll(/command:(ferroui\.[A-Za-z0-9_.]+)/g)) {
                assert.ok(declared.has(match[1]), `Undeclared walkthrough command: ${match[1]}`);
            }
            for (const event of step.completionEvents ?? []) {
                const match = event.match(/^onCommand:(ferroui\.[A-Za-z0-9_.]+)$/);
                if (match) {
                    assert.ok(declared.has(match[1]), `Undeclared walkthrough completionEvent command: ${match[1]}`);
                }
            }
        }
    }
});

test('all contributed assets and icons exist and are whitelisted for VSIX packaging', async () => {
    const manifest = await readJson('package.json');
    const buildScript = await readFile(join(extensionRoot, 'build.mjs'), 'utf8');
    const ignoreLines = new Set(
        (await readFile(join(extensionRoot, '.vscodeignore'), 'utf8'))
            .split(/\r?\n/)
            .map(line => line.trim())
            .filter(Boolean),
    );
    const packageScript = await readFile(join(extensionRoot, 'package-platform.mjs'), 'utf8');

    const iconRefs = new Set();
    for (const container of [...(manifest.contributes.viewsContainers?.activitybar ?? []), ...(manifest.contributes.viewsContainers?.panel ?? [])]) {
        if (container.icon?.startsWith('dist/icons/')) iconRefs.add(container.icon.slice('dist/icons/'.length));
    }
    for (const views of Object.values(manifest.contributes.views ?? {})) {
        for (const view of views) {
            if (view.icon?.startsWith('dist/icons/')) iconRefs.add(view.icon.slice('dist/icons/'.length));
        }
    }
    for (const icon of iconRefs) {
        assert.ok(buildScript.includes(`'${icon}'`), `Icon ${icon} referenced in package.json is not copied by build.mjs`);
    }

    const assetPaths = [
        manifest.icon,
        'README.md',
        'CHANGELOG.md',
        'LICENSE',
        ...(manifest.contributes.languages ?? []).map(lang => lang.configuration),
        ...(manifest.contributes.grammars ?? []).map(grammar => grammar.path),
        ...(manifest.contributes.jsonValidation ?? []).map(entry => entry.url),
        ...(manifest.contributes.snippets ?? []).map(snippet => snippet.path),
        ...(manifest.contributes.walkthroughs ?? []).flatMap(wt => wt.steps.map(step => step.media?.markdown)),
    ].filter(Boolean).map(p => p.replace(/^\.\//, ''));

    for (const asset of assetPaths) {
        await access(join(extensionRoot, asset));
        if (asset.endsWith('.json')) {
            await readJson(asset);
        }
        const dir = dirname(asset);
        const ext = asset.slice(asset.lastIndexOf('.'));
        const whitelisted = ignoreLines.has(`!${asset}`) || ignoreLines.has(`!${dir}/*${ext}`) || ignoreLines.has(`!${dir}/*`);
        assert.ok(whitelisted, `Asset ${asset} is not whitelisted in .vscodeignore`);
        const staged = packageScript.includes(`'${asset}'`) || packageScript.includes(`'${dir}'`);
        assert.ok(staged, `Asset ${asset} is not staged in package-platform.mjs`);
    }
});

test('XAML TextMate grammar and language configuration compile and match FerroUI constructs', async () => {
    const grammar = await readJson('syntaxes/ferroui-xaml.tmLanguage.json');
    const langConfig = await readJson('language-configuration.json');
    for (const { key, pattern } of [...collectRegexStrings(grammar), ...collectRegexStrings(langConfig)]) {
        assert.doesNotThrow(() => new RegExp(pattern), `Invalid regex in ${key}: ${pattern}`);
    }

    const markupRegex = new RegExp(grammar.repository['markup-extension'].begin);
    for (const sample of ['{Binding Name}', '{CompiledBinding Path=Title}', '{StaticResource AccentBrush}', '{x:Static local:Theme.Dark}']) {
        assert.ok(markupRegex.test(sample), `Expected markup-extension pattern to match ${sample}`);
    }
    const attachedRegex = new RegExp(grammar.repository['attached-attribute'].match);
    assert.ok(attachedRegex.test('Grid.Row="1"'));
    assert.ok(attachedRegex.test('Canvas.Left="24"'));

    const directiveRegex = new RegExp(grammar.repository['directive-attribute'].match);
    assert.ok(directiveRegex.test('x:Name="SubmitButton"'));
    assert.ok(directiveRegex.test('d:DesignWidth="640"'));

    const colorRegex = new RegExp(grammar.repository['hex-color'].match);
    assert.ok(colorRegex.test('#FF2563EB'));
    assert.ok(colorRegex.test('#1E1E2E'));
});

test('XAML and RSX snippets are well-formed and avoid redundant default namespaces', async () => {
    const xamlSnippets = await readJson('snippets/ferroui-xaml.json');
    const rsxSnippets = await readJson('snippets/ferroui-rsx.json');
    assert.ok(Object.keys(xamlSnippets).length >= 10);
    assert.ok(Object.keys(rsxSnippets).length >= 6);
    for (const [name, snippet] of Object.entries({ ...xamlSnippets, ...rsxSnippets })) {
        assert.ok(typeof snippet.prefix === 'string' && snippet.prefix.length > 0, `Missing prefix for ${name}`);
        assert.ok(Array.isArray(snippet.body) && snippet.body.length > 0, `Missing body for ${name}`);
        assert.ok(typeof snippet.description === 'string' && snippet.description.length > 0, `Missing description for ${name}`);
        const text = snippet.body.join('\n');
        assert.ok(!text.includes('xmlns:winui='), `Snippet ${name} must not declare redundant default namespaces`);
    }
});

test('scenario.schema.json matches all workspace scenario fixtures', async () => {
    const schema = await readJson('schemas/scenario.schema.json');
    const stepVariants = new Map(
        schema.properties.steps.items.oneOf.map(variant => [variant.properties.action.const, variant]),
    );
    const allowedTopLevel = new Set(Object.keys(schema.properties));

    const fixtureDirs = [
        join(extensionRoot, 'test', 'fixtures'),
        join(repoRoot, 'docs', 'designer', 'samples', 'scenarios'),
    ];
    let checked = 0;
    for (const dir of fixtureDirs) {
        const files = (await readdir(dir)).filter(file => file.endsWith('.ferroui-scenario.json'));
        for (const file of files) {
            const scenario = JSON.parse(await readFile(join(dir, file), 'utf8'));
            assert.equal(scenario.version, 1, `${file}: version must be 1`);
            assert.ok(typeof scenario.name === 'string' && scenario.name.length > 0, `${file}: name required`);
            assert.ok(typeof scenario.document === 'string' && scenario.document.length > 0, `${file}: document required`);
            assert.ok(Array.isArray(scenario.steps) && scenario.steps.length > 0, `${file}: steps required`);
            for (const key of Object.keys(scenario)) {
                assert.ok(allowedTopLevel.has(key), `${file}: unexpected top-level property ${key}`);
            }
            for (const step of scenario.steps) {
                const variant = stepVariants.get(step.action);
                assert.ok(variant, `${file}: unknown scenario step action ${step.action}`);
                const allowedKeys = new Set(Object.keys(variant.properties));
                for (const req of variant.required) {
                    assert.ok(req in step, `${file}: step ${step.action} missing required field ${req}`);
                }
                for (const key of Object.keys(step)) {
                    assert.ok(allowedKeys.has(key), `${file}: step ${step.action} has unknown property ${key}`);
                }
            }
            checked++;
        }
    }
    assert.ok(checked >= 4, `Expected at least 4 scenario fixtures, checked ${checked}`);
});
