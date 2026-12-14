import { randomBytes } from 'node:crypto';
import * as vscode from 'vscode';
import { DEFAULT_VIEWPORT, MAX_VIEWPORT_SIZE, MIN_VIEWPORT_SIZE, type DetailsView, type Language } from './protocol';

export function webviewOptions(root: vscode.Uri): vscode.WebviewOptions {
    return {
        enableScripts: true,
        localResourceRoots: ['dist', 'media'].map(folder => vscode.Uri.joinPath(root, folder)),
    };
}

export function designerHtml(webview: vscode.Webview, root: vscode.Uri, language: Language): string {
    const alternate = language === 'rust' ? 'XAML' : 'RSX';
    const authored = language === 'rust' ? 'Rust' : 'XAML';
    return page(webview, root, 'designer', 'FerroUI Designer', `
<header class="toolbar" aria-label="Designer toolbar">
    <nav class="segments" aria-label="Designer view">
        <button id="preview-tab" aria-pressed="true" aria-controls="preview">Design</button>
        <button id="source-tab" aria-pressed="false" aria-controls="counterpart">${alternate}</button>
    </nav>
    <select id="blocks" aria-label="RSX invocation" hidden></select>
    <div id="canvas-tools" class="canvas-tools">
        <div class="canvas-mode segments" role="group" aria-label="Canvas mode">
            <button type="button" id="canvas-select" aria-pressed="true">Select</button>
            <button type="button" id="canvas-interact" aria-pressed="false" disabled>Interact</button>
        </div>
        <button id="viewport-button" class="metric" popovertarget="viewport-menu" aria-label="Preview size and theme" title="Preview size and theme">
            ${icon('layout')}<span id="dimensions"></span>${icon('chevron-down')}
        </button>
        <div class="zoom-controls" role="group" aria-label="Canvas zoom">
            ${tool('zoom-out', 'remove', 'Zoom out (−)')}
            <button id="zoom-button" class="metric" popovertarget="zoom-menu" aria-label="Zoom options" title="Zoom options">
                <span id="zoom-value">Fit</span>${icon('chevron-down')}
            </button>
            ${tool('zoom-in', 'add', 'Zoom in (+)')}
        </div>
        ${tool('pan', 'move', 'Pan canvas (Space and drag)', 'aria-pressed="false"')}
        ${tool('marquee-button', 'screen-normal', 'Marquee Select', 'aria-pressed="false" disabled')}
        ${tool('canvas-text-button', 'edit', 'Edit Text (F2)', 'aria-controls="canvas-text-editor" disabled')}
        ${tool('guides-button', 'symbol-ruler', 'Canvas Guides', 'popovertarget="guides-menu" aria-haspopup="dialog" disabled')}
        ${tool('snapping-button', 'magnet', 'Snapping', 'popovertarget="snapping-menu" aria-haspopup="dialog" hidden disabled')}
        ${tool('spacing-button', 'arrow-swap', 'Show Spacing Handles', 'aria-pressed="false" aria-controls="spacing-overlay" hidden disabled')}
        ${tool('grid-tracks-button', 'table', 'Show Grid Tracks', 'aria-pressed="false" aria-controls="grid-tracks-overlay" disabled')}
        ${tool('grid-cells-button', 'selection', 'Show Grid Cell Range', 'aria-pressed="false" aria-controls="grid-cells-overlay" hidden disabled')}
        <output id="canvas-recording" class="canvas-recording" role="status" hidden>${icon('circle-filled')}<span></span></output>
    </div>
    <div class="dock-tools" role="group" aria-label="Workbench views">
        ${tool('toolbox-button', 'extensions', 'Show Toolbox')}
        ${tool('outline-button', 'list-tree', 'Show Outline')}
        ${tool('properties-button', 'settings-gear', 'Show Properties')}
        ${tool('refresh', 'refresh', 'Refresh preview')}
        ${tool('actions-button', 'ellipsis', 'More designer actions', 'popovertarget="actions-menu"')}
    </div>
    <nav id="definition-breadcrumb" class="definition-breadcrumb" aria-label="Definition preview" hidden>
        ${tool('return-document', 'arrow-left', 'Return to document preview')}
        <span id="definition-parent" class="definition-parent">Document</span>
        ${icon('chevron-right')}
        <span class="definition-location" aria-current="location">${icon('symbol-structure')}<span id="definition-title"></span></span>
        ${tool('pin-definition', 'pin', 'Pin Definition to Stages', 'hidden')}
    </nav>
</header>
<div class="designer-content">
<div id="status" class="status" role="status" hidden></div>
<main id="preview" aria-label="Design" aria-busy="true">
    <div id="canvas" class="canvas preview-surface" tabindex="0" role="region" aria-label="Preview canvas" aria-keyshortcuts="0 1 + - Space Enter ArrowUp ArrowDown Shift+R Shift+G F2 Alt+ArrowUp Alt+ArrowDown Alt+ArrowLeft Alt+ArrowRight">
        <div id="stage" class="stage">
            <div id="placeholder" class="placeholder">${icon('preview')}<span id="empty-state">Rendering preview…</span></div>
            <div id="artboard" class="artboard" hidden>
                <canvas id="frame" role="img" aria-label="Rendered FerroUI view" data-touch-drag></canvas>
                <div id="canvas-grid" aria-hidden="true" hidden></div>
                <div id="hover-box" class="control-outline hover-outline" hidden></div>
                <div id="selection-box" class="control-outline" hidden><div id="resize-handles" role="group" aria-label="Resize handles" hidden></div></div>
                <div id="selection-group" aria-hidden="true"></div>
                <div id="drop-owner" class="control-outline drop-owner" aria-hidden="true" hidden></div>
                <div id="drop-before" class="control-outline drop-neighbor" aria-hidden="true" hidden></div>
                <div id="drop-after" class="control-outline drop-neighbor" aria-hidden="true" hidden></div>
                <div id="drop-box" class="control-outline drop-outline" hidden></div>
                <div id="scroll-viewport-outline" class="control-outline scroll-viewport-outline" aria-hidden="true" hidden></div>
                <div id="arrangement-draft" aria-hidden="true"></div>
                <div id="marquee-outline" aria-hidden="true" hidden></div>
                <div id="canvas-snap-lines" aria-hidden="true"></div>
                <div id="focus-order" class="focus-overlay" role="group" aria-label="Native keyboard navigation" hidden></div>
                <div id="spacing-overlay" class="spacing-overlay" role="group" aria-label="Measured spacing handles" hidden>
                    <canvas id="spacing-bands" aria-hidden="true"></canvas>
                    <div id="spacing-grips"></div>
                    <span id="spacing-value" aria-hidden="true" hidden></span>
                </div>
                <div id="grid-tracks-overlay" class="grid-tracks-overlay" role="group" aria-label="Grid tracks" hidden>
                    <canvas id="grid-track-lines" aria-hidden="true"></canvas>
                    <div id="grid-track-marks"></div>
                    <span id="grid-track-value" class="grid-track-label" aria-hidden="true" hidden></span>
                </div>
                <div id="grid-cells-overlay" class="grid-cells-overlay" role="group" aria-label="Grid cell range" hidden>
                    <canvas id="grid-cell-outline" aria-hidden="true"></canvas>
                    <div id="grid-cell-handles"></div>
                    <output id="grid-cell-label" class="grid-track-label" aria-live="off"></output>
                </div>
            </div>
        </div>
    </div>
    <div id="guide-overlay" class="guide-overlay" hidden>
        <canvas id="ruler-top" class="canvas-ruler" role="img" aria-label="Horizontal ruler"></canvas>
        <canvas id="ruler-left" class="canvas-ruler" role="img" aria-label="Vertical ruler"></canvas>
        <span id="ruler-origin" class="ruler-origin" title="Logical pixels" aria-hidden="true">px</span>
        <div id="guide-lines" class="guide-lines" role="group" aria-label="Canvas guides"></div>
        <div id="guide-ghost" class="guide-line guide-ghost" aria-hidden="true" hidden><span></span></div>
    </div>
    <div id="selection-actions" class="selection-actions" role="group" aria-label="Selected controls" hidden>
        <button id="selection-label" class="selection-label" title="Reveal selection in source">${icon('go-to-file')}<span id="selected-control" aria-live="polite"></span></button>
        ${tool('selection-navigation', 'list-selection', 'Navigate selection', 'popovertarget="selection-navigation-menu" hidden')}
        ${tool('canvas-sizing', 'symbol-ruler', 'Sizing', 'popovertarget="canvas-sizing-editor" aria-haspopup="dialog" hidden disabled')}
        ${tool('canvas-flow-layout', 'layout', 'Panel Flow', 'popovertarget="canvas-flow-layout-editor" aria-haspopup="dialog" hidden disabled')}
        ${tool('canvas-scroll-layout', 'map-horizontal', 'Scroll Layout', 'popovertarget="canvas-scroll-layout-editor" aria-haspopup="dialog" hidden disabled')}
        ${tool('canvas-arrangement', 'split-horizontal', 'Smart Arrangement', 'popovertarget="canvas-arrangement-editor" aria-haspopup="dialog" hidden disabled')}
        ${tool('canvas-authored-layers', 'layers', 'Authored Layers', 'aria-haspopup="dialog" hidden disabled')}
    </div>
    <div id="selection-navigation-menu" class="popover selection-navigation-menu" popover aria-label="Related controls">
        <button type="button" id="selection-parent" aria-keyshortcuts="Alt+ArrowUp">${icon('arrow-up')} Select parent</button>
        <button type="button" id="selection-children" aria-keyshortcuts="Alt+ArrowDown">${icon('arrow-down')} Select children</button>
        <button type="button" id="selection-previous" aria-keyshortcuts="Alt+ArrowLeft">${icon('arrow-left')} Select previous sibling</button>
        <button type="button" id="selection-next" aria-keyshortcuts="Alt+ArrowRight">${icon('arrow-right')} Select next sibling</button>
        <button type="button" id="selection-peers">${icon('list-selection')} Select siblings</button>
    </div>
    ${canvasPropertyEditor('canvas-sizing', 'Sizing')}
    ${canvasPropertyEditor('canvas-flow-layout', 'Panel Flow')}
    ${canvasPropertyEditor('canvas-scroll-layout', 'Scroll Layout')}
    ${canvasPropertyEditor('canvas-arrangement', 'Smart Arrangement')}
    <div id="grid-track-actions" role="group" aria-label="Grid track selection" hidden>
        ${tool('grid-track-select', 'selection', 'Select Grid tracks', 'aria-pressed="false"')}
        <output id="grid-track-selection-count" aria-live="polite" hidden></output>
        ${tool('grid-track-edit-selection', 'edit', 'Set selected track lengths', 'hidden')}
        ${tool('grid-track-move-selection', 'move', 'Move selected Grid tracks', 'hidden')}
        ${tool('grid-track-clear-selection', 'close', 'Clear track selection (Escape)', 'hidden')}
    </div>
    <output id="drop-hint" class="drop-hint drop-feedback" aria-live="polite" aria-atomic="true" hidden></output>
    <form id="canvas-text-editor" aria-label="Edit control text" hidden>
        <label id="canvas-text-label" for="canvas-text-value"></label>
        <textarea id="canvas-text-value" rows="2" spellcheck="false"></textarea>
        <div class="canvas-text-actions">
            ${tool('canvas-text-cancel', 'close', 'Cancel text edit (Escape)', 'aria-keyshortcuts="Escape"')}
            <button type="submit" class="tool" id="canvas-text-apply" aria-label="Apply text edit" title="Apply text edit (Ctrl/Cmd+Enter)" aria-keyshortcuts="Control+Enter Meta+Enter">${icon('check')}</button>
        </div>
    </form>
    <form id="canvas-preview-input" aria-label="Send input to the focused preview control" hidden>
        <select id="canvas-input-kind" aria-label="Input kind">
            <option value="text">Text</option><option value="key">Key gesture</option>
        </select>
        <input id="canvas-input-value" aria-label="Preview text or key gesture" required maxlength="8192" placeholder="Click a control, then enter text">
        <button type="submit" class="primary" id="canvas-send-input">Send</button>
    </form>
</main>
<main id="counterpart" aria-label="${alternate} projection" hidden>
    <div class="counterpart-toolbar">
        <p id="counterpart-message"></p>
        <button id="reload-draft" class="secondary" hidden>Reload projection</button>
        <button id="apply-draft" class="primary" disabled>Apply to ${authored}</button>
    </div>
    <textarea id="projection" aria-label="${alternate} source" spellcheck="false" wrap="off" readonly></textarea>
</main>
</div>
<div id="viewport-menu" class="popover viewport-menu" popover>
    <form id="viewport">
        <label class="field" for="preset">Viewport</label>
        <select id="preset"></select>
        <div class="dimension-fields">
            <label>Width ${dimension('width', DEFAULT_VIEWPORT.width)}</label>
            ${tool('rotate', 'arrow-swap', 'Swap width and height')}
            <label>Height ${dimension('height', DEFAULT_VIEWPORT.height)}</label>
        </div>
        <label class="theme-field">Appearance <select id="theme"><option value="light">Light</option><option value="dark">Dark</option><option id="theme-high-contrast" value="high_contrast" hidden disabled>High contrast</option></select></label>
        <button type="submit" class="primary">Apply</button>
    </form>
</div>
<div id="zoom-menu" class="popover zoom-menu" popover>
    <button id="fit" type="button">Fit to view <kbd>0</kbd></button>
    <button id="fit-selection" type="button">Fit selection</button>
    <button id="actual" type="button">Actual size <kbd>1</kbd></button>
    <div class="zoom-presets" role="group" aria-label="Zoom presets">
        <button type="button" data-scale="0.5">50%</button>
        <button type="button" data-scale="2">200%</button>
        <button type="button" data-scale="4">400%</button>
    </div>
</div>
<div id="guides-menu" class="popover guides-menu" popover role="dialog" aria-labelledby="guides-title">
    <form id="guides-form">
        <div class="guide-menu-heading">
            <strong id="guides-title">Canvas Guides</strong>
            <span id="guides-scope"></span>
        </div>
        <div class="guide-visibility">
            <label><input id="guides-rulers-visible" type="checkbox" autofocus> Rulers</label>
            <label><input id="guides-visible" type="checkbox"> Guides</label>
        </div>
        <div class="guide-position-heading">
            <span id="guide-positions-label">Positions (px)</span>
            <div class="guide-menu-tools" role="group" aria-label="Guide actions">
                ${tool('add-horizontal-guide', 'split-vertical', 'Add horizontal guide')}
                ${tool('add-vertical-guide', 'split-horizontal', 'Add vertical guide')}
                ${tool('clear-guides', 'clear-all', 'Clear guides')}
            </div>
        </div>
        <div id="guide-positions" role="group" aria-labelledby="guide-positions-label"></div>
        <p id="guides-error" role="status" hidden></p>
        <div class="guide-menu-actions">
            <button type="button" id="guides-cancel" class="secondary">Cancel</button>
            <button type="submit" id="guides-apply" class="primary">Apply</button>
        </div>
    </form>
</div>
<div id="snapping-menu" class="popover snap-menu" popover role="dialog" aria-labelledby="snapping-title">
    <form id="snapping-form">
        <strong id="snapping-title">Snapping</strong>
        <div class="snap-targets" role="group" aria-label="Snap to">
            <label><input id="snap-to-grid" type="checkbox" autofocus> Grid</label>
            <label><input id="snap-to-guides" type="checkbox"> Guides</label>
            <label><input id="snap-to-objects" type="checkbox"> Objects</label>
        </div>
        <label class="snap-grid-visibility"><input id="show-snap-grid" type="checkbox"> Show grid</label>
        <div class="snap-fields">
            <label>Spacing (px)<input id="snap-grid-spacing" type="number" min="0.1" max="100000" step="any" required></label>
            <label>Tolerance (screen px)<input id="snap-tolerance" type="number" min="0" max="32" step="any" required></label>
        </div>
        <p id="snapping-error" role="status" hidden></p>
        <div class="guide-menu-actions">
            <button type="button" id="snapping-cancel" class="secondary">Cancel</button>
            <button type="submit" id="snapping-apply" class="primary">Apply</button>
        </div>
    </form>
</div>
<div id="actions-menu" class="popover zoom-menu" popover>
    <button type="button" class="compact-action" id="menu-toolbox">Show Toolbox</button>
    <button type="button" class="compact-action" id="menu-outline">Show Outline</button>
    <button type="button" class="compact-action" id="menu-properties">Show Properties</button>
    <button type="button" id="menu-events">Show Events</button>
    <button type="button" id="menu-resources">Show Resources</button>
    <button type="button" id="menu-styles">Show Styles &amp; Themes</button>
    <button type="button" id="menu-assets">Show Assets</button>
    <button type="button" id="menu-studio">Show Studio Tools</button>
    <button type="button" id="menu-timeline">Show Animation Timeline</button>
    <button type="button" id="menu-data">Show Design Data</button>
    <button type="button" id="menu-library">Show Library</button>
    <button type="button" id="menu-wrap-selection" hidden>Wrap Selection…</button>
    <button type="button" id="menu-unwrap-selection" hidden>Unwrap Container…</button>
    <button type="button" id="menu-convert-panel" hidden>Convert Panel Type…</button>
    <button type="button" id="menu-layout-comparison" hidden>Compare Layout…</button>
    <button type="button" id="menu-focus-order" aria-pressed="false" disabled>Focus Order Overlay</button>
    <button type="button" class="compact-action" id="menu-refresh">Refresh preview</button>
</div>
<dialog id="layout-review" aria-labelledby="layout-review-title" aria-describedby="layout-review-summary">
    <header>
        <h2 id="layout-review-title"></h2>
        ${tool('layout-review-cancel', 'close', 'Cancel layout review')}
    </header>
    <p id="layout-review-summary"></p>
    <div class="layout-review-comparison">
        <figure><figcaption>Before</figcaption><img id="layout-review-before" alt="Current design"></figure>
        <figure><figcaption>After</figcaption><img id="layout-review-after" alt="Proposed design"></figure>
    </div>
    <details id="layout-review-details" hidden>
        <summary id="layout-review-detail-title"></summary>
        <ul id="layout-review-details-list"></ul>
    </details>
    <details id="layout-review-geometry">
        <summary>Positions and sizes</summary>
        <ul id="layout-review-geometry-list"></ul>
    </details>
    <footer><button id="layout-review-apply" type="button" class="primary">${icon('check')} <span id="layout-review-apply-label"></span></button></footer>
</dialog>`, ['canvas-guides', 'canvas-snapping', 'canvas-spacing', 'canvas-grid-tracks', 'canvas-grid-cells', 'preview-keyboard', 'drop-feedback', 'canvas-sizing', 'canvas-flow-layout', 'canvas-scroll-layout', 'canvas-arrangement', 'layout-review']);
}

