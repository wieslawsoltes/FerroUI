// Shared ahead-of-time Metal shader library interceptor for all Metal-backed FerroUI renderers
// (Skia Graphite/Ganesh, ProGPU C++, ProGPU Rust, Vello, Metal 3D).
//
// Fronts `-[MTLDevice newLibraryWithSource:options:error:]` once per concrete device class so
// any precompiled `.metallib` registered in `ferroui_metal::shader_libraries` (`FML1`/`FML2`/`FMZ1`)
// is loaded directly via `newLibraryWithData:error:` instead of invoking Metal's helper compiler.

#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#import <dispatch/dispatch.h>
#import <objc/runtime.h>
#import <os/lock.h>

extern const uint8_t* ferroui_metal_shader_library_for(
    const uint8_t* source,
    size_t length,
    uint32_t language_version,
    bool plain_options,
    uint32_t flags,
    size_t* library_length);

typedef id<MTLLibrary> (*NewLibraryWithSource)(id, SEL, NSString*, MTLCompileOptions*, NSError**)
    __attribute__((ns_returns_retained));

#define FRONTED_CLASSES 8
static os_unfair_lock fronted_lock = OS_UNFAIR_LOCK_INIT;
static Class fronted_class[FRONTED_CLASSES];
static NewLibraryWithSource fronted_original[FRONTED_CLASSES];
static int fronted_count = 0;

static NewLibraryWithSource original_for(id device) {
    NewLibraryWithSource found = NULL;
    os_unfair_lock_lock(&fronted_lock);
    for (Class cls = object_getClass(device); cls != Nil && found == NULL; cls = class_getSuperclass(cls)) {
        for (int index = 0; index < fronted_count; index++) {
            if (fronted_class[index] == cls) {
                found = fronted_original[index];
                break;
            }
        }
    }
    os_unfair_lock_unlock(&fronted_lock);
    return found;
}

static id<MTLLibrary> library_with_source(
    id self,
    SEL _cmd,
    NSString* source,
    MTLCompileOptions* options,
    NSError** error) __attribute__((ns_returns_retained)) {
    if (source != nil) {
        const char* text = [source UTF8String];
        if (text != NULL) {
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
        }
    }
    NewLibraryWithSource original = original_for(self);
    if (original == NULL) {
        return nil;
    }
    return original(self, _cmd, source, options, error);
}

bool ferroui_metal_shader_libraries_install(void* device_pointer) {
    id device = (__bridge id)device_pointer;
    if (device == nil) {
        return false;
    }
    SEL selector = @selector(newLibraryWithSource:options:error:);
    Class owner = Nil;
    Method method = NULL;
    for (Class cls = object_getClass(device); cls != Nil; cls = class_getSuperclass(cls)) {
        unsigned int count = 0;
        Method* methods = class_copyMethodList(cls, &count);
        for (unsigned int index = 0; index < count; index++) {
            if (method_getName(methods[index]) == selector) {
                owner = cls;
                method = methods[index];
                break;
            }
        }
        free(methods);
        if (method != NULL) {
            break;
        }
    }
    if (method == NULL) {
        return false;
    }
    bool installed = false;
    os_unfair_lock_lock(&fronted_lock);
    for (int index = 0; index < fronted_count; index++) {
        if (fronted_class[index] == owner) {
            installed = true;
            break;
        }
    }
    if (!installed && fronted_count < FRONTED_CLASSES) {
        fronted_class[fronted_count] = owner;
        fronted_original[fronted_count] = (NewLibraryWithSource)method_getImplementation(method);
        fronted_count++;
        method_setImplementation(method, (IMP)library_with_source);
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
