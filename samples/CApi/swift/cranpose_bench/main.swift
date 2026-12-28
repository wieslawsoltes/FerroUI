// Swift Cranpose benchmark suite over `bindings/swift/full/FerroUI.swift` (Issue #2553, Epic #2549).
// Implements Still Wall, Gauntlet (100% viewport fill, CharacterEllipsis, StackedLayers in
// content > area), and Patchwork + Chat (O(1) panelMoveChild, batched FerroFrameEncoder
// ScrollPatch, 6x4 TableBlock, 512-pt StreamGeometry Charts) in direct and shared-memory signal modes.
#if canImport(Darwin)
import Darwin
#elseif canImport(Glibc)
import Glibc
#endif

// ==================== CONSTANTS & DETERMINISTIC MATH ====================
let WIN_WIDTH = 1280.0
let WIN_HEIGHT = 820.0
let ROLLING_WINDOW = 16
let POST_COUNT = 5000
let BAR_COUNT = 24
let AVATAR_COUNT = 8
let AVATAR_SIZE = 64
let SPARK_POINTS = 48
let LAYER_COLUMNS = 8

let WALL_GAP = 1.0
let WALL_CLOCK_HEIGHT = 24.0
let WALL_CLOCK_TEXT = 14.0
let WALL_CORNER = 2.0
let WALL_CURSOR_WIDTH = 2.0
let WALL_BACKGROUND_ARGB: Int64 = 0xFF0F1220
let WALL_WIDTH = 1280.0
let WALL_HEIGHT = 740.0

let PW_GAP = 1.0
let PW_PATCH_COLUMNS = 3
let PW_PATCH_ROWS = 3
let PW_JUMP: Int64 = 37
let PW_CHART_POINTS = 512
let PW_CHART_STROKE = 1.0
let PW_CARD_FRAMES = 32
let PW_DEPTH = 12
let PW_PILE_ALPHA: Int64 = 0x99
let PW_PILE_OPAQUE_ARGB: Int64 = 0xFF000000

let CHAT_WIDTH = 320.0
let CHAT_TOKENS_PER_FRAME = 4
let CHAT_TOKEN_CHARS = 6
let CHAT_GIF_HOLD = 2
let CHAT_SPINNER_SIZE = 16.0
let CHAT_SPIN_DEGREES = 12.0
let CHAT_GIF_SIZE = 64.0
let CHAT_TEXT = 12.0
let CHAT_HEADING_TEXT = 14.0
let CHAT_CODE_TEXT = 11.0
let CHAT_BG_ARGB: Int64 = 0xFF14182B
let CHAT_USER_ARGB: Int64 = 0xFF2B3A67
let CHAT_PANEL_ARGB: Int64 = 0xFF0B0E1A
let CHAT_TURN_LEN = 15
let GAUNTLET_SCROLL_PER_FRAME = 3.0

// Canonical FerroUI enum values (`bindings/model/ferroui-api.json`)
let ORIENT_HORIZONTAL: Int64 = 0
let WRAP_WRAP: Int64 = 1
let HALIGN_LEFT: Int64 = 1
let HALIGN_CENTER: Int64 = 2
let HALIGN_RIGHT: Int64 = 3
let VALIGN_TOP: Int64 = 1
let VALIGN_CENTER: Int64 = 2
let SCROLL_DISABLED: Int64 = 0
let SCROLL_HIDDEN: Int64 = 2
let STRETCH_UNIFORM_TO_FILL: Int64 = 3

let CHAT_KIND_USER = 0
let CHAT_KIND_HEADING = 1
let CHAT_KIND_PARAGRAPH = 2
let CHAT_KIND_CODE = 3
let CHAT_KIND_TABLE = 4
let CHAT_KIND_GIF = 5
let CHAT_KIND_BUTTONS = 6

let PALETTE_ARGB: [Int64] = [0xFFEF4444, 0xFFF97316, 0xFFEAB308, 0xFF22C55E, 0xFF14B8A6, 0xFF3B82F6, 0xFF8B5CF6, 0xFFEC4899]
let PALETTE_HEX: [String] = ["#FFEF4444", "#FFF97316", "#FFEAB308", "#FF22C55E", "#FF14B8A6", "#FF3B82F6", "#FF8B5CF6", "#FFEC4899"]
let CHIP_BG_ARGB: [Int64] = [0xFFFEE2E2, 0xFFFFEDD5, 0xFFFEF9C3, 0xFFDCFCE7, 0xFFCCFBF1, 0xFFDBEAFE, 0xFFEDE9FE, 0xFFFCE7F3]
let CHIP_BG_HEX: [String] = ["#FFFEE2E2", "#FFFFEDD5", "#FFFEF9C3", "#FFDCFCE7", "#FFCCFBF1", "#FFDBEAFE", "#FFEDE9FE", "#FFFCE7F3"]
let GRADIENT_END_ARGB: [Int64] = [0xFF7F1D1D, 0xFF7C2D12, 0xFF713F12, 0xFF14532D, 0xFF134E4A, 0xFF1E3A8A, 0xFF4C1D95, 0xFF831843]
let LEVEL_BG_ARGB: [Int64] = [0xFFF1F5F9, 0xFFE2E8F0]

let WORDS = [
    "lorem", "ipsum", "dolor", "sit", "amet", "consectetur", "adipiscing", "elit",
    "sed", "do", "eiusmod", "tempor", "incididunt", "ut", "labore", "et", "dolore",
    "magna", "aliqua", "enim", "ad", "minim", "veniam", "quis", "nostrud",
    "exercitation", "ullamco", "laboris", "nisi", "aliquip", "ex", "ea", "commodo",
    "consequat", "duis", "aute", "irure", "in", "reprehenderit", "voluptate",
    "velit", "esse", "cillum", "fugiat", "nulla", "pariatur"
]
let FIRST_NAMES = ["Ada", "Linus", "Grace", "Alan", "Barbara", "Dennis", "Ken", "Margaret", "Edsger", "Donald", "Frances", "John", "Radia", "Tim", "Guido", "Bjarne"]
let LAST_NAMES = ["Lovelace", "Torvalds", "Hopper", "Turing", "Liskov", "Ritchie", "Thompson", "Hamilton", "Dijkstra", "Knuth", "Allen", "McCarthy", "Perlman", "Berners", "Rossum", "Stroustrup"]
let TAGS = ["#rust", "#kotlin", "#compose", "#android", "#gpu", "#layout", "#text", "#perf", "#wgpu", "#skia", "#ui", "#mobile"]

struct CpRng {
    var state: UInt32
    init(_ seed: Int32) {
        let st = (UInt32(bitPattern: seed) &* 0x9E3779B9) ^ 0xA5A5A5A5
        self.state = st == 0 ? 1 : st
    }
    mutating func next() -> UInt32 {
        var x = state
        x ^= x << 13
        x ^= x >> 17
        x ^= x << 5
        state = x
        return x
    }
    mutating func below(_ bound: Int32) -> Int32 { Int32(next() % UInt32(bound)) }
    mutating func unit() -> Double { Double(next() >> 8) / 16777216.0 }
}

struct CpPost {
    let id: Int32
    let color: Int
    let title: String
    let subtitle: String
    let body: String
    let tag0: String, tag0Color: Int
    let tag1: String, tag1Color: Int
    let tag2: String, tag2Color: Int
    let stat0: String, stat1: String, stat2: String
}

func compactCount(_ v: Int32) -> String {
    v >= 1000 ? "\(v / 1000).\((v % 1000) / 100)k" : "\(v)"
}

func buildSentence(_ rng: inout CpRng, _ minW: Int32, _ maxW: Int32, _ dot: Bool) -> String {
    let count = Int(minW + rng.below(maxW - minW + 1))
    var out = ""
    out.reserveCapacity(count * 8)
    for i in 0..<count {
        if i > 0 { out.append(" ") }
        let w = WORDS[Int(rng.below(46))]
        if i == 0 {
            var it = w.utf8.makeIterator()
            if let first = it.next() {
                let up = (first >= 97 && first <= 122) ? first - 32 : first
                out.append(Character(UnicodeScalar(up)))
                var bytes = [UInt8]()
                while let b = it.next() { bytes.append(b) }
                out.append(String(decoding: bytes, as: UTF8.self))
            }
        } else {
            out.append(w)
        }
    }
    if dot { out.append(".") }
    return out
}

func makePosts() -> [CpPost] {
    var posts = [CpPost]()
    posts.reserveCapacity(POST_COUNT)
    for i in 0..<POST_COUNT {
        var rng = CpRng(Int32(i + 1))
        let fn = FIRST_NAMES[Int(rng.below(16))]
        let ln = LAST_NAMES[Int(rng.below(16))]
        _ = rng.below(59); _ = rng.below(1000)
        let color = Int(rng.below(8))
        let author = "\(fn) \(ln)"
        let title = buildSentence(&rng, 4, 8, false)
        let body = buildSentence(&rng, 22, 38, true)
        for _ in 0..<BAR_COUNT { _ = rng.unit() }
        let w0 = Int(rng.below(12)), w1 = Int(rng.below(12)), w2 = Int(rng.below(12))
        let t0 = TAGS[w0], t1 = TAGS[w1], t2 = TAGS[w2]
        let s0 = compactCount(rng.below(20000))
        let s1 = compactCount(rng.below(20000))
        let s2 = compactCount(rng.below(20000))
        _ = rng.below(20000)
        posts.append(CpPost(id: Int32(i), color: color, title: title, subtitle: "by \(author) . \(t0)",
                            body: body, tag0: t0, tag0Color: w0 % 8, tag1: t1, tag1Color: w1 % 8,
                            tag2: t2, tag2Color: w2 % 8, stat0: s0, stat1: s1, stat2: s2))
    }
    return posts
}

struct CpGauntletTier { let columns: Int; let scale: Double; let tickers: Int; let depth: Int; let layers: Int; let layerRows: Int }
let GAUNTLET_TIERS: [CpGauntletTier] = [
    .init(columns: 1, scale: 1.00, tickers: 8, depth: 6, layers: 1, layerRows: 2),
    .init(columns: 2, scale: 0.85, tickers: 12, depth: 8, layers: 1, layerRows: 2),
    .init(columns: 2, scale: 0.70, tickers: 16, depth: 10, layers: 2, layerRows: 3),
    .init(columns: 3, scale: 0.60, tickers: 20, depth: 12, layers: 2, layerRows: 3),
    .init(columns: 3, scale: 0.50, tickers: 28, depth: 14, layers: 2, layerRows: 4),
    .init(columns: 4, scale: 0.45, tickers: 36, depth: 16, layers: 3, layerRows: 4),
    .init(columns: 4, scale: 0.40, tickers: 44, depth: 20, layers: 3, layerRows: 5),
    .init(columns: 5, scale: 0.35, tickers: 56, depth: 24, layers: 3, layerRows: 5),
    .init(columns: 6, scale: 0.30, tickers: 72, depth: 28, layers: 4, layerRows: 6),
    .init(columns: 7, scale: 0.27, tickers: 96, depth: 32, layers: 4, layerRows: 6),
    .init(columns: 8, scale: 0.25, tickers: 120, depth: 40, layers: 4, layerRows: 7),
    .init(columns: 10, scale: 0.20, tickers: 160, depth: 48, layers: 5, layerRows: 7),
    .init(columns: 12, scale: 0.18, tickers: 200, depth: 56, layers: 5, layerRows: 8),
    .init(columns: 14, scale: 0.16, tickers: 240, depth: 64, layers: 5, layerRows: 8),
    .init(columns: 16, scale: 0.14, tickers: 300, depth: 72, layers: 6, layerRows: 9),
    .init(columns: 20, scale: 0.12, tickers: 400, depth: 80, layers: 6, layerRows: 10),
]

struct CpTicker { let symbol: String; let baseCents: Int32; let swingCents: Int32; let step: Int32; let phase: Int32 }
func makeTickers(_ count: Int) -> [CpTicker] {
    var rng = CpRng(31337)
    var out = [CpTicker]()
    out.reserveCapacity(count)
    for _ in 0..<count {
        let len = Int(3 + rng.below(2))
        var bytes = [UInt8]()
        for _ in 0..<len { bytes.append(UInt8(65 + rng.below(26))) }
        let base = 1000 + rng.below(99000)
        let swing = 50 + rng.below(950)
        let step = 1 + rng.below(9)
        let phase = rng.below(2000)
        out.append(CpTicker(symbol: String(decoding: bytes, as: UTF8.self), baseCents: base, swingCents: swing, step: step, phase: phase))
    }
    return out
}

@inline(__always) func cpTriangle(_ value: Int32, _ period: Int32) -> Int32 {
    let pos = ((value % period) + period) % period
    return period / 2 - abs(pos - period / 2)
}
@inline(__always) func cpTickerCents(_ q: CpTicker, _ frame: Int32) -> Int32 {
    let wave = cpTriangle(frame &* q.step &+ q.phase, 2000)
    return q.baseCents &+ q.swingCents &* (wave &- 500) / 500
}
@inline(__always) func cpTickerShare(_ baseC: Int32, _ swingC: Int32, _ step: Int32, _ phase: Int32, _ frame: Int32) -> Double {
    let wave = cpTriangle(frame &* step &+ phase, 2000)
    let cents = baseC &+ swingC &* (wave &- 500) / 500
    let raw = Double(cents &- baseC &+ swingC) / (2.0 * Double(swingC))
    return raw < 0.0 ? 0.0 : (raw > 1.0 ? 1.0 : raw)
}
@inline(__always) func fmt2(_ v: Int32) -> String { v < 10 ? "0\(v)" : "\(v)" }
@inline(__always) func fmtCents(_ cents: Int32) -> String {
    let a = abs(cents)
    return "\(cents < 0 ? "-" : "")\(a / 100).\(fmt2(a % 100))"
}
@inline(__always) func fmtChange(_ baseC: Int32, _ cents: Int32) -> String {
    let bp = (cents &- baseC) &* 10000 / baseC
    let a = abs(bp)
    return "\(bp < 0 ? "-" : "+")\(a / 100).\(fmt2(a % 100))%"
}
@inline(__always) func cpProgressPermille(_ card: Int32, _ frame: Int32) -> Int32 { (frame &* 3 &+ card &* 37) % 1000 }
@inline(__always) func cpBadgeDegrees(_ card: Int32, _ frame: Int32) -> Double { Double(cpTriangle(frame &* 2 &+ card &* 30, 40)) * 0.5 - 5.0 }
@inline(__always) func cpLayerX(_ layer: Int32, _ frame: Int32) -> Double { Double(48 + 28 * layer + cpTriangle(frame * 2 + layer * 37, 160) - 40) }
@inline(__always) func cpLayerY(_ layer: Int32, _ frame: Int32) -> Double { Double(48 + 72 * layer + cpTriangle(frame + layer * 53, 120) - 30) }
@inline(__always) func cpLayerDegrees(_ layer: Int32, _ frame: Int32) -> Double { Double(cpTriangle(frame + layer * 29, 48)) * 0.5 - 6.0 }
@inline(__always) func cpLayerCellColor(_ layer: Int, _ cell: Int) -> Int { (layer * 3 + cell) % 8 }
@inline(__always) func cpWidthFraction(_ frame: Int32) -> Double { 0.92 + 0.08 * Double(cpTriangle(frame * 3, 200)) / 100.0 }
@inline(__always) func cpSparkValue(_ card: Int32, _ pt: Int, _ frame: Int32) -> Double {
    let phase = (Double(frame) + Double(card) * 7.0) * 0.11
    return 0.5 + 0.38 * sin(Double(pt) * 0.32 + phase) + 0.08 * sin(Double(pt) * 1.7 + Double(card))
}

