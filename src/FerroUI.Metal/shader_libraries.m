// Shared ahead-of-time Metal shader library interceptor for all Metal-backed FerroUI renderers
// (Skia Graphite/Ganesh, ProGPU C++, ProGPU Rust, Vello, Metal 3D).
//
// Fronts `-[MTLDevice newLibraryWithSource:options:error:]` once per concrete device class so
// any precompiled `.metallib` registered in `ferroui_metal::shader_libraries` (`FML1`/`FML2`/`FMZ1`)
// is loaded directly via `newLibraryWithData:error:` instead of invoking Metal's helper compiler.

#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#import <TargetConditionals.h>
#import <dispatch/dispatch.h>
#import <objc/runtime.h>
#import <os/lock.h>
#import <stdlib.h>
#import <string.h>
#import <sys/stat.h>

extern const uint8_t* ferroui_metal_shader_library_for(
    const uint8_t* source,
    size_t length,
    uint32_t language_version,
    bool plain_options,
    uint32_t flags,
    size_t* library_length);

typedef id<MTLLibrary> (*NewLibraryWithSource)(id, SEL, NSString*, MTLCompileOptions*, NSError**)
    __attribute__((ns_returns_retained));
typedef void (*NewLibraryWithSourceCompletion)(id, SEL, NSString*, MTLCompileOptions*, MTLNewLibraryCompletionHandler);
typedef id<MTLRenderPipelineState> (*NewRenderPipelineState)(id, SEL, MTLRenderPipelineDescriptor*, NSError**)
    __attribute__((ns_returns_retained));
typedef id<MTLComputePipelineState> (*NewComputePipelineState)(id, SEL, MTLComputePipelineDescriptor*, MTLPipelineOption, MTLComputePipelineReflection**, NSError**)
    __attribute__((ns_returns_retained));

#define FRONTED_CLASSES 8
static os_unfair_lock fronted_lock = OS_UNFAIR_LOCK_INIT;
static Class fronted_class[FRONTED_CLASSES];
static NewLibraryWithSource fronted_original[FRONTED_CLASSES];
static NewLibraryWithSourceCompletion fronted_completion_original[FRONTED_CLASSES];
static NewRenderPipelineState fronted_render_pso_original[FRONTED_CLASSES];
static NewComputePipelineState fronted_compute_pso_original[FRONTED_CLASSES];
static int fronted_count = 0;

static bool binary_archive_disabled(void) {
#if TARGET_OS_SIMULATOR
    // Apple's iOS Simulator Metal device reports `architecture == nil`, causing
    // `-[_MTLBinaryArchive serializeToURL:error:]` to abort inside `MTLLoader`.
    return true;
#else
    const char* cache_env = getenv("FERROUI_SHADER_CACHE");
    if (cache_env != NULL && (strcmp(cache_env, "0") == 0 || strcmp(cache_env, "off") == 0 || strcmp(cache_env, "false") == 0)) {
        return true;
    }
    const char* lib_env = getenv("FERROUI_METAL_LIBRARIES");
    if (lib_env != NULL && strcmp(lib_env, "off") == 0) {
        return true;
    }
    const char* mtl_env = getenv("MTL_SHADER_CACHE_DISABLE");
    if (mtl_env != NULL && strcmp(mtl_env, "1") == 0) {
        return true;
    }
    return false;
#endif
}

static dispatch_queue_t binary_archive_queue(void) {
    static dispatch_queue_t q = nil;
    static dispatch_once_t onceToken;
    dispatch_once(&onceToken, ^{
        q = dispatch_queue_create("com.ferroui.metal.binary_archive", DISPATCH_QUEUE_SERIAL);
    });
    return q;
}

