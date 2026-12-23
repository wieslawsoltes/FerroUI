"""The tests of the Python bindings over the library (no window, no display):

    make -C samples/CApi test-python CARGO_FLAGS="--no-default-features --features type-tables"

With a library built with the feature `markup` the markup test runs as well (FERROUI_MARKUP=1).
"""

import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "..", "bindings", "python", "full"))

from ferroui import (  # noqa: E402
    Bitmap, Border, BufferLock, Button, Control, Event, FERRO_CONTROLS_CLICK_MODE_PRESS,
    FERRO_NOT_SUPPORTED, FERRO_OK, FERRO_PENDING, FerroBaseThickness, FerroError, FerroObject,
    FerroSlice, Grid, HorizontalAlignment, KeyFrameAnimation, Operation, PIXEL_BGRA8888,
    SliceView, StackPanel, TextBlock, ValueBatch, WeakObject, animation_clock_advance,
    animation_clock_manual, check_library, event_id, ferro_border_set_border_thickness,
    get_values, has_symbol, init, load_markup, property_id, raise_event, release_any,
    release_drain, set_values,
)

import ferroui as _ferroui  # noqa: E402

checks = 0


def check(condition, what):
    global checks
    checks += 1
    if not condition:
        print(f"failed: {what}", file=sys.stderr)
        sys.exit(1)


def test_values():
    text = TextBlock()
    text.text = "Hello"
    text.font_size = 20
    text.opacity = 0.5
    text.is_visible = False
    check(text.text == "Hello", "text")
    check(text.font_size == 20, "font size")
    check(text.opacity == 0.5, "a property of a base")
    check(not text.is_visible, "a boolean")
    longer = "x" * 500
    text.text = longer
    check(text.text == longer, "a text longer than the first buffer")
    text.text = "Zażółć"
    check(text.text == "Zażółć", "UTF-8")
    text.text = ""
    check(text.text == "", "an empty text")
    text.release()

    button = Button()
    button.horizontal_alignment = HorizontalAlignment.CENTER
    check(button.horizontal_alignment == HorizontalAlignment.CENTER, "an enumeration")
    check(isinstance(button.horizontal_alignment, HorizontalAlignment), "read as its enumeration")
    button.release()


def test_content_and_children():
    button = Button()
    button.content = "Click me"
    check(button.content == "Click me", "content as text")
    inner = TextBlock()
    button.content_object = inner
    held = button.content_object
    check(held == inner, "content as an object")
    held.release()
    panel = StackPanel()
    panel.spacing = 4
    child = Border()
    panel.add_child(child).remove_child(child)
    for item in (button, inner, panel, child):
        item.release()


def test_attached_properties():
    grid = Grid()
    child = Border()
    grid.add_child(child)
    Grid.set_row(child, 2)
    Grid.set_column(child, 1)
    check(Grid.get_row(child) == 2, "attached row")
    check(Grid.get_column(child) == 1, "attached column")
    child.release()
    grid.release()


def test_wrappers():
    border = Border()
    border.width = 10
    control = Control.of(border)
    check(control.handle == border.handle, "the same handle")
    check(control.width == 10, "through another wrapper")
    check(control == border and hash(control) == hash(border), "equal wrappers")
    border.release()
    try:
        FerroObject()
        check(False, "a FerroObject is not created")
    except TypeError:
        check(True, "a class that cannot be created")


def test_events():
    button = Button()
    click = event_id("Click")
    clicks = 0

    def first(sender):
        nonlocal clicks
        clicks += 1
        sender.content = "Clicked"

    button.on_click(first)
    raise_event(button, click)
    check(clicks == 1, "the handler ran")
    check(button.content == "Clicked", "with its sender")

    counted = []
    subscription = button.on_click(lambda _: counted.append(1))
    raise_event(button, click)
    check(len(counted) == 1, "a second handler")
    subscription.cancel()
    raise_event(button, click)
    check(len(counted) == 1, "cancelled")
    check(clicks == 3, "the first one still runs")

    def failing(_):
        raise RuntimeError("from the handler")

    # What a handler raises stops at the boundary of the C ABI.
    button.on_click(failing)
    raise_event(button, click)
    check(clicks == 4, "after a raise")
    button.release()


def test_errors():
    border = Border()
    try:
        # `Text` is not a property of a border.
        TextBlock.of(border).text = "no"
        check(False, "a typed error")
    except FerroError as error:
        check("Text" in error.message, "with the message of the library")
    border.release()


