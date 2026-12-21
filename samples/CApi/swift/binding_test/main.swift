// The tests of the Swift bindings over the library (no window, no display):
//
//   make -C samples/CApi test-swift CARGO_FLAGS="--no-default-features --features type-tables"
//
// With a library built with the feature `markup` the markup test runs as well (FERROUI_MARKUP=1).

#if canImport(Darwin)
import Darwin
#elseif canImport(Glibc)
import Glibc
#endif

var checks = 0

func check(_ condition: Bool, _ what: String) {
    checks += 1
    if !condition {
        print("failed: \(what)")
        exit(1)
    }
}

func testValues() throws {
    let text = TextBlock()
    text.text = "Hello"
    text.fontSize = 20
    text.opacity = 0.5
    text.isVisible = false
    check(text.text == "Hello", "text")
    check(text.fontSize == 20, "font size")
    check(text.opacity == 0.5, "a property of a base")
    check(!text.isVisible, "a boolean")
    let longer = String(repeating: "x", count: 500)
    text.text = longer
    check(text.text == longer, "a text longer than the first buffer")
    text.text = "Zażółć"
    check(text.text == "Zażółć", "UTF-8")
    text.text = ""
    check(text.text == "", "an empty text")
    try text.release()

    let button = Button()
    button.horizontalAlignment = .center
    check(button.horizontalAlignment == .center, "an enumeration")
    try button.release()
}

func testContentAndChildren() throws {
    let button = Button()
    button.content = "Click me"
    check(button.content == "Click me", "content as text")
    let inner = TextBlock()
    button.contentObject = FerroObject(inner)
    let held = button.contentObject
    check(held.handle == inner.handle, "content as an object")
    try held.release()
    let panel = StackPanel()
    panel.spacing = 4
    let child = Border()
    try panel.addChild(child).removeChild(child)
    for object in [FerroObject(button), FerroObject(inner), FerroObject(panel), FerroObject(child)] {
        try object.release()
    }
}

func testAttachedProperties() throws {
    let grid = Grid()
    let child = Border()
    try grid.addChild(child)
    Grid.setRow(child, 2)
    Grid.setColumn(child, 1)
    check(Grid.getRow(child) == 2, "attached row")
    check(Grid.getColumn(child) == 1, "attached column")
    try child.release()
    try grid.release()
}

func testWrappers() throws {
    let border = Border()
    border.width = 10
    let control = Control(border)
    check(control.handle == border.handle, "the same handle")
    check(control.width == 10, "through another wrapper")
    try border.release()
}

func testEvents() throws {
    let button = Button()
    let click = eventId("Click")
    var clicks = 0
    button.onClick { sender in
        clicks += 1
        sender.content = "Clicked"
    }
    try raiseEvent(button, click)
    check(clicks == 1, "the handler ran")
    check(button.content == "Clicked", "with its sender")
    var counted = 0
    let subscription = button.onClick { _ in counted += 1 }
    try raiseEvent(button, click)
    check(counted == 1, "a second handler")
    try subscription.cancel()
    try raiseEvent(button, click)
    check(counted == 1, "cancelled")
    check(clicks == 3, "the first one still runs")
    try button.release()
}

func testErrors() throws {
    let border = Border()
    var reported: FerroError?
    let previous = FerroErrors.shared.handler
    FerroErrors.shared.handler = { reported = $0 }
    // `Text` is not a property of a border.
    TextBlock(border).text = "no"
    FerroErrors.shared.handler = previous
    check(reported?.message.contains("Text") == true, "a failed setter is reported with the message of the library")
    do {
        try border.addChild(border)
        check(false, "a call that fails throws")
    } catch let error as FerroError {
        check(error.status < 0, "a typed error")
    }
    try border.release()
}

// Bitmaps belong to the renderer of an application: without one (these tests) they throw with their
// status, never crash; with one, the whole shared-buffer pattern (docs/c-abi.md, section 32).
func testImages() throws {
    let notSupported: Int64 = -12
    do {
        let bitmap = try Bitmap.create(width: 8, height: 8)
        let lock = try bitmap.lock()
        check(lock.width == 8 && lock.stride >= 32, "the memory of a lock")
        lock.memory[0] = 7
        try lock.release()
        check(try bitmap.generation == 2, "a release after a write raises the generation")
        check(try bitmap.readPixels(x: 0, y: 0, width: 1, height: 1, stride: 4)[0] == 7, "read back")
        try bitmap.release()
    } catch let error as FerroError {
        check(error.status == notSupported, "a bitmap needs a renderer")
    }
    let button = Button()
    do {
        _ = try BufferLock(button)
        check(false, "a button has no memory to lock")
    } catch let error as FerroError {
        check(error.status == notSupported, "with its status")
    }
    try button.release()
}