static NSURL* binary_archive_url_for(id<MTLDevice> device) {
    NSURL* dir = nil;
    const char* override_dir = getenv("FERROUI_SHADER_CACHE_DIR");
    if (override_dir != NULL && override_dir[0] != '\0') {
        dir = [[NSURL fileURLWithPath:[NSString stringWithUTF8String:override_dir] isDirectory:YES]
            URLByAppendingPathComponent:@"metal-pso"
                            isDirectory:YES];
    } else {
        NSArray<NSURL*>* caches = [[NSFileManager defaultManager] URLsForDirectory:NSCachesDirectory inDomains:NSUserDomainMask];
        NSURL* base = caches.firstObject;
        if (base == nil) {
            return nil;
        }
        NSString* arg0 = [[NSProcessInfo processInfo] arguments].firstObject;
        NSString* app_name = (arg0 != nil && arg0.length > 0) ? [arg0 lastPathComponent] : nil;
        if (app_name == nil || app_name.length == 0) {
            app_name = [[NSProcessInfo processInfo] processName];
        }
        if (app_name == nil || app_name.length == 0) {
            app_name = @"ferroui";
        }
        dir = [[base URLByAppendingPathComponent:app_name isDirectory:YES]
            URLByAppendingPathComponent:@"metal-pso"
                            isDirectory:YES];
    }
    [[NSFileManager defaultManager] createDirectoryAtURL:dir withIntermediateDirectories:YES attributes:nil error:nil];
    NSString* os_ver = [[NSProcessInfo processInfo] operatingSystemVersionString];
    NSUInteger os_hash = [os_ver hash];
    const char* renderer_env = getenv("FERROUI_RENDERER");
    NSString* renderer = (renderer_env != NULL && renderer_env[0] != '\0')
        ? [NSString stringWithUTF8String:renderer_env]
        : @"default";
    NSString* filename = [NSString stringWithFormat:@"pso-%@-%llx-%lx.metallib",
        renderer,
        (unsigned long long)device.registryID,
        (unsigned long)os_hash];
    return [dir URLByAppendingPathComponent:filename];
}

// A larger file is not opened, and one with the pipelines of the process takes its place. An archive never gives a
// pipeline up, and Metal writes more into an opened one than what is added, so the file would grow for ever, with the
// time each start takes to read it. All pipelines of Graphite take about one megabyte.
static const off_t LARGEST_ARCHIVE = 4 << 20;

// The archive of the pipelines of the device. `out_filled`: it was read from the file of an earlier process.
static id<MTLBinaryArchive> binary_archive_for(id<MTLDevice> device, NSURL** out_url, bool* out_filled) API_AVAILABLE(macos(11.0), ios(14.0)) {
    static os_unfair_lock archive_lock = OS_UNFAIR_LOCK_INIT;
    static uint64_t cached_registry_id = 0;
    static id<MTLBinaryArchive> cached_archive = nil;
    static NSURL* cached_url = nil;
    static bool cached_filled = false;
    static bool initialized = false;

    if (binary_archive_disabled()) {
        return nil;
    }
    uint64_t reg_id = device.registryID;
    os_unfair_lock_lock(&archive_lock);
    if (!initialized || cached_registry_id != reg_id) {
        initialized = true;
        cached_registry_id = reg_id;
        cached_url = binary_archive_url_for(device);
        MTLBinaryArchiveDescriptor* desc = [MTLBinaryArchiveDescriptor new];
        NSError* err = nil;
        struct stat file;
        cached_archive = nil;
        if (cached_url != nil && stat(cached_url.fileSystemRepresentation, &file) == 0 && file.st_size <= LARGEST_ARCHIVE) {
            desc.url = cached_url;
            cached_archive = [device newBinaryArchiveWithDescriptor:desc error:&err];
        }
        cached_filled = cached_archive != nil;
        if (cached_archive == nil) {
            desc.url = nil;
            err = nil;
            cached_archive = [device newBinaryArchiveWithDescriptor:desc error:&err];
        }
    }
    id<MTLBinaryArchive> result = cached_archive;
    *out_url = cached_url;
    *out_filled = cached_filled;
    os_unfair_lock_unlock(&archive_lock);
    return result;
}

