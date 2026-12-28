// Go Cranpose benchmark suite over FerroUI Go C ABI bindings (Issue #2555, Epic #2549).
// Full 1:1 parity with samples/CApi/cranpose_bench/main.c: Still Wall, Gauntlet
// (100% viewport fill, CharacterEllipsis, StackedLayers in content > area), and
// Patchwork + Chat (O(1) PanelMoveChild, batched FrameEncoder ScrollPatch,
// 6x4 TableBlock, 512-pt StreamGeometry Charts) in direct and shared-memory signal modes.
package main

import (
	"fmt"
	"math"
	"os"
	"sort"
	"strconv"
	"strings"
	"time"
	"unsafe"

	"ferroui.local/ferroui"
	abicontrols "ferroui.local/ferroui/abi/controls"
	abicore "ferroui.local/ferroui/abi/core"
	abidrawing "ferroui.local/ferroui/abi/drawing"
	abiheadless "ferroui.local/ferroui/abi/headless"
	abiimages "ferroui.local/ferroui/abi/images"
	abilifetimes "ferroui.local/ferroui/abi/lifetimes"
	abivalues "ferroui.local/ferroui/abi/values"
)

const (
	winWidth              = 1280.0
	winHeight             = 820.0
	rollingWindow         = 16
	postCount             = 5000
	barCount              = 24
	cardRowsPerCluster    = 5
	avatarCount           = 8
	avatarSize            = 64
	sparkPoints           = 48
	layerColumns          = 8
	wallGap               = 1.0
	wallClockHeight       = 24.0
	wallClockText         = 14.0
	wallCorner            = 2.0
	wallCursorWidth       = 2.0
	wallBackgroundArgb    = int64(0xFF0F1220)
	wallWidth             = 1280.0
	wallHeight            = 740.0
	pwGap                 = 1.0
	pwPatchColumns        = 3
	pwPatchRows           = 3
	pwJump                = int64(37)
	pwChartPoints         = 512
	pwChartStroke         = 1.0
	pwCardFrames          = 32
	pwDepth               = 12
	pwPileAlpha           = int64(0x99)
	pwPileOpaqueArgb      = int64(0xFF000000)
	chatWidth             = 320.0
	chatTokensPerFrame    = 4
	chatTokenChars        = 6
	chatGifHold           = 2
	chatSpinnerSize       = 16.0
	chatSpinDegrees       = 12.0
	chatGifSize           = 64.0
	chatText              = 12.0
	chatHeadingText       = 14.0
	chatCodeText          = 11.0
	chatBgArgb            = int64(0xFF14182B)
	chatUserArgb          = int64(0xFF2B3A67)
	chatPanelArgb         = int64(0xFF0B0E1A)
	chatTurnLen           = 15
	gauntletScrollPerFrm  = 3.0
	orientHorizontal      = int64(0)
	wrapWrap              = int64(1)
	hAlignLeft            = int64(1)
	hAlignCenter          = int64(2)
	hAlignRight           = int64(3)
	vAlignTop             = int64(1)
	vAlignCenter          = int64(2)
	scrollDisabled        = int64(0)
	scrollHidden          = int64(2)
	stretchUniformToFill  = int64(3)
	ferroBaseControl      = int32(1)
	ferroSignalI64        = int32(1)
	ferroPropAffectsRend  = int64(4)
	ferroFillNonZero      = int32(1)
	ferroPixelRGBA8888    = int32(2)
	ferroAlphaOpaque      = int32(2)
	chatKindUser          = 0
	chatKindHeading       = 1
	chatKindParagraph     = 2
	chatKindCode          = 3
	chatKindTable         = 4
	chatKindGif           = 5
	chatKindButtons       = 6
)

var (
	paletteArgb     = [8]int64{0xFFEF4444, 0xFFF97316, 0xFFEAB308, 0xFF22C55E, 0xFF14B8A6, 0xFF3B82F6, 0xFF8B5CF6, 0xFFEC4899}
	paletteHex      = [8]string{"#FFEF4444", "#FFF97316", "#FFEAB308", "#FF22C55E", "#FF14B8A6", "#FF3B82F6", "#FF8B5CF6", "#FFEC4899"}
	chipBgArgb      = [8]int64{0xFFFEE2E2, 0xFFFFEDD5, 0xFFFEF9C3, 0xFFDCFCE7, 0xFFCCFBF1, 0xFFDBEAFE, 0xFFEDE9FE, 0xFFFCE7F3}
	chipBgHex       = [8]string{"#FFFEE2E2", "#FFFFEDD5", "#FFFEF9C3", "#FFDCFCE7", "#FFCCFBF1", "#FFDBEAFE", "#FFEDE9FE", "#FFFCE7F3"}
	gradientEndArgb = [8]int64{0xFF7F1D1D, 0xFF7C2D12, 0xFF713F12, 0xFF14532D, 0xFF134E4A, 0xFF1E3A8A, 0xFF4C1D95, 0xFF831843}
	levelBgArgb     = [2]int64{0xFFF1F5F9, 0xFFE2E8F0}
	words           = []string{
		"lorem", "ipsum", "dolor", "sit", "amet", "consectetur", "adipiscing", "elit",
		"sed", "do", "eiusmod", "tempor", "incididunt", "ut", "labore", "et", "dolore",
		"magna", "aliqua", "enim", "ad", "minim", "veniam", "quis", "nostrud",
		"exercitation", "ullamco", "laboris", "nisi", "aliquip", "ex", "ea", "commodo",
		"consequat", "duis", "aute", "irure", "in", "reprehenderit", "voluptate",
		"velit", "esse", "cillum", "fugiat", "nulla", "pariatur",
	}
	firstNames = []string{"Ada", "Linus", "Grace", "Alan", "Barbara", "Dennis", "Ken", "Margaret", "Edsger", "Donald", "Frances", "John", "Radia", "Tim", "Guido", "Bjarne"}
	lastNames  = []string{"Lovelace", "Torvalds", "Hopper", "Turing", "Liskov", "Ritchie", "Thompson", "Hamilton", "Dijkstra", "Knuth", "Allen", "McCarthy", "Perlman", "Berners", "Rossum", "Stroustrup"}
	tags       = []string{"#rust", "#kotlin", "#compose", "#android", "#gpu", "#layout", "#text", "#perf", "#wgpu", "#skia", "#ui", "#mobile"}
	chatTexts  = [15]string{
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
		"",
		"",
		"Drawing is now the largest pass, and it did not move. The next step is to keep the drawing of the rows that did not change and to draw only the row with the counter. That needs a look at how the list records its rows, which I have not read yet. The picture above turns while the benchmark runs; it stops when the run ends. Tell me whether to apply the three changes, or to show the diff first.",
		"",
		"Waiting for your answer.",
	}
	tableCells = [6][4]string{
		{"Pass", "Before", "After", "Change"},
		{"Compose", "1.92 ms", "0.31 ms", "-84%"},
		{"Measure", "4.70 ms", "0.22 ms", "-95%"},
		{"Place", "1.18 ms", "0.09 ms", "-92%"},
		{"Draw", "2.46 ms", "2.41 ms", "-2%"},
		{"Frame", "10.26 ms", "3.03 ms", "-70%"},
	}
)

type rawHandle uint64

func (h rawHandle) Handle() uint64 { return uint64(h) }

type ferroValue struct {
	kind     int32
	reserved int32
	w0       uint64
	w1       uint64
	w2       uint64
	w3       uint64
}

type ferroGradientStop struct {
	offset float64
	argb   int64
}

type cpRng struct{ state uint32 }

func newRng(seed int32) cpRng {
	st := (uint32(seed) * 0x9E3779B9) ^ 0xA5A5A5A5
	if st == 0 {
		st = 1
	}
	return cpRng{state: st}
}
func (r *cpRng) next() uint32 {
	x := r.state
	x ^= x << 13
	x ^= x >> 17
	x ^= x << 5
	r.state = x
	return x
}
func (r *cpRng) below(bound int32) int32 { return int32(r.next() % uint32(bound)) }
func (r *cpRng) unit() float64           { return float64(r.next()>>8) / 16777216.0 }

type cpPost struct {
	color                            int
	title, body, subtitle            string
	tag0, tag1, tag2                 string
	tag0Color, tag1Color, tag2Color  int
	stat0, stat1, stat2              string
}

func compactCount(v int32) string {
	if v >= 1000 {
		return fmt.Sprintf("%d.%dk", v/1000, (v%1000)/100)
	}
	return strconv.Itoa(int(v))
}

func buildSentence(r *cpRng, minW, maxW int32, dot bool) string {
	count := minW + r.below(maxW-minW+1)
	var b strings.Builder
	b.Grow(int(count) * 8)
	for i := int32(0); i < count; i++ {
		if i > 0 {
			b.WriteByte(' ')
		}
		w := words[r.below(46)]
		if i == 0 && len(w) > 0 && w[0] >= 'a' && w[0] <= 'z' {
			b.WriteByte(w[0] - 32)
			b.WriteString(w[1:])
		} else {
			b.WriteString(w)
		}
	}
	if dot {
		b.WriteByte('.')
	}
	return b.String()
}

func makePosts() []cpPost {
	out := make([]cpPost, postCount)
	for i := int32(0); i < postCount; i++ {
		rng := newRng(i + 1)
		fn := firstNames[rng.below(16)]
		ln := lastNames[rng.below(16)]
		_ = rng.below(59)
		_ = rng.below(1000)
		color := int(rng.below(8))
		author := fn + " " + ln
		title := buildSentence(&rng, 4, 8, false)
		body := buildSentence(&rng, 22, 38, true)
		for b := 0; b < barCount; b++ {
			_ = rng.unit()
		}
		w0, w1, w2 := int(rng.below(12)), int(rng.below(12)), int(rng.below(12))
		out[i] = cpPost{
			color: color, title: title, body: body, subtitle: "by " + author + " . " + tags[w0],
			tag0: tags[w0], tag0Color: w0 % 8, tag1: tags[w1], tag1Color: w1 % 8, tag2: tags[w2], tag2Color: w2 % 8,
			stat0: compactCount(rng.below(20000)), stat1: compactCount(rng.below(20000)), stat2: compactCount(rng.below(20000)),
		}
		_ = rng.below(20000)
	}
	return out
}

type gauntletTier struct {
	columns   int
	scale     float64
	tickers   int
	depth     int
	layers    int
	layerRows int
}

var gauntletTiers = [16]gauntletTier{
	{1, 1.00, 8, 6, 1, 2}, {2, 0.85, 12, 8, 1, 2}, {2, 0.70, 16, 10, 2, 3}, {3, 0.60, 20, 12, 2, 3},
	{3, 0.50, 28, 14, 2, 4}, {4, 0.45, 36, 16, 3, 4}, {4, 0.40, 44, 20, 3, 5}, {5, 0.35, 56, 24, 3, 5},
	{6, 0.30, 72, 28, 4, 6}, {7, 0.27, 96, 32, 4, 6}, {8, 0.25, 120, 40, 4, 7}, {10, 0.20, 160, 48, 5, 7},
	{12, 0.18, 200, 56, 5, 8}, {14, 0.16, 240, 64, 5, 8}, {16, 0.14, 300, 72, 6, 9}, {20, 0.12, 400, 80, 6, 10},
}

func getGauntletTier(t int) gauntletTier {
	if t < 1 {
		t = 1
	}
	if t > 16 {
		t = 16
	}
	return gauntletTiers[t-1]
}

type cpTicker struct {
	symbol                               string
	baseCents, swingCents, step, phase   int32
}

func makeTickers(count int) []cpTicker {
	rng := newRng(31337)
	out := make([]cpTicker, count)
	var sym [4]byte
	for i := 0; i < count; i++ {
		n := 3 + int(rng.below(2))
		for k := 0; k < n; k++ {
			sym[k] = byte('A' + rng.below(26))
		}
		out[i] = cpTicker{
			symbol: string(sym[:n]), baseCents: 1000 + rng.below(99000),
			swingCents: 50 + rng.below(950), step: 1 + rng.below(9), phase: rng.below(2000),
		}
	}
	return out
}

func abs32(x int32) int32 {
	if x < 0 {
		return -x
	}
	return x
}
func triangle(v, period int32) int32 {
	pos := ((v % period) + period) % period
	return period/2 - abs32(pos-period/2)
}
func tickerCents(q *cpTicker, frame int32) int32 {
	wave := triangle(frame*q.step+q.phase, 2000)
	return q.baseCents + q.swingCents*(wave-500)/500
}
func tickerShare(baseC, swingC, step, phase, frame int32) float64 {
	wave := triangle(frame*step+phase, 2000)
	cents := baseC + swingC*(wave-500)/500
	raw := float64(cents-baseC+swingC) / (2.0 * float64(swingC))
	if raw < 0 {
		return 0
	}
	if raw > 1 {
		return 1
	}
	return raw
}
func progressPermille(card, frame int32) int32 { return (frame*3 + card*37) % 1000 }
func badgeDegrees(card, frame int32) float64   { return float64(triangle(frame*2+card*30, 40))*0.5 - 5.0 }
func layerX(layer, frame int32) float64        { return float64(48 + 28*layer + triangle(frame*2+layer*37, 160) - 40) }
func layerY(layer, frame int32) float64        { return float64(48 + 72*layer + triangle(frame+layer*53, 120) - 30) }
func layerDegrees(layer, frame int32) float64  { return float64(triangle(frame+layer*29, 48))*0.5 - 6.0 }
func layerCellColor(layer, cell int) int       { return (layer*3 + cell) % 8 }
func widthFraction(frame int32) float64        { return 0.92 + 0.08*float64(triangle(frame*3, 200))/100.0 }
func sparkValue(card, point, frame int32) float64 {
	phase := (float64(frame) + float64(card)*7.0) * 0.11
	return 0.5 + 0.38*math.Sin(float64(point)*0.32+phase) + 0.08*math.Sin(float64(point)*1.7+float64(card))
}

