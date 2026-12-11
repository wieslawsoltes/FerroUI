import FerroLean

/-!
  # FerroLean Executable Native Oracle (`ferroui-oracle`)

  Runs formally verified FerroLean core functions over a simple line-delimited
  command protocol (stdin -> stdout) so Rust differential tests in `ferroui-base`
  and `ferroui-view` can cross-check thousands of edge cases and randomized inputs
  directly against the Lean-proven specification in milliseconds!

  Protocol (one query per line, space-separated tokens, single-line response):
  - `frame_priority <prioI32> <frameType0..2>` -> `<encodedInt> <decodedPrioI32> <decodedType>`
  - `reeval_fixed <vLocal> <vAnim>`            -> `<value> <prioI32> <basePrioI32>`
  - `min_max <val> <min> <max>`                -> `<lo> <hi>` (values: `nan`, `inf`, or signed int)
  - `align <mode0..3> <avail> <size>`          -> `<offset>`
  - `grid_clamp <idx> <span> <count>`          -> `<clampedIdx> <clampedSpan>`
  - `grid_classify <starU0|1> <autoU0|1> <starV0|1>` -> `<group1..4>`
  - `grid_stars <avail> <w1,w2,...>`           -> `<a1,a2,...>`
  - `patch_list <old1,old2,...> <new1,new2,...>` -> `<res1,res2,...>`
  - `selector_meet <r1:0..4> <r2:0..4>`        -> `<rank0..4>`
  - `nth_child <idx1> <step> <offset>`         -> `<0|1>`
  - `can_focus <f0|1> <e0|1> <v0|1>`           -> `<0|1>`
-/

open FerroLean
open FerroLean.Properties
open FerroLean.Layout
open FerroLean.Layout.Panels
open FerroLean.Reactive
open FerroLean.Xaml
open FerroLean.Architecture
open FerroLean.Shaders
open FerroLean.Animation
open FerroLean.Input
open FerroLean.Virtualization
open FerroLean.Media
open FerroLean.Text

private def parseFVal (s : String) : FVal :=
  if s == "nan" then .nan
  else if s == "inf" then .posInf
  else .fin (s.toInt?.getD 0)

private def showFVal : FVal → String
  | .nan    => "nan"
  | .posInf => "inf"
  | .fin v  => toString v

private def parsePrio (s : String) : BindingPriority :=
  match s.toInt?.getD 2147483647 with
  | -1 => .animation
  | 0  => .localValue
  | 1  => .styleTrigger
  | 2  => .template
  | 3  => .style
  | 4  => .inherited
  | _  => .unset

private def parseFrameType (s : String) : FrameType :=
  match s.toNat?.getD 0 with
  | 0 => .style
  | 1 => .templatedParentTheme
  | _ => .theme

private def parseAlignment (s : String) : Alignment :=
  match s.toNat?.getD 0 with
  | 0 => .stretch
  | 1 => .start
  | 2 => .center
  | _ => .endAlign

private def parseSelectorRank (s : String) : SelectorMatchResult :=
  match s.toNat?.getD 0 with
  | 0 => .neverThisType
  | 1 => .neverThisInstance
  | 2 => .sometimes
  | 3 => .alwaysThisInstance
  | _ => .alwaysThisType

private def parseNatCsv (s : String) : List Nat :=
  if s.isEmpty || s == "-" then []
  else (s.splitOn ",").filterMap String.toNat?

private def showNatCsv (xs : List Nat) : String :=
  if xs.isEmpty then "-"
  else String.intercalate "," (xs.map toString)

