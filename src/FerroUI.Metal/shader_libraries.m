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

// The pipelines a program made are kept in archives: files that Metal makes a pipeline from without compiling it. An
// opened archive is only read. Metal could add to it, but writes all of it once more with each pipeline that is added,
// so that the file grows with every start, or fails to write it (macOS 26). So the pipelines a start does not find go
// into an archive of their own, which the next start opens beside the others.

// So many files, and so many bytes in all of them, are opened. Where there is more, none is, and the pipelines of the
// process take the place of all: an archive never gives a pipeline up that the program does not have any more. All
// pipelines of Graphite take about one megabyte.
#define MOST_ARCHIVES 8
static const off_t LARGEST_ARCHIVES = 4 << 20;

// The file of the archive `index`: that of `url`, and "<name>.1.metallib" and so on beside it.
static NSURL* archive_url(NSURL* url, int index) {
    return index == 0 ? url
                      : [[url.URLByDeletingPathExtension URLByAppendingPathExtension:@(index).stringValue]
                            URLByAppendingPathExtension:url.pathExtension];
}

// The kept pipelines of a device.
API_AVAILABLE(macos(11.0), ios(14.0))
@interface FerroUIKeptPipelines : NSObject {
@public
    // The archives of earlier starts, in which a pipeline is looked for.
    NSArray<id<MTLBinaryArchive>>* opened;
    id<MTLDevice> device;
    NSURL* url;
    // The rest belongs to `binary_archive_queue`: the archive of this start, what is in it, and where it is written.
    id<MTLBinaryArchive> added;
    NSMutableSet* added_descriptors;
    int added_index;
    bool is_waiting;
    bool is_written;
    bool has_failed;
}
@end

@implementation FerroUIKeptPipelines
- (instancetype)initWithDevice:(id<MTLDevice>)of_device {
    self = [super init];
    device = of_device;
    url = binary_archive_url_for(device);
    added_descriptors = [NSMutableSet set];
    NSMutableArray<id<MTLBinaryArchive>>* archives = [NSMutableArray array];
    off_t size = 0;
    int count = 0;
    struct stat file;
    while (url != nil && count < MOST_ARCHIVES && stat(archive_url(url, count).fileSystemRepresentation, &file) == 0) {
        size += file.st_size;
        count++;
    }
    if (count < MOST_ARCHIVES && size <= LARGEST_ARCHIVES) {
        MTLBinaryArchiveDescriptor* descriptor = [MTLBinaryArchiveDescriptor new];
        for (int index = 0; index < count; index++) {
            descriptor.url = archive_url(url, index);
            NSError* error = nil;
            id<MTLBinaryArchive> archive = [device newBinaryArchiveWithDescriptor:descriptor error:&error];
            if (archive == nil) {
                // Its place is taken, and those after it are found again when it is.
                break;
            }
            [archives addObject:archive];
        }
        added_index = (int)archives.count;
    }
    opened = archives;
    return self;
}
@end

static FerroUIKeptPipelines* kept_pipelines(id<MTLDevice> device) API_AVAILABLE(macos(11.0), ios(14.0)) {
    static os_unfair_lock lock = OS_UNFAIR_LOCK_INIT;
    static FerroUIKeptPipelines* kept = nil;
    if (binary_archive_disabled()) {
        return nil;
    }
    os_unfair_lock_lock(&lock);
    if (kept == nil || kept->device.registryID != device.registryID) {
        kept = [[FerroUIKeptPipelines alloc] initWithDevice:device];
    }
    FerroUIKeptPipelines* result = kept;
    os_unfair_lock_unlock(&lock);
    return result;
}

