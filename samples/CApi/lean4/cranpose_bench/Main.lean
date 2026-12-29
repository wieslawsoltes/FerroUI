import FerroUI
import FerroUI.Abi.Constants
import FerroUI.Abi.Headless
import FerroUI.Abi.Controls
import FerroUI.Abi.Drawing
import FerroUI.Abi.Images
import FerroUI.Abi.Values
import FerroUI.Abi.Lifetimes

open FerroUI

/-!
  # FerroUI Lean 4.36 Cranpose Benchmark Suite (Issue #2559, Epic #2549)

  Full 1:1 parity with `samples/CApi/cranpose_bench/main.c`:
  - Still Wall (`wall/14`, `wall/20`)
  - Gauntlet (`gauntlet/8`, `gauntlet/16`: 100% viewport fill, `CharacterEllipsis`,
    `StackedLayers` inside `content > area`, custom `Bar` and `Sparkline` controls)
  - Patchwork + Chat (`patchwork/12`, `patchwork/17`: O(1) `panelMoveChild`,
    C11-accelerated `FrameEncoder` `ScrollPatch`, 6×4 `TableBlock`, 512-pt
    `StreamGeometry` `Charts`, zero-copy `ByteArray` `Paragraph`)
  in both `direct` and shared-memory `signals` modes.
-/

private def WIN_WIDTH : Float := 1280.0
private def WIN_HEIGHT : Float := 820.0
private def ROLLING_WINDOW : Nat := 16
private def POST_COUNT : Nat := 5000
private def BAR_COUNT : Nat := 24
private def CARD_ROWS_PER_CLUSTER : Nat := 5
private def AVATAR_COUNT : Nat := 8
private def AVATAR_SIZE : Nat := 64
private def SPARK_POINTS : Nat := 48
private def LAYER_COLUMNS : Nat := 8

private def WALL_GAP : Float := 1.0
private def WALL_CLOCK_HEIGHT : Float := 24.0
private def WALL_CLOCK_TEXT : Float := 14.0
private def WALL_CORNER : Float := 2.0
private def WALL_CURSOR_WIDTH : Float := 2.0
private def WALL_BACKGROUND_ARGB : Int64 := 0xFF0F1220
private def WALL_WIDTH : Float := 1280.0
private def WALL_HEIGHT : Float := 740.0

private def PW_GAP : Float := 1.0
private def PW_PATCH_COLUMNS : Nat := 3
private def PW_PATCH_ROWS : Nat := 3
private def PW_JUMP : Nat := 37
private def PW_CHART_POINTS : Nat := 512
private def PW_CHART_STROKE : Float := 1.0
private def PW_CARD_FRAMES : Nat := 32
private def PW_DEPTH : Nat := 12
private def PW_PILE_OPAQUE_ARGB : Int64 := 0xFF000000

private def CHAT_WIDTH : Float := 320.0
private def CHAT_TOKENS_PER_FRAME : Nat := 4
private def CHAT_TOKEN_CHARS : Nat := 6
private def CHAT_GIF_HOLD : Nat := 2
private def CHAT_SPINNER_SIZE : Float := 16.0
private def CHAT_SPIN_DEGREES : Float := 12.0
private def CHAT_GIF_SIZE : Float := 64.0
private def CHAT_TEXT : Float := 12.0
private def CHAT_HEADING_TEXT : Float := 14.0
private def CHAT_CODE_TEXT : Float := 11.0
private def CHAT_BG_ARGB : Int64 := 0xFF14182B
private def CHAT_USER_ARGB : Int64 := 0xFF2B3A67
private def CHAT_PANEL_ARGB : Int64 := 0xFF0B0E1A
private def CHAT_TURN_LEN : Nat := 15
private def GAUNTLET_SCROLL_PER_FRAME : Float := 3.0

-- Canonical FerroUI enum values
private def ORIENT_HORIZONTAL : Int64 := 0
private def WRAP_WRAP : Int64 := 1
private def HALIGN_LEFT : Int64 := 1
private def HALIGN_CENTER : Int64 := 2
private def HALIGN_RIGHT : Int64 := 3
private def VALIGN_TOP : Int64 := 1
private def VALIGN_CENTER : Int64 := 2
private def SCROLL_DISABLED : Int64 := 0
private def SCROLL_HIDDEN : Int64 := 2
private def STRETCH_UNIFORM_TO_FILL : Int64 := 3

private def FERRO_BASE_CONTROL : Int32 := 1
private def FERRO_SIGNAL_I64 : Int32 := 1
private def FERRO_PROP_AFFECTS_RENDER : Int64 := 4
private def FERRO_FILL_NONZERO : Int32 := 1
private def FERRO_PIXEL_RGBA8888 : Int32 := 2
private def FERRO_ALPHA_OPAQUE : Int32 := 2

private def CHAT_KIND_USER : Nat := 0
private def CHAT_KIND_HEADING : Nat := 1
private def CHAT_KIND_PARAGRAPH : Nat := 2
private def CHAT_KIND_CODE : Nat := 3
private def CHAT_KIND_TABLE : Nat := 4
private def CHAT_KIND_GIF : Nat := 5
private def CHAT_KIND_BUTTONS : Nat := 6

private def PALETTE_ARGB : Array Int64 :=
  #[0xFFEF4444, 0xFFF97316, 0xFFEAB308, 0xFF22C55E, 0xFF14B8A6, 0xFF3B82F6, 0xFF8B5CF6, 0xFFEC4899]
private def PALETTE_HEX : Array String :=
  #["#FFEF4444", "#FFF97316", "#FFEAB308", "#FF22C55E", "#FF14B8A6", "#FF3B82F6", "#FF8B5CF6", "#FFEC4899"]
private def CHIP_BG_ARGB : Array Int64 :=
  #[0xFFFEE2E2, 0xFFFFEDD5, 0xFFFEF9C3, 0xFFDCFCE7, 0xFFCCFBF1, 0xFFDBEAFE, 0xFFEDE9FE, 0xFFFCE7F3]
private def CHIP_BG_HEX : Array String :=
  #["#FFFEE2E2", "#FFFFEDD5", "#FFFEF9C3", "#FFDCFCE7", "#FFCCFBF1", "#FFDBEAFE", "#FFEDE9FE", "#FFFCE7F3"]
private def GRADIENT_END_ARGB : Array Int64 :=
  #[0xFF7F1D1D, 0xFF7C2D12, 0xFF713F12, 0xFF14532D, 0xFF134E4A, 0xFF1E3A8A, 0xFF4C1D95, 0xFF831843]
private def PILE_TRANS_ARGB : Array Int64 :=
  #[0x99EF4444, 0x99F97316, 0x99EAB308, 0x9922C55E, 0x9914B8A6, 0x993B82F6, 0x998B5CF6, 0x99EC4899]
private def SPARK_TOP_ARGB : Array Int64 :=
  #[0x40EF4444, 0x40F97316, 0x40EAB308, 0x4022C55E, 0x4014B8A6, 0x403B82F6, 0x408B5CF6, 0x40EC4899]
private def SPARK_BOT_ARGB : Array Int64 :=
  #[0x00EF4444, 0x00F97316, 0x00EAB308, 0x0022C55E, 0x0014B8A6, 0x003B82F6, 0x008B5CF6, 0x00EC4899]
private def LEVEL_BG_ARGB : Array Int64 := #[0xFFF1F5F9, 0xFFE2E8F0]

private def WORDS : Array String := #[
  "lorem", "ipsum", "dolor", "sit", "amet", "consectetur", "adipiscing", "elit",
  "sed", "do", "eiusmod", "tempor", "incididunt", "ut", "labore", "et", "dolore",
  "magna", "aliqua", "enim", "ad", "minim", "veniam", "quis", "nostrud",
  "exercitation", "ullamco", "laboris", "nisi", "aliquip", "ex", "ea", "commodo",
  "consequat", "duis", "aute", "irure", "in", "reprehenderit", "voluptate",
  "velit", "esse", "cillum", "fugiat", "nulla", "pariatur"
]
private def FIRST_NAMES : Array String := #[
  "Ada", "Linus", "Grace", "Alan", "Barbara", "Dennis", "Ken", "Margaret",
  "Edsger", "Donald", "Frances", "John", "Radia", "Tim", "Guido", "Bjarne"
]
private def LAST_NAMES : Array String := #[
  "Lovelace", "Torvalds", "Hopper", "Turing", "Liskov", "Ritchie", "Thompson", "Hamilton",
  "Dijkstra", "Knuth", "Allen", "McCarthy", "Perlman", "Berners", "Rossum", "Stroustrup"
]
private def TAGS : Array String := #[
  "#rust", "#kotlin", "#compose", "#android", "#gpu", "#layout",
  "#text", "#perf", "#wgpu", "#skia", "#ui", "#mobile"
]
private def CHAT_TEXTS : Array String := #[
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
  "Waiting for your answer."
]
private def TABLE_CELLS : Array (Array String) := #[
  #["Pass", "Before", "After", "Change"],
  #["Compose", "1.92 ms", "0.31 ms", "-84%"],
  #["Measure", "4.70 ms", "0.22 ms", "-95%"],
  #["Place", "1.18 ms", "0.09 ms", "-92%"],
  #["Draw", "2.46 ms", "2.41 ms", "-2%"],
  #["Frame", "10.26 ms", "3.03 ms", "-70%"]
]
private def CHAT_DOING : Array String :=
  #["Reading", "Writing", "Writing", "Writing code", "Filling the table", "Drawing", "Waiting"]

private def WALL_W : Array Float :=
  #[64.0, 54.0, 46.0, 40.0, 34.0, 30.0, 26.0, 22.0, 19.0, 16.0, 14.0, 12.0, 10.0, 8.0, 7.0, 6.0, 5.0, 5.0, 4.0, 3.0]
private def WALL_H : Array Float :=
  #[40.0, 34.0, 29.0, 25.0, 21.0, 18.0, 16.0, 14.0, 12.0, 10.0, 9.0, 8.0, 7.0, 6.0, 5.0, 4.0, 4.0, 3.0, 3.0, 3.0]

private structure GauntletTier where
  cols : Nat
  scale : Float
  tickers : Nat
  depth : Nat
  layers : Nat
  layerRows : Nat
  deriving Inhabited

private def GAUNTLET_TIERS : Array GauntletTier := #[
  ⟨1, 1.00, 8, 6, 1, 2⟩, ⟨2, 0.85, 12, 8, 1, 2⟩, ⟨2, 0.70, 16, 10, 2, 3⟩, ⟨3, 0.60, 20, 12, 2, 3⟩,
  ⟨3, 0.50, 28, 14, 2, 4⟩, ⟨4, 0.45, 36, 16, 3, 4⟩, ⟨4, 0.40, 44, 20, 3, 5⟩, ⟨5, 0.35, 56, 24, 3, 5⟩,
  ⟨6, 0.30, 72, 28, 4, 6⟩, ⟨7, 0.27, 96, 32, 4, 6⟩, ⟨8, 0.25, 120, 40, 4, 7⟩, ⟨10, 0.20, 160, 48, 5, 7⟩,
  ⟨12, 0.18, 200, 56, 5, 8⟩, ⟨14, 0.16, 240, 64, 5, 8⟩, ⟨16, 0.14, 300, 72, 6, 9⟩, ⟨20, 0.12, 400, 80, 6, 10⟩
]

-- Formatting helpers
private def padZero (n width : Nat) : String :=
  let s := toString n
  if s.length >= width then s
  else String.ofList (List.replicate (width - s.length) '0') ++ s

private def fmtFixed (v : Float) (dec : Nat) : String :=
  let neg := v < 0.0
  let av := if neg then -v else v
  let mult : Nat := Nat.pow 10 dec
  let scaled := (av * mult.toFloat + 0.5).toUInt64.toNat
  let ip := scaled / mult
  let fp := scaled % mult
  let pfx := if neg && scaled > 0 then "-" else ""
  if dec == 0 then s!"{pfx}{ip}"
  else s!"{pfx}{ip}.{padZero fp dec}"

private def fmt4 (v : Float) : String :=
  let s := fmtFixed v 2
  -- Trim trailing zeros after decimal point for clean markup strings
  let rec trimTrailing (cs : List Char) : List Char :=
    match cs with
    | '0' :: rest => trimTrailing rest
    | '.' :: rest => rest
    | other => other
  if s.contains '.' then
    String.ofList (trimTrailing s.toList.reverse).reverse
  else s

private def tdiv (a b : Int) : Int :=
  if a >= 0 then a / b else -((-a) / b)

private def triangle (v period : Nat) : Int :=
  let pos : Int := Int.ofNat (v % period)
  let half : Int := Int.ofNat (period / 2)
  let d := pos - half
  half - (if d < 0 then -d else d)

private def tickerCents (baseC swingC step phase frame : Nat) : Int :=
  let wave := triangle (frame * step + phase) 2000
  Int.ofNat baseC + tdiv (Int.ofNat swingC * (wave - 500)) 500

private def tickerShare (baseC swingC step phase frame : Nat) : Float :=
  let cents := tickerCents baseC swingC step phase frame
  let num : Float := Float.ofInt (cents - Int.ofNat baseC + Int.ofNat swingC)
  let raw := num / (2.0 * swingC.toFloat)
  if raw < 0.0 then 0.0 else if raw > 1.0 then 1.0 else raw

private def wallLabel (idx : Nat) : String :=
  padZero idx 5

private def wallValue (idx : Nat) : String :=
  let h : UInt32 := idx.toUInt32 * 2654435761
  let v := (h >>> 22).toNat % 1000
  padZero v 3

-- Cached Type & Property IDs
private structure Ids where
  tWindow : Int64
  tGrid : Int64
  tStack : Int64
  tBorder : Int64
  tCanvas : Int64
  tPanel : Int64
  tWrap : Int64
  tText : Int64
  tImage : Int64
  tButton : Int64
  tScroller : Int64
  tBrush : Int64
  tTranslate : Int64
  tRotate : Int64
  pContent : Int64
  pBg : Int64
  pFg : Int64
  pText : Int64
  pFontSize : Int64
  pFontWeight : Int64
  pLineHeight : Int64
  pMaxLines : Int64
  pWrapping : Int64
  pTrimming : Int64
  pWidth : Int64
  pHeight : Int64
  pMargin : Int64
  pPadding : Int64
  pCorner : Int64
  pBorderBrush : Int64
  pBorderThick : Int64
  pBoxShadow : Int64
  pClip : Int64
  pOpacity : Int64
  pVisible : Int64
  pOrient : Int64
  pSpacing : Int64
  pItemSp : Int64
  pLineSp : Int64
  pHalign : Int64
  pValign : Int64
  pGridRow : Int64
  pGridCol : Int64
  pRowDefs : Int64
  pColDefs : Int64
  pCleft : Int64
  pCtop : Int64
  pZindex : Int64
  pRtransform : Int64
  pX : Int64
  pY : Int64
  pAngle : Int64
  pColor : Int64
  pSource : Int64
  pStretch : Int64
  pVscroll : Int64
  pHscroll : Int64
  pOffset : Int64
  deriving Inhabited

