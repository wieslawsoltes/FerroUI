import FerroLean

/-!
  # FerroLean Executable Lean Oracle (`Oracle.lean`)

  Runs formally verified FerroLean functions via `lake env lean --run Oracle.lean`
  over a line-delimited command protocol (stdin -> stdout) so Rust differential
  tests in `ferroui-base` and `ferroui-view` (`FERROUI_REQUIRE_LEAN_ORACLE=1`)
  and `formal/tools/verify.py --oracle-test` can cross-check production code
  directly against the kernel-proven Lean 4 specifications.
-/

open FerroLean.Catalogs.CodebaseCatalog
open FerroLean.Catalogs.ShaderCatalog
open FerroLean.Catalogs.TextStackCatalog
open FerroLean.Core.Models.BoardAndRibbonComponents
open FerroLean.Core.Models.DesignerMarkupAndText
open FerroLean.Core.Models.EditCoreDocumentAndRope
open FerroLean.Core.Models.FileInvariants
open FerroLean.Core.Models.GeometryAndTransforms
open FerroLean.Core.Models.HitTestAndPointer
open FerroLean.Core.Models.Ieee754LayoutMath
open FerroLean.Core.Models.LayoutCore
open FerroLean.Core.Models.LayoutPanels
open FerroLean.Core.Models.LayoutShapingAndBackends
open FerroLean.Core.Models.MarkupAndStyling
open FerroLean.Core.Models.Shaders
open FerroLean.Core.Models.Types
open FerroLean.Core.Models.UnicodeBidiAndBreaking
open FerroLean.Core.Models.ValueStore
open FerroLean.Src.FerroUIBase.Input
open FerroLean.Src.FerroUIBase.LayoutPart01
open FerroLean.Src.FerroUIBase.MediaPart01
open FerroLean.Src.FerroUIBase.MediaPart02
open FerroLean.Src.FerroUIBase.MediaPart03
open FerroLean.Src.FerroUIBase.PropertyStorePart01
open FerroLean.Src.FerroUIBase.Styling
open FerroLean.Src.FerroUIControls.Presenters
open FerroLean.Src.FerroUIControls.RootPart01
open FerroLean.Src.FerroUIControls.RootPart02
open FerroLean.Src.FerroUIControls.Utils
open FerroLean.Src.FerroUIEditCore.Document
open FerroLean.Src.FerroUIFontsWebCore.Root
open FerroLean.Src.FerroUIView.RootPart02
open FerroLean.Src.Vello.FerroUIVello.Root
open FerroLean.Src.Windows.FerroUIWinUI.Root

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

private def parseIntCsv (s : String) : List Int :=
  if s.isEmpty || s == "-" then []
  else (s.splitOn ",").filterMap String.toInt?

private def hexNibble (c : Char) : Option Nat :=
  let n := c.toNat
  if 48 ≤ n ∧ n ≤ 57 then some (n - 48)
  else if 65 ≤ n ∧ n ≤ 70 then some (n - 55)
  else if 97 ≤ n ∧ n ≤ 102 then some (n - 87)
  else none

private def hexDigitChar (n : Nat) : Char :=
  let d := n % 16
  Char.ofNat (if d < 10 then 48 + d else 87 + d)

private def hexToCharsAux : List Char → List Char
  | a :: b :: rest =>
    match hexNibble a, hexNibble b with
    | some hi, some lo => Char.ofNat (hi * 16 + lo) :: hexToCharsAux rest
    | _, _ => hexToCharsAux rest
  | _ => []

private def hexToChars (s : String) : List Char :=
  if s == "-" then [] else hexToCharsAux s.toList

private def charsToHex (cs : List Char) : String :=
  if cs.isEmpty then "-"
  else String.ofList (cs.foldr (fun c acc =>
    let b := c.toNat % 256
    hexDigitChar (b / 16) :: hexDigitChar (b % 16) :: acc) [])

private def parseXamlTy (s : String) : FerroLean.External.XamlX.XamlX.TypeSystem.XamlTy :=
  match s with
  | "object" => .object
  | "valuetype" => .valueType
  | "int32" => .int32
  | "nullable_int32" => .nullableInt32
  | "string" => .string
  | "base" => .baseClass
  | "derived" => .derivedClass
  | "ibase" => .iBase
  | "iderived" => .iDerived
  | "null" => .nullTy
  | _ => .unknownTy

private def parseSelTyOpt (s : String) : Option FerroLean.Src.Markup.FerroUIMarkupXamlLoader.SelectorsAndBindings.SelTy :=
  match s with
  | "object" => some .object
  | "control" => some .control
  | "button" => some .button
  | "textbox" => some .textBox
  | "ifoo" => some .iFoo
  | _ => none

private def showSelTy : FerroLean.Src.Markup.FerroUIMarkupXamlLoader.SelectorsAndBindings.SelTy → String
  | .object => "object"
  | .control => "control"
  | .button => "button"
  | .textBox => "textbox"
  | .iFoo => "ifoo"

private def parseCollAction (s : String) : FerroLean.Src.Markup.FerroUIMarkupXaml.XBindAndReload.CollAction :=
  match s with
  | "add" => .add
  | "remove" => .remove
  | "replace" => .replace
  | "move" => .move
  | _ => .reset

private def parseSpanEdits (s : String) : List FerroLean.Src.Markup.FerroUIMarkupXamlWinUI.Migration.SpanEdit :=
  if s.isEmpty || s == "-" then []
  else (s.splitOn ";").filterMap (fun part =>
    match part.splitOn ":" with
    | [a, b, c] =>
      match a.toNat?, b.toNat?, c.toNat? with
      | some st, some en, some rl => some ⟨st, en, rl⟩
      | _, _, _ => none
    | _ => none)

