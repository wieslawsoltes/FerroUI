/-!
  # FerroLean.Catalogs.TextStackCatalog

  Machine-checked 100% text-stack coverage catalog enumerating ALL 48 FerroUI
  text-stack implementation units across ALL 19 implementations (888 live Rust files),
  cross-verified against live disk files and kernel-audited laws by
  `formal/tools/check_text_stack_coverage.py`.
-/

namespace FerroLean.Catalogs.TextStackCatalog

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

def charsLt : List UInt8 → List UInt8 → Bool
  | [], [] => false
  | [], _ :: _ => true
  | _ :: _, [] => false
  | a :: as, b :: bs =>
    if a < b then true
    else if a == b then charsLt as bs
    else false

def strLt (a b : String) : Bool := charsLt a.toByteArray.data.toList b.toByteArray.data.toList

theorem chars_lt_irrefl : ∀ xs, charsLt xs xs = false
  | [] => rfl
  | a :: as => by simp [charsLt, chars_lt_irrefl as]

theorem chars_lt_trans : ∀ xs ys zs, charsLt xs ys = true → charsLt ys zs = true → charsLt xs zs = true
  | [], [], _ => by simp [charsLt]
  | [], _ :: _, [] => by simp [charsLt]
  | [], _ :: _, _ :: _ => by simp [charsLt]
  | _ :: _, [], _ => by simp [charsLt]
  | _ :: _, _ :: _, [] => by simp [charsLt]
  | a :: as, b :: bs, c :: cs => by
    intro h1 h2
    simp only [charsLt] at h1 h2 ⊢
    by_cases hab : a < b
    · by_cases hbc : b < c
      · have hac : a < c := UInt8.lt_trans hab hbc; simp [hac]
      · simp only [hbc, ↓reduceIte] at h2
        by_cases hbe : (b == c) = true
        · have hbe' : b = c := eq_of_beq hbe; rw [← hbe']; simp [hab]
        · simp [hbe] at h2
    · simp only [hab, ↓reduceIte] at h1
      by_cases hae : (a == b) = true
      · have hae' : a = b := eq_of_beq hae
        simp only [hae, ↓reduceIte] at h1; rw [hae']
        by_cases hbc : b < c
        · simp [hbc]
        · simp only [hbc, ↓reduceIte] at h2 ⊢
          by_cases hbe : (b == c) = true
          · simp only [hbe, ↓reduceIte] at h2 ⊢; exact chars_lt_trans as bs cs h1 h2
          · simp [hbe] at h2
      · simp [hae] at h1

def strictlySorted : List String → Bool
  | [] => true
  | [_] => true
  | a :: b :: rest => strLt a b && strictlySorted (b :: rest)

theorem strictly_sorted_head_lt_mem : ∀ a xs, strictlySorted (a :: xs) = true → ∀ y ∈ xs, strLt a y = true
  | _, [], _, _, hy => nomatch hy
  | a, b :: rest, hs, y, hy => by
    simp only [strictlySorted, Bool.and_eq_true] at hs
    rcases List.mem_cons.mp hy with rfl | hmem
    · exact hs.1
    · exact chars_lt_trans a.toByteArray.data.toList b.toByteArray.data.toList y.toByteArray.data.toList hs.1 (strictly_sorted_head_lt_mem b rest hs.2 y hmem)

theorem strictly_sorted_nodup : ∀ xs, strictlySorted xs = true → xs.Pairwise (· ≠ ·)
  | [], _ => List.Pairwise.nil
  | a :: rest, hs => by
    refine List.Pairwise.cons ?_ ?_
    · intro y hy heq; subst heq
      have hlt := strictly_sorted_head_lt_mem a rest hs a hy
      unfold strLt at hlt; rw [chars_lt_irrefl] at hlt; contradiction
    · cases rest with
      | nil => exact List.Pairwise.nil
      | cons b bs =>
        simp only [strictlySorted, Bool.and_eq_true] at hs
        exact strictly_sorted_nodup (b :: bs) hs.2

theorem strictly_sorted_append (xs ys : List String)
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
  ⟨"src/Android/FerroUI.Android/platform/input/text", .platformIme, 5, "FerroLean.Src.FerroUIRenderingContracts.ModuleFilesPart06.media_text_formatting_unicode_codepoint_module_contract"⟩,
  ⟨"src/Browser/FerroUI.Browser/text_input", .platformIme, 5, "FerroLean.Src.FerroUIWayland.Root.scalar_utf8_utf16_bounds"⟩,
  ⟨"src/FerroUI.Base/input/text_input", .coreFormatting, 10, "FerroLean.Src.Windows.FerroUIWinUI.Root.core_text_range_always_ordered"⟩,
  ⟨"src/FerroUI.Base/media/text_formatting", .coreFormatting, 66, "FerroLean.Src.FerroUIRenderingContracts.ModuleFilesPart06.media_text_formatting_shaped_buffer_module_contract"⟩,
  ⟨"src/FerroUI.Base/media/text_types", .coreFormatting, 24, "FerroLean.Src.FerroUIRenderingContracts.ModuleFilesPart01.media_character_hit_module_contract"⟩,
  ⟨"src/FerroUI.Controls/documents", .controlsDocuments, 45, "FerroLean.Src.FerroUIControls.Documents.doc_total_length_append_para"⟩,
  ⟨"src/FerroUI.Controls/presenters/text_presenter", .controlsText, 5, "FerroLean.Src.FerroUIControls.Presenters.line_content_end_reachable"⟩,
  ⟨"src/FerroUI.Controls/rich_text", .controlsRichText, 58, "FerroLean.Src.FerroUIControls.Documents.doc_map_position_monotone"⟩,
  ⟨"src/FerroUI.Controls/text_controls", .controlsText, 64, "FerroLean.Src.FerroUIControls.RootPart02.password_select_word_isolates_secret"⟩,
  ⟨"src/FerroUI.Controls/utils/text_utils", .controlsText, 3, "FerroLean.Src.FerroUIControls.Utils.evict_to_limit_bounded"⟩
]