def test_images():
    # Bitmaps belong to the renderer of an application: without one (these tests) they are an error
    # with its status, never a crash; with one, the whole shared-buffer pattern.
    not_supported = -12
    try:
        bitmap = Bitmap.create(8, 8, PIXEL_BGRA8888)
    except FerroError as error:
        check(error.status == not_supported, "a bitmap needs a renderer")
    else:
        with bitmap.lock() as lock:
            check(lock.width == 8 and lock.stride >= 32, "the memory of a lock")
            lock.memory[0:4] = b"\x01\x02\x03\x04"
        check(bitmap.generation == 2, "a release after a write raises the generation")
        check(bitmap.read_pixels(0, 0, 1, 1, 4) == b"\x01\x02\x03\x04", "read back")
        bitmap.release()
    button = Button()
    try:
        BufferLock(button)
        check(False, "a button has no memory to lock")
    except FerroError as error:
        check(error.status == not_supported, "with its status")
    button.release()


def test_event_data():
    button = Button()
    seen = []

    def handler(sender):
        source = Event.source()
        seen.append((Event.value(Event.HANDLED), source == sender))
        if source is not None:
            source.release()
        Event.set_handled()

    button.on_click(handler)
    raise_event(button, event_id("Click"))
    check(seen == [(0.0, True)], "the data of the event from a handler")
    value = Event.value(Event.KEY)
    check(value != value, "no event outside a handler")
    button.release()


def test_animations():
    animation_clock_manual(True)
    text = TextBlock()
    opacity = property_id("Opacity")
    fade = KeyFrameAnimation.create(1.0).key_frame(0, opacity, 0).key_frame(1, opacity, 1).easing("LinearEasing")
    run = fade.start(text)
    animation_clock_advance(0)
    animation_clock_advance(0.5)
    check(abs(text.opacity - 0.5) < 1e-6, "an animation on the manual clock")
    run.stop()
    check(text.opacity == 1.0, "a stopped run gives the value back")
    animation_clock_manual(False)
    fade.release()
    text.release()


def test_markup():
    root = load_markup(
        '<StackPanel xmlns="https://github.com/ferroui" xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml">'
        '<TextBlock x:Name="Title" Text="From markup" /></StackPanel>'
    )
    title = TextBlock.of(root.find("Title"))
    check(title.text == "From markup", "a named element of markup")
    try:
        root.find("Missing")
        check(False, "a missing name")
    except FerroError:
        check(True, "a missing name is an error")
    title.release()
    root.release()


def test_tagged_values():
    """Many properties in one call (docs/c-abi.md, section 27), and what it saves through ctypes."""
    import time

    blocks = [TextBlock() for _ in range(100)]
    font_size, text, margin = property_id("FontSize"), property_id("Text"), property_id("Margin")
    set_values([(blocks[0], text, "batched"), (blocks[0], margin, (1, 2, 3, 4))]
               + [(block, font_size, 15.0) for block in blocks])
    check(blocks[0].text == "batched", "a text of a batch")
    check(all(block.font_size == 15 for block in blocks), "the numbers of a batch")
    read = get_values([(blocks[0], text), (blocks[0], margin), (blocks[1], font_size)])
    check(read == ["batched", (1.0, 2.0, 3.0, 4.0), 15.0], f"a batch read back: {read}")
    try:
        set_values([(blocks[0], property_id("Grid.Row"), -1)])
        check(False, "an invalid value in a batch")
    except FerroError as error:
        check(error.status == -11, "the status of the record that failed")
    rounds = 20
    start = time.perf_counter()
    for round_ in range(rounds):
        for block in blocks:
            block.font_size = 12.0 + (round_ & 1)
    calls = (time.perf_counter() - start) / (rounds * len(blocks))
    start = time.perf_counter()
    for round_ in range(rounds):
        set_values([(block, font_size, 12.0 + (round_ & 1)) for block in blocks])
    batch = (time.perf_counter() - start) / (rounds * len(blocks))
    kept = ValueBatch([(block, font_size) for block in blocks])
    start = time.perf_counter()
    for round_ in range(rounds):
        for index in range(len(blocks)):
            kept.set_number(index, 12.0 + (round_ & 1))
        kept.apply()
    batch_kept = (time.perf_counter() - start) / (rounds * len(blocks))
    check(blocks[0].font_size == 12.0 + ((rounds - 1) & 1), "a kept batch")
    print(f"python: a write of FontSize, one call each {calls * 1e9:.0f} ns, set_values of 100 {batch * 1e9:.0f} ns, "
          f"a kept ValueBatch of 100 {batch_kept * 1e9:.0f} ns")
    for block in blocks:
        block.release()


