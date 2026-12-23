// The tests of the Go bindings over the library (no window, no display):
//
//	make -C samples/CApi test-go CARGO_FLAGS="--no-default-features --features type-tables"
package main

import (
	"errors"
	"fmt"
	"os"
	"strings"

	"ferroui.local/ferroui"
	abiconst "ferroui.local/ferroui/abi/constants"
	abicore "ferroui.local/ferroui/abi/core"
	abiops "ferroui.local/ferroui/abi/operations"
)

var checks int

func check(condition bool, what string) {
	checks++
	if !condition {
		fmt.Fprintln(os.Stderr, "failed:", what)
		os.Exit(1)
	}
}

func must[T any](value T, err error) T {
	if err != nil {
		fmt.Fprintln(os.Stderr, "unexpected:", err)
		os.Exit(1)
	}
	return value
}

func ok(err error) {
	if err != nil {
		fmt.Fprintln(os.Stderr, "unexpected:", err)
		os.Exit(1)
	}
}

func testValues() {
	text := must(ferroui.NewTextBlock())
	defer text.Release()
	ok(text.SetText("Hello"))
	ok(text.SetFontSize(20))
	ok(text.SetOpacity(0.5))
	ok(text.SetIsVisible(false))
	check(text.Text() == "Hello", "text")
	check(text.FontSize() == 20, "font size")
	check(text.Opacity() == 0.5, "a property of a base")
	check(!text.IsVisible(), "a boolean")

	longer := strings.Repeat("x", 500)
	ok(text.SetText(longer))
	check(text.Text() == longer, "a text longer than the first buffer")
	ok(text.SetText("Zażółć"))
	check(text.Text() == "Zażółć", "UTF-8")
	ok(text.SetText(""))
	check(text.Text() == "", "an empty text")

	button := must(ferroui.NewButton())
	defer button.Release()
	ok(button.SetHorizontalAlignment(ferroui.HorizontalAlignmentCenter))
	check(button.HorizontalAlignment() == ferroui.HorizontalAlignmentCenter, "an enumeration")
}

func testContentAndChildren() {
	button := must(ferroui.NewButton())
	defer button.Release()
	ok(button.SetContent("Click me"))
	check(button.Content() == "Click me", "content as text")

	inner := must(ferroui.NewTextBlock())
	defer inner.Release()
	ok(button.SetContentObject(inner))
	held := button.ContentObject()
	check(held.Handle() == inner.Handle(), "content as an object")
	ok(held.Release())

	panel := must(ferroui.NewStackPanel())
	defer panel.Release()
	child := must(ferroui.NewBorder())
	defer child.Release()
	ok(panel.SetSpacing(4))
	ok(panel.AddChild(child))
	ok(panel.RemoveChild(child))
}

func testAttachedProperties() {
	grid := must(ferroui.NewGrid())
	defer grid.Release()
	child := must(ferroui.NewBorder())
	defer child.Release()
	ok(grid.AddChild(child))
	ok(ferroui.GridSetRow(child, 2))
	ok(ferroui.GridSetColumn(child, 1))
	check(ferroui.GridRow(child) == 2, "attached row")
	check(ferroui.GridColumn(child) == 1, "attached column")
}

func testWrappers() {
	border := must(ferroui.NewBorder())
	defer border.Release()
	ok(border.SetWidth(10))
	control := ferroui.As[ferroui.Control](border)
	check(control.Handle() == border.Handle(), "the same handle")
	check(control.Width() == 10, "through another wrapper")
}

func testEvents() {
	button := must(ferroui.NewButton())
	defer button.Release()
	click := ferroui.EventID("Click")
	clicks := 0
	must(button.OnClick(func(sender ferroui.Button) {
		clicks++
		ok(sender.SetContent("Clicked"))
	}))
	ok(ferroui.Raise(button, click))
	check(clicks == 1, "the handler ran")
	check(button.Content() == "Clicked", "with its sender")

	counted := 0
	subscription := must(button.OnClick(func(ferroui.Button) { counted++ }))
	ok(ferroui.Raise(button, click))
	check(counted == 1, "a second handler")
	ok(subscription.Stop())
	ok(ferroui.Raise(button, click))
	check(counted == 1, "stopped")
	check(clicks == 3, "the first one still runs")

	// A panic in a handler stops at the boundary of the C ABI.
	must(button.OnClick(func(ferroui.Button) { panic("from the handler") }))
	ok(ferroui.Raise(button, click))
	check(clicks == 4, "after a panic")
}