var (
	wallW = [20]float64{64, 54, 46, 40, 34, 30, 26, 22, 19, 16, 14, 12, 10, 8, 7, 6, 5, 5, 4, 3}
	wallH = [20]float64{40, 34, 29, 25, 21, 18, 16, 14, 12, 10, 9, 8, 7, 6, 5, 4, 4, 3, 3, 3}
)

func wallTier(t int) (float64, float64) {
	if t < 1 {
		t = 1
	}
	if t > 20 {
		t = 20
	}
	return wallW[t-1], wallH[t-1]
}
func wallFit(space, tile float64) int {
	n := int(math.Floor((space - wallGap) / (tile + wallGap)))
	if n < 1 {
		return 1
	}
	return n
}
func wallCursor(frame, tiles int) int {
	if tiles < 1 {
		tiles = 1
	}
	return int((int64(frame) * 37) % int64(tiles))
}
func writeWallLabel(idx int, dst []byte) {
	if idx < 0 {
		idx = 0
	}
	dst[0] = byte('0' + (idx/10000)%10)
	dst[1] = byte('0' + (idx/1000)%10)
	dst[2] = byte('0' + (idx/100)%10)
	dst[3] = byte('0' + (idx/10)%10)
	dst[4] = byte('0' + idx%10)
}
func writeWallValue(idx int, dst []byte) {
	v := int(((uint32(idx) * 2654435761) >> 22) % 1000)
	dst[0] = byte('0' + (v/100)%10)
	dst[1] = byte('0' + (v/10)%10)
	dst[2] = byte('0' + v%10)
}

type patchTiles struct {
	columns, rows int
	width, height float64
}
type inTurn struct{ columns, rows int }

func inTurnStep(t inTurn, idx, frame int) int {
	c, r := t.columns, t.rows
	if c < 1 {
		c = 1
	}
	if r < 1 {
		r = 1
	}
	return (idx/c + frame) / r
}
func inTurnChangedRow(t inTurn, frame int) int { return (t.rows - (frame % t.rows)) % t.rows }
func pwTiles(tw, th, pw, ph float64) patchTiles {
	c := int(math.Floor((pw - pwGap) / (tw + pwGap)))
	r := int(math.Floor((ph - pwGap) / (th + pwGap)))
	if c < 1 {
		c = 1
	}
	if r < 1 {
		r = 1
	}
	return patchTiles{columns: c, rows: r, width: tw, height: th}
}

type cardsSpec struct {
	columns, rows, slots int
	height               float64
}

func makeCardsSpec(cols, rows int, th, ph float64) cardsSpec {
	cr := rows / 4
	if cr < 1 {
		cr = 1
	}
	h := th + float64(cr)*(th+pwGap)
	sl := int((ph - pwGap) / (h + pwGap))
	if sl < 1 {
		sl = 1
	}
	return cardsSpec{columns: cols, rows: cr, slots: sl, height: h}
}
func cardsPlace(c cardsSpec, place, frame int) (int, float64, bool) {
	moves := frame / pwCardFrames
	along := float64(frame%pwCardFrames) / float64(pwCardFrames)
	pitch := c.height + pwGap
	came := (moves+1)/2 + (moves+1)%2
	if moves%2 == 0 {
		id := came + c.slots - 1 - place
		if id < 0 {
			return -1, 0, false
		}
		return id, pwGap + (float64(place)-1.0+along)*pitch, true
	}
	if place >= c.slots {
		return -1, 0, false
	}
	other := 2
	if c.slots-1 < other {
		other = c.slots - 1
	}
	t := 2.0*along - 1.0
	reach := float64(other) * pitch * (1.0 - math.Abs(t))
	moved := 0.0
	if place == 0 {
		moved = reach
	} else if place == other {
		moved = -reach
	}
	return came + c.slots - 1 - place, pwGap + float64(place)*pitch + moved, true
}
func chartValue(idx, pt int) float64 {
	at := float64(pt) * 0.125
	return 0.5 + 0.38*math.Sin(at*0.32+float64(idx)*0.77) + 0.08*math.Sin(at*1.7+float64(idx))
}
func reorderCount(tiles int) int {
	n := tiles * 2 / 5
	if n < 1 {
		return 1
	}
	return n
}
func reorderSwap(frame, count int) int {
	d := count - 1
	if d < 1 {
		d = 1
	}
	return int((int64(frame) * pwJump) % int64(d))
}
func reorderUnits(item int) int { return int(((uint32(item)*2654435761)>>22)%3) + 1 }
func reorderWidth(units int, tw float64) float64 {
	return float64(units)*tw + float64(units-1)*pwGap
}
func scrollRows(cols int) int {
	if cols < 1 {
		cols = 1
	}
	return 100000 / cols
}
func scrollFirst(frame, total, vis int) int {
	span := total - vis
	if span < 0 {
		span = 0
	}
	return frame % (span + 1)
}
func paraChanged(frame, words int) int {
	if words < 1 {
		words = 1
	}
	return int((int64(frame) * pwJump) % int64(words))
}
func paraPatch(buf []byte, word, num int) {
	if num < 0 || num >= 100000 {
		return
	}
	o := word * 6
	buf[o+4] = byte('0' + num%10)
	num /= 10
	buf[o+3] = byte('0' + num%10)
	num /= 10
	buf[o+2] = byte('0' + num%10)
	num /= 10
	buf[o+1] = byte('0' + num%10)
	num /= 10
	buf[o+0] = byte('0' + num%10)
}
func chatBlockKind(slot int) int {
	switch slot % chatTurnLen {
	case 0:
		return chatKindUser
	case 1, 4:
		return chatKindHeading
	case 8:
		return chatKindCode
	case 10:
		return chatKindTable
	case 11:
		return chatKindGif
	case 13:
		return chatKindButtons
	default:
		return chatKindParagraph
	}
}
func chatBlockTokens(slot int) int {
	k := chatBlockKind(slot)
	if k == chatKindHeading || k == chatKindParagraph || k == chatKindCode {
		return (len(chatTexts[slot%chatTurnLen]) + chatTokenChars - 1) / chatTokenChars
	}
	if k == chatKindTable {
		return 6
	}
	return 1
}
func chatDoing(slot int) string {
	switch chatBlockKind(slot) {
	case chatKindUser:
		return "Reading"
	case chatKindHeading, chatKindParagraph:
		return "Writing"
	case chatKindCode:
		return "Writing code"
	case chatKindTable:
		return "Filling the table"
	case chatKindGif:
		return "Drawing"
	default:
		return "Waiting"
	}
}
func chatTokenAfter(countIn int) (int, int, int) {
	count := countIn
	if count < 1 {
		count = 1
	}
	var starts [chatTurnLen]int
	total := 0
	for i := 0; i < chatTurnLen; i++ {
		starts[i] = total
		total += chatBlockTokens(i)
	}
	idx := count - 1
	turn := idx / total
	within := idx % total
	b := chatTurnLen - 1
	for starts[b] > within {
		b--
	}
	return count, turn*chatTurnLen + b, within - starts[b] + 1
}

func fillAvatarRGBA(idx int, dst []byte) {
	p := [8][6]int{
		{0xEF, 0x44, 0x44, 0x7F, 0x1D, 0x1D}, {0xF9, 0x73, 0x16, 0x7C, 0x2D, 0x12},
		{0xEA, 0xB3, 0x08, 0x71, 0x3F, 0x12}, {0x22, 0xC5, 0x5E, 0x14, 0x53, 0x2D},
		{0x14, 0xB8, 0xA6, 0x13, 0x4E, 0x4A}, {0x3B, 0x82, 0xF6, 0x1E, 0x3A, 0x8A},
		{0x8B, 0x5C, 0xF6, 0x4C, 0x1D, 0x95}, {0xEC, 0x48, 0x99, 0x83, 0x18, 0x43},
	}
	c := p[idx%8]
	for y := 0; y < avatarSize; y++ {
		for x := 0; x < avatarSize; x++ {
			t := (x + y) * 255 / (avatarSize*2 - 2)
			inv := 255 - t
			o := (y*avatarSize + x) * 4
			dst[o] = byte((c[0]*inv + c[3]*t) / 255)
			dst[o+1] = byte((c[1]*inv + c[4]*t) / 255)
			dst[o+2] = byte((c[2]*inv + c[5]*t) / 255)
			dst[o+3] = 255
		}
	}
}

func fillGifFrameRGBA(f int, dst []byte) {
	const size = 32
	angle := float64(f) * 6.283185307179586 / 8.0
	dx, dy := math.Cos(angle)*9.0, math.Sin(angle)*9.0
	for y := 0; y < size; y++ {
		for x := 0; x < size; x++ {
			px, py := float64(x)+0.5-16.0, float64(y)+0.5-16.0
			dist := math.Sqrt(px*px + py*py)
			dot := math.Sqrt((px-dx)*(px-dx) + (py-dy)*(py-dy))
			o := (y*size + x) * 4
			if dot <= 4.0 {
				dst[o], dst[o+1], dst[o+2], dst[o+3] = 96, 165, 250, 255
			} else if math.Abs(dist-9.0) <= 2.0 {
				dst[o], dst[o+1], dst[o+2], dst[o+3] = 51, 65, 85, 255
			} else {
				dst[o], dst[o+1], dst[o+2], dst[o+3] = 15, 23, 42, 255
			}
		}
	}
}

// Cached FerroUI type & property IDs
var (
	tWindow, tGrid, tStack, tBorder, tCanvas, tPanel, tWrap                 int64
	tText, tImage, tButton, tScroller, tBrush, tTranslate, tRotate          int64
	pContent, pBg, pFg, pText, pFontSize, pFontWeight, pLineHeight          int64
	pMaxLines, pWrapping, pTrimming, pWidth, pHeight, pMargin, pPadding     int64
	pCorner, pBorderBrush, pBorderThick, pBoxShadow, pClip, pOpacity        int64
	pVisible, pOrient, pSpacing, pItemSp, pLineSp, pHAlign, pVAlign         int64
	pGridRow, pGridCol, pRowDefs, pColDefs, pCLeft, pCTop, pZIndex          int64
	pRTransform, pX, pY, pAngle, pColor, pSource, pStretch                  int64
	pVScroll, pHScroll, pOffset                                             int64
	emptyByte                                                               = [1]byte{0}
)

func initIDs() {
	tWindow = ferroui.TypeID("Window")
	tGrid = ferroui.TypeID("Grid")
	tStack = ferroui.TypeID("StackPanel")
	tBorder = ferroui.TypeID("Border")
	tCanvas = ferroui.TypeID("Canvas")
	tPanel = ferroui.TypeID("Panel")
	tWrap = ferroui.TypeID("WrapPanel")
	tText = ferroui.TypeID("TextBlock")
	tImage = ferroui.TypeID("Image")
	tButton = ferroui.TypeID("Button")
	tScroller = ferroui.TypeID("ScrollViewer")
	tBrush = ferroui.TypeID("SolidColorBrush")
	tTranslate = ferroui.TypeID("TranslateTransform")
	tRotate = ferroui.TypeID("RotateTransform")

	pContent = ferroui.PropertyID("Content")
	pBg = ferroui.PropertyID("Background")
	pFg = ferroui.PropertyID("Foreground")
	pText = ferroui.PropertyID("Text")
	pFontSize = ferroui.PropertyID("FontSize")
	pFontWeight = ferroui.PropertyID("FontWeight")
	pLineHeight = ferroui.PropertyID("LineHeight")
	pMaxLines = ferroui.PropertyID("MaxLines")
	pWrapping = ferroui.PropertyID("TextWrapping")
	pTrimming = ferroui.PropertyID("TextTrimming")
	pWidth = ferroui.PropertyID("Width")
	pHeight = ferroui.PropertyID("Height")
	pMargin = ferroui.PropertyID("Margin")
	pPadding = ferroui.PropertyID("Padding")
	pCorner = ferroui.PropertyID("CornerRadius")
	pBorderBrush = ferroui.PropertyID("BorderBrush")
	pBorderThick = ferroui.PropertyID("BorderThickness")
	pBoxShadow = ferroui.PropertyID("BoxShadow")
	pClip = ferroui.PropertyID("ClipToBounds")
	pOpacity = ferroui.PropertyID("Opacity")
	pVisible = ferroui.PropertyID("IsVisible")
	pOrient = ferroui.PropertyID("Orientation")
	pSpacing = ferroui.PropertyID("Spacing")
	pItemSp = ferroui.PropertyID("ItemSpacing")
	pLineSp = ferroui.PropertyID("LineSpacing")
	pHAlign = ferroui.PropertyID("HorizontalAlignment")
	pVAlign = ferroui.PropertyID("VerticalAlignment")
	pGridRow = ferroui.PropertyID("Grid.Row")
	pGridCol = ferroui.PropertyID("Grid.Column")
	pRowDefs = ferroui.PropertyID("RowDefinitions")
	pColDefs = ferroui.PropertyID("ColumnDefinitions")
	pCLeft = ferroui.PropertyID("Canvas.Left")
	pCTop = ferroui.PropertyID("Canvas.Top")
	pZIndex = ferroui.PropertyID("ZIndex")
	pRTransform = ferroui.PropertyID("RenderTransform")
	pX = ferroui.PropertyID("X")
	pY = ferroui.PropertyID("Y")
	pAngle = ferroui.PropertyID("Angle")
	pColor = ferroui.PropertyID("Color")
	pSource = ferroui.PropertyID("Source")
	pStretch = ferroui.PropertyID("Stretch")
	pVScroll = ferroui.PropertyID("VerticalScrollBarVisibility")
	pHScroll = ferroui.PropertyID("HorizontalScrollBarVisibility")
	pOffset = ferroui.PropertyID("Offset")
}