// Removes what nobody opens again from the folder of the archives, which is ours alone: the archive of another version
// of the system, and what a process left behind that ended while Metal wrote an archive, which it does to a file named
// by a UUID beside it. Only what is older than a day: another process may write one now.
static void remove_leftovers(NSURL* archive) {
    NSString* name = archive.lastPathComponent;
    NSString* kind = [name substringToIndex:[name rangeOfString:@"-" options:NSBackwardsSearch].location + 1];
    NSFileManager* files = [NSFileManager defaultManager];
    NSArray<NSURL*>* all = [files contentsOfDirectoryAtURL:[archive URLByDeletingLastPathComponent]
                                includingPropertiesForKeys:@[NSURLContentModificationDateKey]
                                                   options:0
                                                     error:nil];
    for (NSURL* file in all) {
        NSString* other = file.lastPathComponent;
        if ([other isEqualToString:name] || ![other.pathExtension isEqualToString:@"metallib"]) {
            continue;
        }
        NSDate* written = nil;
        bool is_left = [other hasPrefix:kind] || [[NSUUID alloc] initWithUUIDString:other.stringByDeletingPathExtension] != nil;
        if (is_left && [file getResourceValue:&written forKey:NSURLContentModificationDateKey error:nil]
            && written.timeIntervalSinceNow < -24.0 * 60.0 * 60.0) {
            [files removeItemAtURL:file error:nil];
        }
    }
}

// Adds a pipeline that was not in the archive, and writes the archive a little later, with all that came until then.
static void add_to_archive(id<MTLBinaryArchive> archive, NSURL* url, BOOL (^add)(void)) API_AVAILABLE(macos(11.0), ios(14.0)) {
    // Only the queue, which does one thing at a time, reads and writes these.
    static bool is_waiting = false;
    static bool is_written = false;
    static bool has_failed = false;
    dispatch_async(binary_archive_queue(), ^{
        if (has_failed || !add() || url == nil || is_waiting) {
            return;
        }
        is_waiting = true;
        // The first time soon, as the process may end soon. Each write costs as much as the whole archive.
        int64_t delay = (is_written ? 2000 : 400) * (int64_t)NSEC_PER_MSEC;
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, delay), binary_archive_queue(), ^{
            is_waiting = false;
            // What Metal writes from an archive after a failure can lack most of its pipelines.
            has_failed = ![archive serializeToURL:url error:nil];
            if (!has_failed && !is_written) {
                is_written = true;
                remove_leftovers(url);
            }
        });
    });
}

static int fronted_index_for(id device) {
    int found = -1;
    os_unfair_lock_lock(&fronted_lock);
    for (Class cls = object_getClass(device); cls != Nil && found < 0; cls = class_getSuperclass(cls)) {
        for (int index = 0; index < fronted_count; index++) {
            if (fronted_class[index] == cls) {
                found = index;
                break;
            }
        }
    }
    os_unfair_lock_unlock(&fronted_lock);
    return found;
}

static id<MTLLibrary> lookup_aot_library(id self, NSString* source, MTLCompileOptions* options) __attribute__((ns_returns_retained)) {
    if (source == nil) {
        return nil;
    }
    const char* text = [source UTF8String];
    if (text == NULL) {
        return nil;
    }
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
    bool plain = options == nil || (options.preprocessorMacros.count == 0 && options.fastMathEnabled);
#pragma clang diagnostic pop
    uint32_t version = options == nil ? 0U : (uint32_t)options.languageVersion;
    uint32_t flags = 0U;
    if (options != nil) {
        if (@available(macOS 11.0, iOS 14.0, *)) {
            if (options.preserveInvariance) {
                flags |= 1U;
            }
        }
    }
    size_t length = 0;
    const uint8_t* bytes = ferroui_metal_shader_library_for(
        (const uint8_t*)text,
        strlen(text),
        version,
        plain,
        flags,
        &length);
    if (bytes != NULL && length > 0) {
        // Tables live for the lifetime of the process: zero copy, zero free.
        dispatch_data_t data = dispatch_data_create(
            bytes,
            length,
            dispatch_get_global_queue(QOS_CLASS_UTILITY, 0),
            ^{});
        NSError* load_error = nil;
        id<MTLLibrary> library = [(id<MTLDevice>)self newLibraryWithData:data error:&load_error];
        if (library != nil) {
            return library;
        }
    }
    return nil;
}

static id<MTLLibrary> library_with_source(
    id self,
    SEL _cmd,
    NSString* source,
    MTLCompileOptions* options,
    NSError** error) __attribute__((ns_returns_retained)) {
    id<MTLLibrary> library = lookup_aot_library(self, source, options);
    if (library != nil) {
        return library;
    }
    int idx = fronted_index_for(self);
    if (idx < 0 || fronted_original[idx] == NULL) {
        return nil;
    }
    return fronted_original[idx](self, _cmd, source, options, error);
}