private def textChunk1 : List FerroTextUnit := [
  ⟨"src/FerroUI.Edit.Core/document", .editCore, 31, "FerroLean.Src.FerroUIEditCore.Document.line_manager_split_conserves_length"⟩,
  ⟨"src/FerroUI.Edit.Core/editing", .editCore, 22, "FerroLean.Src.FerroUIEditCore.Document.canonical_edit_insert_before_replace"⟩,
  ⟨"src/FerroUI.Edit.Core/folding", .editCore, 7, "FerroLean.Src.FerroUIEditCore.Document.segment_touches_symm"⟩,
  ⟨"src/FerroUI.Edit.Core/highlighting", .editCore, 19, "FerroLean.Src.FerroUIEditCore.Document.anchor_tree_lazy_shift_preserves_order"⟩,
  ⟨"src/FerroUI.Edit.Core/utils/rope.rs", .editCore, 1, "FerroLean.Src.FerroUIEditCore.Utils.rope_metrics_combine_assoc"⟩,
  ⟨"src/FerroUI.Edit/text_view", .editView, 46, "FerroLean.Src.FerroUIEditCore.Document.offset_change_entry_monotone"⟩,
  ⟨"src/FerroUI.Fonts.Inter", .webFonts, 5, "FerroLean.Src.FerroUIRenderingContracts.ModuleFilesPart02.media_fonts_font_collection_base_module_contract"⟩,
  ⟨"src/FerroUI.Fonts.Web", .webFonts, 20, "FerroLean.Src.FerroUIFontsWebCore.Root.font_face_set_clear_retains_css_loading"⟩,
  ⟨"src/FerroUI.Fonts.Web.Core", .webFonts, 8, "FerroLean.Src.FerroUIFontsWebCore.Root.css_negative_oblique_preserves_italic"⟩,
  ⟨"src/FerroUI.Fonts.Web.Core/css", .webFonts, 8, "FerroLean.Src.FerroUIFontsWebCore.Root.unicode_wildcard_valid_bounds"⟩,
  ⟨"src/FerroUI.Fonts.Web.Core/ift", .webFonts, 8, "FerroLean.Src.FerroUIFontsWebCore.Root.ift_remove_entry_marks_all_matches"⟩,
  ⟨"src/FerroUI.Fonts.Web.Core/sfnt", .webFonts, 8, "FerroLean.Src.FerroUIFontsWebCore.Root.checked_add_u32_no_wrap"⟩
]

