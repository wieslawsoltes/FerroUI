import { strict as assert } from 'node:assert';
import * as vscode from 'vscode';
import type { Frame, Page } from 'playwright-core';
import { makeScenarioReviewBranch } from './scenarioReviewFixture';
import { openWorkbench, visibleFrame } from './workbench';

const scenarioFile = 'customer-search.ferroui-scenario.json';
const sourceFile = 'ScenarioView.xaml';
const baselineFile = 'Baselines/customer-search.png';

export async function verifyInstalledScenarioReview(profile: string, workspace: vscode.WorkspaceFolder): Promise<void> {
    const workbench = await openWorkbench(profile);
    const uri = (name: string) => vscode.Uri.joinPath(workspace.uri, name);
    const scenario = uri(scenarioFile);
    const source = uri(sourceFile);
    const baseline = uri(baselineFile);
    const original = new TextDecoder().decode(await vscode.workspace.fs.readFile(source));
    const changed = original.replace('#E4EEE8', '#823E40');
    assert.notEqual(changed, original);
    const writeSource = (xaml: string) => vscode.workspace.fs.writeFile(source, Buffer.from(xaml));
    try {
        const { page } = workbench;
        const firstImage = await approveNewBaseline(page, scenario, baseline);
        const fork = await makeScenarioReviewBranch(workspace.uri.fsPath, [scenarioFile, sourceFile, baselineFile]);
        await writeSource(changed);
        await runScenarioFromTesting(page, 'Customer search', 'Failed');

        const compare = vscode.commands.executeCommand('ferroui.scenario.compare', scenario);
        const picker = page.locator('.quick-input-widget');
        await picker.getByText('Compare Scenario Baselines with Git', { exact: true }).waitFor({ state: 'visible' });
        const reference = picker.locator('.quick-input-box input');
        await reference.fill('main');
        await reference.press('Enter');
        await compare;
        const review = await visibleFrame(page, '#image-review:not([hidden])');
        const approveChanged = review.getByRole('button', { name: 'Approve current image as baseline' });
        await review.getByText(`main · ${fork.slice(0, 8)}`, { exact: true }).waitFor({ state: 'visible' });
        await status(review, 'Awaiting approval');
        await review.getByRole('img', { name: 'Expected screenshot' }).waitFor({ state: 'visible' });
        await review.getByRole('img', { name: 'Current native screenshot' }).waitFor({ state: 'visible' });
        await review.getByRole('button', { name: 'Overlay', exact: true }).click();
        const wipe = review.getByRole('slider', { name: 'Percentage of actual image' });
        await wipe.press('End');
        assert.equal(await wipe.inputValue(), '100');
        await review.getByRole('button', { name: 'Highlight differences' }).click();
        await review.getByRole('img', { name: 'Changed pixels highlighted in magenta' }).waitFor({ state: 'visible' });

        await writeSource(changed + '\n<!-- Edited after capture -->\n');
        await approveChanged.click();
        await review.getByRole('status').filter({ hasText: /changed\. Run the review again\./i }).waitFor({ state: 'visible' });
        assert.deepEqual(await readImage(baseline), firstImage);
        await writeSource(changed);
        await review.getByRole('button', { name: 'Run review again' }).click();
        await review.getByRole('status').waitFor({ state: 'hidden' });
        await approveChanged.click();
        await status(review, 'Baseline verified');
        assert.notDeepEqual(await readImage(baseline), firstImage);
        await review.getByText(/^[\d,.\s]+ changed pixels$/).waitFor({ state: 'visible' });
        await runScenarioFromTesting(page, 'Customer search', 'Passed');

        await approveNewBaseline(page, uri('status.ferroui-scenario.json'), uri('Baselines/status.png'));
        await runScenarioFromTesting(page, 'Status indicator', 'Passed');
        await approveNewBaseline(page, uri('customer-review.ferroui-scenario.json'), uri('Baselines/review-notes.png'));
        await runScenarioFromTesting(page, 'Customer review prototype', 'Passed');
        console.log('Installed Scenario Review passed XAML, RSX and prototype scenarios, Git comparison, stale approval, and fail-to-pass baseline approval.');
    } finally { await workbench.close(); }
}

async function approveNewBaseline(page: Page, scenario: vscode.Uri, baseline: vscode.Uri): Promise<Buffer> {
    const reviews = vscode.window.tabGroups.all.flatMap(group => group.tabs).filter(tab => tab.label.startsWith('Baseline Review · '));
    if (reviews.length) await vscode.window.tabGroups.close(reviews);
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(scenario));
    await vscode.commands.executeCommand('ferroui.scenario.review', scenario);
    const review = await visibleFrame(page, '#image-review:not([hidden])');
    await status(review, 'Baseline needed');
    await review.getByRole('button', { name: 'Approve current image as baseline' }).press('Enter');
    await status(review, 'Baseline verified');
    return readImage(baseline);
}

async function readImage(uri: vscode.Uri): Promise<Buffer> {
    const image = Buffer.from(await vscode.workspace.fs.readFile(uri));
    assert.equal(image.subarray(1, 4).toString(), 'PNG');
    return image;
}

async function status(frame: Frame, text: string) {
    await frame.locator('#workspace-status').filter({ hasText: text }).waitFor({ state: 'visible' });
}

async function runScenarioFromTesting(page: Page, scenarioName: string, expected: 'Failed' | 'Passed') {
    await vscode.commands.executeCommand('workbench.view.testing.focus');
    const explorer = page.getByRole('tree', { name: 'Test Explorer' });
    const scenario = explorer.getByRole('treeitem', { name: new RegExp(`^${scenarioName} \\(`) });
    await scenario.hover();
    await scenario.getByRole('button', { name: 'Run Test', exact: true }).click();
    await explorer.getByRole('treeitem', { name: new RegExp(`^${scenarioName} \\(${expected}\\)`) }).waitFor({ state: 'visible' });
}
