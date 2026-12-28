-- LuaJIT 2.1 Cranpose benchmark suite over FerroUI Lua bindings (Issue #2558, Epic #2549).
-- Full 1:1 parity with samples/CApi/cranpose_bench/main.c: Still Wall, Gauntlet
-- (100% viewport fill, CharacterEllipsis, StackedLayers in content > area), and
-- Patchwork + Chat (O(1) panel_move_child, batched FrameEncoder ScrollPatch,
-- 6x4 TableBlock, 512-pt StreamGeometry Charts) in direct and shared-memory signal modes.

local ffi = require("ffi")
local bit = require("bit")
local math_floor = math.floor
local math_ceil = math.ceil
local math_abs = math.abs
local math_sin = math.sin
local math_cos = math.cos
local math_sqrt = math.sqrt
local string_format = string.format
local string_sub = string.sub
local string_byte = string.byte
local string_char = string.char
local table_concat = table.concat
local table_sort = table.sort

local script_dir = debug.getinfo(1, "S").source:sub(2):match("(.*/)") or "./"
package.path = script_dir .. "../../../../bindings/lua/full/?.lua;" .. package.path
local ferroui = require("ferroui")
local FrameEncoder = ferroui.FrameEncoder
local SignalTable = ferroui.SignalTable

ffi.cdef[[
  typedef struct { long tv_sec; long tv_nsec; } cp_lua_timespec;
  int clock_gettime(int clk_id, cp_lua_timespec *tp);
]]
local CLOCK_MONOTONIC = ffi.os == "OSX" and 6 or 1
local _ts = ffi.new("cp_lua_timespec[1]")
local function now_ns()
  ffi.C.clock_gettime(CLOCK_MONOTONIC, _ts)
  return tonumber(_ts[0].tv_sec) * 1e9 + tonumber(_ts[0].tv_nsec)
end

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
WALL_BACKGROUND_ARGB = 0xFF0F1220ULL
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
PW_PILE_OPAQUE_ARGB = 0xFF000000ULL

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
CHAT_BG_ARGB = 0xFF14182BULL
CHAT_USER_ARGB = 0xFF2B3A67ULL
CHAT_PANEL_ARGB = 0xFF0B0E1AULL
CHAT_TURN_LEN = 15
GAUNTLET_SCROLL_PER_FRAME = 3.0

-- Canonical FerroUI enum values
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

local PALETTE_ARGB = {
  [0] = 0xFFEF4444ULL, 0xFFF97316ULL, 0xFFEAB308ULL, 0xFF22C55EULL,
        0xFF14B8A6ULL, 0xFF3B82F6ULL, 0xFF8B5CF6ULL, 0xFFEC4899ULL,
}
local PALETTE_HEX = {
  [0] = "#FFEF4444", "#FFF97316", "#FFEAB308", "#FF22C55E",
        "#FF14B8A6", "#FF3B82F6", "#FF8B5CF6", "#FFEC4899",
}
local CHIP_BG_ARGB = {
  [0] = 0xFFFEE2E2ULL, 0xFFFFEDD5ULL, 0xFFFEF9C3ULL, 0xFFDCFCE7ULL,
        0xFFCCFBF1ULL, 0xFFDBEAFEULL, 0xFFEDE9FEULL, 0xFFFCE7F3ULL,
}
local CHIP_BG_HEX = {
  [0] = "#FFFEE2E2", "#FFFFEDD5", "#FFFEF9C3", "#FFDCFCE7",
        "#FFCCFBF1", "#FFDBEAFE", "#FFEDE9FE", "#FFFCE7F3",
}
local GRADIENT_END_ARGB = {
  [0] = 0xFF7F1D1DULL, 0xFF7C2D12ULL, 0xFF713F12ULL, 0xFF14532DULL,
        0xFF134E4AULL, 0xFF1E3A8AULL, 0xFF4C1D95ULL, 0xFF831843ULL,
}
local PILE_TRANS_ARGB = {
  [0] = 0x99EF4444ULL, 0x99F97316ULL, 0x99EAB308ULL, 0x9922C55EULL,
        0x9914B8A6ULL, 0x993B82F6ULL, 0x998B5CF6ULL, 0x99EC4899ULL,
}
local SPARK_TOP_ARGB = {
  [0] = 0x40EF4444ULL, 0x40F97316ULL, 0x40EAB308ULL, 0x4022C55EULL,
        0x4014B8A6ULL, 0x403B82F6ULL, 0x408B5CF6ULL, 0x40EC4899ULL,
}
local SPARK_BOT_ARGB = {
  [0] = 0x00EF4444ULL, 0x00F97316ULL, 0x00EAB308ULL, 0x0022C55EULL,
        0x0014B8A6ULL, 0x003B82F6ULL, 0x008B5CF6ULL, 0x00EC4899ULL,
}
local LEVEL_BG_ARGB = { [0] = 0xFFF1F5F9ULL, [1] = 0xFFE2E8F0ULL }

local WORDS = {
  [0] = "lorem", "ipsum", "dolor", "sit", "amet", "consectetur", "adipiscing", "elit",
  "sed", "do", "eiusmod", "tempor", "incididunt", "ut", "labore", "et", "dolore",
  "magna", "aliqua", "enim", "ad", "minim", "veniam", "quis", "nostrud",
  "exercitation", "ullamco", "laboris", "nisi", "aliquip", "ex", "ea", "commodo",
  "consequat", "duis", "aute", "irure", "in", "reprehenderit", "voluptate",
  "velit", "esse", "cillum", "fugiat", "nulla", "pariatur",
}
local FIRST_NAMES = {
  [0] = "Ada", "Linus", "Grace", "Alan", "Barbara", "Dennis", "Ken", "Margaret",
  "Edsger", "Donald", "Frances", "John", "Radia", "Tim", "Guido", "Bjarne",
}
local LAST_NAMES = {
  [0] = "Lovelace", "Torvalds", "Hopper", "Turing", "Liskov", "Ritchie", "Thompson", "Hamilton",
  "Dijkstra", "Knuth", "Allen", "McCarthy", "Perlman", "Berners", "Rossum", "Stroustrup",
}
local TAGS = {
  [0] = "#rust", "#kotlin", "#compose", "#android", "#gpu", "#layout",
  "#text", "#perf", "#wgpu", "#skia", "#ui", "#mobile",
}
local CHAT_TEXTS = {
  [0] = "Why does the list stutter when one row changes?",
  "What happens in a frame",
  "The list stutters because a small change starts a large amount of work. The row that changed shows a counter, and the counter gets a new value on every frame. The row measures its text again, which is right, because the text is new. The row then tells its parent that its size may have changed. The parent does not check whether the size really changed. It measures and places every one of its children again, the ones on the screen and the ones kept ready beyond its edges. Each child measures its own text again, although none of that text changed. A frame that should cost one row costs the whole list, and the cost grows with the number of rows, not with the size of the change.",
  "The profile shows the same thing from the other side. Most of the frame goes to text shaping, and nearly all of the shaped strings are equal to the strings of the frame before. The cache of shaped text does not help, because the list asks for each string at a width that differs by a fraction of a point from the width of the last frame, so every lookup misses. Drawing takes a small part of the frame and does not change, because the picture is almost the same.",
  "Three things to change",
  "- Give the row a fixed height. A row whose size cannot change needs no new layout of its parent, so the work stops at the row.",
  "- Round the width that the list passes to its rows to whole points. Equal strings then meet equal widths, and the cache of shaped text answers.",
  "- Read the counter in the draw phase where the toolkit allows it. A value that changes only what is drawn should not start composition or layout.",
  '// Measure only the row that changed.\nfn relayout(rows: &mut [Row], dirty: usize) -> f32 {\n    let row = &mut rows[dirty];\n    if row.width == 320.0 {\n        return row.height;\n    }\n    row.label = "measured";\n    row.height = row.measure(320.0);\n    row.height\n}\n\n// A row of fixed height ends the pass.\nfn place(rows: &mut [Row], first: usize) {\n    let mut top = 0.0;\n    for row in &mut rows[first..] {\n        row.top = top;\n        top = top + row.height;\n    }\n}\n',
  "With the boundary in place the frame lays out one row and leaves the others alone. I ran the list of two thousand rows before and after the change, on the same device and at the same scroll position. These are the passes of one frame, as the median of three hundred frames:",
  "",
  "",
  "Drawing is now the largest pass, and it did not move. The next step is to keep the drawing of the rows that did not change and to draw only the row with the counter. That needs a look at how the list records its rows, which I have not read yet. The picture above turns while the benchmark runs; it stops when the run ends. Tell me whether to apply the three changes, or to show the diff first.",
  "",
  "Waiting for your answer.",
}
local TABLE_CELLS = {
  [0] = { [0] = "Pass", "Before", "After", "Change" },
  { [0] = "Compose", "1.92 ms", "0.31 ms", "-84%" },
  { [0] = "Measure", "4.70 ms", "0.22 ms", "-95%" },
  { [0] = "Place", "1.18 ms", "0.09 ms", "-92%" },
  { [0] = "Draw", "2.46 ms", "2.41 ms", "-2%" },
  { [0] = "Frame", "10.26 ms", "3.03 ms", "-70%" },
}

local lib = ferroui.load()

local function check_rc(rc, ctx)
  if rc ~= 0 then
    io.stderr:write(string_format("cranpose_lua error (%d) in %s: %s\n", rc, ctx, ffi.string(lib.ferro_last_error())))
    os.exit(1)
  end
end

local function set_s(h, p, s)
  check_rc(lib.ferro_set_str(h, p, s, #s), "set_s")
end

local _val = ffi.new("FerroValue[1]")
local _stops = ffi.new("FerroGradientStop[2]")

local function set_thickness(h, p, l, t, r, b)
  _val[0].kind = 7
  _val[0].reserved = 0
  _val[0].data.quad[0] = l
  _val[0].data.quad[1] = t
  _val[0].data.quad[2] = r
  _val[0].data.quad[3] = b
  check_rc(lib.ferro_set_value(h, p, _val), "set_thickness")
end

local function set_corner(h, r)
  set_thickness(h, P_CORNER, r, r, r, r)
end

local function fmt4(v)
  return string_format("%.4g", v)
end

-- Cached type & property IDs (populated in init_ids)
P_CORNER = 0

local function init_ids()
  local tid = ferroui.type_id
  local pid = ferroui.property_id
  T_WINDOW = tid("Window"); T_GRID = tid("Grid"); T_STACK = tid("StackPanel")
  T_BORDER = tid("Border"); T_CANVAS = tid("Canvas"); T_PANEL = tid("Panel")
  T_WRAP = tid("WrapPanel"); T_TEXT = tid("TextBlock"); T_IMAGE = tid("Image")
  T_BUTTON = tid("Button"); T_SCROLLER = tid("ScrollViewer"); T_BRUSH = tid("SolidColorBrush")
  T_TRANSLATE = tid("TranslateTransform"); T_ROTATE = tid("RotateTransform")
  P_CONTENT = pid("Content"); P_BG = pid("Background"); P_FG = pid("Foreground")
  P_TEXT = pid("Text"); P_FONT_SIZE = pid("FontSize"); P_FONT_WEIGHT = pid("FontWeight")
  P_LINE_HEIGHT = pid("LineHeight"); P_MAX_LINES = pid("MaxLines"); P_WRAPPING = pid("TextWrapping")
  P_TRIMMING = pid("TextTrimming"); P_WIDTH = pid("Width"); P_HEIGHT = pid("Height")
  P_MARGIN = pid("Margin"); P_PADDING = pid("Padding"); P_CORNER = pid("CornerRadius")
  P_BORDER_BRUSH = pid("BorderBrush"); P_BORDER_THICK = pid("BorderThickness")
  P_BOX_SHADOW = pid("BoxShadow"); P_CLIP = pid("ClipToBounds"); P_OPACITY = pid("Opacity")
  P_VISIBLE = pid("IsVisible"); P_ORIENT = pid("Orientation"); P_SPACING = pid("Spacing")
  P_ITEM_SP = pid("ItemSpacing"); P_LINE_SP = pid("LineSpacing"); P_HALIGN = pid("HorizontalAlignment")
  P_VALIGN = pid("VerticalAlignment"); P_GRID_ROW = pid("Grid.Row"); P_GRID_COL = pid("Grid.Column")
  P_ROW_DEFS = pid("RowDefinitions"); P_COL_DEFS = pid("ColumnDefinitions"); P_CLEFT = pid("Canvas.Left")
  P_CTOP = pid("Canvas.Top"); P_ZINDEX = pid("ZIndex"); P_RTRANSFORM = pid("RenderTransform")
  P_X = pid("X"); P_Y = pid("Y"); P_ANGLE = pid("Angle"); P_COLOR = pid("Color")
  P_SOURCE = pid("Source"); P_STRETCH = pid("Stretch"); P_VSCROLL = pid("VerticalScrollBarVisibility")
  P_HSCROLL = pid("HorizontalScrollBarVisibility"); P_OFFSET = pid("Offset")
end

local function make_brush(argb)
  local b = lib.ferro_create(T_BRUSH)
  _val[0].kind = 6
  _val[0].reserved = 0
  _val[0].data.integer = argb
  check_rc(lib.ferro_set_value(b, P_COLOR, _val), "make_brush")
  return b
end

-- Deterministic RNG & math (exact 32-bit unsigned parity)
local function trunc(x)
  return x >= 0 and math_floor(x) or math_ceil(x)
end

local function rng_new(seed)
  local m = tonumber(ffi.cast("uint32_t", seed) * ffi.cast("uint32_t", 0x9E3779B9))
  local st = bit.bxor(m, 0xA5A5A5A5)
  if st == 0 then st = 1 end
  return { s = st }
end

local function rng_next(r)
  local x = r.s
  x = bit.bxor(x, bit.lshift(x, 13))
  x = bit.bxor(x, bit.rshift(x, 17))
  x = bit.bxor(x, bit.lshift(x, 5))
  r.s = x
  return x < 0 and (x + 4294967296) or x
end

local function rng_below(r, bound)
  return rng_next(r) % bound
end

local function rng_unit(r)
  local x = r.s
  x = bit.bxor(x, bit.lshift(x, 13))
  x = bit.bxor(x, bit.rshift(x, 17))
  x = bit.bxor(x, bit.lshift(x, 5))
  r.s = x
  return bit.rshift(x, 8) / 16777216.0
end

local function compact_count(v)
  if v >= 1000 then
    return string_format("%d.%dk", math_floor(v / 1000), math_floor((v % 1000) / 100))
  end
  return tostring(v)
end

local function build_sentence(r, min_w, max_w, dot)
  local count = min_w + rng_below(r, max_w - min_w + 1)
  local parts = {}
  for i = 1, count do
    local w = WORDS[rng_below(r, 46)]
    if i == 1 then
      w = string_char(string_byte(w, 1) - 32) .. string_sub(w, 2)
    end
    parts[i] = w
  end
  local s = table_concat(parts, " ")
  return dot and (s .. ".") or s
end

local function make_posts()
  local out = {}
  for i = 0, POST_COUNT - 1 do
    local r = rng_new(i + 1)
    local fn = FIRST_NAMES[rng_below(r, 16)]
    local ln = LAST_NAMES[rng_below(r, 16)]
    rng_below(r, 59)
    rng_below(r, 1000)
    local color = rng_below(r, 8)
    local title = build_sentence(r, 4, 8, false)
    local body = build_sentence(r, 22, 38, true)
    for _ = 1, BAR_COUNT do rng_unit(r) end
    local w0, w1, w2 = rng_below(r, 12), rng_below(r, 12), rng_below(r, 12)
    local sub = "by " .. fn .. " " .. ln .. " . " .. TAGS[w0]
    local s0 = compact_count(rng_below(r, 20000))
    local s1 = compact_count(rng_below(r, 20000))
    local s2 = compact_count(rng_below(r, 20000))
    rng_below(r, 20000)
    out[i] = { color, title, body, sub, TAGS[w0], w0 % 8, TAGS[w1], w1 % 8, TAGS[w2], w2 % 8, s0, s1, s2 }
  end
  return out
end

local GAUNTLET_TIERS = {
  { 1, 1.00, 8, 6, 1, 2 }, { 2, 0.85, 12, 8, 1, 2 }, { 2, 0.70, 16, 10, 2, 3 }, { 3, 0.60, 20, 12, 2, 3 },
  { 3, 0.50, 28, 14, 2, 4 }, { 4, 0.45, 36, 16, 3, 4 }, { 4, 0.40, 44, 20, 3, 5 }, { 5, 0.35, 56, 24, 3, 5 },
  { 6, 0.30, 72, 28, 4, 6 }, { 7, 0.27, 96, 32, 4, 6 }, { 8, 0.25, 120, 40, 4, 7 }, { 10, 0.20, 160, 48, 5, 7 },
  { 12, 0.18, 200, 56, 5, 8 }, { 14, 0.16, 240, 64, 5, 8 }, { 16, 0.14, 300, 72, 6, 9 }, { 20, 0.12, 400, 80, 6, 10 },
}
local WALL_W = { 64.0, 54.0, 46.0, 40.0, 34.0, 30.0, 26.0, 22.0, 19.0, 16.0, 14.0, 12.0, 10.0, 8.0, 7.0, 6.0, 5.0, 5.0, 4.0, 3.0 }
local WALL_H = { 40.0, 34.0, 29.0, 25.0, 21.0, 18.0, 16.0, 14.0, 12.0, 10.0, 9.0, 8.0, 7.0, 6.0, 5.0, 4.0, 4.0, 3.0, 3.0, 3.0 }

local function make_tickers(count)
  local r = rng_new(31337)
  local out = {}
  for i = 1, count do
    local n = 3 + rng_below(r, 2)
    local chars = {}
    for k = 1, n do chars[k] = string_char(65 + rng_below(r, 26)) end
    out[i] = {
      table_concat(chars),
      1000 + rng_below(r, 99000),
      50 + rng_below(r, 950),
      1 + rng_below(r, 9),
      rng_below(r, 2000),
    }
  end
  return out
end

local function triangle(v, period)
  local pos = v % period
  local half = math_floor(period / 2)
  local d = pos - half
  return half - (d < 0 and -d or d)
end

local function ticker_cents(base_c, swing_c, step, phase, frame)
  local wave = triangle(frame * step + phase, 2000)
  return base_c + trunc(swing_c * (wave - 500) / 500)
end

local function ticker_share(base_c, swing_c, step, phase, frame)
  local wave = triangle(frame * step + phase, 2000)
  local cents = base_c + trunc(swing_c * (wave - 500) / 500)
  local raw = (cents - base_c + swing_c) / (2.0 * swing_c)
  if raw < 0.0 then return 0.0 elseif raw > 1.0 then return 1.0 else return raw end
end

local function wall_label(idx)
  return string_format("%05d", idx < 0 and 0 or idx)
end

local function wall_value(idx)
  local h = tonumber(ffi.cast("uint32_t", idx) * ffi.cast("uint32_t", 2654435761))
  local v = bit.rshift(h, 22)
  return string_format("%03d", v % 1000)
end

local function cards_place(cols, rows, slots, height, place, frame)
  local moves = math_floor(frame / PW_CARD_FRAMES)
  local along = (frame % PW_CARD_FRAMES) / PW_CARD_FRAMES
  local pitch = height + PW_GAP
  local came = math_floor((moves + 1) / 2) + ((moves + 1) % 2)
  if moves % 2 == 0 then
    local cid = came + slots - 1 - place
    if cid < 0 then return -1, 0.0, false end
    return cid, PW_GAP + (place - 1.0 + along) * pitch, true
  end
  if place >= slots then return -1, 0.0, false end
  local other = 2 < (slots - 1) and 2 or (slots - 1)
  local t = 2.0 * along - 1.0
  local reach = other * pitch * (1.0 - math_abs(t))
  local moved = (place == 0) and reach or ((place == other) and -reach or 0.0)
  return came + slots - 1 - place, PW_GAP + place * pitch + moved, true
end

local function chat_block_kind(slot)
  local s = slot % CHAT_TURN_LEN
  if s == 0 then return CHAT_KIND_USER
  elseif s == 1 or s == 4 then return CHAT_KIND_HEADING
  elseif s == 8 then return CHAT_KIND_CODE
  elseif s == 10 then return CHAT_KIND_TABLE
  elseif s == 11 then return CHAT_KIND_GIF
  elseif s == 13 then return CHAT_KIND_BUTTONS
  else return CHAT_KIND_PARAGRAPH end
end

local function chat_block_tokens(slot)
  local k = chat_block_kind(slot)
  if k == CHAT_KIND_HEADING or k == CHAT_KIND_PARAGRAPH or k == CHAT_KIND_CODE then
    return math_floor((#CHAT_TEXTS[slot % CHAT_TURN_LEN] + CHAT_TOKEN_CHARS - 1) / CHAT_TOKEN_CHARS)
  end
  return k == CHAT_KIND_TABLE and 6 or 1
end

local CHAT_STARTS = {}
local CHAT_TOTAL = 0
for i = 0, CHAT_TURN_LEN - 1 do
  CHAT_STARTS[i] = CHAT_TOTAL
  CHAT_TOTAL = CHAT_TOTAL + chat_block_tokens(i)
end

local CHAT_DOING = {
  [0] = "Reading", "Writing", "Writing", "Writing code", "Filling the table", "Drawing", "Waiting",
}

local function chat_token_after(count_in)
  local count = count_in < 1 and 1 or count_in
  local idx = count - 1
  local turn = math_floor(idx / CHAT_TOTAL)
  local within = idx % CHAT_TOTAL
  local b = CHAT_TURN_LEN - 1
  while CHAT_STARTS[b] > within do b = b - 1 end
  return count, turn * CHAT_TURN_LEN + b, within - CHAT_STARTS[b] + 1
end

local function make_avatar_pixels(idx)
  local pal = {
    [0] = { 0xEF, 0x44, 0x44, 0x7F, 0x1D, 0x1D }, { 0xF9, 0x73, 0x16, 0x7C, 0x2D, 0x12 },
    { 0xEA, 0xB3, 0x08, 0x71, 0x3F, 0x12 }, { 0x22, 0xC5, 0x5E, 0x14, 0x53, 0x2D },
    { 0x14, 0xB8, 0xA6, 0x13, 0x4E, 0x4A }, { 0x3B, 0x82, 0xF6, 0x1E, 0x3A, 0x8A },
    { 0x8B, 0x5C, 0xF6, 0x4C, 0x1D, 0x95 }, { 0xEC, 0x48, 0x99, 0x83, 0x18, 0x43 },
  }
  local c = pal[idx % 8]
  local nbytes = AVATAR_SIZE * AVATAR_SIZE * 4
  local buf = ffi.new("uint8_t[?]", nbytes)
  local den = AVATAR_SIZE * 2 - 2
  local o = 0
  for y = 0, AVATAR_SIZE - 1 do
    for x = 0, AVATAR_SIZE - 1 do
      local t = math_floor(((x + y) * 255) / den)
      local inv = 255 - t
      buf[o] = math_floor((c[1] * inv + c[4] * t) / 255)
      buf[o + 1] = math_floor((c[2] * inv + c[5] * t) / 255)
      buf[o + 2] = math_floor((c[3] * inv + c[6] * t) / 255)
      buf[o + 3] = 255
      o = o + 4
    end
  end
  return buf, nbytes
end

local function make_gif_pixels(f)
  local size = 32
  local angle = f * 6.283185307179586 / 8.0
  local dx, dy = math_cos(angle) * 9.0, math_sin(angle) * 9.0
  local nbytes = size * size * 4
  local buf = ffi.new("uint8_t[?]", nbytes)
  local o = 0
  for y = 0, size - 1 do
    local py = y + 0.5 - 16.0
    for x = 0, size - 1 do
      local px = x + 0.5 - 16.0
      local dist = math_sqrt(px * px + py * py)
      local ddx, ddy = px - dx, py - dy
      local dot = math_sqrt(ddx * ddx + ddy * ddy)
      if dot <= 4.0 then
        buf[o] = 0x60; buf[o + 1] = 0xa5; buf[o + 2] = 0xfa; buf[o + 3] = 0xff
      elseif math_abs(dist - 9.0) <= 2.0 then
        buf[o] = 0x33; buf[o + 1] = 0x41; buf[o + 2] = 0x55; buf[o + 3] = 0xff
      else
        buf[o] = 0x0f; buf[o + 1] = 0x17; buf[o + 2] = 0x2a; buf[o + 3] = 0xff
      end
      o = o + 4
    end
  end
  return buf, nbytes
end

local function make_swatches()
  local sw = {
    white = make_brush(0xFFFFFFFFULL), black = make_brush(0xFF000000ULL),
    ink = make_brush(0xFF0F172AULL), body = make_brush(0xFF334155ULL), muted = make_brush(0xFF64748BULL),
    hairline = make_brush(0xFFE2E8F0ULL), up = make_brush(0xFF15803DULL), down = make_brush(0xFFB91C1CULL),
    surface = make_brush(0xFFF1F5F9ULL), top_bar = make_brush(0xFF0F172AULL), subtitle = make_brush(0xFF94A3B8ULL),
    wall_bg = make_brush(WALL_BACKGROUND_ARGB), layer_bg = make_brush(0xC01E293BULL), nested_bg = make_brush(0xE6FFFFFFULL),
    pile_opaque = make_brush(PW_PILE_OPAQUE_ARGB), chat_bg = make_brush(CHAT_BG_ARGB),
    chat_user = make_brush(CHAT_USER_ARGB), chat_panel = make_brush(CHAT_PANEL_ARGB),
    draw_hairline = lib.ferro_draw_brush(0xFFE2E8F0ULL),
    palette = {}, chip_bg = {}, gradient_end = {}, pile_trans = {},
    draw_palette = {}, draw_chart_pens = {},
    level_bg = { [0] = make_brush(LEVEL_BG_ARGB[0]), [1] = make_brush(LEVEL_BG_ARGB[1]) },
  }
  for i = 0, 7 do
    sw.palette[i] = make_brush(PALETTE_ARGB[i])
    sw.chip_bg[i] = make_brush(CHIP_BG_ARGB[i])
    sw.gradient_end[i] = make_brush(GRADIENT_END_ARGB[i])
    sw.pile_trans[i] = make_brush(PILE_TRANS_ARGB[i])
    sw.draw_palette[i] = lib.ferro_draw_brush(PALETTE_ARGB[i])
    sw.draw_chart_pens[i] = lib.ferro_draw_pen(PALETTE_ARGB[i], PW_CHART_STROKE)
  end
  return sw
end

local function make_text(sz, fg, bold)
  local tb = lib.ferro_create(T_TEXT)
  lib.ferro_set_f64(tb, P_FONT_SIZE, sz)
  lib.ferro_set_handle(tb, P_FG, fg)
  if bold then set_s(tb, P_FONT_WEIGHT, "Bold") end
  return tb
end

local function make_paragraph(sz, fg, max_lines, bold)
  local tb = make_text(sz, fg, bold)
  lib.ferro_set_f64(tb, P_LINE_HEIGHT, sz * 1.4)
  lib.ferro_set_i64(tb, P_MAX_LINES, max_lines)
  lib.ferro_set_i64(tb, P_WRAPPING, WRAP_WRAP)
  set_s(tb, P_TRIMMING, "CharacterEllipsis")
  return tb
end

local function make_top_bar(sw, title_s)
  local t = make_text(16.0, sw.white, true); set_s(t, P_TEXT, title_s)
  local sub = make_text(11.0, sw.subtitle, false); set_s(sub, P_TEXT, "FerroUI LuaJIT Bindings")
  local col = lib.ferro_create(T_STACK); lib.ferro_set_i64(col, P_VALIGN, VALIGN_CENTER)
  lib.ferro_add_child(col, t); lib.ferro_add_child(col, sub)
  local bar = lib.ferro_create(T_BORDER); lib.ferro_set_f64(bar, P_HEIGHT, 56.0); lib.ferro_set_handle(bar, P_BG, sw.top_bar)
  set_thickness(bar, P_PADDING, 16.0, 0.0, 16.0, 0.0); lib.ferro_add_child(bar, col)
  lib.ferro_release(t); lib.ferro_release(sub); lib.ferro_release(col)
  return bar
end

-- Custom controls & LuaJIT FFI callbacks (pinned in module globals to prevent GC)
local BAR_POOL = {}
local SPARK_POOL = {}
local CHARTS_POOL = {}

local _bar_render_cb = ffi.cast("FerroRenderFn", function(data, obj, ctx)
  local idx = tonumber(ffi.cast("intptr_t", data))
  if idx == 0 then return 0 end
  local st = BAR_POOL[idx]
  local bw = lib.ferro_layout_bounds_width(obj)
  local bh = lib.ferro_layout_bounds_height(obj)
  if bw <= 0.0 or bh <= 0.0 then return 0 end
  local share
  if st[1] == 0 then
    share = ticker_share(st[5], st[6], st[7], st[8], st[10])
  else
    share = ((st[10] * 3 + st[9] * 37) % 1000) / 1000.0
  end
  local r = st[2]
  local rc = lib.ferro_draw_rect(ctx, 0.0, 0.0, bw, bh, r, r, st[3], 0)
  if rc ~= 0 then return rc end
  local fw = bw * share
  if fw > 0.0 then
    return lib.ferro_draw_rect(ctx, 0.0, 0.0, fw, bh, r, r, st[4], 0)
  end
  return 0
end)

local _spark_render_cb = ffi.cast("FerroRenderFn", function(data, obj, ctx)
  local idx = tonumber(ffi.cast("intptr_t", data))
  if idx == 0 then return 0 end
  local st = SPARK_POOL[idx]
  local w = lib.ferro_layout_bounds_width(obj)
  local h = lib.ferro_layout_bounds_height(obj)
  if w <= 0.0 or h <= 0.0 then return 0 end
  local step = w / (SPARK_POINTS - 1)
  local ab = lib.ferro_path_begin(FERRO_FILL_NONZERO)
  local sb = lib.ferro_path_begin(FERRO_FILL_NONZERO)
  if ab <= 0 or sb <= 0 then return 0 end
  lib.ferro_path_figure(ab, 0.0, h, true)
  local card, frame = st[1], st[2]
  local phase = (frame + card * 7.0) * 0.11
  for i = 0, SPARK_POINTS - 1 do
    local px = i * step
    local py = h * (0.5 - 0.38 * math_sin(i * 0.32 + phase) - 0.08 * math_sin(i * 1.7 + card))
    lib.ferro_path_line_to(ab, px, py)
    if i == 0 then
      lib.ferro_path_figure(sb, px, py, false)
    else
      lib.ferro_path_line_to(sb, px, py)
    end
  end
  lib.ferro_path_line_to(ab, w, h)
  lib.ferro_path_end_figure(ab, true)
  lib.ferro_path_end_figure(sb, false)
  local ag = lib.ferro_path_finish(ab)
  local sg = lib.ferro_path_finish(sb)
  if ag ~= 0 then lib.ferro_draw_geometry(ctx, ag, st[3], 0); lib.ferro_release(ag) end
  if sg ~= 0 then lib.ferro_draw_geometry(ctx, sg, 0, st[4]); lib.ferro_release(sg) end
  return 0
end)

local _charts_render_cb = ffi.cast("FerroRenderFn", function(data, obj, ctx)
  local idx = tonumber(ffi.cast("intptr_t", data))
  if idx == 0 then return 0 end
  local entry = CHARTS_POOL[idx]
  local geoms, pens = entry[1], entry[2]
  for i = 1, #geoms do
    if geoms[i] ~= 0 then
      lib.ferro_draw_geometry(ctx, geoms[i], 0, pens[i])
    end
  end
  return 0
end)

local function register_classes()
  local bar_cls = lib.ferro_class_register("LuaCranposeBar", 14, FERRO_BASE_CONTROL)
  local bar_fp = lib.ferro_property_register(bar_cls, "Frame", 5, FERRO_SIGNAL_I64, 0.0, "", FERRO_PROP_AFFECTS_RENDER)
  check_rc(lib.ferro_class_on_render(bar_cls, _bar_render_cb), "bar_render")
  local spark_cls = lib.ferro_class_register("LuaCranposeSparkline", 20, FERRO_BASE_CONTROL)
  local spark_fp = lib.ferro_property_register(spark_cls, "Frame", 5, FERRO_SIGNAL_I64, 0.0, "", FERRO_PROP_AFFECTS_RENDER)
  check_rc(lib.ferro_class_on_render(spark_cls, _spark_render_cb), "spark_render")
  local charts_cls = lib.ferro_class_register("LuaCranposeCharts", 17, FERRO_BASE_CONTROL)
  check_rc(lib.ferro_class_on_render(charts_cls, _charts_render_cb), "charts_render")
  return { bar_cls, bar_fp, spark_cls, spark_fp, charts_cls }
end

local function make_tile(sw, w, h, text_h, pad, bg, idx, keep)
  local lbl = make_text(text_h * 0.30, sw.white, true)
  local val = make_text(text_h * 0.26, sw.white, false)
  local dot = text_h * 0.22
  local spot = lib.ferro_create(T_BORDER)
  lib.ferro_set_f64(spot, P_WIDTH, dot); lib.ferro_set_f64(spot, P_HEIGHT, dot)
  set_corner(spot, dot * 0.5); lib.ferro_set_i64(spot, P_VALIGN, VALIGN_CENTER)
  local line = lib.ferro_create(T_STACK); lib.ferro_set_i64(line, P_ORIENT, ORIENT_HORIZONTAL); lib.ferro_set_f64(line, P_SPACING, dot * 0.5)
  lib.ferro_add_child(line, spot); lib.ferro_add_child(line, val)
  local content = lib.ferro_create(T_STACK); lib.ferro_add_child(content, lbl); lib.ferro_add_child(content, line)
  local b = lib.ferro_create(T_BORDER); lib.ferro_set_f64(b, P_WIDTH, w); lib.ferro_set_f64(b, P_HEIGHT, h)
  set_corner(b, WALL_CORNER); set_thickness(b, P_PADDING, pad, pad, pad, pad); lib.ferro_set_bool(b, P_CLIP, true)
  if bg ~= 0 then lib.ferro_set_handle(b, P_BG, bg) end
  lib.ferro_add_child(b, content)
  if idx >= 0 then
    set_s(lbl, P_TEXT, wall_label(idx)); set_s(val, P_TEXT, wall_value(idx))
    lib.ferro_set_handle(spot, P_BG, sw.chip_bg[math_floor(idx / 8) % 8])
  end
  lib.ferro_release(line); lib.ferro_release(content)
  if keep then return { b, lbl, val, spot } end
  lib.ferro_release(lbl); lib.ferro_release(val); lib.ferro_release(spot)
  return { b, 0, 0, 0 }
end

local function bind_tile(sw, th, idx, bg)
  set_s(th[2], P_TEXT, wall_label(idx)); set_s(th[3], P_TEXT, wall_value(idx))
  lib.ferro_set_handle(th[4], P_BG, sw.chip_bg[math_floor(idx / 8) % 8])
  if bg ~= 0 then lib.ferro_set_handle(th[1], P_BG, bg) end
end

-- ==================== SCREEN 1: STILL WALL ====================
local function make_wall_screen(sw, tier, use_signals)
  local tidx = tier < 1 and 1 or (tier > 20 and 20 or tier)
  local tw, th = WALL_W[tidx], WALL_H[tidx]
  local columns = math_floor((WALL_WIDTH - WALL_GAP) / (tw + WALL_GAP))
  if columns < 1 then columns = 1 end
  local rows = math_floor((WALL_HEIGHT - WALL_GAP) / (th + WALL_GAP))
  if rows < 1 then rows = 1 end
  local tiles = columns * rows

  local clock = make_text(WALL_CLOCK_TEXT, sw.white, false)
  set_thickness(clock, P_MARGIN, 8.0, 0.0, 8.0, 0.0)
  lib.ferro_set_i64(clock, P_VALIGN, VALIGN_CENTER); lib.ferro_set_i64(clock, P_GRID_ROW, 1)
  local wall = lib.ferro_create(T_CANVAS); lib.ferro_set_bool(wall, P_CLIP, true); lib.ferro_set_i64(wall, P_GRID_ROW, 2)
  local pad = th * 0.06
  for i = 0, tiles - 1 do
    local tb = make_tile(sw, tw, th, th, pad, sw.palette[i % 8], i, false)[1]
    lib.ferro_set_f64(tb, P_CLEFT, WALL_GAP + (i % columns) * (tw + WALL_GAP))
    lib.ferro_set_f64(tb, P_CTOP, WALL_GAP + math_floor(i / columns) * (th + WALL_GAP))
    lib.ferro_add_child(wall, tb); lib.ferro_release(tb)
  end
  local cursor_shift = lib.ferro_create(T_TRANSLATE)
  local cur = lib.ferro_create(T_BORDER); lib.ferro_set_f64(cur, P_WIDTH, tw); lib.ferro_set_f64(cur, P_HEIGHT, th)
  set_corner(cur, WALL_CORNER); lib.ferro_set_handle(cur, P_BORDER_BRUSH, sw.white)
  set_thickness(cur, P_BORDER_THICK, WALL_CURSOR_WIDTH, WALL_CURSOR_WIDTH, WALL_CURSOR_WIDTH, WALL_CURSOR_WIDTH)
  lib.ferro_set_handle(cur, P_RTRANSFORM, cursor_shift); lib.ferro_add_child(wall, cur); lib.ferro_release(cur)
  local root = lib.ferro_create(T_GRID); lib.ferro_set_handle(root, P_BG, sw.wall_bg); set_s(root, P_ROW_DEFS, "56,24,*")
  local top = make_top_bar(sw, "Still wall")
  lib.ferro_add_child(root, top); lib.ferro_add_child(root, clock); lib.ferro_add_child(root, wall)
  lib.ferro_release(top); lib.ferro_release(wall)

  local sig_tbl, sig_clk, sig_x, sig_y
  if use_signals then
    sig_tbl = SignalTable.new(64)
    sig_clk = sig_tbl:create_text(); sig_clk:bind(clock, P_TEXT)
    sig_x = sig_tbl:create_f64(); sig_x:bind(cursor_shift, P_X)
    sig_y = sig_tbl:create_f64(); sig_y:bind(cursor_shift, P_Y)
  end

  local scr = { root = root }
  function scr.on_frame(frame)
    local clk = string_format("frame %06d", frame)
    local ci = (frame * 37) % (tiles > 0 and tiles or 1)
    local cx = WALL_GAP + (ci % columns) * (tw + WALL_GAP)
    local cy = WALL_GAP + math_floor(ci / columns) * (th + WALL_GAP)
    if use_signals then
      sig_clk:set_str(clk); sig_x:set_f64(cx); sig_y:set_f64(cy); sig_tbl:apply()
    else
      set_s(clock, P_TEXT, clk); lib.ferro_set_f64(cursor_shift, P_X, cx); lib.ferro_set_f64(cursor_shift, P_Y, cy)
    end
  end
  scr.on_frame(0)
  return scr
end

-- ==================== SCREEN 2: GAUNTLET ====================
local function make_gauntlet_screen(sw, cls, tier_idx, dpi, use_signals)
  local ti = tier_idx < 1 and 1 or (tier_idx > 16 and 16 or tier_idx)
  local tier = GAUNTLET_TIERS[ti]
  local cols, s, n_tickers, depth, n_layers, layer_rows = tier[1], tier[2], tier[3], tier[4], tier[5], tier[6]
  local sig_tbl = use_signals and SignalTable.new(256) or nil
  local posts = make_posts()
  local avatars = {}
  for i = 0, AVATAR_COUNT - 1 do
    local px, nbytes = make_avatar_pixels(i)
    avatars[i] = lib.ferro_bitmap_from_pixels(AVATAR_SIZE, AVATAR_SIZE, FERRO_PIXEL_RGBA8888, FERRO_ALPHA_OPAQUE, AVATAR_SIZE * 4, px, nbytes)
  end
  local spark_fills, spark_pens = {}, {}
  for i = 0, 7 do
    _stops[0].offset = 0.0; _stops[0].argb = SPARK_TOP_ARGB[i]
    _stops[1].offset = 1.0; _stops[1].argb = SPARK_BOT_ARGB[i]
    spark_fills[i] = lib.ferro_draw_linear_gradient(0.0, 0.0, 0.0, 1.0, _stops, 2, 0)
    spark_pens[i] = lib.ferro_draw_pen(PALETTE_ARGB[i], 1.5 * s)
  end

  local ticker_panel = lib.ferro_create(T_WRAP); lib.ferro_set_f64(ticker_panel, P_ITEM_SP, 4.0 * s); lib.ferro_set_f64(ticker_panel, P_LINE_SP, 4.0 * s)
  set_thickness(ticker_panel, P_MARGIN, 8.0 * s, 8.0 * s, 8.0 * s, 8.0 * s)
  local raw_t = make_tickers(n_tickers)
  local tickers = {}
  local bar_cls, bar_fp, spark_cls, spark_fp = cls[1], cls[2], cls[3], cls[4]
  for i = 1, n_tickers do
    local rt = raw_t[i]
    local sym = make_text(10.0 * s, sw.ink, true); set_s(sym, P_TEXT, rt[1]); lib.ferro_set_i64(sym, P_VALIGN, VALIGN_CENTER)
    local price = make_text(10.0 * s, sw.body, false); lib.ferro_set_i64(price, P_VALIGN, VALIGN_CENTER)
    local change = make_text(10.0 * s, sw.up, false); lib.ferro_set_i64(change, P_VALIGN, VALIGN_CENTER)
    local bar_obj = lib.ferro_create(bar_cls); lib.ferro_set_f64(bar_obj, P_WIDTH, 20.0 * s); lib.ferro_set_f64(bar_obj, P_HEIGHT, 4.0 * s); lib.ferro_set_i64(bar_obj, P_VALIGN, VALIGN_CENTER)
    local bar_st = { 0, 2.0 * s, sw.draw_hairline, sw.draw_palette[(i - 1) % 8], rt[2], rt[3], rt[4], rt[5], 0, 0 }
    BAR_POOL[#BAR_POOL + 1] = bar_st
    lib.ferro_object_set_data(bar_obj, ffi.cast("void*", #BAR_POOL), nil)
    local row = lib.ferro_create(T_STACK); lib.ferro_set_i64(row, P_ORIENT, ORIENT_HORIZONTAL); lib.ferro_set_f64(row, P_SPACING, 4.0 * s)
    lib.ferro_add_child(row, sym); lib.ferro_add_child(row, price); lib.ferro_add_child(row, change); lib.ferro_add_child(row, bar_obj)
    local b = lib.ferro_create(T_BORDER); lib.ferro_set_handle(b, P_BG, sw.white); set_corner(b, 6.0 * s)
    set_thickness(b, P_PADDING, 6.0 * s, 3.0 * s, 6.0 * s, 3.0 * s)
    lib.ferro_add_child(b, row); lib.ferro_add_child(ticker_panel, b)
    lib.ferro_release(sym); lib.ferro_release(row); lib.ferro_release(b)
    tickers[i] = { rt[2], rt[3], rt[4], rt[5], price, change, bar_obj, bar_st, true }
  end

  local sets = s <= 0.16 and 3 or (s <= 0.45 and 2 or 1)
  local list_stack = lib.ferro_create(T_STACK); local list_shift = lib.ferro_create(T_TRANSLATE)
  lib.ferro_set_handle(list_stack, P_RTRANSFORM, list_shift)
  local card_rows, cluster_rows = {}, {}
  local cparts = {}
  for c = 1, cols do cparts[c] = "*" end
  local cols_def = table_concat(cparts, "," .. fmt4(8.0 * s) .. ",")
  local cl_cols = "*," .. fmt4(2.0 * s) .. ",*," .. fmt4(2.0 * s) .. ",*"
  local shadow = "0 " .. fmt4(s) .. " " .. fmt4(3.0 * s) .. " 0 #3D000000"
  local flbl = { "likes", "replies", "shares" }

  for _ = 1, sets do
    for _ = 1, 5 do
      local cr_root = lib.ferro_create(T_GRID); set_thickness(cr_root, P_MARGIN, 8.0 * s, 0.0, 8.0 * s, 8.0 * s)
      set_s(cr_root, P_COL_DEFS, cols_def)
      local cards = {}
      for c = 0, cols - 1 do
        local av = lib.ferro_create(T_IMAGE); lib.ferro_set_f64(av, P_WIDTH, 32.0 * s); lib.ferro_set_f64(av, P_HEIGHT, 32.0 * s); lib.ferro_set_i64(av, P_STRETCH, STRETCH_UNIFORM_TO_FILL)
        local avc = lib.ferro_create(T_BORDER); set_corner(avc, 16.0 * s); lib.ferro_set_bool(avc, P_CLIP, true); lib.ferro_set_i64(avc, P_VALIGN, VALIGN_CENTER)
        set_thickness(avc, P_MARGIN, 0.0, 0.0, 8.0 * s, 0.0); lib.ferro_add_child(avc, av)
        local title = make_paragraph(13.0 * s, sw.ink, 2, true)
        local sub = make_text(11.0 * s, sw.muted, false); lib.ferro_set_i64(sub, P_MAX_LINES, 1); set_s(sub, P_TRIMMING, "CharacterEllipsis")
        local ht = lib.ferro_create(T_STACK); lib.ferro_set_i64(ht, P_VALIGN, VALIGN_CENTER); lib.ferro_add_child(ht, title); lib.ferro_add_child(ht, sub); lib.ferro_set_i64(ht, P_GRID_COL, 1)
        local hdr = lib.ferro_create(T_GRID); set_s(hdr, P_COL_DEFS, "Auto,*"); lib.ferro_add_child(hdr, avc); lib.ferro_add_child(hdr, ht); lib.ferro_release(avc); lib.ferro_release(ht)
        local body = make_paragraph(12.0 * s, sw.body, 4, false)
        local prog_obj = lib.ferro_create(bar_cls); lib.ferro_set_f64(prog_obj, P_HEIGHT, 6.0 * s); lib.ferro_set_i64(prog_obj, P_VALIGN, VALIGN_CENTER)
        local prog_st = { 1, 3.0 * s, sw.draw_hairline, sw.draw_palette[0], 0, 0, 0, 0, 0, 0 }
        BAR_POOL[#BAR_POOL + 1] = prog_st; lib.ferro_object_set_data(prog_obj, ffi.cast("void*", #BAR_POOL), nil)
        local pct = make_text(10.0 * s, sw.muted, false); lib.ferro_set_i64(pct, P_VALIGN, VALIGN_CENTER)
        set_thickness(pct, P_MARGIN, 6.0 * s, 0.0, 0.0, 0.0); lib.ferro_set_i64(pct, P_GRID_COL, 1)
        local prow = lib.ferro_create(T_GRID); set_s(prow, P_COL_DEFS, "*,Auto"); lib.ferro_add_child(prow, prog_obj); lib.ferro_add_child(prow, pct)
        local spark_obj = lib.ferro_create(spark_cls); lib.ferro_set_f64(spark_obj, P_HEIGHT, 36.0 * s)
        local spark_st = { 0, 0, spark_fills[0], spark_pens[0] }
        SPARK_POOL[#SPARK_POOL + 1] = spark_st; lib.ferro_object_set_data(spark_obj, ffi.cast("void*", #SPARK_POOL), nil)
        local cflow = lib.ferro_create(T_WRAP); lib.ferro_set_f64(cflow, P_ITEM_SP, 4.0 * s); lib.ferro_set_f64(cflow, P_LINE_SP, 4.0 * s)
        local chip_b, chip_t = {}, {}
        for k = 1, 3 do
          local ct = make_text(10.0 * s, sw.ink, false)
          local cb = lib.ferro_create(T_BORDER); set_corner(cb, 10.0 * s); set_thickness(cb, P_PADDING, 8.0 * s, 3.0 * s, 8.0 * s, 3.0 * s)
          lib.ferro_add_child(cb, ct); lib.ferro_add_child(cflow, cb); chip_b[k] = cb; chip_t[k] = ct
        end
        local footer = lib.ferro_create(T_GRID); set_s(footer, P_COL_DEFS, "*,1,*,1,*")
        local stats = {}
        for k = 1, 3 do
          if k > 1 then
            local div = lib.ferro_create(T_BORDER); lib.ferro_set_handle(div, P_BG, sw.hairline); lib.ferro_set_i64(div, P_GRID_COL, (k - 1) * 2 - 1)
            lib.ferro_add_child(footer, div); lib.ferro_release(div)
          end
          local st_tb = make_text(12.0 * s, sw.ink, true); lib.ferro_set_i64(st_tb, P_HALIGN, HALIGN_CENTER)
          local fl = make_text(9.0 * s, sw.muted, false); set_s(fl, P_TEXT, flbl[k]); lib.ferro_set_i64(fl, P_HALIGN, HALIGN_CENTER)
          local ctr = lib.ferro_create(T_STACK); lib.ferro_add_child(ctr, st_tb); lib.ferro_add_child(ctr, fl); lib.ferro_set_i64(ctr, P_GRID_COL, (k - 1) * 2)
          lib.ferro_add_child(footer, ctr); lib.ferro_release(fl); lib.ferro_release(ctr); stats[k] = st_tb
        end
        local col = lib.ferro_create(T_STACK); lib.ferro_set_f64(col, P_SPACING, 6.0 * s)
        lib.ferro_add_child(col, hdr); lib.ferro_add_child(col, body); lib.ferro_add_child(col, prow); lib.ferro_add_child(col, spark_obj); lib.ferro_add_child(col, cflow); lib.ferro_add_child(col, footer)
        lib.ferro_release(hdr); lib.ferro_release(prow); lib.ferro_release(cflow); lib.ferro_release(footer)
        local fbox = lib.ferro_create(T_BORDER); lib.ferro_set_handle(fbox, P_BG, sw.white); lib.ferro_set_handle(fbox, P_BORDER_BRUSH, sw.hairline)
        set_thickness(fbox, P_BORDER_THICK, 1.0, 1.0, 1.0, 1.0); set_corner(fbox, 12.0 * s)
        local pi = 10.0 * s - 1.0; if pi < 0.0 then pi = 0.0 end
        set_thickness(fbox, P_PADDING, pi, pi, pi, pi); set_s(fbox, P_BOX_SHADOW, shadow)
        lib.ferro_add_child(fbox, col); lib.ferro_release(col)
        local hot = make_text(9.0 * s, sw.white, true); set_s(hot, P_TEXT, "HOT")
        local badge = lib.ferro_create(T_BORDER); lib.ferro_set_handle(badge, P_BG, sw.palette[0]); set_corner(badge, 8.0 * s)
        set_thickness(badge, P_PADDING, 6.0 * s, 2.0 * s, 6.0 * s, 2.0 * s)
        lib.ferro_set_i64(badge, P_HALIGN, HALIGN_RIGHT); lib.ferro_set_i64(badge, P_VALIGN, VALIGN_TOP)
        set_thickness(badge, P_MARGIN, 6.0 * s, 6.0 * s, 6.0 * s, 6.0 * s); lib.ferro_set_f64(badge, P_OPACITY, 0.9)
        local badge_tilt = lib.ferro_create(T_ROTATE); lib.ferro_set_handle(badge, P_RTRANSFORM, badge_tilt); lib.ferro_add_child(badge, hot); lib.ferro_release(hot)
        local cp = lib.ferro_create(T_PANEL); lib.ferro_set_i64(cp, P_VALIGN, VALIGN_TOP); lib.ferro_add_child(cp, fbox); lib.ferro_add_child(cp, badge); lib.ferro_release(fbox)
        lib.ferro_set_i64(cp, P_GRID_COL, c * 2); lib.ferro_add_child(cr_root, cp); lib.ferro_release(cp)
        cards[c + 1] = { av, title, sub, body, prog_obj, pct, spark_obj, chip_b, chip_t, stats, badge, badge_tilt, prog_st, spark_st, true, 0 }
      end
      card_rows[#card_rows + 1] = { cr_root, cards }
      lib.ferro_add_child(list_stack, cr_root)
    end
    local chips = {}; local inner = 0
    for rem = 0, depth do
      local row = lib.ferro_create(T_GRID); set_s(row, P_COL_DEFS, cl_cols)
      for c = 0, 2 do
        local txt = make_text(9.0 * s, sw.white, false); lib.ferro_set_i64(txt, P_WRAPPING, WRAP_WRAP)
        local b = lib.ferro_create(T_BORDER); set_corner(b, 2.0 * s); lib.ferro_set_i64(b, P_VALIGN, VALIGN_TOP); lib.ferro_set_i64(b, P_GRID_COL, c * 2)
        lib.ferro_add_child(b, txt); lib.ferro_add_child(row, b); chips[#chips + 1] = { b, txt, rem, c }
      end
      local st = lib.ferro_create(T_STACK); lib.ferro_set_f64(st, P_SPACING, s); lib.ferro_add_child(st, row); lib.ferro_release(row)
      if inner ~= 0 then lib.ferro_add_child(st, inner); lib.ferro_release(inner) end
      local view = lib.ferro_create(T_BORDER); lib.ferro_set_handle(view, P_BG, sw.level_bg[rem % 2]); set_corner(view, 4.0 * s)
      set_thickness(view, P_PADDING, 3.0 * s, s, s, s); lib.ferro_add_child(view, st); lib.ferro_release(st); inner = view
    end
    set_thickness(inner, P_MARGIN, 8.0 * s, 0.0, 8.0 * s, 8.0 * s)
    cluster_rows[#cluster_rows + 1] = { inner, chips }; lib.ferro_add_child(list_stack, inner)
  end

  local viewport = lib.ferro_create(T_BORDER); lib.ferro_set_bool(viewport, P_CLIP, true); lib.ferro_add_child(viewport, list_stack); lib.ferro_release(list_stack)
  local area = lib.ferro_create(T_GRID); lib.ferro_set_bool(area, P_CLIP, true); lib.ferro_set_i64(area, P_GRID_ROW, 1); lib.ferro_add_child(area, viewport); lib.ferro_release(viewport)

  local layers = {}
  for l = 0, n_layers - 1 do
    local title = make_text(13.0, sw.white, true); set_s(title, P_TEXT, "Stacked layer " .. tostring(l + 1))
    local cells = lib.ferro_create(T_STACK); lib.ferro_set_f64(cells, P_SPACING, 3.0)
    for r = 0, layer_rows - 1 do
      local line = lib.ferro_create(T_STACK); lib.ferro_set_i64(line, P_ORIENT, ORIENT_HORIZONTAL); lib.ferro_set_f64(line, P_SPACING, 3.0)
      for c = 0, LAYER_COLUMNS - 1 do
        local cell = r * LAYER_COLUMNS + c
        local lbl = make_text(9.0, sw.white, false); set_s(lbl, P_TEXT, tostring(cell + 1))
        lib.ferro_set_i64(lbl, P_HALIGN, HALIGN_CENTER); lib.ferro_set_i64(lbl, P_VALIGN, VALIGN_CENTER)
        local bc = lib.ferro_create(T_BORDER); lib.ferro_set_handle(bc, P_BG, sw.palette[(l * 3 + cell) % 8])
        set_corner(bc, 4.0); lib.ferro_set_f64(bc, P_WIDTH, 22.0); lib.ferro_set_f64(bc, P_HEIGHT, 22.0)
        lib.ferro_add_child(bc, lbl); lib.ferro_add_child(line, bc); lib.ferro_release(lbl); lib.ferro_release(bc)
      end
      lib.ferro_add_child(cells, line); lib.ferro_release(line)
    end
    local hd = make_text(11.0, sw.ink, true); set_s(hd, P_TEXT, "Nested in layer " .. tostring(l + 1))
    local nb = make_text(11.0, sw.body, false); set_s(nb, P_TEXT, "Tilts against its panel")
    local nl = lib.ferro_create(T_STACK); lib.ferro_set_f64(nl, P_SPACING, 2.0); lib.ferro_add_child(nl, hd); lib.ferro_add_child(nl, nb)
    local nested = lib.ferro_create(T_BORDER); lib.ferro_set_handle(nested, P_BG, sw.nested_bg); set_corner(nested, 8.0); set_thickness(nested, P_PADDING, 8.0, 8.0, 8.0, 8.0)
    local ntilt = lib.ferro_create(T_ROTATE); lib.ferro_set_handle(nested, P_RTRANSFORM, ntilt); lib.ferro_add_child(nested, nl); lib.ferro_release(hd); lib.ferro_release(nb); lib.ferro_release(nl)
    local col = lib.ferro_create(T_STACK); lib.ferro_set_f64(col, P_SPACING, 8.0); lib.ferro_add_child(col, title); lib.ferro_add_child(col, cells); lib.ferro_add_child(col, nested)
    lib.ferro_release(title); lib.ferro_release(cells); lib.ferro_release(nested)
    local tilt = lib.ferro_create(T_ROTATE); local inner_b = lib.ferro_create(T_BORDER); lib.ferro_set_f64(inner_b, P_WIDTH, 220.0); lib.ferro_set_handle(inner_b, P_BG, sw.layer_bg)
    set_corner(inner_b, 12.0); set_thickness(inner_b, P_PADDING, 10.0, 10.0, 10.0, 10.0); lib.ferro_set_handle(inner_b, P_RTRANSFORM, tilt)
    lib.ferro_add_child(inner_b, col); lib.ferro_release(col)
    local shift = lib.ferro_create(T_TRANSLATE); local outer = lib.ferro_create(T_BORDER); lib.ferro_set_i64(outer, P_HALIGN, HALIGN_LEFT); lib.ferro_set_i64(outer, P_VALIGN, VALIGN_TOP)
    lib.ferro_set_handle(outer, P_RTRANSFORM, shift); lib.ferro_add_child(outer, inner_b); lib.ferro_release(inner_b); lib.ferro_add_child(area, outer); lib.ferro_release(outer)
    if use_signals then
      local st = sig_tbl:create_f64(); st:bind(tilt, P_ANGLE)
      local sx = sig_tbl:create_f64(); sx:bind(shift, P_X)
      local sy = sig_tbl:create_f64(); sy:bind(shift, P_Y)
      local sn = sig_tbl:create_f64(); sn:bind(ntilt, P_ANGLE)
      layers[l + 1] = { l, tilt, shift, ntilt, st, sx, sy, sn }
    else
      layers[l + 1] = { l, tilt, shift, ntilt }
    end
  end

  local content = lib.ferro_create(T_GRID); set_s(content, P_ROW_DEFS, "Auto,*")
  lib.ferro_set_i64(content, P_HALIGN, HALIGN_LEFT); lib.ferro_set_i64(content, P_GRID_ROW, 1)
  lib.ferro_add_child(content, ticker_panel); lib.ferro_add_child(content, area); lib.ferro_release(ticker_panel); lib.ferro_release(area)
  local root = lib.ferro_create(T_GRID); lib.ferro_set_handle(root, P_BG, sw.surface); set_s(root, P_ROW_DEFS, "56,*")
  local top = make_top_bar(sw, "Gauntlet"); lib.ferro_add_child(root, top); lib.ferro_add_child(root, content); lib.ferro_release(top)

  local sig_w, sig_sy
  if use_signals then
    sig_w = sig_tbl:create_f64(); sig_w:bind(content, P_WIDTH)
    sig_sy = sig_tbl:create_f64(); sig_sy:bind(list_shift, P_Y)
  end

  local last_first_row = -1
  local scr = { root = root }
  function scr.on_frame(frame)
    local wf = 0.92 + 0.08 * triangle(frame * 3, 200) / 100.0
    local w = math_floor(WIN_WIDTH * dpi * wf + 0.5) / dpi
    local row_pitch = 180.0 * s
    local scroll_y = frame * GAUNTLET_SCROLL_PER_FRAME
    local first_row = math_floor(scroll_y / row_pitch)
    local sub_y = -(scroll_y - first_row * row_pitch)
    if use_signals then
      sig_w:set_f64(w); sig_sy:set_f64(sub_y)
    else
      lib.ferro_set_f64(content, P_WIDTH, w); lib.ferro_set_f64(list_shift, P_Y, sub_y)
    end

    if first_row ~= last_first_row then
      last_first_row = first_row
      for r = 1, #card_rows do
        local cards = card_rows[r][2]
        local fc = (first_row + r - 1) * cols
        for c = 1, cols do
          local cv = cards[c]
          local card = fc + c - 1
          local p = posts[card % POST_COUNT]
          cv[16] = card
          lib.ferro_set_handle(cv[1], P_SOURCE, avatars[card % AVATAR_COUNT])
          set_s(cv[2], P_TEXT, p[2]); set_s(cv[3], P_TEXT, p[4]); set_s(cv[4], P_TEXT, p[3])
          cv[13][9] = card; cv[13][4] = sw.draw_palette[card % 8]
          cv[14][1] = card; cv[14][3] = spark_fills[p[1] % 8]; cv[14][4] = spark_pens[p[1] % 8]
          local cb, ct, st = cv[8], cv[9], cv[10]
          lib.ferro_set_handle(cb[1], P_BG, sw.chip_bg[p[6]]); set_s(ct[1], P_TEXT, p[5]); lib.ferro_set_handle(ct[1], P_FG, sw.gradient_end[p[6]])
          lib.ferro_set_handle(cb[2], P_BG, sw.chip_bg[p[8]]); set_s(ct[2], P_TEXT, p[7]); lib.ferro_set_handle(ct[2], P_FG, sw.gradient_end[p[8]])
          lib.ferro_set_handle(cb[3], P_BG, sw.chip_bg[p[10]]); set_s(ct[3], P_TEXT, p[9]); lib.ferro_set_handle(ct[3], P_FG, sw.gradient_end[p[10]])
          set_s(st[1], P_TEXT, p[11]); set_s(st[2], P_TEXT, p[12]); set_s(st[3], P_TEXT, p[13])
          local vis = (card % 5) == 0; cv[15] = vis; lib.ferro_set_bool(cv[11], P_VISIBLE, vis)
        end
      end
      for ci = 1, #cluster_rows do
        local chips = cluster_rows[ci][2]
        local cl = math_floor(first_row / CARD_ROWS_PER_CLUSTER) + (ci - 1)
        for k = 1, #chips do
          local ch = chips[k]
          set_s(ch[2], P_TEXT, string_format("C%d.L%d.%d", cl, ch[3], ch[4]))
          lib.ferro_set_handle(ch[1], P_BG, sw.palette[(ch[3] + ch[4] + cl) % 8])
        end
      end
    end

    for i = 1, n_tickers do
      local t = tickers[i]
      local base_c = t[1]
      local cents = ticker_cents(base_c, t[2], t[3], t[4], frame)
      local a = cents < 0 and -cents or cents
      set_s(t[5], P_TEXT, string_format("%s%d.%02d", cents < 0 and "-" or "", math_floor(a / 100), a % 100))
      local bp = trunc((cents - base_c) * 10000 / base_c)
      local ab = bp < 0 and -bp or bp
      set_s(t[6], P_TEXT, string_format("%s%d.%02d%%", bp < 0 and "-" or "+", math_floor(ab / 100), ab % 100))
      local is_up = cents >= base_c
      if is_up ~= t[9] then
        t[9] = is_up; lib.ferro_set_handle(t[6], P_FG, is_up and sw.up or sw.down)
      end
      t[8][10] = frame; lib.ferro_set_i64(t[7], bar_fp, frame)
    end

    for r = 1, #card_rows do
      local cards = card_rows[r][2]
      for c = 1, cols do
        local cv = cards[c]
        local card = cv[16]
        local pct = math_floor(((frame * 3 + card * 37) % 1000) / 10)
        set_s(cv[6], P_TEXT, tostring(pct) .. "%")
        cv[13][10] = frame; lib.ferro_set_i64(cv[5], bar_fp, frame)
        cv[14][2] = frame; lib.ferro_set_i64(cv[7], spark_fp, frame)
        if cv[15] then
          lib.ferro_set_f64(cv[12], P_ANGLE, triangle(frame * 2 + card * 30, 40) * 0.5 - 5.0)
        end
      end
    end

    for i = 1, #layers do
      local L = layers[i]
      local l = L[1]
      local deg = triangle(frame + l * 29, 48) * 0.5 - 6.0
      local lx = 48 + 28 * l + triangle(frame * 2 + l * 37, 160) - 40
      local ly = 48 + 72 * l + triangle(frame + l * 53, 120) - 30
      if use_signals then
        L[5]:set_f64(deg); L[6]:set_f64(lx); L[7]:set_f64(ly); L[8]:set_f64(-deg)
      else
        lib.ferro_set_f64(L[2], P_ANGLE, deg); lib.ferro_set_f64(L[3], P_X, lx)
        lib.ferro_set_f64(L[3], P_Y, ly); lib.ferro_set_f64(L[4], P_ANGLE, -deg)
      end
    end
    if use_signals then sig_tbl:apply() end
  end
  scr.on_frame(0)
  return scr
end

-- ==================== SCREEN 3: PATCHWORK + CHAT ====================
local function make_patch_box(pw, ph)
  local c = lib.ferro_create(T_CANVAS); lib.ferro_set_f64(c, P_WIDTH, pw); lib.ferro_set_f64(c, P_HEIGHT, ph); lib.ferro_set_bool(c, P_CLIP, true)
  return c
end

local function make_scroll_row_batched(enc, cols, tw, th, row)
  enc:reset()
  local pad, dot = th * 0.06, th * 0.22
  local pad_s, cor_s = fmt4(pad), fmt4(WALL_CORNER)
  local mar_s = fmt4(PW_GAP) .. ",0,0," .. fmt4(PW_GAP)
  local dr_s = fmt4(dot * 0.5)
  enc:open(T_STACK, 0):i64(P_ORIENT, ORIENT_HORIZONTAL):f64(P_SPACING, PW_GAP):str(P_MARGIN, mar_s)
  for c = 0, cols - 1 do
    local idx = row * cols + c
    enc:open(T_BORDER, 0):f64(P_WIDTH, tw):f64(P_HEIGHT, th)
       :str(P_CORNER, cor_s):str(P_PADDING, pad_s):bool(P_CLIP, true):str(P_BG, PALETTE_HEX[idx % 8])
       :open(T_STACK, 0)
       :open(T_TEXT, 0):f64(P_FONT_SIZE, th * 0.30):str(P_FG, "#FFFFFFFF"):str(P_FONT_WEIGHT, "Bold"):str(P_TEXT, wall_label(idx)):close()
       :open(T_STACK, 0):i64(P_ORIENT, ORIENT_HORIZONTAL):f64(P_SPACING, dot * 0.5)
       :open(T_BORDER, 0):f64(P_WIDTH, dot):f64(P_HEIGHT, dot):str(P_CORNER, dr_s):i64(P_VALIGN, VALIGN_CENTER):str(P_BG, CHIP_BG_HEX[math_floor(idx / 8) % 8]):close()
       :open(T_TEXT, 0):f64(P_FONT_SIZE, th * 0.26):str(P_FG, "#FFFFFFFF"):str(P_TEXT, wall_value(idx)):close()
       :close():close():close()
  end
  enc:close()
  local host = lib.ferro_create(T_BORDER)
  enc:commit(host)
  return host
end

local function para_patch(buf, word, num)
  if num < 0 or num >= 100000 then return end
  local o = word * 6
  buf[o + 4] = 48 + num % 10; num = math_floor(num / 10)
  buf[o + 3] = 48 + num % 10; num = math_floor(num / 10)
  buf[o + 2] = 48 + num % 10; num = math_floor(num / 10)
  buf[o + 1] = 48 + num % 10; num = math_floor(num / 10)
  buf[o + 0] = 48 + num % 10
end

local function make_patchwork_screen(sw, cls, tier, use_signals)
  local sig_tbl = use_signals and SignalTable.new(64) or nil
  local tidx = tier < 1 and 1 or (tier > 20 and 20 or tier)
  local tw, th = WALL_W[tidx], WALL_H[tidx]
  local area_h = WIN_HEIGHT - 56.0 - WALL_CLOCK_HEIGHT
  local pw = math_floor((WIN_WIDTH - CHAT_WIDTH) / PW_PATCH_COLUMNS)
  local ph = math_floor(area_h / PW_PATCH_ROWS)
  local pt_cols = math_floor((pw - PW_GAP) / (tw + PW_GAP)); if pt_cols < 1 then pt_cols = 1 end
  local pt_rows = math_floor((ph - PW_GAP) / (th + PW_GAP)); if pt_rows < 1 then pt_rows = 1 end
  local pad = th * 0.06
  local pt_count = pt_cols * pt_rows

  local clock = make_text(WALL_CLOCK_TEXT, sw.white, false)
  set_thickness(clock, P_MARGIN, 8.0, 0.0, 8.0, 0.0); lib.ferro_set_i64(clock, P_VALIGN, VALIGN_CENTER); lib.ferro_set_i64(clock, P_GRID_ROW, 1)
  local patches = lib.ferro_create(T_CANVAS)

  -- 0. Still
  local p0 = make_patch_box(pw, ph)
  for i = 0, pt_count - 1 do
    local tb = make_tile(sw, tw, th, th, pad, sw.palette[i % 8], i, false)[1]
    lib.ferro_set_f64(tb, P_CLEFT, PW_GAP + (i % pt_cols) * (tw + PW_GAP))
    lib.ferro_set_f64(tb, P_CTOP, PW_GAP + math_floor(i / pt_cols) * (th + PW_GAP))
    lib.ferro_add_child(p0, tb); lib.ferro_release(tb)
  end
  lib.ferro_set_f64(p0, P_CLEFT, 0.0); lib.ferro_set_f64(p0, P_CTOP, 0.0); lib.ferro_add_child(patches, p0); lib.ferro_release(p0)

  -- 1. Charts
  local p1 = make_patch_box(pw, ph)
  local chc = math_floor(pt_cols / 2); if chc < 1 then chc = 1 end
  local chr_ = math_floor(pt_rows / 2); if chr_ < 1 then chr_ = 1 end
  local chw, chh = 2.0 * tw + PW_GAP, 2.0 * th + PW_GAP
  local step = chw / (PW_CHART_POINTS - 1)
  local geoms, pens = {}, {}
  for i = 0, chc * chr_ - 1 do
    local ox = PW_GAP + (i % chc) * (chw + PW_GAP)
    local oy = PW_GAP + math_floor(i / chc) * (chh + PW_GAP)
    local pb = lib.ferro_path_begin(FERRO_FILL_NONZERO)
    for pt = 0, PW_CHART_POINTS - 1 do
      local at = pt * 0.125
      local val = 0.5 + 0.38 * math_sin(at * 0.32 + i * 0.77) + 0.08 * math_sin(at * 1.7 + i)
      local px, py = ox + pt * step, oy + chh * (1.0 - val)
      if pt == 0 then lib.ferro_path_figure(pb, px, py, false) else lib.ferro_path_line_to(pb, px, py) end
    end
    lib.ferro_path_end_figure(pb, false)
    geoms[i + 1] = lib.ferro_path_finish(pb); pens[i + 1] = sw.draw_chart_pens[i % 8]
  end
  CHARTS_POOL[#CHARTS_POOL + 1] = { geoms, pens }
  local ch_obj = lib.ferro_create(cls[5]); lib.ferro_set_f64(ch_obj, P_WIDTH, pw); lib.ferro_set_f64(ch_obj, P_HEIGHT, ph)
  lib.ferro_object_set_data(ch_obj, ffi.cast("void*", #CHARTS_POOL), nil); lib.ferro_add_child(p1, ch_obj); lib.ferro_release(ch_obj)
  lib.ferro_set_f64(p1, P_CLEFT, pw); lib.ferro_set_f64(p1, P_CTOP, 0.0); lib.ferro_add_child(patches, p1); lib.ferro_release(p1)

  -- 2. Recolor
  local p2 = make_patch_box(pw, ph)
  local recolor_tiles = {}
  for i = 0, pt_count - 1 do
    local c = (i + math_floor(math_floor(i / pt_cols) / pt_rows)) % 8
    local tb = make_tile(sw, tw, th, th, pad, sw.palette[c], i, false)[1]
    lib.ferro_set_f64(tb, P_CLEFT, PW_GAP + (i % pt_cols) * (tw + PW_GAP))
    lib.ferro_set_f64(tb, P_CTOP, PW_GAP + math_floor(i / pt_cols) * (th + PW_GAP))
    lib.ferro_add_child(p2, tb); recolor_tiles[i] = tb
  end
  lib.ferro_set_f64(p2, P_CLEFT, pw * 2.0); lib.ferro_set_f64(p2, P_CTOP, 0.0); lib.ferro_add_child(patches, p2); lib.ferro_release(p2)

  -- 3. Cards
  local cards_patch = make_patch_box(pw, ph)
  local cr = math_floor(pt_rows / 4); if cr < 1 then cr = 1 end
  local ch = th + cr * (th + PW_GAP)
  local sl = math_floor((ph - PW_GAP) / (ch + PW_GAP)); if sl < 1 then sl = 1 end
  local card_places = sl + 1
  local card_moves = -1
  local card_placed = {}
  local card_pool = {}
  for p = 1, card_places do
    card_placed[p] = 0
    local title = make_text(th * 0.30, sw.white, true)
    local hdr = lib.ferro_create(T_BORDER); lib.ferro_set_f64(hdr, P_WIDTH, pt_cols * tw + (pt_cols - 1) * PW_GAP); lib.ferro_set_f64(hdr, P_HEIGHT, th)
    set_corner(hdr, WALL_CORNER); set_thickness(hdr, P_PADDING, pad, pad, pad, pad); lib.ferro_set_bool(hdr, P_CLIP, true); lib.ferro_add_child(hdr, title)
    local root_c = lib.ferro_create(T_STACK); lib.ferro_set_f64(root_c, P_SPACING, PW_GAP); set_thickness(root_c, P_MARGIN, PW_GAP, 0.0, PW_GAP, 0.0)
    local shift = lib.ferro_create(T_TRANSLATE); lib.ferro_set_handle(root_c, P_RTRANSFORM, shift); lib.ferro_add_child(root_c, hdr)
    local tiles = {}
    for _ = 1, cr do
      local line = lib.ferro_create(T_STACK); lib.ferro_set_i64(line, P_ORIENT, ORIENT_HORIZONTAL); lib.ferro_set_f64(line, P_SPACING, PW_GAP)
      for _ = 1, pt_cols do
        local tile = make_tile(sw, tw, th, th, pad, 0, -1, true); lib.ferro_add_child(line, tile[1]); tiles[#tiles + 1] = tile
      end
      lib.ferro_add_child(root_c, line); lib.ferro_release(line)
    end
    card_pool[p] = { -1, root_c, hdr, title, shift, tiles, false }
  end
  lib.ferro_set_f64(cards_patch, P_CLEFT, 0.0); lib.ferro_set_f64(cards_patch, P_CTOP, ph); lib.ferro_add_child(patches, cards_patch)

  -- 4. Reorder
  local p4 = make_patch_box(pw, ph)
  local reorder_count = math_floor((pt_count * 2) / 5); if reorder_count < 1 then reorder_count = 1 end
  local reorder_swapped = -1
  local reorder_wrap = lib.ferro_create(T_WRAP); lib.ferro_set_f64(reorder_wrap, P_ITEM_SP, PW_GAP); lib.ferro_set_f64(reorder_wrap, P_LINE_SP, PW_GAP)
  for i = 0, reorder_count - 1 do
    local h = tonumber(ffi.cast("uint32_t", i) * ffi.cast("uint32_t", 2654435761))
    local units = (bit.rshift(h, 22) % 3) + 1
    local tb = make_tile(sw, units * tw + (units - 1) * PW_GAP, th, th, pad, sw.palette[i % 8], i, false)[1]
    lib.ferro_add_child(reorder_wrap, tb); lib.ferro_release(tb)
  end
  local rf = lib.ferro_create(T_BORDER); lib.ferro_set_f64(rf, P_WIDTH, pw); lib.ferro_set_f64(rf, P_HEIGHT, ph)
  set_thickness(rf, P_PADDING, PW_GAP, PW_GAP, PW_GAP, PW_GAP); lib.ferro_add_child(rf, reorder_wrap); lib.ferro_add_child(p4, rf); lib.ferro_release(rf)
  lib.ferro_set_f64(p4, P_CLEFT, pw); lib.ferro_set_f64(p4, P_CTOP, ph); lib.ferro_add_child(patches, p4); lib.ferro_release(p4)

  -- 5. Deep
  local p5 = make_patch_box(pw, ph)
  local deep_cols, deep_rows = chc, chr_
  local deep_numbers = {}
  for i = 0, chc * chr_ - 1 do
    local num = make_text(th * 0.30, sw.white, true)
    set_s(num, P_TEXT, string_format("%03d", (i * 7 + math_floor(math_floor(i / chc) / chr_)) % 1000))
    local inner = num
    for lv = PW_DEPTH - 1, 0, -1 do
      local nest = lib.ferro_create(T_BORDER); lib.ferro_set_handle(nest, P_BG, sw.palette[(i + lv) % 8])
      set_thickness(nest, P_PADDING, pad, pad, pad, pad); lib.ferro_add_child(nest, inner)
      if inner ~= num then lib.ferro_release(inner) end
      inner = nest
    end
    lib.ferro_set_f64(inner, P_WIDTH, chw); lib.ferro_set_f64(inner, P_HEIGHT, chh)
    lib.ferro_set_f64(inner, P_CLEFT, PW_GAP + (i % chc) * (chw + PW_GAP)); lib.ferro_set_f64(inner, P_CTOP, PW_GAP + math_floor(i / chc) * (chh + PW_GAP))
    lib.ferro_add_child(p5, inner); lib.ferro_release(inner); deep_numbers[i] = num
  end
  lib.ferro_set_f64(p5, P_CLEFT, pw * 2.0); lib.ferro_set_f64(p5, P_CTOP, ph); lib.ferro_add_child(patches, p5); lib.ferro_release(p5)

  -- 6. Scroll
  local p6 = make_patch_box(pw, ph)
  local scroll_total = math_floor(100000 / pt_cols)
  local scroll_visible = pt_rows
  local scroll_last_first = 0
  local scroll_stack = lib.ferro_create(T_STACK); set_thickness(scroll_stack, P_MARGIN, 0.0, PW_GAP, 0.0, 0.0)
  local scroll_enc = FrameEncoder.new(8192)
  local scroll_rows = {}
  for r = 0, scroll_visible - 1 do
    local h = make_scroll_row_batched(scroll_enc, pt_cols, tw, th, r)
    lib.ferro_add_child(scroll_stack, h); scroll_rows[r + 1] = h
  end
  lib.ferro_add_child(p6, scroll_stack); lib.ferro_set_f64(p6, P_CLEFT, 0.0); lib.ferro_set_f64(p6, P_CTOP, ph * 2.0); lib.ferro_add_child(patches, p6); lib.ferro_release(p6)

  -- 7. Paragraph (zero-copy FFI uint8_t buffer)
  local p7 = make_patch_box(pw, ph)
  local para_words = pt_count * 3
  local para_changed = 0
  local para_len = para_words > 0 and (para_words * 6 - 1) or 0
  local para_buf = ffi.new("uint8_t[?]", para_len > 0 and para_len or 1)
  local para_cptr = ffi.cast("const char*", para_buf)
  for w = 0, para_words - 1 do
    if w > 0 then para_buf[w * 6 - 1] = 32 end
    para_patch(para_buf, w, w == 0 and 0 or w)
  end
  local para_text = make_text(th * 0.30, sw.white, false)
  lib.ferro_set_f64(para_text, P_LINE_HEIGHT, th * 0.30 * 1.4); lib.ferro_set_f64(para_text, P_WIDTH, pw - 2.0 * PW_GAP)
  lib.ferro_set_i64(para_text, P_WRAPPING, WRAP_WRAP); lib.ferro_set_f64(para_text, P_CLEFT, PW_GAP); lib.ferro_set_f64(para_text, P_CTOP, PW_GAP)
  lib.ferro_set_str(para_text, P_TEXT, para_cptr, para_len)
  lib.ferro_add_child(p7, para_text); lib.ferro_set_f64(p7, P_CLEFT, pw); lib.ferro_set_f64(p7, P_CTOP, ph * 2.0); lib.ferro_add_child(patches, p7); lib.ferro_release(p7)

  -- 8. Pile
  local p8 = make_patch_box(pw, ph)
  local pic = pt_cols - 1; if pic < 1 then pic = 1 end
  local pir = pt_rows - 1; if pir < 1 then pir = 1 end
  local pile_count = pic * pir
  local pile_tiles = {}
  for i = 0, pile_count - 1 do
    local tb = make_tile(sw, chw, chh, th, 0.0, sw.pile_trans[i % 8], i, false)[1]
    lib.ferro_set_f64(tb, P_CLEFT, PW_GAP + (i % pic) * (tw + PW_GAP)); lib.ferro_set_f64(tb, P_CTOP, PW_GAP + math_floor(i / pic) * (th + PW_GAP))
    lib.ferro_add_child(p8, tb); pile_tiles[i] = tb
  end
  local pile_opaque = 0; lib.ferro_set_handle(pile_tiles[0], P_BG, sw.pile_opaque)
  lib.ferro_set_f64(p8, P_CLEFT, pw * 2.0); lib.ferro_set_f64(p8, P_CTOP, ph * 2.0); lib.ferro_add_child(patches, p8); lib.ferro_release(p8)

  -- 9. Chat pane
  local chat_gif_bmps = {}
  for f = 0, 7 do
    local gpx, gn = make_gif_pixels(f)
    chat_gif_bmps[f] = lib.ferro_bitmap_from_pixels(32, 32, FERRO_PIXEL_RGBA8888, FERRO_ALPHA_OPAQUE, 128, gpx, gn)
  end
  local chat_list_stack = lib.ferro_create(T_STACK); set_thickness(chat_list_stack, P_MARGIN, 8.0, 8.0, 8.0, 0.0)
  local chat_slots = {}
  local chat_token_count = 0
  local chat_last_block = -1
  for i = 0, CHAT_TURN_LEN - 1 do
    local k = chat_block_kind(i)
    if k == CHAT_KIND_USER then
      local tb = make_text(CHAT_TEXT, sw.white, false); set_s(tb, P_TEXT, CHAT_TEXTS[i])
      lib.ferro_set_f64(tb, P_LINE_HEIGHT, CHAT_TEXT * 1.4); lib.ferro_set_i64(tb, P_WRAPPING, WRAP_WRAP)
      local b = lib.ferro_create(T_BORDER); lib.ferro_set_handle(b, P_BG, sw.chat_user); set_corner(b, 10.0)
      set_thickness(b, P_PADDING, 10.0, 6.0, 10.0, 6.0); lib.ferro_set_i64(b, P_HALIGN, HALIGN_RIGHT); set_thickness(b, P_MARGIN, 0.0, 0.0, 0.0, 8.0)
      lib.ferro_add_child(b, tb); chat_slots[i] = { b, tb, 0, k, -1, 999999, 0, nil }
    elseif k == CHAT_KIND_HEADING or k == CHAT_KIND_PARAGRAPH then
      local sz = k == CHAT_KIND_HEADING and CHAT_HEADING_TEXT or CHAT_TEXT
      local tb = make_text(sz, sw.white, k == CHAT_KIND_HEADING); lib.ferro_set_f64(tb, P_LINE_HEIGHT, sz * 1.4); lib.ferro_set_i64(tb, P_WRAPPING, WRAP_WRAP)
      set_thickness(tb, P_MARGIN, 0.0, 0.0, 0.0, 8.0); chat_slots[i] = { tb, tb, 0, k, -1, 999999, 0, nil }
    elseif k == CHAT_KIND_CODE then
      local tb = make_text(CHAT_CODE_TEXT, sw.white, false); lib.ferro_set_f64(tb, P_LINE_HEIGHT, CHAT_CODE_TEXT * 1.4); lib.ferro_set_i64(tb, P_WRAPPING, WRAP_WRAP)
      local b = lib.ferro_create(T_BORDER); lib.ferro_set_handle(b, P_BG, sw.chat_panel); set_corner(b, 6.0)
      set_thickness(b, P_PADDING, 8.0, 8.0, 8.0, 8.0); set_thickness(b, P_MARGIN, 0.0, 0.0, 0.0, 8.0)
      lib.ferro_add_child(b, tb); chat_slots[i] = { b, tb, 0, k, -1, 999999, 0, nil }
    elseif k == CHAT_KIND_GIF then
      local img = lib.ferro_create(T_IMAGE); lib.ferro_set_f64(img, P_WIDTH, CHAT_GIF_SIZE); lib.ferro_set_f64(img, P_HEIGHT, CHAT_GIF_SIZE)
      lib.ferro_set_handle(img, P_SOURCE, chat_gif_bmps[0]); set_thickness(img, P_MARGIN, 0.0, 0.0, 0.0, 8.0)
      chat_slots[i] = { img, 0, img, k, -1, 999999, 0, nil }
    elseif k == CHAT_KIND_BUTTONS then
      local row = lib.ferro_create(T_STACK); lib.ferro_set_i64(row, P_ORIENT, ORIENT_HORIZONTAL); lib.ferro_set_f64(row, P_SPACING, 6.0); set_thickness(row, P_MARGIN, 0.0, 0.0, 0.0, 8.0)
      for _, lbl_s in ipairs({ "Apply", "Show diff", "Dismiss" }) do
        local btn = lib.ferro_create(T_BUTTON); set_s(btn, P_CONTENT, lbl_s); lib.ferro_add_child(row, btn); lib.ferro_release(btn)
      end
      chat_slots[i] = { row, 0, 0, k, -1, 999999, 0, nil }
    else
      local st = lib.ferro_create(T_STACK); set_thickness(st, P_MARGIN, 0.0, 0.0, 0.0, 8.0); local trows = {}
      for r = 0, 5 do
        local line = lib.ferro_create(T_GRID); set_s(line, P_COL_DEFS, "*,*,*,*")
        for c = 0, 3 do
          local cell = make_text(CHAT_CODE_TEXT, sw.white, r == 0); set_s(cell, P_TEXT, TABLE_CELLS[r][c])
          lib.ferro_set_f64(cell, P_LINE_HEIGHT, CHAT_CODE_TEXT * 1.4); lib.ferro_set_i64(cell, P_GRID_COL, c); lib.ferro_add_child(line, cell); lib.ferro_release(cell)
        end
        local b = lib.ferro_create(T_BORDER)
        if r == 0 or (r % 2) == 1 then lib.ferro_set_handle(b, P_BG, sw.chat_panel) end
        set_thickness(b, P_PADDING, 6.0, 3.0, 6.0, 3.0); lib.ferro_add_child(b, line); lib.ferro_release(line); trows[r] = b
      end
      chat_slots[i] = { st, 0, 0, k, -1, 999999, 0, trows }
    end
  end

  local chat_scroller = lib.ferro_create(T_SCROLLER); lib.ferro_set_i64(chat_scroller, P_VSCROLL, SCROLL_HIDDEN); lib.ferro_set_i64(chat_scroller, P_HSCROLL, SCROLL_DISABLED)
  lib.ferro_add_child(chat_scroller, chat_list_stack)
  local chat_spinner_tilt = lib.ferro_create(T_ROTATE)
  local sp = lib.ferro_create(T_BORDER); lib.ferro_set_f64(sp, P_WIDTH, CHAT_SPINNER_SIZE); lib.ferro_set_f64(sp, P_HEIGHT, CHAT_SPINNER_SIZE)
  set_corner(sp, CHAT_SPINNER_SIZE * 0.5); lib.ferro_set_handle(sp, P_BORDER_BRUSH, sw.palette[5]); set_thickness(sp, P_BORDER_THICK, 2.5, 2.5, 2.5, 2.5)
  lib.ferro_set_handle(sp, P_RTRANSFORM, chat_spinner_tilt)
  local chat_status_tb = make_text(CHAT_TEXT, sw.white, false); lib.ferro_set_f64(chat_status_tb, P_LINE_HEIGHT, CHAT_TEXT * 1.4)
  local sline = lib.ferro_create(T_STACK); lib.ferro_set_i64(sline, P_ORIENT, ORIENT_HORIZONTAL); lib.ferro_set_f64(sline, P_SPACING, 6.0)
  set_thickness(sline, P_MARGIN, 8.0, 0.0, 8.0, 0.0); lib.ferro_set_i64(sline, P_VALIGN, VALIGN_CENTER)
  lib.ferro_add_child(sline, sp); lib.ferro_add_child(sline, chat_status_tb); lib.ferro_release(sp)
  local sbar = lib.ferro_create(T_BORDER); lib.ferro_set_handle(sbar, P_BG, sw.chat_panel); lib.ferro_set_i64(sbar, P_GRID_ROW, 1); lib.ferro_add_child(sbar, sline); lib.ferro_release(sline)
  local croot = lib.ferro_create(T_GRID); lib.ferro_set_f64(croot, P_WIDTH, CHAT_WIDTH); lib.ferro_set_handle(croot, P_BG, sw.chat_bg)
  set_s(croot, P_ROW_DEFS, "*,28"); lib.ferro_set_i64(croot, P_GRID_COL, 1); lib.ferro_add_child(croot, chat_scroller); lib.ferro_add_child(croot, sbar); lib.ferro_release(sbar)
  local body = lib.ferro_create(T_GRID); set_s(body, P_COL_DEFS, "*,320"); lib.ferro_set_i64(body, P_GRID_ROW, 2)
  lib.ferro_add_child(body, patches); lib.ferro_add_child(body, croot); lib.ferro_release(patches); lib.ferro_release(croot)
  local root = lib.ferro_create(T_GRID); lib.ferro_set_handle(root, P_BG, sw.wall_bg); set_s(root, P_ROW_DEFS, "56,24,*")
  local top = make_top_bar(sw, "Patchwork"); lib.ferro_add_child(root, top); lib.ferro_add_child(root, clock); lib.ferro_add_child(root, body)
  lib.ferro_release(top); lib.ferro_release(body)

  local sig_clk, sig_spin
  if use_signals then
    sig_clk = sig_tbl:create_text(); sig_clk:bind(clock, P_TEXT)
    sig_spin = sig_tbl:create_f64(); sig_spin:bind(chat_spinner_tilt, P_ANGLE)
  end

  local function bind_chat_slot(slot, block_idx, shown)
    local k = slot[4]
    if k == CHAT_KIND_HEADING or k == CHAT_KIND_PARAGRAPH or k == CHAT_KIND_CODE then
      local full = CHAT_TEXTS[block_idx % CHAT_TURN_LEN]
      local flen = #full
      local now = shown >= flen and flen or (shown * CHAT_TOKEN_CHARS < flen and shown * CHAT_TOKEN_CHARS or flen)
      local turn = math_floor(block_idx / CHAT_TURN_LEN)
      if slot[5] == turn and slot[6] == now then return end
      slot[5], slot[6] = turn, now
      local pfx = k == CHAT_KIND_CODE and string_format("// #%05d\n", turn % 100000) or string_format("#%05d ", turn % 100000)
      set_s(slot[2], P_TEXT, pfx .. string_sub(full, 1, now))
    elseif k == CHAT_KIND_TABLE then
      local cnt = shown < 0 and 0 or (shown > 6 and 6 or shown)
      while slot[7] > cnt do
        slot[7] = slot[7] - 1; lib.ferro_remove_child(slot[1], slot[8][slot[7]])
      end
      while slot[7] < cnt do
        lib.ferro_add_child(slot[1], slot[8][slot[7]]); slot[7] = slot[7] + 1
      end
    end
  end

  local S = {
    sw = sw, use_signals = use_signals, sig_tbl = sig_tbl, sig_clk = sig_clk, sig_spin = sig_spin,
    clock = clock, chat_spinner_tilt = chat_spinner_tilt,
    tw = tw, th = th, pt_cols = pt_cols, pt_rows = pt_rows,
    recolor_tiles = recolor_tiles,
    cards_patch = cards_patch, cr = cr, sl = sl, ch = ch, card_places = card_places,
    card_moves = card_moves, card_placed = card_placed, card_pool = card_pool,
    reorder_count = reorder_count, reorder_swapped = reorder_swapped, reorder_wrap = reorder_wrap,
    deep_cols = deep_cols, deep_rows = deep_rows, deep_numbers = deep_numbers,
    scroll_total = scroll_total, scroll_visible = scroll_visible, scroll_last_first = scroll_last_first,
    scroll_stack = scroll_stack, scroll_enc = scroll_enc, scroll_rows = scroll_rows,
    para_words = para_words, para_changed = para_changed, para_len = para_len,
    para_buf = para_buf, para_cptr = para_cptr, para_text = para_text,
    pile_count = pile_count, pile_tiles = pile_tiles, pile_opaque = pile_opaque,
    chat_gif_bmps = chat_gif_bmps, chat_list_stack = chat_list_stack, chat_slots = chat_slots,
    chat_token_count = chat_token_count, chat_last_block = chat_last_block,
    chat_status_tb = chat_status_tb, chat_scroller = chat_scroller,
  }

  local scr = { root = root }
  function scr.on_frame(frame)
    local sw_ = S.sw
    local clk = string_format("frame %06d", frame)
    local spin = frame * CHAT_SPIN_DEGREES
    if S.use_signals then
      S.sig_clk:set_str(clk); S.sig_spin:set_f64(spin)
    else
      set_s(S.clock, P_TEXT, clk); lib.ferro_set_f64(S.chat_spinner_tilt, P_ANGLE, spin)
    end

    -- 2. Recolor
    local pt_cols_, pt_rows_ = S.pt_cols, S.pt_rows
    local rf = ((pt_rows_ - (frame % pt_rows_)) % pt_rows_) * pt_cols_
    for idx = rf, rf + pt_cols_ - 1 do
      local c = (idx + math_floor((math_floor(idx / pt_cols_) + frame) / pt_rows_)) % 8
      lib.ferro_set_handle(S.recolor_tiles[idx], P_BG, sw_.palette[c])
    end

    -- 3. Cards
    local moves = math_floor(frame / PW_CARD_FRAMES)
    local cr_, sl_, ch_, card_places_ = S.cr, S.sl, S.ch, S.card_places
    local card_pool_, card_placed_ = S.card_pool, S.card_placed
    if moves ~= S.card_moves then
      S.card_moves = moves
      local begun = moves * PW_CARD_FRAMES
      local wanted = {}
      local wanted_set = {}
      for p = 0, card_places_ - 1 do
        local wid, _, ok = cards_place(pt_cols_, cr_, sl_, ch_, p, begun)
        wanted[p + 1] = ok and wid or -1
        if ok then wanted_set[wid] = true end
      end
      for pi = 1, card_places_ do
        local pc = card_pool_[pi]
        if pc[7] and not wanted_set[pc[1]] then
          lib.ferro_remove_child(S.cards_patch, pc[2]); pc[7] = false; pc[1] = -1
        end
      end
      local total_t = pt_cols_ * cr_
      for p = 0, card_places_ - 1 do
        local wid = wanted[p + 1]
        if wid < 0 then
          card_placed_[p + 1] = 0
        else
          local found = 0
          for pi = 1, card_places_ do
            if card_pool_[pi][7] and card_pool_[pi][1] == wid then found = pi; break end
          end
          if found == 0 then
            for pi = 1, card_places_ do
              if not card_pool_[pi][7] then found = pi; break end
            end
            if found > 0 then
              local pc = card_pool_[found]; pc[1] = wid
              lib.ferro_set_handle(pc[3], P_BG, sw_.gradient_end[wid % 8])
              set_s(pc[4], P_TEXT, string_format("Group %05d", wid % 100000))
              local tiles = pc[6]
              for i = 1, #tiles do
                local tidx = (wid * total_t + (i - 1)) % 100000
                bind_tile(sw_, tiles[i], tidx, sw_.palette[tidx % 8])
              end
              lib.ferro_add_child(S.cards_patch, pc[2]); pc[7] = true
            end
          end
          if found > 0 then lib.ferro_set_i64(card_pool_[found][2], P_ZINDEX, p) end
          card_placed_[p + 1] = found
        end
      end
    end
    for p = 0, card_places_ - 1 do
      local pi = card_placed_[p + 1]
      if pi > 0 then
        local _, top, ok = cards_place(pt_cols_, cr_, sl_, ch_, p, frame)
        lib.ferro_set_f64(card_pool_[pi][5], P_Y, ok and top or -ch_)
      end
    end

    -- 4. Reorder
    if S.reorder_count >= 2 then
      local swap = (frame * PW_JUMP) % (S.reorder_count - 1)
      local prev = S.reorder_swapped
      if swap ~= prev then
        if prev >= 0 then lib.ferro_panel_move_child(S.reorder_wrap, prev, prev + 1) end
        lib.ferro_panel_move_child(S.reorder_wrap, swap, swap + 1)
        S.reorder_swapped = swap
      end
    end

    -- 5. Deep
    local dcols, drows = S.deep_cols, S.deep_rows
    local df = ((drows - (frame % drows)) % drows) * dcols
    for idx = df, df + dcols - 1 do
      local num = (idx * 7 + math_floor((math_floor(idx / dcols) + frame) / drows)) % 1000
      set_s(S.deep_numbers[idx], P_TEXT, string_format("%03d", num))
    end

    -- 6. Scroll
    local svis = S.scroll_visible
    local span = S.scroll_total - svis; if span < 0 then span = 0 end
    local first = frame % (span + 1)
    if first ~= S.scroll_last_first then
      local srows = S.scroll_rows
      if first == S.scroll_last_first + 1 and svis > 0 then
        local old = table.remove(srows, 1)
        FrameEncoder.clear(old); lib.ferro_remove_child(S.scroll_stack, old); lib.ferro_release(old)
        local nr = make_scroll_row_batched(S.scroll_enc, pt_cols_, S.tw, S.th, first + svis - 1)
        lib.ferro_add_child(S.scroll_stack, nr); srows[#srows + 1] = nr
      else
        for i = 1, #srows do
          local old = srows[i]
          FrameEncoder.clear(old); lib.ferro_remove_child(S.scroll_stack, old); lib.ferro_release(old)
        end
        srows = {}; S.scroll_rows = srows
        for r = 0, svis - 1 do
          local nr = make_scroll_row_batched(S.scroll_enc, pt_cols_, S.tw, S.th, first + r)
          lib.ferro_add_child(S.scroll_stack, nr); srows[r + 1] = nr
        end
      end
      S.scroll_last_first = first
    end

    -- 7. Paragraph
    para_patch(S.para_buf, S.para_changed, S.para_changed)
    S.para_changed = (frame * PW_JUMP) % (S.para_words > 0 and S.para_words or 1)
    para_patch(S.para_buf, S.para_changed, frame % 100000)
    lib.ferro_set_str(S.para_text, P_TEXT, S.para_cptr, S.para_len)

    -- 8. Pile
    local po = S.pile_opaque
    lib.ferro_set_handle(S.pile_tiles[po], P_BG, sw_.pile_trans[po % 8])
    po = (frame * PW_JUMP) % S.pile_count
    S.pile_opaque = po
    lib.ferro_set_handle(S.pile_tiles[po], P_BG, sw_.pile_opaque)

    -- 9. Chat
    local cslots = S.chat_slots
    lib.ferro_set_handle(cslots[11][3], P_SOURCE, S.chat_gif_bmps[math_floor(frame / CHAT_GIF_HOLD) % 8])
    S.chat_token_count = S.chat_token_count + CHAT_TOKENS_PER_FRAME
    local cnt, blk, shw = chat_token_after(S.chat_token_count)
    local doing = CHAT_DOING[chat_block_kind(blk % CHAT_TURN_LEN)]
    set_s(S.chat_status_tb, P_TEXT, string_format("%s... (%06d tokens)", doing, cnt % 1000000))
    local before = S.chat_last_block; S.chat_last_block = blk
    if before >= 0 and before ~= blk then
      bind_chat_slot(cslots[before % CHAT_TURN_LEN], before, 999999)
    end
    if blk < CHAT_TURN_LEN and blk > before then
      local lim = blk < CHAT_TURN_LEN - 1 and blk or CHAT_TURN_LEN - 1
      for b = before + 1, lim do
        lib.ferro_add_child(S.chat_list_stack, cslots[b][1])
      end
    end
    bind_chat_slot(cslots[blk % CHAT_TURN_LEN], blk, shw)
    set_s(S.chat_scroller, P_OFFSET, "0,100000")

    if S.use_signals then S.sig_tbl:apply() end
  end
  scr.on_frame(0)
  return scr
end

local function compute_overtime(samples)
  local n = #samples
  if n <= 0 then return 0, 0, 0, 0, 0, 0, 1.0, 0, 0 end
  local s = {}
  local total = 0.0
  for i = 1, n do s[i] = samples[i]; total = total + samples[i] end
  table_sort(s)
  local mean_ms = total / n
  local p50 = s[math_floor(n / 2) + 1]
  local i95 = math_ceil((n - 1) * 0.95) + 1; if i95 > n then i95 = n end
  local i99 = math_ceil((n - 1) * 0.99) + 1; if i99 > n then i99 = n end
  local p95, p99, max_ms = s[i95], s[i99], s[n]
  local win = ROLLING_WINDOW < n and ROLLING_WINDOW or n
  local wsum = 0.0
  for i = 1, win do wsum = wsum + samples[i] end
  local worst = wsum / win
  for i = win + 1, n do
    wsum = wsum + samples[i] - samples[i - win]
    local m = wsum / win
    if m > worst then worst = m end
  end
  local q = math_floor(n / 4); if q < 1 then q = 1 end
  local esum, lsum = 0.0, 0.0
  for i = 1, q do esum = esum + samples[i]; lsum = lsum + samples[n - q + i] end
  local early, late = esum / q, lsum / q
  local drift = early > 1e-6 and (late / early) or 1.0
  local thresh = (p50 * 2.0 > p50 + 4.0) and (p50 * 2.0) or (p50 + 4.0)
  local spikes = 0
  for i = 1, n do if samples[i] > thresh then spikes = spikes + 1 end end
  return mean_ms, p50, p95, p99, max_ms, worst, drift, spikes * 100.0 / n, spikes
end

local function main()
  local scenario = os.getenv("PERF_SCENARIO") or "gauntlet"
  local def_tier = scenario == "wall" and 20 or (scenario == "patchwork" and 17 or 16)
  local tier = tonumber(os.getenv("PERF_TIER")) or def_tier
  local mode = os.getenv("PERF_MODE") or "direct"
  local use_signals = (mode == "signals")
  local warmup = tonumber(os.getenv("GATE_WARMUP")) or 60
  local frames = tonumber(os.getenv("GATE_FRAMES")) or 240
  local scale = tonumber(os.getenv("GATE_SCALE")) or 2.0
  local capture_path = os.getenv("PERF_CAPTURE_PATH") or ""

  check_rc(lib.ferro_headless_init(0, 0), "headless_init")
  init_ids()
  local sw = make_swatches()
  local cls = register_classes()

  local window = lib.ferro_create(T_WINDOW)
  local t_setup0 = now_ns()
  local scr
  if scenario == "wall" then
    scr = make_wall_screen(sw, tier, use_signals)
  elseif scenario == "patchwork" then
    scr = make_patchwork_screen(sw, cls, tier, use_signals)
  else
    scr = make_gauntlet_screen(sw, cls, tier, scale, use_signals)
  end

  lib.ferro_set_handle(window, P_CONTENT, scr.root); lib.ferro_show(window)
  check_rc(lib.ferro_headless_resize(window, WIN_WIDTH, WIN_HEIGHT, scale), "resize")
  lib.ferro_headless_render(window)
  local setup_ms = (now_ns() - t_setup0) / 1e6

  local on_frame = scr.on_frame
  for k = 1, warmup do on_frame(k); lib.ferro_headless_render(window) end
  local rendered_before = tonumber(lib.ferro_headless_render(window))
  local mut_s, eng_s, wall_s = {}, {}, {}
  local rendered_after = rendered_before
  for i = 1, frames do
    local t0 = now_ns()
    on_frame(warmup + i)
    local t1 = now_ns()
    rendered_after = tonumber(lib.ferro_headless_render(window))
    local t2 = now_ns()
    mut_s[i] = (t1 - t0) / 1e6
    eng_s[i] = (t2 - t1) / 1e6
    wall_s[i] = (t2 - t0) / 1e6
  end

  if #capture_path > 0 then
    check_rc(lib.ferro_headless_png_write(window, capture_path, #capture_path), "png")
  end

  local live_handles = ferroui.handle_count()
  local m_mean, _, m_p95 = compute_overtime(mut_s)
  local e_mean, _, e_p95 = compute_overtime(eng_s)
  local w_mean, w_p50, w_p95, w_p99, w_max, w_worst, w_drift, w_spkt, w_spkc = compute_overtime(wall_s)
  local fps = w_mean > 1e-6 and (1000.0 / w_mean) or 0.0
  local bench = string_format("%s/%d", scenario, tier)
  io.write(string_format(
    'LUA_GATE {"bench":"%s","mode":"%s","frames":%d,"warmup":%d,"scale":%.1f,"setup_ms":%.2f,'
    .. '"mutate_ms_per_frame":%.4f,"engine_ms_per_frame":%.4f,"wall_ms_per_frame":%.4f,"fps":%.1f,'
    .. '"rendered":%d,"live_handles":%d,"wall_p50_ms":%.4f,"wall_p95_ms":%.4f,"wall_p99_ms":%.4f,'
    .. '"wall_max_ms":%.4f,"mutate_p95_ms":%.4f,"engine_p95_ms":%.4f,"worst_window_ms":%.4f,'
    .. '"drift_ratio":%.4f,"spike_count":%d,"spike_pct":%.2f}\n',
    bench, mode, frames, warmup, scale, setup_ms,
    m_mean, e_mean, w_mean, fps,
    rendered_after - rendered_before, live_handles,
    w_p50, w_p95, w_p99, w_max, m_p95, e_p95, w_worst, w_drift, w_spkc, w_spkt
  ))
  io.write(string_format(
    "%s (%s, %dx%d): setup=%.2fms | mutate=%.4fms + engine=%.4fms = wall=%.4fms (%.1f fps) | "
    .. "p50=%.4fms p95=%.4fms p99=%.4fms max=%.4fms worst16=%.4fms drift=%.4fx spikes=%.2f%% | handles=%d\n",
    bench, mode, math_floor(WIN_WIDTH * scale), math_floor(WIN_HEIGHT * scale), setup_ms,
    m_mean, e_mean, w_mean, fps, w_p50, w_p95, w_p99, w_max, w_worst, w_drift, w_spkt, live_handles
  ))
  lib.ferro_release(window)
end

main()