function canvasPropertyEditor(id: string, title: string): string {
    return `<div id="${id}-editor" class="popover canvas-property-editor" popover role="dialog" aria-labelledby="${id}-title">
        <div class="canvas-property-heading">
            <strong id="${id}-title">${title}</strong>
            <span id="${id}-owner" class="canvas-property-owner"></span>
        </div>
        <p id="${id}-message" class="canvas-property-message" role="status" hidden></p>
        <div id="${id}-fields" class="canvas-property-fields"></div>
    </div>`;
}

export function outlineHtml(webview: vscode.Webview, root: vscode.Uri): string {
    return page(webview, root, 'outline', 'FerroUI Outline', `
<main class="outline">
    <header class="outline-header" id="outline-header">
        <div class="toolbar outline-toolbar">
            <select id="outline-mode" aria-label="Hierarchy">
                <option value="source">Source</option><option value="combined">Combined</option>
                <option value="visual">Visual</option><option value="logical">Logical</option>
            </select>
            ${tool('outline-layout', 'layout', 'Arrange selection…', 'disabled')}
            ${tool('outline-authored-layers', 'layers', 'Authored Layers', 'aria-haspopup="dialog" hidden disabled')}
            ${tool('outline-move', 'move', 'Move selection to a destination…', 'disabled')}
        </div>
        <div class="outline-search">
            ${icon('search')}<input type="search" id="outline-search" aria-label="Filter controls by type or name" placeholder="Filter controls" disabled>
        </div>
    </header>
    <p class="dock-message" id="outline-message" role="status"></p>
    <ul id="outline-tree" role="tree" aria-label="Control hierarchy"></ul>
    <output id="outline-drop-feedback" class="drop-feedback" aria-live="polite" aria-atomic="true" hidden></output>
</main>`, ['drop-feedback']);
}

