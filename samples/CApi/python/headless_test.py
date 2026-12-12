"""A golden test of a scene from Python through the headless API of the Python bindings
(docs/c-abi.md, section 27): the scene `form` of samples/CApi/goldens, built call for call as the
Rust tests build it, compared in place with the golden PNG and its accessibility tree with the
golden snapshot. No window and no display:

    make -C samples/CApi test-headless-python

Its arguments are the folder of the goldens and a folder for what it rendered when a comparison
fails. A test of an application runs its own scenes the same way in continuous integration.
"""

import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "bindings", "python", "full"))

from ferroui import (  # noqa: E402
    BUFFER_READ, BufferLock, headless_accessibility, headless_advance, headless_compare,
    headless_init, headless_png_read, headless_png_write, headless_render, headless_resize, headless_time,
)
import ferroui  # noqa: E402

checks = 0


def check(condition, what):
    global checks
    checks += 1
    if not condition:
        print(f"headless_test.py: {what} FAILED", file=sys.stderr)
        sys.exit(1)
    print(f"headless_test.py: {what}: ok")


def create(type_name):
    return getattr(ferroui, type_name)()


def set_str(target, name, value):
    ferroui._set_str(target.handle, ferroui.property_id(name), value)


def set_f64(target, name, value):
    ferroui._set_f64(target.handle, ferroui.property_id(name), value)


def form_scene():
    """The scene `form` of the goldens."""
    panel = create("StackPanel")
    set_str(panel, "Margin", "16")
    set_f64(panel, "Spacing", 8)
    title = create("TextBlock")
    set_str(title, "Text", "Headless golden")
    set_f64(title, "FontSize", 20)
    panel.add_child(title)
    button = create("Button")
    set_str(button, "Content", "OK")
    set_str(button, "HorizontalAlignment", "Left")
    panel.add_child(button)
    box = create("CheckBox")
    set_str(box, "Content", "Option")
    ferroui._set_bool(box.handle, ferroui.property_id("IsChecked"), True)
    panel.add_child(box)
    field = create("TextBox")
    set_str(field, "Text", "deterministic")
    set_f64(field, "Width", 200)
    set_str(field, "HorizontalAlignment", "Left")
    panel.add_child(field)
    window = create("Window")
    ferroui._set_object(window.handle, ferroui.property_id("Content"), panel)
    window.show()
    headless_resize(window, 320, 200)
    check(headless_render(window) >= 1, "the first frame")
    return window


def main():
    if len(sys.argv) < 3:
        print("usage: headless_test.py <goldens folder> <output folder>", file=sys.stderr)
        return 2
    goldens, out = sys.argv[1], sys.argv[2]
    headless_init()
    window = form_scene()

    golden = headless_png_read(os.path.join(goldens, "form.png"))
    differing, diff = headless_compare(window, golden, 0, diff=True)
    if differing:
        headless_png_write(window, os.path.join(out, "form.actual.py.png"))
        headless_png_write(diff, os.path.join(out, "form.diff.py.png"))
        print(f"headless_test.py: {differing} pixels differ; see {out}", file=sys.stderr)
    check(differing == 0, "the frame is the golden, pixel for pixel")

    # The frame through the shared-buffer pattern: no copy, read only, numbered.
    with BufferLock(window, BUFFER_READ) as lock:
        check((lock.width, lock.height) == (320, 200), "the frame is 320 by 200")
        check(lock.generation >= 1, "the frame number")

    with open(os.path.join(goldens, "form.access.json"), encoding="utf-8") as file:
        expected = file.read().rstrip("\r\n")
    check(headless_accessibility(window) == expected, "the accessibility tree is the golden")

    headless_advance(0.5)
    check(headless_time() == 0.5, "the clock moves only when advanced")
    window.close()
    print(f"headless_test.py: {checks} checks passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
