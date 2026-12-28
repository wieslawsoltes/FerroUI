// Microbenchmarks of FerroUI C ABI bindings overhead from Go (Issue #2555, Epic #2549).
package main

import (
	"fmt"
	"sort"
	"strconv"
	"time"

	"ferroui.local/ferroui"
)

const samples = 9

var sink float64

func measure(fn func(int64), iters int64) float64 {
	for i := int64(0); i < iters; i++ {
		fn(i)
	}
	res := make([]float64, samples)
	for s := 0; s < samples; s++ {
		t0 := time.Now()
		for i := int64(0); i < iters; i++ {
			fn(i)
		}
		res[s] = float64(time.Since(t0).Nanoseconds()) / float64(iters)
	}
	sort.Float64s(res)
	return res[samples/2]
}

func run(name string, fn func(int64), iters int64) {
	ns := measure(fn, iters)
	fmt.Printf("%-48s %9.1f ns/op\n", name, ns)
}

func main() {
	if err := ferroui.Init(); err != nil {
		panic(err)
	}
	textProp := ferroui.PropertyID("Text")
	fontSizeProp := ferroui.PropertyID("FontSize")
	tb, err := ferroui.NewTextBlock()
	if err != nil {
		panic(err)
	}
	defer tb.Release()
	if err := tb.SetText("Hello, World!"); err != nil {
		panic(err)
	}
	root, err := ferroui.NewBorder()
	if err != nil {
		panic(err)
	}
	defer root.Release()

	labels := make([]string, 100)
	for i := 0; i < 100; i++ {
		labels[i] = "Item " + strconv.Itoa(i)
	}
	texts := [2]string{"Hello, World!", "Clicked 1 time"}
	enc := ferroui.NewFrameEncoder()

	tbl, err := ferroui.NewSignalTable(1024)
	if err != nil {
		panic(err)
	}
	sizeSig, err := tbl.CreateF64(12.0)
	if err != nil {
		panic(err)
	}
	if _, err := sizeSig.Bind(tb, fontSizeProp); err != nil {
		panic(err)
	}
	_, _ = tbl.Apply()

	blocks := make([]ferroui.TextBlock, 100)
	sigs := make([]ferroui.Signal, 100)
	for i := 0; i < 100; i++ {
		blocks[i], _ = ferroui.NewTextBlock()
		sigs[i], _ = tbl.CreateF64(12.0)
		_, _ = sigs[i].Bind(blocks[i], fontSizeProp)
	}
	_, _ = tbl.Apply()

	fmt.Printf("call_overhead (Go): the median of %d samples\n", samples)
	run("write FontSize (double)", func(i int64) {
		v := 12.0
		if i&1 != 0 {
			v = 13.0
		}
		_ = tb.SetFontSize(v)
	}, 200000)
	run("read FontSize with a fallback", func(i int64) {
		sink = tb.FontSize()
	}, 200000)
	run("read Text (getString)", func(i int64) {
		if len(tb.Text()) > 0 {
			sink += 1
		}
	}, 100000)
	run("PropertyID(\"FontSize\")", func(i int64) {
		sink = float64(ferroui.PropertyID("FontSize"))
	}, 200000)
	run("FrameEncoder: 100 text blocks (encode only)", func(i int64) {
		enc.Reset()
		enc.Open(ferroui.TypeIDStackPanel, 0)
		for n := 0; n < 100; n++ {
			enc.Open(ferroui.TypeIDTextBlock, int64(n+1))
			if n == 0 {
				enc.Str(textProp, texts[i&1])
			} else {
				enc.Str(textProp, labels[n])
			}
			enc.Close()
		}
		enc.Close()
		sink = float64(enc.Len())
	}, 20000)
	run("frame: 100 text blocks, one changes (bytes)", func(i int64) {
		enc.Reset()
		enc.Open(ferroui.TypeIDStackPanel, 0)
		for n := 0; n < 100; n++ {
			enc.Open(ferroui.TypeIDTextBlock, int64(n+1))
			if n == 0 {
				enc.Str(textProp, texts[i&1])
			} else {
				enc.Str(textProp, labels[n])
			}
			enc.Close()
		}
		enc.Close()
		_ = enc.Commit(root)
	}, 5000)
	_ = ferroui.FrameClear(root)
	run("signal: a store and an apply (FontSize)", func(i int64) {
		v := 12.0
		if i&1 != 0 {
			v = 13.0
		}
		sizeSig.SetF64(v)
		_, _ = tbl.Apply()
	}, 200000)
	run("100 setter calls", func(i int64) {
		v := 12.0
		if i&1 != 0 {
			v = 13.0
		}
		for n := 0; n < 100; n++ {
			_ = blocks[n].SetFontSize(v)
		}
	}, 5000)
	run("signal: 100 stores and one apply", func(i int64) {
		v := 12.0
		if i&1 != 0 {
			v = 13.0
		}
		for n := 0; n < 100; n++ {
			sigs[n].SetF64(v)
		}
		_, _ = tbl.Apply()
	}, 5000)
	run("signal: a load of a watched value", func(i int64) {
		sink = sizeSig.GetF64()
	}, 500000)
	if sink < -1e300 {
		fmt.Println(sink)
	}
}