let WALL_W: [Double] = [64,54,46,40,34,30,26,22,19,16,14,12,10,8,7,6,5,5,4,3]
let WALL_H: [Double] = [40,34,29,25,21,18,16,14,12,10, 9, 8, 7,6,5,4,4,3,3,3]
func wallTier(_ t: Int) -> (Double, Double) { let i = max(1, min(20, t)) - 1; return (WALL_W[i], WALL_H[i]) }
func wallFit(_ space: Double, _ tile: Double) -> Int { max(1, Int(floor((space - WALL_GAP) / (tile + WALL_GAP)))) }

func padDigits(_ val: Int, _ width: Int) -> String {
    var v = val < 0 ? 0 : val
    var buf = [UInt8](repeating: 48, count: width)
    var i = width - 1
    while i >= 0 { buf[i] = UInt8(48 + (v % 10)); v /= 10; i -= 1 }
    return String(decoding: buf, as: UTF8.self)
}
@inline(__always) func wallLabel(_ idx: Int) -> String { padDigits(idx, 5) }
@inline(__always) func wallValue(_ idx: Int) -> String {
    let h = (UInt32(truncatingIfNeeded: idx) &* 2654435761) >> 22
    return padDigits(Int(h % 1000), 3)
}
@inline(__always) func wallCursor(_ frame: Int32, _ tiles: Int) -> Int { Int((Int64(frame) * 37) % Int64(max(1, tiles))) }

struct PatchTiles { let columns: Int; let rows: Int; let width: Double; let height: Double }
struct InTurn { let columns: Int; let rows: Int }
@inline(__always) func inTurnStep(_ t: InTurn, _ idx: Int, _ frame: Int) -> Int { (idx / max(1, t.columns) + frame) / max(1, t.rows) }
@inline(__always) func inTurnChangedRow(_ t: InTurn, _ frame: Int) -> Int { (t.rows - (frame % t.rows)) % t.rows }
func pwTiles(_ tw: Double, _ th: Double, _ pw: Double, _ ph: Double) -> PatchTiles {
    PatchTiles(columns: max(1, Int(floor((pw - PW_GAP) / (tw + PW_GAP)))),
               rows: max(1, Int(floor((ph - PW_GAP) / (th + PW_GAP)))), width: tw, height: th)
}
struct CardsSpec { let columns: Int; let rows: Int; let slots: Int; let height: Double }
func makeCardsSpec(_ cols: Int, _ rows: Int, _ th: Double, _ ph: Double) -> CardsSpec {
    let cr = max(1, rows / 4)
    let h = th + Double(cr) * (th + PW_GAP)
    return CardsSpec(columns: cols, rows: cr, slots: max(1, Int((ph - PW_GAP) / (h + PW_GAP))), height: h)
}
func cardsPlace(_ c: CardsSpec, _ place: Int, _ frame: Int) -> (Int, Double)? {
    let moves = frame / PW_CARD_FRAMES
    let along = Double(frame % PW_CARD_FRAMES) / Double(PW_CARD_FRAMES)
    let pitch = c.height + PW_GAP
    let came = (moves + 1) / 2 + (moves + 1) % 2
    if moves % 2 == 0 {
        let id = came + c.slots - 1 - place
        if id < 0 { return nil }
        return (id, PW_GAP + (Double(place) - 1.0 + along) * pitch)
    }
    if place >= c.slots { return nil }
    let other = min(2, c.slots - 1)
    let t = 2.0 * along - 1.0
    let reach = Double(other) * pitch * (1.0 - abs(t))
    let moved = place == 0 ? reach : (place == other ? -reach : 0.0)
    return (came + c.slots - 1 - place, PW_GAP + Double(place) * pitch + moved)
}
@inline(__always) func chartValue(_ idx: Int, _ pt: Int) -> Double {
    let at = Double(pt) * 0.125
    return 0.5 + 0.38 * sin(at * 0.32 + Double(idx) * 0.77) + 0.08 * sin(at * 1.7 + Double(idx))
}
func calcReorderCount(_ tiles: Int) -> Int { max(1, tiles * 2 / 5) }
func reorderSwap(_ frame: Int, _ count: Int) -> Int { Int((Int64(frame) * PW_JUMP) % Int64(max(1, count - 1))) }
func reorderUnits(_ item: Int) -> Int { Int(((UInt32(truncatingIfNeeded: item) &* 2654435761) >> 22) % 3) + 1 }
func reorderWidth(_ units: Int, _ tw: Double) -> Double { Double(units) * tw + Double(units - 1) * PW_GAP }
func scrollRows(_ cols: Int) -> Int { 100000 / max(1, cols) }
func scrollFirst(_ frame: Int, _ total: Int, _ vis: Int) -> Int { frame % (max(0, total - vis) + 1) }
func paraChanged(_ frame: Int, _ words: Int) -> Int { Int((Int64(frame) * PW_JUMP) % Int64(max(1, words))) }
func paraPatch(_ buf: inout [UInt8], _ word: Int, _ num: Int) {
    if num < 0 || num >= 100000 { return }
    var v = num
    let base = word * 6
    buf[base + 4] = UInt8(48 + v % 10); v /= 10
    buf[base + 3] = UInt8(48 + v % 10); v /= 10
    buf[base + 2] = UInt8(48 + v % 10); v /= 10
    buf[base + 1] = UInt8(48 + v % 10); v /= 10
    buf[base + 0] = UInt8(48 + v % 10)
}

let CHAT_TEXTS = [
    "Why does the list stutter when one row changes?",
    "What happens in a frame",
    "The list stutters because a small change starts a large amount of work. The row that changed shows a counter, and the counter gets a new value on every frame. The row measures its text again, which is right, because the text is new. The row then tells its parent that its size may have changed. The parent does not check whether the size really changed. It measures and places every one of its children again, the ones on the screen and the ones kept ready beyond its edges. Each child measures its own text again, although none of that text changed. A frame that should cost one row costs the whole list, and the cost grows with the number of rows, not with the size of the change.",
    "The profile shows the same thing from the other side. Most of the frame goes to text shaping, and nearly all of the shaped strings are equal to the strings of the frame before. The cache of shaped text does not help, because the list asks for each string at a width that differs by a fraction of a point from the width of the last frame, so every lookup misses. Drawing takes a small part of the frame and does not change, because the picture is almost the same.",
    "Three things to change",
    "- Give the row a fixed height. A row whose size cannot change needs no new layout of its parent, so the work stops at the row.",
    "- Round the width that the list passes to its rows to whole points. Equal strings then meet equal widths, and the cache of shaped text answers.",
    "- Read the counter in the draw phase where the toolkit allows it. A value that changes only what is drawn should not start composition or layout.",
    "// Measure only the row that changed.\nfn relayout(rows: &mut [Row], dirty: usize) -> f32 {\n    let row = &mut rows[dirty];\n    if row.width == 320.0 {\n        return row.height;\n    }\n    row.label = \"measured\";\n    row.height = row.measure(320.0);\n    row.height\n}\n\n// A row of fixed height ends the pass.\nfn place(rows: &mut [Row], first: usize) {\n    let mut top = 0.0;\n    for row in &mut rows[first..] {\n        row.top = top;\n        top = top + row.height;\n    }\n}\n",
    "With the boundary in place the frame lays out one row and leaves the others alone. I ran the list of two thousand rows before and after the change, on the same device and at the same scroll position. These are the passes of one frame, as the median of three hundred frames:",
    "", "",
    "Drawing is now the largest pass, and it did not move. The next step is to keep the drawing of the rows that did not change and to draw only the row with the counter. That needs a look at how the list records its rows, which I have not read yet. The picture above turns while the benchmark runs; it stops when the run ends. Tell me whether to apply the three changes, or to show the diff first.",
    "", "Waiting for your answer."
]
let TABLE_CELLS = [
    ["Pass", "Before", "After", "Change"],
    ["Compose", "1.92 ms", "0.31 ms", "-84%"],
    ["Measure", "4.70 ms", "0.22 ms", "-95%"],
    ["Place", "1.18 ms", "0.09 ms", "-92%"],
    ["Draw", "2.46 ms", "2.41 ms", "-2%"],
    ["Frame", "10.26 ms", "3.03 ms", "-70%"]
]
func chatBlockKind(_ slot: Int) -> Int {
    let s = slot % CHAT_TURN_LEN
    if s == 0 { return CHAT_KIND_USER }
    if s == 1 || s == 4 { return CHAT_KIND_HEADING }
    if s == 8 { return CHAT_KIND_CODE }
    if s == 10 { return CHAT_KIND_TABLE }
    if s == 11 { return CHAT_KIND_GIF }
    if s == 13 { return CHAT_KIND_BUTTONS }
    return CHAT_KIND_PARAGRAPH
}
func chatBlockTokens(_ slot: Int) -> Int {
    let k = chatBlockKind(slot)
    if k == CHAT_KIND_HEADING || k == CHAT_KIND_PARAGRAPH || k == CHAT_KIND_CODE {
        return (CHAT_TEXTS[slot % CHAT_TURN_LEN].utf8.count + CHAT_TOKEN_CHARS - 1) / CHAT_TOKEN_CHARS
    }
    return k == CHAT_KIND_TABLE ? 6 : 1
}
func chatDoing(_ slot: Int) -> String {
    switch chatBlockKind(slot) {
    case CHAT_KIND_USER: return "Reading"
    case CHAT_KIND_HEADING, CHAT_KIND_PARAGRAPH: return "Writing"
    case CHAT_KIND_CODE: return "Writing code"
    case CHAT_KIND_TABLE: return "Filling the table"
    case CHAT_KIND_GIF: return "Drawing"
    default: return "Waiting"
    }
}
func chatTokenAfter(_ countIn: Int) -> (count: Int, block: Int, shown: Int) {
    let count = max(1, countIn)
    var starts = [Int](repeating: 0, count: CHAT_TURN_LEN)
    var total = 0
    for i in 0..<CHAT_TURN_LEN { starts[i] = total; total += chatBlockTokens(i) }
    let idx = count - 1
    let turn = idx / total
    let within = idx % total
    var b = CHAT_TURN_LEN - 1
    while starts[b] > within { b -= 1 }
    return (count, turn * CHAT_TURN_LEN + b, within - starts[b] + 1)
}

func makeAvatarPixels(_ idx: Int) -> [UInt8] {
    let P: [[Int]] = [
        [0xEF,0x44,0x44, 0x7F,0x1D,0x1D], [0xF9,0x73,0x16, 0x7C,0x2D,0x12],
        [0xEA,0xB3,0x08, 0x71,0x3F,0x12], [0x22,0xC5,0x5E, 0x14,0x53,0x2D],
        [0x14,0xB8,0xA6, 0x13,0x4E,0x4A], [0x3B,0x82,0xF6, 0x1E,0x3A,0x8A],
        [0x8B,0x5C,0xF6, 0x4C,0x1D,0x95], [0xEC,0x48,0x99, 0x83,0x18,0x43]
    ]
    let c = P[idx % 8]
    var out = [UInt8](repeating: 255, count: AVATAR_SIZE * AVATAR_SIZE * 4)
    for y in 0..<AVATAR_SIZE {
        for x in 0..<AVATAR_SIZE {
            let t = (x + y) * 255 / (AVATAR_SIZE * 2 - 2)
            let inv = 255 - t
            let o = (y * AVATAR_SIZE + x) * 4
            out[o + 0] = UInt8((c[0] * inv + c[3] * t) / 255)
            out[o + 1] = UInt8((c[1] * inv + c[4] * t) / 255)
            out[o + 2] = UInt8((c[2] * inv + c[5] * t) / 255)
            out[o + 3] = 255
        }
    }
    return out
}

func makeGifPixels(_ f: Int) -> [UInt8] {
    let size = 32; let center = 16.0
    let angle = Double(f) * 6.283185307179586 / 8.0
    let dx = cos(angle) * 9.0, dy = sin(angle) * 9.0
    var out = [UInt8](repeating: 255, count: size * size * 4)
    for y in 0..<size {
        for x in 0..<size {
            let px = Double(x) + 0.5 - center, py = Double(y) + 0.5 - center
            let dist = sqrt(px * px + py * py)
            let dot = sqrt((px - dx) * (px - dx) + (py - dy) * (py - dy))
            let o = (y * size + x) * 4
            if dot <= 4.0 { out[o] = 96; out[o+1] = 165; out[o+2] = 250 }
            else if abs(dist - 9.0) <= 2.0 { out[o] = 51; out[o+1] = 65; out[o+2] = 85 }
            else { out[o] = 15; out[o+1] = 23; out[o+2] = 42 }
        }
    }
    return out
}