private def loadIds : IO Ids := do
  pure {
    tWindow := ← Abi.typeId "Window", tGrid := ← Abi.typeId "Grid",
    tStack := ← Abi.typeId "StackPanel", tBorder := ← Abi.typeId "Border",
    tCanvas := ← Abi.typeId "Canvas", tPanel := ← Abi.typeId "Panel",
    tWrap := ← Abi.typeId "WrapPanel", tText := ← Abi.typeId "TextBlock",
    tImage := ← Abi.typeId "Image", tButton := ← Abi.typeId "Button",
    tScroller := ← Abi.typeId "ScrollViewer", tBrush := ← Abi.typeId "SolidColorBrush",
    tTranslate := ← Abi.typeId "TranslateTransform", tRotate := ← Abi.typeId "RotateTransform",
    pContent := ← Abi.propertyId "Content", pBg := ← Abi.propertyId "Background",
    pFg := ← Abi.propertyId "Foreground", pText := ← Abi.propertyId "Text",
    pFontSize := ← Abi.propertyId "FontSize", pFontWeight := ← Abi.propertyId "FontWeight",
    pLineHeight := ← Abi.propertyId "LineHeight", pMaxLines := ← Abi.propertyId "MaxLines",
    pWrapping := ← Abi.propertyId "TextWrapping", pTrimming := ← Abi.propertyId "TextTrimming",
    pWidth := ← Abi.propertyId "Width", pHeight := ← Abi.propertyId "Height",
    pMargin := ← Abi.propertyId "Margin", pPadding := ← Abi.propertyId "Padding",
    pCorner := ← Abi.propertyId "CornerRadius", pBorderBrush := ← Abi.propertyId "BorderBrush",
    pBorderThick := ← Abi.propertyId "BorderThickness", pBoxShadow := ← Abi.propertyId "BoxShadow",
    pClip := ← Abi.propertyId "ClipToBounds", pOpacity := ← Abi.propertyId "Opacity",
    pVisible := ← Abi.propertyId "IsVisible", pOrient := ← Abi.propertyId "Orientation",
    pSpacing := ← Abi.propertyId "Spacing", pItemSp := ← Abi.propertyId "ItemSpacing",
    pLineSp := ← Abi.propertyId "LineSpacing", pHalign := ← Abi.propertyId "HorizontalAlignment",
    pValign := ← Abi.propertyId "VerticalAlignment", pGridRow := ← Abi.propertyId "Grid.Row",
    pGridCol := ← Abi.propertyId "Grid.Column", pRowDefs := ← Abi.propertyId "RowDefinitions",
    pColDefs := ← Abi.propertyId "ColumnDefinitions", pCleft := ← Abi.propertyId "Canvas.Left",
    pCtop := ← Abi.propertyId "Canvas.Top", pZindex := ← Abi.propertyId "ZIndex",
    pRtransform := ← Abi.propertyId "RenderTransform", pX := ← Abi.propertyId "X",
    pY := ← Abi.propertyId "Y", pAngle := ← Abi.propertyId "Angle",
    pColor := ← Abi.propertyId "Color", pSource := ← Abi.propertyId "Source",
    pStretch := ← Abi.propertyId "Stretch", pVscroll := ← Abi.propertyId "VerticalScrollBarVisibility",
    pHscroll := ← Abi.propertyId "HorizontalScrollBarVisibility", pOffset := ← Abi.propertyId "Offset"
  }

@[inline] private def setThickness (h : Handle) (p : Int64) (l t r b : Float) : IO Unit := do
  Abi.check (← Abi.setValue h p { kind := Abi.Constants.FERRO_VALUE_THICKNESS, a := l, b := t, c := r, d := b })

@[inline] private def setCorner (ids : Ids) (h : Handle) (r : Float) : IO Unit :=
  setThickness h ids.pCorner r r r r

private def makeBrush (ids : Ids) (argb : Int64) : IO Handle := do
  let b ← Abi.create ids.tBrush
  Abi.check (← Abi.setValue b ids.pColor { kind := Abi.Constants.FERRO_VALUE_COLOR, i64Val := argb })
  pure b

private structure Swatches where
  white : Handle
  black : Handle
  ink : Handle
  body : Handle
  muted : Handle
  hairline : Handle
  up : Handle
  down : Handle
  surface : Handle
  topBar : Handle
  subtitle : Handle
  wallBg : Handle
  layerBg : Handle
  nestedBg : Handle
  pileOpaque : Handle
  chatBg : Handle
  chatUser : Handle
  chatPanel : Handle
  drawHairline : Int64
  palette : Array Handle
  chipBg : Array Handle
  gradientEnd : Array Handle
  pileTrans : Array Handle
  drawPalette : Array Int64
  drawChartPens : Array Int64
  levelBg : Array Handle
  deriving Inhabited

private def makeSwatches (ids : Ids) : IO Swatches := do
  let mut pal := #[]; let mut chip := #[]; let mut gend := #[]
  let mut ptrans := #[]; let mut dpal := #[]; let mut dpens := #[]
  for i in [:8] do
    pal := pal.push (← makeBrush ids PALETTE_ARGB[i]!)
    chip := chip.push (← makeBrush ids CHIP_BG_ARGB[i]!)
    gend := gend.push (← makeBrush ids GRADIENT_END_ARGB[i]!)
    ptrans := ptrans.push (← makeBrush ids PILE_TRANS_ARGB[i]!)
    dpal := dpal.push (← Abi.drawBrush PALETTE_ARGB[i]!)
    dpens := dpens.push (← Abi.drawPen PALETTE_ARGB[i]! PW_CHART_STROKE)
  pure {
    white := ← makeBrush ids 0xFFFFFFFF, black := ← makeBrush ids 0xFF000000,
    ink := ← makeBrush ids 0xFF0F172A, body := ← makeBrush ids 0xFF334155,
    muted := ← makeBrush ids 0xFF64748B, hairline := ← makeBrush ids 0xFFE2E8F0,
    up := ← makeBrush ids 0xFF15803D, down := ← makeBrush ids 0xFFB91C1C,
    surface := ← makeBrush ids 0xFFF1F5F9, topBar := ← makeBrush ids 0xFF0F172A,
    subtitle := ← makeBrush ids 0xFF94A3B8, wallBg := ← makeBrush ids WALL_BACKGROUND_ARGB,
    layerBg := ← makeBrush ids 0xC01E293B, nestedBg := ← makeBrush ids 0xE6FFFFFF,
    pileOpaque := ← makeBrush ids PW_PILE_OPAQUE_ARGB, chatBg := ← makeBrush ids CHAT_BG_ARGB,
    chatUser := ← makeBrush ids CHAT_USER_ARGB, chatPanel := ← makeBrush ids CHAT_PANEL_ARGB,
    drawHairline := ← Abi.drawBrush 0xFFE2E8F0,
    palette := pal, chipBg := chip, gradientEnd := gend, pileTrans := ptrans,
    drawPalette := dpal, drawChartPens := dpens,
    levelBg := #[← makeBrush ids LEVEL_BG_ARGB[0]!, ← makeBrush ids LEVEL_BG_ARGB[1]!]
  }

-- Deterministic RNG & data generation
private def rngSeed (seed : Nat) : UInt32 :=
  let st : UInt32 := (seed.toUInt32 * 0x9E3779B9) ^^^ 0xA5A5A5A5
  if st == 0 then 1 else st

@[inline] private def rngNext (s : UInt32) : UInt32 :=
  let x := s ^^^ (s <<< 13)
  let x := x ^^^ (x >>> 17)
  x ^^^ (x <<< 5)

private def compactCount (v : Nat) : String :=
  if v >= 1000 then s!"{v / 1000}.{(v % 1000) / 100}k" else toString v

private def capitalizeAscii (s : String) : String :=
  match s.toList with
  | [] => ""
  | c :: cs => String.ofList (c.toUpper :: cs)

private def buildSentence (st : UInt32) (minW maxW : Nat) (dot : Bool) : UInt32 × String :=
  let st1 := rngNext st
  let count := minW + (st1.toNat % (maxW - minW + 1))
  Id.run do
    let mut s := st1
    let mut parts : Array String := Array.mkEmpty count
    for i in [:count] do
      s := rngNext s
      let w := WORDS[s.toNat % 46]!
      parts := parts.push (if i == 0 then capitalizeAscii w else w)
    let joined := " ".intercalate parts.toList
    pure (s, if dot then joined ++ "." else joined)

private structure Post where
  color : Nat
  title : String
  body : String
  sub : String
  tag0 : String
  tc0 : Nat
  tag1 : String
  tc1 : Nat
  tag2 : String
  tc2 : Nat
  s0 : String
  s1 : String
  s2 : String
  deriving Inhabited

