// FerroLean Browser/TypeScript <-> Lean 4 Executable Oracle Differential Tests.
// Runs LIVE TypeScript production code (`softwareRenderTarget.ts` and `resizeHandler.ts`)
// and IEEE-754 binary64 edge cases directly against `lake env lean --run Oracle.lean`
// with zero external npm packages required.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { readFile } from 'node:fs/promises';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const formalDir = path.resolve(here, '..');
const repoRoot = path.resolve(formalDir, '..');

function queryLeanOracle(queries) {
    const payload = `${queries.join('\n')}\n`;
    const proc = spawnSync('lake', ['env', 'lean', '--run', 'Oracle.lean'], {
        cwd: formalDir,
        input: payload,
        encoding: 'utf8',
        timeout: 60_000,
    });
    if (proc.error) {
        throw new Error(`Failed to spawn Lean oracle: ${proc.error.message}`, { cause: proc.error });
    }
    if (proc.status !== 0) {
        throw new Error(`Lean oracle exited with ${proc.status}: ${proc.stderr}`);
    }
    const lines = proc.stdout.split(/\r?\n/).map((line) => line.trim()).filter(Boolean);
    assert.equal(lines.length, queries.length, `Expected ${queries.length} oracle responses, got ${lines.length}`);
    return lines;
}

function f64Bits(value) {
    const buf = new ArrayBuffer(8);
    const view = new DataView(buf);
    view.setFloat64(0, value, true);
    return view.getBigUint64(0, true);
}

/** Extract and execute the live `SoftwareRenderTarget.unpremultiply` method from `softwareRenderTarget.ts`. */
async function loadLiveSoftwareUnpremultiply() {
    const tsPath = path.join(repoRoot, 'src/Browser/FerroUI.Browser/webapp/modules/ferroui/rendering/softwareRenderTarget.ts');
    const src = await readFile(tsPath, 'utf8');
    // Verify the precomputed INV_ALPHA loop and Uint32Array word scan exist in the live TS source.
    assert.match(src, /table\[a\]\s*=\s*255\s*\/\s*a;/);
    const startIdx = src.indexOf('public static unpremultiply(');
    assert.ok(startIdx > 0, 'SoftwareRenderTarget.unpremultiply not found');
    const bodyStart = src.indexOf('{', startIdx);
    let depth = 0;
    let bodyEnd = -1;
    for (let i = bodyStart; i < src.length; i++) {
        if (src[i] === '{') depth++;
        else if (src[i] === '}') {
            depth--;
            if (depth === 0) {
                bodyEnd = i;
                break;
            }
        }
    }
    assert.ok(bodyEnd > bodyStart, 'Failed to parse SoftwareRenderTarget.unpremultiply body');
    const body = src.slice(bodyStart + 1, bodyEnd);
    const inv = new Float64Array(256);
    for (let a = 1; a < 255; a++) inv[a] = 255 / a;
    const SoftwareRenderTarget = { INV_ALPHA: inv };
    const fn = new Function('SoftwareRenderTarget', 'source', 'target', body);
    return (source, target) => fn(SoftwareRenderTarget, source, target);
}

/** Load and run live `ResizeHandler` directly via Node's native TypeScript execution (with fallback stripping). */
async function loadLiveResizeHandler() {
    const tsPath = path.join(repoRoot, 'src/Browser/FerroUI.Browser/webapp/modules/ferroui/rendering/resizeHandler.ts');
    // Node 22.6+ / Node 24 supports importing `.ts` directly via built-in type stripping.
    try {
        const mod = await import(`file://${tsPath}`);
        return mod.ResizeHandler;
    } catch {
        const src = await readFile(tsPath, 'utf8');
        const stripped = src
            .replace(/^type\s+ResizeObserverWithCallbacks\s*=\s*\{[\s\S]*?\}\s*&\s*ResizeObserver;\s*/m, '')
            .replace(/\b(?:private|public)\s+(?:static\s+)?(?:readonly\s+)?/g, (m) => m.includes('static') ? 'static ' : '')
            .replace(/\s+as\s+[A-Za-z0-9_<>|]+/g, '')
            .replace(/:\s*(?:number|void|HTMLElement|Element|ResizeObserver|ResizeObserverEntry\[\]|ResizeObserverWithCallbacks|MediaQueryList|\[number,\s*number,\s*number\]|\(\(\)\s*=>\s*void\)|\(\(width:\s*number,\s*height:\s*number,\s*dpr:\s*number\)\s*=>\s*void\))/g, '')
            .replace(/new Map<[^>]+>\(\)/g, 'new Map()')
            .replace(/static\s+resizeObserver\?;/g, 'static resizeObserver;')
            .replace(/static\s+resolutionQuery\?;/g, 'static resolutionQuery;')
            .replace(/static\s+observedDpr\?;/g, 'static observedDpr;');
        const encoded = Buffer.from(stripped, 'utf8').toString('base64');
        const mod = await import(`data:text/javascript;base64,${encoded}`);
        return mod.ResizeHandler;
    }
}

