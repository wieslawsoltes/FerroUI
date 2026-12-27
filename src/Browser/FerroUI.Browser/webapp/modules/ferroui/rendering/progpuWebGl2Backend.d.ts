/* eslint-disable @typescript-eslint/no-explicit-any, indent, @typescript-eslint/indent */

export interface WebGL2GpuDeviceLike {
    readonly isWebGL2: true;
    readonly supportsCompute: false;
    readonly preferredCanvasFormat: "rgba8unorm";
    readonly canvas: HTMLCanvasElement | OffscreenCanvas;
    readonly adapterInfo?: {
        vendor?: string;
        architecture?: string;
        device?: string;
        description?: string;
        isFallbackAdapter?: boolean;
    };
    readonly limits?: {
        maxTextureDimension2D?: number;
        maxBufferSize?: number;
        maxStorageBufferBindingSize?: number;
        maxBindGroups?: number;
    };
    readonly lost?: Promise<{ reason?: string; message?: string }>;
    readonly queue: {
        submit: (commandBuffers: any[]) => void;
        writeBuffer: (buffer: any, bufferOffset: number, data: ArrayBufferView, dataOffset?: number, size?: number) => void;
        writeTexture: (destination: any, data: ArrayBufferView, dataLayout: any, size: any) => void;
        copyExternalImageToTexture?: (source: any, destination: any, copySize: any) => void;
    };
    addEventListener?: (type: string, listener: (ev: any) => void) => void;
    onContextRestored?: () => void;
    retireResource: (resource: any) => void;
    destroy: () => void;
    createCanvasContext: (canvas: HTMLCanvasElement | OffscreenCanvas, options?: { allowAdopt?: boolean }) => {
        readonly isPrimaryCanvas?: boolean;
        configure: (config: any) => void;
        unconfigure: () => void;
        getConfiguration?: () => any;
        getCurrentTexture: () => any;
    };
    readTextureRgba8: (
        glTexture: any,
        dstBytes: Uint8Array,
        dstOffset: number,
        width: number,
        height: number
    ) => boolean;
    createBuffer: (desc: any) => any;
    createTexture: (desc: any) => any;
    createSampler: (desc?: any) => any;
    createShaderModule: (desc: any) => any;
    createBindGroupLayout: (desc: any) => any;
    createPipelineLayout: (desc: any) => any;
    createBindGroup: (desc: any) => any;
    createRenderPipeline: (desc: any) => any;
    createRenderPipelineAsync?: (desc: any) => Promise<any>;
    createComputePipeline: (desc: any) => any;
    createComputePipelineAsync?: (desc: any) => Promise<any>;
    createCommandEncoder: (desc?: any) => any;
    createRenderBundleEncoder: (desc: any) => any;
}

export function createWebGL2Device(options?: {
    canvas?: HTMLCanvasElement | OffscreenCanvas | null;
    powerPreference?: string;
}): WebGL2GpuDeviceLike | null;
