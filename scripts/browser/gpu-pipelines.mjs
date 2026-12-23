// The WebGPU pipelines a page links, by what they are: what a frame asks of the device says what it
// costs wherever it runs, as the counts of gl-work.mjs do for WebGL.
//
// `GPU_PIPELINE_PROBE` is an init script (`open(.., { initScript: GPU_PIPELINE_PROBE })`): every
// render and compute pipeline a device of the thread of the page creates is appended, from the load
// of the page on, to `globalThis.__ferroGpuPipelines` as `{ summary, relinked, asynchronous }`.
//
// - `summary`: the entry points and the targets of the pipeline (their format and blend), to read;
// - `asynchronous`: made with `createRenderPipelineAsync` (the idle prewarm of a ProGPU site);
// - `relinked`: made synchronously while a pipeline of the same descriptor had been made
//   synchronously before: a pipeline cache that did not hold. The descriptor is its shader modules
//   (by the hash of their code), entry points, constants, vertex buffers, primitive, depth-stencil,
//   multisampling and targets. Not its layout: the engine names a pipeline the same way
//   (progpu_native_pipeline_cache.hpp, `pipeline_fingerprint::of`), and a pipeline the prewarm is
//   still making asynchronously, which a frame then makes at once (progpuWebGpuBridge.ts,
//   `resolvePipeline`), is not a relink either.
//
// A pipeline made for the first time is not a relink, whatever switch makes it: a pipeline that only
// a state of an animation needs (the composite of an opacity group while an element fades, a clip
// mask while a layer is clipped) is made by the first frame that draws that state, and on a slow
// rasteriser (SwiftShader) the few frames of a switch fall on such a state by chance.
export const GPU_PIPELINE_PROBE = `(() => {
    const links = globalThis.__ferroGpuPipelines = [];
    const prototype = globalThis.GPUDevice?.prototype;
    if (!prototype) { return; }
    const hash = (text) => {
        let h = 0x811c9dc5;
        for (let i = 0; i < text.length; i++) { h = Math.imul(h ^ text.charCodeAt(i), 0x01000193); }
        return (h >>> 0).toString(16).padStart(8, "0");
    };
    const modules = new WeakMap();
    const createShaderModule = prototype.createShaderModule;
    prototype.createShaderModule = function (descriptor) {
        const module = createShaderModule.call(this, descriptor);
        try { modules.set(module, hash(String(descriptor?.code ?? ""))); } catch { }
        return module;
    };
    const stage = (s) => s ? [modules.get(s.module) ?? "?", s.entryPoint ?? "", JSON.stringify(s.constants ?? {})].join(":") : "-";
    const blend = (b) => b ? [b.color, b.alpha].map((c) => [c?.operation ?? "add", c?.srcFactor ?? "one", c?.dstFactor ?? "zero"].join(",")).join("/") : "none";
    const describe = (d) => {
        const targets = (d.fragment?.targets ?? []).map((t) => t ? [t.format, blend(t.blend), t.writeMask ?? 15].join(" ") : "-");
        const p = d.primitive ?? {}; const m = d.multisample ?? {}; const ds = d.depthStencil;
        const key = JSON.stringify([
            stage(d.vertex), stage(d.fragment), stage(d.compute),
            (d.vertex?.buffers ?? []).map((b) => b ? [b.arrayStride, b.stepMode ?? "vertex", (b.attributes ?? []).map((a) => [a.format, a.offset, a.shaderLocation])] : null),
            [p.topology ?? "triangle-list", p.stripIndexFormat ?? "", p.frontFace ?? "ccw", p.cullMode ?? "none", Boolean(p.unclippedDepth)],
            ds ? [ds.format, ds.depthWriteEnabled, ds.depthCompare, ds.stencilFront, ds.stencilBack, ds.stencilReadMask, ds.stencilWriteMask, ds.depthBias, ds.depthBiasSlopeScale, ds.depthBiasClamp] : null,
            [m.count ?? 1, m.mask ?? 0xFFFFFFFF, Boolean(m.alphaToCoverageEnabled)],
            targets,
        ]);
        const entry = d.compute ? "compute " + (d.compute.entryPoint ?? "") : (d.vertex?.entryPoint ?? "") + "/" + (d.fragment?.entryPoint ?? "-");
        return { key, summary: entry + " -> " + (targets.join("; ") || "no target") };
    };
    const linked = new Set();
    const wrap = (name, asynchronous) => {
        const original = prototype[name];
        if (typeof original !== "function") { return; }
        prototype[name] = function (descriptor) {
            try {
                const { key, summary } = describe(descriptor);
                links.push({ summary, relinked: !asynchronous && linked.has(key), asynchronous });
                if (!asynchronous) { linked.add(key); }
            } catch { }
            return original.call(this, descriptor);
        };
    };
    wrap("createRenderPipeline", false);
    wrap("createRenderPipelineAsync", true);
    wrap("createComputePipeline", false);
    wrap("createComputePipelineAsync", true);
})()`;

/** How many pipelines the page has linked since its load. */
export async function gpuPipelineCount(page) {
    return Number(await page.evaluate("globalThis.__ferroGpuPipelines?.length ?? 0"));
}

/** The pipelines the page linked from the `from`th on (`gpuPipelineCount`). */
export async function gpuPipelinesSince(page, from) {
    return JSON.parse(await page.evaluate(`JSON.stringify((globalThis.__ferroGpuPipelines ?? []).slice(${Number(from)}))`));
}