def test_lifetimes():
    """A release from another thread, as a finalizer makes it, and a weak handle (section 29)."""
    import threading

    panel = StackPanel()
    text = TextBlock()
    panel.add_child(text)
    weak = WeakObject(text)
    worker = threading.Thread(target=release_any, args=(text,))
    worker.start()
    worker.join()
    check(release_drain() in (0, 1), "the release of the other thread")
    again = weak.get()
    check(again is not None, "the panel keeps the text block")
    again.release()
    panel.release()
    check(weak.get() is None, "gone with its panel")
    weak.free()


def test_operations():
    """An asynchronous operation (docs/c-abi.md, section 21) over the raw calls of the library."""
    import ctypes as c

    fn, i64, s32 = _ferroui._fn, _ferroui._I, _ferroui._S
    completion = c.CFUNCTYPE(i64, i64, i64, s32)
    new = fn("ferro_operation_new", i64)
    status = fn("ferro_operation_status", s32, i64)
    on_complete = fn("ferro_operation_on_complete", s32, i64, completion, i64)
    add_str = fn("ferro_operation_add_str", s32, i64, c.c_char_p, i64)
    complete = fn("ferro_operation_complete", s32, i64, s32, c.c_char_p, i64)
    cstr = fn("ferro_operation_cstr", c.c_char_p, i64, i64)
    release = fn("ferro_operation_release", s32, i64)
    run_jobs = fn("ferro_run_jobs", s32)
    seen = []
    callback = completion(lambda token, operation, code: seen.append((token, code)) or 0)
    operation = new()
    check(operation > 0, "an operation")
    check(status(operation) == 1, "pending")
    check(on_complete(operation, callback, 5) == 0, "a completion callback")
    check(add_str(operation, b"picked.wav", -1) == 0, "a text result")
    check(complete(operation, 0, None, 0) == 0, "completed")
    check(seen == [], "not inside the call")
    check(run_jobs() == 0, "the dispatcher runs")
    check(seen == [(5, 0)], "called once with FERRO_OK")
    check(cstr(operation, 0) == b"picked.wav", "the result")
    check(release(operation) == 0, "released")


def test_data():
    """A data object in several formats (docs/c-abi.md, section 22)."""
    import ctypes as c

    fn, i64, s32 = _ferroui._fn, _ferroui._I, _ferroui._S
    new = fn("ferro_data_new", i64)
    add_text = fn("ferro_data_add_text", s32, i64, c.c_char_p, i64)
    add_bytes = fn("ferro_data_add_bytes", s32, i64, i64, c.c_char_p, i64, c.c_char_p, i64)
    text = fn("ferro_data_text", c.c_char_p, i64)
    data_bytes = fn("ferro_data_bytes", s32, i64, i64, c.c_char_p, i64, c.POINTER(c.POINTER(c.c_uint8)), c.POINTER(i64))
    release = fn("ferro_data_release", s32, i64)
    data = new()
    check(data > 0, "a data object")
    check(add_text(data, b"hello", -1) == 0, "text")
    check(add_bytes(data, 0, b"com.example.track", -1, b"\x01\x02\x03", 3) == 0, "bytes of the application")
    check(text(data) == b"hello", "the text")
    pointer, length = c.POINTER(c.c_uint8)(), i64()
    check(data_bytes(data, 0, b"com.example.track", -1, c.byref(pointer), c.byref(length)) == 0, "lent bytes")
    check(bytes(pointer[: length.value]) == b"\x01\x02\x03", "the bytes")
    check(release(data) == 0, "released")


def test_lists():
    """A list of keys feeding a list box, and its selection (docs/c-abi.md, section 23)."""
    import ctypes as c

    fn, i64, s32, h = _ferroui._fn, _ferroui._I, _ferroui._S, _ferroui._H
    new = fn("ferro_list_new", i64, i64)
    insert = fn("ferro_list_insert", s32, i64, i64, c.POINTER(i64), i64)
    key = fn("ferro_list_key", i64, i64, i64)
    set_list = fn("ferro_items_set_list", s32, h, i64)
    select = fn("ferro_selection_select", s32, h, i64)
    index = fn("ferro_selection_index", i64, h, i64)
    release = fn("ferro_list_release", s32, i64)
    keys = (i64 * 3)(10, 20, 30)
    items = new(0)
    check(insert(items, 0, keys, 3) == 0, "keys inserted")
    box = _ferroui.ListBox()
    check(set_list(box.handle, items) == 0, "the list in a list box")
    check(select(box.handle, 2) == 0, "selected")
    check(key(items, index(box.handle, 0)) == 30, "the key of the selected item")
    check(release(items) == 0, "the ID released")
    box.release()