// Removes what nobody opens again from the folder of the archives, which is ours alone: the archives that `kept` did
// not open and that its first one takes the place of, those of another version of the system, and what a process left
// behind that ended while Metal wrote an archive, which it does to a file named by a UUID beside it. The last two only
// when they are older than a day: another process may write one now.
static void remove_leftovers(FerroUIKeptPipelines* kept) API_AVAILABLE(macos(11.0), ios(14.0)) {
    NSFileManager* files = [NSFileManager defaultManager];
    NSMutableSet<NSString*>* ours = [NSMutableSet set];
    for (int index = 0; index < MOST_ARCHIVES; index++) {
        NSURL* file = archive_url(kept->url, index);
        if (kept->added_index == 0 && index > 0) {
            [files removeItemAtURL:file error:nil];
        }
        [ours addObject:file.lastPathComponent];
    }
    NSString* name = kept->url.lastPathComponent;
    NSString* kind = [name substringToIndex:[name rangeOfString:@"-" options:NSBackwardsSearch].location + 1];
    NSArray<NSURL*>* all = [files contentsOfDirectoryAtURL:[kept->url URLByDeletingLastPathComponent]
                                includingPropertiesForKeys:@[NSURLContentModificationDateKey]
                                                   options:0
                                                     error:nil];
    for (NSURL* file in all) {
        NSString* other = file.lastPathComponent;
        if ([ours containsObject:other] || ![other.pathExtension isEqualToString:@"metallib"]) {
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

// Keeps a pipeline that no archive had, and writes the archive a little later, with all that came until then.
// `descriptor` is a copy that nothing changes.
static void keep_pipeline(FerroUIKeptPipelines* kept, id descriptor, bool is_compute) API_AVAILABLE(macos(11.0), ios(14.0)) {
    if (kept->url == nil) {
        return;
    }
    dispatch_async(binary_archive_queue(), ^{
        // A renderer that is made again in the process makes the same pipelines again.
        if (kept->has_failed || [kept->added_descriptors containsObject:descriptor]) {
            return;
        }
        // Metal needs a place for an error: without one a write that fails ends the process.
        NSError* error = nil;
        if (kept->added == nil) {
            kept->added = [kept->device newBinaryArchiveWithDescriptor:[MTLBinaryArchiveDescriptor new] error:&error];
            kept->has_failed = kept->added == nil;
        }
        BOOL is_added = is_compute ? [kept->added addComputePipelineFunctionsWithDescriptor:descriptor error:&error]
                                   : [kept->added addRenderPipelineFunctionsWithDescriptor:descriptor error:&error];
        if (!is_added) {
            return;
        }
        [kept->added_descriptors addObject:descriptor];
        if (kept->is_waiting) {
            return;
        }
        kept->is_waiting = true;
        // The first time soon, as the process may end soon. Each write costs as much as the whole archive.
        int64_t delay = (kept->is_written ? 2000 : 400) * (int64_t)NSEC_PER_MSEC;
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, delay), binary_archive_queue(), ^{
            kept->is_waiting = false;
            NSError* error = nil;
            // What Metal writes from an archive after a failure can lack most of its pipelines.
            kept->has_failed = ![kept->added serializeToURL:archive_url(kept->url, kept->added_index) error:&error];
            if (!kept->has_failed && !kept->is_written) {
                kept->is_written = true;
                remove_leftovers(kept);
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
        FerroUIKeptPipelines* kept =
            descriptor != nil && descriptor.binaryArchives.count == 0 ? kept_pipelines((id<MTLDevice>)self) : nil;
        if (kept != nil) {
            if (kept->opened.count > 0) {
                MTLRenderPipelineDescriptor* with_archives = [descriptor copy];
                with_archives.binaryArchives = kept->opened;
                NSError* miss = nil;
                id<MTLRenderPipelineState> found =
                    [(id<MTLDevice>)self newRenderPipelineStateWithDescriptor:with_archives
                                                                      options:MTLPipelineOptionFailOnBinaryArchiveMiss
                                                                   reflection:nil
                                                                        error:&miss];
                if (found != nil) {
                    return found;
                }
            }
            id<MTLRenderPipelineState> made = fronted_render_pso_original[idx](self, _cmd, descriptor, error);
            if (made != nil) {
                keep_pipeline(kept, [descriptor copy], false);
            }
            return made;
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
        FerroUIKeptPipelines* kept =
            descriptor != nil && descriptor.binaryArchives.count == 0 ? kept_pipelines((id<MTLDevice>)self) : nil;
        if (kept != nil) {
            if (kept->opened.count > 0) {
                MTLComputePipelineDescriptor* with_archives = [descriptor copy];
                with_archives.binaryArchives = kept->opened;
                NSError* miss = nil;
                id<MTLComputePipelineState> found = fronted_compute_pso_original[idx](
                    self, _cmd, with_archives, options | MTLPipelineOptionFailOnBinaryArchiveMiss, reflection, &miss);
                if (found != nil) {
                    return found;
                }
            }
            id<MTLComputePipelineState> made =
                fronted_compute_pso_original[idx](self, _cmd, descriptor, options, reflection, error);
            if (made != nil) {
                keep_pipeline(kept, [descriptor copy], true);
            }
            return made;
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
