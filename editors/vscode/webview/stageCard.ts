import type { PrototypeScene, StageCamera, StageFocus, StageImage, StageInfo, StagesRequest } from '../src/stagesProtocol';
import { stageDirectionLabels, stagePointerLabels, stageThemeLabels } from '../src/stagesProtocol';
import { create, icon, iconButton, labelButton } from './dom';
import { PreviewKeyboard } from './previewKeyboard';
import { StageContacts } from './stageContacts';
import type { StageField, StageMenu } from './stageMenu';
import { StageViewport } from './stageViewport';

export class StageCard {
    readonly element = create('article');
    readonly heading = create('h2');
    private readonly grip = icon('gripper');
    private readonly headingLabel = create('span');
    private readonly image = create('img');
    private readonly placeholder = create('div', 'Rendering stage…');
    private readonly status = create('p');
    private readonly size = create('button');
    private readonly sampleSize = create('button');
    private readonly environment = iconButton('paintcan', 'Environment', () => this.edit('environment'));
    private readonly fixture = create('button');
    private readonly states = create('button');
    private readonly mode = iconButton('cursor', 'Interact', () => this.edit('mode'));
    private readonly pause = iconButton('debug-pause', 'Pause', () => this.edit('pause'));
    private readonly checks = iconButton('check-all', 'Preview checks', () => this.send({ type: 'checks', id: this.stage.id, epoch: this.stage.epoch }));
    private readonly breakpoints = iconButton('symbol-ruler', 'Responsive breakpoints', () => this.edit('breakpoints'));
    private readonly more = iconButton('ellipsis', 'Stage actions', () => this.menu.prepare(this.more, this.stage, field => this.edit(field)));
    private readonly keyboard: PreviewKeyboard;
    private readonly contacts: StageContacts;
    private readonly viewport: StageViewport;
    private displayedEpoch?: number;
    private pendingImage = 0;
    private keyboardSupported = false;
    private pointerSupported = false;
    private inputCurrent = false;

    constructor(public stage: StageInfo, private readonly menu: StageMenu, private readonly send: (request: StagesRequest) => void,
        private readonly scene: () => PrototypeScene | null) {
        this.element.className = 'stage-card';
        this.heading.tabIndex = -1;
        this.heading.id = `stage-heading-${stage.id}`;
        this.headingLabel.className = 'stage-heading-label';
        this.grip.hidden = true;
        this.heading.append(this.grip, this.headingLabel);
        this.element.setAttribute('aria-labelledby', this.heading.id);
        const header = create('header');
        header.className = 'stage-card-header';
        const tools = create('div');
        tools.className = 'tool-group';
        tools.setAttribute('role', 'group');
        tools.setAttribute('aria-label', 'Stage tools');
        this.menu.bind(this.more);
        const settings = create('div');
        settings.className = 'stage-settings';
        for (const [button, field] of [[this.size, 'layout'], [this.sampleSize, 'templateSample'], [this.fixture, 'designData'], [this.states, 'state']] as const) {
            button.type = 'button';
            button.className = 'metric stage-setting';
            button.onclick = () => this.edit(field);
        }
        this.viewport = new StageViewport(this.image,
            () => this.send({ type: 'chooseStageZoom', id: this.stage.id, epoch: this.stage.epoch }),
            camera => {
                this.contacts.cancel();
                this.send({ type: 'stageScroll', id: this.stage.id, epoch: this.stage.epoch, camera, revision: this.stage.camera_revision ?? 0 });
            }, () => this.updateInput());
        settings.append(this.size, this.sampleSize, this.environment, this.fixture, this.states, this.viewport.tools);
        header.append(this.heading, tools, settings);
        const artboard = create('div');
        artboard.className = 'stage-artboard preview-surface';
        this.placeholder.className = 'stage-placeholder';
        this.status.className = 'stage-frame-status';
        this.status.setAttribute('role', 'status');
        this.status.hidden = true;
        this.image.draggable = false;
        this.image.hidden = true;
        this.image.onclick = event => this.pointer(event);
        artboard.append(this.placeholder, this.viewport.element, this.status);
        this.keyboard = new PreviewKeyboard(this.element, artboard, stage.id, this.mode, input =>
            this.send({ type: 'keyboard', id: this.stage.id, epoch: this.stage.epoch, input }));
        this.contacts = new StageContacts(this.image, input => this.send({ type: 'contact', ...input }), () => this.keyboard.enter());
        this.breakpoints.hidden = true;
        tools.append(this.mode, this.keyboard.button, this.pause, this.breakpoints, this.checks, this.more);
        this.element.append(header, artboard);
        this.update(stage);
    }

