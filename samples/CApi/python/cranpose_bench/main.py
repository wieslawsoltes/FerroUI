"""Python 3.14 Cranpose benchmark suite over FerroUI Python bindings (Issue #2557, Epic #2549).

Full 1:1 parity with samples/CApi/cranpose_bench/main.c: Still Wall, Gauntlet
(100% viewport fill, CharacterEllipsis, StackedLayers in content > area), and
Patchwork + Chat (O(1) panel_move_child, batched FrameEncoder ScrollPatch,
6x4 TableBlock, 512-pt StreamGeometry Charts) in direct and shared-memory signal modes.
"""
import ctypes as _c
import math
import os
import struct
import sys
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "..", "bindings", "python", "full"))

import ferroui  # noqa: E402
from ferroui import FrameEncoder, SignalTable, property_id, type_id  # noqa: E402
from ferroui.abi import controls as abi_controls  # noqa: E402
from ferroui.abi import core as abi_core  # noqa: E402
from ferroui.abi import drawing as abi_drawing  # noqa: E402
from ferroui.abi import headless as abi_headless  # noqa: E402
from ferroui.abi import images as abi_images  # noqa: E402
from ferroui.abi import lifetimes as abi_lifetimes  # noqa: E402
from ferroui.abi import values as abi_values  # noqa: E402

WIN_WIDTH = 1280.0
WIN_HEIGHT = 820.0
ROLLING_WINDOW = 16
POST_COUNT = 5000
BAR_COUNT = 24
CARD_ROWS_PER_CLUSTER = 5
AVATAR_COUNT = 8
AVATAR_SIZE = 64
SPARK_POINTS = 48
LAYER_COLUMNS = 8

WALL_GAP = 1.0
WALL_CLOCK_HEIGHT = 24.0
WALL_CLOCK_TEXT = 14.0
WALL_CORNER = 2.0
WALL_CURSOR_WIDTH = 2.0
WALL_BACKGROUND_ARGB = 0xFF0F1220
WALL_WIDTH = 1280.0
WALL_HEIGHT = 740.0

PW_GAP = 1.0
PW_PATCH_COLUMNS = 3
PW_PATCH_ROWS = 3
PW_JUMP = 37
PW_CHART_POINTS = 512
PW_CHART_STROKE = 1.0
PW_CARD_FRAMES = 32
PW_DEPTH = 12
PW_PILE_ALPHA = 0x99
PW_PILE_OPAQUE_ARGB = 0xFF000000

CHAT_WIDTH = 320.0
CHAT_TOKENS_PER_FRAME = 4
CHAT_TOKEN_CHARS = 6
CHAT_GIF_HOLD = 2
CHAT_SPINNER_SIZE = 16.0
CHAT_SPIN_DEGREES = 12.0
CHAT_GIF_SIZE = 64.0
CHAT_TEXT = 12.0
CHAT_HEADING_TEXT = 14.0
CHAT_CODE_TEXT = 11.0
CHAT_BG_ARGB = 0xFF14182B
CHAT_USER_ARGB = 0xFF2B3A67
CHAT_PANEL_ARGB = 0xFF0B0E1A
CHAT_TURN_LEN = 15
GAUNTLET_SCROLL_PER_FRAME = 3.0

# Canonical FerroUI enum values (bindings/model/ferroui-api.json)
ORIENT_HORIZONTAL = 0
WRAP_WRAP = 1
HALIGN_LEFT = 1
HALIGN_CENTER = 2
HALIGN_RIGHT = 3
VALIGN_TOP = 1
VALIGN_CENTER = 2
SCROLL_DISABLED = 0
SCROLL_HIDDEN = 2
STRETCH_UNIFORM_TO_FILL = 3

FERRO_BASE_CONTROL = 1
FERRO_SIGNAL_I64 = 1
FERRO_PROP_AFFECTS_RENDER = 4
FERRO_FILL_NONZERO = 1
FERRO_PIXEL_RGBA8888 = 2
FERRO_ALPHA_OPAQUE = 2

CHAT_KIND_USER = 0
CHAT_KIND_HEADING = 1
CHAT_KIND_PARAGRAPH = 2
CHAT_KIND_CODE = 3
CHAT_KIND_TABLE = 4
CHAT_KIND_GIF = 5
CHAT_KIND_BUTTONS = 6

PALETTE_ARGB = (0xFFEF4444, 0xFFF97316, 0xFFEAB308, 0xFF22C55E, 0xFF14B8A6, 0xFF3B82F6, 0xFF8B5CF6, 0xFFEC4899)
PALETTE_HEX_B = (b"#FFEF4444", b"#FFF97316", b"#FFEAB308", b"#FF22C55E", b"#FF14B8A6", b"#FF3B82F6", b"#FF8B5CF6", b"#FFEC4899")
CHIP_BG_ARGB = (0xFFFEE2E2, 0xFFFFEDD5, 0xFFFEF9C3, 0xFFDCFCE7, 0xFFCCFBF1, 0xFFDBEAFE, 0xFFEDE9FE, 0xFFFCE7F3)
CHIP_BG_HEX_B = (b"#FFFEE2E2", b"#FFFFEDD5", b"#FFFEF9C3", b"#FFDCFCE7", b"#FFCCFBF1", b"#FFDBEAFE", b"#FFEDE9FE", b"#FFFCE7F3")
GRADIENT_END_ARGB = (0xFF7F1D1D, 0xFF7C2D12, 0xFF713F12, 0xFF14532D, 0xFF134E4A, 0xFF1E3A8A, 0xFF4C1D95, 0xFF831843)
LEVEL_BG_ARGB = (0xFFF1F5F9, 0xFFE2E8F0)

WORDS = (
    "lorem", "ipsum", "dolor", "sit", "amet", "consectetur", "adipiscing", "elit",
    "sed", "do", "eiusmod", "tempor", "incididunt", "ut", "labore", "et", "dolore",
    "magna", "aliqua", "enim", "ad", "minim", "veniam", "quis", "nostrud",
    "exercitation", "ullamco", "laboris", "nisi", "aliquip", "ex", "ea", "commodo",
    "consequat", "duis", "aute", "irure", "in", "reprehenderit", "voluptate",
    "velit", "esse", "cillum", "fugiat", "nulla", "pariatur",
)
FIRST_NAMES = (
    "Ada", "Linus", "Grace", "Alan", "Barbara", "Dennis", "Ken", "Margaret",
    "Edsger", "Donald", "Frances", "John", "Radia", "Tim", "Guido", "Bjarne",
)
LAST_NAMES = (
    "Lovelace", "Torvalds", "Hopper", "Turing", "Liskov", "Ritchie", "Thompson", "Hamilton",
    "Dijkstra", "Knuth", "Allen", "McCarthy", "Perlman", "Berners", "Rossum", "Stroustrup",
)
TAGS = (
    b"#rust", b"#kotlin", b"#compose", b"#android", b"#gpu", b"#layout",
    b"#text", b"#perf", b"#wgpu", b"#skia", b"#ui", b"#mobile",
)
CHAT_TEXTS = (
    b"Why does the list stutter when one row changes?",
    b"What happens in a frame",
    b"The list stutters because a small change starts a large amount of work. The row that changed shows a counter, and the counter gets a new value on every frame. The row measures its text again, which is right, because the text is new. The row then tells its parent that its size may have changed. The parent does not check whether the size really changed. It measures and places every one of its children again, the ones on the screen and the ones kept ready beyond its edges. Each child measures its own text again, although none of that text changed. A frame that should cost one row costs the whole list, and the cost grows with the number of rows, not with the size of the change.",
    b"The profile shows the same thing from the other side. Most of the frame goes to text shaping, and nearly all of the shaped strings are equal to the strings of the frame before. The cache of shaped text does not help, because the list asks for each string at a width that differs by a fraction of a point from the width of the last frame, so every lookup misses. Drawing takes a small part of the frame and does not change, because the picture is almost the same.",
    b"Three things to change",
    b"- Give the row a fixed height. A row whose size cannot change needs no new layout of its parent, so the work stops at the row.",
    b"- Round the width that the list passes to its rows to whole points. Equal strings then meet equal widths, and the cache of shaped text answers.",
    b"- Read the counter in the draw phase where the toolkit allows it. A value that changes only what is drawn should not start composition or layout.",
    b'// Measure only the row that changed.\nfn relayout(rows: &mut [Row], dirty: usize) -> f32 {\n    let row = &mut rows[dirty];\n    if row.width == 320.0 {\n        return row.height;\n    }\n    row.label = "measured";\n    row.height = row.measure(320.0);\n    row.height\n}\n\n// A row of fixed height ends the pass.\nfn place(rows: &mut [Row], first: usize) {\n    let mut top = 0.0;\n    for row in &mut rows[first..] {\n        row.top = top;\n        top = top + row.height;\n    }\n}\n',
    b"With the boundary in place the frame lays out one row and leaves the others alone. I ran the list of two thousand rows before and after the change, on the same device and at the same scroll position. These are the passes of one frame, as the median of three hundred frames:",
    b"",
    b"",
    b"Drawing is now the largest pass, and it did not move. The next step is to keep the drawing of the rows that did not change and to draw only the row with the counter. That needs a look at how the list records its rows, which I have not read yet. The picture above turns while the benchmark runs; it stops when the run ends. Tell me whether to apply the three changes, or to show the diff first.",
    b"",
    b"Waiting for your answer.",
)
TABLE_CELLS = (
    (b"Pass", b"Before", b"After", b"Change"),
    (b"Compose", b"1.92 ms", b"0.31 ms", b"-84%"),
    (b"Measure", b"4.70 ms", b"0.22 ms", b"-95%"),
    (b"Place", b"1.18 ms", b"0.09 ms", b"-92%"),
    (b"Draw", b"2.46 ms", b"2.41 ms", b"-2%"),
    (b"Frame", b"10.26 ms", b"3.03 ms", b"-70%"),
)

# Direct ctypes bindings (resolved once via optimized _fn)
_create = abi_core.create
_release = abi_core.release
_show = abi_core.show
_add_child = abi_core.add_child
_remove_child = abi_core.remove_child
_set_f64 = abi_core.set_f64
_set_i64 = abi_core.set_i64
_set_bool = abi_core.set_bool
_set_handle = abi_core.set_handle
_set_str_ptr = abi_core.set_str
_set_value = abi_values.set_value
_headless_init = abi_headless.headless_init
_headless_resize = abi_headless.headless_resize
_headless_render = abi_headless.headless_render
_headless_png_write = abi_headless.headless_png_write
_class_register = abi_controls.class_register
_property_register = abi_controls.property_register
_class_on_render = abi_controls.class_on_render
_object_set_data = abi_controls.object_set_data
_panel_move_child = abi_controls.panel_move_child
_bounds_w = abi_controls.layout_bounds_width
_bounds_h = abi_controls.layout_bounds_height
_draw_brush = abi_controls.draw_brush
_draw_pen = abi_controls.draw_pen
_draw_rect = abi_controls.draw_rect
_draw_linear_grad = abi_drawing.draw_linear_gradient
_draw_geom = abi_drawing.draw_geometry
_path_begin = abi_drawing.path_begin
_path_figure = abi_drawing.path_figure
_path_line_to = abi_drawing.path_line_to
_path_end_figure = abi_drawing.path_end_figure
_path_finish = abi_drawing.path_finish
_bitmap_from_pixels = abi_images.bitmap_from_pixels
_handle_count = abi_lifetimes.handle_count

# Also create a c_void_p version of set_str for zero-copy bytearray writes (Paragraph)
_set_str_void = _c.CFUNCTYPE(_c.c_int32, _c.c_uint64, _c.c_int64, _c.c_void_p, _c.c_int64)(
    _c.cast(_set_str_ptr, _c.c_void_p).value
)

_B1 = _c.c_ubyte * 1
_VAL_BUF = bytearray(40)
_VAL_PTR = _c.byref(_B1.from_buffer(_VAL_BUF))
_PACK_THICK = struct.Struct("<ii4d").pack_into
_PACK_COLOR = struct.Struct("<iiQ3Q").pack_into
_STOPS_BUF = bytearray(32)
_STOPS_PTR = _c.byref(_B1.from_buffer(_STOPS_BUF))
_PACK_STOPS = struct.Struct("<dqdq").pack_into