static void library_with_source_completion(
    id self,
    SEL _cmd,
    NSString* source,
    MTLCompileOptions* options,
    MTLNewLibraryCompletionHandler completionHandler) {
    id<MTLLibrary> library = lookup_aot_library(self, source, options);
    if (library != nil) {
        if (completionHandler != nil) {
            completionHandler(library, nil);
        }
        return;
    }
    int idx = fronted_index_for(self);
    if (idx >= 0 && fronted_completion_original[idx] != NULL) {
        fronted_completion_original[idx](self, _cmd, source, options, completionHandler);
    }
}

static id<MTLRenderPipelineState> render_pso_with_descriptor(
    id self,
    SEL _cmd,
    MTLRenderPipelineDescriptor* descriptor,
    NSError** error) __attribute__((ns_returns_retained)) {
    int idx = fronted_index_for(self);
    if (idx < 0 || fronted_render_pso_original[idx] == NULL) {
        return nil;
    }
    if (@available(macOS 11.0, iOS 14.0, *)) {
        if (descriptor != nil && descriptor.binaryArchives.count == 0) {
            NSURL* url = nil;
            bool filled = false;
            id<MTLBinaryArchive> archive = binary_archive_for((id<MTLDevice>)self, &url, &filled);
            if (archive != nil) {
                MTLRenderPipelineDescriptor* descCopy = [descriptor copy];
                descCopy.binaryArchives = @[archive];
                // What the archive has is not added again: with each addition Metal writes all of it once more.
                id<MTLRenderPipelineState> pso = !filled ? nil : [(id<MTLDevice>)self newRenderPipelineStateWithDescriptor:descCopy
                                                                              options:MTLPipelineOptionFailOnBinaryArchiveMiss
                                                                           reflection:nil
                                                                                error:nil];
                if (pso != nil) {
                    return pso;
                }
                pso = fronted_render_pso_original[idx](self, _cmd, descCopy, error);
                if (pso != nil) {
                    MTLRenderPipelineDescriptor* bgCopy = [descriptor copy];
                    add_to_archive(archive, url, ^{
                        return [archive addRenderPipelineFunctionsWithDescriptor:bgCopy error:nil];
                    });
                }
                return pso;
            }
        }
    }
    return fronted_render_pso_original[idx](self, _cmd, descriptor, error);
}

static id<MTLComputePipelineState> compute_pso_with_descriptor(
    id self,
    SEL _cmd,
    MTLComputePipelineDescriptor* descriptor,
    MTLPipelineOption options,
    MTLComputePipelineReflection** reflection,
    NSError** error) __attribute__((ns_returns_retained)) {
    int idx = fronted_index_for(self);
    if (idx < 0 || fronted_compute_pso_original[idx] == NULL) {
        return nil;
    }
    if (@available(macOS 11.0, iOS 14.0, *)) {
        if (descriptor != nil && descriptor.binaryArchives.count == 0) {
            NSURL* url = nil;
            bool filled = false;
            id<MTLBinaryArchive> archive = binary_archive_for((id<MTLDevice>)self, &url, &filled);
            if (archive != nil) {
                MTLComputePipelineDescriptor* descCopy = [descriptor copy];
                descCopy.binaryArchives = @[archive];
                MTLPipelineOption only_kept = options | MTLPipelineOptionFailOnBinaryArchiveMiss;
                id<MTLComputePipelineState> pso =
                    !filled ? nil : fronted_compute_pso_original[idx](self, _cmd, descCopy, only_kept, reflection, NULL);
                if (pso != nil) {
                    return pso;
                }
                pso = fronted_compute_pso_original[idx](self, _cmd, descCopy, options, reflection, error);
                if (pso != nil) {
                    MTLComputePipelineDescriptor* bgCopy = [descriptor copy];
                    add_to_archive(archive, url, ^{
                        return [archive addComputePipelineFunctionsWithDescriptor:bgCopy error:nil];
                    });
                }
                return pso;
            }
        }
    }
    return fronted_compute_pso_original[idx](self, _cmd, descriptor, options, reflection, error);
}