def test_theming():
    """A theme variant and a resource found for custom drawing (docs/c-abi.md, section 24)."""
    import ctypes as c

    fn, i64, s32, h = _ferroui._fn, _ferroui._I, _ferroui._S, _ferroui._H
    set_variant = fn("ferro_theme_set_variant", s32, h, c.c_char_p, i64)
    variant = fn("ferro_theme_variant", c.c_char_p, h)
    set_color = fn("ferro_resource_set_color", s32, h, c.c_char_p, i64, i64)
    find_color = fn("ferro_resource_find_color", s32, h, c.c_char_p, i64, c.POINTER(i64))
    scope = _ferroui.ThemeVariantScope()
    border = Border()
    check(_ferroui._add_child(scope.handle, border.handle) == 0, "a child of the scope")
    check(set_variant(scope.handle, b"Dark", -1) == 0, "the dark variant")
    check(variant(border.handle) == b"Dark", "the variant of the child")
    check(set_color(scope.handle, b"TrackColor", -1, 0xFF336699) == 0, "a colour")
    argb = i64()
    check(find_color(border.handle, b"TrackColor", -1, c.byref(argb)) == 0, "found")
    check(argb.value == 0xFF336699, "the colour")
    border.release()
    scope.release()


def test_system():
    """A system setting (docs/c-abi.md, section 25): there is no platform in this test."""
    setting = _ferroui._fn("ferro_system_setting", _ferroui._I, _ferroui._I)
    check(setting(1) in (0, 1, -12), "dark mode, or no platform")


def test_diagnostics():
    """The log sink (docs/c-abi.md, section 26)."""
    import ctypes as c

    fn, i64, s32 = _ferroui._fn, _ferroui._I, _ferroui._S
    sink = c.CFUNCTYPE(i64, i64, i64, c.c_char_p, c.c_char_p)
    set_sink = fn("ferro_log_set_sink", s32, sink, i64, i64)
    keep = sink(lambda token, level, area, message: 0)
    check(set_sink(keep, 0, 3) == 0, "a sink from warnings up")
    check(set_sink(sink(), 0, 0) == 0, "the sink taken out")


def test_model_v2_and_trimmed():
    check(has_symbol("ferro_init"), "has_symbol finds core export")
    check(not has_symbol("ferro_nonexistent_trimmed_symbol"), "has_symbol rejects absent export")
    check(FERRO_CONTROLS_CLICK_MODE_PRESS == 1, "model v2 enum constant")
    thickness = FerroBaseThickness(1.0, 2.0, 3.0, 4.0)
    check(thickness.left == 1.0 and thickness.bottom == 4.0, "model v2 struct fields")

    trimmed = os.environ.get("FERROUI_TRIMMED") == "1"
    if trimmed:
        check(not has_symbol("ferro_operation_new"), "trimmed library omits operations")
        check(not has_symbol("ferro_bitmap_create"), "trimmed library omits images")
        try:
            Bitmap.create(8, 8)
            check(False, "trimmed library must fail Bitmap.create")
        except FerroError as error:
            check(error.status == FERRO_NOT_SUPPORTED and "ferroui.json" in error.message,
                  "trimmed library Bitmap.create reports FERRO_NOT_SUPPORTED naming ferroui.json")
    if has_symbol("ferro_operation_new"):
        with Operation.create() as op:
            check(op.status == FERRO_PENDING, "operation starts pending")
            op.set_progress(0.5)
            check(abs(op.progress - 0.5) < 1e-6, "operation progress round-trip")
            op.set_value(42)
            op.complete(FERRO_OK)
            check(op.status == FERRO_OK, "operation completed")
            check(op.value == 42, "operation value round-trip")
    else:
        try:
            Operation.create()
            check(False, "trimmed library must fail missing operation symbol")
        except FerroError as error:
            check(error.status == FERRO_NOT_SUPPORTED and "ferroui.json" in error.message,
                  "trimmed library reports FERRO_NOT_SUPPORTED naming ferroui.json")

    empty_slice = SliceView(FerroSlice(None, 0, 4, 0))
    check(len(empty_slice.view) == 0, "SliceView memoryview")
    empty_slice.release()

    if not has_symbol("ferro_border_set_border_thickness"):
        try:
            ferro_border_set_border_thickness(0, thickness)
            check(False, "absent generated symbol must raise FerroError")
        except FerroError as error:
            check(error.status == FERRO_NOT_SUPPORTED and "ferroui.json" in error.message,
                  "absent generated symbol reports FERRO_NOT_SUPPORTED naming ferroui.json")