// ==================== FFI HELPERS ====================
@inline(__always) func nowNs() -> Int64 {
    var ts = timespec(); clock_gettime(CLOCK_MONOTONIC, &ts)
    return Int64(ts.tv_sec) * 1_000_000_000 + Int64(ts.tv_nsec)
}
func errText() -> String {
    if let p = try? FerroAbi.Core.lastError() { return String(cString: p) }
    return "ferro error"
}
@inline(__always) func chk(_ rc: Int32) {
    if rc != 0 { fputs("cranpose_swift error (\(rc)): \(errText())\n", stderr); exit(1) }
}
@inline(__always) func create(_ tid: Int64) -> UInt64 {
    let h = try! FerroAbi.Core.create(tid)
    if h == 0 { fputs("create failed: \(errText())\n", stderr); exit(1) }
    return h
}
@inline(__always) func setH(_ h: UInt64, _ p: Int64, _ v: UInt64) { chk(try! FerroAbi.Core.setHandle(h, p, v)) }
@inline(__always) func setF(_ h: UInt64, _ p: Int64, _ v: Double) { chk(try! FerroAbi.Core.setF64(h, p, v)) }
@inline(__always) func setI(_ h: UInt64, _ p: Int64, _ v: Int64) { chk(try! FerroAbi.Core.setI64(h, p, v)) }
@inline(__always) func setB(_ h: UInt64, _ p: Int64, _ v: Bool) { chk(try! FerroAbi.Core.setBool(h, p, v)) }
@inline(__always) func setS(_ h: UInt64, _ p: Int64, _ s: String) {
    let rc: Int32 = s.utf8.withContiguousStorageIfAvailable { buf in
        buf.baseAddress!.withMemoryRebound(to: CChar.self, capacity: buf.count) { ptr in
            try! FerroAbi.Core.setStr(h, p, ptr, Int64(buf.count))
        }
    } ?? s.withCString { ptr in
        try! FerroAbi.Core.setStr(h, p, ptr, Int64(s.utf8.count))
    }
    chk(rc)
}
@inline(__always) func setBytes(_ h: UInt64, _ p: Int64, _ bytes: [UInt8]) {
    let rc: Int32 = bytes.withUnsafeBufferPointer { buf in
        buf.baseAddress!.withMemoryRebound(to: CChar.self, capacity: buf.count) { ptr in
            try! FerroAbi.Core.setStr(h, p, ptr, Int64(buf.count))
        }
    }
    chk(rc)
}
@inline(__always) func addCh(_ parent: UInt64, _ child: UInt64) { chk(try! FerroAbi.Core.addChild(parent, child)) }
@inline(__always) func remCh(_ parent: UInt64, _ child: UInt64) { _ = try! FerroAbi.Core.removeChild(parent, child) }
@inline(__always) func rel(_ h: UInt64) { _ = try! FerroAbi.Core.release(h) }
@inline(__always) func setThick(_ h: UInt64, _ p: Int64, _ l: Double, _ t: Double, _ r: Double, _ b: Double) {
    var v = FerroValue.thickness(l, t, r, b)
    withUnsafePointer(to: &v) { ptr in chk(try! FerroAbi.Values.setValue(h, p, UnsafeRawPointer(ptr))) }
}
@inline(__always) func fmtG(_ v: Double) -> String {
    let r = (v * 1000.0).rounded() / 1000.0
    if r == r.rounded() { return "\(Int(r))" }
    return "\(r)"
}
@inline(__always) func setCorner(_ h: UInt64, _ r: Double) { setS(h, FerroProps.cornerRadius, fmtG(r)) }
func makeBrush(_ argb: Int64) -> UInt64 {
    let b = create(FerroTypes.SolidColorBrush)
    var v = FerroValue.color(argb)
    withUnsafePointer(to: &v) { ptr in chk(try! FerroAbi.Values.setValue(b, FerroProps.color, UnsafeRawPointer(ptr))) }
    return b
}
func propId(_ name: String) -> Int64 {
    name.withCString { ptr in try! FerroAbi.Core.propertyId(ptr, Int64(name.utf8.count)) }
}

var pRowDefs: Int64 = 0
var pColDefs: Int64 = 0
var pTextTrimming: Int64 = 0

final class Swatches {
    let white, black, ink, body, muted, hairline, up, down, surface, topBar, subtitle: UInt64
    let wallBg, layerBg, nestedBg, pileOpaque, chatBg, chatUser, chatPanel: UInt64
    let palette, chipBg, gradientEnd, levelBg, pileTrans: [UInt64]
    let drawHairline: Int64
    let drawPalette, drawChartPens: [Int64]

    init() {
        white = makeBrush(0xFFFFFFFF); black = makeBrush(0xFF000000); ink = makeBrush(0xFF0F172A)
        body = makeBrush(0xFF334155); muted = makeBrush(0xFF64748B); hairline = makeBrush(0xFFE2E8F0)
        up = makeBrush(0xFF15803D); down = makeBrush(0xFFB91C1C); surface = makeBrush(0xFFF1F5F9)
        topBar = makeBrush(0xFF0F172A); subtitle = makeBrush(0xFF94A3B8); wallBg = makeBrush(WALL_BACKGROUND_ARGB)
        layerBg = makeBrush(0xC01E293B); nestedBg = makeBrush(0xE6FFFFFF); pileOpaque = makeBrush(PW_PILE_OPAQUE_ARGB)
        chatBg = makeBrush(CHAT_BG_ARGB); chatUser = makeBrush(CHAT_USER_ARGB); chatPanel = makeBrush(CHAT_PANEL_ARGB)
        drawHairline = try! FerroAbi.Controls.drawBrush(0xFFE2E8F0)
        palette = PALETTE_ARGB.map(makeBrush)
        chipBg = CHIP_BG_ARGB.map(makeBrush)
        gradientEnd = GRADIENT_END_ARGB.map(makeBrush)
        levelBg = LEVEL_BG_ARGB.map(makeBrush)
        pileTrans = PALETTE_ARGB.map { makeBrush(($0 & 0x00FFFFFF) | (PW_PILE_ALPHA << 24)) }
        drawPalette = PALETTE_ARGB.map { try! FerroAbi.Controls.drawBrush($0) }
        drawChartPens = PALETTE_ARGB.map { try! FerroAbi.Controls.drawPen($0, PW_CHART_STROKE) }
    }
}

func makeText(_ sz: Double, _ fg: UInt64, _ bold: Bool) -> UInt64 {
    let tb = create(FerroTypes.TextBlock)
    setF(tb, FerroProps.fontSize, sz); setH(tb, FerroProps.foreground, fg)
    if bold { setS(tb, FerroProps.fontWeight, "Bold") }
    return tb
}
func makeParagraph(_ sz: Double, _ fg: UInt64, _ maxLines: Int64, _ bold: Bool) -> UInt64 {
    let tb = makeText(sz, fg, bold)
    setF(tb, FerroProps.lineHeight, sz * 1.4); setI(tb, FerroProps.maxLines, maxLines)
    setI(tb, FerroProps.textWrapping, WRAP_WRAP); setS(tb, pTextTrimming, "CharacterEllipsis")
    return tb
}
func makeTopBar(_ sw: Swatches, _ title: String) -> UInt64 {
    let t = makeText(18.0, sw.white, true); setS(t, FerroProps.text, title)
    let sub = makeText(12.0, sw.subtitle, false); setS(sub, FerroProps.text, "FerroUI Swift C ABI Cranpose Benchmark")
    let col = create(FerroTypes.StackPanel); setI(col, FerroProps.verticalAlignment, VALIGN_CENTER)
    addCh(col, t); addCh(col, sub); rel(t); rel(sub)
    let bar = create(FerroTypes.Border); setH(bar, FerroProps.background, sw.topBar)
    setThick(bar, FerroProps.padding, 16, 0, 16, 0); addCh(bar, col); rel(col)
    return bar
}

// ==================== CUSTOM CONTROLS ====================
final class BarInst {
    var kind: Int32 = 0; var radius: Double = 0; var trackBrush: Int64 = 0; var fillBrush: Int64 = 0
    var baseCents: Int32 = 0; var swingCents: Int32 = 0; var step: Int32 = 0; var phase: Int32 = 0
    var card: Int32 = 0; var frame: Int32 = 0
}
final class SparkInst { var card: Int32 = 0; var frame: Int32 = 0; var fillBrush: Int64 = 0; var linePen: Int64 = 0 }
final class ChartsInst { var geoms: [UInt64] = []; var pens: [Int64] = [] }

let barRenderCb: @convention(c) (UnsafeMutableRawPointer?, UInt64, Int64) -> Int32 = { data, obj, ctx in
    guard let data = data else { return 0 }
    let st = Unmanaged<BarInst>.fromOpaque(data).takeUnretainedValue()
    let bw = (try? FerroAbi.Controls.layoutBoundsWidth(obj)) ?? 0
    let bh = (try? FerroAbi.Controls.layoutBoundsHeight(obj)) ?? 0
    if bw <= 0 || bh <= 0 { return 0 }
    let share = st.kind == 0
        ? cpTickerShare(st.baseCents, st.swingCents, st.step, st.phase, st.frame)
        : Double(cpProgressPermille(st.card, st.frame)) / 1000.0
    let rc = (try? FerroAbi.Controls.drawRect(ctx, 0, 0, bw, bh, st.radius, st.radius, st.trackBrush, 0)) ?? -1
    if rc != 0 { return rc }
    let fw = bw * share
    if fw > 0 { return (try? FerroAbi.Controls.drawRect(ctx, 0, 0, fw, bh, st.radius, st.radius, st.fillBrush, 0)) ?? -1 }
    return 0
}

let sparkRenderCb: @convention(c) (UnsafeMutableRawPointer?, UInt64, Int64) -> Int32 = { data, obj, ctx in
    guard let data = data else { return 0 }
    let st = Unmanaged<SparkInst>.fromOpaque(data).takeUnretainedValue()
    let w = (try? FerroAbi.Controls.layoutBoundsWidth(obj)) ?? 0
    let h = (try? FerroAbi.Controls.layoutBoundsHeight(obj)) ?? 0
    if w <= 0 || h <= 0 { return 0 }
    let step = w / Double(SPARK_POINTS - 1)
    let ab = (try? FerroAbi.Drawing.pathBegin(Int32(FerroConstants.FERRO_FILL_NONZERO))) ?? 0
    let sb = (try? FerroAbi.Drawing.pathBegin(Int32(FerroConstants.FERRO_FILL_NONZERO))) ?? 0
    if ab <= 0 || sb <= 0 { return 0 }
    _ = try? FerroAbi.Drawing.pathFigure(ab, 0.0, h, true)
    for i in 0..<SPARK_POINTS {
        let px = Double(i) * step
        let py = h * (1.0 - cpSparkValue(st.card, i, st.frame))
        _ = try? FerroAbi.Drawing.pathLineTo(ab, px, py)
        if i == 0 { _ = try? FerroAbi.Drawing.pathFigure(sb, px, py, false) }
        else { _ = try? FerroAbi.Drawing.pathLineTo(sb, px, py) }
    }
    _ = try? FerroAbi.Drawing.pathLineTo(ab, w, h)
    _ = try? FerroAbi.Drawing.pathEndFigure(ab, true)
    _ = try? FerroAbi.Drawing.pathEndFigure(sb, false)
    let ag = (try? FerroAbi.Drawing.pathFinish(ab)) ?? 0
    let sg = (try? FerroAbi.Drawing.pathFinish(sb)) ?? 0
    if ag != 0 { _ = try? FerroAbi.Drawing.drawGeometry(ctx, ag, st.fillBrush, 0); rel(ag) }
    if sg != 0 { _ = try? FerroAbi.Drawing.drawGeometry(ctx, sg, 0, st.linePen); rel(sg) }
    return 0
}

let chartsRenderCb: @convention(c) (UnsafeMutableRawPointer?, UInt64, Int64) -> Int32 = { data, _, ctx in
    guard let data = data else { return 0 }
    let st = Unmanaged<ChartsInst>.fromOpaque(data).takeUnretainedValue()
    for i in 0..<st.geoms.count {
        if st.geoms[i] != 0 { _ = try? FerroAbi.Drawing.drawGeometry(ctx, st.geoms[i], 0, st.pens[i]) }
    }
    return 0
}

struct CustomClasses { let barCls, barFrameProp, sparkCls, sparkFrameProp, chartsCls: Int64 }
func registerClasses() -> CustomClasses {
    let base = Int32(FerroConstants.FERRO_BASE_CONTROL)
    let sigI64 = Int32(FerroConstants.FERRO_SIGNAL_I64)
    let aff = FerroConstants.FERRO_PROPERTY_AFFECTS_RENDER
    let barCls = "SwiftCranposeBar".withCString { try! FerroAbi.Controls.classRegister($0, 16, base) }
    let barFp = "Frame".withCString { p in "".withCString { d in try! FerroAbi.Controls.propertyRegister(barCls, p, 5, sigI64, 0, d, aff) } }
    chk(try! FerroAbi.Controls.classOnRender(barCls, unsafeBitCast(barRenderCb, to: UnsafeRawPointer.self)))
    let sparkCls = "SwiftCranposeSparkline".withCString { try! FerroAbi.Controls.classRegister($0, 22, base) }
    let sparkFp = "Frame".withCString { p in "".withCString { d in try! FerroAbi.Controls.propertyRegister(sparkCls, p, 5, sigI64, 0, d, aff) } }
    chk(try! FerroAbi.Controls.classOnRender(sparkCls, unsafeBitCast(sparkRenderCb, to: UnsafeRawPointer.self)))
    let chartsCls = "SwiftCranposeCharts".withCString { try! FerroAbi.Controls.classRegister($0, 19, base) }
    chk(try! FerroAbi.Controls.classOnRender(chartsCls, unsafeBitCast(chartsRenderCb, to: UnsafeRawPointer.self)))
    return CustomClasses(barCls: barCls, barFrameProp: barFp, sparkCls: sparkCls, sparkFrameProp: sparkFp, chartsCls: chartsCls)
}