export function toolboxHtml(webview: vscode.Webview, root: vscode.Uri): string {
    return page(webview, root, 'toolbox', 'FerroUI Toolbox', `
<main class="toolbox">
    <div class="toolbox-search">
        ${icon('search')}<input type="search" id="asset-search" aria-label="Filter controls" placeholder="Filter controls">
        ${tool('asset-view', 'list-flat', 'Toggle list or tile view', 'aria-pressed="false"')}
        ${tool('toolbox-placement', 'insert', 'Choose control placement', 'disabled aria-pressed="false"')}
    </div>
    <p class="dock-message" id="toolbox-message" role="status">Open a FerroUI designer to insert controls.</p>
    <div id="asset-list" aria-label="Toolbox controls"></div>
</main>`);
}

export function propertiesHtml(webview: vscode.Webview, root: vscode.Uri): string {
    return page(webview, root, 'properties', 'FerroUI Properties', `
<main class="inspector">
    <p class="view-message" id="view-message" role="status">Select a control in a FerroUI designer.</p>
    <p class="property-recording" id="property-recording" role="status" hidden>
        ${icon('circle-filled')}<span id="property-recording-time"></span>
    </p>
    <section id="element-properties" aria-label="Selected control properties" hidden>
        <header class="element-heading">
            ${icon('symbol-field')}
            <div><strong id="control-type"></strong><code id="control-name"></code></div>
            ${tool('edit-item-templates', 'symbol-structure', 'Edit item templates', 'hidden')}
            ${tool('edit-control-template', 'layout', 'Edit control template', 'hidden')}
        </header>
        <dl id="property-metrics" class="property-metrics" aria-label="Measured artboard bounds" title="Measured bounds in artboard units" hidden>
            <div><dt>X</dt><dd data-metric="x"></dd></div><div><dt>Y</dt><dd data-metric="y"></dd></div>
            <div><dt>W</dt><dd data-metric="width"></dd></div><div><dt>H</dt><dd data-metric="height"></dd></div>
        </dl>
        <div id="filter-row" class="filter-row" hidden>
            ${icon('search')}<input type="search" id="filter" aria-label="Filter properties" placeholder="Filter properties">
        </div>
        <div id="properties"></div>
    </section>
</main>`);
}

export function detailsHtml(webview: vscode.Webview, root: vscode.Uri, view: DetailsView): string {
    const events = view === 'events';
    const title = events ? 'Events' : 'Resources';
    return page(webview, root, 'details', `FerroUI ${title}`, `
<main class="details" id="${view}-panel" data-view="${view}">
    <header class="details-header">
        <div class="details-selection">
            <strong id="details-title" hidden></strong>
            ${events ? tool('edit-command-binding', 'link', 'Edit command binding…', 'hidden') : ''}
        </div>
        <div class="details-filter">${icon('search')}<input type="search" id="details-search" aria-label="Filter ${view}" placeholder="Filter ${view}"></div>
        <label class="details-option"><input type="checkbox" id="details-filtered">${events ? 'Assigned handlers only' : 'Visible to selection'}</label>
    </header>
    <p class="dock-message" id="details-message" role="status"></p>
    <div id="details-list" aria-label="${title}"></div>
</main>`);
}

export function assetsHtml(webview: vscode.Webview, root: vscode.Uri): string {
    return page(webview, root, 'assets', 'FerroUI Assets', `
<main class="project-assets">
    <div class="asset-filter">
        ${icon('search')}<input type="search" id="project-asset-search" aria-label="Filter project assets" placeholder="Filter assets">
        <select id="project-asset-kind" aria-label="Asset type">
            <option value="">All types</option><option>Image</option><option>Font</option><option>Media</option><option>XAML</option>
        </select>
    </div>
    <p class="dock-message" id="project-asset-message" role="status"></p>
    <section id="project-asset-preview" class="asset-preview" aria-label="Selected project asset" hidden>
        <img id="asset-thumbnail" alt="" hidden>
        <strong id="asset-title"></strong><code id="asset-path"></code>
        <div class="asset-actions tool-group" role="group" aria-label="Asset actions">
            ${tool('asset-open', 'go-to-file', 'Open asset')}
            ${tool('asset-copy', 'copy', 'Copy asset path')}
            ${tool('asset-move', 'rename', 'Move or rename asset…', 'hidden')}
            ${tool('asset-use-source', 'replace', 'Use as image source', 'hidden')}
            ${tool('asset-place', 'insert', 'Choose image placement…', 'hidden')}
            <button id="asset-insert" class="primary" type="button" hidden>Insert image</button>
        </div>
    </section>
    <ul id="project-asset-list" aria-label="Project files"></ul>
    <button id="assets-more" type="button" hidden>Show more files</button>
</main>`);
}