def check_rc(rc, ctx):
    if rc != 0:
        sys.stderr.write(f"cranpose_py error ({rc}) in {ctx}\n")
        sys.exit(1)


def set_b(h, p, b):
    check_rc(_set_str_ptr(h, p, b, len(b)), "set_b")


def set_thickness(h, p, l, t, r, b):
    _PACK_THICK(_VAL_BUF, 0, 7, 0, l, t, r, b)
    check_rc(_set_value(h, p, _VAL_PTR), "set_thickness")


def fmt4(v):
    return f"{v:.4g}".encode("ascii")


def set_corner(h, r):
    set_b(h, P_CORNER, fmt4(r))


def make_brush(argb):
    b = _create(T_BRUSH)
    _PACK_COLOR(_VAL_BUF, 0, 6, 0, argb, 0, 0, 0)
    check_rc(_set_value(b, P_COLOR, _VAL_PTR), "make_brush")
    return b


# Cached type & property IDs
T_WINDOW = T_GRID = T_STACK = T_BORDER = T_CANVAS = T_PANEL = T_WRAP = 0
T_TEXT = T_IMAGE = T_BUTTON = T_SCROLLER = T_BRUSH = T_TRANSLATE = T_ROTATE = 0
P_CONTENT = P_BG = P_FG = P_TEXT = P_FONT_SIZE = P_FONT_WEIGHT = P_LINE_HEIGHT = 0
P_MAX_LINES = P_WRAPPING = P_TRIMMING = P_WIDTH = P_HEIGHT = P_MARGIN = P_PADDING = 0
P_CORNER = P_BORDER_BRUSH = P_BORDER_THICK = P_BOX_SHADOW = P_CLIP = P_OPACITY = 0
P_VISIBLE = P_ORIENT = P_SPACING = P_ITEM_SP = P_LINE_SP = P_HALIGN = P_VALIGN = 0
P_GRID_ROW = P_GRID_COL = P_ROW_DEFS = P_COL_DEFS = P_CLEFT = P_CTOP = P_ZINDEX = 0
P_RTRANSFORM = P_X = P_Y = P_ANGLE = P_COLOR = P_SOURCE = P_STRETCH = 0
P_VSCROLL = P_HSCROLL = P_OFFSET = 0


def init_ids():
    global T_WINDOW, T_GRID, T_STACK, T_BORDER, T_CANVAS, T_PANEL, T_WRAP
    global T_TEXT, T_IMAGE, T_BUTTON, T_SCROLLER, T_BRUSH, T_TRANSLATE, T_ROTATE
    global P_CONTENT, P_BG, P_FG, P_TEXT, P_FONT_SIZE, P_FONT_WEIGHT, P_LINE_HEIGHT
    global P_MAX_LINES, P_WRAPPING, P_TRIMMING, P_WIDTH, P_HEIGHT, P_MARGIN, P_PADDING
    global P_CORNER, P_BORDER_BRUSH, P_BORDER_THICK, P_BOX_SHADOW, P_CLIP, P_OPACITY
    global P_VISIBLE, P_ORIENT, P_SPACING, P_ITEM_SP, P_LINE_SP, P_HALIGN, P_VALIGN
    global P_GRID_ROW, P_GRID_COL, P_ROW_DEFS, P_COL_DEFS, P_CLEFT, P_CTOP, P_ZINDEX
    global P_RTRANSFORM, P_X, P_Y, P_ANGLE, P_COLOR, P_SOURCE, P_STRETCH
    global P_VSCROLL, P_HSCROLL, P_OFFSET
    T_WINDOW = type_id("Window"); T_GRID = type_id("Grid"); T_STACK = type_id("StackPanel")
    T_BORDER = type_id("Border"); T_CANVAS = type_id("Canvas"); T_PANEL = type_id("Panel")
    T_WRAP = type_id("WrapPanel"); T_TEXT = type_id("TextBlock"); T_IMAGE = type_id("Image")
    T_BUTTON = type_id("Button"); T_SCROLLER = type_id("ScrollViewer"); T_BRUSH = type_id("SolidColorBrush")
    T_TRANSLATE = type_id("TranslateTransform"); T_ROTATE = type_id("RotateTransform")
    P_CONTENT = property_id("Content"); P_BG = property_id("Background"); P_FG = property_id("Foreground")
    P_TEXT = property_id("Text"); P_FONT_SIZE = property_id("FontSize"); P_FONT_WEIGHT = property_id("FontWeight")
    P_LINE_HEIGHT = property_id("LineHeight"); P_MAX_LINES = property_id("MaxLines"); P_WRAPPING = property_id("TextWrapping")
    P_TRIMMING = property_id("TextTrimming"); P_WIDTH = property_id("Width"); P_HEIGHT = property_id("Height")
    P_MARGIN = property_id("Margin"); P_PADDING = property_id("Padding"); P_CORNER = property_id("CornerRadius")
    P_BORDER_BRUSH = property_id("BorderBrush"); P_BORDER_THICK = property_id("BorderThickness")
    P_BOX_SHADOW = property_id("BoxShadow"); P_CLIP = property_id("ClipToBounds"); P_OPACITY = property_id("Opacity")
    P_VISIBLE = property_id("IsVisible"); P_ORIENT = property_id("Orientation"); P_SPACING = property_id("Spacing")
    P_ITEM_SP = property_id("ItemSpacing"); P_LINE_SP = property_id("LineSpacing"); P_HALIGN = property_id("HorizontalAlignment")
    P_VALIGN = property_id("VerticalAlignment"); P_GRID_ROW = property_id("Grid.Row"); P_GRID_COL = property_id("Grid.Column")
    P_ROW_DEFS = property_id("RowDefinitions"); P_COL_DEFS = property_id("ColumnDefinitions"); P_CLEFT = property_id("Canvas.Left")
    P_CTOP = property_id("Canvas.Top"); P_ZINDEX = property_id("ZIndex"); P_RTRANSFORM = property_id("RenderTransform")
    P_X = property_id("X"); P_Y = property_id("Y"); P_ANGLE = property_id("Angle"); P_COLOR = property_id("Color")
    P_SOURCE = property_id("Source"); P_STRETCH = property_id("Stretch"); P_VSCROLL = property_id("VerticalScrollBarVisibility")
    P_HSCROLL = property_id("HorizontalScrollBarVisibility"); P_OFFSET = property_id("Offset")


# Deterministic data & math
class CpRng:
    __slots__ = ("state",)

    def __init__(self, seed):
        st = (((seed & 0xFFFFFFFF) * 0x9E3779B9) & 0xFFFFFFFF) ^ 0xA5A5A5A5
        self.state = 1 if st == 0 else st

    def next(self):
        x = self.state
        x = (x ^ ((x << 13) & 0xFFFFFFFF)) & 0xFFFFFFFF
        x = (x ^ (x >> 17)) & 0xFFFFFFFF
        x = (x ^ ((x << 5) & 0xFFFFFFFF)) & 0xFFFFFFFF
        self.state = x
        return x

    def below(self, bound):
        return self.next() % bound

    def unit(self):
        return (self.next() >> 8) / 16777216.0


def compact_count(v):
    if v >= 1000:
        return f"{v // 1000}.{(v % 1000) // 100}k".encode("ascii")
    return str(v).encode("ascii")


def build_sentence(rng, min_w, max_w, dot):
    count = min_w + rng.below(max_w - min_w + 1)
    parts = [WORDS[rng.below(46)] for _ in range(count)]
    if parts:
        parts[0] = parts[0][0].upper() + parts[0][1:]
    s = " ".join(parts)
    if dot:
        s += "."
    return s.encode("ascii")


def make_posts():
    out = []
    for i in range(POST_COUNT):
        rng = CpRng(i + 1)
        fn = FIRST_NAMES[rng.below(16)]
        ln = LAST_NAMES[rng.below(16)]
        rng.below(59)
        rng.below(1000)
        color = rng.below(8)
        title = build_sentence(rng, 4, 8, False)
        body = build_sentence(rng, 22, 38, True)
        for _ in range(BAR_COUNT):
            rng.unit()
        w0, w1, w2 = rng.below(12), rng.below(12), rng.below(12)
        sub = f"by {fn} {ln} . ".encode("ascii") + TAGS[w0]
        s0, s1, s2 = compact_count(rng.below(20000)), compact_count(rng.below(20000)), compact_count(rng.below(20000))
        rng.below(20000)
        out.append((color, title, body, sub, TAGS[w0], w0 % 8, TAGS[w1], w1 % 8, TAGS[w2], w2 % 8, s0, s1, s2))
    return out


GAUNTLET_TIERS = (
    (1, 1.00, 8, 6, 1, 2), (2, 0.85, 12, 8, 1, 2), (2, 0.70, 16, 10, 2, 3), (3, 0.60, 20, 12, 2, 3),
    (3, 0.50, 28, 14, 2, 4), (4, 0.45, 36, 16, 3, 4), (4, 0.40, 44, 20, 3, 5), (5, 0.35, 56, 24, 3, 5),
    (6, 0.30, 72, 28, 4, 6), (7, 0.27, 96, 32, 4, 6), (8, 0.25, 120, 40, 4, 7), (10, 0.20, 160, 48, 5, 7),
    (12, 0.18, 200, 56, 5, 8), (14, 0.16, 240, 64, 5, 8), (16, 0.14, 300, 72, 6, 9), (20, 0.12, 400, 80, 6, 10),
)
WALL_W = (64.0, 54.0, 46.0, 40.0, 34.0, 30.0, 26.0, 22.0, 19.0, 16.0, 14.0, 12.0, 10.0, 8.0, 7.0, 6.0, 5.0, 5.0, 4.0, 3.0)
WALL_H = (40.0, 34.0, 29.0, 25.0, 21.0, 18.0, 16.0, 14.0, 12.0, 10.0, 9.0, 8.0, 7.0, 6.0, 5.0, 4.0, 4.0, 3.0, 3.0, 3.0)


def make_tickers(count):
    rng = CpRng(31337)
    out = []
    for _ in range(count):
        n = 3 + rng.below(2)
        sym = bytes(65 + rng.below(26) for _ in range(n))
        out.append((sym, 1000 + rng.below(99000), 50 + rng.below(950), 1 + rng.below(9), rng.below(2000)))
    return out


def triangle(v, period):
    pos = v % period
    half = period // 2
    d = pos - half
    return half - (-d if d < 0 else d)


def ticker_cents(base_c, swing_c, step, phase, frame):
    wave = triangle(frame * step + phase, 2000)
    return base_c + int(swing_c * (wave - 500) / 500)


def ticker_share(base_c, swing_c, step, phase, frame):
    wave = triangle(frame * step + phase, 2000)
    cents = base_c + int(swing_c * (wave - 500) / 500)
    raw = (cents - base_c + swing_c) / (2.0 * swing_c)
    return 0.0 if raw < 0.0 else (1.0 if raw > 1.0 else raw)


def spark_value(card, pt, frame):
    phase = (frame + card * 7.0) * 0.11
    return 0.5 + 0.38 * math.sin(pt * 0.32 + phase) + 0.08 * math.sin(pt * 1.7 + card)


def wall_label_b(idx):
    v = 0 if idx < 0 else idx
    return f"{v:05d}".encode("ascii")


def wall_value_b(idx):
    v = (((idx & 0xFFFFFFFF) * 2654435761) & 0xFFFFFFFF) >> 22
    return f"{v % 1000:03d}".encode("ascii")


def cards_place(cols, rows, slots, height, place, frame):
    moves = frame // PW_CARD_FRAMES
    along = (frame % PW_CARD_FRAMES) / PW_CARD_FRAMES
    pitch = height + PW_GAP
    came = (moves + 1) // 2 + (moves + 1) % 2
    if moves % 2 == 0:
        cid = came + slots - 1 - place
        if cid < 0:
            return -1, 0.0, False
        return cid, PW_GAP + (place - 1.0 + along) * pitch, True
    if place >= slots:
        return -1, 0.0, False
    other = 2 if 2 < slots - 1 else slots - 1
    t = 2.0 * along - 1.0
    reach = other * pitch * (1.0 - abs(t))
    moved = reach if place == 0 else (-reach if place == other else 0.0)
    return came + slots - 1 - place, PW_GAP + place * pitch + moved, True