func checkSt(rc int32, err error, ctx string) {
	if err != nil || rc != 0 {
		fmt.Fprintf(os.Stderr, "cranpose_go error (%d, %v) in %s\n", rc, err, ctx)
		os.Exit(1)
	}
}
func mustCreate(tid int64) uint64 {
	h, err := abicore.Create(tid)
	if err != nil || h == 0 {
		fmt.Fprintf(os.Stderr, "cranpose_go create failed (%v)\n", err)
		os.Exit(1)
	}
	return h
}
func setStr(h uint64, p int64, s string) {
	ptr := unsafe.Pointer(&emptyByte[0])
	if len(s) > 0 {
		ptr = unsafe.Pointer(unsafe.StringData(s))
	}
	rc, err := abicore.SetStr(h, p, ptr, int64(len(s)))
	checkSt(rc, err, "setStr")
}
func setBytes(h uint64, p int64, b []byte) {
	ptr := unsafe.Pointer(&emptyByte[0])
	if len(b) > 0 {
		ptr = unsafe.Pointer(&b[0])
	}
	rc, err := abicore.SetStr(h, p, ptr, int64(len(b)))
	checkSt(rc, err, "setBytes")
}
func setF64(h uint64, p int64, v float64) {
	rc, err := abicore.SetF64(h, p, v)
	checkSt(rc, err, "setF64")
}
func setI64(h uint64, p int64, v int64) {
	rc, err := abicore.SetI64(h, p, v)
	checkSt(rc, err, "setI64")
}
func setBool(h uint64, p int64, v bool) {
	rc, err := abicore.SetBool(h, p, v)
	checkSt(rc, err, "setBool")
}
func setHandle(h uint64, p int64, v uint64) {
	rc, err := abicore.SetHandle(h, p, v)
	checkSt(rc, err, "setHandle")
}
func addChild(parent, child uint64) {
	rc, err := abicore.AddChild(parent, child)
	checkSt(rc, err, "addChild")
}
func removeChild(parent, child uint64) {
	_, _ = abicore.RemoveChild(parent, child)
}
func release(h uint64) {
	if h != 0 {
		_, _ = abicore.Release(h)
	}
}
func setThickness(h uint64, p int64, l, t, r, b float64) {
	v := ferroValue{
		kind: 10,
		w0:   math.Float64bits(l), w1: math.Float64bits(t),
		w2:   math.Float64bits(r), w3: math.Float64bits(b),
	}
	rc, err := abivalues.SetValue(h, p, unsafe.Pointer(&v))
	checkSt(rc, err, "setThickness")
}
func fmt4(v float64) string { return strconv.FormatFloat(v, 'g', 4, 64) }
func setCorner(h uint64, r float64) { setStr(h, pCorner, fmt4(r)) }
func makeBrush(argb int64) uint64 {
	b := mustCreate(tBrush)
	v := ferroValue{kind: 6, w0: uint64(argb)}
	rc, err := abivalues.SetValue(b, pColor, unsafe.Pointer(&v))
	checkSt(rc, err, "makeBrush")
	return b
}

type swatches struct {
	white, black, ink, body, muted, hairline, up, down, surface, topBar, subtitle uint64
	wallBg, layerBg, nestedBg, pileOpaque, chatBg, chatUser, chatPanel            uint64
	palette, chipBg, gradientEnd, pileTrans                                       [8]uint64
	levelBg                                                                       [2]uint64
	drawHairline                                                                  int64
	drawPalette, drawChartPens                                                    [8]int64
}

func makeSwatches() swatches {
	var s swatches
	s.white, s.black = makeBrush(0xFFFFFFFF), makeBrush(0xFF000000)
	s.ink, s.body, s.muted = makeBrush(0xFF0F172A), makeBrush(0xFF334155), makeBrush(0xFF64748B)
	s.hairline, s.up, s.down = makeBrush(0xFFE2E8F0), makeBrush(0xFF15803D), makeBrush(0xFFB91C1C)
	s.surface, s.topBar, s.subtitle = makeBrush(0xFFF1F5F9), makeBrush(0xFF0F172A), makeBrush(0xFF94A3B8)
	s.wallBg, s.layerBg, s.nestedBg = makeBrush(wallBackgroundArgb), makeBrush(0xC01E293B), makeBrush(0xE6FFFFFF)
	s.pileOpaque, s.chatBg, s.chatUser, s.chatPanel = makeBrush(pwPileOpaqueArgb), makeBrush(chatBgArgb), makeBrush(chatUserArgb), makeBrush(chatPanelArgb)
	s.drawHairline, _ = abicontrols.DrawBrush(0xFFE2E8F0)
	for i := 0; i < 8; i++ {
		s.palette[i] = makeBrush(paletteArgb[i])
		s.chipBg[i] = makeBrush(chipBgArgb[i])
		s.gradientEnd[i] = makeBrush(gradientEndArgb[i])
		s.pileTrans[i] = makeBrush((paletteArgb[i] & 0x00FFFFFF) | (pwPileAlpha << 24))
		s.drawPalette[i], _ = abicontrols.DrawBrush(paletteArgb[i])
		s.drawChartPens[i], _ = abicontrols.DrawPen(paletteArgb[i], pwChartStroke)
	}
	s.levelBg[0], s.levelBg[1] = makeBrush(levelBgArgb[0]), makeBrush(levelBgArgb[1])
	return s
}

func makeText(sz float64, fg uint64, bold bool) uint64 {
	tb := mustCreate(tText)
	setF64(tb, pFontSize, sz)
	setHandle(tb, pFg, fg)
	if bold {
		setStr(tb, pFontWeight, "Bold")
	}
	return tb
}
func makeParagraph(sz float64, fg uint64, maxLines int64, bold bool) uint64 {
	tb := makeText(sz, fg, bold)
	setF64(tb, pLineHeight, sz*1.4)
	setI64(tb, pMaxLines, maxLines)
	setI64(tb, pWrapping, wrapWrap)
	setStr(tb, pTrimming, "CharacterEllipsis")
	return tb
}
func makeTopBar(sw *swatches, titleTxt string) uint64 {
	t := makeText(16.0, sw.white, true)
	setStr(t, pText, titleTxt)
	sub := makeText(11.0, sw.subtitle, false)
	setStr(sub, pText, "FerroUI Go Bindings")
	col := mustCreate(tStack)
	setI64(col, pVAlign, vAlignCenter)
	addChild(col, t)
	addChild(col, sub)
	bar := mustCreate(tBorder)
	setF64(bar, pHeight, 56.0)
	setHandle(bar, pBg, sw.topBar)
	setThickness(bar, pPadding, 16, 0, 16, 0)
	addChild(bar, col)
	release(t)
	release(sub)
	release(col)
	return bar
}

type customClasses struct {
	barCls, barFrameProp, sparkCls, sparkFrameProp, chartsCls int64
}

func registerClasses() customClasses {
	var c customClasses
	bName := "GoCranposeBar"
	c.barCls, _ = abicontrols.ClassRegister(unsafe.Pointer(unsafe.StringData(bName)), int64(len(bName)), ferroBaseControl)
	fName := "Frame"
	c.barFrameProp, _ = abicontrols.PropertyRegister(c.barCls, unsafe.Pointer(unsafe.StringData(fName)), int64(len(fName)), ferroSignalI64, 0, unsafe.Pointer(&emptyByte[0]), ferroPropAffectsRend)
	rc, err := abicontrols.ClassOnRender(c.barCls, barRenderFnPtr())
	checkSt(rc, err, "bar_render")

	sName := "GoCranposeSparkline"
	c.sparkCls, _ = abicontrols.ClassRegister(unsafe.Pointer(unsafe.StringData(sName)), int64(len(sName)), ferroBaseControl)
	c.sparkFrameProp, _ = abicontrols.PropertyRegister(c.sparkCls, unsafe.Pointer(unsafe.StringData(fName)), int64(len(fName)), ferroSignalI64, 0, unsafe.Pointer(&emptyByte[0]), ferroPropAffectsRend)
	rc, err = abicontrols.ClassOnRender(c.sparkCls, sparkRenderFnPtr())
	checkSt(rc, err, "spark_render")

	cName := "GoCranposeCharts"
	c.chartsCls, _ = abicontrols.ClassRegister(unsafe.Pointer(unsafe.StringData(cName)), int64(len(cName)), ferroBaseControl)
	rc, err = abicontrols.ClassOnRender(c.chartsCls, chartsRenderFnPtr())
	checkSt(rc, err, "charts_render")
	return c
}

type tileHandles struct{ border, label, value, spot uint64 }

func makeTile(sw *swatches, w, h, textH, pad float64, bg uint64, idx int, keep bool) tileHandles {
	lbl := makeText(textH*0.30, sw.white, true)
	val := makeText(textH*0.26, sw.white, false)
	dot := textH * 0.22
	spot := mustCreate(tBorder)
	setF64(spot, pWidth, dot)
	setF64(spot, pHeight, dot)
	setCorner(spot, dot*0.5)
	setI64(spot, pVAlign, vAlignCenter)
	line := mustCreate(tStack)
	setI64(line, pOrient, orientHorizontal)
	setF64(line, pSpacing, dot*0.5)
	addChild(line, spot)
	addChild(line, val)
	content := mustCreate(tStack)
	addChild(content, lbl)
	addChild(content, line)
	b := mustCreate(tBorder)
	setF64(b, pWidth, w)
	setF64(b, pHeight, h)
	setCorner(b, wallCorner)
	setThickness(b, pPadding, pad, pad, pad, pad)
	setBool(b, pClip, true)
	if bg != 0 {
		setHandle(b, pBg, bg)
	}
	addChild(b, content)
	if idx >= 0 {
		var lb [5]byte
		var vb [3]byte
		writeWallLabel(idx, lb[:])
		writeWallValue(idx, vb[:])
		setBytes(lbl, pText, lb[:])
		setBytes(val, pText, vb[:])
		setHandle(spot, pBg, sw.chipBg[(idx/8)%8])
	}
	release(line)
	release(content)
	if keep {
		return tileHandles{border: b, label: lbl, value: val, spot: spot}
	}
	release(lbl)
	release(val)
	release(spot)
	return tileHandles{border: b}
}

func bindTile(sw *swatches, th tileHandles, idx int, bg uint64) {
	var lb [5]byte
	var vb [3]byte
	writeWallLabel(idx, lb[:])
	writeWallValue(idx, vb[:])
	setBytes(th.label, pText, lb[:])
	setBytes(th.value, pText, vb[:])
	setHandle(th.spot, pBg, sw.chipBg[(idx/8)%8])
	if bg != 0 {
		setHandle(th.border, pBg, bg)
	}
}

func writeFrameClock(frame int, dst []byte) {
	copy(dst[:6], "frame ")
	v := frame
	dst[11] = byte('0' + v%10)
	v /= 10
	dst[10] = byte('0' + v%10)
	v /= 10
	dst[9] = byte('0' + v%10)
	v /= 10
	dst[8] = byte('0' + v%10)
	v /= 10
	dst[7] = byte('0' + v%10)
	v /= 10
	dst[6] = byte('0' + v%10)
}

// ==================== SCREEN 1: STILL WALL ====================
type wallScreen struct {
	root, clock, cursorShift uint64
	columns, tiles           int
	tw, th                   float64
	useSignals               bool
	sigTbl                   ferroui.SignalTable
	sigClock, sigX, sigY     ferroui.Signal
}

func wallOnFrame(s *wallScreen, frame int) {
	var clk [12]byte
	writeFrameClock(frame, clk[:])
	ci := wallCursor(frame, s.tiles)
	cx := wallGap + float64(ci%s.columns)*(s.tw+wallGap)
	cy := wallGap + float64(ci/s.columns)*(s.th+wallGap)
	if s.useSignals {
		_ = s.sigClock.SetStrBytes(clk[:])
		s.sigX.SetF64(cx)
		s.sigY.SetF64(cy)
		_, _ = s.sigTbl.Apply()
	} else {
		setBytes(s.clock, pText, clk[:])
		setF64(s.cursorShift, pX, cx)
		setF64(s.cursorShift, pY, cy)
	}
}

