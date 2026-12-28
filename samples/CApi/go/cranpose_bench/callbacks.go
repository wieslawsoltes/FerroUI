package main

/*
#include <stdint.h>
#include "ferroui.h"
*/
import "C"
import (
	"unsafe"

	abicontrols "ferroui.local/ferroui/abi/controls"
	abicore "ferroui.local/ferroui/abi/core"
	abidrawing "ferroui.local/ferroui/abi/drawing"
)

type barInst struct {
	kind       int
	radius     float64
	trackBrush int64
	fillBrush  int64
	baseCents  int32
	swingCents int32
	step       int32
	phase      int32
	card       int32
	frame      int32
}

type sparkInst struct {
	card      int32
	frame     int32
	fillBrush int64
	linePen   int64
}

type chartsInst struct {
	geoms []uint64
	pens  []int64
}

var (
	barPool    []barInst
	sparkPool  []sparkInst
	chartsPool []chartsInst
)

//export goBarRender
func goBarRender(data unsafe.Pointer, obj C.FerroHandle, ctx C.int64_t) C.FerroStatus {
	idx := dataPtrToIndex(data)
	if idx < 0 || idx >= len(barPool) {
		return 0
	}
	st := &barPool[idx]
	bw, _ := abicontrols.LayoutBoundsWidth(uint64(obj))
	bh, _ := abicontrols.LayoutBoundsHeight(uint64(obj))
	if bw <= 0 || bh <= 0 {
		return 0
	}
	var share float64
	if st.kind == 0 {
		share = tickerShare(st.baseCents, st.swingCents, st.step, st.phase, st.frame)
	} else {
		share = float64(progressPermille(st.card, st.frame)) / 1000.0
	}
	rc, _ := abicontrols.DrawRect(int64(ctx), 0, 0, bw, bh, st.radius, st.radius, st.trackBrush, 0)
	if rc != 0 {
		return C.FerroStatus(rc)
	}
	fw := bw * share
	if fw > 0 {
		rc, _ = abicontrols.DrawRect(int64(ctx), 0, 0, fw, bh, st.radius, st.radius, st.fillBrush, 0)
		return C.FerroStatus(rc)
	}
	return 0
}

//export goSparkRender
func goSparkRender(data unsafe.Pointer, obj C.FerroHandle, ctx C.int64_t) C.FerroStatus {
	idx := dataPtrToIndex(data)
	if idx < 0 || idx >= len(sparkPool) {
		return 0
	}
	st := &sparkPool[idx]
	w, _ := abicontrols.LayoutBoundsWidth(uint64(obj))
	h, _ := abicontrols.LayoutBoundsHeight(uint64(obj))
	if w <= 0 || h <= 0 {
		return 0
	}
	step := w / float64(sparkPoints-1)
	ab, _ := abidrawing.PathBegin(ferroFillNonZero)
	sb, _ := abidrawing.PathBegin(ferroFillNonZero)
	if ab <= 0 || sb <= 0 {
		return 0
	}
	_, _ = abidrawing.PathFigure(ab, 0, h, true)
	for i := 0; i < sparkPoints; i++ {
		px := float64(i) * step
		py := h * (1.0 - sparkValue(st.card, int32(i), st.frame))
		_, _ = abidrawing.PathLineTo(ab, px, py)
		if i == 0 {
			_, _ = abidrawing.PathFigure(sb, px, py, false)
		} else {
			_, _ = abidrawing.PathLineTo(sb, px, py)
		}
	}
	_, _ = abidrawing.PathLineTo(ab, w, h)
	_, _ = abidrawing.PathEndFigure(ab, true)
	_, _ = abidrawing.PathEndFigure(sb, false)
	ag, _ := abidrawing.PathFinish(ab)
	sg, _ := abidrawing.PathFinish(sb)
	if ag != 0 {
		_, _ = abidrawing.DrawGeometry(int64(ctx), ag, st.fillBrush, 0)
		_, _ = abicore.Release(ag)
	}
	if sg != 0 {
		_, _ = abidrawing.DrawGeometry(int64(ctx), sg, 0, st.linePen)
		_, _ = abicore.Release(sg)
	}
	return 0
}

//export goChartsRender
func goChartsRender(data unsafe.Pointer, _ C.FerroHandle, ctx C.int64_t) C.FerroStatus {
	idx := dataPtrToIndex(data)
	if idx < 0 || idx >= len(chartsPool) {
		return 0
	}
	st := &chartsPool[idx]
	for i, g := range st.geoms {
		if g != 0 {
			_, _ = abidrawing.DrawGeometry(int64(ctx), g, 0, st.pens[i])
		}
	}
	return 0
}
