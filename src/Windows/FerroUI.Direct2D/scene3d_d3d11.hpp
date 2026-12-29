// Native Direct3D 11 executor bridge for `ferroui-direct2d` `media3d` (#608, #2327).
// Included by `native.cpp` only when `FERRO_MEDIA3D` is defined (opt-in `media3d` feature).

struct Scene3DDrawDesc {
    Ptr mesh;
    Ptr texture;
    uint32_t index_count;
    uint32_t blend;
    uint32_t face;
    uint32_t depth_write;
    uint32_t brush;
    uint32_t draw_index;
};

struct Scene3DTargets {
    UINT width = 0;
    UINT height = 0;
    UINT sampleCount = 1;
    ComPtr<ID3D11Texture2D> msaaColor;
    ComPtr<ID3D11RenderTargetView> msaaRtv;
    ComPtr<ID3D11Texture2D> depth;
    ComPtr<ID3D11DepthStencilView> dsv;
    ComPtr<ID3D11Texture2D> resolvedColor;
    ComPtr<ID3D11RenderTargetView> resolvedRtv;
    ComPtr<ID3D11ShaderResourceView> resolvedSrv;
    uint64_t lastUsed = 0;
};

struct Scene3DContext : Object {
    uint64_t generation = engine().generation;
    ComPtr<ID3D11Device> deviceOwner = engine().d3d;
    ComPtr<ID3DDeviceContextState> contextState;
    ComPtr<ID3D11VertexShader> vsMain;
    ComPtr<ID3D11InputLayout> inputLayout;
    ComPtr<ID3D11PixelShader> psSolid;
    ComPtr<ID3D11PixelShader> psGradient;
    ComPtr<ID3D11PixelShader> psGradientTexture;
    ComPtr<ID3D11PixelShader> psImage;
    ComPtr<ID3D11VertexShader> vsResolve;
    ComPtr<ID3D11PixelShader> psResolve;
    ComPtr<ID3D11BlendState> blendSourceOver;
    ComPtr<ID3D11BlendState> blendAdditive;
    ComPtr<ID3D11BlendState> blendReplace;
    ComPtr<ID3D11DepthStencilState> depthWrite;
    ComPtr<ID3D11DepthStencilState> depthTest;
    ComPtr<ID3D11DepthStencilState> depthDisabled;
    ComPtr<ID3D11RasterizerState> rasterBackAA;
    ComPtr<ID3D11RasterizerState> rasterFrontAA;
    ComPtr<ID3D11RasterizerState> rasterBackAliased;
    ComPtr<ID3D11RasterizerState> rasterFrontAliased;
    ComPtr<ID3D11RasterizerState> rasterResolve;
    ComPtr<ID3D11SamplerState> brushSampler;
    ComPtr<ID3D11ShaderResourceView> emptyTextureSrv;
    ComPtr<ID3D11Buffer> frameCb;
    UINT frameCbSize = 0;
    ComPtr<ID3D11Buffer> drawCb;
    UINT drawCbSize = 0;
    ComPtr<ID3D11Buffer> brushCb;
    UINT brushCbSize = 0;
    BOOL supportsConstantOffset = FALSE;
    UINT msaaSampleCount = 1;
    std::vector<Scene3DTargets> targets;
    uint64_t renders = 0;
};

struct Scene3DMesh : Object {
    uint64_t generation = 0;
    ComPtr<ID3D11Device> deviceOwner;
    ComPtr<ID3D11Buffer> vertexBuffer;
    ComPtr<ID3D11Buffer> indexBuffer;
    UINT indexCount = 0;
};

struct Scene3DTexture : Object {
    uint64_t generation = 0;
    ComPtr<ID3D11Device> deviceOwner;
    ComPtr<ID3D11Texture2D> texture;
    ComPtr<ID3D11ShaderResourceView> srv;
};

struct Scene3DOutput : Object {
    uint64_t generation = 0;
    ComPtr<ID3D11Device> deviceOwner;
    ComPtr<ID3D11Texture2D> texture;
    ComPtr<ID3D11RenderTargetView> rtv;
    UINT width = 0;
    UINT height = 0;
};

static void scene3dWriteError(uint8_t* message, size_t length, const char* text) {
    if (!message || !length) return;
    size_t n = std::min(length - 1, strlen(text));
    memcpy(message, text, n);
    message[n] = 0;
}

static ComPtr<ID3D11Buffer> scene3dDynamicCb(ID3D11Device* device, UINT byteWidth) {
    D3D11_BUFFER_DESC desc{};
    desc.ByteWidth = ((byteWidth + 15u) / 16u) * 16u;
    desc.Usage = D3D11_USAGE_DYNAMIC;
    desc.BindFlags = D3D11_BIND_CONSTANT_BUFFER;
    desc.CPUAccessFlags = D3D11_CPU_ACCESS_WRITE;
    ComPtr<ID3D11Buffer> buffer;
    check(device->CreateBuffer(&desc, nullptr, &buffer));
    return buffer;
}