def test_signals_frames_and_lazy_abi():
    # Importing ferroui must not eagerly import unused optional ABI submodules.
    check("ferroui.abi.drawing" not in sys.modules, "unused abi.drawing not imported eagerly")
    check("ferroui.abi.constants" not in sys.modules, "opt-in abi.constants not imported eagerly")

    import ferroui.abi as abi
    check(abi.core.abi_version() == abi.constants.FERRO_ABI_VERSION, "lazy abi.core and abi.constants")

    # Shared-memory signals with equality short-circuiting and BatchScope.
    signals = _ferroui.SignalTable(128)
    font_sig = signals.create_f64(14.0)
    count_sig = signals.create_i64(7)
    vis_sig = signals.create_bool(True)
    check(font_sig.get() == 14.0 and count_sig.get() == 7 and vis_sig.get() is True, "signal initial values")
    check(font_sig.set_if_changed(14.0) is False, "set_if_changed short-circuits identical value")
    check(font_sig.set_if_changed(18.5) is True and font_sig.get() == 18.5, "set_if_changed writes new value")

    tb = TextBlock()
    binding = font_sig.bind(tb, _ferroui.PROPS["font_size"])
    with _ferroui.BatchScope():
        font_sig.set(22.0)
        check(signals.apply() == 0, "apply deferred inside BatchScope")
    check(tb.font_size == 22.0, "BatchScope flushes on outermost exit")
    _ferroui.Signal.unbind(binding)

    # Reusable binary FrameEncoder committing in one C ABI call.
    root = Border()
    frame = _ferroui.FrameEncoder()
    (
        frame.open(_ferroui.TYPES["StackPanel"], 10)
        .f64(_ferroui.PROPS["spacing"], 6.0)
        .open(_ferroui.TYPES["TextBlock"], 1)
            .str(_ferroui.PROPS["text"], "FrameText")
            .bind(_ferroui.PROPS["font_size"], font_sig.slot)
        .close()
        .close()
    )
    check(len(frame) > 0 and len(frame) % 8 == 0, "FrameEncoder 8-byte alignment")
    frame.commit(root)
    child_obj = _ferroui.FrameEncoder.find(root, 1)
    check(child_obj is not None, "FrameEncoder.find locates child")
    child_tb = TextBlock.of(child_obj)
    check(child_tb.text == "FrameText", "FrameEncoder text committed")
    font_sig.set(30.0)
    check(signals.apply() >= 1 and child_tb.font_size == 30.0, "bound frame signal applied")
    _ferroui.FrameEncoder.clear(root)
    child_obj.release()
    root.release()
    tb.release()
    font_sig.free()
    count_sig.free()
    vis_sig.free()

    # Lazy optional area wrapper works in full build and reports FERRO_NOT_SUPPORTED in trimmed build.
    if has_symbol("ferro_operation_new"):
        op_id = abi.operations.operation_new()
        check(op_id > 0 and abi.operations.operation_status(op_id) == FERRO_PENDING, "abi.operations works")
        check(abi.operations.operation_release(op_id) == FERRO_OK, "abi.operations release")
    else:
        try:
            abi.operations.operation_new()
            check(False, "trimmed abi.operations must raise FerroError")
        except FerroError as err:
            check(err.status == FERRO_NOT_SUPPORTED and "ferroui.json" in err.message,
                  "trimmed abi.operations reports FERRO_NOT_SUPPORTED naming ferroui.json")


if __name__ == "__main__":
    trimmed = os.environ.get("FERROUI_TRIMMED") == "1"
    init()
    check_library()
    test_values()
    test_content_and_children()
    test_attached_properties()
    test_wrappers()
    test_events()
    test_errors()
    test_signals_frames_and_lazy_abi()
    if not trimmed:
        test_tagged_values()
        test_lifetimes()
        test_diagnostics()
        test_system()
        test_theming()
        test_lists()
        test_data()
        test_operations()
        test_images()
        test_event_data()
        test_animations()
    test_model_v2_and_trimmed()
    if not trimmed and os.environ.get("FERROUI_MARKUP") == "1":
        test_markup()
    print(f"ok: {checks} checks")