export function runtimeHtml(webview: vscode.Webview, root: vscode.Uri): string {
    return page(webview, root, 'runtime', 'FerroUI Live App', `
<header class="toolbar" aria-label="Live App controls">
    <div class="runtime-targets">
        <select id="runtime-target" aria-label="Runtime connection"></select>
        <select id="runtime-window" aria-label="Application window"></select>
    </div>
    <div class="tool-group toolbar-divider" role="group" aria-label="Application actions">
        ${tool('runtime-start', 'debug-start', 'Run with Hot Reload')}
        ${tool('runtime-attach', 'plug', 'Connect to application')}
        ${tool('runtime-refresh', 'refresh', 'Reconnect and refresh')}
    </div>
</header>
<p id="runtime-status" class="dock-message" role="status">Connecting…</p>
<p id="runtime-problem" class="dock-message error" role="alert" hidden></p>
<main class="runtime-main" hidden>
    <section class="runtime-stage" aria-label="Running application">
        <div class="toolbar runtime-controls">
            <div class="segments" role="group" aria-label="Live preview mode">
                <button id="runtime-inspect" aria-pressed="true">${icon('inspect')}Inspect</button>
                <button id="runtime-interact" aria-pressed="false">${icon('run')}Interact</button>
            </div>
            <div id="runtime-keyboard" class="tool-group"></div>
        </div>
        <div class="runtime-canvas preview-surface"><canvas id="runtime-image" role="img" aria-label="Running FerroUI window"></canvas></div>
        <form id="runtime-input" aria-label="Send input to the selected control" hidden>
            <select id="runtime-input-kind" aria-label="Input kind"><option value="text">Text</option><option value="key">Key gesture</option></select>
            <input id="runtime-input-value" aria-label="Text or key gesture" required maxlength="8192">
            <button type="submit" class="tool" aria-label="Send input" title="Send input">${icon('send')}</button>
        </form>
    </section>
    <aside aria-label="Runtime inspection">
        <section class="runtime-inspect-section" aria-label="Application hierarchy">
            <div class="runtime-inspect-toolbar">
                <select id="runtime-hierarchy" aria-label="Hierarchy type"><option value="visual">Visual tree</option><option value="logical">Logical tree</option><option value="automation">Accessibility tree</option></select>
                <input id="runtime-filter" type="search" placeholder="Filter elements" aria-label="Filter elements" aria-controls="runtime-tree">
            </div>
            <ul id="runtime-tree" role="tree" aria-label="Application elements"></ul>
            <p id="runtime-tree-status" class="dock-message" role="status"></p>
        </section>
        <section class="runtime-inspect-section" aria-label="Selected element">
            <div class="runtime-inspect-toolbar">
                <select id="runtime-detail" aria-label="Inspection category"><option value="properties">Properties</option><option value="styles">Styles</option><option value="resources">Resources</option><option value="diagnostics">Diagnostics</option></select>
                ${tool('runtime-reveal', 'go-to-file', 'Reveal Source', 'hidden')}
                ${tool('runtime-layout-comparison', 'diff', 'Compare Layout with Design', 'hidden')}
                ${tool('runtime-templates', 'symbol-snippet', 'Live App Templates', 'aria-haspopup="listbox" hidden')}
            </div>
            <input id="runtime-property-filter" type="search" placeholder="Filter properties" aria-label="Filter runtime properties" hidden>
            <div id="runtime-details" aria-label="Runtime details"></div>
        </section>
    </aside>
</main>`, ['preview-keyboard']);
}

export function hostedHtml(webview: vscode.Webview, root: vscode.Uri): string {
    return page(webview, root, 'hosted', 'FerroUI App Preview', `
<header class="toolbar hosted-toolbar" aria-label="Application preview controls">
    <label id="hosted-fixture-label" class="metric" hidden>${icon('database')}<select id="hosted-fixture" aria-label="Preview fixture"></select></label>
    ${tool('hosted-clip-actions', 'ellipsis', 'Animation clip actions', 'hidden')}
    ${tool('hosted-state-actions', 'symbol-enum', 'Visual state actions', 'hidden')}
    ${tool('hosted-property-transitions', 'watch', 'App Preview Property Transitions', 'aria-haspopup="listbox" hidden')}
    ${tool('hosted-styles-button', 'symbol-property', 'App Preview Styles & Themes', 'popovertarget="hosted-styles" aria-controls="hosted-styles" aria-haspopup="dialog" aria-expanded="false" hidden')}
    ${tool('hosted-templates-button', 'symbol-snippet', 'App Preview Templates', 'aria-haspopup="listbox" hidden disabled')}
    ${tool('hosted-palette-button', 'symbol-color', 'App Preview palette', 'popovertarget="hosted-palette" aria-controls="hosted-palette" aria-haspopup="dialog" aria-expanded="false" hidden')}
    <div id="hosted-keyboard" class="tool-group"></div>
    ${tool('hosted-refresh', 'refresh', 'Refresh Source')}
    ${tool('hosted-animation-issues', 'warning', 'Open unsupported Rust animations in source', 'hidden')}
</header>
<section id="hosted-styles" class="popover" popover role="dialog" aria-label="App Preview Styles & Themes">
    <div class="hosted-style-controls">
        <select id="hosted-styles-file" aria-label="Style source file"></select>
        <select id="hosted-styles-definition" aria-label="Style or control theme"></select>
        ${tool('hosted-style-issues', 'warning', 'Reveal Rust styles and values without a preview mapping', 'hidden')}
        ${tool('hosted-styles-add', 'add', 'New style or control theme')}
    </div>
    <p id="hosted-styles-status" class="dock-message" role="status" hidden></p>
    <fieldset id="hosted-styles-fields" class="styles-fields" aria-label="Style and theme properties" disabled></fieldset>
</section>
<section id="hosted-palette" class="popover" popover role="dialog" aria-label="App Preview palette">
    <div class="hosted-palette-controls">
        <select id="hosted-palette-file" aria-label="Palette source file"></select>
        <select id="hosted-palette-scope" aria-label="Palette scope"></select>
        ${tool('hosted-palette-compare', 'split-horizontal', 'Compare theme colors', 'aria-pressed="false"')}
        ${tool('hosted-palette-add', 'add', 'Add palette color')}
    </div>
    <div class="hosted-palette-controls">
        <select id="hosted-palette-layer" aria-label="Palette layer"></select>
        <input id="hosted-palette-search" type="search" placeholder="Filter colors" aria-label="Filter palette colors">
    </div>
    <p id="hosted-palette-status" class="dock-message" role="status" hidden></p>
    <fieldset id="hosted-palette-colors" class="hosted-palette-colors" aria-label="Palette colors" disabled></fieldset>
</section>
<section id="hosted-animations" aria-label="Application animations" hidden>
    <div class="toolbar hosted-animation-toolbar">
        ${clipCompareButton()}
        <div class="hosted-animation-selection hosted-single-animation">
            <select id="hosted-animation-program" aria-label="Application animation"></select>
            <div class="tool-group" role="group" aria-label="Animation actions">
                ${tool('hosted-animation-targets', 'target', 'Choose preview targets')}
                ${tool('hosted-animation-source', 'go-to-file', 'Reveal animation in source')}
                ${tool('hosted-animation-keyframe', 'edit', 'Edit application keyframe', 'hidden')}
                ${tool('hosted-key-lanes-toggle', 'list-selection', 'Keyframe lanes',
                    'aria-pressed="false" aria-controls="hosted-key-lanes" aria-expanded="false" hidden')}
                ${animationGraphMenu('hosted', 'Hide curves')}
                <span class="toolbar-divider" aria-hidden="true"></span>
                ${previewRangeButton('hosted')}
                ${tool('hosted-animation-play', 'play', 'Play application animation')}
                ${tool('hosted-animation-stop', 'debug-stop', 'Stop application animation')}
            </div>
        </div>
        ${clipToolbarHtml('Open selected animation', previewRangeButton('clip'))}
    </div>
    ${clipBoardHtml(previewRangeBand('clip'), markerStrip('clip'))}
    ${previewRangeHtml('hosted', markerControls('hosted'))}
    ${previewRangeHtml('clip', markerControls('clip'))}
    <div id="hosted-animation-clock" class="hosted-animation-clock hosted-single-animation">
        <div class="hosted-playhead">
            <div class="hosted-playhead-clock">
                <input id="hosted-animation-seek" type="range" min="0" step="any" aria-label="Application animation playhead" aria-keyshortcuts="I O">
                ${previewRangeBand('hosted')}
            </div>
            ${markerStrip('hosted')}
        </div>
        <output id="hosted-animation-time" for="hosted-animation-seek"></output>
    </div>
    <section id="hosted-key-lanes" class="hosted-single-animation" aria-label="App Preview keyframe lanes" hidden>
        <div class="toolbar hosted-key-lanes-toolbar">
            <label class="metric" for="hosted-key-time">Authored time
                <input type="number" min="0" step="any" id="hosted-key-time" value="0" aria-label="Authored time in seconds"> s
            </label>
            <output id="hosted-key-selection" aria-live="polite"></output>
            ${tool('hosted-key-actions', 'ellipsis', 'Keyframe actions')}
        </div>
        <div class="hosted-key-grid" id="hosted-key-grid">
            <div class="timeline-axis hosted-key-row">
                <span></span><div id="hosted-key-axis" class="hosted-key-ruler" aria-hidden="true"></div>
            </div>
            <ol id="hosted-key-tracks" aria-label="Authored tracks"></ol>
        </div>
        <p id="hosted-key-error" class="dock-message" role="status" hidden></p>
    </section>
    <section id="hosted-curves" class="hosted-single-animation" aria-label="Authored animation curves" hidden>
        <div class="toolbar hosted-curve-toolbar">
            <select id="hosted-curve-track" aria-label="Animation track"></select>
            <span id="hosted-curve-scale" title="Visible value range"></span>
            <div class="tool-group" role="group" aria-label="Curve zoom">
                ${tool('hosted-curve-fit-key', 'selection', 'Fit selected keyframe', 'disabled')}
                ${tool('hosted-curve-out', 'zoom-out', 'Zoom out on curve')}
                ${tool('hosted-curve-fit', 'screen-normal', 'Fit complete curve')}
                ${tool('hosted-curve-in', 'zoom-in', 'Zoom in on curve')}
            </div>
        </div>
        <div class="hosted-curve-axis" id="hosted-curve-axis" aria-label="Authored time"></div>
        <div id="hosted-curve-lane" class="timeline-lane" aria-label="Value curve"></div>
    </section>
</section>
${keyframeEditorHtml(false)}
<p id="hosted-status" class="dock-message" role="status">Starting application preview…</p>
<main id="hosted-canvas" class="hosted-canvas preview-surface" aria-label="Application artboard"><canvas id="hosted-image" role="img" aria-label="App-hosted FerroUI design" hidden></canvas></main>
<form id="hosted-input" class="toolbar" aria-label="Preview input" hidden>
    <input id="hosted-text" aria-label="Text for the focused preview control" required maxlength="8192">
    <button type="submit" class="tool" title="Send Text" aria-label="Send Text">${icon('send')}</button>
</form>`, ['timeline-curve', 'keyframe-editor', 'timeline-clips', 'timeline-range', 'hosted-key-lanes', 'styles', 'preview-keyboard']);
}