static void scene3dUploadDynamic(ID3D11DeviceContext* immediate, ID3D11Buffer* buffer, const void* data, size_t size) {
    D3D11_MAPPED_SUBRESOURCE mapped{};
    check(immediate->Map(buffer, 0, D3D11_MAP_WRITE_DISCARD, 0, &mapped));
    if (size > 0) memcpy(mapped.pData, data, size);
    immediate->Unmap(buffer, 0);
}

API Ptr d2_scene3d_create(
    const char* hlslSource,
    const char* vsMain,
    const char* psSolid,
    const char* psGradient,
    const char* psGradientTexture,
    const char* psImage,
    const char* vsResolve,
    const char* psResolve,
    uint32_t* outMsaa,
    uint8_t* errorBuf,
    size_t errorLen
) {
    std::lock_guard<std::recursive_mutex> nativeGuard(nativeMutex);
    try {
        auto& e = engine();
        e.recover();
        using Compile = decltype(&D3DCompile);
        static HMODULE library = LoadLibraryExW(L"d3dcompiler_47.dll", nullptr, LOAD_LIBRARY_SEARCH_SYSTEM32);
        auto compile = library ? (Compile)GetProcAddress(library, "D3DCompile") : nullptr;
        if (!compile) throw std::runtime_error("System d3dcompiler_47.dll is unavailable");

        auto compileStage = [&](const char* entry, const char* profile) -> ComPtr<ID3DBlob> {
            ComPtr<ID3DBlob> code, err;
            HRESULT hr = compile(
                hlslSource,
                strlen(hlslSource),
                "FerroScene3D",
                nullptr,
                nullptr,
                entry,
                profile,
                D3DCOMPILE_ENABLE_STRICTNESS | D3DCOMPILE_OPTIMIZATION_LEVEL3,
                0,
                &code,
                &err
            );
            if (FAILED(hr)) {
                std::string detail = err
                    ? std::string((const char*)err->GetBufferPointer(), err->GetBufferSize())
                    : "HLSL compilation failed";
                throw std::runtime_error(std::string(entry) + " (" + profile + "): " + detail);
            }
            return code;
        };

        auto ctx = std::make_unique<Scene3DContext>();
        ComPtr<ID3D11Device1> device1;
        check(e.d3d.As(&device1));
        D3D_FEATURE_LEVEL supported{};
        check(device1->CreateDeviceContextState(
            0, &e.level, 1, D3D11_SDK_VERSION, __uuidof(ID3D11Device), &supported, &ctx->contextState));

        auto vsMainBlob = compileStage(vsMain, "vs_5_0");
        auto psSolidBlob = compileStage(psSolid, "ps_5_0");
        auto psGradientBlob = compileStage(psGradient, "ps_5_0");
        auto psGradientTexBlob = compileStage(psGradientTexture, "ps_5_0");
        auto psImageBlob = compileStage(psImage, "ps_5_0");
        auto vsResolveBlob = compileStage(vsResolve, "vs_5_0");
        auto psResolveBlob = compileStage(psResolve, "ps_5_0");

        check(e.d3d->CreateVertexShader(vsMainBlob->GetBufferPointer(), vsMainBlob->GetBufferSize(), nullptr, &ctx->vsMain));
        check(e.d3d->CreatePixelShader(psSolidBlob->GetBufferPointer(), psSolidBlob->GetBufferSize(), nullptr, &ctx->psSolid));
        check(e.d3d->CreatePixelShader(psGradientBlob->GetBufferPointer(), psGradientBlob->GetBufferSize(), nullptr, &ctx->psGradient));
        check(e.d3d->CreatePixelShader(psGradientTexBlob->GetBufferPointer(), psGradientTexBlob->GetBufferSize(), nullptr, &ctx->psGradientTexture));
        check(e.d3d->CreatePixelShader(psImageBlob->GetBufferPointer(), psImageBlob->GetBufferSize(), nullptr, &ctx->psImage));
        check(e.d3d->CreateVertexShader(vsResolveBlob->GetBufferPointer(), vsResolveBlob->GetBufferSize(), nullptr, &ctx->vsResolve));
        check(e.d3d->CreatePixelShader(psResolveBlob->GetBufferPointer(), psResolveBlob->GetBufferSize(), nullptr, &ctx->psResolve));

        const D3D11_INPUT_ELEMENT_DESC elements[3] = {
            {"LOC", 0, DXGI_FORMAT_R32G32B32_FLOAT, 0, 0, D3D11_INPUT_PER_VERTEX_DATA, 0},
            {"LOC", 1, DXGI_FORMAT_R32G32B32_FLOAT, 0, 12, D3D11_INPUT_PER_VERTEX_DATA, 0},
            {"LOC", 2, DXGI_FORMAT_R32G32_FLOAT, 0, 24, D3D11_INPUT_PER_VERTEX_DATA, 0},
        };
        check(e.d3d->CreateInputLayout(
            elements, 3, vsMainBlob->GetBufferPointer(), vsMainBlob->GetBufferSize(), &ctx->inputLayout));

        auto makeBlend = [&](BOOL enabled, D3D11_BLEND dest) -> ComPtr<ID3D11BlendState> {
            D3D11_BLEND_DESC desc{};
            auto& rt = desc.RenderTarget[0];
            rt.BlendEnable = enabled;
            rt.SrcBlend = D3D11_BLEND_ONE;
            rt.DestBlend = dest;
            rt.BlendOp = D3D11_BLEND_OP_ADD;
            rt.SrcBlendAlpha = D3D11_BLEND_ONE;
            rt.DestBlendAlpha = dest;
            rt.BlendOpAlpha = D3D11_BLEND_OP_ADD;
            rt.RenderTargetWriteMask = D3D11_COLOR_WRITE_ENABLE_ALL;
            ComPtr<ID3D11BlendState> state;
            check(e.d3d->CreateBlendState(&desc, &state));
            return state;
        };
        ctx->blendSourceOver = makeBlend(TRUE, D3D11_BLEND_INV_SRC_ALPHA);
        ctx->blendAdditive = makeBlend(TRUE, D3D11_BLEND_ONE);
        ctx->blendReplace = makeBlend(FALSE, D3D11_BLEND_ZERO);

        auto makeDepth = [&](BOOL enabled, D3D11_DEPTH_WRITE_MASK mask, D3D11_COMPARISON_FUNC func) -> ComPtr<ID3D11DepthStencilState> {
            D3D11_DEPTH_STENCIL_DESC desc{};
            desc.DepthEnable = enabled;
            desc.DepthWriteMask = mask;
            desc.DepthFunc = func;
            ComPtr<ID3D11DepthStencilState> state;
            check(e.d3d->CreateDepthStencilState(&desc, &state));
            return state;
        };
        ctx->depthWrite = makeDepth(TRUE, D3D11_DEPTH_WRITE_MASK_ALL, D3D11_COMPARISON_LESS);
        ctx->depthTest = makeDepth(TRUE, D3D11_DEPTH_WRITE_MASK_ZERO, D3D11_COMPARISON_LESS_EQUAL);
        ctx->depthDisabled = makeDepth(FALSE, D3D11_DEPTH_WRITE_MASK_ZERO, D3D11_COMPARISON_ALWAYS);

        auto makeRaster = [&](D3D11_CULL_MODE cull, BOOL multisample) -> ComPtr<ID3D11RasterizerState> {
            D3D11_RASTERIZER_DESC desc{};
            desc.FillMode = D3D11_FILL_SOLID;
            desc.CullMode = cull;
            desc.FrontCounterClockwise = TRUE;
            desc.DepthClipEnable = TRUE;
            desc.ScissorEnable = TRUE;
            desc.MultisampleEnable = multisample;
            ComPtr<ID3D11RasterizerState> state;
            check(e.d3d->CreateRasterizerState(&desc, &state));
            return state;
        };
        ctx->rasterBackAA = makeRaster(D3D11_CULL_BACK, TRUE);
        ctx->rasterFrontAA = makeRaster(D3D11_CULL_FRONT, TRUE);
        ctx->rasterBackAliased = makeRaster(D3D11_CULL_BACK, FALSE);
        ctx->rasterFrontAliased = makeRaster(D3D11_CULL_FRONT, FALSE);
        ctx->rasterResolve = makeRaster(D3D11_CULL_NONE, FALSE);

        D3D11_SAMPLER_DESC sampler{};
        sampler.Filter = D3D11_FILTER_MIN_MAG_MIP_LINEAR;
        sampler.AddressU = D3D11_TEXTURE_ADDRESS_CLAMP;
        sampler.AddressV = D3D11_TEXTURE_ADDRESS_CLAMP;
        sampler.AddressW = D3D11_TEXTURE_ADDRESS_CLAMP;
        sampler.MaxLOD = D3D11_FLOAT32_MAX;
        check(e.d3d->CreateSamplerState(&sampler, &ctx->brushSampler));

        uint32_t transparentPixel = 0;
        D3D11_TEXTURE2D_DESC emptyDesc{};
        emptyDesc.Width = 1;
        emptyDesc.Height = 1;
        emptyDesc.MipLevels = 1;
        emptyDesc.ArraySize = 1;
        emptyDesc.Format = DXGI_FORMAT_R8G8B8A8_UNORM;
        emptyDesc.SampleDesc.Count = 1;
        emptyDesc.Usage = D3D11_USAGE_IMMUTABLE;
        emptyDesc.BindFlags = D3D11_BIND_SHADER_RESOURCE;
        D3D11_SUBRESOURCE_DATA emptyInit{&transparentPixel, 4, 0};
        ComPtr<ID3D11Texture2D> emptyTex;
        check(e.d3d->CreateTexture2D(&emptyDesc, &emptyInit, &emptyTex));
        check(e.d3d->CreateShaderResourceView(emptyTex.Get(), nullptr, &ctx->emptyTextureSrv));

        D3D11_FEATURE_DATA_D3D11_OPTIONS options{};
        if (SUCCEEDED(e.d3d->CheckFeatureSupport(D3D11_FEATURE_D3D11_OPTIONS, &options, sizeof(options)))) {
            ctx->supportsConstantOffset = options.ConstantBufferOffsetting;
        }
        UINT colorQuality = 0, depthQuality = 0;
        if (SUCCEEDED(e.d3d->CheckMultisampleQualityLevels(DXGI_FORMAT_R8G8B8A8_UNORM, 4, &colorQuality)) &&
            SUCCEEDED(e.d3d->CheckMultisampleQualityLevels(DXGI_FORMAT_D32_FLOAT, 4, &depthQuality)) &&
            colorQuality > 0 && depthQuality > 0) {
            ctx->msaaSampleCount = 4;
        } else {
            ctx->msaaSampleCount = 1;
        }
        if (outMsaa) *outMsaa = ctx->msaaSampleCount;
        return ctx.release();
    } catch (const std::exception& ex) {
        scene3dWriteError(errorBuf, errorLen, ex.what());
        return nullptr;
    }
}