func buildWall(sw *swatches, tier int, useSignals bool) *wallScreen {
	tw, th := wallTier(tier)
	cols, rows := wallFit(wallWidth, tw), wallFit(wallHeight, th)
	s := &wallScreen{tw: tw, th: th, columns: cols, tiles: cols * rows, useSignals: useSignals}
	s.clock = makeText(wallClockText, sw.white, false)
	setThickness(s.clock, pMargin, 8, 0, 8, 0)
	setI64(s.clock, pVAlign, vAlignCenter)
	setI64(s.clock, pGridRow, 1)

	wall := mustCreate(tCanvas)
	setBool(wall, pClip, true)
	setI64(wall, pGridRow, 2)
	pad := th * 0.06
	for i := 0; i < s.tiles; i++ {
		t := makeTile(sw, tw, th, th, pad, sw.palette[i%8], i, false)
		setF64(t.border, pCLeft, wallGap+float64(i%cols)*(tw+wallGap))
		setF64(t.border, pCTop, wallGap+float64(i/cols)*(th+wallGap))
		addChild(wall, t.border)
		release(t.border)
	}

	s.cursorShift = mustCreate(tTranslate)
	cur := mustCreate(tBorder)
	setF64(cur, pWidth, tw)
	setF64(cur, pHeight, th)
	setCorner(cur, wallCorner)
	setHandle(cur, pBorderBrush, sw.white)
	setThickness(cur, pBorderThick, wallCursorWidth, wallCursorWidth, wallCursorWidth, wallCursorWidth)
	setHandle(cur, pRTransform, s.cursorShift)
	addChild(wall, cur)
	release(cur)

	s.root = mustCreate(tGrid)
	setHandle(s.root, pBg, sw.wallBg)
	setStr(s.root, pRowDefs, "56,24,*")
	top := makeTopBar(sw, "Still wall")
	addChild(s.root, top)
	addChild(s.root, s.clock)
	addChild(s.root, wall)
	release(top)
	release(wall)

	if useSignals {
		s.sigTbl, _ = ferroui.NewSignalTable(64)
		s.sigClock, _ = s.sigTbl.CreateText("")
		s.sigX, _ = s.sigTbl.CreateF64(0)
		s.sigY, _ = s.sigTbl.CreateF64(0)
		_, _ = s.sigClock.Bind(rawHandle(s.clock), pText)
		_, _ = s.sigX.Bind(rawHandle(s.cursorShift), pX)
		_, _ = s.sigY.Bind(rawHandle(s.cursorShift), pY)
	}
	wallOnFrame(s, 0)
	return s
}

// ==================== SCREEN 2: GAUNTLET ====================
type tickerH struct {
	q                   cpTicker
	price, change, barO uint64
	barIdx              int
	wasUp               bool
}
type cardH struct {
	avatar, title, subtitle, body, progO, percent, sparkO, badge, badgeTilt uint64
	chipB, chipT, stat                                                      [3]uint64
	progIdx, sparkIdx                                                       int
	badgeVisible                                                            bool
	card                                                                    int32
}
type cardRowH struct {
	root  uint64
	cards []cardH
}
type clusterChipH struct {
	border, text       uint64
	remaining, chipIdx int
}
type clusterRowH struct {
	root  uint64
	chips []clusterChipH
}
type layerH struct {
	layer                                  int32
	tilt, shift, nestedTilt                uint64
	sigTilt, sigX, sigY, sigNested         ferroui.Signal
}
type gauntletScreen struct {
	root, content, listShift uint64
	scale                    float64
	tier                     gauntletTier
	cls                      customClasses
	tickers                  []tickerH
	cardRows                 []cardRowH
	clusterRows              []clusterRowH
	layers                   []layerH
	posts                    []cpPost
	avatars                  [avatarCount]uint64
	sparkFills, sparkPens    [8]int64
	useSignals               bool
	sigTbl                   ferroui.SignalTable
	sigW, sigSy              ferroui.Signal
	lastFirstRow             int32
}

func makeColsDef(count int, gap float64) string {
	var b strings.Builder
	g := fmt4(gap)
	for i := 0; i < count; i++ {
		if i > 0 {
			b.WriteByte(',')
			b.WriteString(g)
			b.WriteByte(',')
		}
		b.WriteByte('*')
	}
	return b.String()
}

func bindCard(sw *swatches, cv *cardH, p *cpPost, av uint64, card int32, fills, pens *[8]int64) {
	cv.card = card
	setHandle(cv.avatar, pSource, av)
	setStr(cv.title, pText, p.title)
	setStr(cv.subtitle, pText, p.subtitle)
	setStr(cv.body, pText, p.body)
	barPool[cv.progIdx].card = card
	barPool[cv.progIdx].fillBrush = sw.drawPalette[int(card)%8]
	sparkPool[cv.sparkIdx].card = card
	sparkPool[cv.sparkIdx].fillBrush = fills[p.color%8]
	sparkPool[cv.sparkIdx].linePen = pens[p.color%8]
	setHandle(cv.chipB[0], pBg, sw.chipBg[p.tag0Color])
	setStr(cv.chipT[0], pText, p.tag0)
	setHandle(cv.chipT[0], pFg, sw.gradientEnd[p.tag0Color])
	setHandle(cv.chipB[1], pBg, sw.chipBg[p.tag1Color])
	setStr(cv.chipT[1], pText, p.tag1)
	setHandle(cv.chipT[1], pFg, sw.gradientEnd[p.tag1Color])
	setHandle(cv.chipB[2], pBg, sw.chipBg[p.tag2Color])
	setStr(cv.chipT[2], pText, p.tag2)
	setHandle(cv.chipT[2], pFg, sw.gradientEnd[p.tag2Color])
	setStr(cv.stat[0], pText, p.stat0)
	setStr(cv.stat[1], pText, p.stat1)
	setStr(cv.stat[2], pText, p.stat2)
	vis := (card % 5) == 0
	cv.badgeVisible = vis
	setBool(cv.badge, pVisible, vis)
}

func appendCents(dst []byte, cents int32) []byte {
	dst = dst[:0]
	if cents < 0 {
		dst = append(dst, '-')
	}
	a := abs32(cents)
	dst = strconv.AppendInt(dst, int64(a/100), 10)
	dst = append(dst, '.', byte('0'+(a%100)/10), byte('0'+a%10))
	return dst
}
func appendChange(dst []byte, baseC, cents int32) []byte {
	bp := (cents - baseC) * 10000 / baseC
	dst = dst[:0]
	if bp < 0 {
		dst = append(dst, '-')
	} else {
		dst = append(dst, '+')
	}
	a := abs32(bp)
	dst = strconv.AppendInt(dst, int64(a/100), 10)
	dst = append(dst, '.', byte('0'+(a%100)/10), byte('0'+a%10), '%')
	return dst
}

func gauntletOnFrame(g *gauntletScreen, sw *swatches, frame int32) {
	rawW := winWidth * g.scale * widthFraction(frame)
	w := math.Floor(rawW+0.5) / g.scale
	rowPitch := 180.0 * g.tier.scale
	scrollY := float64(frame) * gauntletScrollPerFrm
	firstRow := int32(scrollY / rowPitch)
	subY := -(scrollY - float64(firstRow)*rowPitch)

	if g.useSignals {
		g.sigW.SetF64(w)
		g.sigSy.SetF64(subY)
	} else {
		setF64(g.content, pWidth, w)
		setF64(g.listShift, pY, subY)
	}

	var buf [32]byte
	if firstRow != g.lastFirstRow {
		g.lastFirstRow = firstRow
		for r := range g.cardRows {
			firstCard := (int(firstRow) + r) * g.tier.columns
			for c := range g.cardRows[r].cards {
				card := int32(firstCard + c)
				bindCard(sw, &g.cardRows[r].cards[c], &g.posts[int(card)%postCount], g.avatars[int(card)%avatarCount], card, &g.sparkFills, &g.sparkPens)
			}
		}
		for ci := range g.clusterRows {
			cl := int(firstRow)/cardRowsPerCluster + ci
			for k := range g.clusterRows[ci].chips {
				ch := &g.clusterRows[ci].chips[k]
				b := buf[:0]
				b = append(b, 'C')
				b = strconv.AppendInt(b, int64(cl), 10)
				b = append(b, '.', 'L')
				b = strconv.AppendInt(b, int64(ch.remaining), 10)
				b = append(b, '.')
				b = strconv.AppendInt(b, int64(ch.chipIdx), 10)
				setBytes(ch.text, pText, b)
				cidx := (ch.remaining + ch.chipIdx + cl) % 8
				setHandle(ch.border, pBg, sw.palette[cidx])
			}
		}
	}

	for i := range g.tickers {
		t := &g.tickers[i]
		cents := tickerCents(&t.q, frame)
		setBytes(t.price, pText, appendCents(buf[:0], cents))
		setBytes(t.change, pText, appendChange(buf[:0], t.q.baseCents, cents))
		isUp := cents >= t.q.baseCents
		if isUp != t.wasUp {
			t.wasUp = isUp
			if isUp {
				setHandle(t.change, pFg, sw.up)
			} else {
				setHandle(t.change, pFg, sw.down)
			}
		}
		barPool[t.barIdx].frame = frame
		setI64(t.barO, g.cls.barFrameProp, int64(frame))
	}

	for r := range g.cardRows {
		for c := range g.cardRows[r].cards {
			cv := &g.cardRows[r].cards[c]
			pct := progressPermille(cv.card, frame) / 10
			b := strconv.AppendInt(buf[:0], int64(pct), 10)
			b = append(b, '%')
			setBytes(cv.percent, pText, b)
			barPool[cv.progIdx].frame = frame
			setI64(cv.progO, g.cls.barFrameProp, int64(frame))
			sparkPool[cv.sparkIdx].frame = frame
			setI64(cv.sparkO, g.cls.sparkFrameProp, int64(frame))
			if cv.badgeVisible {
				setF64(cv.badgeTilt, pAngle, badgeDegrees(cv.card, frame))
			}
		}
	}

	for i := range g.layers {
		l := &g.layers[i]
		deg := layerDegrees(l.layer, frame)
		lx := layerX(l.layer, frame)
		ly := layerY(l.layer, frame)
		if g.useSignals {
			l.sigTilt.SetF64(deg)
			l.sigX.SetF64(lx)
			l.sigY.SetF64(ly)
			l.sigNested.SetF64(-deg)
		} else {
			setF64(l.tilt, pAngle, deg)
			setF64(l.shift, pX, lx)
			setF64(l.shift, pY, ly)
			setF64(l.nestedTilt, pAngle, -deg)
		}
	}
	if g.useSignals {
		_, _ = g.sigTbl.Apply()
	}
}