// The data of the event being handled, from a handler (docs/c-abi.md, section 34).
func testEventData() throws {
    let button = Button()
    var handled = -1.0
    var fromSource = false
    button.onClick { sender in
        handled = Event.value(Event.handled)
        let source = Event.source()
        fromSource = source.handle == sender.handle
        try? source.release()
        try? Event.setHandled()
    }
    try raiseEvent(button, eventId("Click"))
    check(handled == 0 && fromSource, "the data of the event from a handler")
    check(Event.value(Event.key).isNaN, "no event outside a handler")
    try button.release()
}

// An animation on the manual clock (docs/c-abi.md, section 36).
func testAnimations() throws {
    try KeyFrameAnimation.clockManual(true)
    let text = TextBlock()
    let opacity = propertyId("Opacity")
    let fade = try KeyFrameAnimation.create(duration: 1)
    try fade.keyFrame(0, opacity, 0).keyFrame(1, opacity, 1).easing("LinearEasing")
    let run = try fade.start(text)
    try KeyFrameAnimation.clockAdvance(0)
    try KeyFrameAnimation.clockAdvance(0.5)
    check(abs(text.opacity - 0.5) < 1e-6, "an animation on the manual clock")
    try run.stop()
    check(text.opacity == 1.0, "a stopped run gives the value back")
    try KeyFrameAnimation.clockManual(false)
    try fade.release()
    try text.release()
}

func testMarkup() throws {
    let root = try loadMarkup(
        "<StackPanel xmlns=\"https://github.com/ferroui\" xmlns:x=\"http://schemas.microsoft.com/winfx/2006/xaml\">"
            + "<TextBlock x:Name=\"Title\" Text=\"From markup\" /></StackPanel>")
    let title = TextBlock(try root.find("Title"))
    check(title.text == "From markup", "a named element of markup")
    check((try? root.find("Missing")) == nil, "a missing name is an error")
    try title.release()
    try root.release()
}

func testModelV2AndTrimmed() throws {
    check(hasSymbol("ferro_init"), "hasSymbol finds core export")
    check(!hasSymbol("ferro_nonexistent_trimmed_symbol"), "hasSymbol rejects absent export")
    check(FERRO_CONTROLS_CLICK_MODE_PRESS == 1, "model v2 enum constant")
    let thickness = FerroBaseThickness(left: 1.0, top: 2.0, right: 3.0, bottom: 4.0)
    check(thickness.left == 1.0 && thickness.bottom == 4.0, "model v2 struct fields")

    let trimmed = getenv("FERROUI_TRIMMED").map { String(cString: $0) == "1" } ?? false
    if trimmed {
        check(!hasSymbol("ferro_operation_new"), "trimmed library omits operations")
        check(!hasSymbol("ferro_bitmap_create"), "trimmed library omits images")
        do {
            _ = try Bitmap.create(width: 8, height: 8)
            check(false, "trimmed library must fail Bitmap.create")
        } catch let error as FerroError {
            check(error.status == ferroNotSupported && error.message.contains("ferroui.json"),
                  "trimmed library Bitmap.create reports FERRO_NOT_SUPPORTED naming ferroui.json")
        }
    }

    if hasSymbol("ferro_operation_new") {
        let op = try FerroOperation.create()
        check(try op.status() == Int32(ferroPending), "operation starts pending")
        try op.setProgress(0.5)
        check(abs((try op.progress()) - 0.5) < 1e-6, "operation progress round-trip")
        try op.setValue(42)
        try op.complete()
        check(try op.status() == 0, "operation completed")
        check(try op.value() == 42, "operation value round-trip")
        try op.release()
    } else {
        do {
            _ = try FerroOperation.create()
            check(false, "trimmed library must throw on missing operation symbol")
        } catch let error as FerroError {
            check(error.status == ferroNotSupported && error.message.contains("ferroui.json"),
                  "trimmed library reports FERRO_NOT_SUPPORTED naming ferroui.json")
        }
    }

    let emptySlice = SliceView<Float>(data: nil, count: 0, itemSize: 4, token: 0)
    check(emptySlice.elements.isEmpty, "SliceView UnsafeBufferPointer")
    try emptySlice.release()

    if !hasSymbol("ferro_sharpen_effect_kernel_view") {
        do {
            _ = try ferro_sharpen_effect_kernel_view(nil, nil)
            check(false, "absent generated symbol must throw FerroError")
        } catch let error as FerroError {
            check(error.status == ferroNotSupported && error.message.contains("ferroui.json"),
                  "absent generated symbol reports FERRO_NOT_SUPPORTED naming ferroui.json")
        }
    }
}