API Ptr d2_scene3d_create_mesh(
    Ptr rawCtx,
    const uint8_t* vertices,
    size_t vertexBytes,
    const uint32_t* indices,
    size_t indexCount
) try {
    std::lock_guard<std::recursive_mutex> nativeGuard(nativeMutex);
    auto* ctx = static_cast<Scene3DContext*>(rawCtx);
    auto& e = engine();
    if (!ctx || ctx->generation != e.generation || !vertices || !vertexBytes || !indices || !indexCount) {
        return nullptr;
    }
    auto mesh = std::make_unique<Scene3DMesh>();
    mesh->generation = ctx->generation;
    mesh->deviceOwner = e.d3d;
    mesh->indexCount = (UINT)indexCount;

    D3D11_BUFFER_DESC vdesc{};
    vdesc.ByteWidth = (UINT)vertexBytes;
    vdesc.Usage = D3D11_USAGE_IMMUTABLE;
    vdesc.BindFlags = D3D11_BIND_VERTEX_BUFFER;
    D3D11_SUBRESOURCE_DATA vinit{vertices, 0, 0};
    check(e.d3d->CreateBuffer(&vdesc, &vinit, &mesh->vertexBuffer));

    D3D11_BUFFER_DESC idesc{};
    idesc.ByteWidth = (UINT)(indexCount * sizeof(uint32_t));
    idesc.Usage = D3D11_USAGE_IMMUTABLE;
    idesc.BindFlags = D3D11_BIND_INDEX_BUFFER;
    D3D11_SUBRESOURCE_DATA iinit{indices, 0, 0};
    check(e.d3d->CreateBuffer(&idesc, &iinit, &mesh->indexBuffer));
    return mesh.release();
} CATCH_PTR

