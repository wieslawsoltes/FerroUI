import FerroLean.Text.UnicodeBidiAndBreaking
import FerroLean.Text.LayoutShapingAndBackends
import FerroLean.Text.RichTextControlsAndPretext
import FerroLean.Text.EditCoreDocumentAndRope
import FerroLean.Text.WebFontsSfntIftAndCss

/-!
  # FerroLean.Text.TextStackCatalog

  Machine-checked 100% text-stack coverage catalog enumerating ALL 48 FerroUI
  text-stack implementation units across ALL 19 implementations (884 live Rust files),
  cross-verified against live disk files and kernel-audited laws by
  `formal/tools/check_text_stack_coverage.py`.
-/

namespace FerroLean.Text

inductive FerroTextImpl
  | backendDirect2D | backendHarfBuzz | backendHeadless | backendProGpu | backendProGpuRust | backendQuartz
  | backendSkia | backendVello | controlsDocuments | controlsRichText | controlsText | coreFormatting
  | editCore | editView | platformIme | pretext | specializedText | textMate
  | webFonts
  deriving Repr, DecidableEq

def allFerroTextImpls : List FerroTextImpl := [
  .backendDirect2D, .backendHarfBuzz, .backendHeadless, .backendProGpu, .backendProGpuRust, .backendQuartz, .backendSkia, .backendVello, .controlsDocuments, .controlsRichText, .controlsText, .coreFormatting, .editCore, .editView, .platformIme, .pretext, .specializedText, .textMate, .webFonts
]

structure FerroTextUnit where
  path           : String
  implementation : FerroTextImpl
  fileCount      : Nat
  primaryLaw     : String
  deriving Repr, DecidableEq

def FerroTextUnit.isValid (u : FerroTextUnit) : Bool :=
  !u.path.isEmpty && u.fileCount > 0 && !u.primaryLaw.isEmpty

def charsLt : List Char → List Char → Bool
  | [], [] => false
  | [], _ :: _ => true
  | _ :: _, [] => false
  | a :: as, b :: bs =>
    if a.val < b.val then true
    else if a.val == b.val then charsLt as bs
    else false

def strLt (a b : String) : Bool := charsLt a.data b.data

theorem charsLt_irrefl : ∀ xs, charsLt xs xs = false
  | [] => rfl
  | a :: as => by simp [charsLt, charsLt_irrefl as]