    update(stage: StageInfo): void {
        this.stage = stage;
        const { configuration, status, layout_size: layout } = stage;
        const { name, environment } = configuration;
        this.headingLabel.textContent = this.heading.title = name;
        this.image.alt = `${name} preview`;
        this.element.dataset.mode = configuration.mode;
        this.element.dataset.state = status.state;
        const dimensions = `${Math.round(layout.width)}×${Math.round(layout.height)}`;
        setting(this.size, 'layout', dimensions, `Sizing for ${name} · ${dimensions}`);
        const sample = configuration.target.kind === 'definition' ? configuration.target.options : undefined;
        this.sampleSize.hidden = !sample;
        if (sample) {
            const size = `${sample.width}×${sample.height}`;
            const text = sample.sample_content_override ? ` · ${(sample.sample_content || 'Empty sample').slice(0, 100)}` : '';
            setting(this.sampleSize, 'symbol-ruler', size, `Edit template sample for ${name} · ${size}${text}`);
        }
        const theme = stageThemeLabels[environment.theme];
        const direction = stageDirectionLabels[environment.flow_direction];
        const textSize = configuration.text?.scale_percent ?? 100;
        const settings = [`Environment for ${name}`, theme, direction, configuration.text?.locale,
            textSize === 100 ? undefined : `${textSize}% text`,
            configuration.pointer_input && configuration.pointer_input !== 'automatic' ? `${stagePointerLabels[configuration.pointer_input]} input` : undefined]
            .filter(Boolean).join(' · ');
        labelButton(this.environment, settings,
            environment.theme === 'dark' || environment.theme === 'high_contrast' ? 'color-mode' : 'paintcan');
        const fixture = configuration.design_time_data ? configuration.design_fixture : 'Application values';
        this.fixture.hidden = configuration.design_time_data && !configuration.design_fixture;
        setting(this.fixture, 'database', fixture ?? 'Design defaults', `Design data for ${name} · ${fixture ?? 'View default'}`);
        const states = configuration.states.map(({ group, state }) => `${group} · ${state}`);
        this.states.hidden = states.length === 0;
        if (states.length) setting(this.states, 'symbol-enum', states.length === 1 ? configuration.states[0].state : `${states.length} states`,
            `Visual states for ${name} · ${states.join(' | ')}`);
        labelButton(this.mode, `Interact with ${name}`, configuration.mode === 'select' ? 'cursor' : 'run');
        this.mode.setAttribute('aria-pressed', String(configuration.mode !== 'select'));
        labelButton(this.pause, configuration.auto_update ? `Pause ${name}` : `Resume ${name}`, configuration.auto_update ? 'debug-pause' : 'play');
        labelButton(this.checks, `Preview checks for ${name}`);
        labelButton(this.breakpoints, `Responsive breakpoints for ${name}`);
        labelButton(this.more, `More actions for ${name}`);
        this.checks.disabled = status.state !== 'ready';
        const stateMessages: Record<string, string> = {
            paused: 'Updates paused', pending_source: 'Updating preview…', invalid_source: 'Fix the source to resume preview',
            missing_document: 'Source document is unavailable', failed: 'Preview unavailable',
        };
        const message = status.message ?? stateMessages[status.state];
        if (this.status.textContent !== (message ?? '')) this.status.textContent = message ?? '';
        this.status.hidden = !message || this.image.hidden;
        this.placeholder.textContent = message ?? 'Rendering stage…';
        this.viewport.update(name, stage.camera);
        this.updateInput();
    }