API Ptr d2_scene3d_create_texture(
    Ptr rawCtx,
    uint32_t width,
    uint32_t height,
    const uint8_t* rgba,
    size_t rgbaBytes
) try {
    std::lock_guard<std::recursive_mutex> nativeGuard(nativeMutex);
    auto* ctx = static_cast<Scene3DContext*>(rawCtx);
    auto& e = engine();
    if (!ctx || ctx->generation != e.generation || !width || !height || !rgba ||
        rgbaBytes < (size_t)width * height * 4) {
        return nullptr;
    }
    auto tex = std::make_unique<Scene3DTexture>();
    tex->generation = ctx->generation;
    tex->deviceOwner = e.d3d;
    D3D11_TEXTURE2D_DESC desc{};
    desc.Width = width;
    desc.Height = height;
    desc.MipLevels = 1;
    desc.ArraySize = 1;
    desc.Format = DXGI_FORMAT_R8G8B8A8_UNORM;
    desc.SampleDesc.Count = 1;
    desc.Usage = D3D11_USAGE_IMMUTABLE;
    desc.BindFlags = D3D11_BIND_SHADER_RESOURCE;
    D3D11_SUBRESOURCE_DATA init{rgba, width * 4, 0};
    check(e.d3d->CreateTexture2D(&desc, &init, &tex->texture));
    check(e.d3d->CreateShaderResourceView(tex->texture.Get(), nullptr, &tex->srv));
    return tex.release();
} CATCH_PTR

