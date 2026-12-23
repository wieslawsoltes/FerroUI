import type { StageDefinitionOptions, StageDefinitionTarget, StageMatrix, StageMatrixSize } from './stagesProtocol';
import { dimensions } from './stageEnvironmentPicker';
import { choose, editText } from './studioContext';

type SampleContent = NonNullable<StageMatrix['sample_contents']>[number];

export function supportsStageSampleContent(target: StageDefinitionTarget): boolean {
    return ['ControlTemplate', 'DataTemplate', 'TreeDataTemplate', 'ControlTheme', 'Style']
        .includes(target.anchor.path.at(-1)?.type_name ?? '');
}

export async function editStageSample(target: StageDefinitionTarget): Promise<boolean> {
    const { options } = target;
    const choice = await choose('Template sample', [
        { label: '$(symbol-ruler) Sample size…', action: 'size' as const },
        ...(supportsStageSampleContent(target) ? [{ label: '$(symbol-string) Sample content…', action: 'content' as const }] : []),
        ...(options.sample_content_override && target.consumer ? [{ label: '$(database) Use fixture item', action: 'fixture' as const }] : []),
    ]);
    switch (choice?.action) {
        case 'size': {
            const bounds = await dimensions(options.width, options.height, 'Template sample size', [1, 8192]);
            if (!bounds) return false;
            Object.assign(options, bounds);
            return true;
        }
        case 'content': {
            const content = await sampleText(options.sample_content);
            if (content === undefined) return false;
            options.sample_content = content;
            options.sample_content_override = true;
            return true;
        }
        case 'fixture':
            delete options.sample_content_override;
            return true;
        default: return false;
    }
}

export function sampleSizes(base: StageDefinitionOptions, current: StageMatrixSize[]) {
    return editVariants('Sample sizes', current, value => `${value.width} × ${value.height}`, async name => {
        const bounds = await dimensions(base.width, base.height, 'Template sample size', [1, 8192]);
        return bounds && { name, ...bounds };
    });
}

export function sampleContents(base: StageDefinitionOptions, current: SampleContent[]) {
    return editVariants('Sample content', current, value => value.content.slice(0, 100), async name => {
        const content = await sampleText(base.sample_content);
        return content === undefined ? undefined : { name, content };
    });
}

function sampleText(value: string) {
    return editText('Text shown by the template sample. Leave blank for empty content.', value,
        value => Buffer.byteLength(value, 'utf8') <= 65_536 ? undefined : 'Use at most 64 KiB of sample text.', 'Template sample content');
}

async function editVariants<T extends { name: string }>(title: string, initial: T[], describe: (value: T) => string,
    read: (name: string) => Promise<T | undefined>): Promise<T[]> {
    let values = initial;
    for (;;) {
        const choice = await choose(title, [
            ...(values.length < 16 ? [{ label: '$(add) Add variant…', action: 'add' as const }] : []),
            ...values.map(value => ({ label: `$(trash) Remove ${value.name}`, description: describe(value), action: 'remove' as const, value })),
            { label: '$(check) Done', action: 'done' as const },
        ]);
        if (!choice) return initial;
        if (choice.action === 'done') return values;
        if (choice.action === 'remove') { values = values.filter(value => value !== choice.value); continue; }
        const name = (await editText('Variant name', undefined, value => {
            const name = value.trim();
            if (!name || Buffer.byteLength(name, 'utf8') > 64) return 'Enter a name of at most 64 bytes.';
            if (values.some(value => value.name === name)) return 'Choose a unique variant name.';
        }, title))?.trim();
        if (!name) continue;
        const value = await read(name);
        if (value) values = [...values, value];
    }
}