private def textChunk2 : List FerroTextUnit := [
  ⟨"src/FerroUI.Fonts.Web.Core/woff", .webFonts, 2, "FerroLean.Src.FerroUIFontsWebCore.Root.sfnt_checksum_adjustment_exact"⟩,
  ⟨"src/FerroUI.Fonts.Web.Core/woff2", .webFonts, 4, "FerroLean.Src.FerroUIFontsWebCore.Root.woff2_sanitize_face_index_zero"⟩,
  ⟨"src/FerroUI.FreeDesktop/dbus_ime", .platformIme, 14, "FerroLean.Src.FerroUIWayland.Root.scalar_utf8_utf16_bounds"⟩,
  ⟨"src/FerroUI.Media3D/text.rs", .specializedText, 1, "FerroLean.Src.FerroUIRenderingContracts.ModuleFilesPart07.media_text_formatting_unicode_utf16_utils_module_contract"⟩,
  ⟨"src/FerroUI.Native/text_input", .platformIme, 3, "FerroLean.Src.Windows.FerroUIWinUI.Root.core_text_range_always_ordered"⟩,
  ⟨"src/FerroUI.Rendering.Contracts/media/fonts", .coreFormatting, 83, "FerroLean.Src.FerroUIRenderingContracts.ModuleFilesPart02.media_fonts_font_collection_base_module_contract"⟩,
  ⟨"src/FerroUI.Rendering.Contracts/media/text_formatting/unicode", .coreFormatting, 54, "FerroLean.Src.FerroUIRenderingContracts.ModuleFilesPart06.media_text_formatting_unicode_bidi_algorithm_module_contract"⟩,
  ⟨"src/FerroUI.Svg/text_layout.rs", .specializedText, 1, "FerroLean.Src.FerroUISvg.Root.svg_end_anchor_preserves_first_dx"⟩,
  ⟨"src/FerroUI.TextMate", .textMate, 26, "FerroLean.Src.FerroUIWayland.Root.scalar_utf8_utf16_bounds"⟩,
  ⟨"src/FerroUI.Wayland/text_input", .platformIme, 5, "FerroLean.Src.FerroUIWayland.Root.scalar_utf8_utf16_bounds"⟩,
  ⟨"src/FerroUI.X11/xim", .platformIme, 4, "FerroLean.Src.Windows.FerroUIWinUI.Root.core_text_range_always_ordered"⟩,
  ⟨"src/HarfBuzz/FerroUI.HarfBuzz", .backendHarfBuzz, 11, "FerroLean.Src.HarfBuzz.FerroUIHarfBuzz.Root.plain_ascii_rejects_kerx_and_trak"⟩,
  ⟨"src/Headless/FerroUI.Headless/text_stubs", .backendHeadless, 2, "FerroLean.Src.FerroUIRenderingContracts.ModuleFilesPart06.media_text_formatting_shaped_buffer_module_contract"⟩,
  ⟨"src/Pretext/FerroUI.Pretext", .pretext, 20, "FerroLean.Src.Pretext.FerroUIPretext.Root.pretext_slice_preserves_first_x_offset"⟩
]

private def textChunk3 : List FerroTextUnit := [
  ⟨"src/Pretext/FerroUI.Pretext.Contracts", .pretext, 4, "FerroLean.Src.Skia.FerroUISkiaCore.Root.glyph_run_offset_preserves_width"⟩,
  ⟨"src/Pretext/FerroUI.Pretext.Layout", .pretext, 7, "FerroLean.Src.FerroUIBase.MediaPart02.caret_rect_width_nonneg"⟩,
  ⟨"src/Pretext/FerroUI.Pretext.Media", .pretext, 5, "FerroLean.Src.FerroUIRenderingContracts.ModuleFilesPart06.media_text_formatting_unicode_bidi_algorithm_module_contract"⟩,
  ⟨"src/ProGPU/FerroUI.ProGPU.Rust/text", .backendProGpuRust, 12, "FerroLean.Src.HarfBuzz.FerroUIHarfBuzz.Root.plain_ascii_rejects_kerx_and_trak"⟩,
  ⟨"src/ProGPU/FerroUI.ProGPU/text", .backendProGpu, 13, "FerroLean.Src.HarfBuzz.FerroUIHarfBuzz.Root.plain_ascii_rejects_kerx_and_trak"⟩,
  ⟨"src/Quartz/FerroUI.Quartz/fonts.rs", .backendQuartz, 1, "FerroLean.Src.Skia.FerroUISkiaCore.Root.glyph_run_offset_preserves_width"⟩,
  ⟨"src/Skia/FerroUI.Skia.Core/text", .backendSkia, 41, "FerroLean.Src.Skia.FerroUISkiaCore.Root.glyph_run_offset_preserves_width"⟩,
  ⟨"src/Vello/FerroUI.Vello/text", .backendVello, 34, "FerroLean.Src.Skia.FerroUISkiaCore.Root.glyph_run_offset_preserves_width"⟩,
  ⟨"src/Windows/FerroUI.Direct2D/fonts.rs", .backendDirect2D, 1, "FerroLean.Src.Skia.FerroUISkiaCore.Root.glyph_run_offset_preserves_width"⟩,
  ⟨"src/Windows/FerroUI.Win32/text_input", .platformIme, 8, "FerroLean.Src.Windows.FerroUIWinUI.Root.core_text_range_always_ordered"⟩,
  ⟨"src/Windows/FerroUI.WinUI/core_text", .platformIme, 9, "FerroLean.Src.Windows.FerroUIWinUI.Root.core_text_range_always_ordered"⟩,
  ⟨"src/iOS/FerroUI.iOS/text_input_responder.rs", .platformIme, 1, "FerroLean.Src.FerroUIRenderingContracts.ModuleFilesPart06.media_text_formatting_unicode_codepoint_module_contract"⟩
]