struct TileH { let border, label, value, spot: UInt64 }
func makeTile(_ sw: Swatches, _ w: Double, _ h: Double, _ textH: Double, _ pad: Double, _ bg: UInt64, _ idx: Int, _ keep: Bool) -> TileH {
    let lbl = makeText(textH * 0.30, sw.white, true)
    let val = makeText(textH * 0.26, sw.white, false)
    let dot = textH * 0.22
    let spot = create(FerroTypes.Border)
    setF(spot, FerroProps.width, dot); setF(spot, FerroProps.height, dot)
    setCorner(spot, dot * 0.5); setI(spot, FerroProps.verticalAlignment, VALIGN_CENTER)
    let line = create(FerroTypes.StackPanel)
    setI(line, FerroProps.orientation, ORIENT_HORIZONTAL); setF(line, FerroProps.spacing, dot * 0.5)
    addCh(line, spot); addCh(line, val)
    let content = create(FerroTypes.StackPanel); addCh(content, lbl); addCh(content, line)
    let b = create(FerroTypes.Border)
    setF(b, FerroProps.width, w); setF(b, FerroProps.height, h)
    setCorner(b, WALL_CORNER); setThick(b, FerroProps.padding, pad, pad, pad, pad)
    setB(b, FerroProps.clipToBounds, true)
    if bg != 0 { setH(b, FerroProps.background, bg) }
    addCh(b, content)
    if idx >= 0 {
        setS(lbl, FerroProps.text, wallLabel(idx)); setS(val, FerroProps.text, wallValue(idx))
        setH(spot, FerroProps.background, sw.chipBg[(idx / 8) % 8])
    }
    rel(line); rel(content)
    if !keep { rel(lbl); rel(val); rel(spot) }
    return TileH(border: b, label: keep ? lbl : 0, value: keep ? val : 0, spot: keep ? spot : 0)
}
func bindTile(_ sw: Swatches, _ th: TileH, _ idx: Int, _ bg: UInt64) {
    setS(th.label, FerroProps.text, wallLabel(idx)); setS(th.value, FerroProps.text, wallValue(idx))
    setH(th.spot, FerroProps.background, sw.chipBg[(idx / 8) % 8])
    if bg != 0 { setH(th.border, FerroProps.background, bg) }
}

// ==================== SCREEN 1: STILL WALL ====================
final class WallScreen {
    let root, clock, cursorShift: UInt64
    let columns, tiles: Int
    let tw, th: Double
    let useSignals: Bool
    var sigTbl: FerroSignalTable?
    var slotClock: Int64 = -1
    var slotX, slotY: FerroSignal?

    init(_ sw: Swatches, _ tier: Int, _ useSignals: Bool) {
        self.useSignals = useSignals
        (tw, th) = wallTier(tier)
        columns = wallFit(WALL_WIDTH, tw); let rows = wallFit(WALL_HEIGHT, th); tiles = columns * rows
        clock = makeText(WALL_CLOCK_TEXT, sw.white, false)
        setThick(clock, FerroProps.margin, 8, 0, 8, 0)
        setI(clock, FerroProps.verticalAlignment, VALIGN_CENTER); setI(clock, FerroProps.gridRow, 1)

        let wall = create(FerroTypes.Canvas); setB(wall, FerroProps.clipToBounds, true); setI(wall, FerroProps.gridRow, 2)
        let pad = th * 0.06
        for i in 0..<tiles {
            let t = makeTile(sw, tw, th, th, pad, sw.palette[i % 8], i, false)
            setF(t.border, FerroProps.canvasLeft, WALL_GAP + Double(i % columns) * (tw + WALL_GAP))
            setF(t.border, FerroProps.canvasTop, WALL_GAP + Double(i / columns) * (th + WALL_GAP))
            addCh(wall, t.border); rel(t.border)
        }
        cursorShift = create(FerroTypes.TranslateTransform)
        let cur = create(FerroTypes.Border); setF(cur, FerroProps.width, tw); setF(cur, FerroProps.height, th)
        setCorner(cur, WALL_CORNER); setH(cur, FerroProps.borderBrush, sw.white)
        setThick(cur, FerroProps.borderThickness, WALL_CURSOR_WIDTH, WALL_CURSOR_WIDTH, WALL_CURSOR_WIDTH, WALL_CURSOR_WIDTH)
        setH(cur, FerroProps.renderTransform, cursorShift); addCh(wall, cur); rel(cur)

        root = create(FerroTypes.Grid); setH(root, FerroProps.background, sw.wallBg); setS(root, pRowDefs, "56,24,*")
        let top = makeTopBar(sw, "Still wall"); addCh(root, top); addCh(root, clock); addCh(root, wall); rel(top); rel(wall)

        if useSignals {
            let tbl = try! FerroSignalTable(capacity: 64)
            sigTbl = tbl
            slotClock = try! FerroAbi.Signals.signalNew(Int32(FerroConstants.FERRO_SIGNAL_TEXT))
            slotX = try! tbl.createF64(0.0); slotY = try! tbl.createF64(0.0)
            _ = try! FerroAbi.Signals.signalBind(slotClock, clock, FerroProps.text)
            _ = try! slotX!.bind(FerroObject(handle: cursorShift), property: FerroProps.x)
            _ = try! slotY!.bind(FerroObject(handle: cursorShift), property: FerroProps.y)
        }
        onFrame(0)
    }

    func onFrame(_ frame: Int32) {
        let clk = "frame \(padDigits(Int(frame), 6))"
        let ci = wallCursor(frame, tiles)
        let cx = WALL_GAP + Double(ci % columns) * (tw + WALL_GAP)
        let cy = WALL_GAP + Double(ci / columns) * (th + WALL_GAP)
        if useSignals {
            clk.withCString { chk(try! FerroAbi.Signals.signalSetStr(slotClock, $0, Int64(clk.utf8.count))) }
            slotX!.setF64(cx); slotY!.setF64(cy)
            _ = try! sigTbl!.apply()
        } else {
            setS(clock, FerroProps.text, clk); setF(cursorShift, FerroProps.x, cx); setF(cursorShift, FerroProps.y, cy)
        }
    }
}

// ==================== SCREEN 2: GAUNTLET ====================
final class TickerH {
    let q: CpTicker; let price, change, barObj: UInt64; let bar: BarInst; var wasUp = true
    init(_ q: CpTicker, _ price: UInt64, _ change: UInt64, _ barObj: UInt64, _ bar: BarInst) {
        self.q = q; self.price = price; self.change = change; self.barObj = barObj; self.bar = bar
    }
}
final class CardH {
    let avatar, title, subtitle, body, percent, progObj, sparkObj, badge, badgeTilt: UInt64
    let prog: BarInst; let spark: SparkInst
    let chipB, chipT, stat: [UInt64]
    var badgeVisible = true; var cardIdx: Int32 = 0
    init(_ avatar: UInt64, _ title: UInt64, _ subtitle: UInt64, _ body: UInt64, _ percent: UInt64,
         _ progObj: UInt64, _ sparkObj: UInt64, _ prog: BarInst, _ spark: SparkInst,
         _ chipB: [UInt64], _ chipT: [UInt64], _ stat: [UInt64], _ badge: UInt64, _ badgeTilt: UInt64) {
        self.avatar = avatar; self.title = title; self.subtitle = subtitle; self.body = body; self.percent = percent
        self.progObj = progObj; self.sparkObj = sparkObj; self.prog = prog; self.spark = spark
        self.chipB = chipB; self.chipT = chipT; self.stat = stat; self.badge = badge; self.badgeTilt = badgeTilt
    }
}
struct ClusterChipH { let border, text: UInt64; let rem, col: Int }
final class LayerH {
    let layer: Int32; let tilt, shift, nestedTilt: UInt64
    var slotTilt, slotX, slotY, slotNested: FerroSignal?
    init(_ layer: Int32, _ tilt: UInt64, _ shift: UInt64, _ nestedTilt: UInt64) {
        self.layer = layer; self.tilt = tilt; self.shift = shift; self.nestedTilt = nestedTilt
    }
}

func makeColsDef(_ cols: Int, _ gap: Double) -> String {
    let g = fmtG(gap)
    var out = ""
    for i in 0..<cols { if i > 0 { out.append(",\(g),") }; out.append("*") }
    return out
}

final class GauntletScreen {
    let root, content, listShift: UInt64
    let tier: CpGauntletTier; let cls: CustomClasses
    let posts: [CpPost]; let avatars: [UInt64]
    let sparkFills, sparkPens: [Int64]
    var tickers: [TickerH] = []; var cardRows: [[CardH]] = []; var clusterRows: [[ClusterChipH]] = []; var layers: [LayerH] = []
    var lastFirstRow: Int32 = -1
    let useSignals: Bool; var sigTbl: FerroSignalTable?; var slotW, slotSy: FerroSignal?