private def makePosts : Array Post := Id.run do
  let mut out : Array Post := Array.mkEmpty POST_COUNT
  for i in [:POST_COUNT] do
    let mut s := rngSeed (i + 1)
    s := rngNext s; let fn := FIRST_NAMES[s.toNat % 16]!
    s := rngNext s; let ln := LAST_NAMES[s.toNat % 16]!
    s := rngNext s; s := rngNext s
    s := rngNext s; let color := s.toNat % 8
    let (s', title) := buildSentence s 4 8 false; s := s'
    let (s', body) := buildSentence s 22 38 true; s := s'
    for _ in [:BAR_COUNT] do s := rngNext s
    s := rngNext s; let w0 := s.toNat % 12
    s := rngNext s; let w1 := s.toNat % 12
    s := rngNext s; let w2 := s.toNat % 12
    let sub := s!"by {fn} {ln} . {TAGS[w0]!}"
    s := rngNext s; let s0 := compactCount (s.toNat % 20000)
    s := rngNext s; let s1 := compactCount (s.toNat % 20000)
    s := rngNext s; let s2 := compactCount (s.toNat % 20000)
    s := rngNext s
    out := out.push ⟨color, title, body, sub, TAGS[w0]!, w0 % 8, TAGS[w1]!, w1 % 8, TAGS[w2]!, w2 % 8, s0, s1, s2⟩
  pure out

private structure RawTicker where
  sym : String
  baseC : Nat
  swingC : Nat
  step : Nat
  phase : Nat
  deriving Inhabited

private def makeTickers (count : Nat) : Array RawTicker := Id.run do
  let mut s := rngSeed 31337
  let mut out : Array RawTicker := Array.mkEmpty count
  for _ in [:count] do
    s := rngNext s; let n := 3 + (s.toNat % 2)
    let mut cs : List Char := []
    for _ in [:n] do
      s := rngNext s
      cs := Char.ofNat (65 + s.toNat % 26) :: cs
    let sym := String.ofList cs.reverse
    s := rngNext s; let baseC := 1000 + (s.toNat % 99000)
    s := rngNext s; let swingC := 50 + (s.toNat % 950)
    s := rngNext s; let step := 1 + (s.toNat % 9)
    s := rngNext s; let phase := s.toNat % 2000
    out := out.push ⟨sym, baseC, swingC, step, phase⟩
  pure out

private def makeAvatarBytes (idx : Nat) : ByteArray := Id.run do
  let pal : Array (Nat × Nat × Nat × Nat × Nat × Nat) := #[
    (0xEF, 0x44, 0x44, 0x7F, 0x1D, 0x1D), (0xF9, 0x73, 0x16, 0x7C, 0x2D, 0x12),
    (0xEA, 0xB3, 0x08, 0x71, 0x3F, 0x12), (0x22, 0xC5, 0x5E, 0x14, 0x53, 0x2D),
    (0x14, 0xB8, 0xA6, 0x13, 0x4E, 0x4A), (0x3B, 0x82, 0xF6, 0x1E, 0x3A, 0x8A),
    (0x8B, 0x5C, 0xF6, 0x4C, 0x1D, 0x95), (0xEC, 0x48, 0x99, 0x83, 0x18, 0x43)
  ]
  let (r0, g0, b0, r1, g1, b1) := pal[idx % 8]!
  let mut buf := ByteArray.emptyWithCapacity (AVATAR_SIZE * AVATAR_SIZE * 4)
  let den := AVATAR_SIZE * 2 - 2
  for y in [:AVATAR_SIZE] do
    for x in [:AVATAR_SIZE] do
      let t := ((x + y) * 255) / den
      let inv := 255 - t
      buf := buf.push ((r0 * inv + r1 * t) / 255).toUInt8
      buf := buf.push ((g0 * inv + g1 * t) / 255).toUInt8
      buf := buf.push ((b0 * inv + b1 * t) / 255).toUInt8
      buf := buf.push 255
  pure buf

private def makeGifBytes (f : Nat) : ByteArray := Id.run do
  let size := 32
  let angle := f.toFloat * 6.283185307179586 / 8.0
  let dx := Float.cos angle * 9.0
  let dy := Float.sin angle * 9.0
  let mut buf := ByteArray.emptyWithCapacity (size * size * 4)
  for y in [:size] do
    let py := y.toFloat + 0.5 - 16.0
    for x in [:size] do
      let px := x.toFloat + 0.5 - 16.0
      let dist := Float.sqrt (px * px + py * py)
      let ddx := px - dx; let ddy := py - dy
      let dot := Float.sqrt (ddx * ddx + ddy * ddy)
      if dot <= 4.0 then
        buf := (((buf.push 0x60).push 0xa5).push 0xfa).push 0xff
      else if Float.abs (dist - 9.0) <= 2.0 then
        buf := (((buf.push 0x33).push 0x41).push 0x55).push 0xff
      else
        buf := (((buf.push 0x0f).push 0x17).push 0x2a).push 0xff
  pure buf

-- Custom control pools & callbacks
private structure BarState where
  kind : Nat
  radius : Float
  bgBrush : Int64
  fgBrush : Int64
  baseC : Nat
  swingC : Nat
  step : Nat
  phase : Nat
  card : Nat
  frame : Nat
  deriving Inhabited

private structure SparkState where
  card : Nat
  frame : Nat
  fillBrush : Int64
  strokePen : Int64
  deriving Inhabited

private structure ChartsState where
  geoms : Array Handle
  pens : Array Int64
  deriving Inhabited

private structure CustomClasses where
  barCls : Int64
  barFp : Int64
  sparkCls : Int64
  sparkFp : Int64
  chartsCls : Int64
  barPoolRef : IO.Ref (Array (IO.Ref BarState))
  sparkPoolRef : IO.Ref (Array (IO.Ref SparkState))
  chartsPoolRef : IO.Ref (Array ChartsState)

private def registerClasses : IO CustomClasses := do
  let barPoolRef ← IO.mkRef (#[] : Array (IO.Ref BarState))
  let sparkPoolRef ← IO.mkRef (#[] : Array (IO.Ref SparkState))
  let chartsPoolRef ← IO.mkRef (#[] : Array ChartsState)

  let barCls ← Abi.classRegister "LeanCranposeBar" FERRO_BASE_CONTROL
  let barFp ← Abi.propertyRegister barCls "Frame" FERRO_SIGNAL_I64 0.0 "" FERRO_PROP_AFFECTS_RENDER
  Abi.check (← Abi.classSetRenderCallback barCls fun data obj ctx => do
    let idx := data.toNat
    if idx == 0 then return 0
    let pool ← barPoolRef.get
    let some stRef := pool[idx - 1]? | return 0
    let st ← stRef.get
    let bw ← Abi.layoutBoundsWidth obj
    let bh ← Abi.layoutBoundsHeight obj
    if bw <= 0.0 || bh <= 0.0 then return 0
    let share :=
      if st.kind == 0 then tickerShare st.baseC st.swingC st.step st.phase st.frame
      else ((st.frame * 3 + st.card * 37) % 1000).toFloat / 1000.0
    let r := st.radius
    let rc ← Abi.drawRect ctx 0.0 0.0 bw bh r r st.bgBrush 0
    if rc != 0 then return rc
    let fw := bw * share
    if fw > 0.0 then Abi.drawRect ctx 0.0 0.0 fw bh r r st.fgBrush 0
    else pure 0)

  let sparkCls ← Abi.classRegister "LeanCranposeSparkline" FERRO_BASE_CONTROL
  let sparkFp ← Abi.propertyRegister sparkCls "Frame" FERRO_SIGNAL_I64 0.0 "" FERRO_PROP_AFFECTS_RENDER
  Abi.check (← Abi.classSetRenderCallback sparkCls fun data obj ctx => do
    let idx := data.toNat
    if idx == 0 then return 0
    let pool ← sparkPoolRef.get
    let some stRef := pool[idx - 1]? | return 0
    let st ← stRef.get
    let w ← Abi.layoutBoundsWidth obj
    let h ← Abi.layoutBoundsHeight obj
    if w <= 0.0 || h <= 0.0 then return 0
    let step := w / (SPARK_POINTS - 1).toFloat
    let ab ← Abi.pathBegin FERRO_FILL_NONZERO
    let sb ← Abi.pathBegin FERRO_FILL_NONZERO
    if ab <= 0 || sb <= 0 then return 0
    let _ ← Abi.pathFigure ab 0.0 h true
    let cardF := st.card.toFloat
    let phase := (st.frame.toFloat + cardF * 7.0) * 0.11
    for i in [:SPARK_POINTS] do
      let fi := i.toFloat
      let px := fi * step
      let py := h * (0.5 - 0.38 * Float.sin (fi * 0.32 + phase) - 0.08 * Float.sin (fi * 1.7 + cardF))
      let _ ← Abi.pathLineTo ab px py
      if i == 0 then let _ ← Abi.pathFigure sb px py false
      else let _ ← Abi.pathLineTo sb px py
    let _ ← Abi.pathLineTo ab w h
    let _ ← Abi.pathEndFigure ab true
    let _ ← Abi.pathEndFigure sb false
    let ag ← Abi.pathFinish ab
    let sg ← Abi.pathFinish sb
    if ag != 0 then let _ ← Abi.drawGeometry ctx ag st.fillBrush 0; let _ ← Abi.release ag
    if sg != 0 then let _ ← Abi.drawGeometry ctx sg 0 st.strokePen; let _ ← Abi.release sg
    pure 0)

  let chartsCls ← Abi.classRegister "LeanCranposeCharts" FERRO_BASE_CONTROL
  Abi.check (← Abi.classSetRenderCallback chartsCls fun data _obj ctx => do
    let idx := data.toNat
    if idx == 0 then return 0
    let pool ← chartsPoolRef.get
    let entry := pool[idx - 1]!
    for i in [:entry.geoms.size] do
      let g := entry.geoms[i]!
      if g != 0 then let _ ← Abi.drawGeometry ctx g 0 entry.pens[i]!
    pure 0)

  pure ⟨barCls, barFp, sparkCls, sparkFp, chartsCls, barPoolRef, sparkPoolRef, chartsPoolRef⟩

-- Shared UI builders
private def makeText (ids : Ids) (sz : Float) (fg : Handle) (bold : Bool) : IO Handle := do
  let tb ← Abi.create ids.tText
  let _ ← Abi.setF64 tb ids.pFontSize sz
  let _ ← Abi.setHandle tb ids.pFg fg
  if bold then let _ ← Abi.setStr tb ids.pFontWeight "Bold"
  pure tb

private def makeParagraph (ids : Ids) (sz : Float) (fg : Handle) (maxLines : Int64) (bold : Bool) : IO Handle := do
  let tb ← makeText ids sz fg bold
  let _ ← Abi.setF64 tb ids.pLineHeight (sz * 1.4)
  let _ ← Abi.setI64 tb ids.pMaxLines maxLines
  let _ ← Abi.setI64 tb ids.pWrapping WRAP_WRAP
  let _ ← Abi.setStr tb ids.pTrimming "CharacterEllipsis"
  pure tb

private def makeTopBar (ids : Ids) (sw : Swatches) (titleS : String) : IO Handle := do
  let t ← makeText ids 16.0 sw.white true; let _ ← Abi.setStr t ids.pText titleS
  let sub ← makeText ids 11.0 sw.subtitle false; let _ ← Abi.setStr sub ids.pText "FerroUI Lean 4 Bindings"
  let col ← Abi.create ids.tStack; let _ ← Abi.setI64 col ids.pValign VALIGN_CENTER
  let _ ← Abi.addChild col t; let _ ← Abi.addChild col sub
  let bar ← Abi.create ids.tBorder; let _ ← Abi.setF64 bar ids.pHeight 56.0; let _ ← Abi.setHandle bar ids.pBg sw.topBar
  setThickness bar ids.pPadding 16.0 0.0 16.0 0.0; let _ ← Abi.addChild bar col
  let _ ← Abi.release t; let _ ← Abi.release sub; let _ ← Abi.release col
  pure bar

private structure TileHandles where
  root : Handle
  lbl : Handle
  val : Handle
  spot : Handle
  deriving Inhabited

private def makeTile (ids : Ids) (sw : Swatches) (w h textH pad : Float) (bg : Handle) (idx : Int) (keep : Bool) : IO TileHandles := do
  let lbl ← makeText ids (textH * 0.30) sw.white true
  let val ← makeText ids (textH * 0.26) sw.white false
  let dot := textH * 0.22
  let spot ← Abi.create ids.tBorder
  let _ ← Abi.setF64 spot ids.pWidth dot; let _ ← Abi.setF64 spot ids.pHeight dot
  setCorner ids spot (dot * 0.5); let _ ← Abi.setI64 spot ids.pValign VALIGN_CENTER
  let line ← Abi.create ids.tStack; let _ ← Abi.setI64 line ids.pOrient ORIENT_HORIZONTAL; let _ ← Abi.setF64 line ids.pSpacing (dot * 0.5)
  let _ ← Abi.addChild line spot; let _ ← Abi.addChild line val
  let content ← Abi.create ids.tStack; let _ ← Abi.addChild content lbl; let _ ← Abi.addChild content line
  let b ← Abi.create ids.tBorder; let _ ← Abi.setF64 b ids.pWidth w; let _ ← Abi.setF64 b ids.pHeight h
  setCorner ids b WALL_CORNER; setThickness b ids.pPadding pad pad pad pad; let _ ← Abi.setBool b ids.pClip true
  if bg != 0 then let _ ← Abi.setHandle b ids.pBg bg
  let _ ← Abi.addChild b content
  if idx >= 0 then
    let u := idx.toNat
    let _ ← Abi.setStr lbl ids.pText (wallLabel u); let _ ← Abi.setStr val ids.pText (wallValue u)
    let _ ← Abi.setHandle spot ids.pBg sw.chipBg[(u / 8) % 8]!
  let _ ← Abi.release line; let _ ← Abi.release content
  if keep then pure ⟨b, lbl, val, spot⟩
  else
    let _ ← Abi.release lbl; let _ ← Abi.release val; let _ ← Abi.release spot
    pure ⟨b, 0, 0, 0⟩

private def bindTile (ids : Ids) (sw : Swatches) (th : TileHandles) (idx : Nat) (bg : Handle) : IO Unit := do
  let _ ← Abi.setStr th.lbl ids.pText (wallLabel idx)
  let _ ← Abi.setStr th.val ids.pText (wallValue idx)
  let _ ← Abi.setHandle th.spot ids.pBg sw.chipBg[(idx / 8) % 8]!
  if bg != 0 then let _ ← Abi.setHandle th.root ids.pBg bg

private structure Screen where
  root : Handle
  onFrame : Nat → IO Unit

-- ==================== SCREEN 1: STILL WALL ====================
private def makeWallScreen (ids : Ids) (sw : Swatches) (tier : Nat) (useSignals : Bool) : IO Screen := do
  let tidx := (Nat.max 1 (Nat.min 20 tier)) - 1
  let tw := WALL_W[tidx]!; let th := WALL_H[tidx]!
  let columns := Nat.max 1 (Float.floor ((WALL_WIDTH - WALL_GAP) / (tw + WALL_GAP))).toUInt64.toNat
  let rows := Nat.max 1 (Float.floor ((WALL_HEIGHT - WALL_GAP) / (th + WALL_GAP))).toUInt64.toNat
  let tiles := columns * rows

  let clock ← makeText ids WALL_CLOCK_TEXT sw.white false
  setThickness clock ids.pMargin 8.0 0.0 8.0 0.0
  let _ ← Abi.setI64 clock ids.pValign VALIGN_CENTER; let _ ← Abi.setI64 clock ids.pGridRow 1
  let wall ← Abi.create ids.tCanvas; let _ ← Abi.setBool wall ids.pClip true; let _ ← Abi.setI64 wall ids.pGridRow 2
  let pad := th * 0.06
  for i in [:tiles] do
    let t ← makeTile ids sw tw th th pad sw.palette[i % 8]! (Int.ofNat i) false
    let _ ← Abi.setF64 t.root ids.pCleft (WALL_GAP + (i % columns).toFloat * (tw + WALL_GAP))
    let _ ← Abi.setF64 t.root ids.pCtop (WALL_GAP + (i / columns).toFloat * (th + WALL_GAP))
    let _ ← Abi.addChild wall t.root; let _ ← Abi.release t.root
  let cursorShift ← Abi.create ids.tTranslate
  let cur ← Abi.create ids.tBorder; let _ ← Abi.setF64 cur ids.pWidth tw; let _ ← Abi.setF64 cur ids.pHeight th
  setCorner ids cur WALL_CORNER; let _ ← Abi.setHandle cur ids.pBorderBrush sw.white
  setThickness cur ids.pBorderThick WALL_CURSOR_WIDTH WALL_CURSOR_WIDTH WALL_CURSOR_WIDTH WALL_CURSOR_WIDTH
  let _ ← Abi.setHandle cur ids.pRtransform cursorShift; let _ ← Abi.addChild wall cur; let _ ← Abi.release cur
  let root ← Abi.create ids.tGrid; let _ ← Abi.setHandle root ids.pBg sw.wallBg; let _ ← Abi.setStr root ids.pRowDefs "56,24,*"
  let top ← makeTopBar ids sw "Still wall"
  let _ ← Abi.addChild root top; let _ ← Abi.addChild root clock; let _ ← Abi.addChild root wall
  let _ ← Abi.release top; let _ ← Abi.release wall

  let sigOpt ← if useSignals then do
    initSignals 64
    let sClk ← SharedSlot.newString ""; let _ ← sClk.bindTo clock ids.pText
    let sX ← SharedSlot.newFloat 0.0; let _ ← sX.bindTo cursorShift ids.pX
    let sY ← SharedSlot.newFloat 0.0; let _ ← sY.bindTo cursorShift ids.pY
    pure (some (sClk, sX, sY))
  else pure none

  let onFrame : Nat → IO Unit := fun frame => do
    let clk := s!"frame {padZero frame 6}"
    let ci := (frame * 37) % (Nat.max 1 tiles)
    let cx := WALL_GAP + (ci % columns).toFloat * (tw + WALL_GAP)
    let cy := WALL_GAP + (ci / columns).toFloat * (th + WALL_GAP)
    match sigOpt with
    | some (sClk, sX, sY) =>
      sClk.setString clk; sX.setFloat cx; sY.setFloat cy; let _ ← applySignals
    | none =>
      let _ ← Abi.setStr clock ids.pText clk
      let _ ← Abi.setF64 cursorShift ids.pX cx
      let _ ← Abi.setF64 cursorShift ids.pY cy

  onFrame 0
  pure ⟨root, onFrame⟩

-- ==================== SCREEN 2: GAUNTLET ====================
private structure TickerView where
  baseC : Nat
  swingC : Nat
  step : Nat
  phase : Nat
  price : Handle
  change : Handle
  barObj : Handle
  barRef : IO.Ref BarState
  isUpRef : IO.Ref Bool

private structure CardView where
  av : Handle
  title : Handle
  sub : Handle
  body : Handle
  progObj : Handle
  pct : Handle
  sparkObj : Handle
  chipB : Array Handle
  chipT : Array Handle
  stats : Array Handle
  badge : Handle
  badgeTilt : Handle
  progRef : IO.Ref BarState
  sparkRef : IO.Ref SparkState
  visRef : IO.Ref Bool
  cardRef : IO.Ref Nat

private structure ClusterChip where
  border : Handle
  txt : Handle
  rem : Nat
  cidx : Nat

private structure LayerView where
  l : Nat
  tilt : Handle
  shift : Handle
  ntilt : Handle
  sigs : Option (SharedSlot Float × SharedSlot Float × SharedSlot Float × SharedSlot Float)

private def makeGauntletScreen (ids : Ids) (sw : Swatches) (cls : CustomClasses) (tierIdx : Nat) (dpi : Float) (useSignals : Bool) : IO Screen := do
  let tier := GAUNTLET_TIERS[(Nat.max 1 (Nat.min 16 tierIdx)) - 1]!
  let cols := tier.cols; let s := tier.scale; let nTickers := tier.tickers
  let depth := tier.depth; let nLayers := tier.layers; let layerRows := tier.layerRows
  if useSignals then initSignals 256
  let posts := makePosts
  let mut avatars : Array Handle := #[]
  for i in [:AVATAR_COUNT] do
    let px := makeAvatarBytes i
    avatars := avatars.push (← Abi.bitmapFromPixels AVATAR_SIZE.toInt32 AVATAR_SIZE.toInt32 FERRO_PIXEL_RGBA8888 FERRO_ALPHA_OPAQUE (AVATAR_SIZE * 4).toInt32 px)
  let mut sparkFills : Array Int64 := #[]
  let mut sparkPens : Array Int64 := #[]
  for i in [:8] do
    let fill ← Abi.drawLinearGradient 0.0 0.0 0.0 1.0 #[⟨0.0, SPARK_TOP_ARGB[i]!⟩, ⟨1.0, SPARK_BOT_ARGB[i]!⟩] 0
    sparkFills := sparkFills.push fill
    sparkPens := sparkPens.push (← Abi.drawPen PALETTE_ARGB[i]! (1.5 * s))

  let tickerPanel ← Abi.create ids.tWrap; let _ ← Abi.setF64 tickerPanel ids.pItemSp (4.0 * s); let _ ← Abi.setF64 tickerPanel ids.pLineSp (4.0 * s)
  setThickness tickerPanel ids.pMargin (8.0 * s) (8.0 * s) (8.0 * s) (8.0 * s)
  let rawT := makeTickers nTickers
  let mut tickers : Array TickerView := #[]
  for i in [:nTickers] do
    let rt := rawT[i]!
    let sym ← makeText ids (10.0 * s) sw.ink true; let _ ← Abi.setStr sym ids.pText rt.sym; let _ ← Abi.setI64 sym ids.pValign VALIGN_CENTER
    let price ← makeText ids (10.0 * s) sw.body false; let _ ← Abi.setI64 price ids.pValign VALIGN_CENTER
    let change ← makeText ids (10.0 * s) sw.up false; let _ ← Abi.setI64 change ids.pValign VALIGN_CENTER
    let barObj ← Abi.create cls.barCls; let _ ← Abi.setF64 barObj ids.pWidth (20.0 * s); let _ ← Abi.setF64 barObj ids.pHeight (4.0 * s); let _ ← Abi.setI64 barObj ids.pValign VALIGN_CENTER
    let barRef ← IO.mkRef (BarState.mk 0 (2.0 * s) sw.drawHairline sw.drawPalette[i % 8]! rt.baseC rt.swingC rt.step rt.phase 0 0)
    cls.barPoolRef.modify (·.push barRef)
    let poolIdx := (← cls.barPoolRef.get).size
    let _ ← Abi.objectSetData barObj (USize.ofNat poolIdx) 0
    let row ← Abi.create ids.tStack; let _ ← Abi.setI64 row ids.pOrient ORIENT_HORIZONTAL; let _ ← Abi.setF64 row ids.pSpacing (4.0 * s)
    let _ ← Abi.addChild row sym; let _ ← Abi.addChild row price; let _ ← Abi.addChild row change; let _ ← Abi.addChild row barObj
    let b ← Abi.create ids.tBorder; let _ ← Abi.setHandle b ids.pBg sw.white; setCorner ids b (6.0 * s)
    setThickness b ids.pPadding (6.0 * s) (3.0 * s) (6.0 * s) (3.0 * s)
    let _ ← Abi.addChild b row; let _ ← Abi.addChild tickerPanel b
    let _ ← Abi.release sym; let _ ← Abi.release row; let _ ← Abi.release b
    tickers := tickers.push ⟨rt.baseC, rt.swingC, rt.step, rt.phase, price, change, barObj, barRef, ← IO.mkRef true⟩

  let sets := if s <= 0.16 then 3 else if s <= 0.45 then 2 else 1
  let listStack ← Abi.create ids.tStack; let listShift ← Abi.create ids.tTranslate
  let _ ← Abi.setHandle listStack ids.pRtransform listShift
  let mut cardRows : Array (Array CardView) := #[]
  let mut clusterRows : Array (Array ClusterChip) := #[]
  let colsDef := ("," ++ fmt4 (8.0 * s) ++ ",").intercalate (List.replicate cols "*")
  let clCols := "*," ++ fmt4 (2.0 * s) ++ ",*," ++ fmt4 (2.0 * s) ++ ",*"
  let shadow := "0 " ++ fmt4 s ++ " " ++ fmt4 (3.0 * s) ++ " 0 #3D000000"
  let flbl : Array String := #["likes", "replies", "shares"]

  for _ in [:sets] do
    for _ in [:5] do
      let crRoot ← Abi.create ids.tGrid; setThickness crRoot ids.pMargin (8.0 * s) 0.0 (8.0 * s) (8.0 * s)
      let _ ← Abi.setStr crRoot ids.pColDefs colsDef
      let mut cards : Array CardView := #[]
      for c in [:cols] do
        let av ← Abi.create ids.tImage; let _ ← Abi.setF64 av ids.pWidth (32.0 * s); let _ ← Abi.setF64 av ids.pHeight (32.0 * s); let _ ← Abi.setI64 av ids.pStretch STRETCH_UNIFORM_TO_FILL
        let avc ← Abi.create ids.tBorder; setCorner ids avc (16.0 * s); let _ ← Abi.setBool avc ids.pClip true; let _ ← Abi.setI64 avc ids.pValign VALIGN_CENTER
        setThickness avc ids.pMargin 0.0 0.0 (8.0 * s) 0.0; let _ ← Abi.addChild avc av
        let title ← makeParagraph ids (13.0 * s) sw.ink 2 true
        let sub ← makeText ids (11.0 * s) sw.muted false; let _ ← Abi.setI64 sub ids.pMaxLines 1; let _ ← Abi.setStr sub ids.pTrimming "CharacterEllipsis"
        let ht ← Abi.create ids.tStack; let _ ← Abi.setI64 ht ids.pValign VALIGN_CENTER; let _ ← Abi.addChild ht title; let _ ← Abi.addChild ht sub; let _ ← Abi.setI64 ht ids.pGridCol 1
        let hdr ← Abi.create ids.tGrid; let _ ← Abi.setStr hdr ids.pColDefs "Auto,*"; let _ ← Abi.addChild hdr avc; let _ ← Abi.addChild hdr ht; let _ ← Abi.release avc; let _ ← Abi.release ht
        let body ← makeParagraph ids (12.0 * s) sw.body 4 false
        let progObj ← Abi.create cls.barCls; let _ ← Abi.setF64 progObj ids.pHeight (6.0 * s); let _ ← Abi.setI64 progObj ids.pValign VALIGN_CENTER
        let progRef ← IO.mkRef (BarState.mk 1 (3.0 * s) sw.drawHairline sw.drawPalette[0]! 0 0 0 0 0 0)
        cls.barPoolRef.modify (·.push progRef)
        let _ ← Abi.objectSetData progObj (USize.ofNat (← cls.barPoolRef.get).size) 0
        let pct ← makeText ids (10.0 * s) sw.muted false; let _ ← Abi.setI64 pct ids.pValign VALIGN_CENTER
        setThickness pct ids.pMargin (6.0 * s) 0.0 0.0 0.0; let _ ← Abi.setI64 pct ids.pGridCol 1
        let prow ← Abi.create ids.tGrid; let _ ← Abi.setStr prow ids.pColDefs "*,Auto"; let _ ← Abi.addChild prow progObj; let _ ← Abi.addChild prow pct
        let sparkObj ← Abi.create cls.sparkCls; let _ ← Abi.setF64 sparkObj ids.pHeight (36.0 * s)
        let sparkRef ← IO.mkRef (SparkState.mk 0 0 sparkFills[0]! sparkPens[0]!)
        cls.sparkPoolRef.modify (·.push sparkRef)
        let _ ← Abi.objectSetData sparkObj (USize.ofNat (← cls.sparkPoolRef.get).size) 0
        let cflow ← Abi.create ids.tWrap; let _ ← Abi.setF64 cflow ids.pItemSp (4.0 * s); let _ ← Abi.setF64 cflow ids.pLineSp (4.0 * s)
        let mut chipB : Array Handle := #[]; let mut chipT : Array Handle := #[]
        for _ in [:3] do
          let ct ← makeText ids (10.0 * s) sw.ink false
          let cb ← Abi.create ids.tBorder; setCorner ids cb (10.0 * s); setThickness cb ids.pPadding (8.0 * s) (3.0 * s) (8.0 * s) (3.0 * s)
          let _ ← Abi.addChild cb ct; let _ ← Abi.addChild cflow cb; chipB := chipB.push cb; chipT := chipT.push ct
        let footer ← Abi.create ids.tGrid; let _ ← Abi.setStr footer ids.pColDefs "*,1,*,1,*"
        let mut stats : Array Handle := #[]
        for k in [:3] do
          if k > 0 then
            let div ← Abi.create ids.tBorder; let _ ← Abi.setHandle div ids.pBg sw.hairline; let _ ← Abi.setI64 div ids.pGridCol (Int64.ofNat (k * 2 - 1))
            let _ ← Abi.addChild footer div; let _ ← Abi.release div
          let stTb ← makeText ids (12.0 * s) sw.ink true; let _ ← Abi.setI64 stTb ids.pHalign HALIGN_CENTER
          let fl ← makeText ids (9.0 * s) sw.muted false; let _ ← Abi.setStr fl ids.pText flbl[k]!; let _ ← Abi.setI64 fl ids.pHalign HALIGN_CENTER
          let ctr ← Abi.create ids.tStack; let _ ← Abi.addChild ctr stTb; let _ ← Abi.addChild ctr fl; let _ ← Abi.setI64 ctr ids.pGridCol (Int64.ofNat (k * 2))
          let _ ← Abi.addChild footer ctr; let _ ← Abi.release fl; let _ ← Abi.release ctr; stats := stats.push stTb
        let col ← Abi.create ids.tStack; let _ ← Abi.setF64 col ids.pSpacing (6.0 * s)
        let _ ← Abi.addChild col hdr; let _ ← Abi.addChild col body; let _ ← Abi.addChild col prow; let _ ← Abi.addChild col sparkObj; let _ ← Abi.addChild col cflow; let _ ← Abi.addChild col footer
        let _ ← Abi.release hdr; let _ ← Abi.release prow; let _ ← Abi.release cflow; let _ ← Abi.release footer
        let fbox ← Abi.create ids.tBorder; let _ ← Abi.setHandle fbox ids.pBg sw.white; let _ ← Abi.setHandle fbox ids.pBorderBrush sw.hairline
        setThickness fbox ids.pBorderThick 1.0 1.0 1.0 1.0; setCorner ids fbox (12.0 * s)
        let pi := if 10.0 * s - 1.0 > 0.0 then 10.0 * s - 1.0 else 0.0
        setThickness fbox ids.pPadding pi pi pi pi; let _ ← Abi.setStr fbox ids.pBoxShadow shadow
        let _ ← Abi.addChild fbox col; let _ ← Abi.release col
        let hot ← makeText ids (9.0 * s) sw.white true; let _ ← Abi.setStr hot ids.pText "HOT"
        let badge ← Abi.create ids.tBorder; let _ ← Abi.setHandle badge ids.pBg sw.palette[0]!; setCorner ids badge (8.0 * s)
        setThickness badge ids.pPadding (6.0 * s) (2.0 * s) (6.0 * s) (2.0 * s)
        let _ ← Abi.setI64 badge ids.pHalign HALIGN_RIGHT; let _ ← Abi.setI64 badge ids.pValign VALIGN_TOP
        setThickness badge ids.pMargin (6.0 * s) (6.0 * s) (6.0 * s) (6.0 * s); let _ ← Abi.setF64 badge ids.pOpacity 0.9
        let badgeTilt ← Abi.create ids.tRotate; let _ ← Abi.setHandle badge ids.pRtransform badgeTilt; let _ ← Abi.addChild badge hot; let _ ← Abi.release hot
        let cp ← Abi.create ids.tPanel; let _ ← Abi.setI64 cp ids.pValign VALIGN_TOP; let _ ← Abi.addChild cp fbox; let _ ← Abi.addChild cp badge; let _ ← Abi.release fbox
        let _ ← Abi.setI64 cp ids.pGridCol (Int64.ofNat (c * 2)); let _ ← Abi.addChild crRoot cp; let _ ← Abi.release cp
        cards := cards.push ⟨av, title, sub, body, progObj, pct, sparkObj, chipB, chipT, stats, badge, badgeTilt, progRef, sparkRef, ← IO.mkRef true, ← IO.mkRef 0⟩
      cardRows := cardRows.push cards
      let _ ← Abi.addChild listStack crRoot
    let mut chips : Array ClusterChip := #[]
    let mut inner : Handle := 0
    for rem in [:depth + 1] do
      let row ← Abi.create ids.tGrid; let _ ← Abi.setStr row ids.pColDefs clCols
      for c in [:3] do
        let txt ← makeText ids (9.0 * s) sw.white false; let _ ← Abi.setI64 txt ids.pWrapping WRAP_WRAP
        let b ← Abi.create ids.tBorder; setCorner ids b (2.0 * s); let _ ← Abi.setI64 b ids.pValign VALIGN_TOP; let _ ← Abi.setI64 b ids.pGridCol (Int64.ofNat (c * 2))
        let _ ← Abi.addChild b txt; let _ ← Abi.addChild row b; chips := chips.push ⟨b, txt, rem, c⟩
      let st ← Abi.create ids.tStack; let _ ← Abi.setF64 st ids.pSpacing s; let _ ← Abi.addChild st row; let _ ← Abi.release row
      if inner != 0 then let _ ← Abi.addChild st inner; let _ ← Abi.release inner
      let view ← Abi.create ids.tBorder; let _ ← Abi.setHandle view ids.pBg sw.levelBg[rem % 2]!; setCorner ids view (4.0 * s)
      setThickness view ids.pPadding (3.0 * s) s s s; let _ ← Abi.addChild view st; let _ ← Abi.release st; inner := view
    setThickness inner ids.pMargin (8.0 * s) 0.0 (8.0 * s) (8.0 * s)
    clusterRows := clusterRows.push chips; let _ ← Abi.addChild listStack inner

  let viewport ← Abi.create ids.tBorder; let _ ← Abi.setBool viewport ids.pClip true; let _ ← Abi.addChild viewport listStack; let _ ← Abi.release listStack
  let area ← Abi.create ids.tGrid; let _ ← Abi.setBool area ids.pClip true; let _ ← Abi.setI64 area ids.pGridRow 1; let _ ← Abi.addChild area viewport; let _ ← Abi.release viewport

  let mut layers : Array LayerView := #[]
  for l in [:nLayers] do
    let title ← makeText ids 13.0 sw.white true; let _ ← Abi.setStr title ids.pText s!"Stacked layer {l + 1}"
    let cells ← Abi.create ids.tStack; let _ ← Abi.setF64 cells ids.pSpacing 3.0
    for r in [:layerRows] do
      let line ← Abi.create ids.tStack; let _ ← Abi.setI64 line ids.pOrient ORIENT_HORIZONTAL; let _ ← Abi.setF64 line ids.pSpacing 3.0
      for c in [:LAYER_COLUMNS] do
        let cell := r * LAYER_COLUMNS + c
        let lbl ← makeText ids 9.0 sw.white false; let _ ← Abi.setStr lbl ids.pText (toString (cell + 1))
        let _ ← Abi.setI64 lbl ids.pHalign HALIGN_CENTER; let _ ← Abi.setI64 lbl ids.pValign VALIGN_CENTER
        let bc ← Abi.create ids.tBorder; let _ ← Abi.setHandle bc ids.pBg sw.palette[(l * 3 + cell) % 8]!
        setCorner ids bc 4.0; let _ ← Abi.setF64 bc ids.pWidth 22.0; let _ ← Abi.setF64 bc ids.pHeight 22.0
        let _ ← Abi.addChild bc lbl; let _ ← Abi.addChild line bc; let _ ← Abi.release lbl; let _ ← Abi.release bc
      let _ ← Abi.addChild cells line; let _ ← Abi.release line
    let hd ← makeText ids 11.0 sw.ink true; let _ ← Abi.setStr hd ids.pText s!"Nested in layer {l + 1}"
    let nb ← makeText ids 11.0 sw.body false; let _ ← Abi.setStr nb ids.pText "Tilts against its panel"
    let nl ← Abi.create ids.tStack; let _ ← Abi.setF64 nl ids.pSpacing 2.0; let _ ← Abi.addChild nl hd; let _ ← Abi.addChild nl nb
    let nested ← Abi.create ids.tBorder; let _ ← Abi.setHandle nested ids.pBg sw.nestedBg; setCorner ids nested 8.0; setThickness nested ids.pPadding 8.0 8.0 8.0 8.0
    let ntilt ← Abi.create ids.tRotate; let _ ← Abi.setHandle nested ids.pRtransform ntilt; let _ ← Abi.addChild nested nl; let _ ← Abi.release hd; let _ ← Abi.release nb; let _ ← Abi.release nl
    let col ← Abi.create ids.tStack; let _ ← Abi.setF64 col ids.pSpacing 8.0; let _ ← Abi.addChild col title; let _ ← Abi.addChild col cells; let _ ← Abi.addChild col nested
    let _ ← Abi.release title; let _ ← Abi.release cells; let _ ← Abi.release nested
    let tilt ← Abi.create ids.tRotate; let innerB ← Abi.create ids.tBorder; let _ ← Abi.setF64 innerB ids.pWidth 220.0; let _ ← Abi.setHandle innerB ids.pBg sw.layerBg
    setCorner ids innerB 12.0; setThickness innerB ids.pPadding 10.0 10.0 10.0 10.0; let _ ← Abi.setHandle innerB ids.pRtransform tilt
    let _ ← Abi.addChild innerB col; let _ ← Abi.release col
    let shift ← Abi.create ids.tTranslate; let outer ← Abi.create ids.tBorder; let _ ← Abi.setI64 outer ids.pHalign HALIGN_LEFT; let _ ← Abi.setI64 outer ids.pValign VALIGN_TOP
    let _ ← Abi.setHandle outer ids.pRtransform shift; let _ ← Abi.addChild outer innerB; let _ ← Abi.release innerB; let _ ← Abi.addChild area outer; let _ ← Abi.release outer
    let lSigs ← if useSignals then do
      let st ← SharedSlot.newFloat 0.0; let _ ← st.bindTo tilt ids.pAngle
      let sx ← SharedSlot.newFloat 0.0; let _ ← sx.bindTo shift ids.pX
      let sy ← SharedSlot.newFloat 0.0; let _ ← sy.bindTo shift ids.pY
      let sn ← SharedSlot.newFloat 0.0; let _ ← sn.bindTo ntilt ids.pAngle
      pure (some (st, sx, sy, sn))
    else pure none
    layers := layers.push ⟨l, tilt, shift, ntilt, lSigs⟩

  let content ← Abi.create ids.tGrid; let _ ← Abi.setStr content ids.pRowDefs "Auto,*"
  let _ ← Abi.setI64 content ids.pHalign HALIGN_LEFT; let _ ← Abi.setI64 content ids.pGridRow 1
  let _ ← Abi.addChild content tickerPanel; let _ ← Abi.addChild content area; let _ ← Abi.release tickerPanel; let _ ← Abi.release area
  let root ← Abi.create ids.tGrid; let _ ← Abi.setHandle root ids.pBg sw.surface; let _ ← Abi.setStr root ids.pRowDefs "56,*"
  let top ← makeTopBar ids sw "Gauntlet"; let _ ← Abi.addChild root top; let _ ← Abi.addChild root content; let _ ← Abi.release top

  let rootSigs ← if useSignals then do
    let sW ← SharedSlot.newFloat 0.0; let _ ← sW.bindTo content ids.pWidth
    let sSy ← SharedSlot.newFloat 0.0; let _ ← sSy.bindTo listShift ids.pY
    pure (some (sW, sSy))
  else pure none

  let lastFirstRowRef ← IO.mkRef (-1 : Int)
  let onFrame : Nat → IO Unit := fun frame => do
    let wf := 0.92 + 0.08 * Float.ofInt (triangle (frame * 3) 200) / 100.0
    let w := Float.floor (WIN_WIDTH * dpi * wf + 0.5) / dpi
    let rowPitch := 180.0 * s
    let scrollY := frame.toFloat * GAUNTLET_SCROLL_PER_FRAME
    let firstRow := (scrollY / rowPitch).toUInt64.toNat
    let subY := -(scrollY - firstRow.toFloat * rowPitch)
    match rootSigs with
    | some (sW, sSy) => sW.setFloat w; sSy.setFloat subY
    | none => let _ ← Abi.setF64 content ids.pWidth w; let _ ← Abi.setF64 listShift ids.pY subY

    if Int.ofNat firstRow != (← lastFirstRowRef.get) then
      lastFirstRowRef.set (Int.ofNat firstRow)
      for r in [:cardRows.size] do
        let cards := cardRows[r]!
        let fc := (firstRow + r) * cols
        let mut c := 0
        for cv in cards do
          let card := fc + c
          c := c + 1
          let p := posts[card % POST_COUNT]!
          cv.cardRef.set card
          let _ ← Abi.setHandle cv.av ids.pSource avatars[card % AVATAR_COUNT]!
          let _ ← Abi.setStr cv.title ids.pText p.title
          let _ ← Abi.setStr cv.sub ids.pText p.sub
          let _ ← Abi.setStr cv.body ids.pText p.body
          cv.progRef.modify fun st => { st with card := card, fgBrush := sw.drawPalette[card % 8]! }
          cv.sparkRef.modify fun st => { st with card := card, fillBrush := sparkFills[p.color % 8]!, strokePen := sparkPens[p.color % 8]! }
          let _ ← Abi.setHandle cv.chipB[0]! ids.pBg sw.chipBg[p.tc0]!; let _ ← Abi.setStr cv.chipT[0]! ids.pText p.tag0; let _ ← Abi.setHandle cv.chipT[0]! ids.pFg sw.gradientEnd[p.tc0]!
          let _ ← Abi.setHandle cv.chipB[1]! ids.pBg sw.chipBg[p.tc1]!; let _ ← Abi.setStr cv.chipT[1]! ids.pText p.tag1; let _ ← Abi.setHandle cv.chipT[1]! ids.pFg sw.gradientEnd[p.tc1]!
          let _ ← Abi.setHandle cv.chipB[2]! ids.pBg sw.chipBg[p.tc2]!; let _ ← Abi.setStr cv.chipT[2]! ids.pText p.tag2; let _ ← Abi.setHandle cv.chipT[2]! ids.pFg sw.gradientEnd[p.tc2]!
          let _ ← Abi.setStr cv.stats[0]! ids.pText p.s0; let _ ← Abi.setStr cv.stats[1]! ids.pText p.s1; let _ ← Abi.setStr cv.stats[2]! ids.pText p.s2
          let vis := (card % 5) == 0; cv.visRef.set vis; let _ ← Abi.setBool cv.badge ids.pVisible vis
      for ci in [:clusterRows.size] do
        let cl := firstRow / CARD_ROWS_PER_CLUSTER + ci
        for ch in clusterRows[ci]! do
          let _ ← Abi.setStr ch.txt ids.pText s!"C{cl}.L{ch.rem}.{ch.cidx}"
          let _ ← Abi.setHandle ch.border ids.pBg sw.palette[(ch.rem + ch.cidx + cl) % 8]!

    let frameI64 := Int64.ofNat frame
    for t in tickers do
      let cents := tickerCents t.baseC t.swingC t.step t.phase frame
      let a := (if cents < 0 then -cents else cents).toNat
      let pSgn := if cents < 0 then "-" else ""
      let _ ← Abi.setStr t.price ids.pText s!"{pSgn}{a / 100}.{padZero (a % 100) 2}"
      let bp := tdiv ((cents - Int.ofNat t.baseC) * 10000) (Int.ofNat t.baseC)
      let ab := (if bp < 0 then -bp else bp).toNat
      let cSgn := if bp < 0 then "-" else "+"
      let _ ← Abi.setStr t.change ids.pText s!"{cSgn}{ab / 100}.{padZero (ab % 100) 2}%"
      let isUp := cents >= Int.ofNat t.baseC
      if isUp != (← t.isUpRef.get) then
        t.isUpRef.set isUp; let _ ← Abi.setHandle t.change ids.pFg (if isUp then sw.up else sw.down)
      t.barRef.modify fun st => { st with frame := frame }
      let _ ← Abi.setI64 t.barObj cls.barFp frameI64

    for cards in cardRows do
      for cv in cards do
        let card ← cv.cardRef.get
        let pct := ((frame * 3 + card * 37) % 1000) / 10
        let _ ← Abi.setStr cv.pct ids.pText s!"{pct}%"
        cv.progRef.modify fun st => { st with frame := frame }
        let _ ← Abi.setI64 cv.progObj cls.barFp frameI64
        cv.sparkRef.modify fun st => { st with frame := frame }
        let _ ← Abi.setI64 cv.sparkObj cls.sparkFp frameI64
        if (← cv.visRef.get) then
          let _ ← Abi.setF64 cv.badgeTilt ids.pAngle (Float.ofInt (triangle (frame * 2 + card * 30) 40) * 0.5 - 5.0)

    for L in layers do
      let deg := Float.ofInt (triangle (frame + L.l * 29) 48) * 0.5 - 6.0
      let lx := Float.ofInt (48 + 28 * Int.ofNat L.l + triangle (frame * 2 + L.l * 37) 160 - 40)
      let ly := Float.ofInt (48 + 72 * Int.ofNat L.l + triangle (frame + L.l * 53) 120 - 30)
      match L.sigs with
      | some (st, sx, sy, sn) => st.setFloat deg; sx.setFloat lx; sy.setFloat ly; sn.setFloat (-deg)
      | none =>
        let _ ← Abi.setF64 L.tilt ids.pAngle deg; let _ ← Abi.setF64 L.shift ids.pX lx
        let _ ← Abi.setF64 L.shift ids.pY ly; let _ ← Abi.setF64 L.ntilt ids.pAngle (-deg)
    if useSignals then let _ ← applySignals

  onFrame 0
  pure ⟨root, onFrame⟩

-- ==================== SCREEN 3: PATCHWORK + CHAT ====================
private def cardsPlace (slots : Nat) (height : Float) (place frame : Nat) : Int × Float × Bool :=
  let moves := frame / PW_CARD_FRAMES
  let along := (frame % PW_CARD_FRAMES).toFloat / PW_CARD_FRAMES.toFloat
  let pitch := height + PW_GAP
  let came := (moves + 1) / 2 + (moves + 1) % 2
  if moves % 2 == 0 then
    let cid : Int := Int.ofNat came + Int.ofNat slots - 1 - Int.ofNat place
    if cid < 0 then (-1, 0.0, false)
    else (cid, PW_GAP + (place.toFloat - 1.0 + along) * pitch, true)
  else if place >= slots then
    (-1, 0.0, false)
  else
    let other := Nat.min 2 (slots - 1)
    let t := 2.0 * along - 1.0
    let reach := other.toFloat * pitch * (1.0 - Float.abs t)
    let moved := if place == 0 then reach else if place == other then -reach else 0.0
    (Int.ofNat came + Int.ofNat slots - 1 - Int.ofNat place, PW_GAP + place.toFloat * pitch + moved, true)

private def chatBlockKind (slot : Nat) : Nat :=
  let s := slot % CHAT_TURN_LEN
  if s == 0 then CHAT_KIND_USER
  else if s == 1 || s == 4 then CHAT_KIND_HEADING
  else if s == 8 then CHAT_KIND_CODE
  else if s == 10 then CHAT_KIND_TABLE
  else if s == 11 then CHAT_KIND_GIF
  else if s == 13 then CHAT_KIND_BUTTONS
  else CHAT_KIND_PARAGRAPH

private def chatBlockTokens (slot : Nat) : Nat :=
  let k := chatBlockKind slot
  if k == CHAT_KIND_HEADING || k == CHAT_KIND_PARAGRAPH || k == CHAT_KIND_CODE then
    (CHAT_TEXTS[slot % CHAT_TURN_LEN]!.utf8ByteSize + CHAT_TOKEN_CHARS - 1) / CHAT_TOKEN_CHARS
  else if k == CHAT_KIND_TABLE then 6 else 1

private def CHAT_STARTS_AND_TOTAL : Array Nat × Nat := Id.run do
  let mut starts : Array Nat := #[]
  let mut tot := 0
  for i in [:CHAT_TURN_LEN] do
    starts := starts.push tot
    tot := tot + chatBlockTokens i
  pure (starts, tot)

private def chatTokenAfter (countIn : Nat) : Nat × Nat × Nat :=
  let count := Nat.max 1 countIn
  let idx := count - 1
  let (starts, tot) := CHAT_STARTS_AND_TOTAL
  let turn := idx / tot
  let within := idx % tot
  Id.run do
    let mut b := CHAT_TURN_LEN - 1
    while starts[b]! > within do b := b - 1
    pure (count, turn * CHAT_TURN_LEN + b, within - starts[b]! + 1)

private def makePatchBox (ids : Ids) (pw ph : Float) : IO Handle := do
  let c ← Abi.create ids.tCanvas; let _ ← Abi.setF64 c ids.pWidth pw; let _ ← Abi.setF64 c ids.pHeight ph; let _ ← Abi.setBool c ids.pClip true
  pure c

private def makeScrollRowBatched (ids : Ids) (encRef : IO.Ref FrameEncoder) (cols : Nat) (tw th : Float) (row : Nat) : IO Handle := do
  let mut enc := (← encRef.get).reset
  let pad := th * 0.06; let dot := th * 0.22
  let padS := fmt4 pad; let corS := fmt4 WALL_CORNER
  let marS := fmt4 PW_GAP ++ ",0,0," ++ fmt4 PW_GAP
  let drS := fmt4 (dot * 0.5)
  enc := enc.openElem ids.tStack 0 |>.i64 ids.pOrient ORIENT_HORIZONTAL |>.f64 ids.pSpacing PW_GAP |>.str ids.pMargin marS
  for c in [:cols] do
    let idx := row * cols + c
    enc := enc.openElem ids.tBorder 0
      |>.f64 ids.pWidth tw |>.f64 ids.pHeight th
      |>.str ids.pCorner corS |>.str ids.pPadding padS |>.bool ids.pClip true |>.str ids.pBg PALETTE_HEX[idx % 8]!
      |>.openElem ids.tStack 0
      |>.openElem ids.tText 0 |>.f64 ids.pFontSize (th * 0.30) |>.str ids.pFg "#FFFFFFFF" |>.str ids.pFontWeight "Bold" |>.str ids.pText (wallLabel idx) |>.closeElem
      |>.openElem ids.tStack 0 |>.i64 ids.pOrient ORIENT_HORIZONTAL |>.f64 ids.pSpacing (dot * 0.5)
      |>.openElem ids.tBorder 0 |>.f64 ids.pWidth dot |>.f64 ids.pHeight dot |>.str ids.pCorner drS |>.i64 ids.pValign VALIGN_CENTER |>.str ids.pBg CHIP_BG_HEX[(idx / 8) % 8]! |>.closeElem
      |>.openElem ids.tText 0 |>.f64 ids.pFontSize (th * 0.26) |>.str ids.pFg "#FFFFFFFF" |>.str ids.pText (wallValue idx) |>.closeElem
      |>.closeElem |>.closeElem |>.closeElem
  enc := enc.closeElem
  let host ← Abi.create ids.tBorder
  enc.commit host
  encRef.set enc
  pure host

private def paraPatch (buf : ByteArray) (word num : Nat) : ByteArray :=
  if num >= 100000 then buf
  else
    let o := word * 6
    let d4 : UInt8 := (48 + num % 10).toUInt8; let n := num / 10
    let d3 : UInt8 := (48 + n % 10).toUInt8; let n := n / 10
    let d2 : UInt8 := (48 + n % 10).toUInt8; let n := n / 10
    let d1 : UInt8 := (48 + n % 10).toUInt8; let n := n / 10
    let d0 : UInt8 := (48 + n % 10).toUInt8
    ((((buf.set! (o + 4) d4).set! (o + 3) d3).set! (o + 2) d2).set! (o + 1) d1).set! o d0

private structure CardPoolItem where
  widRef : IO.Ref Int
  root : Handle
  hdr : Handle
  title : Handle
  shift : Handle
  tiles : Array TileHandles
  attachedRef : IO.Ref Bool

private structure ChatSlot where
  root : Handle
  tb : Handle
  img : Handle
  kind : Nat
  lastTurnRef : IO.Ref Int
  lastNowRef : IO.Ref Nat
  tableShownRef : IO.Ref Nat
  tableRows : Array Handle

private def makePatchworkScreen (ids : Ids) (sw : Swatches) (cls : CustomClasses) (tier : Nat) (useSignals : Bool) : IO Screen := do
  if useSignals then initSignals 64
  let tidx := (Nat.max 1 (Nat.min 20 tier)) - 1
  let tw := WALL_W[tidx]!; let th := WALL_H[tidx]!
  let areaH := WIN_HEIGHT - 56.0 - WALL_CLOCK_HEIGHT
  let pw := Float.floor ((WIN_WIDTH - CHAT_WIDTH) / PW_PATCH_COLUMNS.toFloat)
  let ph := Float.floor (areaH / PW_PATCH_ROWS.toFloat)
  let ptCols := Nat.max 1 (Float.floor ((pw - PW_GAP) / (tw + PW_GAP))).toUInt64.toNat
  let ptRows := Nat.max 1 (Float.floor ((ph - PW_GAP) / (th + PW_GAP))).toUInt64.toNat
  let pad := th * 0.06
  let ptCount := ptCols * ptRows

  let clock ← makeText ids WALL_CLOCK_TEXT sw.white false
  setThickness clock ids.pMargin 8.0 0.0 8.0 0.0; let _ ← Abi.setI64 clock ids.pValign VALIGN_CENTER; let _ ← Abi.setI64 clock ids.pGridRow 1
  let patches ← Abi.create ids.tCanvas

  -- 0. Still
  let p0 ← makePatchBox ids pw ph
  for i in [:ptCount] do
    let tb ← makeTile ids sw tw th th pad sw.palette[i % 8]! (Int.ofNat i) false
    let _ ← Abi.setF64 tb.root ids.pCleft (PW_GAP + (i % ptCols).toFloat * (tw + PW_GAP))
    let _ ← Abi.setF64 tb.root ids.pCtop (PW_GAP + (i / ptCols).toFloat * (th + PW_GAP))
    let _ ← Abi.addChild p0 tb.root; let _ ← Abi.release tb.root
  let _ ← Abi.setF64 p0 ids.pCleft 0.0; let _ ← Abi.setF64 p0 ids.pCtop 0.0; let _ ← Abi.addChild patches p0; let _ ← Abi.release p0

  -- 1. Charts
  let p1 ← makePatchBox ids pw ph
  let chc := Nat.max 1 (ptCols / 2); let chr_ := Nat.max 1 (ptRows / 2)
  let chw := 2.0 * tw + PW_GAP; let chh := 2.0 * th + PW_GAP
  let step := chw / (PW_CHART_POINTS - 1).toFloat
  let mut geoms : Array Handle := #[]; let mut pens : Array Int64 := #[]
  for i in [:chc * chr_] do
    let ox := PW_GAP + (i % chc).toFloat * (chw + PW_GAP)
    let oy := PW_GAP + (i / chc).toFloat * (chh + PW_GAP)
    let pb ← Abi.pathBegin FERRO_FILL_NONZERO
    let fi := i.toFloat
    for pt in [:PW_CHART_POINTS] do
      let at_ := pt.toFloat * 0.125
      let val := 0.5 + 0.38 * Float.sin (at_ * 0.32 + fi * 0.77) + 0.08 * Float.sin (at_ * 1.7 + fi)
      let px := ox + pt.toFloat * step; let py := oy + chh * (1.0 - val)
      if pt == 0 then let _ ← Abi.pathFigure pb px py false else let _ ← Abi.pathLineTo pb px py
    let _ ← Abi.pathEndFigure pb false
    geoms := geoms.push (← Abi.pathFinish pb); pens := pens.push sw.drawChartPens[i % 8]!
  cls.chartsPoolRef.modify (·.push ⟨geoms, pens⟩)
  let chObj ← Abi.create cls.chartsCls; let _ ← Abi.setF64 chObj ids.pWidth pw; let _ ← Abi.setF64 chObj ids.pHeight ph
  let _ ← Abi.objectSetData chObj (USize.ofNat (← cls.chartsPoolRef.get).size) 0; let _ ← Abi.addChild p1 chObj; let _ ← Abi.release chObj
  let _ ← Abi.setF64 p1 ids.pCleft pw; let _ ← Abi.setF64 p1 ids.pCtop 0.0; let _ ← Abi.addChild patches p1; let _ ← Abi.release p1

  -- 2. Recolor
  let p2 ← makePatchBox ids pw ph
  let mut recolorTiles : Array Handle := #[]
  for i in [:ptCount] do
    let c := (i + (i / ptCols) / ptRows) % 8
    let tb ← makeTile ids sw tw th th pad sw.palette[c]! (Int.ofNat i) false
    let _ ← Abi.setF64 tb.root ids.pCleft (PW_GAP + (i % ptCols).toFloat * (tw + PW_GAP))
    let _ ← Abi.setF64 tb.root ids.pCtop (PW_GAP + (i / ptCols).toFloat * (th + PW_GAP))
    let _ ← Abi.addChild p2 tb.root; recolorTiles := recolorTiles.push tb.root
  let _ ← Abi.setF64 p2 ids.pCleft (pw * 2.0); let _ ← Abi.setF64 p2 ids.pCtop 0.0; let _ ← Abi.addChild patches p2; let _ ← Abi.release p2

  -- 3. Cards
  let cardsPatch ← makePatchBox ids pw ph
  let cr := Nat.max 1 (ptRows / 4); let ch := th + cr.toFloat * (th + PW_GAP)
  let sl := Nat.max 1 ((ph - PW_GAP) / (ch + PW_GAP)).toUInt64.toNat
  let cardPlaces := sl + 1
  let cardMovesRef ← IO.mkRef (-1 : Int)
  let cardPlacedRef ← IO.mkRef (Array.replicate cardPlaces (-1 : Int))
  let mut cardPool : Array CardPoolItem := #[]
  for _ in [:cardPlaces] do
    let title ← makeText ids (th * 0.30) sw.white true
    let hdr ← Abi.create ids.tBorder; let _ ← Abi.setF64 hdr ids.pWidth (ptCols.toFloat * tw + (ptCols - 1).toFloat * PW_GAP); let _ ← Abi.setF64 hdr ids.pHeight th
    setCorner ids hdr WALL_CORNER; setThickness hdr ids.pPadding pad pad pad pad; let _ ← Abi.setBool hdr ids.pClip true; let _ ← Abi.addChild hdr title
    let rootC ← Abi.create ids.tStack; let _ ← Abi.setF64 rootC ids.pSpacing PW_GAP; setThickness rootC ids.pMargin PW_GAP 0.0 PW_GAP 0.0
    let shift ← Abi.create ids.tTranslate; let _ ← Abi.setHandle rootC ids.pRtransform shift; let _ ← Abi.addChild rootC hdr
    let mut tiles : Array TileHandles := #[]
    for _ in [:cr] do
      let line ← Abi.create ids.tStack; let _ ← Abi.setI64 line ids.pOrient ORIENT_HORIZONTAL; let _ ← Abi.setF64 line ids.pSpacing PW_GAP
      for _ in [:ptCols] do
        let tile ← makeTile ids sw tw th th pad 0 (-1) true; let _ ← Abi.addChild line tile.root; tiles := tiles.push tile
      let _ ← Abi.addChild rootC line; let _ ← Abi.release line
    cardPool := cardPool.push ⟨← IO.mkRef (-1), rootC, hdr, title, shift, tiles, ← IO.mkRef false⟩
  let _ ← Abi.setF64 cardsPatch ids.pCleft 0.0; let _ ← Abi.setF64 cardsPatch ids.pCtop ph; let _ ← Abi.addChild patches cardsPatch

  -- 4. Reorder
  let p4 ← makePatchBox ids pw ph
  let reorderCount := Nat.max 1 ((ptCount * 2) / 5)
  let reorderSwappedRef ← IO.mkRef (-1 : Int)
  let reorderWrap ← Abi.create ids.tWrap; let _ ← Abi.setF64 reorderWrap ids.pItemSp PW_GAP; let _ ← Abi.setF64 reorderWrap ids.pLineSp PW_GAP
  for i in [:reorderCount] do
    let h : UInt32 := i.toUInt32 * 2654435761
    let units := ((h >>> 22).toNat % 3) + 1
    let tb ← makeTile ids sw (units.toFloat * tw + (units - 1).toFloat * PW_GAP) th th pad sw.palette[i % 8]! (Int.ofNat i) false
    let _ ← Abi.addChild reorderWrap tb.root; let _ ← Abi.release tb.root
  let rf ← Abi.create ids.tBorder; let _ ← Abi.setF64 rf ids.pWidth pw; let _ ← Abi.setF64 rf ids.pHeight ph
  setThickness rf ids.pPadding PW_GAP PW_GAP PW_GAP PW_GAP; let _ ← Abi.addChild rf reorderWrap; let _ ← Abi.addChild p4 rf; let _ ← Abi.release rf
  let _ ← Abi.setF64 p4 ids.pCleft pw; let _ ← Abi.setF64 p4 ids.pCtop ph; let _ ← Abi.addChild patches p4; let _ ← Abi.release p4

  -- 5. Deep
  let p5 ← makePatchBox ids pw ph
  let deepCols := chc; let deepRows := chr_
  let mut deepNumbers : Array Handle := #[]
  for i in [:chc * chr_] do
    let num ← makeText ids (th * 0.30) sw.white true
    let _ ← Abi.setStr num ids.pText (padZero ((i * 7 + (i / chc) / chr_) % 1000) 3)
    let mut inner := num
    for lvOff in [:PW_DEPTH] do
      let lv := PW_DEPTH - 1 - lvOff
      let nest ← Abi.create ids.tBorder; let _ ← Abi.setHandle nest ids.pBg sw.palette[(i + lv) % 8]!
      setThickness nest ids.pPadding pad pad pad pad; let _ ← Abi.addChild nest inner
      if inner != num then let _ ← Abi.release inner
      inner := nest
    let _ ← Abi.setF64 inner ids.pWidth chw; let _ ← Abi.setF64 inner ids.pHeight chh
    let _ ← Abi.setF64 inner ids.pCleft (PW_GAP + (i % chc).toFloat * (chw + PW_GAP)); let _ ← Abi.setF64 inner ids.pCtop (PW_GAP + (i / chc).toFloat * (chh + PW_GAP))
    let _ ← Abi.addChild p5 inner; let _ ← Abi.release inner; deepNumbers := deepNumbers.push num
  let _ ← Abi.setF64 p5 ids.pCleft (pw * 2.0); let _ ← Abi.setF64 p5 ids.pCtop ph; let _ ← Abi.addChild patches p5; let _ ← Abi.release p5

  -- 6. Scroll
  let p6 ← makePatchBox ids pw ph
  let scrollTotal := 100000 / Nat.max 1 ptCols; let scrollVisible := ptRows
  let scrollLastFirstRef ← IO.mkRef (0 : Nat)
  let scrollStack ← Abi.create ids.tStack; setThickness scrollStack ids.pMargin 0.0 PW_GAP 0.0 0.0
  let scrollEncRef ← IO.mkRef (FrameEncoder.empty 8192)
  let mut initScrollRows : Array Handle := #[]
  for r in [:scrollVisible] do
    let h ← makeScrollRowBatched ids scrollEncRef ptCols tw th r
    let _ ← Abi.addChild scrollStack h; initScrollRows := initScrollRows.push h
  let scrollRowsRef ← IO.mkRef initScrollRows
  let _ ← Abi.addChild p6 scrollStack; let _ ← Abi.setF64 p6 ids.pCleft 0.0; let _ ← Abi.setF64 p6 ids.pCtop (ph * 2.0); let _ ← Abi.addChild patches p6; let _ ← Abi.release p6

  -- 7. Paragraph (zero-copy FBIP ByteArray)
  let p7 ← makePatchBox ids pw ph
  let paraWords := ptCount * 3
  let paraChangedRef ← IO.mkRef (0 : Nat)
  let paraLen := if paraWords > 0 then paraWords * 6 - 1 else 0
  let mut pbuf := ByteArray.mk (Array.replicate paraLen 32)
  for w in [:paraWords] do
    pbuf := paraPatch pbuf w (if w == 0 then 0 else w)
  let paraBufRef ← IO.mkRef pbuf
  let paraText ← makeText ids (th * 0.30) sw.white false
  let _ ← Abi.setF64 paraText ids.pLineHeight (th * 0.30 * 1.4); let _ ← Abi.setF64 paraText ids.pWidth (pw - 2.0 * PW_GAP)
  let _ ← Abi.setI64 paraText ids.pWrapping WRAP_WRAP; let _ ← Abi.setF64 paraText ids.pCleft PW_GAP; let _ ← Abi.setF64 paraText ids.pCtop PW_GAP
  let _ ← Abi.setStrBytes paraText ids.pText (← paraBufRef.get)
  let _ ← Abi.addChild p7 paraText; let _ ← Abi.setF64 p7 ids.pCleft pw; let _ ← Abi.setF64 p7 ids.pCtop (ph * 2.0); let _ ← Abi.addChild patches p7; let _ ← Abi.release p7

  -- 8. Pile
  let p8 ← makePatchBox ids pw ph
  let pic := Nat.max 1 (ptCols - 1); let pir := Nat.max 1 (ptRows - 1)
  let pileCount := pic * pir
  let mut pileTiles : Array Handle := #[]
  for i in [:pileCount] do
    let tb ← makeTile ids sw chw chh th 0.0 sw.pileTrans[i % 8]! (Int.ofNat i) false
    let _ ← Abi.setF64 tb.root ids.pCleft (PW_GAP + (i % pic).toFloat * (tw + PW_GAP)); let _ ← Abi.setF64 tb.root ids.pCtop (PW_GAP + (i / pic).toFloat * (th + PW_GAP))
    let _ ← Abi.addChild p8 tb.root; pileTiles := pileTiles.push tb.root
  let pileOpaqueRef ← IO.mkRef (0 : Nat)
  let _ ← Abi.setHandle pileTiles[0]! ids.pBg sw.pileOpaque
  let _ ← Abi.setF64 p8 ids.pCleft (pw * 2.0); let _ ← Abi.setF64 p8 ids.pCtop (ph * 2.0); let _ ← Abi.addChild patches p8; let _ ← Abi.release p8

  -- 9. Chat pane
  let mut chatGifBmps : Array Handle := #[]
  for f in [:8] do
    chatGifBmps := chatGifBmps.push (← Abi.bitmapFromPixels 32 32 FERRO_PIXEL_RGBA8888 FERRO_ALPHA_OPAQUE 128 (makeGifBytes f))
  let chatListStack ← Abi.create ids.tStack; setThickness chatListStack ids.pMargin 8.0 8.0 8.0 0.0
  let mut chatSlots : Array ChatSlot := #[]
  let chatTokenCountRef ← IO.mkRef (0 : Nat)
  let chatLastBlockRef ← IO.mkRef (-1 : Int)
  for i in [:CHAT_TURN_LEN] do
    let k := chatBlockKind i
    if k == CHAT_KIND_USER then
      let tb ← makeText ids CHAT_TEXT sw.white false; let _ ← Abi.setStr tb ids.pText CHAT_TEXTS[i]!
      let _ ← Abi.setF64 tb ids.pLineHeight (CHAT_TEXT * 1.4); let _ ← Abi.setI64 tb ids.pWrapping WRAP_WRAP
      let b ← Abi.create ids.tBorder; let _ ← Abi.setHandle b ids.pBg sw.chatUser; setCorner ids b 10.0
      setThickness b ids.pPadding 10.0 6.0 10.0 6.0; let _ ← Abi.setI64 b ids.pHalign HALIGN_RIGHT; setThickness b ids.pMargin 0.0 0.0 0.0 8.0
      let _ ← Abi.addChild b tb; chatSlots := chatSlots.push ⟨b, tb, 0, k, ← IO.mkRef (-1), ← IO.mkRef 999999, ← IO.mkRef 0, #[]⟩
    else if k == CHAT_KIND_HEADING || k == CHAT_KIND_PARAGRAPH then
      let sz := if k == CHAT_KIND_HEADING then CHAT_HEADING_TEXT else CHAT_TEXT
      let tb ← makeText ids sz sw.white (k == CHAT_KIND_HEADING); let _ ← Abi.setF64 tb ids.pLineHeight (sz * 1.4); let _ ← Abi.setI64 tb ids.pWrapping WRAP_WRAP
      setThickness tb ids.pMargin 0.0 0.0 0.0 8.0; chatSlots := chatSlots.push ⟨tb, tb, 0, k, ← IO.mkRef (-1), ← IO.mkRef 999999, ← IO.mkRef 0, #[]⟩
    else if k == CHAT_KIND_CODE then
      let tb ← makeText ids CHAT_CODE_TEXT sw.white false; let _ ← Abi.setF64 tb ids.pLineHeight (CHAT_CODE_TEXT * 1.4); let _ ← Abi.setI64 tb ids.pWrapping WRAP_WRAP
      let b ← Abi.create ids.tBorder; let _ ← Abi.setHandle b ids.pBg sw.chatPanel; setCorner ids b 6.0
      setThickness b ids.pPadding 8.0 8.0 8.0 8.0; setThickness b ids.pMargin 0.0 0.0 0.0 8.0
      let _ ← Abi.addChild b tb; chatSlots := chatSlots.push ⟨b, tb, 0, k, ← IO.mkRef (-1), ← IO.mkRef 999999, ← IO.mkRef 0, #[]⟩
    else if k == CHAT_KIND_GIF then
      let img ← Abi.create ids.tImage; let _ ← Abi.setF64 img ids.pWidth CHAT_GIF_SIZE; let _ ← Abi.setF64 img ids.pHeight CHAT_GIF_SIZE
      let _ ← Abi.setHandle img ids.pSource chatGifBmps[0]!; setThickness img ids.pMargin 0.0 0.0 0.0 8.0
      chatSlots := chatSlots.push ⟨img, 0, img, k, ← IO.mkRef (-1), ← IO.mkRef 999999, ← IO.mkRef 0, #[]⟩
    else if k == CHAT_KIND_BUTTONS then
      let row ← Abi.create ids.tStack; let _ ← Abi.setI64 row ids.pOrient ORIENT_HORIZONTAL; let _ ← Abi.setF64 row ids.pSpacing 6.0; setThickness row ids.pMargin 0.0 0.0 0.0 8.0
      for lblS in #["Apply", "Show diff", "Dismiss"] do
        let btn ← Abi.create ids.tButton; let _ ← Abi.setStr btn ids.pContent lblS; let _ ← Abi.addChild row btn; let _ ← Abi.release btn
      chatSlots := chatSlots.push ⟨row, 0, 0, k, ← IO.mkRef (-1), ← IO.mkRef 999999, ← IO.mkRef 0, #[]⟩
    else
      let st ← Abi.create ids.tStack; setThickness st ids.pMargin 0.0 0.0 0.0 8.0
      let mut trows : Array Handle := #[]
      for r in [:6] do
        let line ← Abi.create ids.tGrid; let _ ← Abi.setStr line ids.pColDefs "*,*,*,*"
        for c in [:4] do
          let cell ← makeText ids CHAT_CODE_TEXT sw.white (r == 0); let _ ← Abi.setStr cell ids.pText TABLE_CELLS[r]![c]!
          let _ ← Abi.setF64 cell ids.pLineHeight (CHAT_CODE_TEXT * 1.4); let _ ← Abi.setI64 cell ids.pGridCol (Int64.ofNat c); let _ ← Abi.addChild line cell; let _ ← Abi.release cell
        let b ← Abi.create ids.tBorder
        if r == 0 || (r % 2) == 1 then let _ ← Abi.setHandle b ids.pBg sw.chatPanel
        setThickness b ids.pPadding 6.0 3.0 6.0 3.0; let _ ← Abi.addChild b line; let _ ← Abi.release line; trows := trows.push b
      chatSlots := chatSlots.push ⟨st, 0, 0, k, ← IO.mkRef (-1), ← IO.mkRef 999999, ← IO.mkRef 0, trows⟩

  let chatScroller ← Abi.create ids.tScroller; let _ ← Abi.setI64 chatScroller ids.pVscroll SCROLL_HIDDEN; let _ ← Abi.setI64 chatScroller ids.pHscroll SCROLL_DISABLED
  let _ ← Abi.addChild chatScroller chatListStack
  let chatSpinnerTilt ← Abi.create ids.tRotate
  let sp ← Abi.create ids.tBorder; let _ ← Abi.setF64 sp ids.pWidth CHAT_SPINNER_SIZE; let _ ← Abi.setF64 sp ids.pHeight CHAT_SPINNER_SIZE
  setCorner ids sp (CHAT_SPINNER_SIZE * 0.5); let _ ← Abi.setHandle sp ids.pBorderBrush sw.palette[5]!; setThickness sp ids.pBorderThick 2.5 2.5 2.5 2.5
  let _ ← Abi.setHandle sp ids.pRtransform chatSpinnerTilt
  let chatStatusTb ← makeText ids CHAT_TEXT sw.white false; let _ ← Abi.setF64 chatStatusTb ids.pLineHeight (CHAT_TEXT * 1.4)
  let sline ← Abi.create ids.tStack; let _ ← Abi.setI64 sline ids.pOrient ORIENT_HORIZONTAL; let _ ← Abi.setF64 sline ids.pSpacing 6.0
  setThickness sline ids.pMargin 8.0 0.0 8.0 0.0; let _ ← Abi.setI64 sline ids.pValign VALIGN_CENTER
  let _ ← Abi.addChild sline sp; let _ ← Abi.addChild sline chatStatusTb; let _ ← Abi.release sp
  let sbar ← Abi.create ids.tBorder; let _ ← Abi.setHandle sbar ids.pBg sw.chatPanel; let _ ← Abi.setI64 sbar ids.pGridRow 1; let _ ← Abi.addChild sbar sline; let _ ← Abi.release sline
  let croot ← Abi.create ids.tGrid; let _ ← Abi.setF64 croot ids.pWidth CHAT_WIDTH; let _ ← Abi.setHandle croot ids.pBg sw.chatBg
  let _ ← Abi.setStr croot ids.pRowDefs "*,28"; let _ ← Abi.setI64 croot ids.pGridCol 1; let _ ← Abi.addChild croot chatScroller; let _ ← Abi.addChild croot sbar; let _ ← Abi.release sbar
  let body ← Abi.create ids.tGrid; let _ ← Abi.setStr body ids.pColDefs "*,320"; let _ ← Abi.setI64 body ids.pGridRow 2
  let _ ← Abi.addChild body patches; let _ ← Abi.addChild body croot; let _ ← Abi.release patches; let _ ← Abi.release croot
  let root ← Abi.create ids.tGrid; let _ ← Abi.setHandle root ids.pBg sw.wallBg; let _ ← Abi.setStr root ids.pRowDefs "56,24,*"
  let top ← makeTopBar ids sw "Patchwork"; let _ ← Abi.addChild root top; let _ ← Abi.addChild root clock; let _ ← Abi.addChild root body
  let _ ← Abi.release top; let _ ← Abi.release body

  let sigOpt ← if useSignals then do
    let sClk ← SharedSlot.newString ""; let _ ← sClk.bindTo clock ids.pText
    let sSpin ← SharedSlot.newFloat 0.0; let _ ← sSpin.bindTo chatSpinnerTilt ids.pAngle
    pure (some (sClk, sSpin))
  else pure none

  let bindChatSlot : ChatSlot → Nat → Nat → IO Unit := fun slot blockIdx shown => do
    let k := slot.kind
    if k == CHAT_KIND_HEADING || k == CHAT_KIND_PARAGRAPH || k == CHAT_KIND_CODE then
      let full := CHAT_TEXTS[blockIdx % CHAT_TURN_LEN]!
      let flen := full.length
      let now := if shown >= flen then flen else Nat.min flen (shown * CHAT_TOKEN_CHARS)
      let turn := Int.ofNat (blockIdx / CHAT_TURN_LEN)
      if (← slot.lastTurnRef.get) == turn && (← slot.lastNowRef.get) == now then return
      slot.lastTurnRef.set turn; slot.lastNowRef.set now
      let pfx := if k == CHAT_KIND_CODE then s!"// #{padZero (turn.toNat % 100000) 5}\n" else s!"#{padZero (turn.toNat % 100000) 5} "
      let _ ← Abi.setStr slot.tb ids.pText (pfx ++ full.take now)
    else if k == CHAT_KIND_TABLE then
      let cnt := Nat.min 6 shown
      let mut cur ← slot.tableShownRef.get
      while cur > cnt do
        cur := cur - 1; let _ ← Abi.removeChild slot.root slot.tableRows[cur]!
      while cur < cnt do
        let _ ← Abi.addChild slot.root slot.tableRows[cur]!; cur := cur + 1
      slot.tableShownRef.set cur

  let onFrame : Nat → IO Unit := fun frame => do
    let clk := s!"frame {padZero frame 6}"
    let spin := frame.toFloat * CHAT_SPIN_DEGREES
    match sigOpt with
    | some (sClk, sSpin) => sClk.setString clk; sSpin.setFloat spin
    | none => let _ ← Abi.setStr clock ids.pText clk; let _ ← Abi.setF64 chatSpinnerTilt ids.pAngle spin

    -- 2. Recolor
    let rf := ((ptRows - (frame % ptRows)) % ptRows) * ptCols
    for idx in [rf : rf + ptCols] do
      let c := (idx + (idx / ptCols + frame) / ptRows) % 8
      let _ ← Abi.setHandle recolorTiles[idx]! ids.pBg sw.palette[c]!

    -- 3. Cards
    let moves := Int.ofNat (frame / PW_CARD_FRAMES)
    if moves != (← cardMovesRef.get) then
      cardMovesRef.set moves
      let begun := moves.toNat * PW_CARD_FRAMES
      let mut wanted : Array Int := Array.mkEmpty cardPlaces
      for p in [:cardPlaces] do
        let (wid, _, ok) := cardsPlace sl ch p begun
        wanted := wanted.push (if ok then wid else -1)
      for pc in cardPool do
        if (← pc.attachedRef.get) then
          let pwId ← pc.widRef.get
          if !(wanted.contains pwId) then
            let _ ← Abi.removeChild cardsPatch pc.root; pc.attachedRef.set false; pc.widRef.set (-1)
      let totalT := ptCols * cr
      let mut placed ← cardPlacedRef.get
      for p in [:cardPlaces] do
        let wid := wanted[p]!
        if wid < 0 then
          placed := placed.set! p (-1)
        else
          let mut found : Int := -1
          for pi in [:cardPlaces] do
            if let some pc := cardPool[pi]? then
              if (← pc.attachedRef.get) && (← pc.widRef.get) == wid then
                found := Int.ofNat pi; break
          if found < 0 then
            for pi in [:cardPlaces] do
              if let some pc := cardPool[pi]? then
                if !(← pc.attachedRef.get) then
                  found := Int.ofNat pi; break
            if found >= 0 then
              if let some pc := cardPool[found.toNat]? then
                pc.widRef.set wid
                let wu := wid.toNat
                let _ ← Abi.setHandle pc.hdr ids.pBg sw.gradientEnd[wu % 8]!
                let _ ← Abi.setStr pc.title ids.pText s!"Group {padZero (wu % 100000) 5}"
                for i in [:pc.tiles.size] do
                  let tidx := (wu * totalT + i) % 100000
                  bindTile ids sw pc.tiles[i]! tidx sw.palette[tidx % 8]!
                let _ ← Abi.addChild cardsPatch pc.root; pc.attachedRef.set true
          if found >= 0 then
            if let some pc := cardPool[found.toNat]? then
              let _ ← Abi.setI64 pc.root ids.pZindex (Int64.ofNat p)
          placed := placed.set! p found
      cardPlacedRef.set placed
    let placed ← cardPlacedRef.get
    for p in [:cardPlaces] do
      let pi := placed[p]!
      if pi >= 0 then
        if let some pc := cardPool[pi.toNat]? then
          let (_, top, ok) := cardsPlace sl ch p frame
          let _ ← Abi.setF64 pc.shift ids.pY (if ok then top else -ch)

    -- 4. Reorder
    if reorderCount >= 2 then
      let swap := Int.ofNat ((frame * PW_JUMP) % (reorderCount - 1))
      let prev ← reorderSwappedRef.get
      if swap != prev then
        if prev >= 0 then let _ ← Abi.panelMoveChild reorderWrap (Int64.ofNat prev.toNat) (Int64.ofNat (prev.toNat + 1))
        let _ ← Abi.panelMoveChild reorderWrap (Int64.ofNat swap.toNat) (Int64.ofNat (swap.toNat + 1))
        reorderSwappedRef.set swap

    -- 5. Deep
    let df := ((deepRows - (frame % deepRows)) % deepRows) * deepCols
    for idx in [df : df + deepCols] do
      let num := (idx * 7 + (idx / deepCols + frame) / deepRows) % 1000
      let _ ← Abi.setStr deepNumbers[idx]! ids.pText (padZero num 3)

    -- 6. Scroll
    let span := if scrollTotal > scrollVisible then scrollTotal - scrollVisible else 0
    let first := frame % (span + 1)
    let lastFirst ← scrollLastFirstRef.get
    if first != lastFirst then
      let mut srows ← scrollRowsRef.get
      if first == lastFirst + 1 && scrollVisible > 0 then
        let old := srows[0]!
        let _ ← Abi.frameClear old; let _ ← Abi.removeChild scrollStack old; let _ ← Abi.release old
        let nr ← makeScrollRowBatched ids scrollEncRef ptCols tw th (first + scrollVisible - 1)
        let _ ← Abi.addChild scrollStack nr
        srows := (srows.eraseIdx! 0).push nr
      else
        for old in srows do
          let _ ← Abi.frameClear old; let _ ← Abi.removeChild scrollStack old; let _ ← Abi.release old
        srows := #[]
        for r in [:scrollVisible] do
          let nr ← makeScrollRowBatched ids scrollEncRef ptCols tw th (first + r)
          let _ ← Abi.addChild scrollStack nr; srows := srows.push nr
      scrollRowsRef.set srows
      scrollLastFirstRef.set first

    -- 7. Paragraph (FBIP in-place ByteArray patch + zero-copy setStrBytes)
    let oldCh ← paraChangedRef.get
    let newCh := (frame * PW_JUMP) % (Nat.max 1 paraWords)
    paraChangedRef.set newCh
    paraBufRef.modify fun buf =>
      let b1 := paraPatch buf oldCh oldCh
      paraPatch b1 newCh (frame % 100000)
    let _ ← Abi.setStrBytes paraText ids.pText (← paraBufRef.get)

    -- 8. Pile
    let oldPo ← pileOpaqueRef.get
    let _ ← Abi.setHandle pileTiles[oldPo]! ids.pBg sw.pileTrans[oldPo % 8]!
    let newPo := (frame * PW_JUMP) % pileCount
    pileOpaqueRef.set newPo
    let _ ← Abi.setHandle pileTiles[newPo]! ids.pBg sw.pileOpaque

    -- 9. Chat
    if let some gifSlot := chatSlots[11]? then
      let _ ← Abi.setHandle gifSlot.img ids.pSource chatGifBmps[(frame / CHAT_GIF_HOLD) % 8]!
    chatTokenCountRef.modify (· + CHAT_TOKENS_PER_FRAME)
    let (cnt, blk, shw) := chatTokenAfter (← chatTokenCountRef.get)
    let doing := CHAT_DOING[chatBlockKind (blk % CHAT_TURN_LEN)]!
    let _ ← Abi.setStr chatStatusTb ids.pText s!"{doing}... ({padZero (cnt % 1000000) 6} tokens)"
    let before ← chatLastBlockRef.get; chatLastBlockRef.set (Int.ofNat blk)
    if before >= 0 && before != Int.ofNat blk then
      if let some slt := chatSlots[before.toNat % CHAT_TURN_LEN]? then
        bindChatSlot slt before.toNat 999999
    if blk < CHAT_TURN_LEN && Int.ofNat blk > before then
      let startB := if before < 0 then 0 else before.toNat + 1
      let endB := Nat.min (blk + 1) CHAT_TURN_LEN
      for b in [startB : endB] do
        if let some slt := chatSlots[b]? then
          let _ ← Abi.addChild chatListStack slt.root
    if let some slt := chatSlots[blk % CHAT_TURN_LEN]? then
      bindChatSlot slt blk shw
    let _ ← Abi.setStr chatScroller ids.pOffset "0,100000"

    if useSignals then let _ ← applySignals

  onFrame 0
  pure ⟨root, onFrame⟩

private structure OvertimeStats where
  meanMs : Float
  p50 : Float
  p95 : Float
  p99 : Float
  maxMs : Float
  worstWin : Float
  drift : Float
  spikePct : Float
  spikeCount : Nat

private def computeOvertime (samples : Array Float) : OvertimeStats :=
  let n := samples.size
  if n == 0 then ⟨0, 0, 0, 0, 0, 0, 1.0, 0, 0⟩
  else Id.run do
    let s := samples.qsort (· < ·)
    let mut total := 0.0
    for x in samples do total := total + x
    let meanMs := total / n.toFloat
    let p50 := s[n / 2]!
    let i95 := Nat.min (n - 1) (Float.ceil ((n - 1).toFloat * 0.95)).toUInt64.toNat
    let i99 := Nat.min (n - 1) (Float.ceil ((n - 1).toFloat * 0.99)).toUInt64.toNat
    let p95 := s[i95]!; let p99 := s[i99]!; let maxMs := s[n - 1]!
    let win := Nat.min ROLLING_WINDOW n
    let mut wsum := 0.0
    for i in [:win] do wsum := wsum + samples[i]!
    let mut worst := wsum / win.toFloat
    for i in [win : n] do
      wsum := wsum + samples[i]! - samples[i - win]!
      let m := wsum / win.toFloat
      if m > worst then worst := m
    let q := Nat.max 1 (n / 4)
    let mut esum := 0.0; let mut lsum := 0.0
    for i in [:q] do
      esum := esum + samples[i]!
      lsum := lsum + samples[n - q + i]!
    let early := esum / q.toFloat; let late := lsum / q.toFloat
    let drift := if early > 1e-6 then late / early else 1.0
    let thresh := if p50 * 2.0 > p50 + 4.0 then p50 * 2.0 else p50 + 4.0
    let mut spikes := 0
    for x in samples do if x > thresh then spikes := spikes + 1
    pure ⟨meanMs, p50, p95, p99, maxMs, worst, drift, spikes.toFloat * 100.0 / n.toFloat, spikes⟩

private def envNat (name : String) (fallback : Nat) : IO Nat := do
  match (← IO.getEnv name) with
  | some s => pure (s.toNat?.getD fallback)
  | none => pure fallback

private def envFloat (name : String) (fallback : Float) : IO Float := do
  match (← IO.getEnv name) with
  | some s =>
    match s.splitOn "." with
    | [a] => pure ((a.toNat?.map (·.toFloat)).getD fallback)
    | [a, b] =>
      match a.toNat?, b.toNat? with
      | some ia, some ib => pure (ia.toFloat + ib.toFloat / (Nat.pow 10 b.length).toFloat)
      | _, _ => pure fallback
    | _ => pure fallback
  | none => pure fallback

def main : IO Unit := do
  let scenario := (← IO.getEnv "PERF_SCENARIO").getD "gauntlet"
  let defTier := if scenario == "wall" then 20 else if scenario == "patchwork" then 17 else 16
  let tier ← envNat "PERF_TIER" defTier
  let mode := (← IO.getEnv "PERF_MODE").getD "direct"
  let useSignals := mode == "signals"
  let warmup ← envNat "GATE_WARMUP" 60
  let frames ← envNat "GATE_FRAMES" 240
  let scale ← envFloat "GATE_SCALE" 2.0
  let capturePath := (← IO.getEnv "PERF_CAPTURE_PATH").getD ""

  Abi.check (← Abi.headlessInit 0 0)
  let ids ← loadIds
  let sw ← makeSwatches ids
  let cls ← registerClasses

  let window ← Abi.create ids.tWindow
  let tSetup0 ← Abi.monoNs
  let scr ←
    if scenario == "wall" then makeWallScreen ids sw tier useSignals
    else if scenario == "patchwork" then makePatchworkScreen ids sw cls tier useSignals
    else makeGauntletScreen ids sw cls tier scale useSignals

  let _ ← Abi.setHandle window ids.pContent scr.root; let _ ← Abi.showWindow window
  Abi.check (← Abi.headlessResize window WIN_WIDTH WIN_HEIGHT scale)
  let _ ← Abi.headlessRender window
  let setupMs := ((← Abi.monoNs) - tSetup0).toFloat / 1e6

  for k in [1 : warmup + 1] do
    scr.onFrame k; let _ ← Abi.headlessRender window
  let renderedBefore ← Abi.headlessRender window
  let mut mutS : Array Float := Array.mkEmpty frames
  let mut engS : Array Float := Array.mkEmpty frames
  let mut wallS : Array Float := Array.mkEmpty frames
  let mut renderedAfter := renderedBefore
  for i in [:frames] do
    let t0 ← Abi.monoNs
    scr.onFrame (warmup + 1 + i)
    let t1 ← Abi.monoNs
    renderedAfter ← Abi.headlessRender window
    let t2 ← Abi.monoNs
    mutS := mutS.push ((t1 - t0).toFloat / 1e6)
    engS := engS.push ((t2 - t1).toFloat / 1e6)
    wallS := wallS.push ((t2 - t0).toFloat / 1e6)

  if !capturePath.isEmpty then
    Abi.check (← Abi.headlessPngWrite window capturePath)

  let liveHandles ← Abi.handleCount
  let ms := computeOvertime mutS; let es := computeOvertime engS; let ws := computeOvertime wallS
  let fps := if ws.meanMs > 1e-6 then 1000.0 / ws.meanMs else 0.0
  let bench := s!"{scenario}/{tier}"
  IO.println (
    s!"LEAN4_GATE \{\"bench\":\"{bench}\",\"mode\":\"{mode}\",\"frames\":{frames},\"warmup\":{warmup},\"scale\":{fmtFixed scale 1}," ++
    s!"\"setup_ms\":{fmtFixed setupMs 2},\"mutate_ms_per_frame\":{fmtFixed ms.meanMs 4},\"engine_ms_per_frame\":{fmtFixed es.meanMs 4}," ++
    s!"\"wall_ms_per_frame\":{fmtFixed ws.meanMs 4},\"fps\":{fmtFixed fps 1},\"rendered\":{renderedAfter - renderedBefore},\"live_handles\":{liveHandles}," ++
    s!"\"wall_p50_ms\":{fmtFixed ws.p50 4},\"wall_p95_ms\":{fmtFixed ws.p95 4},\"wall_p99_ms\":{fmtFixed ws.p99 4},\"wall_max_ms\":{fmtFixed ws.maxMs 4}," ++
    s!"\"mutate_p95_ms\":{fmtFixed ms.p95 4},\"engine_p95_ms\":{fmtFixed es.p95 4},\"worst_window_ms\":{fmtFixed ws.worstWin 4}," ++
    s!"\"drift_ratio\":{fmtFixed ws.drift 4},\"spike_count\":{ws.spikeCount},\"spike_pct\":{fmtFixed ws.spikePct 2}}"
  )
  IO.println (
    s!"{bench} ({mode}, {(WIN_WIDTH * scale).toUInt64}x{(WIN_HEIGHT * scale).toUInt64}): setup={fmtFixed setupMs 2}ms | " ++
    s!"mutate={fmtFixed ms.meanMs 4}ms + engine={fmtFixed es.meanMs 4}ms = wall={fmtFixed ws.meanMs 4}ms ({fmtFixed fps 1} fps) | " ++
    s!"p50={fmtFixed ws.p50 4}ms p95={fmtFixed ws.p95 4}ms p99={fmtFixed ws.p99 4}ms max={fmtFixed ws.maxMs 4}ms worst16={fmtFixed ws.worstWin 4}ms " ++
    s!"drift={fmtFixed ws.drift 4}x spikes={fmtFixed ws.spikePct 2}% | handles={liveHandles}"
  )
  let _ ← Abi.release window