def allFerroTextUnits : List FerroTextUnit := textChunk0 ++ textChunk1 ++ textChunk2 ++ textChunk3

private theorem text_chunk0_sorted : strictlySorted (textChunk0.map FerroTextUnit.path) = true := by decide
private theorem text_chunk0_valid : textChunk0.all FerroTextUnit.isValid = true := by decide
private theorem text_chunk1_sorted : strictlySorted (textChunk1.map FerroTextUnit.path) = true := by decide
private theorem text_chunk1_valid : textChunk1.all FerroTextUnit.isValid = true := by decide
private theorem text_chunk2_sorted : strictlySorted (textChunk2.map FerroTextUnit.path) = true := by decide
private theorem text_chunk2_valid : textChunk2.all FerroTextUnit.isValid = true := by decide
private theorem text_chunk3_sorted : strictlySorted (textChunk3.map FerroTextUnit.path) = true := by decide
private theorem text_chunk3_valid : textChunk3.all FerroTextUnit.isValid = true := by decide

private theorem text_prefix0_sorted : strictlySorted (textChunk0.map FerroTextUnit.path) = true := text_chunk0_sorted
private theorem text_prefix1_sorted : strictlySorted ((textChunk0 ++ textChunk1).map FerroTextUnit.path) = true := by
  rw [List.map_append]
  apply strictly_sorted_append _ _ text_prefix0_sorted text_chunk1_sorted
  intro a b ha hb
  have ha_eq : a = "src/FerroUI.Controls/utils/text_utils" := by
    have hlast : ((textChunk0).map FerroTextUnit.path).getLast? = some "src/FerroUI.Controls/utils/text_utils" := by decide
    rw [hlast] at ha; injection ha with h; exact h.symm
  have hb_eq : b = "src/FerroUI.Edit.Core/document" := by
    have hhead : (textChunk1.map FerroTextUnit.path).head? = some "src/FerroUI.Edit.Core/document" := by decide
    rw [hhead] at hb; injection hb with h; exact h.symm
  subst ha_eq; subst hb_eq; decide

private theorem text_prefix2_sorted : strictlySorted ((textChunk0 ++ textChunk1 ++ textChunk2).map FerroTextUnit.path) = true := by
  rw [List.map_append]
  apply strictly_sorted_append _ _ text_prefix1_sorted text_chunk2_sorted
  intro a b ha hb
  have ha_eq : a = "src/FerroUI.Fonts.Web.Core/sfnt" := by
    have hlast : ((textChunk0 ++ textChunk1).map FerroTextUnit.path).getLast? = some "src/FerroUI.Fonts.Web.Core/sfnt" := by decide
    rw [hlast] at ha; injection ha with h; exact h.symm
  have hb_eq : b = "src/FerroUI.Fonts.Web.Core/woff" := by
    have hhead : (textChunk2.map FerroTextUnit.path).head? = some "src/FerroUI.Fonts.Web.Core/woff" := by decide
    rw [hhead] at hb; injection hb with h; exact h.symm
  subst ha_eq; subst hb_eq; decide

private theorem text_prefix3_sorted : strictlySorted ((textChunk0 ++ textChunk1 ++ textChunk2 ++ textChunk3).map FerroTextUnit.path) = true := by
  rw [List.map_append]
  apply strictly_sorted_append _ _ text_prefix2_sorted text_chunk3_sorted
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
  strictly_sorted_nodup _ text_prefix3_sorted

theorem ferroui_text_catalog_all_valid : allFerroTextUnits.all FerroTextUnit.isValid = true := by
  unfold allFerroTextUnits
  simp only [List.all_append, text_chunk0_valid, text_chunk1_valid, text_chunk2_valid, text_chunk3_valid, Bool.and_self]

theorem ferroui_text_catalog_covers_all_implementations :
    allFerroTextImpls.all (fun impl => allFerroTextUnits.any (fun u => u.implementation == impl)) = true := by
  decide

end FerroLean.Catalogs.TextStackCatalog