    init(_ sw: Swatches, _ cls: CustomClasses, _ tierIdx: Int, _ useSignals: Bool) {
        self.tier = GAUNTLET_TIERS[max(1, min(16, tierIdx)) - 1]
        self.cls = cls; self.posts = makePosts(); self.useSignals = useSignals
        if useSignals { sigTbl = try! FerroSignalTable(capacity: 256) }
        let s = tier.scale
        avatars = (0..<AVATAR_COUNT).map { i in
            let px = makeAvatarPixels(i)
            return (try! Bitmap.fromPixels(width: Int32(AVATAR_SIZE), height: Int32(AVATAR_SIZE), pixels: px, stride: Int32(AVATAR_SIZE * 4), format: Bitmap.rgba8888, alpha: Bitmap.opaque)).handle
        }
        sparkFills = PALETTE_ARGB.map { try! FerroAbi.Controls.drawBrush(($0 & 0x00FFFFFF) | (0x38 << 24)) }
        sparkPens = PALETTE_ARGB.map { try! FerroAbi.Controls.drawPen($0, 1.5 * s) }

        let tickerPanel = create(FerroTypes.WrapPanel)
        setF(tickerPanel, FerroProps.itemSpacing, 4.0 * s); setF(tickerPanel, FerroProps.lineSpacing, 4.0 * s)
        setThick(tickerPanel, FerroProps.margin, 8.0 * s, 8.0 * s, 8.0 * s, 8.0 * s)
        for (i, q) in makeTickers(tier.tickers).enumerated() {
            let sym = makeText(10.0 * s, sw.ink, true); setS(sym, FerroProps.text, q.symbol); setI(sym, FerroProps.verticalAlignment, VALIGN_CENTER)
            let price = makeText(10.0 * s, sw.body, false); setI(price, FerroProps.verticalAlignment, VALIGN_CENTER)
            let change = makeText(10.0 * s, sw.up, false); setI(change, FerroProps.verticalAlignment, VALIGN_CENTER)
            let barObj = create(cls.barCls); setF(barObj, FerroProps.width, 20.0 * s); setF(barObj, FerroProps.height, 4.0 * s)
            setI(barObj, FerroProps.verticalAlignment, VALIGN_CENTER)
            let bar = BarInst(); bar.kind = 0; bar.radius = 2.0 * s; bar.trackBrush = sw.drawHairline; bar.fillBrush = sw.drawPalette[i % 8]
            bar.baseCents = q.baseCents; bar.swingCents = q.swingCents; bar.step = q.step; bar.phase = q.phase
            chk(try! FerroAbi.Controls.objectSetData(barObj, Unmanaged.passUnretained(bar).toOpaque(), nil))
            let row = create(FerroTypes.StackPanel); setI(row, FerroProps.orientation, ORIENT_HORIZONTAL); setF(row, FerroProps.spacing, 4.0 * s)
            addCh(row, sym); addCh(row, price); addCh(row, change); addCh(row, barObj)
            let b = create(FerroTypes.Border); setH(b, FerroProps.background, sw.white); setCorner(b, 6.0 * s)
            setThick(b, FerroProps.padding, 6.0 * s, 3.0 * s, 6.0 * s, 3.0 * s); addCh(b, row); addCh(tickerPanel, b)
            rel(sym); rel(row); rel(b)
            tickers.append(TickerH(q, price, change, barObj, bar))
        }

        let sets = s <= 0.16 ? 3 : (s <= 0.45 ? 2 : 1)
        let listStack = create(FerroTypes.StackPanel)
        listShift = create(FerroTypes.TranslateTransform); setH(listStack, FerroProps.renderTransform, listShift)
        let colsDef = makeColsDef(tier.columns, 8.0 * s); let clCols = makeColsDef(3, 2.0 * s)
        let shadow = "0 \(fmtG(s)) \(fmtG(3.0 * s)) 0 #3D000000"
        let flbls = ["likes", "replies", "shares"]

        for _ in 0..<sets {
            for _ in 0..<5 {
                let rowRoot = create(FerroTypes.Grid)
                setThick(rowRoot, FerroProps.margin, 8.0 * s, 0, 8.0 * s, 8.0 * s); setS(rowRoot, pColDefs, colsDef)
                var rowCards = [CardH]()
                for c in 0..<tier.columns {
                    let av = create(FerroTypes.Image); setF(av, FerroProps.width, 32.0 * s); setF(av, FerroProps.height, 32.0 * s)
                    setI(av, FerroProps.stretch, STRETCH_UNIFORM_TO_FILL)
                    let avc = create(FerroTypes.Border); setCorner(avc, 16.0 * s); setB(avc, FerroProps.clipToBounds, true)
                    setI(avc, FerroProps.verticalAlignment, VALIGN_CENTER); setThick(avc, FerroProps.margin, 0, 0, 8.0 * s, 0); addCh(avc, av)
                    let title = makeParagraph(13.0 * s, sw.ink, 2, true)
                    let sub = makeText(11.0 * s, sw.muted, false); setI(sub, FerroProps.maxLines, 1); setS(sub, pTextTrimming, "CharacterEllipsis")
                    let ht = create(FerroTypes.StackPanel); setI(ht, FerroProps.verticalAlignment, VALIGN_CENTER); addCh(ht, title); addCh(ht, sub); setI(ht, FerroProps.gridColumn, 1)
                    let hdr = create(FerroTypes.Grid); setS(hdr, pColDefs, "Auto,*"); addCh(hdr, avc); addCh(hdr, ht); rel(avc); rel(ht)
                    let body = makeParagraph(12.0 * s, sw.body, 4, false)
                    let progObj = create(cls.barCls); setF(progObj, FerroProps.height, 6.0 * s); setI(progObj, FerroProps.verticalAlignment, VALIGN_CENTER)
                    let prog = BarInst(); prog.kind = 1; prog.radius = 3.0 * s; prog.trackBrush = sw.drawHairline; prog.fillBrush = sw.drawPalette[0]
                    chk(try! FerroAbi.Controls.objectSetData(progObj, Unmanaged.passUnretained(prog).toOpaque(), nil))
                    let pct = makeText(10.0 * s, sw.muted, false); setI(pct, FerroProps.verticalAlignment, VALIGN_CENTER)
                    setThick(pct, FerroProps.margin, 6.0 * s, 0, 0, 0); setI(pct, FerroProps.gridColumn, 1)
                    let prow = create(FerroTypes.Grid); setS(prow, pColDefs, "*,Auto"); addCh(prow, progObj); addCh(prow, pct)
                    let sparkObj = create(cls.sparkCls); setF(sparkObj, FerroProps.height, 36.0 * s)
                    let spark = SparkInst(); spark.fillBrush = sparkFills[0]; spark.linePen = sparkPens[0]
                    chk(try! FerroAbi.Controls.objectSetData(sparkObj, Unmanaged.passUnretained(spark).toOpaque(), nil))
                    let cflow = create(FerroTypes.WrapPanel); setF(cflow, FerroProps.itemSpacing, 4.0 * s); setF(cflow, FerroProps.lineSpacing, 4.0 * s)
                    var chipB = [UInt64](); var chipT = [UInt64]()
                    for _ in 0..<3 {
                        let ct = makeText(10.0 * s, sw.ink, false); let cb = create(FerroTypes.Border)
                        setCorner(cb, 10.0 * s); setThick(cb, FerroProps.padding, 8.0 * s, 3.0 * s, 8.0 * s, 3.0 * s)
                        addCh(cb, ct); addCh(cflow, cb); chipB.append(cb); chipT.append(ct)
                    }
                    let footer = create(FerroTypes.Grid); setS(footer, pColDefs, "*,1,*,1,*")
                    var stats = [UInt64]()
                    for k in 0..<3 {
                        if k > 0 { let d = create(FerroTypes.Border); setH(d, FerroProps.background, sw.hairline); setI(d, FerroProps.gridColumn, Int64(k * 2 - 1)); addCh(footer, d); rel(d) }
                        let st = makeText(12.0 * s, sw.ink, true); setI(st, FerroProps.horizontalAlignment, HALIGN_CENTER)
                        let fl = makeText(9.0 * s, sw.muted, false); setS(fl, FerroProps.text, flbls[k]); setI(fl, FerroProps.horizontalAlignment, HALIGN_CENTER)
                        let ctr = create(FerroTypes.StackPanel); addCh(ctr, st); addCh(ctr, fl); setI(ctr, FerroProps.gridColumn, Int64(k * 2))
                        addCh(footer, ctr); rel(fl); rel(ctr); stats.append(st)
                    }
                    let col = create(FerroTypes.StackPanel); setF(col, FerroProps.spacing, 6.0 * s)
                    addCh(col, hdr); addCh(col, body); addCh(col, prow); addCh(col, sparkObj); addCh(col, cflow); addCh(col, footer)
                    rel(hdr); rel(prow); rel(cflow); rel(footer)
                    let fbox = create(FerroTypes.Border); setH(fbox, FerroProps.background, sw.white); setH(fbox, FerroProps.borderBrush, sw.hairline)
                    setThick(fbox, FerroProps.borderThickness, 1, 1, 1, 1); setCorner(fbox, 12.0 * s)
                    let pi = max(10.0 * s - 1.0, 0.0); setThick(fbox, FerroProps.padding, pi, pi, pi, pi)
                    setS(fbox, FerroProps.boxShadow, shadow); addCh(fbox, col); rel(col)
                    let hot = makeText(9.0 * s, sw.white, true); setS(hot, FerroProps.text, "HOT")
                    let badge = create(FerroTypes.Border); setH(badge, FerroProps.background, sw.palette[0])
                    setCorner(badge, 8.0 * s); setThick(badge, FerroProps.padding, 6.0 * s, 2.0 * s, 6.0 * s, 2.0 * s)
                    setI(badge, FerroProps.horizontalAlignment, HALIGN_RIGHT); setI(badge, FerroProps.verticalAlignment, VALIGN_TOP)
                    setThick(badge, FerroProps.margin, 6.0 * s, 6.0 * s, 6.0 * s, 6.0 * s); setF(badge, FerroProps.opacity, 0.9)
                    let btilt = create(FerroTypes.RotateTransform); setH(badge, FerroProps.renderTransform, btilt); addCh(badge, hot); rel(hot)
                    let cpBox = create(FerroTypes.Panel); setI(cpBox, FerroProps.verticalAlignment, VALIGN_TOP)
                    addCh(cpBox, fbox); addCh(cpBox, badge); rel(fbox); setI(cpBox, FerroProps.gridColumn, Int64(c * 2))
                    addCh(rowRoot, cpBox); rel(cpBox)
                    rowCards.append(CardH(av, title, sub, body, pct, progObj, sparkObj, prog, spark, chipB, chipT, stats, badge, btilt))
                }
                addCh(listStack, rowRoot); rel(rowRoot)
                cardRows.append(rowCards)
            }
            var chips = [ClusterChipH]()
            var inner: UInt64 = 0
            for rem in 0...tier.depth {
                let row = create(FerroTypes.Grid); setS(row, pColDefs, clCols)
                for c in 0..<3 {
                    let txt = makeText(9.0 * s, sw.white, false); setI(txt, FerroProps.textWrapping, WRAP_WRAP)
                    let b = create(FerroTypes.Border); setCorner(b, 2.0 * s); setI(b, FerroProps.verticalAlignment, VALIGN_TOP)
                    setI(b, FerroProps.gridColumn, Int64(c * 2)); addCh(b, txt); addCh(row, b)
                    chips.append(ClusterChipH(border: b, text: txt, rem: rem, col: c))
                }
                let stack = create(FerroTypes.StackPanel); setF(stack, FerroProps.spacing, s); addCh(stack, row); rel(row)
                if inner != 0 { addCh(stack, inner); rel(inner) }
                let view = create(FerroTypes.Border); setH(view, FerroProps.background, sw.levelBg[rem % 2])
                setCorner(view, 4.0 * s); setThick(view, FerroProps.padding, 3.0 * s, s, s, s); addCh(view, stack); rel(stack)
                inner = view
            }
            setThick(inner, FerroProps.margin, 8.0 * s, 0, 8.0 * s, 8.0 * s); addCh(listStack, inner); rel(inner)
            clusterRows.append(chips)
        }

        let viewport = create(FerroTypes.Border); setB(viewport, FerroProps.clipToBounds, true); addCh(viewport, listStack); rel(listStack)
        let area = create(FerroTypes.Grid); setB(area, FerroProps.clipToBounds, true); setI(area, FerroProps.gridRow, 1); addCh(area, viewport); rel(viewport)

        for l in 0..<tier.layers {
            let title = makeText(13.0, sw.white, true); setS(title, FerroProps.text, "Stacked layer \(l + 1)")
            let cells = create(FerroTypes.StackPanel); setF(cells, FerroProps.spacing, 3.0)
            for r in 0..<tier.layerRows {
                let line = create(FerroTypes.StackPanel); setI(line, FerroProps.orientation, ORIENT_HORIZONTAL); setF(line, FerroProps.spacing, 3.0)
                for c in 0..<LAYER_COLUMNS {
                    let cell = r * LAYER_COLUMNS + c
                    let lbl = makeText(9.0, sw.white, false); setS(lbl, FerroProps.text, "\(cell + 1)")
                    setI(lbl, FerroProps.horizontalAlignment, HALIGN_CENTER); setI(lbl, FerroProps.verticalAlignment, VALIGN_CENTER)
                    let bc = create(FerroTypes.Border); setH(bc, FerroProps.background, sw.palette[cpLayerCellColor(l, cell)])
                    setCorner(bc, 4.0); setF(bc, FerroProps.width, 22.0); setF(bc, FerroProps.height, 22.0)
                    addCh(bc, lbl); addCh(line, bc); rel(lbl); rel(bc)
                }
                addCh(cells, line); rel(line)
            }
            let hd = makeText(11.0, sw.ink, true); setS(hd, FerroProps.text, "Nested in layer \(l + 1)")
            let nb = makeText(11.0, sw.body, false); setS(nb, FerroProps.text, "Tilts against its panel")
            let nl = create(FerroTypes.StackPanel); setF(nl, FerroProps.spacing, 2.0); addCh(nl, hd); addCh(nl, nb)
            let nested = create(FerroTypes.Border); setH(nested, FerroProps.background, sw.nestedBg); setCorner(nested, 8.0)
            setThick(nested, FerroProps.padding, 8, 6, 8, 6)
            let ntilt = create(FerroTypes.RotateTransform); setH(nested, FerroProps.renderTransform, ntilt)
            addCh(nested, nl); rel(hd); rel(nb); rel(nl)
            let body = create(FerroTypes.StackPanel); setF(body, FerroProps.spacing, 8.0); addCh(body, title); addCh(body, cells); addCh(body, nested)
            rel(title); rel(cells); rel(nested)
            let panel = create(FerroTypes.Border); setH(panel, FerroProps.background, sw.layerBg); setCorner(panel, 12.0)
            setThick(panel, FerroProps.padding, 10, 10, 10, 10); setS(panel, FerroProps.boxShadow, "0 6 18 0 #59000000")
            let tilt = create(FerroTypes.RotateTransform); setH(panel, FerroProps.renderTransform, tilt); addCh(panel, body); rel(body)
            let outer = create(FerroTypes.Border); setI(outer, FerroProps.horizontalAlignment, HALIGN_LEFT); setI(outer, FerroProps.verticalAlignment, VALIGN_TOP)
            let shift = create(FerroTypes.TranslateTransform); setH(outer, FerroProps.renderTransform, shift); addCh(outer, panel); rel(panel)
            addCh(area, outer); rel(outer)
            let lh = LayerH(Int32(l), tilt, shift, ntilt)
            if let tbl = sigTbl {
                lh.slotTilt = try! tbl.createF64(0.0); lh.slotX = try! tbl.createF64(0.0)
                lh.slotY = try! tbl.createF64(0.0); lh.slotNested = try! tbl.createF64(0.0)
                _ = try! lh.slotTilt!.bind(FerroObject(handle: tilt), property: FerroProps.angle)
                _ = try! lh.slotX!.bind(FerroObject(handle: shift), property: FerroProps.x)
                _ = try! lh.slotY!.bind(FerroObject(handle: shift), property: FerroProps.y)
                _ = try! lh.slotNested!.bind(FerroObject(handle: ntilt), property: FerroProps.angle)
            }
            layers.append(lh)
        }

        content = create(FerroTypes.Grid); setS(content, pRowDefs, "Auto,*"); setI(content, FerroProps.horizontalAlignment, HALIGN_LEFT)
        setI(content, FerroProps.gridRow, 1); addCh(content, tickerPanel); addCh(content, area); rel(tickerPanel); rel(area)
        root = create(FerroTypes.Grid); setH(root, FerroProps.background, sw.surface); setS(root, pRowDefs, "56,*")
        let top = makeTopBar(sw, "Gauntlet"); addCh(root, top); addCh(root, content); rel(top)
        if let tbl = sigTbl {
            slotW = try! tbl.createF64(WIN_WIDTH); slotSy = try! tbl.createF64(0.0)
            _ = try! slotW!.bind(FerroObject(handle: content), property: FerroProps.width)
            _ = try! slotSy!.bind(FerroObject(handle: listShift), property: FerroProps.y)
        }
        onFrame(sw, 0)
    }

    func rebind(_ sw: Swatches, _ firstRow: Int32) {
        var crIdx = 0
        for st in 0..<clusterRows.count {
            let base = Int(firstRow) + st * 6
            for r in 0..<5 {
                let pbase = (base + r) * tier.columns
                for (c, cv) in cardRows[crIdx].enumerated() {
                    let pi = (pbase + c) % POST_COUNT
                    let p = posts[pi]
                    cv.cardIdx = Int32(pi)
                    setH(cv.avatar, FerroProps.source, avatars[p.color % AVATAR_COUNT])
                    setS(cv.title, FerroProps.text, p.title); setS(cv.subtitle, FerroProps.text, p.subtitle); setS(cv.body, FerroProps.text, p.body)
                    cv.prog.card = Int32(pi); cv.prog.fillBrush = sw.drawPalette[p.color % 8]
                    cv.spark.card = Int32(pi); cv.spark.fillBrush = sparkFills[p.color % 8]; cv.spark.linePen = sparkPens[p.color % 8]
                    setS(cv.chipT[0], FerroProps.text, p.tag0); setH(cv.chipB[0], FerroProps.background, sw.chipBg[p.tag0Color % 8])
                    setS(cv.chipT[1], FerroProps.text, p.tag1); setH(cv.chipB[1], FerroProps.background, sw.chipBg[p.tag1Color % 8])
                    setS(cv.chipT[2], FerroProps.text, p.tag2); setH(cv.chipB[2], FerroProps.background, sw.chipBg[p.tag2Color % 8])
                    setS(cv.stat[0], FerroProps.text, p.stat0); setS(cv.stat[1], FerroProps.text, p.stat1); setS(cv.stat[2], FerroProps.text, p.stat2)
                    let vis = (pi % 3) == 0
                    if vis != cv.badgeVisible { cv.badgeVisible = vis; setB(cv.badge, FerroProps.isVisible, vis) }
                }
                crIdx += 1
            }
            let clId = base / 6
            for ch in clusterRows[st] {
                setH(ch.border, FerroProps.background, sw.palette[(clId + ch.rem + ch.col) % 8])
                setS(ch.text, FerroProps.text, "d\(clId).\(ch.rem).\(ch.col)")
            }
        }
    }