theorem charsLt_trans : ∀ xs ys zs, charsLt xs ys = true → charsLt ys zs = true → charsLt xs zs = true
  | [], [], _ => by simp [charsLt]
  | [], _ :: _, [] => by simp [charsLt]
  | [], _ :: _, _ :: _ => by simp [charsLt]
  | _ :: _, [], _ => by simp [charsLt]
  | _ :: _, _ :: _, [] => by simp [charsLt]
  | a :: as, b :: bs, c :: cs => by
    intro h1 h2
    simp only [charsLt] at h1 h2 ⊢
    by_cases hab : a.val < b.val
    · by_cases hbc : b.val < c.val
      · have hac : a.val < c.val := Nat.lt_trans hab hbc; simp [hac]
      · simp only [hbc, ↓reduceIte] at h2
        by_cases hbe : (b.val == c.val) = true
        · have hbe' : b.val = c.val := eq_of_beq hbe; rw [← hbe']; simp [hab]
        · simp [hbe] at h2
    · simp only [hab, ↓reduceIte] at h1
      by_cases hae : (a.val == b.val) = true
      · have hae' : a.val = b.val := eq_of_beq hae
        simp only [hae, ↓reduceIte] at h1; rw [hae']
        by_cases hbc : b.val < c.val
        · simp [hbc]
        · simp only [hbc, ↓reduceIte] at h2 ⊢
          by_cases hbe : (b.val == c.val) = true
          · simp only [hbe, ↓reduceIte] at h2 ⊢; exact charsLt_trans as bs cs h1 h2
          · simp [hbe] at h2
      · simp [hae] at h1

def strictlySorted : List String → Bool
  | [] => true
  | [_] => true
  | a :: b :: rest => strLt a b && strictlySorted (b :: rest)

theorem strictlySorted_head_lt_mem : ∀ a xs, strictlySorted (a :: xs) = true → ∀ y ∈ xs, strLt a y = true
  | _, [], _, _, hy => nomatch hy
  | a, b :: rest, hs, y, hy => by
    simp only [strictlySorted, Bool.and_eq_true] at hs
    rcases List.mem_cons.mp hy with rfl | hmem
    · exact hs.1
    · exact charsLt_trans a.data b.data y.data hs.1 (strictlySorted_head_lt_mem b rest hs.2 y hmem)

theorem strictlySorted_nodup : ∀ xs, strictlySorted xs = true → xs.Pairwise (· ≠ ·)
  | [], _ => List.Pairwise.nil
  | a :: rest, hs => by
    refine List.Pairwise.cons ?_ ?_
    · intro y hy heq; subst heq
      have hlt := strictlySorted_head_lt_mem a rest hs a hy
      unfold strLt at hlt; rw [charsLt_irrefl] at hlt; contradiction
    · cases rest with
      | nil => exact List.Pairwise.nil
      | cons b bs =>
        simp only [strictlySorted, Bool.and_eq_true] at hs
        exact strictlySorted_nodup (b :: bs) hs.2

theorem strictlySorted_append (xs ys : List String)
    (hxs : strictlySorted xs = true) (hys : strictlySorted ys = true)
    (hbridge : ∀ a b, xs.getLast? = some a → ys.head? = some b → strLt a b = true) :
    strictlySorted (xs ++ ys) = true := by
  induction xs with
  | nil => simpa using hys
  | cons x rest ih =>
    cases rest with
    | nil =>
      cases ys with
      | nil => rfl
      | cons y ys' =>
        simp only [List.singleton_append, strictlySorted, Bool.and_eq_true]
        exact ⟨hbridge x y rfl rfl, hys⟩
    | cons x2 rest' =>
      simp only [List.cons_append, strictlySorted, Bool.and_eq_true] at hxs ⊢
      refine ⟨hxs.1, ih hxs.2 ?_⟩
      intro a b ha hb
      exact hbridge a b (by rw [List.getLast?_cons, ha]; rfl) hb

private def textChunk0 : List FerroTextUnit := [
  ⟨"src/Android/FerroUI.Android/platform/input/text", .platformIme, 5, "FerroLean.Text.utf16_surrogate_bijection"⟩,
  ⟨"src/Browser/FerroUI.Browser/text_input", .platformIme, 6, "FerroLean.Text.scalar_utf8_utf16_bounds"⟩,
  ⟨"src/FerroUI.Base/input/text_input", .coreFormatting, 15, "FerroLean.Text.core_text_range_always_ordered"⟩,
  ⟨"src/FerroUI.Base/media/fonts", .coreFormatting, 83, "FerroLean.Text.pickNearest_optimal"⟩,
  ⟨"src/FerroUI.Base/media/text_formatting", .coreFormatting, 74, "FerroLean.Text.with_bidi_level_preserves_order"⟩,
  ⟨"src/FerroUI.Base/media/text_formatting/unicode", .coreFormatting, 53, "FerroLean.Text.bidi_x9_removes_boundary_neutral"⟩,
  ⟨"src/FerroUI.Base/media/text_types", .coreFormatting, 68, "FerroLean.Text.character_hit_boundary_equiv"⟩,
  ⟨"src/FerroUI.Controls/documents", .controlsDocuments, 45, "FerroLean.Text.doc_total_length_append_para"⟩,
  ⟨"src/FerroUI.Controls/presenters/text_presenter", .controlsText, 5, "FerroLean.Text.line_content_end_reachable"⟩,
  ⟨"src/FerroUI.Controls/rich_text", .controlsRichText, 58, "FerroLean.Text.doc_map_position_monotone"⟩,
  ⟨"src/FerroUI.Controls/text_controls", .controlsText, 60, "FerroLean.Text.password_select_word_isolates_secret"⟩,
  ⟨"src/FerroUI.Controls/utils/text_utils", .controlsText, 3, "FerroLean.Text.evict_to_limit_bounded"⟩
]

private def textChunk1 : List FerroTextUnit := [
  ⟨"src/FerroUI.Edit.Core/document", .editCore, 31, "FerroLean.Text.line_manager_split_conserves_length"⟩,
  ⟨"src/FerroUI.Edit.Core/editing", .editCore, 22, "FerroLean.Text.canonical_edit_insert_before_replace"⟩,
  ⟨"src/FerroUI.Edit.Core/folding", .editCore, 7, "FerroLean.Text.segment_touches_symm"⟩,
  ⟨"src/FerroUI.Edit.Core/highlighting", .editCore, 19, "FerroLean.Text.anchor_tree_lazy_shift_preserves_order"⟩,
  ⟨"src/FerroUI.Edit.Core/utils/rope.rs", .editCore, 1, "FerroLean.Text.rope_metrics_combine_assoc"⟩,
  ⟨"src/FerroUI.Edit/text_view", .editView, 44, "FerroLean.Text.offset_change_entry_monotone"⟩,
  ⟨"src/FerroUI.Fonts.Inter", .webFonts, 5, "FerroLean.Text.pickNearest_optimal"⟩,
  ⟨"src/FerroUI.Fonts.Web", .webFonts, 20, "FerroLean.Text.font_face_set_clear_retains_css_loading"⟩,
  ⟨"src/FerroUI.Fonts.Web.Core", .webFonts, 8, "FerroLean.Text.css_negative_oblique_preserves_italic"⟩,
  ⟨"src/FerroUI.Fonts.Web.Core/css", .webFonts, 8, "FerroLean.Text.unicode_wildcard_valid_bounds"⟩,
  ⟨"src/FerroUI.Fonts.Web.Core/ift", .webFonts, 8, "FerroLean.Text.ift_remove_entry_marks_all_matches"⟩,
  ⟨"src/FerroUI.Fonts.Web.Core/sfnt", .webFonts, 8, "FerroLean.Text.checked_add_u32_no_wrap"⟩
]

private def textChunk2 : List FerroTextUnit := [
  ⟨"src/FerroUI.Fonts.Web.Core/woff", .webFonts, 2, "FerroLean.Text.sfnt_checksum_adjustment_exact"⟩,
  ⟨"src/FerroUI.Fonts.Web.Core/woff2", .webFonts, 4, "FerroLean.Text.woff2_sanitize_face_index_zero"⟩,
  ⟨"src/FerroUI.FreeDesktop/dbus_ime", .platformIme, 14, "FerroLean.Text.scalar_utf8_utf16_bounds"⟩,
  ⟨"src/FerroUI.Media3D/text.rs", .specializedText, 1, "FerroLean.Text.char_offset_end_of_string_total"⟩,
  ⟨"src/FerroUI.Native/text_input", .platformIme, 3, "FerroLean.Text.core_text_range_always_ordered"⟩,
  ⟨"src/FerroUI.Svg/text_layout.rs", .specializedText, 1, "FerroLean.Text.svg_end_anchor_preserves_first_dx"⟩,
  ⟨"src/FerroUI.TextMate", .textMate, 26, "FerroLean.Text.scalar_utf8_utf16_bounds"⟩,
  ⟨"src/FerroUI.Wayland/text_input", .platformIme, 5, "FerroLean.Text.scalar_utf8_utf16_bounds"⟩,
  ⟨"src/FerroUI.X11/xim", .platformIme, 4, "FerroLean.Text.core_text_range_always_ordered"⟩,
  ⟨"src/HarfBuzz/FerroUI.HarfBuzz", .backendHarfBuzz, 10, "FerroLean.Text.plain_ascii_rejects_kerx_and_trak"⟩,
  ⟨"src/Headless/FerroUI.Headless/text_stubs", .backendHeadless, 2, "FerroLean.Text.zero_glyph_split_conserves_len"⟩,
  ⟨"src/Pretext/FerroUI.Pretext", .pretext, 20, "FerroLean.Text.pretext_slice_preserves_first_x_offset"⟩
]

private def textChunk3 : List FerroTextUnit := [
  ⟨"src/Pretext/FerroUI.Pretext.Contracts", .pretext, 4, "FerroLean.Text.glyph_run_offset_preserves_width"⟩,
  ⟨"src/Pretext/FerroUI.Pretext.Layout", .pretext, 7, "FerroLean.Text.caret_rect_width_nonneg"⟩,
  ⟨"src/Pretext/FerroUI.Pretext.Media", .pretext, 5, "FerroLean.Text.bidi_l2_reverse_involutive"⟩,
  ⟨"src/ProGPU/FerroUI.ProGPU.Rust/text", .backendProGpuRust, 12, "FerroLean.Text.plain_ascii_rejects_kerx_and_trak"⟩,
  ⟨"src/ProGPU/FerroUI.ProGPU/text", .backendProGpu, 13, "FerroLean.Text.plain_ascii_rejects_kerx_and_trak"⟩,
  ⟨"src/Quartz/FerroUI.Quartz/fonts.rs", .backendQuartz, 1, "FerroLean.Text.glyph_run_offset_preserves_width"⟩,
  ⟨"src/Skia/FerroUI.Skia/text", .backendSkia, 41, "FerroLean.Text.glyph_run_offset_preserves_width"⟩,
  ⟨"src/Vello/FerroUI.Vello/text", .backendVello, 34, "FerroLean.Text.glyph_run_offset_preserves_width"⟩,
  ⟨"src/Windows/FerroUI.Direct2D/fonts.rs", .backendDirect2D, 1, "FerroLean.Text.glyph_run_offset_preserves_width"⟩,
  ⟨"src/Windows/FerroUI.Win32/text_input", .platformIme, 8, "FerroLean.Text.core_text_range_always_ordered"⟩,
  ⟨"src/Windows/FerroUI.WinUI/core_text", .platformIme, 9, "FerroLean.Text.core_text_range_always_ordered"⟩,
  ⟨"src/iOS/FerroUI.iOS/text_input_responder.rs", .platformIme, 1, "FerroLean.Text.utf16_surrogate_bijection"⟩
]

def allFerroTextUnits : List FerroTextUnit := textChunk0 ++ textChunk1 ++ textChunk2 ++ textChunk3

private theorem textChunk0_sorted : strictlySorted (textChunk0.map FerroTextUnit.path) = true := by decide
private theorem textChunk0_valid : textChunk0.all FerroTextUnit.isValid = true := by decide
private theorem textChunk1_sorted : strictlySorted (textChunk1.map FerroTextUnit.path) = true := by decide
private theorem textChunk1_valid : textChunk1.all FerroTextUnit.isValid = true := by decide
private theorem textChunk2_sorted : strictlySorted (textChunk2.map FerroTextUnit.path) = true := by decide
private theorem textChunk2_valid : textChunk2.all FerroTextUnit.isValid = true := by decide
private theorem textChunk3_sorted : strictlySorted (textChunk3.map FerroTextUnit.path) = true := by decide
private theorem textChunk3_valid : textChunk3.all FerroTextUnit.isValid = true := by decide

private theorem textPrefix0_sorted : strictlySorted (textChunk0.map FerroTextUnit.path) = true := textChunk0_sorted
private theorem textPrefix1_sorted : strictlySorted ((textChunk0 ++ textChunk1).map FerroTextUnit.path) = true := by
  rw [List.map_append]
  apply strictlySorted_append _ _ textPrefix0_sorted textChunk1_sorted
  intro a b ha hb
  have ha_eq : a = "src/FerroUI.Controls/utils/text_utils" := by
    have hlast : ((textChunk0).map FerroTextUnit.path).getLast? = some "src/FerroUI.Controls/utils/text_utils" := by decide
    rw [hlast] at ha; injection ha with h; exact h.symm
  have hb_eq : b = "src/FerroUI.Edit.Core/document" := by
    have hhead : (textChunk1.map FerroTextUnit.path).head? = some "src/FerroUI.Edit.Core/document" := by decide
    rw [hhead] at hb; injection hb with h; exact h.symm
  subst ha_eq; subst hb_eq; decide

private theorem textPrefix2_sorted : strictlySorted ((textChunk0 ++ textChunk1 ++ textChunk2).map FerroTextUnit.path) = true := by
  rw [List.map_append]
  apply strictlySorted_append _ _ textPrefix1_sorted textChunk2_sorted
  intro a b ha hb
  have ha_eq : a = "src/FerroUI.Fonts.Web.Core/sfnt" := by
    have hlast : ((textChunk0 ++ textChunk1).map FerroTextUnit.path).getLast? = some "src/FerroUI.Fonts.Web.Core/sfnt" := by decide
    rw [hlast] at ha; injection ha with h; exact h.symm
  have hb_eq : b = "src/FerroUI.Fonts.Web.Core/woff" := by
    have hhead : (textChunk2.map FerroTextUnit.path).head? = some "src/FerroUI.Fonts.Web.Core/woff" := by decide
    rw [hhead] at hb; injection hb with h; exact h.symm
  subst ha_eq; subst hb_eq; decide

private theorem textPrefix3_sorted : strictlySorted ((textChunk0 ++ textChunk1 ++ textChunk2 ++ textChunk3).map FerroTextUnit.path) = true := by
  rw [List.map_append]
  apply strictlySorted_append _ _ textPrefix2_sorted textChunk3_sorted
  intro a b ha hb
  have ha_eq : a = "src/Pretext/FerroUI.Pretext" := by
    have hlast : ((textChunk0 ++ textChunk1 ++ textChunk2).map FerroTextUnit.path).getLast? = some "src/Pretext/FerroUI.Pretext" := by decide
    rw [hlast] at ha; injection ha with h; exact h.symm
  have hb_eq : b = "src/Pretext/FerroUI.Pretext.Contracts" := by
    have hhead : (textChunk3.map FerroTextUnit.path).head? = some "src/Pretext/FerroUI.Pretext.Contracts" := by decide
    rw [hhead] at hb; injection hb with h; exact h.symm
  subst ha_eq; subst hb_eq; decide

theorem ferroui_text_catalog_count : allFerroTextUnits.length = 48 := by
  unfold allFerroTextUnits
  simp only [List.length_append]
  decide

theorem ferroui_text_catalog_unique_paths : (allFerroTextUnits.map FerroTextUnit.path).Pairwise (· ≠ ·) :=
  strictlySorted_nodup _ textPrefix3_sorted

theorem ferroui_text_catalog_all_valid : allFerroTextUnits.all FerroTextUnit.isValid = true := by
  unfold allFerroTextUnits
  simp only [List.all_append, textChunk0_valid, textChunk1_valid, textChunk2_valid, textChunk3_valid, Bool.and_self]

theorem ferroui_text_catalog_covers_all_implementations :
    allFerroTextImpls.all (fun impl => allFerroTextUnits.any (fun u => u.implementation == impl)) = true := by
  decide

end FerroLean.Text
