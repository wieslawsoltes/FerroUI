import { strict as assert } from 'node:assert';
import { setTimeout as delay } from 'node:timers/promises';
import * as vscode from 'vscode';
import type { Frame, Page } from 'playwright-core';
import { until } from './wait';
import { visibleFrame } from './workbench';
import { drag, point, type WorkbenchPointer } from './workbenchMouse';

const rowCount = 120;

export async function verifyInstalledOutlineScroll(page: Page, workspace: vscode.WorkspaceFolder, pointer: WorkbenchPointer): Promise<void> {
    for (const name of ['OutlineScrolling.xaml', 'outline_scrolling.rs']) {
        const rust = name.endsWith('.rs');
        const source = longOutline(rust);
        const uri = vscode.Uri.joinPath(workspace.uri, name);
        await vscode.workspace.fs.writeFile(uri, new TextEncoder().encode(source));
        const document = await vscode.workspace.openTextDocument(uri);
        const editor = await vscode.window.showTextDocument(document, { viewColumn: vscode.ViewColumn.One, preview: false });
        if (rust) {
            const caret = document.positionAt(source.indexOf('rsx!') + 7);
            editor.selection = new vscode.Selection(caret, caret);
        }
        await vscode.commands.executeCommand('ferroui.openDesigner', uri);
        await vscode.commands.executeCommand('ferroui.showToolbox');
        const toolbox = await visibleFrame(page, '#asset-search');
        await toolbox.locator('#asset-search').fill('TextBox');
        const control = toolbox.getByRole('button', { name: 'TextBox', exact: true });
        await until(async () => await control.isVisible() && await control.isEnabled());
        await vscode.commands.executeCommand('ferroui.showOutline');
        const outline = await visibleFrame(page, '#outline-tree');
        await outline.locator('#outline-mode').selectOption('source');
        await outline.locator('#outline-search').fill('');
        await until(async () => await outline.getByRole('treeitem').count() === rowCount + 1);

        const sourcePoint = async () => {
            await control.click({ trial: true, timeout: 8_000 });
            return point(control);
        };
        const marker = outline.locator('#outline-tree li[data-drop]');
        const bottom = () => outlinePoint(outline, 'bottom');
        const markedNameAt = ({ client }: Awaited<ReturnType<typeof outlinePoint>>) => outline.evaluate(point => {
            const marked = window.document.elementFromPoint(point.x, point.y)?.closest('#outline-tree li[data-drop]');
            return marked?.querySelector('.outline-name')?.textContent ?? undefined;
        }, client);
        const scrollY = () => outline.evaluate(() => window.scrollY);
        const scroll = async (direction: 1 | -1, distance = 96) => {
            const start = await scrollY();
            try {
                await until(async () => (await scrollY() - start) * direction > distance, 3500);
            } catch (error) {
                const state = await outline.evaluate(() => ({
                    end: window.scrollY,
                    limit: window.document.documentElement.scrollHeight - innerHeight,
                    landing: window.document.querySelector('#outline-tree li[data-drop] .outline-name')?.textContent,
                    canDrag: Boolean(window.document.querySelector('#outline-tree li[data-movable]')),
                }));
                throw new Error(`Outline did not continue scrolling ${direction > 0 ? 'down' : 'up'} in ${name}.\n`
                    + JSON.stringify({ start, distance, sourceHeld: await toolbox.locator('body.drag-source').count() === 1, ...state }), { cause: error });
            }
        };

        await outline.evaluate(() => window.scrollTo(0, 0));
        let destination: string | undefined;
        const placeAfterScrolling = async () => {
            const initial = await marker.textContent();
            await scroll(1, 192);
            await until(async () => (await marker.textContent()) !== initial);
            const bottomPoint = await bottom();
            await until(async () => Boolean(await markedNameAt(bottomPoint)), 5_000);
            const top = await outlinePoint(outline, 'top');
            await pointer.move(top.x, top.y);
            await scroll(-1);
            const lower = await bottom();
            await pointer.move(lower.x, lower.y);
            await scroll(1);
            const middle = await outlinePoint(outline, 'middle');
            await pointer.move(middle.x, middle.y);
            // Screen coordinates can update before the webview handles native motion.
            await until(async () => {
                destination = await markedNameAt(middle);
                return Boolean(destination);
            }, 5_000);
            assert.ok(destination, 'A row is marked below the pointer after moving away from the edge.');
            const row = outline.getByRole('treeitem').filter({ has: outline.getByText(destination, { exact: true }) });
            const center = await point(row);
            await pointer.move(center.x, center.y);
            await row.and(outline.locator('[data-drop=inside]')).waitFor({ state: 'visible', timeout: 5_000 });
        };
        await drag(pointer, sourcePoint, bottom, toolbox, outline, marker, {
            route: `${name} Outline edge placement`, hold: placeAfterScrolling,
        });
        await until(() => document.getText() !== source);
        assert.ok(destination);
        const authored = document.getText();
        const start = authored.indexOf(`"${destination}"`);
        assert.ok(start >= 0);
        const end = authored.indexOf('Row', start + destination.length + 2);
        assert.match(authored.slice(start, end < 0 ? undefined : end), rust ? /TextBox\s*\{/ : /<TextBox\b/);
        await vscode.window.showTextDocument(document, { viewColumn: vscode.ViewColumn.One });
        await vscode.commands.executeCommand('undo');
        await until(() => document.getText() === source);
        await until(async () => await outline.getByRole('treeitem').count() === rowCount + 1 && await control.isEnabled());

        await outline.evaluate(() => window.scrollTo(0, 0));
        const revision = document.version;
        await drag(pointer, sourcePoint, bottom, toolbox, outline, marker, {
            route: `${name} Outline edge cancellation`, cancel: true, hold: () => scroll(1),
        });
        await marker.waitFor({ state: 'hidden' });
        const stopped = await scrollY();
        await delay(250);
        assert.equal(await scrollY(), stopped);
        assert.equal(document.version, revision);
        assert.equal(document.getText(), source);

        await outline.evaluate(() => window.scrollTo(0, 0));
        const revised = source.replace('Row001', 'RevisedRow');
        const intervening = new vscode.WorkspaceEdit();
        intervening.replace(uri, new vscode.Range(document.positionAt(0), document.positionAt(source.length)), revised);
        const revisedRow = outline.getByText('RevisedRow', { exact: true });
        let revisedVersion: number | undefined;
        const changeSourceWhileHeld = async () => {
            await scroll(1);
            assert.ok(await vscode.workspace.applyEdit(intervening));
            revisedVersion = document.version;
            await marker.waitFor({ state: 'hidden' });
            await until(async () => await revisedRow.count() === 1 && await control.isEnabled());
            const stopped = await scrollY();
            await delay(250);
            assert.equal(await scrollY(), stopped);
        };
        await drag(pointer, sourcePoint, bottom, toolbox, outline, marker, {
            route: `${name} Outline edge source change`, hold: changeSourceWhileHeld,
        });
        assert.equal(document.version, revisedVersion);
        assert.equal(document.getText(), revised);
        await vscode.window.showTextDocument(document, { viewColumn: vscode.ViewColumn.One });
        await vscode.commands.executeCommand('undo');
        await until(() => document.getText() === source);
        await vscode.window.tabGroups.close(vscode.window.tabGroups.all.flatMap(group => group.tabs).filter(tab => tab.label.endsWith(name)));
        console.log('Installed Outline edge scrolling, exact Undo, Escape and stale-frame rejection passed for ' + name);
    }
}

async function outlinePoint(outline: Frame, zone: 'top' | 'middle' | 'bottom') {
    const viewport = await (await outline.frameElement()).boundingBox();
    assert.ok(viewport);
    const geometry = await outline.evaluate(zone => {
        const top = document.querySelector('#outline-header')!.getBoundingClientRect().bottom;
        const bottom = innerHeight;
        const y = zone === 'top' ? top + 8 : zone === 'bottom' ? bottom - 8 : (top + bottom) / 2;
        return { fraction: y / bottom, client: { x: innerWidth / 2, y } };
    }, zone);
    return { x: viewport.x + viewport.width / 2, y: viewport.y + viewport.height * geometry.fraction, client: geometry.client };
}

function longOutline(rust: boolean): string {
    const rows = Array.from({ length: rowCount }, (_, index) => 'Row' + String(index + 1).padStart(3, '0'));
    return rust ? `fn view() -> Element {\n    rsx! {\n        StackPanel {\n${rows.map(name => `            StackPanel { name: "${name}" }`).join('\n')}\n        }\n    }\n}\n`
        : `<StackPanel xmlns="https://github.com/ferroui">\n${rows.map(name => `    <StackPanel Name="${name}" />`).join('\n')}\n</StackPanel>\n`;
}