    func onFrame(_ sw: Swatches, _ frame: Int32) {
        let cw = WIN_WIDTH * cpWidthFraction(frame)
        let totalScroll = Double(frame) * GAUNTLET_SCROLL_PER_FRAME
        let rowH = max(260.0 * tier.scale, 24.0)
        let firstRow = Int32(totalScroll / rowH)
        let subY = -(totalScroll - Double(firstRow) * rowH)
        if useSignals { slotW!.setF64(cw); slotSy!.setF64(subY) }
        else { setF(content, FerroProps.width, cw); setF(listShift, FerroProps.y, subY) }
        if firstRow != lastFirstRow { lastFirstRow = firstRow; rebind(sw, firstRow) }

        for th in tickers {
            let cents = cpTickerCents(th.q, frame)
            setS(th.price, FerroProps.text, fmtCents(cents))
            setS(th.change, FerroProps.text, fmtChange(th.q.baseCents, cents))
            let isUp = cents >= th.q.baseCents
            if isUp != th.wasUp { th.wasUp = isUp; setH(th.change, FerroProps.foreground, isUp ? sw.up : sw.down) }
            th.bar.frame = frame; setI(th.barObj, cls.barFrameProp, Int64(frame))
        }
        for cr in cardRows {
            for cv in cr {
                let pm = cpProgressPermille(cv.cardIdx, frame)
                setS(cv.percent, FerroProps.text, "\(pm / 10)%")
                cv.prog.frame = frame; setI(cv.progObj, cls.barFrameProp, Int64(frame))
                cv.spark.frame = frame; setI(cv.sparkObj, cls.sparkFrameProp, Int64(frame))
                if cv.badgeVisible { setF(cv.badgeTilt, FerroProps.angle, cpBadgeDegrees(cv.cardIdx, frame)) }
            }
        }
        for lh in layers {
            let deg = cpLayerDegrees(lh.layer, frame); let lx = cpLayerX(lh.layer, frame); let ly = cpLayerY(lh.layer, frame)
            if useSignals {
                lh.slotTilt!.setF64(deg); lh.slotX!.setF64(lx); lh.slotY!.setF64(ly); lh.slotNested!.setF64(-deg * 0.6)
            } else {
                setF(lh.tilt, FerroProps.angle, deg); setF(lh.shift, FerroProps.x, lx); setF(lh.shift, FerroProps.y, ly)
                setF(lh.nestedTilt, FerroProps.angle, -deg * 0.6)
            }
        }
        if let tbl = sigTbl { _ = try! tbl.apply() }
    }
}

// ==================== SCREEN 3: PATCHWORK + CHAT ====================
final class PatchCardH {
    var id = -1; var attached = false
    let root, header, title, shift: UInt64; let tiles: [TileH]
    init(_ root: UInt64, _ header: UInt64, _ title: UInt64, _ shift: UInt64, _ tiles: [TileH]) {
        self.root = root; self.header = header; self.title = title; self.shift = shift; self.tiles = tiles
    }
}
final class ChatSlotH {
    var root: UInt64 = 0; var textObj: UInt64 = 0; var gifObj: UInt64 = 0
    var kind = 0; var lastTurn = -1; var lastChars = 999999; var tableShown = 0
    var tableRows: [UInt64] = []
}

func makePatchBox(_ pw: Double, _ ph: Double) -> UInt64 {
    let cv = create(FerroTypes.Canvas); setF(cv, FerroProps.width, pw); setF(cv, FerroProps.height, ph); setB(cv, FerroProps.clipToBounds, true)
    return cv
}

func makeScrollRowBatched(_ enc: FerroFrameEncoder, _ pt: PatchTiles, _ row: Int) -> UInt64 {
    enc.reset()
    let pad = pt.height * 0.06; let dot = pt.height * 0.22
    let padS = fmtG(pad); let corS = fmtG(WALL_CORNER); let marS = "\(fmtG(PW_GAP)),0,0,\(fmtG(PW_GAP))"; let drS = fmtG(dot * 0.5)
    enc.open(typeId: FerroTypes.StackPanel, key: 0)
       .i64(property: FerroProps.orientation, ORIENT_HORIZONTAL)
       .f64(property: FerroProps.spacing, PW_GAP)
       .str(property: FerroProps.margin, marS)
    for c in 0..<pt.columns {
        let idx = row * pt.columns + c
        enc.open(typeId: FerroTypes.Border, key: 0)
           .f64(property: FerroProps.width, pt.width).f64(property: FerroProps.height, pt.height)
           .str(property: FerroProps.cornerRadius, corS).str(property: FerroProps.padding, padS)
           .bool(property: FerroProps.clipToBounds, true).str(property: FerroProps.background, PALETTE_HEX[idx % 8])
           .open(typeId: FerroTypes.StackPanel, key: 0)
             .open(typeId: FerroTypes.TextBlock, key: 0)
               .f64(property: FerroProps.fontSize, pt.height * 0.30).str(property: FerroProps.foreground, "#FFFFFFFF")
               .str(property: FerroProps.fontWeight, "Bold").str(property: FerroProps.text, wallLabel(idx))
             .close()
             .open(typeId: FerroTypes.StackPanel, key: 0)
               .i64(property: FerroProps.orientation, ORIENT_HORIZONTAL).f64(property: FerroProps.spacing, dot * 0.5)
               .open(typeId: FerroTypes.Border, key: 0)
                 .f64(property: FerroProps.width, dot).f64(property: FerroProps.height, dot)
                 .str(property: FerroProps.cornerRadius, drS).i64(property: FerroProps.verticalAlignment, VALIGN_CENTER)
                 .str(property: FerroProps.background, CHIP_BG_HEX[(idx / 8) % 8])
               .close()
               .open(typeId: FerroTypes.TextBlock, key: 0)
                 .f64(property: FerroProps.fontSize, pt.height * 0.26).str(property: FerroProps.foreground, "#FFFFFFFF")
                 .str(property: FerroProps.text, wallValue(idx))
               .close()
             .close()
           .close()
         .close()
    }
    enc.close()
    let host = create(FerroTypes.Border)
    try! enc.commit(root: FerroObject(handle: host))
    return host
}

func bindChatSlot(_ slot: ChatSlotH, _ blockIdx: Int, _ shown: Int) {
    if slot.kind == CHAT_KIND_HEADING || slot.kind == CHAT_KIND_PARAGRAPH || slot.kind == CHAT_KIND_CODE {
        let full = CHAT_TEXTS[blockIdx % CHAT_TURN_LEN]
        let fbytes = Array(full.utf8)
        let now = shown >= fbytes.count ? fbytes.count : min(shown * CHAT_TOKEN_CHARS, fbytes.count)
        let turn = blockIdx / CHAT_TURN_LEN
        if slot.lastTurn == turn && slot.lastChars == now { return }
        slot.lastTurn = turn; slot.lastChars = now
        let prefix = slot.kind == CHAT_KIND_CODE ? "// #\(padDigits(turn % 100000, 5))\n" : "#\(padDigits(turn % 100000, 5)) "
        var out = Array(prefix.utf8)
        out.append(contentsOf: fbytes[0..<now])
        setBytes(slot.textObj, FerroProps.text, out)
    } else if slot.kind == CHAT_KIND_TABLE {
        let count = max(0, min(6, shown))
        while slot.tableShown > count { slot.tableShown -= 1; remCh(slot.root, slot.tableRows[slot.tableShown]) }
        while slot.tableShown < count { addCh(slot.root, slot.tableRows[slot.tableShown]); slot.tableShown += 1 }
    }
}

final class PatchworkScreen {
    let root, clock: UInt64; let pt: PatchTiles; let pw, ph: Double
    let chartsInst: ChartsInst
    var recolorTiles: [UInt64] = []; let recolorTurn: InTurn
    let cardsSpec: CardsSpec; let cardsPatch: UInt64; var cardPool: [PatchCardH] = []; var cardPlaced: [Int] = []
    let cardPlaces: Int; var cardMoves = -1
    let reorderWrap: UInt64; let reorderCount: Int; var reorderSwapped = -1
    var deepNumbers: [UInt64] = []; let deepTurn: InTurn
    let scrollStack: UInt64; var scrollRowsArr: [UInt64] = []; let scrollEnc = FerroFrameEncoder(capacity: 16384)
    let scrollTotal, scrollVisible: Int; var scrollLastFirst = 0
    let paraText: UInt64; var paraBuf: [UInt8]; let paraWords: Int; var paraCh: Int
    var pileTiles: [UInt64] = []; let pileCount: Int; var pileOpaque = 0
    let chatStatusTb, chatSpinnerTilt, chatListStack, chatScroller: UInt64
    var chatSlots: [ChatSlotH] = []; let chatGifBmps: [UInt64]
    var chatTokenCount = 0; var chatLastBlock = -1
    let useSignals: Bool; var sigTbl: FerroSignalTable?; var slotClock: Int64 = -1; var slotSpin: FerroSignal?