    setReorderable(enabled: boolean): void {
        this.grip.hidden = !enabled;
        this.heading.classList.toggle('stage-drag-title', enabled);
        if (enabled) this.heading.title = `${this.stage.configuration.name} · Drag to reorder`;
    }

    setBreakpointsAvailable(available: boolean): void {
        this.breakpoints.hidden = !available;
    }

    get imageSource(): string | undefined { return this.image.hidden ? undefined : this.image.src; }

    setInput(keyboard: boolean, pointer: boolean, current: boolean): void {
        this.keyboardSupported = keyboard;
        this.pointerSupported = pointer;
        this.inputCurrent = current;
        this.updateInput();
    }

    cancelContacts(): void { this.contacts.cancel(); this.viewport.endDrag(); }

    dispose(): void { this.contacts.cancel(); this.viewport.dispose(); }

    setCamera(epoch: number, camera: StageCamera, revision: number): void {
        if (this.stage.epoch !== epoch) return;
        this.contacts.cancel();
        this.stage.camera = camera;
        this.stage.camera_revision = revision;
        this.viewport.update(this.stage.configuration.name, camera);
    }

    keyboardFocus(epoch: number, focus: StageFocus | null): void {
        if (this.stage.epoch === epoch) this.keyboard.focused(focus);
    }

    async present(epoch: number, image: StageImage): Promise<string | undefined> {
        if (this.stage.epoch !== epoch) return;
        const version = ++this.pendingImage;
        const next = new Image();
        next.src = `data:image/png;base64,${image.png}`;
        try { await next.decode(); } catch { return; }
        if (this.stage.epoch !== epoch || version !== this.pendingImage || !this.element.isConnected) return;
        this.image.src = next.src;
        this.placeholder.hidden = true;
        this.image.hidden = false;
        this.viewport.present(image.width, image.height);
        this.status.hidden = !this.status.textContent;
        this.displayedEpoch = epoch;
        this.updateInput();
        return next.src;
    }

    private updateInput(): void {
        const { id, configuration, epoch, status } = this.stage;
        const live = !this.scene() && configuration.mode === 'live';
        const enabled = live && !this.viewport.panning && configuration.auto_update && this.inputCurrent
            && status.state === 'ready' && this.displayedEpoch === epoch;
        this.keyboard.update(configuration.name, live && this.keyboardSupported, enabled && this.keyboardSupported);
        this.contacts.update(enabled && this.pointerSupported ? { id, epoch } : undefined);
        this.breakpoints.disabled = !this.inputCurrent || Boolean(this.scene())
            || status.state !== 'ready' || this.displayedEpoch !== epoch;
    }

    private edit(field: StageField): void {
        this.send({ type: 'edit', id: this.stage.id, epoch: this.stage.epoch, field });
    }

    private pointer(event: MouseEvent): void {
        const { stage } = this;
        if (this.viewport.panning || stage.status.state !== 'ready' || this.displayedEpoch !== stage.epoch) return;
        const scene = this.scene();
        if (!scene && stage.configuration.mode === 'live' && this.pointerSupported) return;
        if (scene && scene.current !== stage.id) {
            if (scene.overlays.at(-1)?.options.dismiss_on_outside) this.send({ type: 'prototype', command: { action: 'closeOverlay' } });
            return;
        }
        const bounds = this.image.getBoundingClientRect();
        this.send({ type: 'pointer', id: stage.id, epoch: stage.epoch,
            x: (event.clientX - bounds.left) / bounds.width, y: (event.clientY - bounds.top) / bounds.height });
        this.keyboard.enter();
    }
}

function setting(button: HTMLButtonElement, glyph: string, value: string, label: string): void {
    if (button.dataset.value !== value) {
        button.dataset.value = value;
        button.replaceChildren(icon(glyph), create('span', value));
    }
    labelButton(button, label);
}