func buildGauntlet(sw *swatches, cls customClasses, tierIdx int, dpi float64, useSignals bool) *gauntletScreen {
	g := &gauntletScreen{tier: getGauntletTier(tierIdx), scale: dpi, cls: cls, useSignals: useSignals, lastFirstRow: -1}
	s := g.tier.scale
	if useSignals {
		g.sigTbl, _ = ferroui.NewSignalTable(256)
	}
	g.posts = makePosts()
	avPx := make([]byte, avatarSize*avatarSize*4)
	for i := 0; i < avatarCount; i++ {
		fillAvatarRGBA(i, avPx)
		g.avatars[i], _ = abiimages.BitmapFromPixels(avatarSize, avatarSize, ferroPixelRGBA8888, ferroAlphaOpaque, avatarSize*4, unsafe.Pointer(&avPx[0]), int64(len(avPx)))
	}
	for i := 0; i < 8; i++ {
		rgb := paletteArgb[i] & 0x00FFFFFF
		stops := [2]ferroGradientStop{{0.0, rgb | (0x40 << 24)}, {1.0, rgb}}
		g.sparkFills[i], _ = abidrawing.DrawLinearGradient(0, 0, 0, 1, unsafe.Pointer(&stops[0]), 2, 0)
		g.sparkPens[i], _ = abicontrols.DrawPen(paletteArgb[i], 1.5*s)
	}

	tickerPanel := mustCreate(tWrap)
	setF64(tickerPanel, pItemSp, 4.0*s)
	setF64(tickerPanel, pLineSp, 4.0*s)
	setThickness(tickerPanel, pMargin, 8.0*s, 8.0*s, 8.0*s, 8.0*s)
	rawT := makeTickers(g.tier.tickers)
	g.tickers = make([]tickerH, g.tier.tickers)
	for i := range g.tickers {
		th := &g.tickers[i]
		th.q, th.wasUp = rawT[i], true
		sym := makeText(10.0*s, sw.ink, true)
		setStr(sym, pText, th.q.symbol)
		setI64(sym, pVAlign, vAlignCenter)
		th.price = makeText(10.0*s, sw.body, false)
		setI64(th.price, pVAlign, vAlignCenter)
		th.change = makeText(10.0*s, sw.up, false)
		setI64(th.change, pVAlign, vAlignCenter)
		th.barO = mustCreate(cls.barCls)
		setF64(th.barO, pWidth, 20.0*s)
		setF64(th.barO, pHeight, 4.0*s)
		setI64(th.barO, pVAlign, vAlignCenter)
		th.barIdx = len(barPool)
		barPool = append(barPool, barInst{
			kind: 0, radius: 2.0 * s, trackBrush: sw.drawHairline, fillBrush: sw.drawPalette[i%8],
			baseCents: th.q.baseCents, swingCents: th.q.swingCents, step: th.q.step, phase: th.q.phase,
		})
		rc, err := abicontrols.ObjectSetData(th.barO, indexToDataPtr(th.barIdx), nil)
		checkSt(rc, err, "data")
		row := mustCreate(tStack)
		setI64(row, pOrient, orientHorizontal)
		setF64(row, pSpacing, 4.0*s)
		addChild(row, sym)
		addChild(row, th.price)
		addChild(row, th.change)
		addChild(row, th.barO)
		b := mustCreate(tBorder)
		setHandle(b, pBg, sw.white)
		setCorner(b, 6.0*s)
		setThickness(b, pPadding, 6.0*s, 3.0*s, 6.0*s, 3.0*s)
		addChild(b, row)
		addChild(tickerPanel, b)
		release(sym)
		release(row)
		release(b)
	}

	sets := 1
	if s <= 0.16 {
		sets = 3
	} else if s <= 0.45 {
		sets = 2
	}
	listStack := mustCreate(tStack)
	g.listShift = mustCreate(tTranslate)
	setHandle(listStack, pRTransform, g.listShift)
	g.cardRows = make([]cardRowH, sets*5)
	g.clusterRows = make([]clusterRowH, sets)
	colsDef := makeColsDef(g.tier.columns, 8.0*s)
	clCols := makeColsDef(3, 2.0*s)
	shadow := fmt.Sprintf("0 %s %s 0 #3D000000", fmt4(s), fmt4(3.0*s))
	flbl := [3]string{"likes", "replies", "shares"}

	crIdx := 0
	for st := 0; st < sets; st++ {
		for r := 0; r < 5; r++ {
			cr := &g.cardRows[crIdx]
			crIdx++
			cr.root = mustCreate(tGrid)
			setThickness(cr.root, pMargin, 8.0*s, 0, 8.0*s, 8.0*s)
			setStr(cr.root, pColDefs, colsDef)
			cr.cards = make([]cardH, g.tier.columns)
			for c := 0; c < g.tier.columns; c++ {
				cv := &cr.cards[c]
				cv.badgeVisible = true
				cv.avatar = mustCreate(tImage)
				setF64(cv.avatar, pWidth, 32.0*s)
				setF64(cv.avatar, pHeight, 32.0*s)
				setI64(cv.avatar, pStretch, stretchUniformToFill)
				avc := mustCreate(tBorder)
				setCorner(avc, 16.0*s)
				setBool(avc, pClip, true)
				setI64(avc, pVAlign, vAlignCenter)
				setThickness(avc, pMargin, 0, 0, 8.0*s, 0)
				addChild(avc, cv.avatar)
				cv.title = makeParagraph(13.0*s, sw.ink, 2, true)
				cv.subtitle = makeText(11.0*s, sw.muted, false)
				setI64(cv.subtitle, pMaxLines, 1)
				setStr(cv.subtitle, pTrimming, "CharacterEllipsis")
				ht := mustCreate(tStack)
				setI64(ht, pVAlign, vAlignCenter)
				addChild(ht, cv.title)
				addChild(ht, cv.subtitle)
				setI64(ht, pGridCol, 1)
				hdr := mustCreate(tGrid)
				setStr(hdr, pColDefs, "Auto,*")
				addChild(hdr, avc)
				addChild(hdr, ht)
				release(avc)
				release(ht)
				cv.body = makeParagraph(12.0*s, sw.body, 4, false)
				cv.progO = mustCreate(cls.barCls)
				setF64(cv.progO, pHeight, 6.0*s)
				setI64(cv.progO, pVAlign, vAlignCenter)
				cv.progIdx = len(barPool)
				barPool = append(barPool, barInst{kind: 1, radius: 3.0 * s, trackBrush: sw.drawHairline, fillBrush: sw.drawPalette[0]})
				rc, err := abicontrols.ObjectSetData(cv.progO, indexToDataPtr(cv.progIdx), nil)
				checkSt(rc, err, "prog_data")
				cv.percent = makeText(10.0*s, sw.muted, false)
				setI64(cv.percent, pVAlign, vAlignCenter)
				setThickness(cv.percent, pMargin, 6.0*s, 0, 0, 0)
				setI64(cv.percent, pGridCol, 1)
				prow := mustCreate(tGrid)
				setStr(prow, pColDefs, "*,Auto")
				addChild(prow, cv.progO)
				addChild(prow, cv.percent)
				cv.sparkO = mustCreate(cls.sparkCls)
				setF64(cv.sparkO, pHeight, 36.0*s)
				cv.sparkIdx = len(sparkPool)
				sparkPool = append(sparkPool, sparkInst{fillBrush: g.sparkFills[0], linePen: g.sparkPens[0]})
				rc, err = abicontrols.ObjectSetData(cv.sparkO, indexToDataPtr(cv.sparkIdx), nil)
				checkSt(rc, err, "spark_data")
				cflow := mustCreate(tWrap)
				setF64(cflow, pItemSp, 4.0*s)
				setF64(cflow, pLineSp, 4.0*s)
				for k := 0; k < 3; k++ {
					cv.chipT[k] = makeText(10.0*s, sw.ink, false)
					cv.chipB[k] = mustCreate(tBorder)
					setCorner(cv.chipB[k], 10.0*s)
					setThickness(cv.chipB[k], pPadding, 8.0*s, 3.0*s, 8.0*s, 3.0*s)
					addChild(cv.chipB[k], cv.chipT[k])
					addChild(cflow, cv.chipB[k])
				}
				footer := mustCreate(tGrid)
				setStr(footer, pColDefs, "*,1,*,1,*")
				for k := 0; k < 3; k++ {
					if k > 0 {
						div := mustCreate(tBorder)
						setHandle(div, pBg, sw.hairline)
						setI64(div, pGridCol, int64(k*2-1))
						addChild(footer, div)
						release(div)
					}
					cv.stat[k] = makeText(12.0*s, sw.ink, true)
					setI64(cv.stat[k], pHAlign, hAlignCenter)
					fl := makeText(9.0*s, sw.muted, false)
					setStr(fl, pText, flbl[k])
					setI64(fl, pHAlign, hAlignCenter)
					ctr := mustCreate(tStack)
					addChild(ctr, cv.stat[k])
					addChild(ctr, fl)
					setI64(ctr, pGridCol, int64(k*2))
					addChild(footer, ctr)
					release(fl)
					release(ctr)
				}
				col := mustCreate(tStack)
				setF64(col, pSpacing, 6.0*s)
				addChild(col, hdr)
				addChild(col, cv.body)
				addChild(col, prow)
				addChild(col, cv.sparkO)
				addChild(col, cflow)
				addChild(col, footer)
				release(hdr)
				release(prow)
				release(cflow)
				release(footer)
				fbox := mustCreate(tBorder)
				setHandle(fbox, pBg, sw.white)
				setHandle(fbox, pBorderBrush, sw.hairline)
				setThickness(fbox, pBorderThick, 1, 1, 1, 1)
				setCorner(fbox, 12.0*s)
				pi := 10.0*s - 1.0
				if pi < 0 {
					pi = 0
				}
				setThickness(fbox, pPadding, pi, pi, pi, pi)
				setStr(fbox, pBoxShadow, shadow)
				addChild(fbox, col)
				release(col)
				hot := makeText(9.0*s, sw.white, true)
				setStr(hot, pText, "HOT")
				cv.badge = mustCreate(tBorder)
				setHandle(cv.badge, pBg, sw.palette[0])
				setCorner(cv.badge, 8.0*s)
				setThickness(cv.badge, pPadding, 6.0*s, 2.0*s, 6.0*s, 2.0*s)
				setI64(cv.badge, pHAlign, hAlignRight)
				setI64(cv.badge, pVAlign, vAlignTop)
				setThickness(cv.badge, pMargin, 6.0*s, 6.0*s, 6.0*s, 6.0*s)
				setF64(cv.badge, pOpacity, 0.9)
				cv.badgeTilt = mustCreate(tRotate)
				setHandle(cv.badge, pRTransform, cv.badgeTilt)
				addChild(cv.badge, hot)
				release(hot)
				cp := mustCreate(tPanel)
				setI64(cp, pVAlign, vAlignTop)
				addChild(cp, fbox)
				addChild(cp, cv.badge)
				release(fbox)
				setI64(cp, pGridCol, int64(c*2))
				addChild(cr.root, cp)
				release(cp)
			}
			addChild(listStack, cr.root)
		}
		cl := &g.clusterRows[st]
		cl.chips = make([]clusterChipH, (g.tier.depth+1)*3)
		ci := 0
		var inner uint64
		for rem := 0; rem <= g.tier.depth; rem++ {
			row := mustCreate(tGrid)
			setStr(row, pColDefs, clCols)
			for c := 0; c < 3; c++ {
				txt := makeText(9.0*s, sw.white, false)
				setI64(txt, pWrapping, wrapWrap)
				b := mustCreate(tBorder)
				setCorner(b, 2.0*s)
				setI64(b, pVAlign, vAlignTop)
				setI64(b, pGridCol, int64(c*2))
				addChild(b, txt)
				addChild(row, b)
				cl.chips[ci] = clusterChipH{border: b, text: txt, remaining: rem, chipIdx: c}
				ci++
			}
			stack := mustCreate(tStack)
			setF64(stack, pSpacing, s)
			addChild(stack, row)
			release(row)
			if inner != 0 {
				addChild(stack, inner)
				release(inner)
			}
			view := mustCreate(tBorder)
			setHandle(view, pBg, sw.levelBg[rem%2])
			setCorner(view, 4.0*s)
			setThickness(view, pPadding, 3.0*s, s, s, s)
			addChild(view, stack)
			release(stack)
			inner = view
		}
		setThickness(inner, pMargin, 8.0*s, 0, 8.0*s, 8.0*s)
		cl.root = inner
		addChild(listStack, cl.root)
	}

	viewport := mustCreate(tBorder)
	setBool(viewport, pClip, true)
	addChild(viewport, listStack)
	release(listStack)

	area := mustCreate(tGrid)
	setBool(area, pClip, true)
	setI64(area, pGridRow, 1)
	addChild(area, viewport)
	release(viewport)

	g.layers = make([]layerH, g.tier.layers)
	for l := 0; l < g.tier.layers; l++ {
		lh := &g.layers[l]
		lh.layer = int32(l)
		title := makeText(13.0, sw.white, true)
		setStr(title, pText, fmt.Sprintf("Stacked layer %d", l+1))
		cells := mustCreate(tStack)
		setF64(cells, pSpacing, 3.0)
		for r := 0; r < g.tier.layerRows; r++ {
			line := mustCreate(tStack)
			setI64(line, pOrient, orientHorizontal)
			setF64(line, pSpacing, 3.0)
			for c := 0; c < layerColumns; c++ {
				cell := r*layerColumns + c
				lbl := makeText(9.0, sw.white, false)
				setStr(lbl, pText, strconv.Itoa(cell+1))
				setI64(lbl, pHAlign, hAlignCenter)
				setI64(lbl, pVAlign, vAlignCenter)
				bc := mustCreate(tBorder)
				setHandle(bc, pBg, sw.palette[layerCellColor(l, cell)])
				setCorner(bc, 4.0)
				setF64(bc, pWidth, 22.0)
				setF64(bc, pHeight, 22.0)
				addChild(bc, lbl)
				addChild(line, bc)
				release(lbl)
				release(bc)
			}
			addChild(cells, line)
			release(line)
		}
		hd := makeText(11.0, sw.ink, true)
		setStr(hd, pText, fmt.Sprintf("Nested in layer %d", l+1))
		nb := makeText(11.0, sw.body, false)
		setStr(nb, pText, "Tilts against its panel")
		nl := mustCreate(tStack)
		setF64(nl, pSpacing, 2.0)
		addChild(nl, hd)
		addChild(nl, nb)
		nested := mustCreate(tBorder)
		setHandle(nested, pBg, sw.nestedBg)
		setCorner(nested, 8.0)
		setThickness(nested, pPadding, 8, 8, 8, 8)
		lh.nestedTilt = mustCreate(tRotate)
		setHandle(nested, pRTransform, lh.nestedTilt)
		addChild(nested, nl)
		release(hd)
		release(nb)
		release(nl)
		col := mustCreate(tStack)
		setF64(col, pSpacing, 8.0)
		addChild(col, title)
		addChild(col, cells)
		addChild(col, nested)
		release(title)
		release(cells)
		release(nested)
		lh.tilt = mustCreate(tRotate)
		innerB := mustCreate(tBorder)
		setF64(innerB, pWidth, 220.0)
		setHandle(innerB, pBg, sw.layerBg)
		setCorner(innerB, 12.0)
		setThickness(innerB, pPadding, 10, 10, 10, 10)
		setHandle(innerB, pRTransform, lh.tilt)
		addChild(innerB, col)
		release(col)
		lh.shift = mustCreate(tTranslate)
		outer := mustCreate(tBorder)
		setI64(outer, pHAlign, hAlignLeft)
		setI64(outer, pVAlign, vAlignTop)
		setHandle(outer, pRTransform, lh.shift)
		addChild(outer, innerB)
		release(innerB)
		addChild(area, outer)
		release(outer)
		if useSignals {
			lh.sigTilt, _ = g.sigTbl.CreateF64(0)
			lh.sigX, _ = g.sigTbl.CreateF64(0)
			lh.sigY, _ = g.sigTbl.CreateF64(0)
			lh.sigNested, _ = g.sigTbl.CreateF64(0)
			_, _ = lh.sigTilt.Bind(rawHandle(lh.tilt), pAngle)
			_, _ = lh.sigX.Bind(rawHandle(lh.shift), pX)
			_, _ = lh.sigY.Bind(rawHandle(lh.shift), pY)
			_, _ = lh.sigNested.Bind(rawHandle(lh.nestedTilt), pAngle)
		}
	}

	g.content = mustCreate(tGrid)
	setStr(g.content, pRowDefs, "Auto,*")
	setI64(g.content, pHAlign, hAlignLeft)
	setI64(g.content, pGridRow, 1)
	addChild(g.content, tickerPanel)
	addChild(g.content, area)
	release(tickerPanel)
	release(area)

	g.root = mustCreate(tGrid)
	setHandle(g.root, pBg, sw.surface)
	setStr(g.root, pRowDefs, "56,*")
	top := makeTopBar(sw, "Gauntlet")
	addChild(g.root, top)
	addChild(g.root, g.content)
	release(top)

	if useSignals {
		g.sigW, _ = g.sigTbl.CreateF64(0)
		g.sigSy, _ = g.sigTbl.CreateF64(0)
		_, _ = g.sigW.Bind(rawHandle(g.content), pWidth)
		_, _ = g.sigSy.Bind(rawHandle(g.listShift), pY)
	}
	gauntletOnFrame(g, sw, 0)
	return g
}