    init(_ sw: Swatches, _ cls: CustomClasses, _ tier: Int, _ useSignals: Bool) {
        self.useSignals = useSignals
        if useSignals { sigTbl = try! FerroSignalTable(capacity: 64) }
        let (tw, th) = wallTier(tier)
        let areaH = WIN_HEIGHT - 56.0 - WALL_CLOCK_HEIGHT
        pw = floor((WIN_WIDTH - CHAT_WIDTH) / Double(PW_PATCH_COLUMNS))
        ph = floor(areaH / Double(PW_PATCH_ROWS))
        pt = pwTiles(tw, th, pw, ph)
        let pad = pt.height * 0.06; let ptCount = pt.columns * pt.rows

        clock = makeText(WALL_CLOCK_TEXT, sw.white, false); setThick(clock, FerroProps.margin, 8, 0, 8, 0)
        setI(clock, FerroProps.verticalAlignment, VALIGN_CENTER); setI(clock, FerroProps.gridRow, 1)
        let patches = create(FerroTypes.Canvas)

        // 0. Still
        let p0 = makePatchBox(pw, ph)
        for i in 0..<ptCount {
            let t = makeTile(sw, pt.width, pt.height, pt.height, pad, sw.palette[i % 8], i, false)
            setF(t.border, FerroProps.canvasLeft, PW_GAP + Double(i % pt.columns) * (pt.width + PW_GAP))
            setF(t.border, FerroProps.canvasTop, PW_GAP + Double(i / pt.columns) * (pt.height + PW_GAP))
            addCh(p0, t.border); rel(t.border)
        }
        setF(p0, FerroProps.canvasLeft, 0); setF(p0, FerroProps.canvasTop, 0); addCh(patches, p0); rel(p0)

        // 1. Charts
        let p1 = makePatchBox(pw, ph)
        let chc = max(1, pt.columns / 2), chr = max(1, pt.rows / 2)
        let chw = 2.0 * pt.width + PW_GAP, chh = 2.0 * pt.height + PW_GAP
        let step = chw / Double(PW_CHART_POINTS - 1)
        chartsInst = ChartsInst()
        for i in 0..<(chc * chr) {
            let ox = PW_GAP + Double(i % chc) * (chw + PW_GAP), oy = PW_GAP + Double(i / chc) * (chh + PW_GAP)
            let pb = try! FerroAbi.Drawing.pathBegin(Int32(FerroConstants.FERRO_FILL_NONZERO))
            for ptIdx in 0..<PW_CHART_POINTS {
                let px = ox + Double(ptIdx) * step, py = oy + chh * (1.0 - chartValue(i, ptIdx))
                if ptIdx == 0 { _ = try! FerroAbi.Drawing.pathFigure(pb, px, py, false) }
                else { _ = try! FerroAbi.Drawing.pathLineTo(pb, px, py) }
            }
            _ = try! FerroAbi.Drawing.pathEndFigure(pb, false)
            chartsInst.geoms.append(try! FerroAbi.Drawing.pathFinish(pb))
            chartsInst.pens.append(sw.drawChartPens[i % 8])
        }
        let chObj = create(cls.chartsCls); setF(chObj, FerroProps.width, pw); setF(chObj, FerroProps.height, ph)
        chk(try! FerroAbi.Controls.objectSetData(chObj, Unmanaged.passUnretained(chartsInst).toOpaque(), nil))
        addCh(p1, chObj); rel(chObj); setF(p1, FerroProps.canvasLeft, pw); setF(p1, FerroProps.canvasTop, 0); addCh(patches, p1); rel(p1)

        // 2. Recolor
        let p2 = makePatchBox(pw, ph)
        recolorTurn = InTurn(columns: pt.columns, rows: pt.rows)
        for i in 0..<ptCount {
            let c = (i + inTurnStep(recolorTurn, i, 0)) % 8
            let t = makeTile(sw, pt.width, pt.height, pt.height, pad, sw.palette[c], i, false)
            setF(t.border, FerroProps.canvasLeft, PW_GAP + Double(i % pt.columns) * (pt.width + PW_GAP))
            setF(t.border, FerroProps.canvasTop, PW_GAP + Double(i / pt.columns) * (pt.height + PW_GAP))
            addCh(p2, t.border); recolorTiles.append(t.border)
        }
        setF(p2, FerroProps.canvasLeft, pw * 2.0); setF(p2, FerroProps.canvasTop, 0); addCh(patches, p2); rel(p2)

        // 3. Cards
        cardsPatch = makePatchBox(pw, ph)
        cardsSpec = makeCardsSpec(pt.columns, pt.rows, pt.height, ph)
        cardPlaces = cardsSpec.slots + 1
        cardPlaced = [Int](repeating: -1, count: cardPlaces)
        for _ in 0..<cardPlaces {
            let title = makeText(pt.height * 0.30, sw.white, true)
            let header = create(FerroTypes.Border)
            setF(header, FerroProps.width, reorderWidth(cardsSpec.columns, pt.width)); setF(header, FerroProps.height, pt.height)
            setCorner(header, WALL_CORNER); setThick(header, FerroProps.padding, pad, pad, pad, pad)
            setB(header, FerroProps.clipToBounds, true); addCh(header, title)
            let croot = create(FerroTypes.StackPanel); setF(croot, FerroProps.spacing, PW_GAP)
            setThick(croot, FerroProps.margin, PW_GAP, 0, PW_GAP, 0)
            let shift = create(FerroTypes.TranslateTransform); setH(croot, FerroProps.renderTransform, shift); addCh(croot, header)
            var tiles = [TileH]()
            for _ in 0..<cardsSpec.rows {
                let line = create(FerroTypes.StackPanel); setI(line, FerroProps.orientation, ORIENT_HORIZONTAL); setF(line, FerroProps.spacing, PW_GAP)
                for _ in 0..<cardsSpec.columns {
                    let th = makeTile(sw, pt.width, pt.height, pt.height, pad, 0, -1, true); addCh(line, th.border); tiles.append(th)
                }
                addCh(croot, line); rel(line)
            }
            cardPool.append(PatchCardH(croot, header, title, shift, tiles))
        }
        setF(cardsPatch, FerroProps.canvasLeft, 0); setF(cardsPatch, FerroProps.canvasTop, ph); addCh(patches, cardsPatch)

        // 4. Reorder
        let p4 = makePatchBox(pw, ph)
        reorderCount = calcReorderCount(ptCount)
        reorderWrap = create(FerroTypes.WrapPanel); setF(reorderWrap, FerroProps.itemSpacing, PW_GAP); setF(reorderWrap, FerroProps.lineSpacing, PW_GAP)
        for i in 0..<reorderCount {
            let t = makeTile(sw, reorderWidth(reorderUnits(i), pt.width), pt.height, pt.height, pad, sw.palette[i % 8], i, false)
            addCh(reorderWrap, t.border); rel(t.border)
        }
        let rf = create(FerroTypes.Border); setF(rf, FerroProps.width, pw); setF(rf, FerroProps.height, ph)
        setThick(rf, FerroProps.padding, PW_GAP, PW_GAP, PW_GAP, PW_GAP); addCh(rf, reorderWrap); addCh(p4, rf); rel(rf)
        setF(p4, FerroProps.canvasLeft, pw); setF(p4, FerroProps.canvasTop, ph); addCh(patches, p4); rel(p4)

        // 5. Deep
        let p5 = makePatchBox(pw, ph)
        deepTurn = InTurn(columns: chc, rows: chr)
        for i in 0..<(chc * chr) {
            let num = makeText(pt.height * 0.30, sw.white, true)
            setS(num, FerroProps.text, padDigits((i * 7 + inTurnStep(deepTurn, i, 0)) % 1000, 3))
            var inner = num
            for lv in stride(from: PW_DEPTH - 1, through: 0, by: -1) {
                let nest = create(FerroTypes.Border); setH(nest, FerroProps.background, sw.palette[(i + lv) % 8])
                setThick(nest, FerroProps.padding, pad, pad, pad, pad); addCh(nest, inner)
                if inner != num { rel(inner) }
                inner = nest
            }
            setF(inner, FerroProps.width, chw); setF(inner, FerroProps.height, chh)
            setF(inner, FerroProps.canvasLeft, PW_GAP + Double(i % chc) * (chw + PW_GAP))
            setF(inner, FerroProps.canvasTop, PW_GAP + Double(i / chc) * (chh + PW_GAP))
            addCh(p5, inner); rel(inner); deepNumbers.append(num)
        }
        setF(p5, FerroProps.canvasLeft, pw * 2.0); setF(p5, FerroProps.canvasTop, ph); addCh(patches, p5); rel(p5)

        // 6. Scroll
        let p6 = makePatchBox(pw, ph)
        scrollTotal = scrollRows(pt.columns); scrollVisible = pt.rows
        scrollStack = create(FerroTypes.StackPanel); setThick(scrollStack, FerroProps.margin, 0, PW_GAP, 0, 0)
        for r in 0..<scrollVisible { let h = makeScrollRowBatched(scrollEnc, pt, r); addCh(scrollStack, h); scrollRowsArr.append(h) }
        addCh(p6, scrollStack); setF(p6, FerroProps.canvasLeft, 0); setF(p6, FerroProps.canvasTop, ph * 2.0); addCh(patches, p6); rel(p6)

        // 7. Paragraph
        let p7 = makePatchBox(pw, ph)
        paraWords = ptCount * 3; paraCh = paraChanged(0, paraWords)
        paraBuf = [UInt8](repeating: 32, count: paraWords > 0 ? paraWords * 6 - 1 : 0)
        for w in 0..<paraWords { paraPatch(&paraBuf, w, w == paraCh ? 0 : w) }
        paraText = makeText(pt.height * 0.30, sw.white, false)
        setF(paraText, FerroProps.lineHeight, pt.height * 0.30 * 1.4); setF(paraText, FerroProps.width, pw - 2.0 * PW_GAP)
        setI(paraText, FerroProps.textWrapping, WRAP_WRAP); setF(paraText, FerroProps.canvasLeft, PW_GAP); setF(paraText, FerroProps.canvasTop, PW_GAP)
        setBytes(paraText, FerroProps.text, paraBuf); addCh(p7, paraText)
        setF(p7, FerroProps.canvasLeft, pw); setF(p7, FerroProps.canvasTop, ph * 2.0); addCh(patches, p7); rel(p7)

        // 8. Pile
        let p8 = makePatchBox(pw, ph)
        let pic = max(1, pt.columns - 1), pir = max(1, pt.rows - 1); pileCount = pic * pir
        for i in 0..<pileCount {
            let t = makeTile(sw, chw, chh, pt.height, 0.0, sw.pileTrans[i % 8], i, false)
            setF(t.border, FerroProps.canvasLeft, PW_GAP + Double(i % pic) * (pt.width + PW_GAP))
            setF(t.border, FerroProps.canvasTop, PW_GAP + Double(i / pic) * (pt.height + PW_GAP))
            addCh(p8, t.border); pileTiles.append(t.border)
        }
        setH(pileTiles[0], FerroProps.background, sw.pileOpaque)
        setF(p8, FerroProps.canvasLeft, pw * 2.0); setF(p8, FerroProps.canvasTop, ph * 2.0); addCh(patches, p8); rel(p8)

        // 9. Chat pane
        chatGifBmps = (0..<8).map { f in
            (try! Bitmap.fromPixels(width: 32, height: 32, pixels: makeGifPixels(f), stride: 128, format: Bitmap.rgba8888, alpha: Bitmap.opaque)).handle
        }
        chatListStack = create(FerroTypes.StackPanel); setThick(chatListStack, FerroProps.margin, 8, 8, 8, 0)
        for i in 0..<CHAT_TURN_LEN {
            let cs = ChatSlotH(); cs.kind = chatBlockKind(i)
            if cs.kind == CHAT_KIND_USER {
                let tb = makeText(CHAT_TEXT, sw.white, false); setS(tb, FerroProps.text, CHAT_TEXTS[i])
                setF(tb, FerroProps.lineHeight, CHAT_TEXT * 1.4); setI(tb, FerroProps.textWrapping, WRAP_WRAP)
                let b = create(FerroTypes.Border); setH(b, FerroProps.background, sw.chatUser); setCorner(b, 10.0)
                setThick(b, FerroProps.padding, 10, 6, 10, 6); setI(b, FerroProps.horizontalAlignment, HALIGN_RIGHT)
                setThick(b, FerroProps.margin, 0, 0, 0, 8); addCh(b, tb); cs.root = b; cs.textObj = tb
            } else if cs.kind == CHAT_KIND_HEADING || cs.kind == CHAT_KIND_PARAGRAPH {
                let sz = cs.kind == CHAT_KIND_HEADING ? CHAT_HEADING_TEXT : CHAT_TEXT
                let tb = makeText(sz, sw.white, cs.kind == CHAT_KIND_HEADING)
                setF(tb, FerroProps.lineHeight, sz * 1.4); setI(tb, FerroProps.textWrapping, WRAP_WRAP)
                setThick(tb, FerroProps.margin, 0, 0, 0, 8); cs.root = tb; cs.textObj = tb
            } else if cs.kind == CHAT_KIND_CODE {
                let tb = makeText(CHAT_CODE_TEXT, sw.white, false)
                setF(tb, FerroProps.lineHeight, CHAT_CODE_TEXT * 1.4); setI(tb, FerroProps.textWrapping, WRAP_WRAP)
                let b = create(FerroTypes.Border); setH(b, FerroProps.background, sw.chatPanel); setCorner(b, 6.0)
                setThick(b, FerroProps.padding, 8, 8, 8, 8); setThick(b, FerroProps.margin, 0, 0, 0, 8)
                addCh(b, tb); cs.root = b; cs.textObj = tb
            } else if cs.kind == CHAT_KIND_GIF {
                let img = create(FerroTypes.Image); setF(img, FerroProps.width, CHAT_GIF_SIZE); setF(img, FerroProps.height, CHAT_GIF_SIZE)
                setH(img, FerroProps.source, chatGifBmps[0]); setThick(img, FerroProps.margin, 0, 0, 0, 8); cs.root = img; cs.gifObj = img
            } else if cs.kind == CHAT_KIND_BUTTONS {
                let row = create(FerroTypes.StackPanel); setI(row, FerroProps.orientation, ORIENT_HORIZONTAL); setF(row, FerroProps.spacing, 6.0)
                setThick(row, FerroProps.margin, 0, 0, 0, 8)
                for lbl in ["Apply", "Show diff", "Dismiss"] { let btn = create(FerroTypes.Button); setS(btn, FerroProps.content, lbl); addCh(row, btn); rel(btn) }
                cs.root = row
            } else {
                let st = create(FerroTypes.StackPanel); setThick(st, FerroProps.margin, 0, 0, 0, 8)
                for r in 0..<6 {
                    let line = create(FerroTypes.Grid); setS(line, pColDefs, "*,*,*,*")
                    for c in 0..<4 {
                        let cell = makeText(CHAT_CODE_TEXT, sw.white, r == 0); setS(cell, FerroProps.text, TABLE_CELLS[r][c])
                        setF(cell, FerroProps.lineHeight, CHAT_CODE_TEXT * 1.4); setI(cell, FerroProps.gridColumn, Int64(c))
                        addCh(line, cell); rel(cell)
                    }
                    let b = create(FerroTypes.Border)
                    if r == 0 || (r % 2) == 1 { setH(b, FerroProps.background, sw.chatPanel) }
                    setThick(b, FerroProps.padding, 6, 3, 6, 3); addCh(b, line); rel(line); cs.tableRows.append(b)
                }
                cs.root = st
            }
            chatSlots.append(cs)
        }
        chatScroller = create(FerroTypes.ScrollViewer)
        setI(chatScroller, FerroProps.verticalScrollBarVisibility, SCROLL_HIDDEN)
        setI(chatScroller, FerroProps.horizontalScrollBarVisibility, SCROLL_DISABLED)
        addCh(chatScroller, chatListStack)
        chatSpinnerTilt = create(FerroTypes.RotateTransform)
        let sp = create(FerroTypes.Border); setF(sp, FerroProps.width, CHAT_SPINNER_SIZE); setF(sp, FerroProps.height, CHAT_SPINNER_SIZE)
        setCorner(sp, CHAT_SPINNER_SIZE * 0.5); setH(sp, FerroProps.borderBrush, sw.palette[5])
        setThick(sp, FerroProps.borderThickness, 2.5, 2.5, 2.5, 2.5); setH(sp, FerroProps.renderTransform, chatSpinnerTilt)
        chatStatusTb = makeText(CHAT_TEXT, sw.white, false); setF(chatStatusTb, FerroProps.lineHeight, CHAT_TEXT * 1.4)
        let sline = create(FerroTypes.StackPanel); setI(sline, FerroProps.orientation, ORIENT_HORIZONTAL); setF(sline, FerroProps.spacing, 6.0)
        setThick(sline, FerroProps.margin, 8, 0, 8, 0); setI(sline, FerroProps.verticalAlignment, VALIGN_CENTER)
        addCh(sline, sp); addCh(sline, chatStatusTb); rel(sp)
        let sbar = create(FerroTypes.Border); setH(sbar, FerroProps.background, sw.chatPanel); setI(sbar, FerroProps.gridRow, 1)
        addCh(sbar, sline); rel(sline)
        let croot = create(FerroTypes.Grid); setF(croot, FerroProps.width, CHAT_WIDTH); setH(croot, FerroProps.background, sw.chatBg)
        setS(croot, pRowDefs, "*,28"); setI(croot, FerroProps.gridColumn, 1); addCh(croot, chatScroller); addCh(croot, sbar); rel(sbar)
        let body = create(FerroTypes.Grid); setS(body, pColDefs, "*,320"); setI(body, FerroProps.gridRow, 2)
        addCh(body, patches); addCh(body, croot); rel(patches); rel(croot)
        root = create(FerroTypes.Grid); setH(root, FerroProps.background, sw.wallBg); setS(root, pRowDefs, "56,24,*")
        let top = makeTopBar(sw, "Patchwork"); addCh(root, top); addCh(root, clock); addCh(root, body); rel(top); rel(body)

        if let tbl = sigTbl {
            slotClock = try! FerroAbi.Signals.signalNew(Int32(FerroConstants.FERRO_SIGNAL_TEXT))
            slotSpin = try! tbl.createF64(0.0)
            _ = try! FerroAbi.Signals.signalBind(slotClock, clock, FerroProps.text)
            _ = try! slotSpin!.bind(FerroObject(handle: chatSpinnerTilt), property: FerroProps.angle)
        }
        onFrame(sw, 0)
    }