def chat_block_kind(slot):
    s = slot % CHAT_TURN_LEN
    if s == 0:
        return CHAT_KIND_USER
    if s in (1, 4):
        return CHAT_KIND_HEADING
    if s == 8:
        return CHAT_KIND_CODE
    if s == 10:
        return CHAT_KIND_TABLE
    if s == 11:
        return CHAT_KIND_GIF
    if s == 13:
        return CHAT_KIND_BUTTONS
    return CHAT_KIND_PARAGRAPH


def chat_block_tokens(slot):
    k = chat_block_kind(slot)
    if k in (CHAT_KIND_HEADING, CHAT_KIND_PARAGRAPH, CHAT_KIND_CODE):
        return (len(CHAT_TEXTS[slot % CHAT_TURN_LEN]) + CHAT_TOKEN_CHARS - 1) // CHAT_TOKEN_CHARS
    return 6 if k == CHAT_KIND_TABLE else 1


_CHAT_STARTS = []
_CHAT_TOTAL = 0
for _i in range(CHAT_TURN_LEN):
    _CHAT_STARTS.append(_CHAT_TOTAL)
    _CHAT_TOTAL += chat_block_tokens(_i)

_CHAT_DOING = (b"Reading", b"Writing", b"Writing", b"Writing code", b"Filling the table", b"Drawing", b"Waiting")


def chat_token_after(count_in):
    count = 1 if count_in < 1 else count_in
    idx = count - 1
    turn, within = divmod(idx, _CHAT_TOTAL)
    b = CHAT_TURN_LEN - 1
    while _CHAT_STARTS[b] > within:
        b -= 1
    return count, turn * CHAT_TURN_LEN + b, within - _CHAT_STARTS[b] + 1


def make_avatar_bytes(idx):
    pal = (
        (0xEF, 0x44, 0x44, 0x7F, 0x1D, 0x1D), (0xF9, 0x73, 0x16, 0x7C, 0x2D, 0x12),
        (0xEA, 0xB3, 0x08, 0x71, 0x3F, 0x12), (0x22, 0xC5, 0x5E, 0x14, 0x53, 0x2D),
        (0x14, 0xB8, 0xA6, 0x13, 0x4E, 0x4A), (0x3B, 0x82, 0xF6, 0x1E, 0x3A, 0x8A),
        (0x8B, 0x5C, 0xF6, 0x4C, 0x1D, 0x95), (0xEC, 0x48, 0x99, 0x83, 0x18, 0x43),
    )
    c = pal[idx % 8]
    buf = bytearray(AVATAR_SIZE * AVATAR_SIZE * 4)
    den = AVATAR_SIZE * 2 - 2
    o = 0
    for y in range(AVATAR_SIZE):
        for x in range(AVATAR_SIZE):
            t = ((x + y) * 255) // den
            inv = 255 - t
            buf[o] = (c[0] * inv + c[3] * t) // 255
            buf[o + 1] = (c[1] * inv + c[4] * t) // 255
            buf[o + 2] = (c[2] * inv + c[5] * t) // 255
            buf[o + 3] = 255
            o += 4
    return bytes(buf)


def make_gif_bytes(f):
    size = 32
    angle = f * 6.283185307179586 / 8.0
    dx, dy = math.cos(angle) * 9.0, math.sin(angle) * 9.0
    buf = bytearray(size * size * 4)
    o = 0
    for y in range(size):
        py = y + 0.5 - 16.0
        for x in range(size):
            px = x + 0.5 - 16.0
            dist = math.hypot(px, py)
            dot = math.hypot(px - dx, py - dy)
            if dot <= 4.0:
                buf[o:o + 4] = b"\x60\xa5\xfa\xff"
            elif abs(dist - 9.0) <= 2.0:
                buf[o:o + 4] = b"\x33\x41\x55\xff"
            else:
                buf[o:o + 4] = b"\x0f\x17\x2a\xff"
            o += 4
    return bytes(buf)


class Swatches:
    def __init__(self):
        self.white = make_brush(0xFFFFFFFF); self.black = make_brush(0xFF000000)
        self.ink = make_brush(0xFF0F172A); self.body = make_brush(0xFF334155); self.muted = make_brush(0xFF64748B)
        self.hairline = make_brush(0xFFE2E8F0); self.up = make_brush(0xFF15803D); self.down = make_brush(0xFFB91C1C)
        self.surface = make_brush(0xFFF1F5F9); self.top_bar = make_brush(0xFF0F172A); self.subtitle = make_brush(0xFF94A3B8)
        self.wall_bg = make_brush(WALL_BACKGROUND_ARGB); self.layer_bg = make_brush(0xC01E293B); self.nested_bg = make_brush(0xE6FFFFFF)
        self.pile_opaque = make_brush(PW_PILE_OPAQUE_ARGB); self.chat_bg = make_brush(CHAT_BG_ARGB)
        self.chat_user = make_brush(CHAT_USER_ARGB); self.chat_panel = make_brush(CHAT_PANEL_ARGB)
        self.draw_hairline = _draw_brush(0xFFE2E8F0)
        self.palette = [make_brush(c) for c in PALETTE_ARGB]
        self.chip_bg = [make_brush(c) for c in CHIP_BG_ARGB]
        self.gradient_end = [make_brush(c) for c in GRADIENT_END_ARGB]
        self.pile_trans = [make_brush((c & 0x00FFFFFF) | (PW_PILE_ALPHA << 24)) for c in PALETTE_ARGB]
        self.draw_palette = [_draw_brush(c) for c in PALETTE_ARGB]
        self.draw_chart_pens = [_draw_pen(c, PW_CHART_STROKE) for c in PALETTE_ARGB]
        self.level_bg = [make_brush(LEVEL_BG_ARGB[0]), make_brush(LEVEL_BG_ARGB[1])]


def make_text(sz, fg, bold):
    tb = _create(T_TEXT)
    _set_f64(tb, P_FONT_SIZE, sz); _set_handle(tb, P_FG, fg)
    if bold:
        set_b(tb, P_FONT_WEIGHT, b"Bold")
    return tb


def make_paragraph(sz, fg, max_lines, bold):
    tb = make_text(sz, fg, bold)
    _set_f64(tb, P_LINE_HEIGHT, sz * 1.4); _set_i64(tb, P_MAX_LINES, max_lines)
    _set_i64(tb, P_WRAPPING, WRAP_WRAP); set_b(tb, P_TRIMMING, b"CharacterEllipsis")
    return tb


def make_top_bar(sw, title_b):
    t = make_text(16.0, sw.white, True); set_b(t, P_TEXT, title_b)
    sub = make_text(11.0, sw.subtitle, False); set_b(sub, P_TEXT, b"FerroUI Python Bindings")
    col = _create(T_STACK); _set_i64(col, P_VALIGN, VALIGN_CENTER)
    _add_child(col, t); _add_child(col, sub)
    bar = _create(T_BORDER); _set_f64(bar, P_HEIGHT, 56.0); _set_handle(bar, P_BG, sw.top_bar)
    set_thickness(bar, P_PADDING, 16.0, 0.0, 16.0, 0.0); _add_child(bar, col)
    _release(t); _release(sub); _release(col)
    return bar


# Custom controls & ctypes callbacks
_RENDER_FN = _c.CFUNCTYPE(_c.c_int32, _c.c_void_p, _c.c_uint64, _c.c_int64)
_BAR_POOL = []
_SPARK_POOL = []
_CHARTS_POOL = []


@_RENDER_FN
def _bar_render_cb(data, obj, ctx):
    if not data:
        return 0
    st = _BAR_POOL[data - 1]
    bw = _bounds_w(obj); bh = _bounds_h(obj)
    if bw <= 0.0 or bh <= 0.0:
        return 0
    if st[0] == 0:
        share = ticker_share(st[4], st[5], st[6], st[7], st[9])
    else:
        share = ((st[9] * 3 + st[8] * 37) % 1000) / 1000.0
    r = st[1]
    rc = _draw_rect(ctx, 0.0, 0.0, bw, bh, r, r, st[2], 0)
    if rc != 0:
        return rc
    fw = bw * share
    if fw > 0.0:
        return _draw_rect(ctx, 0.0, 0.0, fw, bh, r, r, st[3], 0)
    return 0


@_RENDER_FN
def _spark_render_cb(data, obj, ctx):
    if not data:
        return 0
    st = _SPARK_POOL[data - 1]
    w = _bounds_w(obj); h = _bounds_h(obj)
    if w <= 0.0 or h <= 0.0:
        return 0
    step = w / (SPARK_POINTS - 1)
    ab = _path_begin(FERRO_FILL_NONZERO)
    sb = _path_begin(FERRO_FILL_NONZERO)
    if ab <= 0 or sb <= 0:
        return 0
    _path_figure(ab, 0.0, h, True)
    card, frame = st[0], st[1]
    sin = math.sin
    phase = (frame + card * 7.0) * 0.11
    for i in range(SPARK_POINTS):
        px = i * step
        py = h * (0.5 - 0.38 * sin(i * 0.32 + phase) - 0.08 * sin(i * 1.7 + card))
        _path_line_to(ab, px, py)
        if i == 0:
            _path_figure(sb, px, py, False)
        else:
            _path_line_to(sb, px, py)
    _path_line_to(ab, w, h)
    _path_end_figure(ab, True)
    _path_end_figure(sb, False)
    ag = _path_finish(ab); sg = _path_finish(sb)
    if ag:
        _draw_geom(ctx, ag, st[2], 0); _release(ag)
    if sg:
        _draw_geom(ctx, sg, 0, st[3]); _release(sg)
    return 0


@_RENDER_FN
def _charts_render_cb(data, obj, ctx):
    if not data:
        return 0
    geoms, pens = _CHARTS_POOL[data - 1]
    for g, p in zip(geoms, pens):
        if g:
            _draw_geom(ctx, g, 0, p)
    return 0


def register_classes():
    bar_cls = _class_register(b"PyCranposeBar", 13, FERRO_BASE_CONTROL)
    bar_fp = _property_register(bar_cls, b"Frame", 5, FERRO_SIGNAL_I64, 0.0, b"", FERRO_PROP_AFFECTS_RENDER)
    check_rc(_class_on_render(bar_cls, _c.cast(_bar_render_cb, _c.c_void_p).value), "bar_render")
    spark_cls = _class_register(b"PyCranposeSparkline", 19, FERRO_BASE_CONTROL)
    spark_fp = _property_register(spark_cls, b"Frame", 5, FERRO_SIGNAL_I64, 0.0, b"", FERRO_PROP_AFFECTS_RENDER)
    check_rc(_class_on_render(spark_cls, _c.cast(_spark_render_cb, _c.c_void_p).value), "spark_render")
    charts_cls = _class_register(b"PyCranposeCharts", 16, FERRO_BASE_CONTROL)
    check_rc(_class_on_render(charts_cls, _c.cast(_charts_render_cb, _c.c_void_p).value), "charts_render")
    return bar_cls, bar_fp, spark_cls, spark_fp, charts_cls