func testSignalsFramesAndFullAbi() throws {
    check(try FerroAbi.Core.abiVersion() == Int32(FerroConstants.FERRO_ABI_VERSION), "FerroAbi.Core.abiVersion")

    let signals = try FerroSignalTable(capacity: 128)
    var fontSig = try signals.createF64(14.0)
    var countSig = try signals.createI64(7)
    var visSig = try signals.createBool(true)
    check(fontSig.getF64() == 14.0 && countSig.getI64() == 7 && visSig.getBool(), "signal initial values")
    check(!fontSig.setF64IfChanged(14.0), "setF64IfChanged short-circuits identical value")
    check(fontSig.setF64IfChanged(18.5) && fontSig.getF64() == 18.5, "setF64IfChanged writes new value")

    let tb = TextBlock()
    let binding = try fontSig.bind(tb, property: FerroProps.fontSize)
    try withFerroBatch {
        fontSig.setF64(22.0)
        check(try signals.apply() == 0, "apply deferred inside withFerroBatch")
    }
    check(tb.fontSize == 22.0, "withFerroBatch flushes on outermost exit")
    try FerroSignal.unbind(binding)

    let root = Border()
    let frame = FerroFrameEncoder()
    frame.open(typeId: FerroTypes.StackPanel, key: 10)
        .f64(property: FerroProps.spacing, 6.0)
        .open(typeId: FerroTypes.TextBlock, key: 1)
            .str(property: FerroProps.text, "FrameText")
            .bind(property: FerroProps.fontSize, slot: fontSig.slot)
        .close()
        .close()
    check(frame.count > 0 && frame.count % 8 == 0, "FerroFrameEncoder 8-byte alignment")
    try frame.commit(root: root)
    let found = FerroFrameEncoder.find(root: root, key: 1)
    check(found != nil, "FerroFrameEncoder.find locates child")
    if let childObj = found {
        let childTb = TextBlock(childObj)
        check(childTb.text == "FrameText", "FerroFrameEncoder text committed")
        fontSig.setF64(30.0)
        check(try signals.apply() >= 1 && childTb.fontSize == 30.0, "bound frame signal applied")
        try childObj.release()
    }
    try FerroFrameEncoder.clear(root: root)
    try root.release()
    try tb.release()
    fontSig.free()
    countSig.free()
    visSig.free()

    if hasSymbol("ferro_operation_new") {
        let opId = try FerroAbi.Operations.operationNew()
        let opStatus = try FerroAbi.Operations.operationStatus(opId)
        check(opId > 0 && opStatus == Int32(ferroPending), "FerroAbi.Operations works")
        let relStatus = try FerroAbi.Operations.operationRelease(opId)
        check(relStatus == 0, "FerroAbi.Operations release")
    } else {
        do {
            _ = try FerroAbi.Operations.operationNew()
            check(false, "trimmed FerroAbi.Operations must throw FerroError")
        } catch let error as FerroError {
            check(error.status == ferroNotSupported && error.message.contains("ferroui.json"),
                  "trimmed FerroAbi.Operations reports FERRO_NOT_SUPPORTED naming ferroui.json")
        }
    }
}

do {
    let trimmed = getenv("FERROUI_TRIMMED").map { String(cString: $0) == "1" } ?? false
    try initialize()
    try checkLibrary()
    try testValues()
    try testContentAndChildren()
    try testAttachedProperties()
    try testWrappers()
    try testEvents()
    try testErrors()
    try testSignalsFramesAndFullAbi()
    if !trimmed {
        try testImages()
        try testEventData()
        try testAnimations()
    }
    try testModelV2AndTrimmed()
    if !trimmed, let markup = getenv("FERROUI_MARKUP"), String(cString: markup) == "1" {
        try testMarkup()
    }
    print("ok: \(checks) checks")
} catch {
    print("failed: \(error)")
    exit(1)
}
