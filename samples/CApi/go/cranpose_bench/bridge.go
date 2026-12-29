package main

/*
#include <stdint.h>
#include "ferroui.h"
extern FerroStatus goBarRender(void *data, FerroHandle obj, int64_t ctx);
extern FerroStatus goSparkRender(void *data, FerroHandle obj, int64_t ctx);
extern FerroStatus goChartsRender(void *data, FerroHandle obj, int64_t ctx);

static inline void *barRenderPtr(void) { return (void *)goBarRender; }
static inline void *sparkRenderPtr(void) { return (void *)goSparkRender; }
static inline void *chartsRenderPtr(void) { return (void *)goChartsRender; }
static inline void *idxToPtr(uintptr_t i) { return (void *)i; }
static inline uintptr_t ptrToIdx(void *p) { return (uintptr_t)p; }
*/
import "C"
import "unsafe"

func barRenderFnPtr() unsafe.Pointer    { return C.barRenderPtr() }
func sparkRenderFnPtr() unsafe.Pointer  { return C.sparkRenderPtr() }
func chartsRenderFnPtr() unsafe.Pointer { return C.chartsRenderPtr() }
func indexToDataPtr(i int) unsafe.Pointer {
	return C.idxToPtr(C.uintptr_t(i + 1))
}
func dataPtrToIndex(p unsafe.Pointer) int {
	return int(C.ptrToIdx(p)) - 1
}
