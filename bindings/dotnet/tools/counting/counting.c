// The part of the counting library that is no jump (see build.py).
#include <dlfcn.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include TABLES
#ifdef __APPLE__
#include <malloc/malloc.h>
#include <mach/mach.h>
#else
#include <malloc.h>
#endif

__attribute__((visibility("default"))) uint64_t ferroui_counts[PLACES];
__attribute__((visibility("hidden"))) void *ferroui_targets[PLACES];
extern void *const ferroui_jumps[PLACES];
static void *s_library;

// Writes the counts at the end of a program that has no test around it: `FERROUI_COUNTING_FILE` names the file.
static void report(void) {
    const char *path = getenv("FERROUI_COUNTING_FILE");
    FILE *file = path ? fopen(path, "w") : NULL;
    if (!file) return;
    for (int place = 0; place < PLACES; place++)
        if (ferroui_counts[place]) fprintf(file, "%llu %s\n", (unsigned long long)ferroui_counts[place], NAMES[place]);
    fclose(file);
}

__attribute__((constructor)) static void load(void) {
    atexit(report);
    const char *path = getenv("FERROUI_COUNTED_LIBRARY");
    s_library = path ? dlopen(path, RTLD_NOW | RTLD_GLOBAL) : NULL;
    if (!s_library) {
        fprintf(stderr, "FERROUI_COUNTED_LIBRARY is no library: %s\n", path ? dlerror() : "not set");
        return;
    }
    for (int place = 0; place < NAMED; place++) ferroui_targets[place] = dlsym(s_library, NAMES[place]);
}

// Puts the jumps of a table before its functions.
static void *const *counted(void *const *functions, int first, int count) {
    for (int place = 0; place < count; place++) ferroui_targets[first + place] = functions[place];
    return ferroui_jumps + first;
}

// The function of the library that takes those of .NET. It comes from the table: a library linked for a package does not export it by its name.
static int32_t (*s_managed_callbacks)(const void *);

static int32_t managed_callbacks(void *const *callbacks) { return s_managed_callbacks(counted(callbacks, FIRST_CALLBACK, COUNT_CALLBACK)); }

const void *ferro_avalonia_api_table(void) {
    static struct { uint32_t version, size; void *functions[COUNT_API]; } table;
    const uint32_t *real = ((const void *(*)(void))dlsym(s_library, "ferro_avalonia_api_table"))();
    if (!real || real[1] != sizeof table) return real;
    table.version = real[0];
    table.size = real[1];
    memcpy(table.functions, counted((void *const *)(real + 2), FIRST_API, COUNT_API), sizeof table.functions);
    // .NET gives its functions through this table.
    for (int place = FIRST_API; place < FIRST_API + COUNT_API; place++)
        if (!strcmp(NAMES[place], "ManagedCallbacks") && ferroui_targets[place] != (void *)managed_callbacks) {
            s_managed_callbacks = (int32_t (*)(const void *))ferroui_targets[place];
            ferroui_targets[place] = (void *)managed_callbacks;
        }
    return &table;
}

const void *ferro_avalonia_bound(uint64_t fingerprint) {
    void *const *real = ((void *const *(*)(uint64_t))dlsym(s_library, "ferro_avalonia_bound"))(fingerprint);
    return real ? counted(real, FIRST_BOUND, COUNT_BOUND) : NULL;
}

// What was counted: names (those of .NET that FerroUI calls begin with '<') and numbers, in the same order.
const char *const *ferroui_counting_names(int32_t *count) {
    *count = PLACES;
    return NAMES;
}

const uint64_t *ferroui_counting_counts(void) { return ferroui_counts; }

void ferroui_counting_reset(void) { memset(ferroui_counts, 0, sizeof ferroui_counts); }

// The blocks the allocator of the process has given out, and their bytes: FerroUI's, with few of the run time of .NET.
void ferroui_counting_heap(uint64_t *blocks, uint64_t *bytes) {
    *blocks = *bytes = 0;
#ifdef __APPLE__
    vm_address_t *zones = NULL;
    unsigned count = 0;
    if (malloc_get_all_zones(mach_task_self(), NULL, &zones, &count) != KERN_SUCCESS) return;
    for (unsigned place = 0; place < count; place++) {
        malloc_statistics_t found;
        malloc_zone_statistics((malloc_zone_t *)zones[place], &found);
        *blocks += found.blocks_in_use;
        *bytes += found.size_in_use;
    }
#else
    struct mallinfo2 found = mallinfo2();
    *bytes = found.uordblks + found.hblkhd;
#endif
}