export function stagesHtml(webview: vscode.Webview, root: vscode.Uri): string {
    return page(webview, root, 'stages', 'FerroUI Stages', `
<header class="toolbar stage-toolbar" aria-label="Stages controls">
    <nav id="stages-tabs" class="segments" aria-label="Stage workbench">
        <button id="stages-show" aria-controls="stage-cards" aria-pressed="true">${icon('layout')}Stages</button>
        <button id="stages-edit-prototype" aria-controls="prototype-graph" aria-pressed="false">${icon('git-branch')}Prototype</button>
    </nav>
    <div id="stages-commands" class="tool-group" role="group" aria-label="Stage set commands">
        ${tool('stages-add', 'add', 'Add Stage')}
        ${tool('stages-load', 'folder-opened', 'Open Stage Set')}
        ${tool('stages-save', 'save', 'Save Stage Set', 'disabled')}
        <span class="toolbar-divider" aria-hidden="true"></span>
        ${tool('stages-prototype', 'play', 'Play Prototype', 'disabled')}
    </div>
    <nav id="prototype-actions" class="prototype-controls" aria-label="Prototype playback" hidden></nav>
</header>
<main class="stage-workspace preview-surface">
    <p id="stages-status" class="dock-message stage-board-message" role="status">Rendering stages…</p>
    <section id="stage-cards" aria-label="Native preview stages"></section>
    <section id="prototype-graph" aria-label="Prototype graph" hidden>
        <header class="prototype-heading">
            <ul id="prototype-flows" class="prototype-flows" aria-label="Prototype flows"></ul>
            <div class="tool-group" role="group" aria-label="Prototype authoring">
                ${tool('prototype-add-flow', 'add', 'Add flow')}
                ${tool('prototype-add-link', 'link', 'Add interaction')}
            </div>
        </header>
        <div id="prototype-stages" class="prototype-stages" aria-label="Stage connections"></div>
    </section>
</main>
<div id="stage-menu" class="popover command-menu" popover aria-label="Stage actions">
    <button type="button" data-stage-action="environment" autofocus>${icon('paintcan')}Environment…</button>
    <button type="button" data-stage-action="layout">${icon('layout')}Sizing…</button>
    <button type="button" data-stage-action="designData">${icon('database')}Design data…</button>
    <button type="button" data-stage-action="state">${icon('symbol-enum')}Visual states…</button>
    <button type="button" data-stage-action="breakpoints" hidden>${icon('symbol-ruler')}Responsive breakpoints…</button>
    <button type="button" data-stage-action="compare" hidden>${icon('split-horizontal')}Compare variants…</button>
    <button type="button" data-stage-action="compareSource" hidden>${icon('diff')}Compare source with Git…</button>
    <button type="button" data-stage-action="duplicate" hidden>${icon('copy')}Duplicate stage</button>
    <button type="button" data-stage-action="moveEarlier" hidden>${icon('arrow-up')}Move earlier</button>
    <button type="button" data-stage-action="moveLater" hidden>${icon('arrow-down')}Move later</button>
    <hr>
    <button type="button" data-stage-action="refresh">${icon('refresh')}Refresh stage</button>
    <button type="button" data-stage-action="export">${icon('file-media')}Save PNG…</button>
    <button type="button" data-stage-action="name">${icon('edit')}Rename…</button>
    <hr>
    <button type="button" data-stage-action="remove" class="danger">${icon('trash')}Remove stage</button>
</div>`, ['preview-keyboard']);
}