// ==================== SCREEN 3: PATCHWORK + CHAT ====================
type patchCardH struct {
	id                        int
	root, header, title, shift uint64
	tiles                     []tileHandles
	attached                  bool
}
type chatSlotH struct {
	root, textObj, gifObj      uint64
	kind, lastTurn, tableShown int
	lastChars                  int
	tableRows                  [6]uint64
}
type patchworkScreen struct {
	root, clock                                 uint64
	pt                                          patchTiles
	pw, ph                                      float64
	recolorTiles                                []uint64
	recolorTurn                                 inTurn
	cardsSpec                                   cardsSpec
	cardsPatch                                  uint64
	cardPool                                    []patchCardH
	cardPlaced                                  []int
	cardPlaces, cardMoves                       int
	reorderWrap                                 uint64
	reorderCount, reorderSwapped                int
	deepNumbers                                 []uint64
	deepTurn                                    inTurn
	scrollStack                                 uint64
	scrollRows                                  []uint64
	scrollEnc                                   *ferroui.FrameEncoder
	scrollTotal, scrollVisible, scrollLastFirst int
	paraText                                    uint64
	paraBuf                                     []byte
	paraWords, paraChanged                      int
	pileTiles                                   []uint64
	pileCount, pileOpaque                       int
	chatStatusTb, chatSpinnerTilt               uint64
	chatListStack, chatScroller                 uint64
	chatSlots                                   [chatTurnLen]chatSlotH
	chatGifBmps                                 [8]uint64
	chatTokenCount, chatLastBlock               int
	useSignals                                  bool
	sigTbl                                      ferroui.SignalTable
	sigClock, sigSpin                           ferroui.Signal
}

func makePatchBox(pw, ph float64) uint64 {
	c := mustCreate(tCanvas)
	setF64(c, pWidth, pw)
	setF64(c, pHeight, ph)
	setBool(c, pClip, true)
	return c
}

func makeScrollRowBatched(enc *ferroui.FrameEncoder, pt patchTiles, row int) uint64 {
	enc.Reset()
	pad, dot := pt.height*0.06, pt.height*0.22
	padS, corS := fmt4(pad), fmt4(wallCorner)
	marS := fmt4(pwGap) + ",0,0," + fmt4(pwGap)
	drS := fmt4(dot * 0.5)
	var lb [5]byte
	var vb [3]byte

	enc.Open(tStack, 0).I64(pOrient, orientHorizontal).F64(pSpacing, pwGap).Str(pMargin, marS)
	for c := 0; c < pt.columns; c++ {
		idx := row*pt.columns + c
		writeWallLabel(idx, lb[:])
		writeWallValue(idx, vb[:])
		enc.Open(tBorder, 0).F64(pWidth, pt.width).F64(pHeight, pt.height).
			Str(pCorner, corS).Str(pPadding, padS).Bool(pClip, true).Str(pBg, paletteHex[idx%8]).
			Open(tStack, 0).
			Open(tText, 0).F64(pFontSize, pt.height*0.30).Str(pFg, "#FFFFFFFF").Str(pFontWeight, "Bold").StrBytes(pText, lb[:]).Close().
			Open(tStack, 0).I64(pOrient, orientHorizontal).F64(pSpacing, dot*0.5).
			Open(tBorder, 0).F64(pWidth, dot).F64(pHeight, dot).Str(pCorner, drS).I64(pVAlign, vAlignCenter).Str(pBg, chipBgHex[(idx/8)%8]).Close().
			Open(tText, 0).F64(pFontSize, pt.height*0.26).Str(pFg, "#FFFFFFFF").StrBytes(pText, vb[:]).Close().
			Close().Close().Close()
	}
	enc.Close()
	host := mustCreate(tBorder)
	if err := enc.Commit(rawHandle(host)); err != nil {
		fmt.Fprintf(os.Stderr, "scroll_commit failed: %v\n", err)
		os.Exit(1)
	}
	return host
}

func bindChatSlot(slot *chatSlotH, blockIdx, shown int) {
	if slot.kind == chatKindHeading || slot.kind == chatKindParagraph || slot.kind == chatKindCode {
		full := chatTexts[blockIdx%chatTurnLen]
		flen := len(full)
		now := shown * chatTokenChars
		if shown >= flen || now > flen {
			now = flen
		}
		turn := blockIdx / chatTurnLen
		if slot.lastTurn == turn && slot.lastChars == now {
			return
		}
		slot.lastTurn, slot.lastChars = turn, now
		var txt string
		if slot.kind == chatKindCode {
			txt = fmt.Sprintf("// #%05d\n%s", turn%100000, full[:now])
		} else {
			txt = fmt.Sprintf("#%05d %s", turn%100000, full[:now])
		}
		setStr(slot.textObj, pText, txt)
	} else if slot.kind == chatKindTable {
		count := shown
		if count < 0 {
			count = 0
		}
		if count > 6 {
			count = 6
		}
		for slot.tableShown > count {
			slot.tableShown--
			removeChild(slot.root, slot.tableRows[slot.tableShown])
		}
		for slot.tableShown < count {
			addChild(slot.root, slot.tableRows[slot.tableShown])
			slot.tableShown++
		}
	}
}

func patchworkOnFrame(s *patchworkScreen, sw *swatches, frame int) {
	var clk [12]byte
	writeFrameClock(frame, clk[:])
	spin := float64(frame) * chatSpinDegrees
	if s.useSignals {
		_ = s.sigClock.SetStrBytes(clk[:])
		s.sigSpin.SetF64(spin)
	} else {
		setBytes(s.clock, pText, clk[:])
		setF64(s.chatSpinnerTilt, pAngle, spin)
	}

	// 2. Recolor
	rf := inTurnChangedRow(s.recolorTurn, frame) * s.pt.columns
	for idx := rf; idx < rf+s.pt.columns; idx++ {
		c := (idx + inTurnStep(s.recolorTurn, idx, frame)) % 8
		setHandle(s.recolorTiles[idx], pBg, sw.palette[c])
	}

	// 3. Cards
	moves := frame / pwCardFrames
	if moves != s.cardMoves {
		s.cardMoves = moves
		begun := moves * pwCardFrames
		var wanted [64]int
		for p := 0; p < s.cardPlaces; p++ {
			if wid, _, ok := cardsPlace(s.cardsSpec, p, begun); ok {
				wanted[p] = wid
			} else {
				wanted[p] = -1
			}
		}
		for pi := 0; pi < s.cardPlaces; pi++ {
			if !s.cardPool[pi].attached {
				continue
			}
			keep := false
			for p := 0; p < s.cardPlaces; p++ {
				if wanted[p] == s.cardPool[pi].id {
					keep = true
				}
			}
			if !keep {
				removeChild(s.cardsPatch, s.cardPool[pi].root)
				s.cardPool[pi].attached, s.cardPool[pi].id = false, -1
			}
		}
		totalT := s.cardsSpec.columns * s.cardsSpec.rows
		for p := 0; p < s.cardPlaces; p++ {
			wid := wanted[p]
			if wid < 0 {
				s.cardPlaced[p] = -1
				continue
			}
			found := -1
			for pi := 0; pi < s.cardPlaces; pi++ {
				if s.cardPool[pi].attached && s.cardPool[pi].id == wid {
					found = pi
					break
				}
			}
			if found < 0 {
				for pi := 0; pi < s.cardPlaces; pi++ {
					if !s.cardPool[pi].attached {
						found = pi
						break
					}
				}
				if found >= 0 {
					pc := &s.cardPool[found]
					pc.id = wid
					setHandle(pc.header, pBg, sw.gradientEnd[wid%8])
					setStr(pc.title, pText, fmt.Sprintf("Group %05d", wid%100000))
					for i := range pc.tiles {
						tidx := int((int64(wid)*int64(totalT) + int64(i)) % 100000)
						bindTile(sw, pc.tiles[i], tidx, sw.palette[tidx%8])
					}
					addChild(s.cardsPatch, pc.root)
					pc.attached = true
				}
			}
			if found >= 0 {
				setI64(s.cardPool[found].root, pZIndex, int64(p))
			}
			s.cardPlaced[p] = found
		}
	}
	for p := 0; p < s.cardPlaces; p++ {
		pi := s.cardPlaced[p]
		if pi >= 0 {
			_, top, ok := cardsPlace(s.cardsSpec, p, frame)
			if !ok {
				top = -s.cardsSpec.height
			}
			setF64(s.cardPool[pi].shift, pY, top)
		}
	}

	// 4. Reorder (O(1) PanelMoveChild)
	if s.reorderCount >= 2 {
		swap := reorderSwap(frame, s.reorderCount)
		prev := s.reorderSwapped
		if swap != prev {
			if prev >= 0 {
				rc, err := abicontrols.PanelMoveChild(s.reorderWrap, int64(prev), int64(prev+1))
				checkSt(rc, err, "mv1")
			}
			rc, err := abicontrols.PanelMoveChild(s.reorderWrap, int64(swap), int64(swap+1))
			checkSt(rc, err, "mv2")
			s.reorderSwapped = swap
		}
	}

	// 5. Deep
	df := inTurnChangedRow(s.deepTurn, frame) * s.deepTurn.columns
	var db3 [3]byte
	for idx := df; idx < df+s.deepTurn.columns; idx++ {
		num := (idx*7 + inTurnStep(s.deepTurn, idx, frame)) % 1000
		db3[0] = byte('0' + (num/100)%10)
		db3[1] = byte('0' + (num/10)%10)
		db3[2] = byte('0' + num%10)
		setBytes(s.deepNumbers[idx], pText, db3[:])
	}

	// 6. Scroll (batched FrameEncoder)
	first := scrollFirst(frame, s.scrollTotal, s.scrollVisible)
	if first != s.scrollLastFirst {
		if first == s.scrollLastFirst+1 && s.scrollVisible > 0 {
			old := s.scrollRows[0]
			_ = ferroui.FrameClear(rawHandle(old))
			removeChild(s.scrollStack, old)
			release(old)
			copy(s.scrollRows, s.scrollRows[1:])
			nr := makeScrollRowBatched(s.scrollEnc, s.pt, first+s.scrollVisible-1)
			addChild(s.scrollStack, nr)
			s.scrollRows[s.scrollVisible-1] = nr
		} else {
			for r := 0; r < s.scrollVisible; r++ {
				_ = ferroui.FrameClear(rawHandle(s.scrollRows[r]))
				removeChild(s.scrollStack, s.scrollRows[r])
				release(s.scrollRows[r])
			}
			for r := 0; r < s.scrollVisible; r++ {
				s.scrollRows[r] = makeScrollRowBatched(s.scrollEnc, s.pt, first+r)
				addChild(s.scrollStack, s.scrollRows[r])
			}
		}
		s.scrollLastFirst = first
	}

	// 7. Paragraph
	paraPatch(s.paraBuf, s.paraChanged, s.paraChanged)
	s.paraChanged = paraChanged(frame, s.paraWords)
	paraPatch(s.paraBuf, s.paraChanged, frame%100000)
	setBytes(s.paraText, pText, s.paraBuf)

	// 8. Pile
	setHandle(s.pileTiles[s.pileOpaque], pBg, sw.pileTrans[s.pileOpaque%8])
	s.pileOpaque = int((int64(frame) * pwJump) % int64(s.pileCount))
	setHandle(s.pileTiles[s.pileOpaque], pBg, sw.pileOpaque)

	// 9. Chat
	gidx := (frame / chatGifHold) % 8
	setHandle(s.chatSlots[11].gifObj, pSource, s.chatGifBmps[gidx])
	s.chatTokenCount += chatTokensPerFrame
	cnt, blk, shw := chatTokenAfter(s.chatTokenCount)
	setStr(s.chatStatusTb, pText, fmt.Sprintf("%s... (%06d tokens)", chatDoing(blk%chatTurnLen), cnt%1000000))
	before := s.chatLastBlock
	s.chatLastBlock = blk
	if before >= 0 && before != blk {
		bindChatSlot(&s.chatSlots[before%chatTurnLen], before, 999999)
	}
	if blk < chatTurnLen && blk > before {
		for b := before + 1; b <= blk && b < chatTurnLen; b++ {
			addChild(s.chatListStack, s.chatSlots[b].root)
		}
	}
	bindChatSlot(&s.chatSlots[blk%chatTurnLen], blk, shw)
	setStr(s.chatScroller, pOffset, "0,100000")

	if s.useSignals {
		_, _ = s.sigTbl.Apply()
	}
}