#if TARGET_OS_SIMULATOR
// Apple's iOS Simulator `MTLSimDevice` advertises `newIndirectCommandBufferWithDescriptor:...`
// via `respondsToSelector:` but unconditionally aborts (`not supported in the simulator`) when
// called (for example by `wgpu-hal 31`'s startup ICB probe). Return `nil` per Metal's documented
// contract so callers cleanly fall back to direct draw encoding.
static id<MTLIndirectCommandBuffer> simulator_no_icb(
    id self,
    SEL _cmd,
    MTLIndirectCommandBufferDescriptor* descriptor,
    NSUInteger maxCommandCount,
    MTLResourceOptions options) __attribute__((ns_returns_retained)) {
    (void)self;
    (void)_cmd;
    (void)descriptor;
    (void)maxCommandCount;
    (void)options;
    return nil;
}
#endif

static Method find_method_on_hierarchy(id device, SEL selector, Class* out_owner) {
    for (Class cls = object_getClass(device); cls != Nil; cls = class_getSuperclass(cls)) {
        unsigned int count = 0;
        Method* methods = class_copyMethodList(cls, &count);
        Method found = NULL;
        for (unsigned int index = 0; index < count; index++) {
            if (method_getName(methods[index]) == selector) {
                found = methods[index];
                if (out_owner != NULL) {
                    *out_owner = cls;
                }
                break;
            }
        }
        free(methods);
        if (found != NULL) {
            return found;
        }
    }
    return NULL;
}

bool ferroui_metal_shader_libraries_install(void* device_pointer) {
    id device = (__bridge id)device_pointer;
    if (device == nil) {
        return false;
    }
    Class owner = Nil;
    Method method = find_method_on_hierarchy(device, @selector(newLibraryWithSource:options:error:), &owner);
    if (method == NULL) {
        return false;
    }
    Method comp_method = find_method_on_hierarchy(device, @selector(newLibraryWithSource:options:completionHandler:), NULL);
    Method rpso_method = find_method_on_hierarchy(device, @selector(newRenderPipelineStateWithDescriptor:error:), NULL);
    Method cpso_method = find_method_on_hierarchy(
        device, @selector(newComputePipelineStateWithDescriptor:options:reflection:error:), NULL);

    bool installed = false;
    os_unfair_lock_lock(&fronted_lock);
    for (int index = 0; index < fronted_count; index++) {
        if (fronted_class[index] == owner) {
            installed = true;
            break;
        }
    }
    if (!installed && fronted_count < FRONTED_CLASSES) {
        int slot = fronted_count++;
        fronted_class[slot] = owner;
        fronted_original[slot] = (NewLibraryWithSource)method_getImplementation(method);
        method_setImplementation(method, (IMP)library_with_source);
        if (comp_method != NULL) {
            fronted_completion_original[slot] = (NewLibraryWithSourceCompletion)method_getImplementation(comp_method);
            method_setImplementation(comp_method, (IMP)library_with_source_completion);
        }
        if (rpso_method != NULL) {
            fronted_render_pso_original[slot] = (NewRenderPipelineState)method_getImplementation(rpso_method);
            method_setImplementation(rpso_method, (IMP)render_pso_with_descriptor);
        }
        if (cpso_method != NULL) {
            fronted_compute_pso_original[slot] = (NewComputePipelineState)method_getImplementation(cpso_method);
            method_setImplementation(cpso_method, (IMP)compute_pso_with_descriptor);
        }
#if TARGET_OS_SIMULATOR
        Method icb_method = find_method_on_hierarchy(
            device, @selector(newIndirectCommandBufferWithDescriptor:maxCommandCount:options:), NULL);
        if (icb_method != NULL) {
            method_setImplementation(icb_method, (IMP)simulator_no_icb);
        }
#endif
        installed = true;
    }
    os_unfair_lock_unlock(&fronted_lock);
    return installed;
}

bool ferroui_metal_shader_libraries_install_default(void) {
    id<MTLDevice> device = MTLCreateSystemDefaultDevice();
    if (device == nil) {
        return false;
    }
    return ferroui_metal_shader_libraries_install((__bridge void*)device);
}