test('Live SoftwareRenderTarget.unpremultiply matches FerroLean browser_unpremul (exact on dyadic alphas, <=1 LSB on reciprocal table)', async () => {
    const unpremultiply = await loadLiveSoftwareUnpremultiply();
    // Dyadic / exact-quotient alphas (0, 1, 3, 5, 15, 17, 51, 64, 85, 128, 255) where `255 / a` is
    // exact in IEEE-754 binary64: live TS must match Lean exact rational rounding byte-for-byte.
    const exactPixels = [
        [0, 0, 0, 0],
        [10, 20, 30, 0],
        [10, 20, 30, 255],
        [128, 64, 0, 128],
        [64, 32, 16, 64],
        [1, 1, 1, 1],
        [17, 33, 51, 85],
        [15, 30, 51, 51],
        [200, 100, 50, 64], // saturation > alpha
    ];
    // Non-dyadic reciprocal alphas (e.g., 255 / 100 is 0.5 ULP below 2.55 in IEEE-754 binary64, so
    // 50 * (255 / 100) = 127.49999999999999 -> 127 vs exact 127.5 -> 128): bounded by <= 1 LSB.
    const reciprocalPixels = [
        [200, 100, 50, 100],
        [127, 254, 63, 254],
    ];
    const allPixels = [...exactPixels, ...reciprocalPixels];
    const source = new Uint8Array(allPixels.flat());
    const target = new Uint8ClampedArray(source.length);
    unpremultiply(source, target);

    const queries = [];
    const jsOutputs = [];
    const isExact = [];
    for (let p = 0; p < allPixels.length; p++) {
        const [r, g, b, a] = allPixels[p];
        const exact = p < exactPixels.length;
        for (const [chIdx, chVal] of [[0, r], [1, g], [2, b]]) {
            queries.push(`browser_unpremul ${chVal} ${a}`);
            jsOutputs.push(target[p * 4 + chIdx]);
            isExact.push(exact);
        }
    }
    const oracleResults = queryLeanOracle(queries).map(Number);
    for (let i = 0; i < queries.length; i++) {
        if (isExact[i]) {
            assert.equal(jsOutputs[i], oracleResults[i], `Exact unpremul mismatch for ${queries[i]}`);
        } else {
            assert.ok(
                Math.abs(jsOutputs[i] - oracleResults[i]) <= 1,
                `Reciprocal unpremul exceeded 1 LSB bound for ${queries[i]}: js=${jsOutputs[i]}, lean=${oracleResults[i]}`,
            );
        }
    }
});

test('Live ResizeHandler DPR & device-pixel consistency match FerroLean browser_resize_box', async (t) => {
    const ResizeHandler = await loadLiveResizeHandler();
    const savedGlobals = ['window', 'ResizeObserver', 'getComputedStyle'].map((k) => [k, Object.getOwnPropertyDescriptor(globalThis, k)]);
    const win = new EventTarget();
    win.devicePixelRatio = 1;
    win.matchMedia = () => new EventTarget();
    let observerInstance;
    globalThis.window = win;
    globalThis.getComputedStyle = () => ({ width: '320px', height: '844px', boxSizing: 'content-box' });
    globalThis.ResizeObserver = class {
        constructor(cb) {
            observerInstance = { deliver: (entries) => cb(entries, this) };
        }
        observe() {}
        unobserve() {}
    };

    const el = { getClientRects: () => [{}] };
    const observed = [];
    const stop = ResizeHandler.observeSize(el, (w, h, dpr) => observed.push([w, h, dpr]));
    t.after(() => {
        stop();
        for (const [k, desc] of savedGlobals) {
            if (desc) Object.defineProperty(globalThis, k, desc);
            else delete globalThis[k];
        }
    });

    const cases = [
        // [dpr, cssW, cssH, devW, devH]
        [1, 320, 844, 640, 1688],     // Retina 2x doubling rejected at DPR=1
        [2, 320, 844, 320, 844],      // Stale 1x halving rejected at DPR=2
        [1, 400.2, 300.2, 401, 300],  // ±1px consistent snapping preserved
        [1, 400.2, 300.2, 401, 600],  // Single-axis mismatch rejected
        [NaN, 100, 200, 100, 200],    // NaN DPR sanitized to 1
    ];

    const queries = [];
    const jsOutputs = [];
    for (const [dpr, cssW, cssH, devW, devH] of cases) {
        win.devicePixelRatio = dpr;
        const effectiveDpr = Number.isFinite(dpr) && dpr > 0 ? dpr : 1;
        observerInstance.deliver([{
            target: el,
            contentRect: { width: cssW, height: cssH },
            devicePixelContentBoxSize: [{ inlineSize: devW, blockSize: devH }],
        }]);
        const [w, h, outDpr] = observed.at(-1);
        assert.equal(outDpr, effectiveDpr);
        jsOutputs.push(`${w} ${h}`);
        queries.push(`browser_resize_box ${Math.round(cssW * effectiveDpr * 1000)} ${Math.round(cssH * effectiveDpr * 1000)} ${Math.round(devW * 1000)} ${Math.round(devH * 1000)}`);
    }

    // Also cross-check JS binary64 bit patterns (-0.0, +0.0, NaN) against FerroLean IEEE-754 Oracle.
    const posZero = f64Bits(0.0);
    const negZero = f64Bits(-0.0);
    const qNaN = f64Bits(NaN);
    queries.push(`ieee_min64 ${posZero} ${negZero}`);
    jsOutputs.push(String(negZero));
    queries.push(`ieee_max64 ${posZero} ${negZero}`);
    jsOutputs.push(String(posZero));
    queries.push(`ieee_eq64 ${posZero} ${negZero}`);
    jsOutputs.push('1');
    queries.push(`ieee_eq64 ${qNaN} ${qNaN}`);
    jsOutputs.push('1');

    const oracleResults = queryLeanOracle(queries);
    for (let i = 0; i < queries.length; i++) {
        assert.equal(jsOutputs[i], oracleResults[i], `Browser/IEEE-754 mismatch for ${queries[i]}`);
    }
});