func buildPatchwork(sw *swatches, cls customClasses, tier int, useSignals bool) *patchworkScreen {
	s := &patchworkScreen{useSignals: useSignals, cardMoves: -1, reorderSwapped: -1, chatLastBlock: -1, scrollEnc: ferroui.NewFrameEncoder()}
	if useSignals {
		s.sigTbl, _ = ferroui.NewSignalTable(64)
	}
	tw, th := wallTier(tier)
	areaH := winHeight - 56.0 - wallClockHeight
	s.pw = math.Floor((winWidth - chatWidth) / pwPatchColumns)
	s.ph = math.Floor(areaH / pwPatchRows)
	s.pt = pwTiles(tw, th, s.pw, s.ph)
	pad := s.pt.height * 0.06
	ptCount := s.pt.columns * s.pt.rows

	s.clock = makeText(wallClockText, sw.white, false)
	setThickness(s.clock, pMargin, 8, 0, 8, 0)
	setI64(s.clock, pVAlign, vAlignCenter)
	setI64(s.clock, pGridRow, 1)
	patches := mustCreate(tCanvas)

	// 0. Still
	p0 := makePatchBox(s.pw, s.ph)
	for i := 0; i < ptCount; i++ {
		t := makeTile(sw, s.pt.width, s.pt.height, s.pt.height, pad, sw.palette[i%8], i, false)
		setF64(t.border, pCLeft, pwGap+float64(i%s.pt.columns)*(s.pt.width+pwGap))
		setF64(t.border, pCTop, pwGap+float64(i/s.pt.columns)*(s.pt.height+pwGap))
		addChild(p0, t.border)
		release(t.border)
	}
	setF64(p0, pCLeft, 0)
	setF64(p0, pCTop, 0)
	addChild(patches, p0)
	release(p0)

	// 1. Charts
	p1 := makePatchBox(s.pw, s.ph)
	chc, chr := s.pt.columns/2, s.pt.rows/2
	if chc < 1 {
		chc = 1
	}
	if chr < 1 {
		chr = 1
	}
	chw, chh := 2.0*s.pt.width+pwGap, 2.0*s.pt.height+pwGap
	step := chw / float64(pwChartPoints-1)
	ci := chartsInst{geoms: make([]uint64, chc*chr), pens: make([]int64, chc*chr)}
	for i := 0; i < chc*chr; i++ {
		ox := pwGap + float64(i%chc)*(chw+pwGap)
		oy := pwGap + float64(i/chc)*(chh+pwGap)
		pb, _ := abidrawing.PathBegin(ferroFillNonZero)
		for pt := 0; pt < pwChartPoints; pt++ {
			px, py := ox+float64(pt)*step, oy+chh*(1.0-chartValue(i, pt))
			if pt == 0 {
				_, _ = abidrawing.PathFigure(pb, px, py, false)
			} else {
				_, _ = abidrawing.PathLineTo(pb, px, py)
			}
		}
		_, _ = abidrawing.PathEndFigure(pb, false)
		ci.geoms[i], _ = abidrawing.PathFinish(pb)
		ci.pens[i] = sw.drawChartPens[i%8]
	}
	chIdx := len(chartsPool)
	chartsPool = append(chartsPool, ci)
	chObj := mustCreate(cls.chartsCls)
	setF64(chObj, pWidth, s.pw)
	setF64(chObj, pHeight, s.ph)
	rc, err := abicontrols.ObjectSetData(chObj, indexToDataPtr(chIdx), nil)
	checkSt(rc, err, "charts_data")
	addChild(p1, chObj)
	release(chObj)
	setF64(p1, pCLeft, s.pw)
	setF64(p1, pCTop, 0)
	addChild(patches, p1)
	release(p1)

	// 2. Recolor
	p2 := makePatchBox(s.pw, s.ph)
	s.recolorTurn = inTurn{columns: s.pt.columns, rows: s.pt.rows}
	s.recolorTiles = make([]uint64, ptCount)
	for i := 0; i < ptCount; i++ {
		c := (i + inTurnStep(s.recolorTurn, i, 0)) % 8
		t := makeTile(sw, s.pt.width, s.pt.height, s.pt.height, pad, sw.palette[c], i, false)
		setF64(t.border, pCLeft, pwGap+float64(i%s.pt.columns)*(s.pt.width+pwGap))
		setF64(t.border, pCTop, pwGap+float64(i/s.pt.columns)*(s.pt.height+pwGap))
		addChild(p2, t.border)
		s.recolorTiles[i] = t.border
	}
	setF64(p2, pCLeft, s.pw*2.0)
	setF64(p2, pCTop, 0)
	addChild(patches, p2)
	release(p2)

	// 3. Cards
	s.cardsPatch = makePatchBox(s.pw, s.ph)
	s.cardsSpec = makeCardsSpec(s.pt.columns, s.pt.rows, s.pt.height, s.ph)
	s.cardPlaces = s.cardsSpec.slots + 1
	s.cardPool = make([]patchCardH, s.cardPlaces)
	s.cardPlaced = make([]int, s.cardPlaces)
	for i := 0; i < s.cardPlaces; i++ {
		s.cardPlaced[i] = -1
		pc := &s.cardPool[i]
		pc.id = -1
		pc.title = makeText(s.pt.height*0.30, sw.white, true)
		pc.header = mustCreate(tBorder)
		setF64(pc.header, pWidth, reorderWidth(s.cardsSpec.columns, s.pt.width))
		setF64(pc.header, pHeight, s.pt.height)
		setCorner(pc.header, wallCorner)
		setThickness(pc.header, pPadding, pad, pad, pad, pad)
		setBool(pc.header, pClip, true)
		addChild(pc.header, pc.title)
		pc.root = mustCreate(tStack)
		setF64(pc.root, pSpacing, pwGap)
		setThickness(pc.root, pMargin, pwGap, 0, pwGap, 0)
		pc.shift = mustCreate(tTranslate)
		setHandle(pc.root, pRTransform, pc.shift)
		addChild(pc.root, pc.header)
		pc.tiles = make([]tileHandles, s.cardsSpec.columns*s.cardsSpec.rows)
		ti := 0
		for r := 0; r < s.cardsSpec.rows; r++ {
			line := mustCreate(tStack)
			setI64(line, pOrient, orientHorizontal)
			setF64(line, pSpacing, pwGap)
			for c := 0; c < s.cardsSpec.columns; c++ {
				tile := makeTile(sw, s.pt.width, s.pt.height, s.pt.height, pad, 0, -1, true)
				addChild(line, tile.border)
				pc.tiles[ti] = tile
				ti++
			}
			addChild(pc.root, line)
			release(line)
		}
	}
	setF64(s.cardsPatch, pCLeft, 0)
	setF64(s.cardsPatch, pCTop, s.ph)
	addChild(patches, s.cardsPatch)

	// 4. Reorder
	p4 := makePatchBox(s.pw, s.ph)
	s.reorderCount = reorderCount(ptCount)
	s.reorderWrap = mustCreate(tWrap)
	setF64(s.reorderWrap, pItemSp, pwGap)
	setF64(s.reorderWrap, pLineSp, pwGap)
	for i := 0; i < s.reorderCount; i++ {
		t := makeTile(sw, reorderWidth(reorderUnits(i), s.pt.width), s.pt.height, s.pt.height, pad, sw.palette[i%8], i, false)
		addChild(s.reorderWrap, t.border)
		release(t.border)
	}
	rf := mustCreate(tBorder)
	setF64(rf, pWidth, s.pw)
	setF64(rf, pHeight, s.ph)
	setThickness(rf, pPadding, pwGap, pwGap, pwGap, pwGap)
	addChild(rf, s.reorderWrap)
	addChild(p4, rf)
	release(rf)
	setF64(p4, pCLeft, s.pw)
	setF64(p4, pCTop, s.ph)
	addChild(patches, p4)
	release(p4)

	// 5. Deep
	p5 := makePatchBox(s.pw, s.ph)
	s.deepTurn = inTurn{columns: chc, rows: chr}
	s.deepNumbers = make([]uint64, chc*chr)
	for i := 0; i < chc*chr; i++ {
		num := makeText(s.pt.height*0.30, sw.white, true)
		setStr(num, pText, fmt.Sprintf("%03d", (i*7+inTurnStep(s.deepTurn, i, 0))%1000))
		inner := num
		for lv := pwDepth - 1; lv >= 0; lv-- {
			nest := mustCreate(tBorder)
			setHandle(nest, pBg, sw.palette[(i+lv)%8])
			setThickness(nest, pPadding, pad, pad, pad, pad)
			addChild(nest, inner)
			if inner != num {
				release(inner)
			}
			inner = nest
		}
		setF64(inner, pWidth, chw)
		setF64(inner, pHeight, chh)
		setF64(inner, pCLeft, pwGap+float64(i%chc)*(chw+pwGap))
		setF64(inner, pCTop, pwGap+float64(i/chc)*(chh+pwGap))
		addChild(p5, inner)
		release(inner)
		s.deepNumbers[i] = num
	}
	setF64(p5, pCLeft, s.pw*2.0)
	setF64(p5, pCTop, s.ph)
	addChild(patches, p5)
	release(p5)

	// 6. Scroll
	p6 := makePatchBox(s.pw, s.ph)
	s.scrollTotal, s.scrollVisible = scrollRows(s.pt.columns), s.pt.rows
	s.scrollStack = mustCreate(tStack)
	setThickness(s.scrollStack, pMargin, 0, pwGap, 0, 0)
	s.scrollRows = make([]uint64, s.scrollVisible)
	for r := 0; r < s.scrollVisible; r++ {
		s.scrollRows[r] = makeScrollRowBatched(s.scrollEnc, s.pt, r)
		addChild(s.scrollStack, s.scrollRows[r])
	}
	addChild(p6, s.scrollStack)
	setF64(p6, pCLeft, 0)
	setF64(p6, pCTop, s.ph*2.0)
	addChild(patches, p6)
	release(p6)

	// 7. Paragraph
	p7 := makePatchBox(s.pw, s.ph)
	s.paraWords = ptCount * 3
	s.paraChanged = paraChanged(0, s.paraWords)
	if s.paraWords > 0 {
		s.paraBuf = make([]byte, s.paraWords*6-1)
	}
	for w := 0; w < s.paraWords; w++ {
		if w > 0 {
			s.paraBuf[w*6-1] = ' '
		}
		if w == s.paraChanged {
			paraPatch(s.paraBuf, w, 0)
		} else {
			paraPatch(s.paraBuf, w, w)
		}
	}
	s.paraText = makeText(s.pt.height*0.30, sw.white, false)
	setF64(s.paraText, pLineHeight, s.pt.height*0.30*1.4)
	setF64(s.paraText, pWidth, s.pw-2.0*pwGap)
	setI64(s.paraText, pWrapping, wrapWrap)
	setF64(s.paraText, pCLeft, pwGap)
	setF64(s.paraText, pCTop, pwGap)
	setBytes(s.paraText, pText, s.paraBuf)
	addChild(p7, s.paraText)
	setF64(p7, pCLeft, s.pw)
	setF64(p7, pCTop, s.ph*2.0)
	addChild(patches, p7)
	release(p7)

	// 8. Pile
	p8 := makePatchBox(s.pw, s.ph)
	pic, pir := s.pt.columns-1, s.pt.rows-1
	if pic < 1 {
		pic = 1
	}
	if pir < 1 {
		pir = 1
	}
	s.pileCount = pic * pir
	s.pileTiles = make([]uint64, s.pileCount)
	for i := 0; i < s.pileCount; i++ {
		t := makeTile(sw, chw, chh, s.pt.height, 0, sw.pileTrans[i%8], i, false)
		setF64(t.border, pCLeft, pwGap+float64(i%pic)*(s.pt.width+pwGap))
		setF64(t.border, pCTop, pwGap+float64(i/pic)*(s.pt.height+pwGap))
		addChild(p8, t.border)
		s.pileTiles[i] = t.border
	}
	s.pileOpaque = 0
	setHandle(s.pileTiles[0], pBg, sw.pileOpaque)
	setF64(p8, pCLeft, s.pw*2.0)
	setF64(p8, pCTop, s.ph*2.0)
	addChild(patches, p8)
	release(p8)

	// 9. Chat pane
	gpx := make([]byte, 32*32*4)
	for f := 0; f < 8; f++ {
		fillGifFrameRGBA(f, gpx)
		s.chatGifBmps[f], _ = abiimages.BitmapFromPixels(32, 32, ferroPixelRGBA8888, ferroAlphaOpaque, 128, unsafe.Pointer(&gpx[0]), int64(len(gpx)))
	}
	s.chatListStack = mustCreate(tStack)
	setThickness(s.chatListStack, pMargin, 8, 8, 8, 0)
	btnLbl := [3]string{"Apply", "Show diff", "Dismiss"}
	for i := 0; i < chatTurnLen; i++ {
		cs := &s.chatSlots[i]
		cs.kind, cs.lastTurn, cs.lastChars = chatBlockKind(i), -1, 999999
		switch cs.kind {
		case chatKindUser:
			tb := makeText(chatText, sw.white, false)
			setStr(tb, pText, chatTexts[i])
			setF64(tb, pLineHeight, chatText*1.4)
			setI64(tb, pWrapping, wrapWrap)
			b := mustCreate(tBorder)
			setHandle(b, pBg, sw.chatUser)
			setCorner(b, 10.0)
			setThickness(b, pPadding, 10, 6, 10, 6)
			setI64(b, pHAlign, hAlignRight)
			setThickness(b, pMargin, 0, 0, 0, 8)
			addChild(b, tb)
			cs.root, cs.textObj = b, tb
		case chatKindHeading, chatKindParagraph:
			sz := chatText
			if cs.kind == chatKindHeading {
				sz = chatHeadingText
			}
			tb := makeText(sz, sw.white, cs.kind == chatKindHeading)
			setF64(tb, pLineHeight, sz*1.4)
			setI64(tb, pWrapping, wrapWrap)
			setThickness(tb, pMargin, 0, 0, 0, 8)
			cs.root, cs.textObj = tb, tb
		case chatKindCode:
			tb := makeText(chatCodeText, sw.white, false)
			setF64(tb, pLineHeight, chatCodeText*1.4)
			setI64(tb, pWrapping, wrapWrap)
			b := mustCreate(tBorder)
			setHandle(b, pBg, sw.chatPanel)
			setCorner(b, 6.0)
			setThickness(b, pPadding, 8, 8, 8, 8)
			setThickness(b, pMargin, 0, 0, 0, 8)
			addChild(b, tb)
			cs.root, cs.textObj = b, tb
		case chatKindGif:
			img := mustCreate(tImage)
			setF64(img, pWidth, chatGifSize)
			setF64(img, pHeight, chatGifSize)
			setHandle(img, pSource, s.chatGifBmps[0])
			setThickness(img, pMargin, 0, 0, 0, 8)
			cs.root, cs.gifObj = img, img
		case chatKindButtons:
			row := mustCreate(tStack)
			setI64(row, pOrient, orientHorizontal)
			setF64(row, pSpacing, 6.0)
			setThickness(row, pMargin, 0, 0, 0, 8)
			for k := 0; k < 3; k++ {
				btn := mustCreate(tButton)
				setStr(btn, pContent, btnLbl[k])
				addChild(row, btn)
				release(btn)
			}
			cs.root = row
		default:
			st := mustCreate(tStack)
			setThickness(st, pMargin, 0, 0, 0, 8)
			for r := 0; r < 6; r++ {
				line := mustCreate(tGrid)
				setStr(line, pColDefs, "*,*,*,*")
				for c := 0; c < 4; c++ {
					cell := makeText(chatCodeText, sw.white, r == 0)
					setStr(cell, pText, tableCells[r][c])
					setF64(cell, pLineHeight, chatCodeText*1.4)
					setI64(cell, pGridCol, int64(c))
					addChild(line, cell)
					release(cell)
				}
				b := mustCreate(tBorder)
				if r == 0 || (r%2) == 1 {
					setHandle(b, pBg, sw.chatPanel)
				}
				setThickness(b, pPadding, 6, 3, 6, 3)
				addChild(b, line)
				release(line)
				cs.tableRows[r] = b
			}
			cs.root = st
		}
	}
	s.chatScroller = mustCreate(tScroller)
	setI64(s.chatScroller, pVScroll, scrollHidden)
	setI64(s.chatScroller, pHScroll, scrollDisabled)
	addChild(s.chatScroller, s.chatListStack)

	s.chatSpinnerTilt = mustCreate(tRotate)
	sp := mustCreate(tBorder)
	setF64(sp, pWidth, chatSpinnerSize)
	setF64(sp, pHeight, chatSpinnerSize)
	setCorner(sp, chatSpinnerSize*0.5)
	setHandle(sp, pBorderBrush, sw.palette[5])
	setThickness(sp, pBorderThick, 2.5, 2.5, 2.5, 2.5)
	setHandle(sp, pRTransform, s.chatSpinnerTilt)
	s.chatStatusTb = makeText(chatText, sw.white, false)
	setF64(s.chatStatusTb, pLineHeight, chatText*1.4)
	sline := mustCreate(tStack)
	setI64(sline, pOrient, orientHorizontal)
	setF64(sline, pSpacing, 6.0)
	setThickness(sline, pMargin, 8, 0, 8, 0)
	setI64(sline, pVAlign, vAlignCenter)
	addChild(sline, sp)
	addChild(sline, s.chatStatusTb)
	release(sp)
	sbar := mustCreate(tBorder)
	setHandle(sbar, pBg, sw.chatPanel)
	setI64(sbar, pGridRow, 1)
	addChild(sbar, sline)
	release(sline)
	croot := mustCreate(tGrid)
	setF64(croot, pWidth, chatWidth)
	setHandle(croot, pBg, sw.chatBg)
	setStr(croot, pRowDefs, "*,28")
	setI64(croot, pGridCol, 1)
	addChild(croot, s.chatScroller)
	addChild(croot, sbar)
	release(sbar)

	body := mustCreate(tGrid)
	setStr(body, pColDefs, "*,320")
	setI64(body, pGridRow, 2)
	addChild(body, patches)
	addChild(body, croot)
	release(patches)
	release(croot)

	s.root = mustCreate(tGrid)
	setHandle(s.root, pBg, sw.wallBg)
	setStr(s.root, pRowDefs, "56,24,*")
	top := makeTopBar(sw, "Patchwork")
	addChild(s.root, top)
	addChild(s.root, s.clock)
	addChild(s.root, body)
	release(top)
	release(body)

	if useSignals {
		s.sigClock, _ = s.sigTbl.CreateText("")
		s.sigSpin, _ = s.sigTbl.CreateF64(0)
		_, _ = s.sigClock.Bind(rawHandle(s.clock), pText)
		_, _ = s.sigSpin.Bind(rawHandle(s.chatSpinnerTilt), pAngle)
	}
	patchworkOnFrame(s, sw, 0)
	return s
}