private def handleLine (line : String) : String :=
  let parts := (line.trim.splitOn " ").filter (fun s => !s.isEmpty)
  match parts with
  | ["ping"] => "pong"
  | ["frame_priority", pStr, tStr] =>
    let fp := framePriorityEncode (parsePrio pStr) (parseFrameType tStr)
    let dp := framePriorityDecodePriority fp
    let dt := framePriorityDecodeType fp
    s!"{fp} {dp.toI32} {dt.toNat}"
  | ["reeval_fixed", vlStr, vaStr] =>
    let vl := vlStr.toInt?.getD 0
    let va := vaStr.toInt?.getD 0
    let animated := (EffectiveState.init vl .localValue).setValue va .animation
    match reevaluateFixed (some animated) [] with
    | some st => s!"{st.value} {st.priority.toI32} {st.basePriority.toI32}"
    | none    => "none"
  | ["min_max", vStr, mnStr, mxStr] =>
    let (lo, hi) := calcMinMax (parseFVal vStr) (parseFVal mnStr) (parseFVal mxStr)
    s!"{showFVal lo} {showFVal hi}"
  | ["align", mStr, avStr, szStr] =>
    let off := alignOffset (parseAlignment mStr) (avStr.toInt?.getD 0) (szStr.toInt?.getD 0)
    toString off
  | ["grid_clamp", iStr, sStr, cStr] =>
    let i := iStr.toNat?.getD 0
    let s := sStr.toNat?.getD 1
    let c := cStr.toNat?.getD 0
    s!"{clampGridIndex i c} {clampGridSpan i s c}"
  | ["grid_classify", su, au, sv] =>
    let g := classifyGridCell (su == "1") (au == "1") (sv == "1")
    match g with
    | .group1 => "1" | .group2 => "2" | .group3 => "3" | .group4 => "4"
  | ["grid_stars", avStr, wsStr] =>
    let av := avStr.toNat?.getD 0
    let ws := parseNatCsv wsStr
    showNatCsv (allocateStars ws av)
  | ["patch_list", oldStr, newStr] =>
    showNatCsv (patchListFixed (parseNatCsv oldStr) (parseNatCsv newStr))
  | ["selector_meet", r1, r2] =>
    toString (SelectorMatchResult.meet (parseSelectorRank r1) (parseSelectorRank r2)).rank
  | ["nth_child", idxStr, stepStr, offStr] =>
    let b := nthChildEval (idxStr.toInt?.getD 1) (stepStr.toInt?.getD 0) (offStr.toInt?.getD 0)
    if b then "1" else "0"
  | ["can_focus", f, e, v] =>
    if canFocus (f == "1") (e == "1") (v == "1") then "1" else "0"
  | ["coerce_offset", ext, vp, val] =>
    toString (coerceOffset (ext.toInt?.getD 0) (vp.toInt?.getD 0) (val.toInt?.getD 0))
  | ["extended_viewport", s, e, b, buf] =>
    let (es, ee) := extendedViewport (s.toInt?.getD 0) (e.toInt?.getD 0) (b.toInt?.getD 0) (buf.toInt?.getD 0)
    s!"{es} {ee}"
  | ["items_replaced", first, len, idx, cnt] =>
    let (rs, re) := itemsReplacedFixedRange (first.toInt?.getD 0) (len.toInt?.getD 0) (idx.toInt?.getD 0) (cnt.toInt?.getD 0)
    s!"{rs} {re}"
  | ["regular_snap", est, step, off] =>
    toString (regularSnapPrevFixed (est.toInt?.getD 0) (step.toInt?.getD 1) (off.toInt?.getD 0))
  | ["vello_reduction", d] =>
    toString (reductionFor (d.toNat?.getD 0))
  | ["std140_align", off, align] =>
    toString (alignUp (off.toNat?.getD 0) (align.toNat?.getD 16))
  | ["winui_corners", len, r1, r2] =>
    let (k1, k2) := winuiEdgeKeypoints (len.toNat?.getD 0) (r1.toNat?.getD 0) (r2.toNat?.getD 0)
    s!"{k1} {k2}"
  | ["aff_mat_det", m11, m12, m21, m22] =>
    let m : AffMat := ⟨m11.toInt?.getD 1, m12.toInt?.getD 0, m21.toInt?.getD 0, m22.toInt?.getD 1, 0, 0⟩
    toString m.det
  | ["shader_count"] =>
    toString allFerroShaders.length
  | ["text_unit_count"] =>
    toString allFerroTextUnits.length
  | ["utf16_surrogate", cp] =>
    let c := cp.toNat?.getD 65536
    let hi := utf16HighSurrogate c
    let lo := utf16LowSurrogate c
    s!"{hi} {lo} {utf16DecodeSurrogate hi lo}"
  | ["char_offset_utf16", lensStr, offStr] =>
    match charOffsetToUtf16 (parseNatCsv lensStr) (offStr.toNat?.getD 0) with
    | some u => toString u
    | none   => "none"
  | ["lb_measure_clamp", raw, sh, wr] =>
    toString (clampLineBreakMeasure (raw.toNat?.getD 0) (sh.toNat?.getD 0) (wr.toNat?.getD 0))
  | ["with_bidi_glyphs", oldL, newL, gsStr] =>
    showNatCsv (withBidiLevelGlyphs (oldL.toNat?.getD 0) (newL.toNat?.getD 0) (parseNatCsv gsStr))
  | ["drawable_measure", meas, rlen, fits] =>
    toString (drawableMeasureNext (meas.toNat?.getD 0) (rlen.toNat?.getD 1) (fits == "1"))
  | ["caret_width", s, e] =>
    toString (caretRectWidth (s.toInt?.getD 0) (e.toInt?.getD 0))
  | ["word_break_fits", pos, mlen] =>
    if wordBreakFits (pos.toNat?.getD 0) (mlen.toNat?.getD 0) then "1" else "0"
  | ["pick_nearest", target, best, csStr] =>
    toString (pickNearest (target.toNat?.getD 400) (best.toNat?.getD 400) (parseNatCsv csStr))
  | ["password_select", isPwd, len, ws, we] =>
    let (a, b) := selectWordRange (isPwd == "1") (len.toNat?.getD 0) (ws.toNat?.getD 0) (we.toNat?.getD 0)
    s!"{a} {b}"
  | ["line_content_end", c, f, l, nl] =>
    if isAtLineContentEnd (c.toNat?.getD 0) (f.toNat?.getD 0) (l.toNat?.getD 0) (nl.toNat?.getD 0) then "1" else "0"
  | ["core_text_range", s, e, l] =>
    let (a, b) := normalizeCoreTextRange (s.toNat?.getD 0) (e.toNat?.getD 0) (l.toNat?.getD 0)
    s!"{a} {b}"
  | ["rope_combine", l1, b1, cr1, l2, b2, lf2] =>
    let m1 : RopeMetrics := ⟨l1.toNat?.getD 0, b1.toNat?.getD 0, 0, false, cr1 == "1", false, false⟩
    let m2 : RopeMetrics := ⟨l2.toNat?.getD 0, b2.toNat?.getD 0, 0, lf2 == "1", false, false, false⟩
    let r := RopeMetrics.combine m1 m2
    s!"{r.length} {r.breaks}"
  | ["offset_change", off, eo, rem, ins, after] =>
    let m := if after == "1" then AnchorMove.afterIns else AnchorMove.beforeIns
    toString (applyChangeOffset (off.toNat?.getD 0) (eo.toNat?.getD 0) (rem.toNat?.getD 0) (ins.toNat?.getD 0) m)
  | ["unicode_wildcard", pref, q] =>
    let (lo, hi) := unicodeWildcardRange (pref.toNat?.getD 0) (q.toNat?.getD 0)
    s!"{lo} {hi}"
  | ["css_mirror_style", isItal, val] =>
    let ax := if isItal == "1" then CssStyleAxis.italic else CssStyleAxis.oblique
    toString (mirrorStyleSearch ax (val.toInt?.getD 0))
  | ["sfnt_checksum", sum] =>
    toString (sfntHeadAdjustment (sum.toNat?.getD 0))
  | _ => s!"ERR unknown_command:{line.trim}"

def main : IO Unit := do
  let stdin ← IO.getStdin
  let stdout ← IO.getStdout
  repeat do
    let line ← stdin.getLine
    if line.isEmpty then break
    let trimmed := line.trim
    if !trimmed.isEmpty then
      stdout.putStrLn (handleLine trimmed)
      stdout.flush