def make_tile(sw, w, h, text_h, pad, bg, idx, keep):
    lbl = make_text(text_h * 0.30, sw.white, True)
    val = make_text(text_h * 0.26, sw.white, False)
    dot = text_h * 0.22
    spot = _create(T_BORDER)
    _set_f64(spot, P_WIDTH, dot); _set_f64(spot, P_HEIGHT, dot)
    set_corner(spot, dot * 0.5); _set_i64(spot, P_VALIGN, VALIGN_CENTER)
    line = _create(T_STACK); _set_i64(line, P_ORIENT, ORIENT_HORIZONTAL); _set_f64(line, P_SPACING, dot * 0.5)
    _add_child(line, spot); _add_child(line, val)
    content = _create(T_STACK); _add_child(content, lbl); _add_child(content, line)
    b = _create(T_BORDER); _set_f64(b, P_WIDTH, w); _set_f64(b, P_HEIGHT, h)
    set_corner(b, WALL_CORNER); set_thickness(b, P_PADDING, pad, pad, pad, pad); _set_bool(b, P_CLIP, True)
    if bg:
        _set_handle(b, P_BG, bg)
    _add_child(b, content)
    if idx >= 0:
        set_b(lbl, P_TEXT, wall_label_b(idx)); set_b(val, P_TEXT, wall_value_b(idx))
        _set_handle(spot, P_BG, sw.chip_bg[(idx // 8) % 8])
    _release(line); _release(content)
    if keep:
        return (b, lbl, val, spot)
    _release(lbl); _release(val); _release(spot)
    return (b, 0, 0, 0)


def bind_tile(sw, th, idx, bg):
    set_b(th[1], P_TEXT, wall_label_b(idx)); set_b(th[2], P_TEXT, wall_value_b(idx))
    _set_handle(th[3], P_BG, sw.chip_bg[(idx // 8) % 8])
    if bg:
        _set_handle(th[0], P_BG, bg)


# ==================== SCREEN 1: STILL WALL ====================
class WallScreen:
    def __init__(self, sw, tier, use_signals):
        tidx = max(1, min(20, tier)) - 1
        self.tw, self.th = WALL_W[tidx], WALL_H[tidx]
        self.columns = max(1, int(math.floor((WALL_WIDTH - WALL_GAP) / (self.tw + WALL_GAP))))
        rows = max(1, int(math.floor((WALL_HEIGHT - WALL_GAP) / (self.th + WALL_GAP))))
        self.tiles = self.columns * rows
        self.use_signals = use_signals
        self.clock = make_text(WALL_CLOCK_TEXT, sw.white, False)
        set_thickness(self.clock, P_MARGIN, 8.0, 0.0, 8.0, 0.0)
        _set_i64(self.clock, P_VALIGN, VALIGN_CENTER); _set_i64(self.clock, P_GRID_ROW, 1)
        wall = _create(T_CANVAS); _set_bool(wall, P_CLIP, True); _set_i64(wall, P_GRID_ROW, 2)
        pad = self.th * 0.06
        for i in range(self.tiles):
            tb = make_tile(sw, self.tw, self.th, self.th, pad, sw.palette[i % 8], i, False)[0]
            _set_f64(tb, P_CLEFT, WALL_GAP + (i % self.columns) * (self.tw + WALL_GAP))
            _set_f64(tb, P_CTOP, WALL_GAP + (i // self.columns) * (self.th + WALL_GAP))
            _add_child(wall, tb); _release(tb)
        self.cursor_shift = _create(T_TRANSLATE)
        cur = _create(T_BORDER); _set_f64(cur, P_WIDTH, self.tw); _set_f64(cur, P_HEIGHT, self.th)
        set_corner(cur, WALL_CORNER); _set_handle(cur, P_BORDER_BRUSH, sw.white)
        set_thickness(cur, P_BORDER_THICK, WALL_CURSOR_WIDTH, WALL_CURSOR_WIDTH, WALL_CURSOR_WIDTH, WALL_CURSOR_WIDTH)
        _set_handle(cur, P_RTRANSFORM, self.cursor_shift); _add_child(wall, cur); _release(cur)
        self.root = _create(T_GRID); _set_handle(self.root, P_BG, sw.wall_bg); set_b(self.root, P_ROW_DEFS, b"56,24,*")
        top = make_top_bar(sw, b"Still wall")
        _add_child(self.root, top); _add_child(self.root, self.clock); _add_child(self.root, wall)
        _release(top); _release(wall)
        if use_signals:
            self.sig_tbl = SignalTable(64)
            self.sig_clk = self.sig_tbl.create_text(); self.sig_clk.bind(self.clock, P_TEXT)
            self.sig_x = self.sig_tbl.create_f64(); self.sig_x.bind(self.cursor_shift, P_X)
            self.sig_y = self.sig_tbl.create_f64(); self.sig_y.bind(self.cursor_shift, P_Y)
        self.on_frame(0)

    def on_frame(self, frame):
        clk = f"frame {frame:06d}".encode("ascii")
        ci = (frame * 37) % max(1, self.tiles)
        cx = WALL_GAP + (ci % self.columns) * (self.tw + WALL_GAP)
        cy = WALL_GAP + (ci // self.columns) * (self.th + WALL_GAP)
        if self.use_signals:
            self.sig_clk.set(clk); self.sig_x.set(cx); self.sig_y.set(cy); self.sig_tbl.apply()
        else:
            set_b(self.clock, P_TEXT, clk); _set_f64(self.cursor_shift, P_X, cx); _set_f64(self.cursor_shift, P_Y, cy)


# ==================== SCREEN 2: GAUNTLET ====================
class GauntletScreen:
    def __init__(self, sw, cls, tier_idx, dpi, use_signals):
        self.sw = sw
        self.tier = GAUNTLET_TIERS[max(1, min(16, tier_idx)) - 1]
        self.cols, s, n_tickers, depth, n_layers, layer_rows = self.tier
        self.scale = dpi; self.tscale = s; self.cls = cls; self.use_signals = use_signals
        self.last_first_row = -1
        if use_signals:
            self.sig_tbl = SignalTable(256)
        self.posts = make_posts()
        self.avatars = []
        for i in range(AVATAR_COUNT):
            px = make_avatar_bytes(i)
            self.avatars.append(_bitmap_from_pixels(AVATAR_SIZE, AVATAR_SIZE, FERRO_PIXEL_RGBA8888, FERRO_ALPHA_OPAQUE, AVATAR_SIZE * 4, px, len(px)))
        self.spark_fills = []; self.spark_pens = []
        for i in range(8):
            rgb = PALETTE_ARGB[i] & 0x00FFFFFF
            _PACK_STOPS(_STOPS_BUF, 0, 0.0, rgb | (0x40 << 24), 1.0, rgb)
            self.spark_fills.append(_draw_linear_grad(0.0, 0.0, 0.0, 1.0, _STOPS_PTR, 2, 0))
            self.spark_pens.append(_draw_pen(PALETTE_ARGB[i], 1.5 * s))

        ticker_panel = _create(T_WRAP); _set_f64(ticker_panel, P_ITEM_SP, 4.0 * s); _set_f64(ticker_panel, P_LINE_SP, 4.0 * s)
        set_thickness(ticker_panel, P_MARGIN, 8.0 * s, 8.0 * s, 8.0 * s, 8.0 * s)
        raw_t = make_tickers(n_tickers)
        self.tickers = []
        bar_cls, _, spark_cls, _, _ = cls
        for i, (sym_b, base_c, swing_c, step, phase) in enumerate(raw_t):
            sym = make_text(10.0 * s, sw.ink, True); set_b(sym, P_TEXT, sym_b); _set_i64(sym, P_VALIGN, VALIGN_CENTER)
            price = make_text(10.0 * s, sw.body, False); _set_i64(price, P_VALIGN, VALIGN_CENTER)
            change = make_text(10.0 * s, sw.up, False); _set_i64(change, P_VALIGN, VALIGN_CENTER)
            bar_obj = _create(bar_cls); _set_f64(bar_obj, P_WIDTH, 20.0 * s); _set_f64(bar_obj, P_HEIGHT, 4.0 * s); _set_i64(bar_obj, P_VALIGN, VALIGN_CENTER)
            bar_st = [0, 2.0 * s, sw.draw_hairline, sw.draw_palette[i % 8], base_c, swing_c, step, phase, 0, 0]
            _BAR_POOL.append(bar_st)
            _object_set_data(bar_obj, len(_BAR_POOL), None)
            row = _create(T_STACK); _set_i64(row, P_ORIENT, ORIENT_HORIZONTAL); _set_f64(row, P_SPACING, 4.0 * s)
            _add_child(row, sym); _add_child(row, price); _add_child(row, change); _add_child(row, bar_obj)
            b = _create(T_BORDER); _set_handle(b, P_BG, sw.white); set_corner(b, 6.0 * s)
            set_thickness(b, P_PADDING, 6.0 * s, 3.0 * s, 6.0 * s, 3.0 * s)
            _add_child(b, row); _add_child(ticker_panel, b)
            _release(sym); _release(row); _release(b)
            self.tickers.append([base_c, swing_c, step, phase, price, change, bar_obj, bar_st, True])

        sets = 3 if s <= 0.16 else (2 if s <= 0.45 else 1)
        list_stack = _create(T_STACK); self.list_shift = _create(T_TRANSLATE)
        _set_handle(list_stack, P_RTRANSFORM, self.list_shift)
        self.card_rows = []; self.cluster_rows = []
        cols_def = (b"," + fmt4(8.0 * s) + b",").join([b"*"] * self.cols)
        cl_cols = (b"," + fmt4(2.0 * s) + b",").join([b"*"] * 3)
        shadow = b"0 " + fmt4(s) + b" " + fmt4(3.0 * s) + b" 0 #3D000000"
        flbl = (b"likes", b"replies", b"shares")

        for _ in range(sets):
            for _ in range(5):
                cr_root = _create(T_GRID); set_thickness(cr_root, P_MARGIN, 8.0 * s, 0.0, 8.0 * s, 8.0 * s)
                set_b(cr_root, P_COL_DEFS, cols_def)
                cards = []
                for c in range(self.cols):
                    av = _create(T_IMAGE); _set_f64(av, P_WIDTH, 32.0 * s); _set_f64(av, P_HEIGHT, 32.0 * s); _set_i64(av, P_STRETCH, STRETCH_UNIFORM_TO_FILL)
                    avc = _create(T_BORDER); set_corner(avc, 16.0 * s); _set_bool(avc, P_CLIP, True); _set_i64(avc, P_VALIGN, VALIGN_CENTER)
                    set_thickness(avc, P_MARGIN, 0.0, 0.0, 8.0 * s, 0.0); _add_child(avc, av)
                    title = make_paragraph(13.0 * s, sw.ink, 2, True)
                    sub = make_text(11.0 * s, sw.muted, False); _set_i64(sub, P_MAX_LINES, 1); set_b(sub, P_TRIMMING, b"CharacterEllipsis")
                    ht = _create(T_STACK); _set_i64(ht, P_VALIGN, VALIGN_CENTER); _add_child(ht, title); _add_child(ht, sub); _set_i64(ht, P_GRID_COL, 1)
                    hdr = _create(T_GRID); set_b(hdr, P_COL_DEFS, b"Auto,*"); _add_child(hdr, avc); _add_child(hdr, ht); _release(avc); _release(ht)
                    body = make_paragraph(12.0 * s, sw.body, 4, False)
                    prog_obj = _create(bar_cls); _set_f64(prog_obj, P_HEIGHT, 6.0 * s); _set_i64(prog_obj, P_VALIGN, VALIGN_CENTER)
                    prog_st = [1, 3.0 * s, sw.draw_hairline, sw.draw_palette[0], 0, 0, 0, 0, 0, 0]
                    _BAR_POOL.append(prog_st); _object_set_data(prog_obj, len(_BAR_POOL), None)
                    pct = make_text(10.0 * s, sw.muted, False); _set_i64(pct, P_VALIGN, VALIGN_CENTER)
                    set_thickness(pct, P_MARGIN, 6.0 * s, 0.0, 0.0, 0.0); _set_i64(pct, P_GRID_COL, 1)
                    prow = _create(T_GRID); set_b(prow, P_COL_DEFS, b"*,Auto"); _add_child(prow, prog_obj); _add_child(prow, pct)
                    spark_obj = _create(spark_cls); _set_f64(spark_obj, P_HEIGHT, 36.0 * s)
                    spark_st = [0, 0, self.spark_fills[0], self.spark_pens[0]]
                    _SPARK_POOL.append(spark_st); _object_set_data(spark_obj, len(_SPARK_POOL), None)
                    cflow = _create(T_WRAP); _set_f64(cflow, P_ITEM_SP, 4.0 * s); _set_f64(cflow, P_LINE_SP, 4.0 * s)
                    chip_b = []; chip_t = []
                    for _ in range(3):
                        ct = make_text(10.0 * s, sw.ink, False)
                        cb = _create(T_BORDER); set_corner(cb, 10.0 * s); set_thickness(cb, P_PADDING, 8.0 * s, 3.0 * s, 8.0 * s, 3.0 * s)
                        _add_child(cb, ct); _add_child(cflow, cb); chip_b.append(cb); chip_t.append(ct)
                    footer = _create(T_GRID); set_b(footer, P_COL_DEFS, b"*,1,*,1,*")
                    stats = []
                    for k in range(3):
                        if k > 0:
                            div = _create(T_BORDER); _set_handle(div, P_BG, sw.hairline); _set_i64(div, P_GRID_COL, k * 2 - 1)
                            _add_child(footer, div); _release(div)
                        st_tb = make_text(12.0 * s, sw.ink, True); _set_i64(st_tb, P_HALIGN, HALIGN_CENTER)
                        fl = make_text(9.0 * s, sw.muted, False); set_b(fl, P_TEXT, flbl[k]); _set_i64(fl, P_HALIGN, HALIGN_CENTER)
                        ctr = _create(T_STACK); _add_child(ctr, st_tb); _add_child(ctr, fl); _set_i64(ctr, P_GRID_COL, k * 2)
                        _add_child(footer, ctr); _release(fl); _release(ctr); stats.append(st_tb)
                    col = _create(T_STACK); _set_f64(col, P_SPACING, 6.0 * s)
                    _add_child(col, hdr); _add_child(col, body); _add_child(col, prow); _add_child(col, spark_obj); _add_child(col, cflow); _add_child(col, footer)
                    _release(hdr); _release(prow); _release(cflow); _release(footer)
                    fbox = _create(T_BORDER); _set_handle(fbox, P_BG, sw.white); _set_handle(fbox, P_BORDER_BRUSH, sw.hairline)
                    set_thickness(fbox, P_BORDER_THICK, 1.0, 1.0, 1.0, 1.0); set_corner(fbox, 12.0 * s)
                    pi = max(0.0, 10.0 * s - 1.0); set_thickness(fbox, P_PADDING, pi, pi, pi, pi); set_b(fbox, P_BOX_SHADOW, shadow)
                    _add_child(fbox, col); _release(col)
                    hot = make_text(9.0 * s, sw.white, True); set_b(hot, P_TEXT, b"HOT")
                    badge = _create(T_BORDER); _set_handle(badge, P_BG, sw.palette[0]); set_corner(badge, 8.0 * s)
                    set_thickness(badge, P_PADDING, 6.0 * s, 2.0 * s, 6.0 * s, 2.0 * s)
                    _set_i64(badge, P_HALIGN, HALIGN_RIGHT); _set_i64(badge, P_VALIGN, VALIGN_TOP)
                    set_thickness(badge, P_MARGIN, 6.0 * s, 6.0 * s, 6.0 * s, 6.0 * s); _set_f64(badge, P_OPACITY, 0.9)
                    badge_tilt = _create(T_ROTATE); _set_handle(badge, P_RTRANSFORM, badge_tilt); _add_child(badge, hot); _release(hot)
                    cp = _create(T_PANEL); _set_i64(cp, P_VALIGN, VALIGN_TOP); _add_child(cp, fbox); _add_child(cp, badge); _release(fbox)
                    _set_i64(cp, P_GRID_COL, c * 2); _add_child(cr_root, cp); _release(cp)
                    cards.append([av, title, sub, body, prog_obj, pct, spark_obj, chip_b, chip_t, stats, badge, badge_tilt, prog_st, spark_st, True, 0])
                self.card_rows.append((cr_root, cards))
                _add_child(list_stack, cr_root)
            chips = []; inner = 0
            for rem in range(depth + 1):
                row = _create(T_GRID); set_b(row, P_COL_DEFS, cl_cols)
                for c in range(3):
                    txt = make_text(9.0 * s, sw.white, False); _set_i64(txt, P_WRAPPING, WRAP_WRAP)
                    b = _create(T_BORDER); set_corner(b, 2.0 * s); _set_i64(b, P_VALIGN, VALIGN_TOP); _set_i64(b, P_GRID_COL, c * 2)
                    _add_child(b, txt); _add_child(row, b); chips.append((b, txt, rem, c))
                st = _create(T_STACK); _set_f64(st, P_SPACING, s); _add_child(st, row); _release(row)
                if inner:
                    _add_child(st, inner); _release(inner)
                view = _create(T_BORDER); _set_handle(view, P_BG, sw.level_bg[rem % 2]); set_corner(view, 4.0 * s)
                set_thickness(view, P_PADDING, 3.0 * s, s, s, s); _add_child(view, st); _release(st); inner = view
            set_thickness(inner, P_MARGIN, 8.0 * s, 0.0, 8.0 * s, 8.0 * s)
            self.cluster_rows.append((inner, chips)); _add_child(list_stack, inner)

        viewport = _create(T_BORDER); _set_bool(viewport, P_CLIP, True); _add_child(viewport, list_stack); _release(list_stack)
        area = _create(T_GRID); _set_bool(area, P_CLIP, True); _set_i64(area, P_GRID_ROW, 1); _add_child(area, viewport); _release(viewport)

        self.layers = []
        for l in range(n_layers):
            title = make_text(13.0, sw.white, True); set_b(title, P_TEXT, f"Stacked layer {l + 1}".encode("ascii"))
            cells = _create(T_STACK); _set_f64(cells, P_SPACING, 3.0)
            for r in range(layer_rows):
                line = _create(T_STACK); _set_i64(line, P_ORIENT, ORIENT_HORIZONTAL); _set_f64(line, P_SPACING, 3.0)
                for c in range(LAYER_COLUMNS):
                    cell = r * LAYER_COLUMNS + c
                    lbl = make_text(9.0, sw.white, False); set_b(lbl, P_TEXT, str(cell + 1).encode("ascii"))
                    _set_i64(lbl, P_HALIGN, HALIGN_CENTER); _set_i64(lbl, P_VALIGN, VALIGN_CENTER)
                    bc = _create(T_BORDER); _set_handle(bc, P_BG, sw.palette[(l * 3 + cell) % 8])
                    set_corner(bc, 4.0); _set_f64(bc, P_WIDTH, 22.0); _set_f64(bc, P_HEIGHT, 22.0)
                    _add_child(bc, lbl); _add_child(line, bc); _release(lbl); _release(bc)
                _add_child(cells, line); _release(line)
            hd = make_text(11.0, sw.ink, True); set_b(hd, P_TEXT, f"Nested in layer {l + 1}".encode("ascii"))
            nb = make_text(11.0, sw.body, False); set_b(nb, P_TEXT, b"Tilts against its panel")
            nl = _create(T_STACK); _set_f64(nl, P_SPACING, 2.0); _add_child(nl, hd); _add_child(nl, nb)
            nested = _create(T_BORDER); _set_handle(nested, P_BG, sw.nested_bg); set_corner(nested, 8.0); set_thickness(nested, P_PADDING, 8.0, 8.0, 8.0, 8.0)
            ntilt = _create(T_ROTATE); _set_handle(nested, P_RTRANSFORM, ntilt); _add_child(nested, nl); _release(hd); _release(nb); _release(nl)
            col = _create(T_STACK); _set_f64(col, P_SPACING, 8.0); _add_child(col, title); _add_child(col, cells); _add_child(col, nested)
            _release(title); _release(cells); _release(nested)
            tilt = _create(T_ROTATE); inner_b = _create(T_BORDER); _set_f64(inner_b, P_WIDTH, 220.0); _set_handle(inner_b, P_BG, sw.layer_bg)
            set_corner(inner_b, 12.0); set_thickness(inner_b, P_PADDING, 10.0, 10.0, 10.0, 10.0); _set_handle(inner_b, P_RTRANSFORM, tilt)
            _add_child(inner_b, col); _release(col)
            shift = _create(T_TRANSLATE); outer = _create(T_BORDER); _set_i64(outer, P_HALIGN, HALIGN_LEFT); _set_i64(outer, P_VALIGN, VALIGN_TOP)
            _set_handle(outer, P_RTRANSFORM, shift); _add_child(outer, inner_b); _release(inner_b); _add_child(area, outer); _release(outer)
            if use_signals:
                st = self.sig_tbl.create_f64(); st.bind(tilt, P_ANGLE)
                sx = self.sig_tbl.create_f64(); sx.bind(shift, P_X)
                sy = self.sig_tbl.create_f64(); sy.bind(shift, P_Y)
                sn = self.sig_tbl.create_f64(); sn.bind(ntilt, P_ANGLE)
                self.layers.append((l, tilt, shift, ntilt, st, sx, sy, sn))
            else:
                self.layers.append((l, tilt, shift, ntilt, None, None, None, None))

        self.content = _create(T_GRID); set_b(self.content, P_ROW_DEFS, b"Auto,*")
        _set_i64(self.content, P_HALIGN, HALIGN_LEFT); _set_i64(self.content, P_GRID_ROW, 1)
        _add_child(self.content, ticker_panel); _add_child(self.content, area); _release(ticker_panel); _release(area)
        self.root = _create(T_GRID); _set_handle(self.root, P_BG, sw.surface); set_b(self.root, P_ROW_DEFS, b"56,*")
        top = make_top_bar(sw, b"Gauntlet"); _add_child(self.root, top); _add_child(self.root, self.content); _release(top)
        if use_signals:
            self.sig_w = self.sig_tbl.create_f64(); self.sig_w.bind(self.content, P_WIDTH)
            self.sig_sy = self.sig_tbl.create_f64(); self.sig_sy.bind(self.list_shift, P_Y)
        self.on_frame(0)

    def on_frame(self, frame):
        sw = self.sw
        wf = 0.92 + 0.08 * triangle(frame * 3, 200) / 100.0
        w = math.floor(WIN_WIDTH * self.scale * wf + 0.5) / self.scale
        row_pitch = 180.0 * self.tscale
        scroll_y = frame * GAUNTLET_SCROLL_PER_FRAME
        first_row = int(scroll_y / row_pitch)
        sub_y = -(scroll_y - first_row * row_pitch)
        if self.use_signals:
            self.sig_w.set(w); self.sig_sy.set(sub_y)
        else:
            _set_f64(self.content, P_WIDTH, w); _set_f64(self.list_shift, P_Y, sub_y)

        if first_row != self.last_first_row:
            self.last_first_row = first_row
            posts = self.posts; avatars = self.avatars; fills = self.spark_fills; pens = self.spark_pens
            for r, (_, cards) in enumerate(self.card_rows):
                fc = (first_row + r) * self.cols
                for c, cv in enumerate(cards):
                    card = fc + c
                    p = posts[card % POST_COUNT]
                    cv[15] = card
                    _set_handle(cv[0], P_SOURCE, avatars[card % AVATAR_COUNT])
                    set_b(cv[1], P_TEXT, p[1]); set_b(cv[2], P_TEXT, p[3]); set_b(cv[3], P_TEXT, p[2])
                    cv[12][8] = card; cv[12][3] = sw.draw_palette[card % 8]
                    cv[13][0] = card; cv[13][2] = fills[p[0] % 8]; cv[13][3] = pens[p[0] % 8]
                    cb, ct, st = cv[7], cv[8], cv[9]
                    _set_handle(cb[0], P_BG, sw.chip_bg[p[5]]); set_b(ct[0], P_TEXT, p[4]); _set_handle(ct[0], P_FG, sw.gradient_end[p[5]])
                    _set_handle(cb[1], P_BG, sw.chip_bg[p[7]]); set_b(ct[1], P_TEXT, p[6]); _set_handle(ct[1], P_FG, sw.gradient_end[p[7]])
                    _set_handle(cb[2], P_BG, sw.chip_bg[p[9]]); set_b(ct[2], P_TEXT, p[8]); _set_handle(ct[2], P_FG, sw.gradient_end[p[9]])
                    set_b(st[0], P_TEXT, p[10]); set_b(st[1], P_TEXT, p[11]); set_b(st[2], P_TEXT, p[12])
                    vis = (card % 5) == 0; cv[14] = vis; _set_bool(cv[10], P_VISIBLE, vis)
            for ci, (_, chips) in enumerate(self.cluster_rows):
                cl = first_row // CARD_ROWS_PER_CLUSTER + ci
                for b, txt, rem, cidx in chips:
                    set_b(txt, P_TEXT, f"C{cl}.L{rem}.{cidx}".encode("ascii"))
                    _set_handle(b, P_BG, sw.palette[(rem + cidx + cl) % 8])

        bar_fp, spark_fp = self.cls[1], self.cls[3]
        for t in self.tickers:
            base_c = t[0]
            cents = ticker_cents(base_c, t[1], t[2], t[3], frame)
            a = -cents if cents < 0 else cents
            pb = f"{'-' if cents < 0 else ''}{a // 100}.{a % 100:02d}".encode("ascii")
            set_b(t[4], P_TEXT, pb)
            bp = int((cents - base_c) * 10000 / base_c)
            ab = -bp if bp < 0 else bp
            cb = f"{'-' if bp < 0 else '+'}{ab // 100}.{ab % 100:02d}%".encode("ascii")
            set_b(t[5], P_TEXT, cb)
            is_up = cents >= base_c
            if is_up != t[8]:
                t[8] = is_up; _set_handle(t[5], P_FG, sw.up if is_up else sw.down)
            t[7][9] = frame; _set_i64(t[6], bar_fp, frame)

        for _, cards in self.card_rows:
            for cv in cards:
                card = cv[15]
                pct = ((frame * 3 + card * 37) % 1000) // 10
                set_b(cv[5], P_TEXT, f"{pct}%".encode("ascii"))
                cv[12][9] = frame; _set_i64(cv[4], bar_fp, frame)
                cv[13][1] = frame; _set_i64(cv[6], spark_fp, frame)
                if cv[14]:
                    _set_f64(cv[11], P_ANGLE, triangle(frame * 2 + card * 30, 40) * 0.5 - 5.0)

        for l, tilt, shift, ntilt, st, sx, sy, sn in self.layers:
            deg = triangle(frame + l * 29, 48) * 0.5 - 6.0
            lx = float(48 + 28 * l + triangle(frame * 2 + l * 37, 160) - 40)
            ly = float(48 + 72 * l + triangle(frame + l * 53, 120) - 30)
            if self.use_signals:
                st.set(deg); sx.set(lx); sy.set(ly); sn.set(-deg)
            else:
                _set_f64(tilt, P_ANGLE, deg); _set_f64(shift, P_X, lx); _set_f64(shift, P_Y, ly); _set_f64(ntilt, P_ANGLE, -deg)
        if self.use_signals:
            self.sig_tbl.apply()


# ==================== SCREEN 3: PATCHWORK + CHAT ====================
def make_patch_box(pw, ph):
    c = _create(T_CANVAS); _set_f64(c, P_WIDTH, pw); _set_f64(c, P_HEIGHT, ph); _set_bool(c, P_CLIP, True)
    return c


def make_scroll_row_batched(enc, cols, tw, th, row):
    enc.reset()
    pad, dot = th * 0.06, th * 0.22
    pad_b, cor_b = fmt4(pad), fmt4(WALL_CORNER)
    mar_b = fmt4(PW_GAP) + b",0,0," + fmt4(PW_GAP)
    dr_b = fmt4(dot * 0.5)
    enc.open(T_STACK, 0).i64(P_ORIENT, ORIENT_HORIZONTAL).f64(P_SPACING, PW_GAP).str_bytes(P_MARGIN, mar_b)
    for c in range(cols):
        idx = row * cols + c
        enc.open(T_BORDER, 0).f64(P_WIDTH, tw).f64(P_HEIGHT, th) \
           .str_bytes(P_CORNER, cor_b).str_bytes(P_PADDING, pad_b).bool_(P_CLIP, True).str_bytes(P_BG, PALETTE_HEX_B[idx % 8]) \
           .open(T_STACK, 0) \
           .open(T_TEXT, 0).f64(P_FONT_SIZE, th * 0.30).str_bytes(P_FG, b"#FFFFFFFF").str_bytes(P_FONT_WEIGHT, b"Bold").str_bytes(P_TEXT, wall_label_b(idx)).close() \
           .open(T_STACK, 0).i64(P_ORIENT, ORIENT_HORIZONTAL).f64(P_SPACING, dot * 0.5) \
           .open(T_BORDER, 0).f64(P_WIDTH, dot).f64(P_HEIGHT, dot).str_bytes(P_CORNER, dr_b).i64(P_VALIGN, VALIGN_CENTER).str_bytes(P_BG, CHIP_BG_HEX_B[(idx // 8) % 8]).close() \
           .open(T_TEXT, 0).f64(P_FONT_SIZE, th * 0.26).str_bytes(P_FG, b"#FFFFFFFF").str_bytes(P_TEXT, wall_value_b(idx)).close() \
           .close().close().close()
    enc.close()
    host = _create(T_BORDER)
    enc.commit(host)
    return host


def para_patch(buf, word, num):
    if num < 0 or num >= 100000:
        return
    o = word * 6
    buf[o + 4] = 48 + num % 10; num //= 10
    buf[o + 3] = 48 + num % 10; num //= 10
    buf[o + 2] = 48 + num % 10; num //= 10
    buf[o + 1] = 48 + num % 10; num //= 10
    buf[o + 0] = 48 + num % 10


class PatchworkScreen:
    def __init__(self, sw, cls, tier, use_signals):
        self.sw = sw; self.use_signals = use_signals
        if use_signals:
            self.sig_tbl = SignalTable(64)
        tidx = max(1, min(20, tier)) - 1
        tw, th = WALL_W[tidx], WALL_H[tidx]
        area_h = WIN_HEIGHT - 56.0 - WALL_CLOCK_HEIGHT
        self.pw = math.floor((WIN_WIDTH - CHAT_WIDTH) / PW_PATCH_COLUMNS)
        self.ph = math.floor(area_h / PW_PATCH_ROWS)
        self.pt_cols = max(1, int(math.floor((self.pw - PW_GAP) / (tw + PW_GAP))))
        self.pt_rows = max(1, int(math.floor((self.ph - PW_GAP) / (th + PW_GAP))))
        self.tw, self.th = tw, th
        pad = th * 0.06; pt_count = self.pt_cols * self.pt_rows

        self.clock = make_text(WALL_CLOCK_TEXT, sw.white, False)
        set_thickness(self.clock, P_MARGIN, 8.0, 0.0, 8.0, 0.0); _set_i64(self.clock, P_VALIGN, VALIGN_CENTER); _set_i64(self.clock, P_GRID_ROW, 1)
        patches = _create(T_CANVAS)

        # 0. Still
        p0 = make_patch_box(self.pw, self.ph)
        for i in range(pt_count):
            tb = make_tile(sw, tw, th, th, pad, sw.palette[i % 8], i, False)[0]
            _set_f64(tb, P_CLEFT, PW_GAP + (i % self.pt_cols) * (tw + PW_GAP))
            _set_f64(tb, P_CTOP, PW_GAP + (i // self.pt_cols) * (th + PW_GAP))
            _add_child(p0, tb); _release(tb)
        _set_f64(p0, P_CLEFT, 0.0); _set_f64(p0, P_CTOP, 0.0); _add_child(patches, p0); _release(p0)

        # 1. Charts
        p1 = make_patch_box(self.pw, self.ph)
        chc = max(1, self.pt_cols // 2); chr_ = max(1, self.pt_rows // 2)
        chw, chh = 2.0 * tw + PW_GAP, 2.0 * th + PW_GAP
        step = chw / (PW_CHART_POINTS - 1)
        geoms = []; pens = []
        sin = math.sin
        for i in range(chc * chr_):
            ox = PW_GAP + (i % chc) * (chw + PW_GAP)
            oy = PW_GAP + (i // chc) * (chh + PW_GAP)
            pb = _path_begin(FERRO_FILL_NONZERO)
            for pt in range(PW_CHART_POINTS):
                at = pt * 0.125
                val = 0.5 + 0.38 * sin(at * 0.32 + i * 0.77) + 0.08 * sin(at * 1.7 + i)
                px, py = ox + pt * step, oy + chh * (1.0 - val)
                if pt == 0:
                    _path_figure(pb, px, py, False)
                else:
                    _path_line_to(pb, px, py)
            _path_end_figure(pb, False)
            geoms.append(_path_finish(pb)); pens.append(sw.draw_chart_pens[i % 8])
        _CHARTS_POOL.append((geoms, pens))
        ch_obj = _create(cls[4]); _set_f64(ch_obj, P_WIDTH, self.pw); _set_f64(ch_obj, P_HEIGHT, self.ph)
        _object_set_data(ch_obj, len(_CHARTS_POOL), None); _add_child(p1, ch_obj); _release(ch_obj)
        _set_f64(p1, P_CLEFT, self.pw); _set_f64(p1, P_CTOP, 0.0); _add_child(patches, p1); _release(p1)

        # 2. Recolor
        p2 = make_patch_box(self.pw, self.ph)
        self.recolor_tiles = []
        for i in range(pt_count):
            c = (i + (i // self.pt_cols) // self.pt_rows) % 8
            tb = make_tile(sw, tw, th, th, pad, sw.palette[c], i, False)[0]
            _set_f64(tb, P_CLEFT, PW_GAP + (i % self.pt_cols) * (tw + PW_GAP))
            _set_f64(tb, P_CTOP, PW_GAP + (i // self.pt_cols) * (th + PW_GAP))
            _add_child(p2, tb); self.recolor_tiles.append(tb)
        _set_f64(p2, P_CLEFT, self.pw * 2.0); _set_f64(p2, P_CTOP, 0.0); _add_child(patches, p2); _release(p2)

        # 3. Cards
        self.cards_patch = make_patch_box(self.pw, self.ph)
        cr = max(1, self.pt_rows // 4); ch = th + cr * (th + PW_GAP)
        sl = max(1, int((self.ph - PW_GAP) / (ch + PW_GAP)))
        self.cards_spec = (self.pt_cols, cr, sl, ch)
        self.card_places = sl + 1; self.card_moves = -1
        self.card_placed = [-1] * self.card_places
        self.card_pool = []
        for _ in range(self.card_places):
            title = make_text(th * 0.30, sw.white, True)
            hdr = _create(T_BORDER); _set_f64(hdr, P_WIDTH, self.pt_cols * tw + (self.pt_cols - 1) * PW_GAP); _set_f64(hdr, P_HEIGHT, th)
            set_corner(hdr, WALL_CORNER); set_thickness(hdr, P_PADDING, pad, pad, pad, pad); _set_bool(hdr, P_CLIP, True); _add_child(hdr, title)
            root = _create(T_STACK); _set_f64(root, P_SPACING, PW_GAP); set_thickness(root, P_MARGIN, PW_GAP, 0.0, PW_GAP, 0.0)
            shift = _create(T_TRANSLATE); _set_handle(root, P_RTRANSFORM, shift); _add_child(root, hdr)
            tiles = []
            for _ in range(cr):
                line = _create(T_STACK); _set_i64(line, P_ORIENT, ORIENT_HORIZONTAL); _set_f64(line, P_SPACING, PW_GAP)
                for _ in range(self.pt_cols):
                    tile = make_tile(sw, tw, th, th, pad, 0, -1, True); _add_child(line, tile[0]); tiles.append(tile)
                _add_child(root, line); _release(line)
            self.card_pool.append([-1, root, hdr, title, shift, tiles, False])
        _set_f64(self.cards_patch, P_CLEFT, 0.0); _set_f64(self.cards_patch, P_CTOP, self.ph); _add_child(patches, self.cards_patch)

        # 4. Reorder
        p4 = make_patch_box(self.pw, self.ph)
        self.reorder_count = max(1, (pt_count * 2) // 5); self.reorder_swapped = -1
        self.reorder_wrap = _create(T_WRAP); _set_f64(self.reorder_wrap, P_ITEM_SP, PW_GAP); _set_f64(self.reorder_wrap, P_LINE_SP, PW_GAP)
        for i in range(self.reorder_count):
            units = ((((i & 0xFFFFFFFF) * 2654435761) & 0xFFFFFFFF) >> 22) % 3 + 1
            tb = make_tile(sw, units * tw + (units - 1) * PW_GAP, th, th, pad, sw.palette[i % 8], i, False)[0]
            _add_child(self.reorder_wrap, tb); _release(tb)
        rf = _create(T_BORDER); _set_f64(rf, P_WIDTH, self.pw); _set_f64(rf, P_HEIGHT, self.ph)
        set_thickness(rf, P_PADDING, PW_GAP, PW_GAP, PW_GAP, PW_GAP); _add_child(rf, self.reorder_wrap); _add_child(p4, rf); _release(rf)
        _set_f64(p4, P_CLEFT, self.pw); _set_f64(p4, P_CTOP, self.ph); _add_child(patches, p4); _release(p4)

        # 5. Deep
        p5 = make_patch_box(self.pw, self.ph)
        self.deep_cols, self.deep_rows = chc, chr_
        self.deep_numbers = []
        for i in range(chc * chr_):
            num = make_text(th * 0.30, sw.white, True)
            set_b(num, P_TEXT, f"{(i * 7 + (i // chc) // chr_) % 1000:03d}".encode("ascii"))
            inner = num
            for lv in range(PW_DEPTH - 1, -1, -1):
                nest = _create(T_BORDER); _set_handle(nest, P_BG, sw.palette[(i + lv) % 8])
                set_thickness(nest, P_PADDING, pad, pad, pad, pad); _add_child(nest, inner)
                if inner != num:
                    _release(inner)
                inner = nest
            _set_f64(inner, P_WIDTH, chw); _set_f64(inner, P_HEIGHT, chh)
            _set_f64(inner, P_CLEFT, PW_GAP + (i % chc) * (chw + PW_GAP)); _set_f64(inner, P_CTOP, PW_GAP + (i // chc) * (chh + PW_GAP))
            _add_child(p5, inner); _release(inner); self.deep_numbers.append(num)
        _set_f64(p5, P_CLEFT, self.pw * 2.0); _set_f64(p5, P_CTOP, self.ph); _add_child(patches, p5); _release(p5)

        # 6. Scroll
        p6 = make_patch_box(self.pw, self.ph)
        self.scroll_total = 100000 // max(1, self.pt_cols); self.scroll_visible = self.pt_rows; self.scroll_last_first = 0
        self.scroll_stack = _create(T_STACK); set_thickness(self.scroll_stack, P_MARGIN, 0.0, PW_GAP, 0.0, 0.0)
        self.scroll_enc = FrameEncoder()
        self.scroll_rows = []
        for r in range(self.scroll_visible):
            h = make_scroll_row_batched(self.scroll_enc, self.pt_cols, tw, th, r)
            _add_child(self.scroll_stack, h); self.scroll_rows.append(h)
        _add_child(p6, self.scroll_stack); _set_f64(p6, P_CLEFT, 0.0); _set_f64(p6, P_CTOP, self.ph * 2.0); _add_child(patches, p6); _release(p6)

        # 7. Paragraph (zero-copy bytearray)
        p7 = make_patch_box(self.pw, self.ph)
        self.para_words = pt_count * 3; self.para_changed = 0
        self.para_buf = bytearray(self.para_words * 6 - 1 if self.para_words > 0 else 1)
        self.para_len = self.para_words * 6 - 1 if self.para_words > 0 else 0
        for w in range(self.para_words):
            if w > 0:
                self.para_buf[w * 6 - 1] = 32
            para_patch(self.para_buf, w, 0 if w == 0 else w)
        self.para_ptr = _c.byref(_B1.from_buffer(self.para_buf))
        self.para_text = make_text(th * 0.30, sw.white, False)
        _set_f64(self.para_text, P_LINE_HEIGHT, th * 0.30 * 1.4); _set_f64(self.para_text, P_WIDTH, self.pw - 2.0 * PW_GAP)
        _set_i64(self.para_text, P_WRAPPING, WRAP_WRAP); _set_f64(self.para_text, P_CLEFT, PW_GAP); _set_f64(self.para_text, P_CTOP, PW_GAP)
        _set_str_void(self.para_text, P_TEXT, self.para_ptr, self.para_len)
        _add_child(p7, self.para_text); _set_f64(p7, P_CLEFT, self.pw); _set_f64(p7, P_CTOP, self.ph * 2.0); _add_child(patches, p7); _release(p7)

        # 8. Pile
        p8 = make_patch_box(self.pw, self.ph)
        pic = max(1, self.pt_cols - 1); pir = max(1, self.pt_rows - 1)
        self.pile_count = pic * pir; self.pile_tiles = []
        for i in range(self.pile_count):
            tb = make_tile(sw, chw, chh, th, 0.0, sw.pile_trans[i % 8], i, False)[0]
            _set_f64(tb, P_CLEFT, PW_GAP + (i % pic) * (tw + PW_GAP)); _set_f64(tb, P_CTOP, PW_GAP + (i // pic) * (th + PW_GAP))
            _add_child(p8, tb); self.pile_tiles.append(tb)
        self.pile_opaque = 0; _set_handle(self.pile_tiles[0], P_BG, sw.pile_opaque)
        _set_f64(p8, P_CLEFT, self.pw * 2.0); _set_f64(p8, P_CTOP, self.ph * 2.0); _add_child(patches, p8); _release(p8)

        # 9. Chat pane
        self.chat_gif_bmps = []
        for f in range(8):
            gpx = make_gif_bytes(f)
            self.chat_gif_bmps.append(_bitmap_from_pixels(32, 32, FERRO_PIXEL_RGBA8888, FERRO_ALPHA_OPAQUE, 128, gpx, len(gpx)))
        self.chat_list_stack = _create(T_STACK); set_thickness(self.chat_list_stack, P_MARGIN, 8.0, 8.0, 8.0, 0.0)
        self.chat_slots = []; self.chat_token_count = 0; self.chat_last_block = -1
        for i in range(CHAT_TURN_LEN):
            k = chat_block_kind(i)
            if k == CHAT_KIND_USER:
                tb = make_text(CHAT_TEXT, sw.white, False); set_b(tb, P_TEXT, CHAT_TEXTS[i])
                _set_f64(tb, P_LINE_HEIGHT, CHAT_TEXT * 1.4); _set_i64(tb, P_WRAPPING, WRAP_WRAP)
                b = _create(T_BORDER); _set_handle(b, P_BG, sw.chat_user); set_corner(b, 10.0)
                set_thickness(b, P_PADDING, 10.0, 6.0, 10.0, 6.0); _set_i64(b, P_HALIGN, HALIGN_RIGHT); set_thickness(b, P_MARGIN, 0.0, 0.0, 0.0, 8.0)
                _add_child(b, tb); self.chat_slots.append([b, tb, 0, k, -1, 999999, 0, None])
            elif k in (CHAT_KIND_HEADING, CHAT_KIND_PARAGRAPH):
                sz = CHAT_HEADING_TEXT if k == CHAT_KIND_HEADING else CHAT_TEXT
                tb = make_text(sz, sw.white, k == CHAT_KIND_HEADING); _set_f64(tb, P_LINE_HEIGHT, sz * 1.4); _set_i64(tb, P_WRAPPING, WRAP_WRAP)
                set_thickness(tb, P_MARGIN, 0.0, 0.0, 0.0, 8.0); self.chat_slots.append([tb, tb, 0, k, -1, 999999, 0, None])
            elif k == CHAT_KIND_CODE:
                tb = make_text(CHAT_CODE_TEXT, sw.white, False); _set_f64(tb, P_LINE_HEIGHT, CHAT_CODE_TEXT * 1.4); _set_i64(tb, P_WRAPPING, WRAP_WRAP)
                b = _create(T_BORDER); _set_handle(b, P_BG, sw.chat_panel); set_corner(b, 6.0)
                set_thickness(b, P_PADDING, 8.0, 8.0, 8.0, 8.0); set_thickness(b, P_MARGIN, 0.0, 0.0, 0.0, 8.0)
                _add_child(b, tb); self.chat_slots.append([b, tb, 0, k, -1, 999999, 0, None])
            elif k == CHAT_KIND_GIF:
                img = _create(T_IMAGE); _set_f64(img, P_WIDTH, CHAT_GIF_SIZE); _set_f64(img, P_HEIGHT, CHAT_GIF_SIZE)
                _set_handle(img, P_SOURCE, self.chat_gif_bmps[0]); set_thickness(img, P_MARGIN, 0.0, 0.0, 0.0, 8.0)
                self.chat_slots.append([img, 0, img, k, -1, 999999, 0, None])
            elif k == CHAT_KIND_BUTTONS:
                row = _create(T_STACK); _set_i64(row, P_ORIENT, ORIENT_HORIZONTAL); _set_f64(row, P_SPACING, 6.0); set_thickness(row, P_MARGIN, 0.0, 0.0, 0.0, 8.0)
                for lbl_b in (b"Apply", b"Show diff", b"Dismiss"):
                    btn = _create(T_BUTTON); set_b(btn, P_CONTENT, lbl_b); _add_child(row, btn); _release(btn)
                self.chat_slots.append([row, 0, 0, k, -1, 999999, 0, None])
            else:
                st = _create(T_STACK); set_thickness(st, P_MARGIN, 0.0, 0.0, 0.0, 8.0); trows = []
                for r in range(6):
                    line = _create(T_GRID); set_b(line, P_COL_DEFS, b"*,*,*,*")
                    for c in range(4):
                        cell = make_text(CHAT_CODE_TEXT, sw.white, r == 0); set_b(cell, P_TEXT, TABLE_CELLS[r][c])
                        _set_f64(cell, P_LINE_HEIGHT, CHAT_CODE_TEXT * 1.4); _set_i64(cell, P_GRID_COL, c); _add_child(line, cell); _release(cell)
                    b = _create(T_BORDER)
                    if r == 0 or (r % 2) == 1:
                        _set_handle(b, P_BG, sw.chat_panel)
                    set_thickness(b, P_PADDING, 6.0, 3.0, 6.0, 3.0); _add_child(b, line); _release(line); trows.append(b)
                self.chat_slots.append([st, 0, 0, k, -1, 999999, 0, trows])
        self.chat_scroller = _create(T_SCROLLER); _set_i64(self.chat_scroller, P_VSCROLL, SCROLL_HIDDEN); _set_i64(self.chat_scroller, P_HSCROLL, SCROLL_DISABLED)
        _add_child(self.chat_scroller, self.chat_list_stack)
        self.chat_spinner_tilt = _create(T_ROTATE)
        sp = _create(T_BORDER); _set_f64(sp, P_WIDTH, CHAT_SPINNER_SIZE); _set_f64(sp, P_HEIGHT, CHAT_SPINNER_SIZE)
        set_corner(sp, CHAT_SPINNER_SIZE * 0.5); _set_handle(sp, P_BORDER_BRUSH, sw.palette[5]); set_thickness(sp, P_BORDER_THICK, 2.5, 2.5, 2.5, 2.5)
        _set_handle(sp, P_RTRANSFORM, self.chat_spinner_tilt)
        self.chat_status_tb = make_text(CHAT_TEXT, sw.white, False); _set_f64(self.chat_status_tb, P_LINE_HEIGHT, CHAT_TEXT * 1.4)
        sline = _create(T_STACK); _set_i64(sline, P_ORIENT, ORIENT_HORIZONTAL); _set_f64(sline, P_SPACING, 6.0)
        set_thickness(sline, P_MARGIN, 8.0, 0.0, 8.0, 0.0); _set_i64(sline, P_VALIGN, VALIGN_CENTER)
        _add_child(sline, sp); _add_child(sline, self.chat_status_tb); _release(sp)
        sbar = _create(T_BORDER); _set_handle(sbar, P_BG, sw.chat_panel); _set_i64(sbar, P_GRID_ROW, 1); _add_child(sbar, sline); _release(sline)
        croot = _create(T_GRID); _set_f64(croot, P_WIDTH, CHAT_WIDTH); _set_handle(croot, P_BG, sw.chat_bg)
        set_b(croot, P_ROW_DEFS, b"*,28"); _set_i64(croot, P_GRID_COL, 1); _add_child(croot, self.chat_scroller); _add_child(croot, sbar); _release(sbar)
        body = _create(T_GRID); set_b(body, P_COL_DEFS, b"*,320"); _set_i64(body, P_GRID_ROW, 2)
        _add_child(body, patches); _add_child(body, croot); _release(patches); _release(croot)
        self.root = _create(T_GRID); _set_handle(self.root, P_BG, sw.wall_bg); set_b(self.root, P_ROW_DEFS, b"56,24,*")
        top = make_top_bar(sw, b"Patchwork"); _add_child(self.root, top); _add_child(self.root, self.clock); _add_child(self.root, body)
        _release(top); _release(body)
        if use_signals:
            self.sig_clk = self.sig_tbl.create_text(); self.sig_clk.bind(self.clock, P_TEXT)
            self.sig_spin = self.sig_tbl.create_f64(); self.sig_spin.bind(self.chat_spinner_tilt, P_ANGLE)
        self.on_frame(0)

    def _bind_chat_slot(self, slot, block_idx, shown):
        k = slot[3]
        if k in (CHAT_KIND_HEADING, CHAT_KIND_PARAGRAPH, CHAT_KIND_CODE):
            full = CHAT_TEXTS[block_idx % CHAT_TURN_LEN]
            flen = len(full)
            now = flen if shown >= flen else min(flen, shown * CHAT_TOKEN_CHARS)
            turn = block_idx // CHAT_TURN_LEN
            if slot[4] == turn and slot[5] == now:
                return
            slot[4], slot[5] = turn, now
            pfx = f"// #{turn % 100000:05d}\n".encode("ascii") if k == CHAT_KIND_CODE else f"#{turn % 100000:05d} ".encode("ascii")
            set_b(slot[1], P_TEXT, pfx + full[:now])
        elif k == CHAT_KIND_TABLE:
            cnt = 0 if shown < 0 else (6 if shown > 6 else shown)
            while slot[6] > cnt:
                slot[6] -= 1; _remove_child(slot[0], slot[7][slot[6]])
            while slot[6] < cnt:
                _add_child(slot[0], slot[7][slot[6]]); slot[6] += 1

    def on_frame(self, frame):
        sw = self.sw
        clk = f"frame {frame:06d}".encode("ascii")
        spin = frame * CHAT_SPIN_DEGREES
        if self.use_signals:
            self.sig_clk.set(clk); self.sig_spin.set(spin)
        else:
            set_b(self.clock, P_TEXT, clk); _set_f64(self.chat_spinner_tilt, P_ANGLE, spin)

        # 2. Recolor
        rf = ((self.pt_rows - (frame % self.pt_rows)) % self.pt_rows) * self.pt_cols
        for idx in range(rf, rf + self.pt_cols):
            c = (idx + (idx // self.pt_cols + frame) // self.pt_rows) % 8
            _set_handle(self.recolor_tiles[idx], P_BG, sw.palette[c])

        # 3. Cards
        moves = frame // PW_CARD_FRAMES
        cc, cr, cs, ch = self.cards_spec
        if moves != self.card_moves:
            self.card_moves = moves
            begun = moves * PW_CARD_FRAMES
            wanted = []
            for p in range(self.card_places):
                wid, _, ok = cards_place(cc, cr, cs, ch, p, begun)
                wanted.append(wid if ok else -1)
            for pc in self.card_pool:
                if pc[6] and pc[0] not in wanted:
                    _remove_child(self.cards_patch, pc[1]); pc[6] = False; pc[0] = -1
            total_t = cc * cr
            for p, wid in enumerate(wanted):
                if wid < 0:
                    self.card_placed[p] = -1; continue
                found = -1
                for pi, pc in enumerate(self.card_pool):
                    if pc[6] and pc[0] == wid:
                        found = pi; break
                if found < 0:
                    for pi, pc in enumerate(self.card_pool):
                        if not pc[6]:
                            found = pi; break
                    if found >= 0:
                        pc = self.card_pool[found]; pc[0] = wid
                        _set_handle(pc[2], P_BG, sw.gradient_end[wid % 8])
                        set_b(pc[3], P_TEXT, f"Group {wid % 100000:05d}".encode("ascii"))
                        for i, th in enumerate(pc[5]):
                            tidx = (wid * total_t + i) % 100000
                            bind_tile(sw, th, tidx, sw.palette[tidx % 8])
                        _add_child(self.cards_patch, pc[1]); pc[6] = True
                if found >= 0:
                    _set_i64(self.card_pool[found][1], P_ZINDEX, p)
                self.card_placed[p] = found
        for p, pi in enumerate(self.card_placed):
            if pi >= 0:
                _, top, ok = cards_place(cc, cr, cs, ch, p, frame)
                _set_f64(self.card_pool[pi][4], P_Y, top if ok else -ch)

        # 4. Reorder
        if self.reorder_count >= 2:
            swap = (frame * PW_JUMP) % max(1, self.reorder_count - 1)
            prev = self.reorder_swapped
            if swap != prev:
                if prev >= 0:
                    _panel_move_child(self.reorder_wrap, prev, prev + 1)
                _panel_move_child(self.reorder_wrap, swap, swap + 1)
                self.reorder_swapped = swap

        # 5. Deep
        df = ((self.deep_rows - (frame % self.deep_rows)) % self.deep_rows) * self.deep_cols
        for idx in range(df, df + self.deep_cols):
            num = (idx * 7 + (idx // self.deep_cols + frame) // self.deep_rows) % 1000
            set_b(self.deep_numbers[idx], P_TEXT, f"{num:03d}".encode("ascii"))

        # 6. Scroll
        first = frame % (max(0, self.scroll_total - self.scroll_visible) + 1)
        if first != self.scroll_last_first:
            if first == self.scroll_last_first + 1 and self.scroll_visible > 0:
                old = self.scroll_rows.pop(0)
                FrameEncoder.clear(old); _remove_child(self.scroll_stack, old); _release(old)
                nr = make_scroll_row_batched(self.scroll_enc, self.pt_cols, self.tw, self.th, first + self.scroll_visible - 1)
                _add_child(self.scroll_stack, nr); self.scroll_rows.append(nr)
            else:
                for old in self.scroll_rows:
                    FrameEncoder.clear(old); _remove_child(self.scroll_stack, old); _release(old)
                self.scroll_rows = []
                for r in range(self.scroll_visible):
                    nr = make_scroll_row_batched(self.scroll_enc, self.pt_cols, self.tw, self.th, first + r)
                    _add_child(self.scroll_stack, nr); self.scroll_rows.append(nr)
            self.scroll_last_first = first

        # 7. Paragraph
        para_patch(self.para_buf, self.para_changed, self.para_changed)
        self.para_changed = (frame * PW_JUMP) % max(1, self.para_words)
        para_patch(self.para_buf, self.para_changed, frame % 100000)
        _set_str_void(self.para_text, P_TEXT, self.para_ptr, self.para_len)

        # 8. Pile
        _set_handle(self.pile_tiles[self.pile_opaque], P_BG, sw.pile_trans[self.pile_opaque % 8])
        self.pile_opaque = (frame * PW_JUMP) % self.pile_count
        _set_handle(self.pile_tiles[self.pile_opaque], P_BG, sw.pile_opaque)

        # 9. Chat
        _set_handle(self.chat_slots[11][2], P_SOURCE, self.chat_gif_bmps[(frame // CHAT_GIF_HOLD) % 8])
        self.chat_token_count += CHAT_TOKENS_PER_FRAME
        cnt, blk, shw = chat_token_after(self.chat_token_count)
        doing = _CHAT_DOING[chat_block_kind(blk % CHAT_TURN_LEN)]
        set_b(self.chat_status_tb, P_TEXT, doing + f"... ({cnt % 1000000:06d} tokens)".encode("ascii"))
        before = self.chat_last_block; self.chat_last_block = blk
        if before >= 0 and before != blk:
            self._bind_chat_slot(self.chat_slots[before % CHAT_TURN_LEN], before, 999999)
        if blk < CHAT_TURN_LEN and blk > before:
            for b in range(before + 1, min(blk + 1, CHAT_TURN_LEN)):
                _add_child(self.chat_list_stack, self.chat_slots[b][0])
        self._bind_chat_slot(self.chat_slots[blk % CHAT_TURN_LEN], blk, shw)
        set_b(self.chat_scroller, P_OFFSET, b"0,100000")

        if self.use_signals:
            self.sig_tbl.apply()


def compute_overtime(samples):
    n = len(samples)
    if n <= 0:
        return (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0)
    s = sorted(samples)
    mean_ms = sum(samples) / n
    p50 = s[n // 2]
    p95 = s[min(n - 1, math.ceil((n - 1) * 0.95))]
    p99 = s[min(n - 1, math.ceil((n - 1) * 0.99))]
    max_ms = s[-1]
    win = min(ROLLING_WINDOW, n)
    wsum = sum(samples[:win]); worst = wsum / win
    for i in range(win, n):
        wsum += samples[i] - samples[i - win]
        m = wsum / win
        if m > worst:
            worst = m
    q = max(1, n // 4)
    early = sum(samples[:q]) / q; late = sum(samples[n - q:]) / q
    drift = late / early if early > 1e-6 else 1.0
    thresh = max(p50 * 2.0, p50 + 4.0)
    spikes = sum(1 for x in samples if x > thresh)
    return (mean_ms, p50, p95, p99, max_ms, worst, drift, spikes * 100.0 / n, spikes)


def main():
    scenario = os.environ.get("PERF_SCENARIO") or "gauntlet"
    def_tier = 20 if scenario == "wall" else (17 if scenario == "patchwork" else 16)
    tier = int(os.environ.get("PERF_TIER") or def_tier)
    mode = os.environ.get("PERF_MODE") or "direct"
    use_signals = mode == "signals"
    warmup = int(os.environ.get("GATE_WARMUP") or 60)
    frames = int(os.environ.get("GATE_FRAMES") or 240)
    scale = float(os.environ.get("GATE_SCALE") or 2.0)
    capture_path = os.environ.get("PERF_CAPTURE_PATH") or ""

    check_rc(_headless_init(0, 0), "headless_init")
    init_ids()
    sw = Swatches()
    cls = register_classes()

    window = _create(T_WINDOW)
    perf = time.perf_counter_ns
    t_setup0 = perf()
    if scenario == "wall":
        scr = WallScreen(sw, tier, use_signals)
    elif scenario == "patchwork":
        scr = PatchworkScreen(sw, cls, tier, use_signals)
    else:
        scr = GauntletScreen(sw, cls, tier, scale, use_signals)

    _set_handle(window, P_CONTENT, scr.root); _show(window)
    check_rc(_headless_resize(window, WIN_WIDTH, WIN_HEIGHT, scale), "resize")
    _headless_render(window)
    setup_ms = (perf() - t_setup0) / 1e6

    for k in range(1, warmup + 1):
        scr.on_frame(k); _headless_render(window)
    rendered_before = _headless_render(window)
    mut_s = [0.0] * frames; eng_s = [0.0] * frames; wall_s = [0.0] * frames
    rendered_after = rendered_before
    on_frame = scr.on_frame
    for i in range(frames):
        t0 = perf()
        on_frame(warmup + 1 + i)
        t1 = perf()
        rendered_after = _headless_render(window)
        t2 = perf()
        mut_s[i] = (t1 - t0) / 1e6
        eng_s[i] = (t2 - t1) / 1e6
        wall_s[i] = (t2 - t0) / 1e6

    if capture_path:
        cp_b = os.fsencode(capture_path)
        check_rc(_headless_png_write(window, cp_b, len(cp_b)), "png")

    live_handles = _handle_count()
    ms = compute_overtime(mut_s); es = compute_overtime(eng_s); ws = compute_overtime(wall_s)
    fps = 1000.0 / ws[0] if ws[0] > 1e-6 else 0.0
    bench = f"{scenario}/{tier}"
    print(
        f'PYTHON_GATE {{"bench":"{bench}","mode":"{mode}","frames":{frames},"warmup":{warmup},"scale":{scale:.1f},'
        f'"setup_ms":{setup_ms:.2f},"mutate_ms_per_frame":{ms[0]:.4f},"engine_ms_per_frame":{es[0]:.4f},'
        f'"wall_ms_per_frame":{ws[0]:.4f},"fps":{fps:.1f},"rendered":{rendered_after - rendered_before},"live_handles":{live_handles},'
        f'"wall_p50_ms":{ws[1]:.4f},"wall_p95_ms":{ws[2]:.4f},"wall_p99_ms":{ws[3]:.4f},"wall_max_ms":{ws[4]:.4f},'
        f'"mutate_p95_ms":{ms[2]:.4f},"engine_p95_ms":{es[2]:.4f},"worst_window_ms":{ws[5]:.4f},'
        f'"drift_ratio":{ws[6]:.4f},"spike_count":{ws[8]},"spike_pct":{ws[7]:.2f}}}'
    )
    print(
        f"{bench} ({mode}, {int(WIN_WIDTH * scale)}x{int(WIN_HEIGHT * scale)}): setup={setup_ms:.2f}ms | "
        f"mutate={ms[0]:.4f}ms + engine={es[0]:.4f}ms = wall={ws[0]:.4f}ms ({fps:.1f} fps) | "
        f"p50={ws[1]:.4f}ms p95={ws[2]:.4f}ms p99={ws[3]:.4f}ms max={ws[4]:.4f}ms worst16={ws[5]:.4f}ms "
        f"drift={ws[6]:.4f}x spikes={ws[7]:.2f}% | handles={live_handles}"
    )
    _release(window)


if __name__ == "__main__":
    main()