type overTimeStats struct {
	meanMs, p50Ms, p95Ms, p99Ms, maxMs, worstWindowMs, driftRatio, spikePct float64
	spikeCount                                                              uint64
}

func computeOvertime(samples []float64) overTimeStats {
	n := len(samples)
	if n <= 0 {
		return overTimeStats{driftRatio: 1.0}
	}
	sorted := make([]float64, n)
	copy(sorted, samples)
	sort.Float64s(sorted)
	total := 0.0
	for _, x := range samples {
		total += x
	}
	i95 := int(math.Ceil(float64(n-1) * 0.95))
	i99 := int(math.Ceil(float64(n-1) * 0.99))
	if i95 >= n {
		i95 = n - 1
	}
	if i99 >= n {
		i99 = n - 1
	}
	st := overTimeStats{meanMs: total / float64(n), p50Ms: sorted[n/2], p95Ms: sorted[i95], p99Ms: sorted[i99], maxMs: sorted[n-1]}
	win := rollingWindow
	if n < win {
		win = n
	}
	wsum := 0.0
	for i := 0; i < win; i++ {
		wsum += samples[i]
	}
	worst := wsum / float64(win)
	for i := win; i < n; i++ {
		wsum += samples[i] - samples[i-win]
		if m := wsum / float64(win); m > worst {
			worst = m
		}
	}
	st.worstWindowMs = worst
	q := n / 4
	if q < 1 {
		q = 1
	}
	esum, lsum := 0.0, 0.0
	for i := 0; i < q; i++ {
		esum += samples[i]
		lsum += samples[n-q+i]
	}
	early, late := esum/float64(q), lsum/float64(q)
	if early > 1e-6 {
		st.driftRatio = late / early
	} else {
		st.driftRatio = 1.0
	}
	thresh := math.Max(st.p50Ms*2.0, st.p50Ms+4.0)
	var spikes uint64
	for _, x := range samples {
		if x > thresh {
			spikes++
		}
	}
	st.spikeCount = spikes
	st.spikePct = float64(spikes) * 100.0 / float64(n)
	return st
}

func envInt(k string, def int) int {
	if v, err := strconv.Atoi(os.Getenv(k)); err == nil {
		return v
	}
	return def
}
func envF64(k string, def float64) float64 {
	if v, err := strconv.ParseFloat(os.Getenv(k), 64); err == nil {
		return v
	}
	return def
}

func main() {
	scenario := os.Getenv("PERF_SCENARIO")
	if scenario == "" {
		scenario = "gauntlet"
	}
	defTier := 16
	if scenario == "wall" {
		defTier = 20
	} else if scenario == "patchwork" {
		defTier = 17
	}
	tier := envInt("PERF_TIER", defTier)
	mode := os.Getenv("PERF_MODE")
	if mode == "" {
		mode = "direct"
	}
	useSignals := mode == "signals"
	warmup := envInt("GATE_WARMUP", 60)
	frames := envInt("GATE_FRAMES", 240)
	scale := envF64("GATE_SCALE", 2.0)
	capturePath := os.Getenv("PERF_CAPTURE_PATH")

	rc, err := abiheadless.HeadlessInit(0, 0)
	checkSt(rc, err, "headless_init")
	initIDs()
	sw := makeSwatches()
	cls := registerClasses()

	window := mustCreate(tWindow)
	tSetup0 := time.Now()
	mutS := make([]float64, frames)
	engS := make([]float64, frames)
	wallS := make([]float64, frames)
	var renderedBefore, renderedAfter int64
	var setupMs float64

	switch scenario {
	case "wall":
		scr := buildWall(&sw, tier, useSignals)
		setHandle(window, pContent, scr.root)
		rc, err = abicore.Show(window)
		checkSt(rc, err, "show")
		rc, err = abiheadless.HeadlessResize(window, winWidth, winHeight, scale)
		checkSt(rc, err, "resize")
		_, _ = abiheadless.HeadlessRender(window)
		setupMs = float64(time.Since(tSetup0).Nanoseconds()) / 1e6
		for k := 1; k <= warmup; k++ {
			wallOnFrame(scr, k)
			_, _ = abiheadless.HeadlessRender(window)
		}
		renderedBefore, _ = abiheadless.HeadlessRender(window)
		for i := 0; i < frames; i++ {
			t0 := time.Now()
			wallOnFrame(scr, warmup+1+i)
			t1 := time.Now()
			renderedAfter, _ = abiheadless.HeadlessRender(window)
			t2 := time.Now()
			mutS[i] = float64(t1.Sub(t0).Nanoseconds()) / 1e6
			engS[i] = float64(t2.Sub(t1).Nanoseconds()) / 1e6
			wallS[i] = float64(t2.Sub(t0).Nanoseconds()) / 1e6
		}
	case "patchwork":
		scr := buildPatchwork(&sw, cls, tier, useSignals)
		setHandle(window, pContent, scr.root)
		rc, err = abicore.Show(window)
		checkSt(rc, err, "show")
		rc, err = abiheadless.HeadlessResize(window, winWidth, winHeight, scale)
		checkSt(rc, err, "resize")
		_, _ = abiheadless.HeadlessRender(window)
		setupMs = float64(time.Since(tSetup0).Nanoseconds()) / 1e6
		for k := 1; k <= warmup; k++ {
			patchworkOnFrame(scr, &sw, k)
			_, _ = abiheadless.HeadlessRender(window)
		}
		renderedBefore, _ = abiheadless.HeadlessRender(window)
		for i := 0; i < frames; i++ {
			t0 := time.Now()
			patchworkOnFrame(scr, &sw, warmup+1+i)
			t1 := time.Now()
			renderedAfter, _ = abiheadless.HeadlessRender(window)
			t2 := time.Now()
			mutS[i] = float64(t1.Sub(t0).Nanoseconds()) / 1e6
			engS[i] = float64(t2.Sub(t1).Nanoseconds()) / 1e6
			wallS[i] = float64(t2.Sub(t0).Nanoseconds()) / 1e6
		}
	default:
		scr := buildGauntlet(&sw, cls, tier, scale, useSignals)
		setHandle(window, pContent, scr.root)
		rc, err = abicore.Show(window)
		checkSt(rc, err, "show")
		rc, err = abiheadless.HeadlessResize(window, winWidth, winHeight, scale)
		checkSt(rc, err, "resize")
		_, _ = abiheadless.HeadlessRender(window)
		setupMs = float64(time.Since(tSetup0).Nanoseconds()) / 1e6
		for k := 1; k <= warmup; k++ {
			gauntletOnFrame(scr, &sw, int32(k))
			_, _ = abiheadless.HeadlessRender(window)
		}
		renderedBefore, _ = abiheadless.HeadlessRender(window)
		for i := 0; i < frames; i++ {
			t0 := time.Now()
			gauntletOnFrame(scr, &sw, int32(warmup+1+i))
			t1 := time.Now()
			renderedAfter, _ = abiheadless.HeadlessRender(window)
			t2 := time.Now()
			mutS[i] = float64(t1.Sub(t0).Nanoseconds()) / 1e6
			engS[i] = float64(t2.Sub(t1).Nanoseconds()) / 1e6
			wallS[i] = float64(t2.Sub(t0).Nanoseconds()) / 1e6
		}
	}

	if capturePath != "" {
		rc, err = abiheadless.HeadlessPngWrite(window, unsafe.Pointer(unsafe.StringData(capturePath)), int64(len(capturePath)))
		checkSt(rc, err, "png")
	}

	liveHandles, _ := abilifetimes.HandleCount()
	ms := computeOvertime(mutS)
	es := computeOvertime(engS)
	ws := computeOvertime(wallS)
	fps := 0.0
	if ws.meanMs > 1e-6 {
		fps = 1000.0 / ws.meanMs
	}
	bench := fmt.Sprintf("%s/%d", scenario, tier)
	fmt.Printf("GO_GATE {\"bench\":\"%s\",\"mode\":\"%s\",\"frames\":%d,\"warmup\":%d,\"scale\":%.1f,"+
		"\"setup_ms\":%.2f,\"mutate_ms_per_frame\":%.4f,\"engine_ms_per_frame\":%.4f,"+
		"\"wall_ms_per_frame\":%.4f,\"fps\":%.1f,\"rendered\":%d,\"live_handles\":%d,"+
		"\"wall_p50_ms\":%.4f,\"wall_p95_ms\":%.4f,\"wall_p99_ms\":%.4f,\"wall_max_ms\":%.4f,"+
		"\"mutate_p95_ms\":%.4f,\"engine_p95_ms\":%.4f,\"worst_window_ms\":%.4f,"+
		"\"drift_ratio\":%.4f,\"spike_count\":%d,\"spike_pct\":%.2f}\n",
		bench, mode, frames, warmup, scale, setupMs, ms.meanMs, es.meanMs, ws.meanMs, fps,
		renderedAfter-renderedBefore, liveHandles, ws.p50Ms, ws.p95Ms, ws.p99Ms, ws.maxMs,
		ms.p95Ms, es.p95Ms, ws.worstWindowMs, ws.driftRatio, ws.spikeCount, ws.spikePct)
	fmt.Printf("%s (%s, %dx%d): setup=%.2fms | mutate=%.4fms + engine=%.4fms = wall=%.4fms (%.1f fps) | "+
		"p50=%.4fms p95=%.4fms p99=%.4fms max=%.4fms worst16=%.4fms drift=%.4fx spikes=%.2f%% | handles=%d\n",
		bench, mode, int(winWidth*scale), int(winHeight*scale), setupMs, ms.meanMs, es.meanMs, ws.meanMs, fps,
		ws.p50Ms, ws.p95Ms, ws.p99Ms, ws.maxMs, ws.worstWindowMs, ws.driftRatio, ws.spikePct, liveHandles)
	release(window)
}