func testErrors() {
	border := must(ferroui.NewBorder())
	defer border.Release()
	// `Text` is not a property of a border.
	err := ferroui.As[ferroui.TextBlock](border).SetText("no")
	var failure *ferroui.Error
	check(errors.As(err, &failure), "a typed error")
	check(strings.Contains(failure.Message, "Text"), "with the message of the library")
}

// Bitmaps belong to the renderer of an application: without one (these tests) they fail with their
// status, never crash; with one, the whole shared-buffer pattern (docs/c-abi.md, section 32).
func testImages() {
	var failure *ferroui.Error
	bitmap, err := ferroui.NewBitmap(8, 8, ferroui.PixelBGRA8888, ferroui.AlphaPremul)
	if err != nil {
		check(errors.As(err, &failure) && failure.Status == -12, "a bitmap needs a renderer")
	} else {
		lock := must(ferroui.LockBuffer(bitmap, ferroui.BufferWrite))
		check(lock.Width == 8 && lock.Stride >= 32, "the memory of a lock")
		lock.Memory[0] = 7
		ok(lock.Release())
		check(must(bitmap.Generation()) == 2, "a release after a write raises the generation")
		pixel := make([]byte, 4)
		ok(bitmap.ReadPixels(0, 0, 1, 1, pixel, 4))
		check(pixel[0] == 7, "read back")
		ok(bitmap.Release())
	}
	button := must(ferroui.NewButton())
	defer button.Release()
	_, err = ferroui.LockBuffer(button, ferroui.BufferRead)
	check(errors.As(err, &failure) && failure.Status == -12, "a button has no memory to lock")
}

// The data of the event being handled, from a handler (docs/c-abi.md, section 34).
func testEventData() {
	button := must(ferroui.NewButton())
	defer button.Release()
	handled, fromSource := -1.0, false
	must(button.OnClick(func(sender ferroui.Button) {
		handled = ferroui.EventValue(ferroui.EventHandled)
		source := ferroui.EventSource()
		fromSource = source.Handle() == sender.Handle()
		ok(source.Release())
		ok(ferroui.EventSetHandled(true))
	}))
	ok(ferroui.Raise(button, ferroui.EventID("Click")))
	check(handled == 0 && fromSource, "the data of the event from a handler")
	value := ferroui.EventValue(ferroui.EventKey)
	check(value != value, "no event outside a handler")
}

// An animation on the manual clock (docs/c-abi.md, section 36).
func testAnimations() {
	ok(ferroui.AnimationClockManual(true))
	text := must(ferroui.NewTextBlock())
	defer text.Release()
	opacity := ferroui.PropertyID("Opacity")
	fade := must(ferroui.NewKeyFrameAnimation(1))
	defer fade.Release()
	ok(fade.KeyFrame(0, opacity, 0))
	ok(fade.KeyFrame(1, opacity, 1))
	ok(fade.SetEasing("LinearEasing"))
	run := must(fade.Start(text))
	ok(ferroui.AnimationClockAdvance(0))
	ok(ferroui.AnimationClockAdvance(0.5))
	check(text.Opacity() > 0.49 && text.Opacity() < 0.51, "an animation on the manual clock")
	ok(run.Stop())
	check(text.Opacity() == 1, "a stopped run gives the value back")
	ok(ferroui.AnimationClockManual(false))
}

func testModelV2AndTrimmed(trimmed bool) {
	check(ferroui.FERRO_CONTROLS_CLICK_MODE_RELEASE == 0 && ferroui.FERRO_CONTROLS_CLICK_MODE_PRESS == 1, "model v2 constants")
	check(ferroui.HasSymbol("ferro_init"), "core symbol present")
	check(!ferroui.HasSymbol("ferro_nonexistent_symbol_for_trimmed_test"), "unknown symbol absent")

	if trimmed {
		check(!ferroui.HasSymbol("ferro_operation_new"), "trimmed library omits operations")
	}

	if ferroui.HasSymbol("ferro_operation_new") {
		op := must(ferroui.NewOperation())
		defer op.Release()
		check(must(op.Status()) == ferroui.StatusPending, "operation starts pending")
		ok(op.SetProgress(0.5))
		p := must(op.Progress())
		check(p > 0.49 && p < 0.51, "operation progress round-trip")
		ok(op.SetValue(42))
		ok(op.Complete(ferroui.StatusOk, ""))
		check(must(op.Status()) == ferroui.StatusOk, "operation completed")
		check(must(op.Value()) == 42, "operation value round-trip")
	} else {
		_, err := ferroui.NewOperation()
		var failure *ferroui.Error
		check(errors.As(err, &failure) && failure.Status == ferroui.StatusNotSupported && strings.Contains(failure.Message, "ferroui.json"),
			"trimmed library reports FERRO_NOT_SUPPORTED naming ferroui.json")
	}

	emptySlice := ferroui.NewSliceView[float32](nil, 0, 4, 0)
	check(len(emptySlice.Slice()) == 0, "SliceView Go slice")
	ok(emptySlice.Release())

	if !ferroui.HasSymbol("ferro_border_set_border_thickness") {
		_, err := ferroui.RequireGeneratedSymbol("ferro_border_set_border_thickness")
		var failure *ferroui.Error
		check(errors.As(err, &failure) && failure.Status == ferroui.StatusNotSupported && strings.Contains(failure.Message, "ferroui.json"),
			"absent generated symbol reports FERRO_NOT_SUPPORTED naming ferroui.json")
	}
}