function keyframeEditorHtml(seek = true): string {
    return `<section id="timeline-keyframe-editor" class="timeline-keyframe-editor" aria-label="Keyframe editor" hidden>
    <header>
        <strong id="keyframe-name"></strong>
        <div class="tool-group" role="group" aria-label="Selected keyframe">
            ${tool('keyframe-text-mode', 'code', 'Edit keyframe value as text', 'aria-pressed="false" hidden')}
            ${tool('keyframe-seek', 'debug-step-over', 'Seek to selected keyframe', seek ? '' : 'hidden')}
            ${tool('keyframe-close', 'close', 'Close keyframe editor')}
        </div>
    </header>
    <form id="timeline-keyframe-form" novalidate>
        <fieldset id="keyframe-fields" aria-label="Keyframe values">
            <div class="keyframe-fields">
                <label>Time (s) <input id="keyframe-time" type="number" min="0" step="any" required></label>
                <label id="keyframe-value-field">Value <input id="keyframe-value" autocomplete="off" spellcheck="false" required></label>
                <label id="keyframe-component-group-field" hidden>Value group <select id="keyframe-component-group"></select></label>
                <div id="keyframe-component-fields" class="keyframe-component-fields" role="group" aria-label="Value components" hidden></div>
                <div class="keyframe-easing">
                    <label for="keyframe-easing">Incoming easing</label>
                    <div class="keyframe-easing-controls">
                        <input id="keyframe-easing" autocomplete="off" spellcheck="false" required>
                        <select id="keyframe-easing-preset" aria-label="Incoming easing preset" title="Incoming easing preset"></select>
                    </div>
                </div>
            </div>
            <div class="keyframe-curve-row">
                <div class="keyframe-easing-graph">
                    <canvas id="keyframe-curve" width="224" height="72" role="img" aria-label="Incoming easing curve"></canvas>
                    <button id="keyframe-handle-in" class="keyframe-handle" type="button" aria-label="First easing control point" hidden></button>
                    <button id="keyframe-handle-out" class="keyframe-handle" type="button" aria-label="Second easing control point" hidden></button>
                </div>
                <button id="keyframe-apply" class="tool primary" type="submit" aria-label="Apply keyframe" title="Apply keyframe" disabled>${icon('check')}</button>
            </div>
        </fieldset>
        <p id="keyframe-feedback" role="status" hidden></p>
    </form>
</section>`;
}

export function timelineHtml(webview: vscode.Webview, root: vscode.Uri): string {
    return page(webview, root, 'timeline', 'FerroUI Timeline', `
<main class="timeline" aria-label="Animation timeline">
    <p id="timeline-status" role="status" hidden></p>
    <section id="timeline-transition" aria-label="State transition preview" hidden>
        <div class="timeline-transition-toolbar">
            ${tool('transition-close', 'arrow-left', 'Stop transition and return to animations')}
            <strong id="transition-route"></strong>
            ${tool('transition-play', 'play', 'Play state transition')}
            ${tool('transition-source', 'code', 'Reveal transition in Rust source', 'hidden')}
            <output id="transition-time" for="transition-seek" aria-live="off"></output>
        </div>
        <input id="transition-seek" type="range" min="0" value="0" step="any" aria-label="State transition playhead">
    </section>
    <div id="timeline-toolbar" class="timeline-toolbar" role="group" aria-label="Animation controls" hidden>
        ${clipCompareButton()}
        <div class="timeline-program-bar">
            <select id="timeline-programs" aria-label="Animation program"></select>
            <div id="timeline-transport" class="tool-group" role="group" aria-label="Playback" hidden>
                ${tool('timeline-previous-key', 'chevron-left', 'Previous keyframe ([)', 'hidden')}
                ${tool('timeline-play', 'play', 'Play animation')}
                ${tool('timeline-stop', 'debug-stop', 'Stop animation')}
                ${tool('timeline-next-key', 'chevron-right', 'Next keyframe (])', 'hidden')}
            </div>
            <form id="timeline-time-editor" class="timeline-time-editor" novalidate hidden>
                <input id="timeline-time-input" type="number" min="0" step="any" inputmode="decimal"
                    aria-label="Playhead time in seconds" title="Enter a playhead time in seconds, then press Enter">
                <span id="timeline-duration"></span>
            </form>
            <output id="timeline-time" for="timeline-seek" aria-live="off" hidden></output>
        </div>
        <div class="tool-group timeline-tools" role="group" aria-label="Keyframe controls">
            ${tool('timeline-record-mode', 'circle-filled', 'Record property changes', 'aria-pressed="false" hidden disabled')}
            ${tool('timeline-record', 'add', 'Add keyframe at playhead', 'hidden disabled')}
            ${tool('timeline-key-actions', 'list-selection', 'Keyframe Actions', 'hidden disabled')}
        </div>
        <div class="tool-group timeline-tools timeline-view-tools" role="group" aria-label="Timeline view">
            ${animationGraphMenu('timeline', 'Keyframes')}
            ${previewRangeButton('timeline')}
            ${tool('timeline-filter', 'filter', 'Filter tracks', 'popovertarget="timeline-track-filter" aria-controls="timeline-track-filter" aria-expanded="false" hidden')}
            ${tool('timeline-options', 'settings-gear', 'Timeline view options', 'popovertarget="timeline-view-options" aria-controls="timeline-view-options" aria-expanded="false" hidden')}
            ${tool('timeline-source-issues', 'warning', 'Open unsupported Rust animations in source', 'hidden')}
            ${tool('timeline-actions', 'ellipsis', 'More Animation Actions', 'disabled')}
        </div>
        ${clipToolbarHtml('Open selected animation', previewRangeButton('clip') + tool('clip-marker-options', 'bookmark', 'Preview markers',
            'popovertarget="clip-preview-markers" aria-controls="clip-preview-markers" aria-expanded="false" hidden'))}
    </div>
    ${clipBoardHtml(previewRangeBand('clip'), markerStrip('clip'))}
    ${previewRangeHtml('timeline', markerControls('timeline'))}
    ${previewRangeHtml('clip')}
    <div id="clip-preview-markers" class="popover timeline-popover preview-range-popover" popover role="group" aria-label="Preview markers">
        ${markerControls('clip')}
    </div>
    <div id="timeline-track-filter" class="popover timeline-popover" popover role="group" aria-label="Filter tracks">
        <input id="timeline-track-search" type="search" aria-label="Filter tracks by property or target" placeholder="Filter tracks" autofocus>
        <label class="timeline-check"><input id="timeline-selected-targets" type="checkbox"> Selected controls only</label>
    </div>
    <div id="timeline-view-options" class="popover timeline-popover" popover role="group" aria-label="Timeline view options">
        <div id="timeline-zoom" class="timeline-option-row" hidden>
            <span>Zoom</span>
            <div class="tool-group" role="group" aria-label="Timeline zoom">
                ${tool('timeline-zoom-out', 'zoom-out', 'Zoom out on timeline (−)')}
                ${tool('timeline-fit', 'screen-normal', 'Fit timeline (0)')}
                ${tool('timeline-zoom-in', 'zoom-in', 'Zoom in on timeline (+)')}
                ${tool('timeline-fit-keys', 'selection', 'Fit selected keyframes', 'hidden disabled')}
            </div>
        </div>
        <label id="timeline-snap-field" class="timeline-option-row" hidden>Keyframe snapping
            <select id="timeline-snap" aria-label="Keyframe snapping">
                <option value="0">Free</option>
                <option value="24">24 fps</option>
                <option value="30">30 fps</option>
                <option value="60">60 fps</option>
            </select>
        </label>
        <div class="timeline-option-actions">
            ${timelineOption('timeline-play-all', 'run-all', 'Play all animations', 'aria-pressed="false"')}
            ${timelineOption('timeline-preview-targets', 'target', 'Choose preview targets')}
            ${timelineOption('timeline-source', 'go-to-file', 'Reveal animation in source')}
        </div>
    </div>
    <section id="timeline-native-source" class="timeline-native-preview" hidden>
        <p id="timeline-preview-note" class="dock-message"></p>
        <input id="timeline-native-seek" type="range" min="0" max="1" value="0" step="any" aria-label="Native animation elapsed time" hidden>
    </section>
    <section id="timeline-program" aria-label="Selected animation" hidden>
        <div id="timeline-grid" class="timeline-grid">
            <div class="timeline-axis">
                <div class="timeline-ruler-row">
                    <div class="timeline-scrub">
                        <input id="timeline-seek" type="range" min="0" value="0" step="any" aria-label="Animation playhead"
                            aria-keyshortcuts="[ ] , . Home End + - 0 PageUp PageDown I O"
                            title="Arrow keys adjust the playhead. [ and ] jump to keys. , and . step frames. I and O set the preview range. + and − zoom.">
                    </div>
                    <div id="timeline-ruler" class="timeline-ruler" aria-hidden="true"></div>
                    ${previewRangeBand('timeline')}
                </div>
                ${markerStrip('timeline')}
            </div>
            <ol id="timeline-tracks" aria-label="Animation targets and properties"></ol>
            <p id="timeline-filter-status" role="status" hidden>No matching tracks.</p>
            <div id="timeline-pan-row" class="timeline-pan" hidden>
                <input id="timeline-pan" type="range" min="0" value="0" step="any" aria-label="Pan visible timeline">
            </div>
        </div>
        ${keyframeEditorHtml()}
    </section>
</main>`, ['timeline-curve', 'keyframe-editor', 'timeline-range', 'timeline-clips']);
}