API Ptr d2_scene3d_texture_from_surface(Ptr rawCtx, Ptr rawSurface) try {
    std::lock_guard<std::recursive_mutex> nativeGuard(nativeMutex);
    auto* ctx = static_cast<Scene3DContext*>(rawCtx);
    auto& e = engine();
    if (!ctx || ctx->generation != e.generation || !rawSurface) return nullptr;
    auto& src = surface(rawSurface);
    if (src.generation != e.generation) return nullptr;
    auto image = src.snapshot();
    ComPtr<IDXGISurface> dxgi;
    check(image->GetSurface(&dxgi));
    ComPtr<ID3D11Texture2D> sourceTex;
    check(dxgi.As(&sourceTex));
    D3D11_TEXTURE2D_DESC desc{};
    sourceTex->GetDesc(&desc);
    auto tex = std::make_unique<Scene3DTexture>();
    tex->generation = ctx->generation;
    tex->deviceOwner = e.d3d;
    if (desc.BindFlags & D3D11_BIND_SHADER_RESOURCE) {
        tex->texture = sourceTex;
    } else {
        desc.BindFlags = D3D11_BIND_SHADER_RESOURCE;
        desc.MiscFlags = 0;
        desc.CPUAccessFlags = 0;
        desc.Usage = D3D11_USAGE_DEFAULT;
        check(e.d3d->CreateTexture2D(&desc, nullptr, &tex->texture));
        ComPtr<ID3D11Multithread> multithread;
        check(e.immediate.As(&multithread));
        multithread->Enter();
        struct Unlock { ID3D11Multithread* lock; ~Unlock() { lock->Leave(); } } unlock{multithread.Get()};
        e.immediate->CopyResource(tex->texture.Get(), sourceTex.Get());
    }
    check(e.d3d->CreateShaderResourceView(tex->texture.Get(), nullptr, &tex->srv));
    return tex.release();
} CATCH_PTR

API Ptr d2_scene3d_create_output(Ptr rawCtx, uint32_t width, uint32_t height) try {
    std::lock_guard<std::recursive_mutex> nativeGuard(nativeMutex);
    auto* ctx = static_cast<Scene3DContext*>(rawCtx);
    auto& e = engine();
    if (!ctx || ctx->generation != e.generation || !width || !height || width > 16384 || height > 16384) {
        return nullptr;
    }
    auto out = std::make_unique<Scene3DOutput>();
    out->generation = ctx->generation;
    out->deviceOwner = e.d3d;
    out->width = width;
    out->height = height;
    D3D11_TEXTURE2D_DESC desc{};
    desc.Width = width;
    desc.Height = height;
    desc.MipLevels = 1;
    desc.ArraySize = 1;
    desc.Format = DXGI_FORMAT_R8G8B8A8_UNORM;
    desc.SampleDesc.Count = 1;
    desc.Usage = D3D11_USAGE_DEFAULT;
    desc.BindFlags = D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE;
    check(e.d3d->CreateTexture2D(&desc, nullptr, &out->texture));
    check(e.d3d->CreateRenderTargetView(out->texture.Get(), nullptr, &out->rtv));
    return out.release();
} CATCH_PTR

API void d2_scene3d_trim(Ptr rawCtx) try {
    std::lock_guard<std::recursive_mutex> nativeGuard(nativeMutex);
    auto* ctx = static_cast<Scene3DContext*>(rawCtx);
    if (!ctx) return;
    ctx->targets.clear();
} CATCH_VOID

API uint64_t d2_scene3d_epoch() {
    return scene3dFrameEpoch.load(std::memory_order_relaxed);
}

