import * as vscode from 'vscode';
import type { TemplateProperty } from './itemTemplateLabels';
import { SourceChangeReview } from './sourceChangeReview';
import { choose, editText, StudioContext } from './studioContext';

export interface TemplateExtractionOwner { node: number; label: string }

interface TemplateSlotTarget { node: number; property: TemplateProperty; expected_model: string }

export interface TemplateExtractionDraft {
    model: string;
    key: string;
    resourceOwner: number;
    ownerLabel: string;
    before: string;
    after: string;
}

export class TemplateExtractionReview implements vscode.Disposable {
    private readonly review = new SourceChangeReview({
        scheme: 'ferroui-template-extraction-review',
        context: 'ferroui.reviewingTemplateExtraction',
        command: 'ferroui.templateExtractionReview',
    });

    async open(context: StudioContext, target: TemplateSlotTarget, owners: readonly TemplateExtractionOwner[]): Promise<void> {
        context.ensure();
        const owner = (await choose('Choose Template Resource Scope', owners.map(scope => ({
            label: `$(folder-library) ${scope.label}`, scope,
        }))))?.scope;
        if (!owner) return;
        context.ensure();
        const { panel } = context;
        const { document } = panel;
        const consumer = panel.nodes.find(node => node.id === target.node)?.name ?? 'Reusable';
        const key = (await editText('Enter a unique template resource key', `${consumer}${target.property}`,
            value => value.trim() ? undefined : 'Enter a resource key.', 'Extract Template to Resource'))?.trim();
        if (!key) return;
        const version = document.version;
        const draft = await context.read<TemplateExtractionDraft>('designer_item_templates', {
            ...target, action: 'extract_resource_draft', resource_owner: owner.node, key,
        });
        if (!draft.model || document.isClosed || document.version !== version || draft.before !== document.getText()
            || draft.resourceOwner !== owner.node || draft.key !== key || draft.before === draft.after) {
            throw new Error('The template extraction changed. Prepare the current review again.');
        }

        // Opening Changes can move focus away from the invoking designer. Keep
        // the review bound to the same accepted frame and ordered selection.
        const reviewContext = new StudioContext(panel, context.token, () => !panel.isDisposed);
        const uri = document.uri.toString();
        await this.review.open(`Extract ${draft.key} · ${draft.ownerLabel}`, [{
            edit: { uri, version, edits: [] }, before: draft.before, after: draft.after,
        }], async validate => {
            validate();
            if (document.isClosed || document.version !== version) {
                throw new Error('The XAML changed. Reopen the current template extraction.');
            }
            await reviewContext.edit('designer_item_template', {
                ...target, action: 'extract_resource', resource_owner: draft.resourceOwner,
                key: draft.key, expected_model: draft.model,
            });
            return document.uri;
        });
    }

    dispose(): void { this.review.dispose(); }
}