function clipCompareButton(): string {
    return tool('timeline-compare', 'list-tree', 'Compare animation clips', 'aria-pressed="false" aria-controls="timeline-clips" hidden');
}

function clipToolbarHtml(openLabel = 'Open selected clip keyframes', range = ''): string {
    return `
<div id="timeline-clip-tools" class="tool-group clip-tools" aria-label="Clip controls" role="group" hidden>
    ${tool('clip-play', 'run-all', 'Play all clips')}
    ${tool('clip-stop', 'debug-stop', 'Stop clips')}
    ${range}
    <form id="clip-clock" class="clip-clock">
        <input id="clip-time" type="number" min="0" step="any" inputmode="decimal" aria-label="Elapsed playhead time in seconds">
        <span id="clip-duration"></span>
    </form>
    ${tool('clip-place', 'move', 'Place selected clips', 'popovertarget="clip-placement" aria-controls="clip-placement" aria-expanded="false" disabled')}
    ${tool('clip-keys', 'go-to-file', openLabel, 'disabled')}
    <div class="tool-group clip-zoom" role="group" aria-label="Clip timeline zoom">
        ${tool('clip-zoom-out', 'zoom-out', 'Zoom out on clips (−)')}
        ${tool('clip-fit', 'screen-normal', 'Fit clips (0)')}
        ${tool('clip-zoom-in', 'zoom-in', 'Zoom in on clips (+)')}
    </div>
</div>`;
}

function clipBoardHtml(rangeBand = '', markers = ''): string {
    return `
<section id="timeline-clips" class="clip-grid" aria-label="Animation clips on a shared ruler" hidden>
    <div class="clip-axis">
        <div class="clip-ruler" id="clip-ruler">
            <input id="clip-seek" type="range" min="0" max="1" step="any" aria-label="Clip comparison playhead" ${rangeBand ? 'aria-keyshortcuts="I O"' : ''}>
            <div id="clip-marks" class="clip-marks" aria-hidden="true"></div>
            ${rangeBand}
        </div>
        ${markers}
    </div>
    <ol id="clip-rows" aria-label="Animation clips"></ol>
    <div id="clip-pan-row" class="clip-pan" hidden>
        <input id="clip-pan" type="range" min="0" step="any" aria-label="Pan clip timeline">
    </div>
</section>
<div id="clip-placement" class="popover" popover>
    <form id="clip-placement-form" aria-label="Place animation clips">
        <label>Start (s) <input id="clip-start" type="number" min="0" step="any" inputmode="decimal" required autofocus></label>
        <label id="clip-gap-field" hidden>Gap (s) <input id="clip-gap" type="number" step="any" inputmode="decimal" value="0" required
            title="Use a negative gap for an overlap"></label>
        <button id="clip-apply" class="tool" type="submit" aria-label="Apply clip placement" title="Apply clip placement">${icon('check')}</button>
    </form>
</div>`;
}

function previewRangeButton(prefix: string): string {
    return tool(`${prefix}-range-options`, 'symbol-ruler', 'Preview range',
        `data-preview-range popovertarget="${prefix}-preview-range" aria-controls="${prefix}-preview-range" aria-expanded="false" hidden`);
}

function previewRangeHtml(prefix: string, extra = ''): string {
    return `
<div id="${prefix}-preview-range" class="popover timeline-popover preview-range-popover" popover role="group" aria-label="Preview range">
    <label class="timeline-check"><input id="${prefix}-range-enabled" type="checkbox" autofocus> Limit playback to preview range</label>
    <fieldset id="${prefix}-range-fields" class="preview-range-fields" aria-label="Preview range in seconds" hidden>
        <div class="timeline-range-fields">
            <label>In (s) <input id="${prefix}-range-in" type="number" min="0" step="any" inputmode="decimal"></label>
            <label>Out (s) <input id="${prefix}-range-out" type="number" min="0" step="any" inputmode="decimal"></label>
        </div>
        <label class="timeline-check"><input id="${prefix}-range-loop" type="checkbox" checked> Loop range</label>
    </fieldset>
    <p id="${prefix}-range-feedback" class="preview-range-feedback" role="status" hidden></p>
    ${extra}
</div>`;
}

function previewRangeBand(prefix: string): string {
    return `<div class="timeline-range-track" aria-hidden="true"><span id="${prefix}-range-band" class="timeline-range-band" hidden></span></div>`;
}

function markerControls(prefix: string): string {
    return `<form id="${prefix}-marker-form" class="timeline-marker-form" aria-label="Preview markers">
        <input id="${prefix}-marker-name" class="timeline-marker-name" type="text" aria-label="Marker name" placeholder="Marker name" maxlength="48" required>
        <button type="submit" id="${prefix}-marker-add" class="tool" aria-label="Add or update marker at playhead" title="Add or update marker at playhead">${icon('add')}</button>
    </form>
    <ul id="${prefix}-marker-list" class="timeline-marker-list" aria-label="Named markers" hidden></ul>`;
}

function markerStrip(prefix: string): string {
    return `<div id="${prefix}-marker-strip" class="timeline-marker-strip" role="group" aria-label="Markers on the ruler" hidden></div>`;
}

function timelineOption(id: string, glyph: string, label: string, attributes = ''): string {
    return `<button id="${id}" type="button" ${attributes} hidden>${icon(glyph)}${label}</button>`;
}

export function designDataHtml(webview: vscode.Webview, root: vscode.Uri): string {
    return page(webview, root, 'designData', 'FerroUI Design Data', `
<main class="data-view" aria-label="Design data">
    <p id="data-status" role="status">Reading design data…</p>
    <p id="data-error" role="alert" hidden></p>
    <section id="data-editor" class="data-editor" hidden>
        <div class="data-preview-field">
            ${icon('database')}<select id="data-preview" aria-label="Preview data"></select>
        </div>
        <div class="data-toolbar">
            <label for="data-source">Fixtures JSON</label>
            <div class="tool-group" role="group" aria-label="Draft actions">
                ${tool('data-examples', 'sparkle', 'Create example fixtures')}
                ${tool('data-discard', 'discard', 'Discard draft')}
                <button type="button" id="data-apply" class="primary" aria-label="Apply fixtures">Apply</button>
            </div>
        </div>
        <textarea id="data-source" spellcheck="false" autocapitalize="off" autocorrect="off"
            aria-describedby="data-fixture-hint"></textarea>
        <p id="data-fixture-hint">Bind to fields under <code>data</code>. Clear the JSON to remove the fixtures.</p>
    </section>
</main>`);
}

export function stylesHtml(webview: vscode.Webview, root: vscode.Uri): string {
    return page(webview, root, 'styles', 'FerroUI Styles & Themes', `
<header class="style-header">
    <nav class="segments" aria-label="Style and theme views">
        <button id="styles-tab" type="button" aria-controls="styles-sheet" aria-pressed="true">Styles</button>
        <button id="palette-tab" type="button" aria-controls="palette-sheet" aria-pressed="false">Palette</button>
    </nav>
    ${tool('style-back', 'arrow-left', 'Return to consuming view', 'hidden')}
    <div id="styles-toolbar" class="style-tools" aria-label="Style actions">
        ${tool('style-includes', 'go-to-file', 'Open included style or control theme', 'hidden')}
        ${tool('style-new', 'add', 'New Style or Control Theme', 'popovertarget="style-new-menu"')}
        <div id="style-new-menu" class="popover command-menu" popover role="group" aria-label="New definition">
            <button id="style-create" type="button">${icon('paintcan')}Style…</button>
            <button id="theme-create" type="button">${icon('color-mode')}Control Theme…</button>
        </div>
    </div>
    <div id="palette-toolbar" class="style-tools" aria-label="Palette actions" hidden>
        ${tool('palette-includes', 'go-to-file', 'Open included palette', 'hidden')}
        ${tool('palette-light', 'lightbulb', 'Preview Light theme', 'aria-pressed="false"')}
        ${tool('palette-dark', 'circle-large-filled', 'Preview Dark theme', 'aria-pressed="false"')}
        ${tool('palette-high-contrast', 'color-mode', 'Preview High contrast theme', 'aria-pressed="false" hidden')}
        ${tool('palette-compare', 'split-horizontal', 'Compare theme colors', 'aria-pressed="false"')}
        ${tool('palette-add', 'add', 'Add palette color')}
    </div>
</header>
<p id="styles-status" class="style-status" role="status" hidden></p>
<p id="styles-error" class="style-error" role="alert" hidden></p>
<fieldset id="styles-fields" class="styles-fields" aria-label="Style and palette editing" hidden>
    <section id="styles-sheet" aria-label="Styles and control themes">
        <select id="styles-definitions" aria-label="Style or control theme"></select>
        <div id="style-details"></div>
    </section>
    <section id="palette-sheet" aria-label="Scoped palette" hidden>
        <div class="palette-filters">
            <select id="palette-scope" aria-label="Palette scope"></select>
            <select id="palette-layer" aria-label="Palette layer"></select>
        </div>
        <input id="palette-search" class="filter" type="search" placeholder="Filter colors" aria-label="Filter palette colors" />
        <div id="palette-details"></div>
    </section>
</fieldset>`);
}