API int d2_scene3d_render(
    Ptr rawCtx,
    Ptr rawOutput,
    uint32_t width,
    uint32_t height,
    int antialiased,
    int additive,
    const uint8_t* frameUniforms,
    size_t frameBytes,
    const uint8_t* drawUniforms,
    size_t drawBytes,
    size_t drawStride,
    const uint8_t* brushUniforms,
    size_t brushBytes,
    size_t brushStride,
    const Scene3DDrawDesc* draws,
    size_t drawCount,
    uint32_t* outTargetsCreated,
    uint32_t* outBuffersCreated
) try {
    std::lock_guard<std::recursive_mutex> nativeGuard(nativeMutex);
    auto* ctx = static_cast<Scene3DContext*>(rawCtx);
    auto* out = static_cast<Scene3DOutput*>(rawOutput);
    auto& e = engine();
    if (!ctx || !out || ctx->generation != e.generation || out->generation != e.generation) {
        return 0;
    }
    if (!width || !height || width > out->width || height > out->height) {
        return 0;
    }
    uint32_t targetsCreated = 0;
    uint32_t buffersCreated = 0;
    ++ctx->renders;
    const uint64_t renders = ctx->renders;
    const uint64_t lifetime = 240;
    ctx->targets.erase(
        std::remove_if(ctx->targets.begin(), ctx->targets.end(), [&](const Scene3DTargets& t) {
            return renders - t.lastUsed >= lifetime;
        }),
        ctx->targets.end()
    );

    const UINT sampleCount = (antialiased && ctx->msaaSampleCount > 1) ? ctx->msaaSampleCount : 1;
    const UINT texW = out->width;
    const UINT texH = out->height;

    Scene3DTargets* targetSlot = nullptr;
    for (auto& t : ctx->targets) {
        if (t.width == texW && t.height == texH && t.sampleCount == sampleCount) {
            targetSlot = &t;
            break;
        }
    }
    if (!targetSlot) {
        Scene3DTargets made{};
        made.width = texW;
        made.height = texH;
        made.sampleCount = sampleCount;
        if (sampleCount > 1) {
            D3D11_TEXTURE2D_DESC cdesc{};
            cdesc.Width = texW;
            cdesc.Height = texH;
            cdesc.MipLevels = 1;
            cdesc.ArraySize = 1;
            cdesc.Format = DXGI_FORMAT_R8G8B8A8_UNORM;
            cdesc.SampleDesc.Count = sampleCount;
            cdesc.Usage = D3D11_USAGE_DEFAULT;
            cdesc.BindFlags = D3D11_BIND_RENDER_TARGET;
            check(e.d3d->CreateTexture2D(&cdesc, nullptr, &made.msaaColor));
            check(e.d3d->CreateRenderTargetView(made.msaaColor.Get(), nullptr, &made.msaaRtv));
            ++targetsCreated;
        }
        D3D11_TEXTURE2D_DESC ddesc{};
        ddesc.Width = texW;
        ddesc.Height = texH;
        ddesc.MipLevels = 1;
        ddesc.ArraySize = 1;
        ddesc.Format = DXGI_FORMAT_D32_FLOAT;
        ddesc.SampleDesc.Count = sampleCount;
        ddesc.Usage = D3D11_USAGE_DEFAULT;
        ddesc.BindFlags = D3D11_BIND_DEPTH_STENCIL;
        check(e.d3d->CreateTexture2D(&ddesc, nullptr, &made.depth));
        check(e.d3d->CreateDepthStencilView(made.depth.Get(), nullptr, &made.dsv));
        ++targetsCreated;
        ctx->targets.push_back(std::move(made));
        targetSlot = &ctx->targets.back();
    }
    if (additive && !targetSlot->resolvedColor) {
        D3D11_TEXTURE2D_DESC rdesc{};
        rdesc.Width = texW;
        rdesc.Height = texH;
        rdesc.MipLevels = 1;
        rdesc.ArraySize = 1;
        rdesc.Format = DXGI_FORMAT_R8G8B8A8_UNORM;
        rdesc.SampleDesc.Count = 1;
        rdesc.Usage = D3D11_USAGE_DEFAULT;
        rdesc.BindFlags = D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE;
        check(e.d3d->CreateTexture2D(&rdesc, nullptr, &targetSlot->resolvedColor));
        check(e.d3d->CreateRenderTargetView(targetSlot->resolvedColor.Get(), nullptr, &targetSlot->resolvedRtv));
        check(e.d3d->CreateShaderResourceView(targetSlot->resolvedColor.Get(), nullptr, &targetSlot->resolvedSrv));
        ++targetsCreated;
    }
    targetSlot->lastUsed = renders;

    const bool useOffset = ctx->supportsConstantOffset
        && drawStride > 0 && (drawStride % 256 == 0)
        && brushStride > 0 && (brushStride % 256 == 0)
        && drawBytes <= 16u * 1024u * 1024u
        && brushBytes <= 16u * 1024u * 1024u;

    if (drawCount > 0 && frameBytes > 0) {
        UINT reqFrame = (UINT)(((frameBytes + 15) / 16) * 16);
        if (!ctx->frameCb || ctx->frameCbSize < reqFrame) {
            ctx->frameCb = scene3dDynamicCb(e.d3d.Get(), reqFrame);
            ctx->frameCbSize = reqFrame;
            ++buffersCreated;
        }
        UINT reqDraw = useOffset ? (UINT)std::max(drawBytes, drawStride) : (UINT)drawStride;
        UINT reqBrush = useOffset ? (UINT)std::max(brushBytes, brushStride) : (UINT)brushStride;
        if (!ctx->drawCb || ctx->drawCbSize < reqDraw) {
            UINT cap = std::max(reqDraw, ctx->drawCbSize * 2u);
            if (useOffset) cap = ((cap + 255u) / 256u) * 256u;
            ctx->drawCb = scene3dDynamicCb(e.d3d.Get(), cap);
            ctx->drawCbSize = cap;
            ++buffersCreated;
        }
        if (!ctx->brushCb || ctx->brushCbSize < reqBrush) {
            UINT cap = std::max(reqBrush, ctx->brushCbSize * 2u);
            if (useOffset) cap = ((cap + 255u) / 256u) * 256u;
            ctx->brushCb = scene3dDynamicCb(e.d3d.Get(), cap);
            ctx->brushCbSize = cap;
            ++buffersCreated;
        }
    }

    ComPtr<ID3D11Multithread> multithread;
    check(e.immediate.As(&multithread));
    multithread->Enter();
    struct Unlock { ID3D11Multithread* lock; ~Unlock() { lock->Leave(); } } unlock{multithread.Get()};

    ComPtr<ID3D11DeviceContext1> context1;
    check(e.immediate.As(&context1));
    ComPtr<ID3DDeviceContextState> previous;
    context1->SwapDeviceContextState(ctx->contextState.Get(), &previous);
    struct Restore {
        ID3D11DeviceContext1* context;
        ComPtr<ID3DDeviceContextState> prev;
        ~Restore() { if (prev) context->SwapDeviceContextState(prev.Get(), nullptr); }
    } restore{context1.Get(), previous};

    ID3D11RenderTargetView* mainRtv = (sampleCount > 1)
        ? targetSlot->msaaRtv.Get()
        : (additive ? targetSlot->resolvedRtv.Get() : out->rtv.Get());

    const float transparent[4] = {0.0f, 0.0f, 0.0f, 0.0f};
    e.immediate->ClearRenderTargetView(mainRtv, transparent);
    e.immediate->ClearDepthStencilView(targetSlot->dsv.Get(), D3D11_CLEAR_DEPTH, 1.0f, 0);

    D3D11_VIEWPORT vp{0.0f, 0.0f, (float)width, (float)height, 0.0f, 1.0f};
    D3D11_RECT scissor{0, 0, (LONG)width, (LONG)height};

    if (drawCount > 0 && frameUniforms && frameBytes > 0) {
        scene3dUploadDynamic(e.immediate.Get(), ctx->frameCb.Get(), frameUniforms, frameBytes);
        if (useOffset) {
            scene3dUploadDynamic(e.immediate.Get(), ctx->drawCb.Get(), drawUniforms, drawBytes);
            scene3dUploadDynamic(e.immediate.Get(), ctx->brushCb.Get(), brushUniforms, brushBytes);
        }

        e.immediate->OMSetRenderTargets(1, &mainRtv, targetSlot->dsv.Get());
        e.immediate->RSSetViewports(1, &vp);
        e.immediate->RSSetScissorRects(1, &scissor);
        e.immediate->IASetInputLayout(ctx->inputLayout.Get());
        e.immediate->IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        e.immediate->VSSetShader(ctx->vsMain.Get(), nullptr, 0);
        ID3D11Buffer* frameBuf = ctx->frameCb.Get();
        e.immediate->VSSetConstantBuffers(0, 1, &frameBuf);
        e.immediate->PSSetConstantBuffers(0, 1, &frameBuf);
        ID3D11SamplerState* sampler = ctx->brushSampler.Get();
        e.immediate->PSSetSamplers(0, 1, &sampler);

        uint32_t curBrush = UINT32_MAX;
        uint32_t curBlend = UINT32_MAX;
        uint32_t curDepth = UINT32_MAX;
        uint32_t curFace = UINT32_MAX;
        ID3D11ShaderResourceView* curSrv = nullptr;

        for (size_t i = 0; i < drawCount; ++i) {
            const auto& d = draws[i];
            auto* mesh = static_cast<Scene3DMesh*>(d.mesh);
            if (!mesh || mesh->generation != ctx->generation || d.index_count == 0) continue;

            if (curBrush != d.brush) {
                ID3D11PixelShader* ps = ctx->psSolid.Get();
                if (d.brush == 1) ps = ctx->psGradient.Get();
                else if (d.brush == 2) ps = ctx->psGradientTexture.Get();
                else if (d.brush == 3) ps = ctx->psImage.Get();
                e.immediate->PSSetShader(ps, nullptr, 0);
                curBrush = d.brush;
            }
            if (curBlend != d.blend) {
                e.immediate->OMSetBlendState(
                    d.blend == 1 ? ctx->blendAdditive.Get() : ctx->blendSourceOver.Get(),
                    nullptr,
                    0xFFFFFFFFu
                );
                curBlend = d.blend;
            }
            if (curDepth != d.depth_write) {
                e.immediate->OMSetDepthStencilState(
                    d.depth_write ? ctx->depthWrite.Get() : ctx->depthTest.Get(), 0);
                curDepth = d.depth_write;
            }
            if (curFace != d.face) {
                ID3D11RasterizerState* rs = nullptr;
                if (sampleCount > 1) {
                    rs = (d.face == 0) ? ctx->rasterBackAA.Get() : ctx->rasterFrontAA.Get();
                } else {
                    rs = (d.face == 0) ? ctx->rasterBackAliased.Get() : ctx->rasterFrontAliased.Get();
                }
                e.immediate->RSSetState(rs);
                curFace = d.face;
            }

            if (useOffset) {
                ID3D11Buffer* drawBuf = ctx->drawCb.Get();
                ID3D11Buffer* brushBuf = ctx->brushCb.Get();
                UINT drawFirst = (UINT)((d.draw_index * drawStride) / 16u);
                UINT drawNum = (UINT)(drawStride / 16u);
                UINT brushFirst = (UINT)((d.draw_index * brushStride) / 16u);
                UINT brushNum = (UINT)(brushStride / 16u);
                context1->VSSetConstantBuffers1(1, 1, &drawBuf, &drawFirst, &drawNum);
                context1->PSSetConstantBuffers1(1, 1, &drawBuf, &drawFirst, &drawNum);
                context1->PSSetConstantBuffers1(2, 1, &brushBuf, &brushFirst, &brushNum);
            } else {
                scene3dUploadDynamic(
                    e.immediate.Get(), ctx->drawCb.Get(),
                    drawUniforms + (size_t)d.draw_index * drawStride, drawStride);
                scene3dUploadDynamic(
                    e.immediate.Get(), ctx->brushCb.Get(),
                    brushUniforms + (size_t)d.draw_index * brushStride, brushStride);
                ID3D11Buffer* drawBuf = ctx->drawCb.Get();
                ID3D11Buffer* brushBuf = ctx->brushCb.Get();
                e.immediate->VSSetConstantBuffers(1, 1, &drawBuf);
                e.immediate->PSSetConstantBuffers(1, 1, &drawBuf);
                e.immediate->PSSetConstantBuffers(2, 1, &brushBuf);
            }

            if (d.brush == 2 || d.brush == 3) {
                auto* tex = static_cast<Scene3DTexture*>(d.texture);
                ID3D11ShaderResourceView* srv = (tex && tex->generation == ctx->generation)
                    ? tex->srv.Get()
                    : ctx->emptyTextureSrv.Get();
                if (srv != curSrv) {
                    e.immediate->PSSetShaderResources(0, 1, &srv);
                    curSrv = srv;
                }
            }

            ID3D11Buffer* vb = mesh->vertexBuffer.Get();
            UINT stride = 32;
            UINT offset = 0;
            e.immediate->IASetVertexBuffers(0, 1, &vb, &stride, &offset);
            e.immediate->IASetIndexBuffer(mesh->indexBuffer.Get(), DXGI_FORMAT_R32_UINT, 0);
            e.immediate->DrawIndexed(d.index_count, 0, 0);
        }

        e.immediate->OMSetRenderTargets(0, nullptr, nullptr);
        ID3D11ShaderResourceView* nullSrv[2] = {nullptr, nullptr};
        e.immediate->PSSetShaderResources(0, 2, nullSrv);
    }

    if (sampleCount > 1) {
        ID3D11Resource* resolveDst = additive ? targetSlot->resolvedColor.Get() : out->texture.Get();
        e.immediate->ResolveSubresource(resolveDst, 0, targetSlot->msaaColor.Get(), 0, DXGI_FORMAT_R8G8B8A8_UNORM);
    }

    if (additive) {
        e.immediate->ClearRenderTargetView(out->rtv.Get(), transparent);
        ID3D11RenderTargetView* outRtv = out->rtv.Get();
        e.immediate->OMSetRenderTargets(1, &outRtv, nullptr);
        e.immediate->OMSetBlendState(ctx->blendReplace.Get(), nullptr, 0xFFFFFFFFu);
        e.immediate->OMSetDepthStencilState(ctx->depthDisabled.Get(), 0);
        e.immediate->RSSetState(ctx->rasterResolve.Get());
        e.immediate->RSSetViewports(1, &vp);
        e.immediate->RSSetScissorRects(1, &scissor);
        e.immediate->IASetInputLayout(nullptr);
        e.immediate->IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        e.immediate->VSSetShader(ctx->vsResolve.Get(), nullptr, 0);
        e.immediate->PSSetShader(ctx->psResolve.Get(), nullptr, 0);
        ID3D11ShaderResourceView* resolvedSrv = targetSlot->resolvedSrv.Get();
        e.immediate->PSSetShaderResources(1, 1, &resolvedSrv);
        e.immediate->Draw(3, 0);
        e.immediate->OMSetRenderTargets(0, nullptr, nullptr);
        ID3D11ShaderResourceView* nullResolved = nullptr;
        e.immediate->PSSetShaderResources(1, 1, &nullResolved);
    }

    context1->SwapDeviceContextState(previous.Get(), nullptr);
    restore.prev.Reset();

    if (outTargetsCreated) *outTargetsCreated = targetsCreated;
    if (outBuffersCreated) *outBuffersCreated = buffersCreated;
    return 1;
} catch (const std::exception& ex) {
    ++statistics[8];
    fprintf(stderr, "Direct2D scene3d render: %s\n", ex.what());
    return 0;
}