func testSignalsFramesAndFullAbi() {
	ver := must(abicore.AbiVersion())
	check(int64(ver) == abiconst.FERRO_ABI_VERSION, "abi/core.AbiVersion matches abi/constants.FERRO_ABI_VERSION")

	signals := must(ferroui.NewSignalTable(128))
	fontSig := must(signals.CreateF64(14.0))
	defer fontSig.Free()
	countSig := must(signals.CreateI64(7))
	defer countSig.Free()
	visSig := must(signals.CreateBool(true))
	defer visSig.Free()
	check(fontSig.GetF64() == 14.0 && countSig.GetI64() == 7 && visSig.GetBool(), "signal initial values")
	check(!fontSig.SetF64IfChanged(14.0), "SetF64IfChanged short-circuits identical value")
	check(fontSig.SetF64IfChanged(18.5) && fontSig.GetF64() == 18.5, "SetF64IfChanged writes new value")

	tb := must(ferroui.NewTextBlock())
	defer tb.Release()
	binding := must(fontSig.Bind(tb, ferroui.PropIDFontSize))
	ok(ferroui.WithBatch(func() error {
		fontSig.SetF64(22.0)
		applied, err := signals.Apply()
		check(err == nil && applied == 0, "Apply deferred inside WithBatch")
		return nil
	}))
	check(tb.FontSize() == 22.0, "WithBatch flushes on outermost exit")
	ok(ferroui.UnbindSignal(binding))

	root := must(ferroui.NewBorder())
	defer root.Release()
	frame := ferroui.NewFrameEncoder()
	frame.Open(ferroui.TypeIDStackPanel, 10).
		F64(ferroui.PropIDSpacing, 6.0).
		Open(ferroui.TypeIDTextBlock, 1).
		Str(ferroui.PropIDText, "FrameText").
		Bind(ferroui.PropIDFontSize, fontSig.Slot()).
		Close().
		Close()
	check(frame.Len() > 0 && frame.Len()%8 == 0, "FrameEncoder 8-byte alignment")
	ok(frame.Commit(root))
	childObj, found := ferroui.FrameFind(root, 1)
	check(found, "FrameFind locates child")
	defer childObj.Release()
	childTB := ferroui.As[ferroui.TextBlock](childObj)
	check(childTB.Text() == "FrameText", "FrameEncoder text committed")
	fontSig.SetF64(30.0)
	check(must(signals.Apply()) >= 1 && childTB.FontSize() == 30.0, "bound frame signal applied")
	ok(ferroui.FrameClear(root))

	if ferroui.HasSymbol("ferro_operation_new") {
		opID := must(abiops.OperationNew())
		check(opID > 0 && must(abiops.OperationStatus(opID)) == ferroui.StatusPending, "abi/operations works")
		check(must(abiops.OperationRelease(opID)) == ferroui.StatusOk, "abi/operations release")
	} else {
		_, err := abiops.OperationNew()
		check(err != nil && strings.Contains(err.Error(), "ferroui.json"), "trimmed abi/operations names ferroui.json")
	}
}

func main() {
	trimmed := os.Getenv("FERROUI_TRIMMED") == "1"
	ok(ferroui.Init())
	ok(ferroui.CheckLibrary())
	testValues()
	testContentAndChildren()
	testAttachedProperties()
	testWrappers()
	testEvents()
	testErrors()
	testSignalsFramesAndFullAbi()
	if !trimmed {
		testImages()
		testEventData()
		testAnimations()
	}
	testModelV2AndTrimmed(trimmed)
	fmt.Printf("ok: %d checks\n", checks)
}