    func onFrame(_ sw: Swatches, _ frame: Int) {
        let clk = "frame \(padDigits(frame, 6))"
        let spin = Double(frame) * CHAT_SPIN_DEGREES
        if useSignals {
            clk.withCString { chk(try! FerroAbi.Signals.signalSetStr(slotClock, $0, Int64(clk.utf8.count))) }
            slotSpin!.setF64(spin)
        } else {
            setS(clock, FerroProps.text, clk); setF(chatSpinnerTilt, FerroProps.angle, spin)
        }

        let rf = inTurnChangedRow(recolorTurn, frame) * pt.columns
        for idx in rf..<(rf + pt.columns) {
            setH(recolorTiles[idx], FerroProps.background, sw.palette[(idx + inTurnStep(recolorTurn, idx, frame)) % 8])
        }

        let moves = frame / PW_CARD_FRAMES
        if moves != cardMoves {
            cardMoves = moves
            let begun = moves * PW_CARD_FRAMES
            let wanted = (0..<cardPlaces).map { p in cardsPlace(cardsSpec, p, begun)?.0 ?? -1 }
            for pc in cardPool where pc.attached {
                if !wanted.contains(pc.id) { remCh(cardsPatch, pc.root); pc.attached = false; pc.id = -1 }
            }
            let totalT = cardsSpec.columns * cardsSpec.rows
            for p in 0..<cardPlaces {
                let wid = wanted[p]
                if wid < 0 { cardPlaced[p] = -1; continue }
                var found = cardPool.firstIndex { $0.attached && $0.id == wid } ?? -1
                if found < 0 {
                    if let freeIdx = cardPool.firstIndex(where: { !$0.attached }) {
                        found = freeIdx
                        let pc = cardPool[found]; pc.id = wid
                        setH(pc.header, FerroProps.background, sw.gradientEnd[wid % 8])
                        setS(pc.title, FerroProps.text, "Group \(padDigits(wid % 100000, 5))")
                        for i in 0..<pc.tiles.count {
                            let tidx = Int((Int64(wid) * Int64(totalT) + Int64(i)) % 100000)
                            bindTile(sw, pc.tiles[i], tidx, sw.palette[tidx % 8])
                        }
                        addCh(cardsPatch, pc.root); pc.attached = true
                    }
                }
                if found >= 0 { setI(cardPool[found].root, FerroProps.zIndex, Int64(p)) }
                cardPlaced[p] = found
            }
        }
        for p in 0..<cardPlaces {
            let pi = cardPlaced[p]
            if pi >= 0 {
                let top = cardsPlace(cardsSpec, p, frame)?.1 ?? -cardsSpec.height
                setF(cardPool[pi].shift, FerroProps.y, top)
            }
        }

        if reorderCount >= 2 {
            let swap = reorderSwap(frame, reorderCount)
            let prev = reorderSwapped
            if swap != prev {
                if prev >= 0 { chk(try! FerroAbi.Controls.panelMoveChild(reorderWrap, Int64(prev), Int64(prev + 1))) }
                chk(try! FerroAbi.Controls.panelMoveChild(reorderWrap, Int64(swap), Int64(swap + 1)))
                reorderSwapped = swap
            }
        }

        let df = inTurnChangedRow(deepTurn, frame) * deepTurn.columns
        for idx in df..<(df + deepTurn.columns) {
            setS(deepNumbers[idx], FerroProps.text, padDigits((idx * 7 + inTurnStep(deepTurn, idx, frame)) % 1000, 3))
        }

        let first = scrollFirst(frame, scrollTotal, scrollVisible)
        if first != scrollLastFirst {
            if first == scrollLastFirst + 1 && scrollVisible > 0 {
                let old = scrollRowsArr[0]
                try? FerroFrameEncoder.clear(root: FerroObject(handle: old)); remCh(scrollStack, old); rel(old)
                scrollRowsArr.remove(at: 0)
                let nr = makeScrollRowBatched(scrollEnc, pt, first + scrollVisible - 1)
                addCh(scrollStack, nr); scrollRowsArr.append(nr)
            } else {
                for old in scrollRowsArr { try? FerroFrameEncoder.clear(root: FerroObject(handle: old)); remCh(scrollStack, old); rel(old) }
                scrollRowsArr.removeAll(keepingCapacity: true)
                for r in 0..<scrollVisible { let nr = makeScrollRowBatched(scrollEnc, pt, first + r); addCh(scrollStack, nr); scrollRowsArr.append(nr) }
            }
            scrollLastFirst = first
        }

        paraPatch(&paraBuf, paraCh, paraCh)
        paraCh = paraChanged(frame, paraWords)
        paraPatch(&paraBuf, paraCh, frame % 100000)
        setBytes(paraText, FerroProps.text, paraBuf)

        setH(pileTiles[pileOpaque], FerroProps.background, sw.pileTrans[pileOpaque % 8])
        pileOpaque = Int((Int64(frame) * PW_JUMP) % Int64(pileCount))
        setH(pileTiles[pileOpaque], FerroProps.background, sw.pileOpaque)

        setH(chatSlots[11].gifObj, FerroProps.source, chatGifBmps[(frame / CHAT_GIF_HOLD) % 8])
        chatTokenCount += CHAT_TOKENS_PER_FRAME
        let arr = chatTokenAfter(chatTokenCount)
        setS(chatStatusTb, FerroProps.text, "\(chatDoing(arr.block % CHAT_TURN_LEN))... (\(padDigits(arr.count % 1000000, 6)) tokens)")
        let before = chatLastBlock; chatLastBlock = arr.block
        if before >= 0 && before != arr.block { bindChatSlot(chatSlots[before % CHAT_TURN_LEN], before, 999999) }
        if arr.block < CHAT_TURN_LEN && arr.block > before {
            for b in (before + 1)...min(arr.block, CHAT_TURN_LEN - 1) { addCh(chatListStack, chatSlots[b].root) }
        }
        bindChatSlot(chatSlots[arr.block % CHAT_TURN_LEN], arr.block, arr.shown)
        setS(chatScroller, FerroProps.offset, "0,100000")
        if let tbl = sigTbl { _ = try! tbl.apply() }
    }
}

// ==================== STATS & MAIN ====================
struct OverTimeStats { let mean, p50, p95, p99, maxV, worstWin, drift, spikePct: Double; let spikes: Int }
func computeOverTime(_ samples: [Double]) -> OverTimeStats {
    let n = samples.count
    if n == 0 { return OverTimeStats(mean: 0, p50: 0, p95: 0, p99: 0, maxV: 0, worstWin: 0, drift: 1, spikePct: 0, spikes: 0) }
    let sorted = samples.sorted()
    let mean = samples.reduce(0, +) / Double(n)
    let p50 = sorted[n / 2]
    let p95 = sorted[min(Int(ceil(Double(n - 1) * 0.95)), n - 1)]
    let p99 = sorted[min(Int(ceil(Double(n - 1) * 0.99)), n - 1)]
    let maxV = sorted[n - 1]
    let win = min(ROLLING_WINDOW, n)
    var wsum = samples[0..<win].reduce(0, +)
    var worst = wsum / Double(win)
    if win < n {
        for i in win..<n { wsum += samples[i] - samples[i - win]; worst = max(worst, wsum / Double(win)) }
    }
    let q = max(1, n / 4)
    let early = samples[0..<q].reduce(0, +) / Double(q)
    let late = samples[(n - q)..<n].reduce(0, +) / Double(q)
    let drift = early > 1e-6 ? late / early : 1.0
    let thresh = max(p50 * 2.0, p50 + 4.0)
    let spikes = samples.reduce(0) { $0 + ($1 > thresh ? 1 : 0) }
    return OverTimeStats(mean: mean, p50: p50, p95: p95, p99: p99, maxV: maxV, worstWin: worst, drift: drift, spikePct: Double(spikes) * 100.0 / Double(n), spikes: spikes)
}
func fmtD(_ v: Double, _ dec: Int) -> String {
    var mult = 1.0
    for _ in 0..<dec { mult *= 10.0 }
    let scaled = Int64((v * mult).rounded())
    let m = Int64(mult)
    let neg = scaled < 0 ? "-" : ""
    let a = abs(scaled)
    return "\(neg)\(a / m).\(padDigits(Int(a % m), dec))"
}
func envStr(_ k: String, _ def: String) -> String {
    guard let p = getenv(k) else { return def }
    let s = String(cString: p); return s.isEmpty ? def : s
}
func envInt(_ k: String, _ def: Int) -> Int { Int(envStr(k, "\(def)")) ?? def }
func envF64(_ k: String, _ def: Double) -> Double { Double(envStr(k, "\(def)")) ?? def }

let scenario = envStr("PERF_SCENARIO", "gauntlet")
let defTier = scenario == "wall" ? 20 : (scenario == "patchwork" ? 17 : 16)
let tier = envInt("PERF_TIER", defTier)
let mode = envStr("PERF_MODE", "direct")
let useSignals = mode == "signals"
let warmup = envInt("GATE_WARMUP", 60)
let frames = envInt("GATE_FRAMES", 240)
let scale = envF64("GATE_SCALE", 2.0)
let capturePath = envStr("PERF_CAPTURE_PATH", "")

chk(try! FerroAbi.Headless.headlessInit(Int32(FerroConstants.FERRO_THEME_LIGHT), 0))
pRowDefs = propId("RowDefinitions"); pColDefs = propId("ColumnDefinitions"); pTextTrimming = propId("TextTrimming")
let sw = Swatches()
let cls = registerClasses()
let window = create(FerroTypes.Window)
let tSetup0 = nowNs()
var mutS = [Double](repeating: 0, count: frames)
var engS = [Double](repeating: 0, count: frames)
var wallS = [Double](repeating: 0, count: frames)
var renderedBefore: Int64 = 0, renderedAfter: Int64 = 0
var setupMs = 0.0

if scenario == "wall" {
    let scr = WallScreen(sw, tier, useSignals)
    setH(window, FerroProps.content, scr.root); chk(try! FerroAbi.Core.show(window))
    chk(try! FerroAbi.Headless.headlessResize(window, WIN_WIDTH, WIN_HEIGHT, scale))
    _ = try! FerroAbi.Headless.headlessRender(window)
    setupMs = Double(nowNs() - tSetup0) / 1e6
    for k in 1...warmup { scr.onFrame(Int32(k)); _ = try! FerroAbi.Headless.headlessRender(window) }
    renderedBefore = try! FerroAbi.Headless.headlessRender(window)
    for i in 0..<frames {
        let t0 = nowNs(); scr.onFrame(Int32(warmup + 1 + i))
        let t1 = nowNs(); renderedAfter = try! FerroAbi.Headless.headlessRender(window)
        let t2 = nowNs()
        mutS[i] = Double(t1 - t0) / 1e6; engS[i] = Double(t2 - t1) / 1e6; wallS[i] = Double(t2 - t0) / 1e6
    }
} else if scenario == "patchwork" {
    let scr = PatchworkScreen(sw, cls, tier, useSignals)
    setH(window, FerroProps.content, scr.root); chk(try! FerroAbi.Core.show(window))
    chk(try! FerroAbi.Headless.headlessResize(window, WIN_WIDTH, WIN_HEIGHT, scale))
    _ = try! FerroAbi.Headless.headlessRender(window)
    setupMs = Double(nowNs() - tSetup0) / 1e6
    for k in 1...warmup { scr.onFrame(sw, k); _ = try! FerroAbi.Headless.headlessRender(window) }
    renderedBefore = try! FerroAbi.Headless.headlessRender(window)
    for i in 0..<frames {
        let t0 = nowNs(); scr.onFrame(sw, warmup + 1 + i)
        let t1 = nowNs(); renderedAfter = try! FerroAbi.Headless.headlessRender(window)
        let t2 = nowNs()
        mutS[i] = Double(t1 - t0) / 1e6; engS[i] = Double(t2 - t1) / 1e6; wallS[i] = Double(t2 - t0) / 1e6
    }
} else {
    let scr = GauntletScreen(sw, cls, tier, useSignals)
    setH(window, FerroProps.content, scr.root); chk(try! FerroAbi.Core.show(window))
    chk(try! FerroAbi.Headless.headlessResize(window, WIN_WIDTH, WIN_HEIGHT, scale))
    _ = try! FerroAbi.Headless.headlessRender(window)
    setupMs = Double(nowNs() - tSetup0) / 1e6
    for k in 1...warmup { scr.onFrame(sw, Int32(k)); _ = try! FerroAbi.Headless.headlessRender(window) }
    renderedBefore = try! FerroAbi.Headless.headlessRender(window)
    for i in 0..<frames {
        let t0 = nowNs(); scr.onFrame(sw, Int32(warmup + 1 + i))
        let t1 = nowNs(); renderedAfter = try! FerroAbi.Headless.headlessRender(window)
        let t2 = nowNs()
        mutS[i] = Double(t1 - t0) / 1e6; engS[i] = Double(t2 - t1) / 1e6; wallS[i] = Double(t2 - t0) / 1e6
    }
}

if !capturePath.isEmpty {
    capturePath.withCString { chk(try! FerroAbi.Headless.headlessPngWrite(window, $0, Int64(capturePath.utf8.count))) }
}

let ms = computeOverTime(mutS), es = computeOverTime(engS), ws = computeOverTime(wallS)
let fps = ws.mean > 1e-6 ? 1000.0 / ws.mean : 0.0
let liveHandles = try! FerroAbi.Lifetimes.handleCount()
print("SWIFT_GATE {\"bench\":\"\(scenario)/\(tier)\",\"mode\":\"\(mode)\",\"frames\":\(frames),\"warmup\":\(warmup),\"scale\":\(fmtD(scale, 1)),\"setup_ms\":\(fmtD(setupMs, 2)),\"mutate_ms_per_frame\":\(fmtD(ms.mean, 4)),\"engine_ms_per_frame\":\(fmtD(es.mean, 4)),\"wall_ms_per_frame\":\(fmtD(ws.mean, 4)),\"fps\":\(fmtD(fps, 1)),\"rendered\":\(renderedAfter - renderedBefore),\"live_handles\":\(liveHandles),\"wall_p50_ms\":\(fmtD(ws.p50, 4)),\"wall_p95_ms\":\(fmtD(ws.p95, 4)),\"wall_p99_ms\":\(fmtD(ws.p99, 4)),\"wall_max_ms\":\(fmtD(ws.maxV, 4)),\"mutate_p95_ms\":\(fmtD(ms.p95, 4)),\"engine_p95_ms\":\(fmtD(es.p95, 4)),\"worst_window_ms\":\(fmtD(ws.worstWin, 4)),\"drift_ratio\":\(fmtD(ws.drift, 4)),\"spike_count\":\(ws.spikes),\"spike_pct\":\(fmtD(ws.spikePct, 2))}")
rel(window)