API void d2_scene3d_draw_output(
    Ptr targetSurface,
    Ptr rawOutput,
    double sx, double sy, double sw, double sh,
    double dx, double dy, double dw, double dh,
    double alpha
) try {
    std::lock_guard<std::recursive_mutex> nativeGuard(nativeMutex);
    auto* out = static_cast<Scene3DOutput*>(rawOutput);
    auto& e = engine();
    if (!out || out->generation != e.generation || !targetSurface) return;
    auto& s = surface(targetSurface);
    if (s.generation != e.generation) return;
    ++statistics[2];
    auto& f = s.frame();
    ComPtr<IDXGISurface> dxgi;
    check(out->texture.As(&dxgi));
    ComPtr<ID2D1Bitmap1> bitmap;
    auto properties = BitmapProperties1(
        D2D1_BITMAP_OPTIONS_NONE,
        PixelFormat(DXGI_FORMAT_R8G8B8A8_UNORM, D2D1_ALPHA_MODE_PREMULTIPLIED)
    );
    check(f.dc->CreateBitmapFromDxgiSurface(dxgi.Get(), &properties, &bitmap));
    auto src = RectF((float)sx, (float)sy, (float)(sx + sw), (float)(sy + sh));
    auto dst = RectF((float)dx, (float)dy, (float)(dx + dw), (float)(dy + dh));
    f.dc->DrawBitmap(bitmap.Get(), dst, (float)alpha, D2D1_INTERPOLATION_MODE_LINEAR, &src);
} CATCH_VOID