private def handleLine (line : String) : String :=
  let parts := (line.trimAscii.toString.splitOn " ").filter (fun s => !s.isEmpty)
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
    toString (FerroLean.Src.FerroUIBase.Styling.meet (parseSelectorRank r1) (parseSelectorRank r2)).rank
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
  | ["codebase_unit_count"] =>
    toString FerroLean.Catalogs.CodebaseCatalog.allFerroCodebaseUnits.length
  | ["web_res_scheme", scheme, allow] =>
    if FerroLean.Src.FerroUIResourcesWeb.Transport.isAllowedHttpScheme scheme (allow == "1") then "1" else "0"
  | ["web_res_trim_budget", budget, level] =>
    toString (FerroLean.Src.FerroUIBase.WebResources.cacheTrimTargetBytes (budget.toNat?.getD 0) (level.toNat?.getD 0))
  | ["web_res_cancel_upstream", waiters] =>
    if FerroLean.Src.FerroUIBase.WebResources.shouldCancelUpstreamOnWaiterDrop (waiters.toNat?.getD 0) then "1" else "0"
  | ["dock_resize", t, n, d, tMin, tMax, nMin, nMax] =>
    let (t', n') := FerroLean.Src.Dock.FerroDock.ProportionalStackPanel.dockResizeStep (t.toInt?.getD 0) (n.toInt?.getD 0) (d.toInt?.getD 0)
      (tMin.toInt?.getD 0) (tMax.toInt?.getD 10000) (nMin.toInt?.getD 0) (nMax.toInt?.getD 10000)
    s!"{t'} {n'}"
  | ["tdg_cell_end", s, c, sz] =>
    toString (FerroLean.Src.TreeDataGrid.FerroUITreeDataGridCore.Root.tdgCellRangeEnd (s.toInt?.getD 0) (c.toInt?.getD 0) (sz.toInt?.getD 0))
  | ["tdg_move_index", idx, oldI, newI, cnt] =>
    toString (FerroLean.Src.TreeDataGrid.FerroUIControlsTreeDataGrid.Primitives.mapMovedIndex (idx.toNat?.getD 0) (oldI.toNat?.getD 0) (newI.toNat?.getD 0) (cnt.toNat?.getD 0))
  | ["drag_effects", alt, shift, ctrl] =>
    toString (FerroLean.Src.Behaviors.FerroUIXamlInteractionsDragAndDrop.Root.dragEffectsOf (alt == "1") (shift == "1") (ctrl == "1"))
  | ["selection_coerce", s, e, cnt] =>
    match FerroLean.Src.FerroUIControls.Selection.selectionCoerceRange (s.toInt?.getD 0) (e.toInt?.getD 0) (cnt.toInt?.getD 0) with
    | some (lo, hi) => s!"{lo} {hi}"
    | none => "-1 -1"
  | ["hebrew_months", y] =>
    toString (FerroLean.Src.FerroUIControls.Calendar.hebrewMonthsBefore (y.toInt?.getD 1))
  | ["material_sheet", vp, sh] =>
    let (e, p, h) := FerroLean.Src.FerroUIThemesMaterial.Root.materialSheetAnchors (vp.toNat?.getD 0) (sh.toNat?.getD 0)
    s!"{e} {p} {h}"
  | ["dd_page", tot, reqP, reqS] =>
    let (ps, p, sk, ln) := FerroLean.Src.FerroUIDynamicData.List.ddPageWindow (tot.toNat?.getD 0) (reqP.toNat?.getD 1) (reqS.toNat?.getD 25)
    s!"{ps} {p} {sk} {ln}"
  | ["dd_move_win", st, sz, pr, cu] =>
    if FerroLean.Src.FerroUIDynamicData.List.ddMoveWithinWindow (st.toNat?.getD 0) (sz.toNat?.getD 0) (pr.toNat?.getD 0) (cu.toNat?.getD 0) then "1" else "0"
  | ["rxui_cmd", uCan, inF] =>
    let ce := FerroLean.Src.FerroUIReactiveUI.ReactiveCommand.rxCmdCanExecute (uCan == "1") (inF.toNat?.getD 0)
    let ie := FerroLean.Src.FerroUIReactiveUI.ReactiveCommand.rxCmdIsExecuting (inF.toNat?.getD 0)
    s!"{if ce then 1 else 0} {if ie then 1 else 0}"
  | ["di_validate", pL, cL, root, val] =>
    toString (FerroLean.Src.FerroUIDependencyInjection.Root.diValidateLifetime (pL.toNat?.getD 0) (cL.toNat?.getD 0) (root == "1") (val == "1"))
  | ["capi_handle", idx, gen] =>
    let h := FerroLean.Src.FerroUICApi.Root.capiPackHandle (idx.toNat?.getD 0) (gen.toNat?.getD 1)
    s!"{h} {FerroLean.Src.FerroUICApi.Root.capiUnpackIdx h} {FerroLean.Src.FerroUICApi.Root.capiUnpackGen h}"
  | ["zigzag_encode", v] =>
    toString (FerroLean.Src.Markup.FerroUIMarkup.RootPart01.zigzagEncode (v.toInt?.getD 0))
  | ["zigzag_decode", u] =>
    toString (FerroLean.Src.Markup.FerroUIMarkup.RootPart01.zigzagDecode (u.toNat?.getD 0))
  | ["compact_f64_tag", k] =>
    toString (FerroLean.Src.Markup.FerroUIMarkup.RootPart01.compactF64Tag (k.toInt?.getD 0))
  | ["mcp_step", st, ev] =>
    let e := match ev with
      | "init" => FerroLean.Src.FerroUIMcp.Root.McpEvent.initialize
      | "initialized" => FerroLean.Src.FerroUIMcp.Root.McpEvent.initialized
      | "ping" => FerroLean.Src.FerroUIMcp.Root.McpEvent.ping
      | "close" => FerroLean.Src.FerroUIMcp.Root.McpEvent.close
      | _ => FerroLean.Src.FerroUIMcp.Root.McpEvent.method
    let (s', ok) := FerroLean.Src.FerroUIMcp.Root.mcpStep (st.toNat?.getD 0) e
    s!"{s'} {if ok then 1 else 0}"
  | ["bson_step", dig, rd, len] =>
    match FerroLean.Src.FerroUIRemoteProtocol.Root.bsonCheckedAdvance (dig.toInt?.getD 0) (rd.toInt?.getD 0) (len.toInt?.getD 0) with
    | some n => toString n
    | none => "err"
  | ["vnc_tight_len", n] =>
    match FerroLean.Src.Headless.FerroUIHeadlessVnc.RootPart01.vncTightEncodeLen (n.toNat?.getD 0) with
    | some bs => showNatCsv bs
    | none => "err"
  | ["vnc_pf_valid", bpp, d, rb, rs, gb, gs, bb, bs] =>
    if FerroLean.Src.Headless.FerroUIHeadlessVnc.RootPart01.vncPixelFormatValid (bpp.toNat?.getD 0) (d.toNat?.getD 0) (rb.toNat?.getD 0) (rs.toNat?.getD 0)
        (gb.toNat?.getD 0) (gs.toNat?.getD 0) (bb.toNat?.getD 0) (bs.toNat?.getD 0) then "1" else "0"
  | ["vulkan_swap_count", minC, maxC] =>
    toString (FerroLean.Src.FerroUIVulkan.Root.vulkanClampImageCount (minC.toNat?.getD 2) (maxC.toNat?.getD 0))
  | ["qr_plane_valid", w, h, rs, ps, len] =>
    if FerroLean.Src.FerroUIMediaQr.Root.qrPlaneValid (w.toNat?.getD 0) (h.toNat?.getD 0) (rs.toNat?.getD 0) (ps.toNat?.getD 0) (len.toNat?.getD 0) then "1" else "0"
  | ["headless_stride", w, bpp] =>
    toString (FerroLean.Src.Headless.FerroUIHeadless.Root.headlessRowBytes (w.toNat?.getD 0) (bpp.toNat?.getD 4))
  | ["wayland_geom", sw, sh, lp, tp, rp, bp] =>
    let (x, y, w, h) := FerroLean.Src.FerroUIWayland.Root.waylandWindowGeom (sw.toNat?.getD 0) (sh.toNat?.getD 0) (lp.toNat?.getD 0) (tp.toNat?.getD 0) (rp.toNat?.getD 0) (bp.toNat?.getD 0)
    s!"{x} {y} {w} {h}"
  | ["wayland_minmax", mnW, mnH, mxW, mxH] =>
    let (a, b, c, d) := FerroLean.Src.FerroUIWayland.Root.waylandMinMaxClamp (mnW.toNat?.getD 0) (mnH.toNat?.getD 0) (mxW.toNat?.getD 0) (mxH.toNat?.getD 0)
    s!"{a} {b} {c} {d}"
  | ["brotli_done", done, len] =>
    toString (FerroLean.Src.Browser.FerroUIBrowserBrotli.Root.brotliDoneStep (done == "1") (len.toNat?.getD 0))
  | ["reload_fnv1a64", s] =>
    toString (FerroLean.Src.FerroUIReloadProtocol.Root.fnv1a64 (s.toUTF8.data.toList))
  | ["reload_frame_id", step] =>
    toString (FerroLean.Src.FerroUIReloadProtocol.Root.reloadFrameId (step.toNat?.getD 0))
  | ["rsx_shift", before, ps, pe, rep] =>
    match FerroLean.Src.FerroUIDesignerRsx.Root.rsxInvocationShift (before.toNat?.getD 0) (ps.toNat?.getD 0) (pe.toNat?.getD 0) (rep.toNat?.getD 0) with
    | some v => toString v
    | none => "err"
  | ["preview_unpremul", c, a] =>
    toString (FerroLean.Src.FerroUIDesignerPreview.Root.previewUnpremulChannel (c.toNat?.getD 0) (a.toNat?.getD 0))
  | ["preview_gray", r, g, b] =>
    toString (FerroLean.Src.FerroUIDesignerPreview.Root.previewDimmedGray (r.toNat?.getD 0) (g.toNat?.getD 0) (b.toNat?.getD 0))
  | ["wcag_contrast", l1, l2] =>
    let (num, den) := FerroLean.Src.FerroUIInspect.Root.wcagContrastPair (l1.toNat?.getD 0) (l2.toNat?.getD 0)
    s!"{num} {den}"
  | ["adaptive_qual", hw, hh, w, mn, mx] =>
    if FerroLean.Src.Behaviors.FerroUIXamlInteractionsResponsive.Root.adaptiveQualifies (hw == "1") (hh == "1") (w.toInt?.getD 0) (mn.toInt?.getD 0) (mx.toInt?.getD 0)
    then "1" else "0"
  | ["motion_loop_iters", kind, extra] =>
    let spec := match kind with
      | "once" => FerroLean.Src.FerroUIMotion.Root.MotionLoopSpec.once
      | "inf" => FerroLean.Src.FerroUIMotion.Root.MotionLoopSpec.infinite
      | _ => FerroLean.Src.FerroUIMotion.Root.MotionLoopSpec.count (extra.toNat?.getD 0)
    match FerroLean.Src.FerroUIMotion.Root.motionTotalIterations spec with
    | some n => toString n
    | none => "inf"
  | ["motion_row_index", y] =>
    match FerroLean.Src.FerroUIMotionEditor.Root.motionRowIndexAt (y.toNat?.getD 0) with
    | some i => toString i
    | none => "ruler"
  | ["keytip_budget", pending, free, prefixes] =>
    toString (FerroLean.Components.FerroRibbon.FerroRibbonCore.Keytips.singleCharKeyTipBudget (pending.toInt?.getD 0) (free.toInt?.getD 0) (prefixes.toInt?.getD 0))
  | ["keytip_compat", a, b] =>
    if FerroLean.Components.FerroRibbon.FerroRibbonCore.Keytips.tipsCompatible (parseNatCsv a) (parseNatCsv b) then "1" else "0"
  | ["ribbon_reduce", canCol, cur, tgt, total, curW, nextW] =>
    let parseSt (s : String) : FerroLean.Components.FerroRibbon.FerroRibbonCore.Layout.RibbonGroupState :=
      match s with
      | "large" => .large
      | "medium" => .medium
      | "small" => .small
      | _ => .collapsed
    let stName (s : FerroLean.Components.FerroRibbon.FerroRibbonCore.Layout.RibbonGroupState) : String :=
      match s with
      | .large => "large"
      | .medium => "medium"
      | .small => "small"
      | .collapsed => "collapsed"
    let (s', tot') := FerroLean.Components.FerroRibbon.FerroRibbonCore.Layout.applyRibbonReduction (canCol == "1") (parseSt cur) (parseSt tgt) (total.toNat?.getD 0) (curW.toNat?.getD 0) (nextW.toNat?.getD 0)
    s!"{stName s'} {tot'}"
  | ["candidate_clamp", idx, cnt] =>
    match FerroLean.Components.FerroBoard.FerroBoardCoreFerro.Root.clampCandidateIndex (idx.toNat?.getD 0) (cnt.toNat?.getD 0) with
    | some n => toString n
    | none => "none"
  | ["mdi_clamp", pos, sz, avail] =>
    let (x, w) := FerroLean.Src.Dock.FerroDock.Mdi.clampMdiAxis (pos.toInt?.getD 0) (sz.toInt?.getD 0) (avail.toInt?.getD 0)
    s!"{x} {w}"
  | ["twist_delta", a, b] =>
    toString (FerroLean.Src.FerroUIControlsInking.Root.shortestTwistDelta (a.toInt?.getD 0) (b.toInt?.getD 0))
  | ["cdp_depth", d] =>
    match FerroLean.Src.FerroUIDevTools.Root.cdpNormDepth (d.toInt?.getD 0) with
    | some n => toString n
    | none => "err"
  | ["tm_pack", l, t, b, s, f, bg] =>
    toString (FerroLean.Src.FerroUITextMate.Root.tmPackAttrs (l.toNat?.getD 0) (t.toNat?.getD 0) (b.toNat?.getD 0) (s.toNat?.getD 0) (f.toNat?.getD 0) (bg.toNat?.getD 0))
  | ["x11_density", d] =>
    toString (FerroLean.Src.FerroUIX11.Root.x11GuessDensity (d.toNat?.getD 100))
  | ["virtualized_cap", total, vpH, itemH, buf] =>
    toString (FerroLean.Performance.VirtualizationLayoutAndDataComplexity.realizedCount
      (total.toNat?.getD 0) (vpH.toNat?.getD 0) (itemH.toNat?.getD 1) (buf.toNat?.getD 0))
  | ["avl_min_nodes", h] =>
    toString (FerroLean.Performance.VirtualizationLayoutAndDataComplexity.avlMinNodes (h.toNat?.getD 0))
  | ["capi_gen_handle", slot, gen] =>
    toString (FerroLean.Interconnected.CApiCrossLanguageBindingsBridge.packGenHandle
      (slot.toNat?.getD 0) (gen.toNat?.getD 0))
  | ["scratch_next_cap", cap, len] =>
    toString (FerroLean.Performance.BinarySizeWireCacheAndRenderingPerf.scratchNextCap
      (cap.toNat?.getD 0) (len.toNat?.getD 0))
  | ["headless_clock_advance", nanos, step] =>
    toString (FerroLean.Src.Headless.FerroUIHeadless.HeadlessClock.advance
      (nanos.toNat?.getD 0) (step.toNat?.getD 0))
  | ["headless_init_accent", theme, accent] =>
    match FerroLean.Src.FerroUICApi.HeadlessBridge.initArguments
      (theme.toInt?.getD (-1)) (accent.toInt?.getD (-1)) with
    | some a => toString a
    | none => "err"
  | ["capture_timeout"] =>
    toString FerroLean.Src.FerroUICApi.FrameCapture.timeoutSeconds
  | ["capture_step", answer, atOnce, expired] =>
    let a : Option FerroLean.Src.FerroUICApi.FrameCapture.Answer :=
      match answer with
      | "frame" => some .frame
      | "not_ready" => some .notReady
      | "not_supported" => some .notSupported
      | "other" => some .other
      | "pending" => some .pending
      | _ => none
    match a with
    | none => "err"
    | some a =>
      match FerroLean.Src.FerroUICApi.FrameCapture.stepResult ⟨a, atOnce == "1", expired == "1"⟩ with
      | some status => toString status
      | none => "retry"
  | ["capture_shown", visible, compositing, loops] =>
    match FerroLean.Src.FerroUICApi.FrameCapture.shownChecks (visible == "1") (compositing == "1") (loops == "1") with
    | some status => toString status
    | none => "wait"
  | ["headless_render_number", frames] =>
    toString (FerroLean.Src.FerroUICApi.HeadlessBridge.renderResult
      (FerroLean.Src.FerroUICApi.HeadlessBridge.lastFrameAfter (frames.toNat?.getD 0)))
  | ["uses_edit_context", avail, masked, textInput, accessible] =>
    if FerroLean.Interconnected.EditContextAndModalFocusBridge.usesEditContext
      (avail == "1") (masked == "1") (textInput == "1") (accessible == "1") then "1" else "0"
  | ["mipmap_total_pixels", base, levels] =>
    toString (FerroLean.Performance.SectionBytesAndMipmapBounds.mipPyramidPixels
      (base.toNat?.getD 0) (levels.toNat?.getD 0))
  | ["section_total_bytes", t, r, d] =>
    toString (FerroLean.Performance.SectionBytesAndMipmapBounds.sectionTotalBytes
      (t.toNat?.getD 0) (r.toNat?.getD 0) (d.toNat?.getD 0))
  | ["round_up_grid", v, q] =>
    toString (FerroLean.Performance.LayoutManagerAndRoundingPerf.roundUpGrid
      (v.toNat?.getD 0) (q.toNat?.getD 1))
  | ["cache_dim_fixed", tenths] =>
    toString (FerroLean.Performance.RenderingDirtyRectsAndCullingPerf.cachePixelDimFixed
      (tenths.toNat?.getD 0))
  | ["stack_extent", spacing, csv] =>
    toString (FerroLean.Performance.GridWrapAndVirtualizationPerf.stackExtent
      (spacing.toNat?.getD 0) (parseNatCsv csv))
  | ["regular_snap_nearest", est, off, step] =>
    toString (FerroLean.Performance.GridWrapAndVirtualizationPerf.regularSnapNearest
      (est.toInt?.getD 0) (off.toInt?.getD 0) (step.toInt?.getD 1))
  | ["realized_rem_fixed", oldCnt, idx, drained] =>
    let (f, unst) := FerroLean.Performance.GridWrapAndVirtualizationPerf.realizedAfterLeadingRemoveFixed
      (oldCnt.toNat?.getD 0) (idx.toNat?.getD 0) (drained.toNat?.getD 0)
    s!"{f} {if unst then 1 else 0}"
  | ["compound_match_fixed", l, c, r] =>
    toString (FerroLean.Performance.StylingSelectorCacheAndValueStore.compoundMatchFixed
      (l.toNat?.getD 4) (c.toNat?.getD 4) (r.toNat?.getD 4))
  | ["dirty_fallback_empty", fb, surfEmpty, allEmpty] =>
    if FerroLean.Performance.RenderingDirtyRectsAndCullingPerf.cDirtyRegionIsEmptyFixed
      (fb == "1") (surfEmpty == "1") (allEmpty == "1") then "1" else "0"
  | ["clip_mask_uploads", contained, depth] =>
    toString (FerroLean.Performance.ProGpuBatchingAndBrowserRenderPerf.clipMaskUploads
      (contained == "1") (depth.toNat?.getD 0))
  | ["capi_gen_advance", g] =>
    toString (FerroLean.Performance.CApiHandlePoolMemory.advanceGenerationNonZero
      (g.toNat?.getD 1))
  | ["undo_replay_fixed", u, r, lim] =>
    let st := FerroLean.Performance.EditUndoAndRopeMemory.undoReplayUndoFixed
      { undoLen := u.toNat?.getD 0, redoLen := r.toNat?.getD 0, limit := lim.toNat?.getD 0 }
    s!"{st.undoLen} {st.redoLen}"
  | ["rope_merge_leaves", a, b] =>
    let t := FerroLean.Performance.Utf16RopeHeavyBranchProof.mergeOrBranch (.leaf (a.toNat?.getD 0)) (.leaf (b.toNat?.getD 0))
    s!"{FerroLean.Performance.Utf16RopeHeavyBranchProof.ropeLeaves t} {FerroLean.Performance.Utf16RopeHeavyBranchProof.ropeHeight t}"
  | ["object_pool_cas", c, m] =>
    let (c', ok) := FerroLean.Performance.LayoutStyleMemoryInvariants.objectPoolCasReturn (c.toNat?.getD 0) (m.toNat?.getD 0)
    s!"{c'} {if ok then 1 else 0}"
  | ["wrap_spacing_fixed", vis] =>
    toString (FerroLean.Performance.GridWrapVirtualizingStackPanel.wrapSpacingCountFixed (vis.toNat?.getD 0))
  | ["vsp_nearing_edge", ns, rs, ne, re] =>
    if FerroLean.Performance.GridWrapVirtualizingStackPanel.vspNearingEdgeFixed (ns == "1") (rs == "1") (ne == "1") (re == "1")
    then "1" else "0"
  | ["webgpu_pending_cap", lost, cur] =>
    let (n, ok) := FerroLean.Performance.BrowserBridgeBoundedQueues.enqueuePendingPacket (lost == "1") (cur.toNat?.getD 0)
    s!"{n} {if ok then 1 else 0}"
  | ["a11y_next_id", id] =>
    toString (FerroLean.Performance.BrowserBridgeBoundedQueues.nextA11yNodeId (id.toNat?.getD 0))
  | ["ieee_min64", a, b] =>
    toString (FerroLean.Core.Models.Ieee754LayoutMath.ferroMin64 (a.toNat?.getD 0) (b.toNat?.getD 0))
  | ["ieee_max64", a, b] =>
    toString (FerroLean.Core.Models.Ieee754LayoutMath.ferroMax64 (a.toNat?.getD 0) (b.toNat?.getD 0))
  | ["ieee_eq64", a, b] =>
    if FerroLean.Core.Models.Ieee754LayoutMath.ferroEquals64 (a.toNat?.getD 0) (b.toNat?.getD 0) then "1" else "0"
  | ["round_ties_even_half", h] =>
    toString (FerroLean.Core.Models.Ieee754LayoutMath.roundTiesEvenHalf (h.toInt?.getD 0))
  | ["browser_unpremul", c, a] =>
    toString (FerroLean.Core.Models.Ieee754LayoutMath.browserUnpremulByte (c.toNat?.getD 0) (a.toNat?.getD 0))
  | ["browser_resize_box", cw, ch, dw, dh] =>
    let (w, h) := FerroLean.Src.Browser.FerroUIBrowser.BrowserRenderResize.resolveResizeBox
      (cw.toInt?.getD 0) (ch.toInt?.getD 0) (dw.toInt?.getD 0) (dh.toInt?.getD 0)
    s!"{w} {h}"
  | ["dispatcher_max_chain", mask] =>
    match FerroLean.Src.FerroUIBase.Ieee754AndConcurrency.maxChainIndex (mask.toNat?.getD 0) with
    | some idx => toString idx
    | none => "none"
  | ["band_queue_send", items, senders, alive, parked] =>
    let st : FerroLean.Src.Skia.FerroUISkiaGraphite.BandQueueConcurrency.BandQueueState :=
      { items := items.toNat?.getD 0, senders := senders.toNat?.getD 0,
        receiverAlive := alive == "1", parked := parked == "1" }
    let (st', ok, wake) := FerroLean.Src.Skia.FerroUISkiaGraphite.BandQueueConcurrency.sendStep st
    s!"{st'.items} {if ok then 1 else 0} {if wake then 1 else 0}"
  | ["vulkan_next_slot", cur, cnt] =>
    toString (FerroLean.Src.FerroUIVulkan.SwapchainFence.nextFrameSlot (cur.toNat?.getD 0) (cnt.toNat?.getD 0))
  | ["xaml_ws_norm", hex, ts, te] =>
    charsToHex (FerroLean.External.XamlX.XamlX.Transform.normalizeWhitespace
      (hexToChars hex) (ts == "1") (te == "1"))
  | ["xaml_split_cond_ns", hex] =>
    match FerroLean.External.XamlX.XamlX.Parsers.splitConditionalNamespace (String.ofList (hexToChars hex)) with
    | none => "none"
    | some c => s!"{c.base}|{c.prefixOpt.getD "-"}|{c.name}|{c.arg}"
  | ["xaml_paren_check", maxD, hex] =>
    match FerroLean.External.XamlX.XamlX.Parsers.parenRunStrict (maxD.toNat?.getD 64) (hexToChars hex) with
    | .ok () => "ok"
    | .error .unmatchedClose => "unmatched_close"
    | .error .invalidAfterClose => "invalid_after_close"
    | .error .depthExceeded => "depth_exceeded"
    | .error .unclosedOpen => "unclosed_open"
  | ["xaml_me_unescape", hex] =>
    charsToHex (FerroLean.External.XamlX.XamlX.MarkupExtensionParser.unescapeChars (hexToChars hex))
  | ["xaml_bracket_balanced", hex] =>
    if FerroLean.External.XamlX.XamlX.MarkupExtensionParser.bracketBalanced (hexToChars hex) then "1" else "0"
  | ["xaml_diag_agg", csv] =>
    match FerroLean.External.XamlX.XamlX.Diagnostics.classifyErrors (parseNatCsv csv) with
    | .ok => "ok"
    | .single => "single"
    | .aggregate n => s!"aggregate:{n}"
  | ["xaml_ty_assign", dst, src] =>
    let d := parseXamlTy dst
    let s := parseXamlTy src
    s!"{if d.isAssignableFrom s then 1 else 0} {if d.isDirectlyAssignableFrom s then 1 else 0}"
  | ["xaml_xmlns_kind", hex] =>
    match FerroLean.External.XamlX.XamlX.TypeSystem.classifyXmlnsChars (hexToChars hex) with
    | .clrNamespace ns none => s!"clr:{String.ofList ns}:-"
    | .clrNamespace ns (some a) => s!"clr:{String.ofList ns}:{String.ofList a}"
    | .usingNs ns => s!"using:{String.ofList ns}"
    | .mapped u => s!"mapped:{String.ofList u}"
  | ["xaml_pipeline_check", fill] =>
    let (t, e) := FerroLean.External.XamlX.XamlX.Compiler.xamlPassCounts (fill == "1")
    let ok := (FerroLean.External.XamlX.XamlX.Compiler.runPipeline
      FerroLean.External.XamlX.XamlX.Compiler.defaultImperativePipeline).isSome
    s!"{t} {e} {if ok then 1 else 0}"
  | ["xaml_emit_type_check", ret, exp] =>
    let r := if ret == "void" then none else ret.toNat?
    let e := if exp == "void" then none else exp.toNat?
    match FerroLean.External.XamlX.XamlX.Emit.emitCoreTypeCheck r e with
    | .okVoid => "ok_void"
    | .okExact => "ok_exact"
    | .okConvert a b => s!"ok_convert:{a}:{b}"
    | .errVoidMismatch => "err_void_mismatch"
  | ["xaml_emit_wrapped", prior, fb] =>
    let (em, ranFb) := FerroLean.External.XamlX.XamlX.Emit.emitWrappedMethodWithLocals (prior == "1") (fb == "1")
    s!"{if em then 1 else 0} {if ranFb then 1 else 0}"
  | ["xaml_cond_contract", rmaj, rmin, cmaj, cmin] =>
    if FerroLean.Src.Markup.FerroUIMarkupXamlLoader.ParseIntrinsicsAndConditions.apiContractAtLeast
      (rmaj.toNat?.getD 0) (rmin.toNat?.getD 0) (cmaj.toNat?.getD 0) (cmin.toNat?.getD 0)
    then "1" else "0"
  | ["xaml_or_lca", csv] =>
    let items := if csv == "-" then [] else (csv.splitOn ",").map parseSelTyOpt
    match FerroLean.Src.Markup.FerroUIMarkupXamlLoader.SelectorsAndBindings.commonTargetType items with
    | none => "none"
    | some t => showSelTy t
  | ["xaml_binding_sources", e, s, r] =>
    let c := FerroLean.Src.Markup.FerroUIMarkupXamlLoader.SelectorsAndBindings.bindingSourceCount (e == "1") (s == "1") (r == "1")
    let v := FerroLean.Src.Markup.FerroUIMarkupXamlLoader.SelectorsAndBindings.bindingSourcesValid (e == "1") (s == "1") (r == "1")
    s!"{c} {if v then 1 else 0}"
  | ["xaml_brace_balance", hex] =>
    toString (FerroLean.Src.Markup.FerroUIMarkupXamlLoader.RustEmitter.braceBalance (hexToChars hex))
  | ["xaml_bracket_depth", hex] =>
    toString (FerroLean.Src.Markup.FerroUIMarkupXamlLoader.RustEmitter.bracketDepthRun 0 (hexToChars hex))
  | ["uleb128_encode", n] =>
    showNatCsv (FerroLean.Src.Markup.FerroUIMarkup.WireCodecs.uleb128Encode (n.toNat?.getD 0))
  | ["uleb128_decode_prefix", csv] =>
    match FerroLean.Src.Markup.FerroUIMarkup.WireCodecs.uleb128DecodePrefix (parseNatCsv csv) 0 0 with
    | none => "none"
    | some (v, rem) => s!"{v} {rem.length}"
  | ["packed_argb16", c] =>
    let (lo, hi) := FerroLean.Src.Markup.FerroUIMarkupXaml.PackedRowsAndVm.packArgb16 (c.toNat?.getD 0)
    let rt := FerroLean.Src.Markup.FerroUIMarkupXaml.PackedRowsAndVm.unpackArgb16 lo hi
    s!"{lo} {hi} {rt}"
  | ["packed_row_bounds", rlen, w, idx] =>
    match FerroLean.Src.Markup.FerroUIMarkupXaml.PackedRowsAndVm.packedRowBounds
      (rlen.toNat?.getD 0) (w.toNat?.getD 0) (idx.toNat?.getD 0) with
    | none => "none"
    | some (s, e) => s!"{s} {e}"
  | ["constr_reg_codec", loc, idx] =>
    let enc := FerroLean.Src.Markup.FerroUIMarkupXamlLoader.RustEmitter.regEncode (loc == "1") (idx.toNat?.getD 0)
    let (dl, di) := FerroLean.Src.Markup.FerroUIMarkupXamlLoader.RustEmitter.regDecode enc
    s!"{enc} {if dl then 1 else 0} {di}"
  | ["xbind_validate", mode, phase, conv, param, lang, endsFn, ust] =>
    if FerroLean.Src.Markup.FerroUIMarkupXaml.XBindAndReload.xbindValidate
      (mode.toInt?.getD 0) (phase.toInt?.getD 0) (conv == "1") (param == "1") (lang == "1") (endsFn == "1") (ust.toNat?.getD 0)
    then "1" else "0"
  | ["xbind_next_phase", csv, cur] =>
    toString (FerroLean.Src.Markup.FerroUIMarkupXaml.XBindAndReload.nextPhase (parseIntCsv csv) (cur.toInt?.getD 0))
  | ["indexer_notify", act, idx, os, oc, ns, nc] =>
    if FerroLean.Src.Markup.FerroUIMarkupXaml.XBindAndReload.indexerShouldNotify
      (parseCollAction act) (idx.toInt?.getD 0) (os.toInt?.getD 0) (oc.toInt?.getD 0) (ns.toInt?.getD 0) (nc.toInt?.getD 0)
    then "1" else "0"
  | ["winui_edits_check", srcLen, edits] =>
    match FerroLean.Src.Markup.FerroUIMarkupXamlWinUI.Migration.applyEdits (srcLen.toNat?.getD 0) (parseSpanEdits edits) with
    | none => "none"
    | some (o, r, i) => s!"{o} {r} {i}"
  | ["winui_ns_class", hex] =>
    let cs := hexToChars hex
    let w := FerroLean.Src.Markup.FerroUIMarkupXamlWinUI.Migration.isWinuiNamespace cs
    let c := FerroLean.Src.Markup.FerroUIMarkupXamlWinUI.Migration.isControlNamespace cs
    s!"{if w then 1 else 0} {if c then 1 else 0}"
  | ["build_diag_cap", maxD, csv] =>
    let (cnt, cap) := FerroLean.Src.FerroUIBuildTasks.BuildSoundness.reportDocFixed (maxD.toNat?.getD 0) (parseNatCsv csv)
    s!"{cnt} {if cap then 1 else 0}"
  | ["build_det_id_i32", k] =>
    toString (FerroLean.Src.FerroUIBuildTasks.BuildSoundness.detIdI32 (k.toNat?.getD 0))
  | ["vi_quantize", raw, step] =>
    toString (FerroLean.Src.FerroUIControlsVirtualImage.Pipeline.quantizePixels
      (raw.toNat?.getD 0) (step.toNat?.getD 1))
  | ["vi_decode_mode", iw, ih, tw, th] =>
    match FerroLean.Src.FerroUIControlsVirtualImage.Pipeline.selectRasterDecodeMode
      (iw.toNat?.getD 0) (ih.toNat?.getD 0) (tw.toNat?.getD 0) (th.toNat?.getD 0) with
    | .full => "full"
    | .toWidth w => s!"width {w}"
    | .toHeight h => s!"height {h}"
  | ["phys_workgroups", count, maxG] =>
    match FerroLean.Src.FerroUIPhysics.GpuAndBridge.gpuWorkgroups
      (count.toNat?.getD 0) (maxG.toNat?.getD 0) with
    | some g => toString g
    | none => "none"
  | ["phys_simd_partition", n, lanes] =>
    let nv := n.toNat?.getD 0
    let lv := lanes.toNat?.getD 4
    let v := FerroLean.Src.FerroUIPhysics.CoreDynamics.simdVectorizedCount nv lv
    let t := FerroLean.Src.FerroUIPhysics.CoreDynamics.simdTailCount nv lv
    s!"{v} {t}"
  | ["ng_lacing_len", a, b] =>
    toString (FerroLean.Src.FerroUINodeGraph.CoreModel.longestListLen
      (a.toNat?.getD 0) (b.toNat?.getD 0))
  | ["ng_can_align_distribute", sel] =>
    let sc := sel.toNat?.getD 0
    let a := FerroLean.Src.FerroUINodeGraph.EditorCommandsAndHost.canAlign sc
    let d := FerroLean.Src.FerroUINodeGraph.EditorCommandsAndHost.canDistribute sc
    s!"{if a then 1 else 0} {if d then 1 else 0}"
  | ["skia_svg_fidelity_route", hasErr, needsRas, fid] =>
    toString (FerroLean.Src.Skia.FerroUISkiaSvg.CoreExport.svgFidelityRoute
      (hasErr == "1") (needsRas == "1") (fid.toNat?.getD 0))
  | ["skia_svg_semantic_node_id", layerId, key] =>
    FerroLean.Src.Skia.FerroUISkiaSvg.HostAndSemantics.svgSemanticNodeId layerId key
  | ["auto_standards_count"] =>
    let e := FerroLean.Src.FerroUIAutomation.W3cWebDriverErrors.allW3cErrorCodes.length
    let x := FerroLean.Src.FerroUIAutomation.W3cWebDriverProtocol.allExecuteExtensions.length
    let l := FerroLean.Src.FerroUIAutomation.AppiumLocatorsAndXml.allLocatorStrategies.length
    let t := FerroLean.Src.FerroUIAutomation.TransportDrivers.allTransportDrivers.length
    let o := FerroLean.Src.FerroUIAutomation.OsDriverCoreAndDesktop.allOsBackends.length
    let c := FerroLean.Src.FerroUIAutomation.SessionScriptAndStandardsCatalog.allAutomationStandardChecks.length
    s!"{e} {x} {l} {t} {o} {c}"
  | ["auto_w3c_err", hex] =>
    let wire := String.ofList (hexToChars hex)
    match FerroLean.Src.FerroUIAutomation.W3cWebDriverErrors.errorCodeFromStr wire with
    | none => "none"
    | some code =>
      s!"{FerroLean.Src.FerroUIAutomation.W3cWebDriverErrors.errorHttpStatus code} {FerroLean.Src.FerroUIAutomation.W3cWebDriverErrors.errorCodeStr code}"
  | ["auto_w3c_route", method, path] =>
    let segs := (path.splitOn "/").filter (fun s => !s.isEmpty)
    match FerroLean.Src.FerroUIAutomation.W3cWebDriverProtocol.classifyRoute method segs with
    | .valid => "valid"
    | .unknownMethod => "unknown_method"
    | .unknownCommand => "unknown_command"
  | ["auto_w3c_caps_conflict", alwaysCsv, firstCsv] =>
    let aKeys := if alwaysCsv == "-" then [] else alwaysCsv.splitOn ","
    let fKeys := if firstCsv == "-" then [] else firstCsv.splitOn ","
    if FerroLean.Src.FerroUIAutomation.W3cWebDriverProtocol.capsConflict aKeys fKeys then "1" else "0"
  | ["auto_w3c_release", keysCsv, btnsCsv, touchesCsv, penStr] =>
    let st : FerroLean.Src.FerroUIAutomation.W3cActionsStateMachine.ActionsModel :=
      ⟨parseNatCsv keysCsv, parseNatCsv btnsCsv, parseNatCsv touchesCsv, penStr == "1", 0⟩
    let tr := FerroLean.Src.FerroUIAutomation.W3cActionsStateMachine.releaseAllActions st
    s!"{showNatCsv tr.releasedKeys}|{showNatCsv tr.releasedButtons}|{showNatCsv tr.releasedTouches}|{if tr.liftedPen then 1 else 0}"
  | ["auto_locator", hex] =>
    let usingStr := String.ofList (hexToChars hex)
    match FerroLean.Src.FerroUIAutomation.AppiumLocatorsAndXml.locatorFromWire usingStr with
    | none => "none"
    | some loc => s!"ok:{FerroLean.Src.FerroUIAutomation.AppiumLocatorsAndXml.locatorToWire loc}"
  | ["auto_ct_eq", hexA, hexB] =>
    let a := (hexToChars hexA).map Char.toNat
    let b := (hexToChars hexB).map Char.toNat
    if FerroLean.Src.FerroUIAutomation.WireProtocolAndHost.constantTimeEq a b then "1" else "0"
  | ["auto_static_path", hex] =>
    if FerroLean.Src.FerroUIAutomation.TransportDrivers.isConfinedRelPath (hexToChars hex) then "1" else "0"
  | ["auto_win32_abs", coord, origin, extent] =>
    toString (FerroLean.Src.FerroUIAutomation.OsDriverCoreAndDesktop.win32NormalizeAbs
      (coord.toInt?.getD 0) (origin.toInt?.getD 0) (extent.toInt?.getD 0))
  | ["auto_ios_canvas", rx, rw, iw, x] =>
    match FerroLean.Src.FerroUIAutomation.OsDriversBrowserAndMobile.iosCanvasMapCoord
      (rx.toInt?.getD 0) (rw.toInt?.getD 0) (iw.toInt?.getD 0) (x.toInt?.getD 0) with
    | none => "none"
    | some v => toString v
  | ["auto_android_bounds", x1, y1, x2, y2] =>
    match FerroLean.Src.FerroUIAutomation.OsDriversBrowserAndMobile.androidBoundsCenter
      (x1.toInt?.getD 0) (y1.toInt?.getD 0) (x2.toInt?.getD 0) (y2.toInt?.getD 0) with
    | none => "none"
    | some (cx, cy) => s!"{cx} {cy}"
  | ["auto_cdp_mods", a, c, m, s] =>
    toString (FerroLean.Src.FerroUIAutomation.OsDriversBrowserAndMobile.cdpModifiersMask
      (a == "1") (c == "1") (m == "1") (s == "1"))
  | ["auto_golden_yiq", r1, g1, b1, r2, g2, b2] =>
    toString (FerroLean.Src.FerroUIAutomation.GoldenAnnotationVideoReport.yiqSquaredDelta
      (r1.toInt?.getD 0) (g1.toInt?.getD 0) (b1.toInt?.getD 0)
      (r2.toInt?.getD 0) (g2.toInt?.getD 0) (b2.toInt?.getD 0))
  | ["verified_stack_nonoverlap", horizStr, spacingStr, crossStr, sizesCsv] =>
    let sizes := parseNatCsv sizesCsv
    let rects := FerroLean.Src.FerroUIVerified.LayoutInvariantsPart01.stackArrangeRects
      (horizStr == "1") (spacingStr.toNat?.getD 0) (crossStr.toNat?.getD 0) sizes
    let ok := FerroLean.Src.FerroUIVerified.LayoutInvariantsPart01.checkNonOverlapping rects
    s!"{if ok then 1 else 0} {rects.length}"
  | ["verified_dock_nonoverlap", wStr, hStr, fillStr] =>
    let container : FerroLean.Src.FerroUIVerified.LayoutInvariantsPart01.LayoutRect :=
      ⟨0, 0, wStr.toNat?.getD 0, hStr.toNat?.getD 0⟩
    let rects := FerroLean.Src.FerroUIVerified.LayoutInvariantsPart01.dockArrangeRects
      container (fillStr == "1")
      [(.top, 400, 40), (.left, 100, 260), (.bottom, 300, 30), (.right, 80, 230), (.left, 10, 10)]
    let ok := FerroLean.Src.FerroUIVerified.LayoutInvariantsPart01.checkNonOverlapping rects
    s!"{if ok then 1 else 0} {rects.length}"
  | ["verified_conv_steps", dmStr, daStr, cycStr] =>
    let init : FerroLean.Src.FerroUIVerified.LayoutConvergence.LayoutPassState :=
      ⟨dmStr.toNat?.getD 0, daStr.toNat?.getD 0, 0, FerroLean.Src.FerroUIVerified.LayoutConvergence.LAYOUT_MAX_PASSES, 0⟩
    let reDirty : Nat → Nat := if cycStr == "1" then (fun _ => 1) else (fun _ => 0)
    let (fin, st) := FerroLean.Src.FerroUIVerified.LayoutConvergence.runConvergence reDirty init
    let stName := match st with
      | .converged => "converged"
      | .budgetExhausted => "budget_exhausted"
      | .invalidConstraint => "invalid_constraint"
    s!"{fin.passCount} {stName}"
  | ["verified_tab_step", modeStr, fwdStr, lenStr, curStr] =>
    let mode := match modeStr.toNat?.getD 0 with
      | 0 => FerroLean.Src.FerroUIVerified.FocusKeyboardRouting.NavMode.continueMode
      | 1 => FerroLean.Src.FerroUIVerified.FocusKeyboardRouting.NavMode.cycle
      | 2 => FerroLean.Src.FerroUIVerified.FocusKeyboardRouting.NavMode.contained
      | 3 => FerroLean.Src.FerroUIVerified.FocusKeyboardRouting.NavMode.once
      | 4 => FerroLean.Src.FerroUIVerified.FocusKeyboardRouting.NavMode.noneMode
      | _ => FerroLean.Src.FerroUIVerified.FocusKeyboardRouting.NavMode.localMode
    let curOpt := if curStr == "none" then none else some (curStr.toNat?.getD 0)
    match FerroLean.Src.FerroUIVerified.FocusKeyboardRouting.tabStepIndex mode (fwdStr == "1") (lenStr.toNat?.getD 0) curOpt with
    | none => "none"
    | some idx => toString idx
  | ["verified_key_route", compStr, tunStr, bubStr, navStr] =>
    let out := FerroLean.Src.FerroUIVerified.FocusKeyboardRouting.routeKeyEvent []
      ⟨compStr == "1", 9, 0, tunStr == "1", bubStr == "1", navStr == "1"⟩
    match out with
    | .imeProcessed => "ime_processed"
    | .handledInTunnel => "handled_in_tunnel"
    | .handledInBubble => "handled_in_bubble"
    | .shortcutInvoked sid => s!"shortcut:{sid}"
    | .focusNavigationInvoked => "focus_navigation"
    | .unhandled => "unhandled"
  | ["verified_progpu_mod", rawStr] =>
    toString (FerroLean.Src.FerroUIVerified.FocusKeyboardRouting.remapProGpuModifiers (rawStr.toNat?.getD 0))
  | ["verified_sm_step", specId, stateName, evName] =>
    match FerroLean.Src.FerroUIVerified.StateMachineSpecsPart02.allVerifiedStateMachines.find? (fun s => s.specId == specId) with
    | none => "unknown_spec"
    | some spec =>
      match FerroLean.Src.FerroUIVerified.StateMachineSpecsPart01.stepSpec spec stateName evName with
      | none => "none"
      | some nxt => nxt
  | _ => s!"ERR unknown_command:{line.trimAscii.toString}"

def main : IO Unit := do
  let stdin ← IO.getStdin
  let stdout ← IO.getStdout
  repeat do
    let line ← stdin.getLine
    if line.isEmpty then break
    let trimmed := line.trimAscii.toString
    if !trimmed.isEmpty then
      stdout.putStrLn (handleLine trimmed)
      stdout.flush
