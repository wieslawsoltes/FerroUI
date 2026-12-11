import { strict as assert } from 'node:assert';
import { createHash } from 'node:crypto';
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import type { RustModuleProject } from '../src/cargoTarget';
import type { HostedFrame } from '../src/hostedProtocol';
import type { HostedSourceLocation } from '../src/hostedSources';
import type { HostedTemplateCatalog } from '../src/hostedTemplates';
import type { HostedLayoutSample } from '../src/layoutSampleProtocol';
import type { NativePreview } from '../src/nativePreview';
import type { Source } from '../src/protocol';
import { until } from './wait';

export async function verifyHostedRustTemplates(preview: NativePreview, root: string): Promise<void> {
    const manifest = join(root, 'Cargo.toml');
    const viewPath = join(root, 'app_preview/template_review.rs');
    const rowsPath = join(root, 'app_preview/template_rows.rs');
    const uri = pathToFileURL(viewPath).toString();
    const rowsUri = pathToFileURL(rowsPath).toString();
    const [source, rows] = await Promise.all([readFile(viewPath, 'utf8'), readFile(rowsPath, 'utf8')]);
    const caret = { line: source.split('\n').findIndex(line => line.includes('StackPanel { width:')), character: 10 };
    const project = { workspaceRoot: root, metadata: { manifest, directories: [], package: 'todo-workbench' } };
    const rustProject = { manifest, targets: [join(root, 'main.rs')], features: ['app-preview', 'hot-reload', 'mcp'] };
    const documentFor = (text: string) => preview.inProject({ uri, source: text, language: 'rust', caret }, project);
    const render = async (revision: number, sourceText = source, moduleDraft?: string) => {
        const document = await documentFor(sourceText);
        const result = await preview.renderHostedWorkspace({
            revision, document, assembly: 'todo-workbench', projectPath: '/app_preview/template_review.rs', fixture: 'Review queue',
        }, {
            root,
            rustProject,
            localSources: moduleDraft === undefined ? [] : [{ uri: rowsUri, source: moduleDraft }],
        });
        assert.equal(result.error, null);
        assert.ok(result.frame);
        assert.equal(result.frame.fixture, 'Review queue');
        assert.ok(result.dependencies?.includes(rowsUri), 'Follow the selected artifact’s app-preview module');
        return result.frame;
    };
    const catalog = (frame: HostedFrame) => preview.hostedTemplates<HostedTemplateCatalog>(frame, { action: 'catalog' });
    const first = await render(3200);
    assert.equal(first.templatesAvailable, true);
    const entries = (await catalog(first)).templates;
    const queue = entries.find(entry => entry.label === 'Queue' && entry.member === 'ItemTemplate');
    assert.ok(queue?.assignment, 'The realized list identifies the shared Rust template definition');
    assert.equal(queue.definition.uri, rowsUri);
    assert.equal(queue.assignment.uri, uri);
    assert.equal(queue.canCopy, false);
    const locate = (frame: HostedFrame, target: (typeof queue)['definition'], text: string) =>
        preview.hostedStyles<HostedSourceLocation>(frame, { action: 'locate', address: target.address, range: target.range, source: text });
    const definition = await locate(first, queue.definition, rows);
    assert.equal(lineText(rows, definition), '::ferroui_view::rsx');
    assert.equal(lineText(source, await locate(first, queue.assignment, source)), 'queue_row()');
    await assert.rejects(locate(first, queue.definition, rows + '\n// unsaved'), /source changed/);
    const priority = entries.filter(entry => entry.label === 'Priority');
    assert.deepEqual(priority.map(entry => entry.member).sort(), ['ItemTemplate', 'SelectionBoxItemTemplate']);
    assert.equal(priority[0].owner, priority[1].owner);
    const cell = entries.find(entry => entry.member === 'CellTemplate');
    assert.ok(cell?.assignment);
    assert.equal(cell.typeName, 'TableViewColumn');
    assert.equal(lineText(source, await locate(first, cell.definition, source)), 'rsx');
    assert.equal(cell.definition.uri, uri);
    const { design, invocation, nested } = await readDesignQueue(preview, await documentFor(source), root, rustProject, first.revision);
    assert.equal(first.layoutSampleAvailable, true);
    let live: HostedLayoutSample | undefined;
    await until(async () => {
        const current = await preview.hostedFrame() ?? first;
        assert.equal(current.revision, first.revision);
        try {
            live = await preview.hostedLayoutSample(current, design.anchor, invocation);
            assert.equal(live.sequence, current.sequence);
            return true;
        } catch (error) {
            if (/frame changed/i.test(String(error))) return false;
            throw error;
        }
    });
    assert.ok(live);
    assert.equal(live.revision, first.revision);
    assert.equal(live.source_uri, uri);
    assert.equal(live.source_revision, design.source_revision);
    assert.equal(live.projected_revision, design.projected_revision);
    assert.deepEqual(live.active_block, invocation);
    assert.equal(live.sample.border.height, 105);
    assert.ok(live.sample.border.width > 0);
    assert.equal(live.sample.visible, true);
    const height = live.sample.properties.find(property => property.name === 'Height');
    assert.equal(height?.value, '105');
    assert.equal(height?.origin?.kind, 'local');
    const accepted = { revision: live.revision, sequence: live.sequence };
    await assert.rejects(preview.hostedLayoutSample(accepted, design.anchor, nested), /invocation|scope/i);
    const wrongType = { path: design.anchor.path.map((part, index, path) => index === path.length - 1
        ? { ...part, type_name: 'Button' } : part) };
    await assert.rejects(preview.hostedLayoutSample(accepted, wrongType, invocation), /target|control|declaration/i);

    const staleModule = await render(3201, source, rows.replace('#EEF3FB', '#DCEAFF'));
    const remaining = (await catalog(staleModule)).templates;
    assert.ok(!remaining.some(entry => entry.label === 'Queue'), 'A dirty shared module cannot borrow the compiled template stamp');
    assert.ok(remaining.some(entry => entry.member === 'CellTemplate'));
    await assert.rejects(catalog(first), /current app-hosted preview frame/);
    const editedSource = source.replace('width: 520.0', 'width: 522.0');
    const staleView = await render(3202, editedSource);
    assert.deepEqual((await catalog(staleView)).templates, [], 'The app still uses its compiled Rust fixture');
    await assert.rejects(preview.hostedLayoutSample(accepted, design.anchor, invocation), /frame changed/i);
    const draft = await readDesignQueue(preview, await documentFor(editedSource), root, rustProject, staleView.revision);
    assert.notEqual(draft.design.source_revision, design.source_revision);
    await until(async () => {
        const current = await preview.hostedFrame() ?? staleView;
        assert.equal(current.revision, staleView.revision);
        try {
            await preview.hostedLayoutSample(current, draft.design.anchor, draft.invocation);
        } catch (error) {
            if (/frame changed/i.test(String(error))) return false;
            assert.match(String(error), /compiled Rust declaration/i);
            return true;
        }
        assert.fail('A draft must not sample a native visual from a different compiled revision');
    });
    assert.equal((await catalog(await render(3203))).templates.length, entries.length);
    assert.deepEqual(await Promise.all([readFile(viewPath, 'utf8'), readFile(rowsPath, 'utf8')]), [source, rows]);
    console.log('App Preview verified shared and inline Rust item and cell template sources, and rejected stale compiled sources and frames');
    console.log('App Preview measured the compiled Review queue using the exact current Rust file, invocation and control');
}

async function readDesignQueue(preview: NativePreview, document: Source, workspaceRoot: string,
    rustProject: RustModuleProject, frame: number) {
    const outline = await preview.render(document, { width: 640, height: 480, dark: false }, frame, { workspaceRoot, rustProject });
    assert.ok(outline.image, outline.renderError ?? 'Render the mapped Review queue');
    const queue = outline.nodes.find(node => node.label === 'ListBox' && node.name === 'Queue');
    assert.ok(queue, 'Resolve the Queue declaration from the outer RSX invocation');
    const design = await preview.designLayoutSample(frame, queue.id);
    const invocation = design.active_block;
    assert.ok(invocation);
    assert.equal(design.source_uri, document.uri);
    assert.equal(design.source_revision, createHash('sha256').update(document.source).digest('base64'));
    assert.equal(design.sample.border.height, 105);
    const nested = outline.blocks.find(block => block.start.line > invocation.start.line);
    assert.ok(nested, 'Keep a second, nested RSX invocation in the same source file');
    return { design, invocation, nested };
}

function lineText(source: string, location: HostedSourceLocation): string {
    const { start, end } = location.range;
    assert.equal(start.line, end.line);
    return source.split('\n')[start.line].slice(start.character, end.character);
}
