import test from 'node:test';
import { strict as assert } from 'node:assert';
import { access, readdir, readFile, stat } from 'node:fs/promises';
import { dirname, join, normalize } from 'node:path';
import { fileURLToPath } from 'node:url';

const extensionRoot = dirname(fileURLToPath(new URL('./', import.meta.url)));
const repoRoot = normalize(join(extensionRoot, '../..'));

async function readJson(relativePath) {
    return JSON.parse(await readFile(join(extensionRoot, relativePath), 'utf8'));
}

function resolveNls(text, nls) {
    if (typeof text !== 'string') return '';
    return text.replace(/%([^%]+)%/g, (_, key) => nls[key] ?? `%${key}%`);
}

function collectNlsKeys(node, keys = new Set()) {
    if (typeof node === 'string') {
        const match = node.match(/^%([^%\s]+)%$/);
        if (match) keys.add(match[1]);
    } else if (Array.isArray(node)) {
        for (const item of node) collectNlsKeys(item, keys);
    } else if (node && typeof node === 'object') {
        for (const value of Object.values(node)) collectNlsKeys(value, keys);
    }
    return keys;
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
    const nls = await readJson('package.nls.json');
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
        for (const match of resolveNls(welcome.contents, nls).matchAll(/command:(ferroui\.[A-Za-z0-9_.]+)/g)) {
            assert.ok(declared.has(match[1]), `Undeclared viewsWelcome command: ${match[1]}`);
        }
    }
    for (const walkthrough of manifest.contributes.walkthroughs ?? []) {
        for (const step of walkthrough.steps ?? []) {
            for (const match of resolveNls(step.description, nls).matchAll(/command:(ferroui\.[A-Za-z0-9_.]+)/g)) {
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
        'package.nls.json',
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

test('package.nls.json covers every %key% token in package.json with no orphans', async () => {
    const manifest = await readJson('package.json');
    const nls = await readJson('package.nls.json');
    const referenced = collectNlsKeys(manifest);
    assert.ok(referenced.size >= 100, `Expected localized manifest tokens, found ${referenced.size}`);
    for (const key of referenced) {
        assert.equal(typeof nls[key], 'string', `Missing package.nls.json key: ${key}`);
        assert.ok(nls[key].trim().length > 0, `Empty package.nls.json value for: ${key}`);
    }
    for (const key of Object.keys(nls)) {
        assert.ok(referenced.has(key), `Orphan package.nls.json key not referenced by package.json: ${key}`);
    }
});

test('Marketplace showcase images in README.md exist, stay lightweight, and are staged for VSIX', async () => {
    const readme = await readFile(join(extensionRoot, 'README.md'), 'utf8');
    const ignoreLines = new Set(
        (await readFile(join(extensionRoot, '.vscodeignore'), 'utf8'))
            .split(/\r?\n/)
            .map(line => line.trim())
            .filter(Boolean),
    );
    const packageScript = await readFile(join(extensionRoot, 'package-platform.mjs'), 'utf8');
    const imageRefs = [...readme.matchAll(/!\[[^\]]*\]\((media\/showcase\/[^)]+\.png)\)/g)].map(m => m[1]);
    assert.ok(imageRefs.length >= 3, `Expected at least 3 showcase images in README.md, found ${imageRefs.length}`);
    assert.ok(ignoreLines.has('!media/showcase/*.png'), 'media/showcase/*.png must be whitelisted in .vscodeignore');
    assert.ok(packageScript.includes("'media/showcase'"), 'media/showcase must be staged in package-platform.mjs');
    for (const rel of imageRefs) {
        const info = await stat(join(extensionRoot, rel));
        assert.ok(info.isFile(), `Missing showcase image: ${rel}`);
        assert.ok(info.size > 1024 && info.size <= 150 * 1024, `Showcase image ${rel} should stay lightweight (<=150 KiB), got ${info.size} bytes`);
    }
});

test('ferrostages.schema.json validates workspace *.ferrostages fixtures strictly', async () => {
    const manifest = await readJson('package.json');
    const reg = (manifest.contributes.jsonValidation ?? []).find(entry => entry.fileMatch === '*.ferrostages');
    assert.ok(reg, 'package.json must register jsonValidation for *.ferrostages');
    const schema = await readJson(reg.url.replace(/^\.\//, ''));
    assert.equal(schema.additionalProperties, false);
    const defs = schema.$defs;
    const allowedTop = new Set(Object.keys(schema.properties));
    const allowedStage = new Set(Object.keys(defs.stageSpec.properties));
    const allowedEnv = new Set(Object.keys(defs.previewEnvironment.properties));
    const actionKinds = new Map(defs.prototypeAction.oneOf.map(v => [v.properties.kind.const, v]));

    const fixturePath = join(extensionRoot, 'test', 'fixtures', 'customer-review.ferrostages');
    const stageSet = JSON.parse(await readFile(fixturePath, 'utf8'));
    for (const req of schema.required) assert.ok(req in stageSet, `Missing required top-level field ${req}`);
    for (const key of Object.keys(stageSet)) assert.ok(allowedTop.has(key), `Unexpected top-level field ${key}`);
    assert.ok(schema.properties.version.enum.includes(stageSet.version));
    assert.ok(Array.isArray(stageSet.stages) && stageSet.stages.length > 0 && stageSet.stages.length <= schema.properties.stages.maxItems);

    for (const stage of stageSet.stages) {
        for (const req of defs.stageSpec.required) assert.ok(req in stage, `Stage ${stage.name} missing ${req}`);
        for (const key of Object.keys(stage)) assert.ok(allowedStage.has(key), `Unexpected stage field ${key}`);
        for (const key of Object.keys(stage.environment)) assert.ok(allowedEnv.has(key), `Unexpected environment field ${key}`);
        assert.ok(defs.previewEnvironment.properties.theme.enum.includes(stage.environment.theme));
        assert.ok(defs.previewEnvironment.properties.flow_direction.enum.includes(stage.environment.flow_direction));
        assert.ok(defs.stageSpec.properties.mode.enum.includes(stage.mode));
    }
    for (const link of stageSet.prototype?.links ?? []) {
        const variant = actionKinds.get(link.action?.kind);
        assert.ok(variant, `Unknown prototype action kind: ${link.action?.kind}`);
        for (const req of variant.required) assert.ok(req in link.action, `Action ${link.action.kind} missing ${req}`);
        for (const key of Object.keys(link.action)) assert.ok(key in variant.properties, `Unexpected action field ${key}`);
    }
    for (const tr of stageSet.prototype_transitions ?? []) {
        assert.equal(typeof tr.link, 'number');
        assert.ok(defs.prototypeTransition.properties.effect.enum.includes(tr.transition.effect));
        assert.ok(defs.prototypeTransition.properties.easing.enum.includes(tr.transition.easing));
        assert.ok(tr.transition.duration_ms >= 1 && tr.transition.duration_ms <= 10000);
    }
});

test('ferroui.types configuration schema matches ferroui-designer-language TypeInfo metadata', async () => {
    const manifest = await readJson('package.json');
    const typesConfig = manifest.contributes.configuration.properties['ferroui.types'];
    assert.equal(typesConfig.type, 'array');
    const itemSchema = typesConfig.items;
    assert.equal(itemSchema.additionalProperties, false);
    assert.deepEqual(itemSchema.required, ['name', 'namespace', 'documentation']);
    const propSchema = itemSchema.properties.properties.additionalProperties;
    assert.equal(propSchema.additionalProperties, false);
    assert.deepEqual(propSchema.required, ['name', 'type_name', 'documentation']);

    const allowedTypeKeys = new Set(Object.keys(itemSchema.properties));
    const allowedPropKeys = new Set(Object.keys(propSchema.properties));
    const generated = JSON.parse(await readFile(join(repoRoot, 'src/FerroUI.Designer.Language/schema.json'), 'utf8'));
    assert.ok(Array.isArray(generated) && generated.length >= 20);

    for (const rawEntry of generated.slice(0, 25)) {
        const { namespace_aliases: _ignored, ...entry } = rawEntry;
        for (const req of itemSchema.required) assert.equal(typeof entry[req], 'string', `Generated type ${entry.name} missing ${req}`);
        for (const key of Object.keys(entry)) assert.ok(allowedTypeKeys.has(key), `Unexpected TypeInfo field ${key} on ${entry.name}`);
        for (const [propName, prop] of Object.entries(entry.properties ?? {})) {
            for (const req of propSchema.required) assert.equal(typeof prop[req], 'string', `${entry.name}.${propName} missing ${req}`);
            for (const key of Object.keys(prop)) assert.ok(allowedPropKeys.has(key), `Unexpected PropertyInfo field ${key} on ${entry.name}.${propName}`);
        }
    }
});

test('vscode-languageclient and minimatch support ferroui-xaml-lsp fileOperations didRename globs', async () => {
    const fileOps = await readFile(join(extensionRoot, 'node_modules/vscode-languageclient/lib/common/fileOperations.js'), 'utf8');
    assert.ok(!fileOps.includes('.makeRe('), 'vscode-languageclient must not call removed minimatch@10 Minimatch.makeRe()');
    const { Minimatch } = await import('minimatch');
    const glob = '**/*.{xaml,png,jpg,jpeg,webp,gif,bmp,ico,svg,ttf,otf,woff,woff2,wav,mp3,ogg,mp4,webm}';
    const matcher = new Minimatch(glob, { dot: true, nocase: false, windowsPathsNoEscape: true });
    assert.ok(matcher.set.length > 0);
    assert.equal(matcher.match('/ws/Published Asset Move/Assets/Logo Ł.png'), true);
    assert.equal(matcher.match('/ws/Published Asset Move/Assets/Archive/Logo #2.png'), true);
    assert.equal(matcher.match('/ws/Published Asset Move/Assets/notes.txt'), false);
});
