"""The tests of the Python bindings over the library (no window, no display):

    make -C samples/CApi test-python CARGO_FLAGS="--no-default-features --features type-tables"

With a library built with the feature `markup` the markup test runs as well (FERROUI_MARKUP=1).
"""

import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "..", "bindings", "python", "full"))

from ferroui import (  # noqa: E402
    PIXEL_BGRA8888, KeyFrameAnimation, Bitmap, Border, BufferLock, Button, Control, Event, FerroError, FerroObject, Grid,
    HorizontalAlignment, StackPanel, TextBlock, animation_clock_advance, animation_clock_manual, check_library,
    event_id, init, load_markup, property_id, raise_event,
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


if __name__ == "__main__":
    init()
    check_library()
    test_values()
    test_content_and_children()
    test_attached_properties()
    test_wrappers()
    test_events()
    test_errors()
    test_images()
    test_event_data()
    test_animations()
    if os.environ.get("FERROUI_MARKUP") == "1":
        test_markup()
    print(f"ok: {checks} checks")