export function scenarioReviewHtml(webview: vscode.Webview, root: vscode.Uri): string {
    return page(webview, root, 'scenarioReview', 'FerroUI Baseline Review', `
<header class="toolbar" aria-label="Baseline review toolbar">
    <div class="tool-group" role="group" aria-label="Scenario">
        ${tool('open-scenario', 'go-to-file', 'Open scenario')}
        ${tool('rerun-scenario', 'refresh', 'Run review again')}
    </div>
    <select id="capture" aria-label="Screenshot assertion" hidden></select>
    <div id="comparison-tools" class="tool-group toolbar-divider" role="group" aria-label="Comparison mode" hidden>
        ${tool('split', 'split-horizontal', 'Side by side', 'aria-pressed="true"')}
        ${tool('overlay', 'layers', 'Overlay', 'aria-pressed="false"')}
        ${tool('difference', 'diff-single', 'Highlight differences', 'aria-pressed="false"')}
    </div>
    <div id="review-zoom" class="tool-group toolbar-divider" role="group" aria-label="Image zoom" hidden>
        ${tool('zoom-out', 'zoom-out', 'Zoom out')}
        <button id="fit" type="button" class="metric" title="Fit images" aria-label="Fit images">Fit</button>
        ${tool('zoom-in', 'zoom-in', 'Zoom in')}
    </div>
    <button id="approve" class="primary" type="button" aria-label="Approve current image as baseline" hidden>${icon('check')} Approve</button>
</header>
<div id="review-summary" class="review-summary" hidden>
    <span id="reference"></span><span id="pixels"></span><span id="workspace-status"></span>
</div>
<main id="image-review" class="review-canvases" data-mode="split" hidden>
    <figure id="expected" class="review-frame"><figcaption>Expected</figcaption><div class="review-scroll preview-surface" tabindex="0" aria-label="Expected image viewport"></div></figure>
    <figure id="actual" class="review-frame"><figcaption>Actual</figcaption><div class="review-scroll preview-surface" tabindex="0" aria-label="Actual image viewport"></div></figure>
    <figure id="overlay-frame" class="review-frame" hidden>
        <figcaption>Overlay <input id="wipe" type="range" min="0" max="100" value="50" aria-label="Percentage of actual image" /></figcaption>
        <div class="review-scroll preview-surface" tabindex="0" aria-label="Overlay image viewport"></div>
    </figure>
    <figure id="diff-frame" class="review-frame" hidden><figcaption>Difference</figcaption><div class="review-scroll preview-surface" tabindex="0" aria-label="Difference image viewport"></div></figure>
</main>
<p id="review-message" class="dock-message" role="status">Loading review…</p>`, [], true);
}

export function tokenReviewHtml(webview: vscode.Webview, root: vscode.Uri): string {
    return page(webview, root, 'tokenReview', 'FerroUI Design Tokens', `
<header class="toolbar token-toolbar" aria-label="Design tokens toolbar">
    <span id="token-source"></span>
    <div class="tool-group" role="group" aria-label="Review actions">
        ${tool('token-candidate', 'code', 'Open generated source', 'disabled')}
        ${tool('token-refresh', 'refresh', 'Refresh from source')}
        ${tool('token-scale', 'symbol-ruler', 'Set logical pixels per rem', 'hidden disabled')}
        ${tool('token-save', 'save', 'Create the reviewed file', 'disabled')}
    </div>
</header>
<p id="token-status" class="dock-message" role="status">Reading design tokens…</p>
<p id="token-problem" class="dock-message error" role="alert" hidden></p>
<main id="token-report" aria-label="Design token mappings" aria-busy="true">
    <ul id="token-mappings" aria-label="Mapped tokens"></ul>
    <section id="token-issues" hidden><h2>Skipped entries</h2><ul id="token-issue-list"></ul></section>
</main>`);
}

export function handoffHtml(webview: vscode.Webview, root: vscode.Uri): string {
    return page(webview, root, 'designHandoff', 'FerroUI Design Handoff', `
<header class="toolbar handoff-toolbar" aria-label="Design handoff toolbar">
    <span id="handoff-manifest"></span>
    <div class="tool-group" role="group" aria-label="Handoff actions">
        ${tool('handoff-source', 'json', 'Edit handoff JSON')}
        ${tool('handoff-refresh', 'refresh', 'Refresh handoff review')}
    </div>
</header>
<main class="handoff-body" aria-label="Design handoff mappings" aria-busy="true">
    <div class="handoff-summary">
        <input id="handoff-filter" type="search" aria-label="Filter mappings" placeholder="Filter mappings">
        <span id="handoff-count" aria-live="polite"></span>
    </div>
    <p id="handoff-status" class="dock-message" role="status">Resolving design handoff…</p>
    <ul id="handoff-rows" aria-label="Mapped design elements and assets"></ul>
</main>`);
}

function page(webview: vscode.Webview, root: vscode.Uri, entry: string, title: string, body: string,
    extraStyles: readonly string[] = [], allowImageFiles = false): string {
    const resource = (...parts: string[]) => webview.asWebviewUri(vscode.Uri.joinPath(root, ...parts));
    const nonce = randomBytes(16).toString('base64');
    return `<!doctype html>
<html lang="en">
<head>
    <meta charset="UTF-8">
    <meta name="viewport" content="width=device-width, initial-scale=1">
    <meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data:${allowImageFiles ? ` ${webview.cspSource}` : ''}; font-src ${webview.cspSource}; style-src ${webview.cspSource}; script-src 'nonce-${nonce}';">
    <link rel="stylesheet" href="${resource('dist', 'icons', 'codicon.css')}">
    <link rel="stylesheet" href="${resource('media', 'workbench.css')}">
    ${extraStyles.map(style => `<link rel="stylesheet" href="${resource('media', `${style}.css`)}">`).join('')}
    <link rel="stylesheet" href="${resource('media', `${entry}.css`)}">
    <title>${title}</title>
</head>
<body>${body}
    <script nonce="${nonce}" src="${resource('dist', `${entry}.js`)}"></script>
</body>
</html>`;
}

function dimension(id: string, value: number): string {
    return `<input id="${id}" type="number" min="${MIN_VIEWPORT_SIZE}" max="${MAX_VIEWPORT_SIZE}" step="1" value="${value}" required>`;
}

function icon(name: string): string {
    return `<span class="codicon codicon-${name}" aria-hidden="true"></span>`;
}

function tool(id: string, glyph: string, label: string, attributes = ''): string {
    return `<button id="${id}" type="button" class="tool" aria-label="${label}" title="${label}" ${attributes}>${icon(glyph)}</button>`;
}

function animationGraphMenu(prefix: string, keysLabel: string): string {
    const menu = `${prefix}-graph-modes`;
    return `${tool(`${prefix}-animation-graph`, 'graph-line', 'Animation graph',
        `popovertarget="${menu}" aria-controls="${menu}" aria-expanded="false" aria-pressed="false" hidden`)}
        <div id="${menu}" class="popover command-menu animation-graph-modes" popover role="group" aria-label="Animation graph display">
            <button type="button" value="keys" autofocus>${icon('check')}${keysLabel}</button>
            <button type="button" value="value">${icon('check')}Value curves</button>
            <button type="button" value="velocity" hidden>${icon('check')}Velocity curves</button>
        </div>`;
}
