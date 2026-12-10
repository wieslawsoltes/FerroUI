"""The tests of the Python bindings over the library (no window, no display):

    make -C samples/CApi test-python CARGO_FLAGS="--no-default-features --features type-tables"

With a library built with the feature `markup` the markup test runs as well (FERROUI_MARKUP=1).
"""

import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "..", "bindings", "python", "full"))

from ferroui import (  # noqa: E402
    Border, Button, Control, FerroError, FerroObject, Grid, HorizontalAlignment, StackPanel, TextBlock,
    ValueBatch, WeakObject, check_library, event_id, get_values, init, load_markup, property_id, raise_event,
    release_any, release_drain, set_values,
)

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
    """Many properties in one call (docs/c-abi.md, section 26), and what it saves through ctypes."""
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
    """A release from another thread, as a finalizer makes it, and a weak handle (section 28)."""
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


if __name__ == "__main__":
    init()
    check_library()
    test_values()
    test_content_and_children()
    test_attached_properties()
    test_wrappers()
    test_events()
    test_errors()
    test_tagged_values()
    test_lifetimes()
    if os.environ.get("FERROUI_MARKUP") == "1":
        test_markup()
    print(f"ok: {checks} checks")
